# Plug-ins Etappe 3 – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Plug-ins melden Arbeitsbereiche mit eigener Leiste, eigenem Baum und einer Zeichenfläche an; das Programm zeichnet, wählt, verschiebt, fängt und dockt ab wie im Modell, das Plug-in rechnet nur Werkzeuge und Daten. Dazu Vertrag 0.3 neben 0.2 (beide laden), Zeichenbefehle als geprüfte Bytes, Vorschau im Dialog und die geschlossene Speicherlücke der 0.2-Aufrufe.

**Architecture:** `planora-plugin-api` bekommt `wit-0.3/plugin.wit` (0.2 bleibt eingefroren in `wit/`) und das reine Rust-Modul `draw` (Schreiber und Leser der Bytes). `planora-plugin-host` bindet beide Welten (`bindings::v0_2`, `bindings::v0_3`), wandelt 0.2 auf die 0.3-Typen um, hebt große Werte roh (`WasmStr`/`WasmList`) und prüft vor dem Kopieren; Canvas-Aufrufe gehen als `CanvasCall` an `HostServices`. `planora-app` bekommt das Modul `canvas/` (Ansicht, Ebenen-Zwischenspeicher, Raster, Auswahl, Ziehen, Werkzeuge, Fenster, Vorschau) und `plugin_canvas.rs` (Brücke je Tab und Arbeitsbereich, Zustellung der Ereignisse); `WorkArea::Plugin`, `ShellMode::Canvas`, `Area::Canvas` und `Place::Canvas` hängen es ein.

**Tech Stack:** Rust 2024, wasmtime 50.0.3 (Component Model, `WasmStr`/`WasmList`), wit-bindgen 0.63 (Plug-ins), egui 0.37 (Painter, `egui::Mesh`, `TSTransform`). Keine neuen Abhängigkeiten.

**Spec:** `docs/superpowers/specs/2026-11-25-plugins-etappe-3-design.md` (Grundlagen: `2026-11-19-plugin-schnittstelle-design.md`, `2026-11-22-plugins-etappe-2-design.md`)

## Global Constraints

- Worktree `D:\Testumgebung\PlanoraCAD-plugins-3`, Zweig `feature/plugins-etappe-3`; nie in `D:\Testumgebung\PlanoraCAD` arbeiten; `D:\Testumgebung\PlanoraCAD-platinen` nur lesen, keinen Elektronik-Code übernehmen.
- WIT `planora:plugin@0.3.0`, `API_VERSION = "0.3"`, `SUPPORTED_APIS = ["0.2", "0.3"]`; 0.1 bleibt ausgesperrt; `wit/plugin.wit` (0.2) wird nicht mehr geändert.
- Grenzen neu: 16 MiB je Aufruf (`draw::MAX_CALL_BYTES`), 1 Mio. Elemente je Arbeitsbereich (`draw::MAX_WORKSPACE_ELEMENTS`), Dialog gesamt 16 MiB; bestehende Grenzen aus Etappe 1/2 bleiben, werden aber **vor** dem Kopieren geprüft.
- Kommentare deutsch; Texte nur über `tr!`/`msg!` mit Schlüsseln in `de.ftl` **und** `en.ftl`; Namen wie in Fusion.
- Jede Taste belegbar (neue Aktionen in `keymap/defaults.rs`, Plug-in-Befehle über `Target::Plugin`); Verhalten wie Fusion.
- Neue Dialoge/Fenster mit `.dock_key(…)` aus `detach::DIALOG_KEYS` (sonst `.fixed()`); Test `dialog_dock_keys` bleibt grün.
- Ein Befehl = ein Rückgängig-Schritt; Abbruch (Esc, Rechtsklick ohne Ergebnis, Werkzeugwechsel, Rückgängig, Tab-Wechsel, Fehler) hinterlässt nichts im Dokument.
- Kein neues Dateiformat: Ebenen, Auswahl und Ansicht stehen nie im `Snapshot`; alte Dateien bytegleich.
- Aufrufe ins Plug-in synchron im Oberflächen-Thread (`CallKind::Ui`, 200 ms), kein Arbeits-Thread.
- Tests: `CARGO_INCREMENTAL=0` und `CARGO_PROFILE_DEV_DEBUG=0` (PowerShell: `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`); nie echtes Netz/AppData.
- fmt unter Windows je Crate: `cargo fmt -p <crate> -- --check` (os error 206); clippy `cargo clippy --workspace --all-targets -- -D warnings`; `cargo deny check` (Plug-ins: im Ordner `plugins/` mit `--config ../deny.toml`).
- Ändert eine Task Quellen unter `plugins/`, läuft `tools/build-plugins.ps1` und die Pakete in `crates/planora-plugin-host/tests/data/` werden mit eingecheckt (Test `sources_match_packages`).
- Kein CI, kein Push; am Ende Windows und WSL (Ubuntu) voll prüfen, danach WSL aufräumen (CLAUDE.md); Handtest nur nach Dennis' Go per Doppelklick, bei 1920×1080; Merge nur auf „bitte mergen“.
- Commit je Task: `Plug-ins Etappe 3 Task N: <Titel>` mit letzter Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; nach jeder Task Vault-Notiz (`D:\Vault\Vault\Projekte\PlanoraCAD\`, verlinkt in `PlanoraCAD.md`).

## Review Focus

1. **0.2 bricht still:** Das unveränderte Paket `beispiel-hallo` 0.2.0 läuft über die Umwandlung 0.2 → 0.3 durch Dialog, Datei-Dialog, Dokument-Transaktion und Baum; ein Feld, das bei der Umwandlung verloren geht, fiele nur im Handtest auf. Test `hallo_0_2_full_roundtrip` (Task 1).
2. **Speicher vor der Prüfung:** Ein Aufruf mit einer Liste aus Millionen Einträgen auf denselben Text, ein 2-GB-Text, ein Riesenbaum oder ein Canvas-Kopf mit 10 Mio. Elementen legt im Programm nicht mehr an als Grenze plus 1 MiB. Test mit zählendem Allokator `peak_stays_below_limit` (Task 3) und `canvas_header_count_checked_before_alloc` (Task 5).
3. **Reste nach Fehler im Werkzeug oder Ziehen:** Ein Plug-in, das in `on-canvas` eine Transaktion öffnet und dann abstürzt oder einen Fehler meldet, hinterlässt kein Dokument-Delta, keinen Rückgängig-Schritt, kein laufendes Werkzeug und keine versetzt gezeichnete Auswahl. Tests `tool_error_leaves_nothing` (Task 9) und `drag_failure_snaps_back` (Task 11).
4. **Zusammenfassen der Bewegungen:** In einem Bild mit mehreren Bewegungen, Drücken und Loslassen gehen `pointer-down`/`pointer-up` in Reihenfolge und vor genau einer zusammengefassten Bewegung hinaus; ohne Werkzeug und ohne `want-hover` gibt es keinen `pointer-move`-Aufruf. Test `moves_coalesce_after_discrete` und `no_moves_without_tool_or_hover` (Task 9).
5. **Tasten in Arbeitsbereichen:** Zwei Arbeitsbereiche mit derselben Taste für verschiedene Befehle sind kein Konflikt, ein Befehl ohne Arbeitsbereich gegen einen mit schon; eine belegte Taste während eines Werkzeugs startet den Befehl und beendet das Werkzeug mit `switched`, nur unbelegte gehen als `key` ans Plug-in. Tests `scoped_commands_share_keys` (Task 10) und `bound_key_ends_tool` (Task 10).

---

### Task 1: Vertrag 0.3 und zwei Welten im Host

**Files:** Create `crates/planora-plugin-api/wit-0.3/plugin.wit`, `crates/planora-plugin-host/src/compat.rs`; Modify `crates/planora-plugin-api/src/lib.rs`, `crates/planora-plugin-host/src/{bindings.rs,runtime.rs,lib.rs}`, `crates/planora-i18n/languages/{de,en}.ftl` (`plugin-api-mismatch`), `plugins/test-faelle/{plugin.toml,src/lib.rs}` (auf 0.3, Stub-Exporte), `crates/planora-plugin-host/tests/data/test-faelle.*`; Test `crates/planora-plugin-host/tests/runtime.rs`

**Interfaces – Produces:**
- `planora_plugin_api::{API_VERSION = "0.3", SUPPORTED_APIS: &[&str] = &["0.2", "0.3"], WIT (wit-0.3), WIT_0_2 (wit)}`.
- WIT 0.3 = 0.2 plus (in `types`):
  ```wit
  record command { id: string, label-key: string, icon: option<string>, shortcut: option<string>, workspace: option<string> }
  record toolbar-group { id: string, label-key: string, buttons: list<string>, more: list<string> }
  record workspace { id: string, label-key: string, icon: option<string>, toolbar: list<toolbar-group> }
  record registration { commands: list<command>, workspaces: list<workspace> }
  enum color-role { foreground, muted, selection, highlight, grid, warning, error }
  variant layer-color { role(color-role), rgba(u32) }
  record layer-info { id: string, label-key: string, order: s32, visible: bool, selectable: bool, color: layer-color }
  flags modifiers { shift, ctrl, alt }
  enum mouse-button { none, left, middle, right }
  enum snap-kind { none, grid, point }
  record pointer { pos: tuple<f64, f64>, raw: tuple<f64, f64>, snap: snap-kind, button: mouse-button, mods: modifiers }
  record key-event { key: string, mods: modifiers }
  record view-info { min: tuple<f64, f64>, max: tuple<f64, f64>, px-per-mm: f64 }
  enum tool-end { escape, context, switched, cancelled }
  variant canvas-event {
    pointer-move(pointer), pointer-down(pointer), pointer-up(pointer), key(key-event), escape,
    context(pointer), selection-changed(list<u64>), drag-finished(tuple<list<u64>, f64, f64>),
    tool-ended(tool-end), workspace-activated, workspace-deactivated, view-changed(view-info),
  }
  // field-kind bekommt zusätzlich: preview(tuple<u32, list<u8>>)   (Höhe in Punkten, Zeichenbytes)
  ```
  ```wit
  interface canvas {
    use types.{layer-info};
    upsert: func(workspace: string, layer: string, elements: list<u8>) -> result<_, string>;
    remove: func(workspace: string, layer: string, ids: list<u8>) -> result<_, string>;
    clear-layer: func(workspace: string, layer: string) -> result<_, string>;
    set-layers: func(workspace: string, layers: list<layer-info>) -> result<_, string>;
    set-snap-points: func(workspace: string, layer: string, points: list<u8>) -> result<_, string>;
    set-drag-layer: func(workspace: string, ids: list<u8>) -> result<_, string>;
    set-selection: func(workspace: string, ids: list<u8>) -> result<_, string>;
    set-cursor-hint: func(text-key: string);
    fit-view: func(workspace: string);
    set-grid: func(workspace: string, spacing: f64) -> result<_, string>;
    want-hover: func(workspace: string, on: bool);
    begin-tool: func(workspace: string) -> result<_, string>;
    end-tool: func(workspace: string);
  }
  world plugin { … wie 0.2 …; import canvas;
    export on-canvas: func(workspace: string, e: canvas-event) -> result<_, string>;
    export workspace-tree: func(workspace: string) -> list<tree-node>;
    export on-workspace-tree: func(workspace: string, node: string, e: tree-event); }
  ```
  Kennungen Plug-in→Programm (`remove`, `set-drag-layer`, `set-selection`) gehen als Bytes (`draw::write_ids`) mit Grenze; Programm→Plug-in (`selection-changed`, `drag-finished`) bleiben `list<u64>`.
  `escape` und `context` kommen nur ohne laufendes Werkzeug; mit Werkzeug endet es mit genau einem `tool-ended`.
- `bindings::{v0_2, v0_3}` (zwei `bindgen!`-Läufe, Pfade `../planora-plugin-api/wit` und `../planora-plugin-api/wit-0.3`); die öffentlichen Typen in `runtime` sind die 0.3-Typen (bisherige `pub use`-Liste plus `CanvasEvent, Pointer, Modifiers, MouseButton, SnapKind, KeyEvent, ToolEnd, ViewInfo, LayerInfo, LayerColor, ColorRole, Workspace, ToolbarGroup`).
- `pub enum ApiVersion { V0_2, V0_3 }`; `Engine::check_api(m: &Manifest) -> Result<ApiVersion, PluginError>`; Meldung `plugin-api-mismatch` mit `have = "0.2, 0.3"` (aus `SUPPORTED_APIS.join(", ")`).
- `Instance` hält `enum Welt { V2(v0_2::Plugin), V3(v0_3::Plugin) }`; `State` setzt die Host-Traits beider Welten um (für 0.3 auch `canvas::Host` als Stub, der `Err(unavailable())` liefert; Task 5 füllt ihn), die 0.2-Fassung wandelt über `compat.rs` (`impl From<v0_2::…> for v0_3::…` und zurück für `HostInfo, DialogEvent, RequestResult, DocumentEvent, Section, SketchInfo, Profile, TreeEvent`) und ruft denselben Code. 0.2-Registrierung ⇒ `workspaces: vec![]`, `command.workspace: None`.
- Neue `Instance`-Aufrufe (bei 0.2 ohne Wirkung `Ok`/leer): `on_canvas(&mut self, workspace: &str, e: &CanvasEvent) -> Result<(), PluginError>` (`CallKind::Ui`), `workspace_tree(&mut self, workspace: &str) -> Result<Vec<TreeNode>, PluginError>`, `on_workspace_tree(&mut self, workspace: &str, node: &str, e: TreeEvent) -> Result<(), PluginError>`.
- `HostInfo.api_version` = die Fassung, mit der die Instanz gebunden ist.

**Consumes:** —

- [ ] **Step 1: Failing Tests** (`planora-plugin-api/src/lib.rs`, `tests/runtime.rs`):
  ```rust
  #[test] fn wit_0_3_names_the_package() {
      assert!(WIT.starts_with("package planora:plugin@0.3.0;"));
      assert!(WIT_0_2.starts_with("package planora:plugin@0.2.0;"));
      assert!(WIT.contains("interface canvas") && WIT.contains("export on-canvas"));
      assert_eq!(SUPPORTED_APIS, &["0.2", "0.3"]);
  }
  #[test] fn hallo_0_2_full_roundtrip() {
      // beispiel-hallo (api 0.2): init, Dialog öffnen, ok, Meldung; Felder und Texte gleich wie bisher
      let (mut i, host) = starten("beispiel-hallo", &Engine::new().unwrap());
      let r = i.init(info("de")).unwrap();
      assert!(r.workspaces.is_empty());
      assert!(r.commands.iter().all(|c| c.workspace.is_none()));
      i.run_command("hallo").unwrap();
      let d = host.0.lock().unwrap().dialoge[0].clone();
      assert_eq!(d.fields.len(), 2);
      i.handle_dialog(&d.id, DialogEvent::Ok(vec![/* wie hallo_dialog_roundtrip */])).unwrap();
      assert!(host.0.lock().unwrap().meldungen.iter().any(|(_, t)| t.contains("Hallo")));
  }
  #[test] fn faelle_0_3_loads() { let (mut i, _) = starten("test-faelle", &Engine::new().unwrap());
      assert!(i.init(info("de")).is_ok()); }
  #[test] fn api_version_mismatch() {   // ersetzt den alten Test (der 0.3 als falsch erwartete)
      for wanted in ["0.1", "0.4", "1.0"] {
          let (mut m, p) = laden("beispiel-hallo"); m.api = wanted.into();
          let Err(PluginError::Load(t)) = Engine::new().unwrap()
              .instantiate(&m, &p.wasm, &p.languages, Box::new(FakeHost::default())) else { panic!() };
          assert!(t.contains(wanted) && t.contains("0.2, 0.3"), "{t}");
      }
  }
  #[test] fn zero_two_has_no_canvas() { let (mut i, _) = starten("beispiel-hallo", &Engine::new().unwrap());
      assert_eq!(i.on_canvas("x", &CanvasEvent::Escape), Ok(()));
      assert_eq!(i.workspace_tree("x"), Ok(vec![])); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-api; cargo test -p planora-plugin-host --test runtime` → FAIL (Konstanten, Typen, `check_api` fehlen).
- [ ] **Step 3: Implement** WIT-Datei, `bindings.rs` mit zwei Modulen, `compat.rs`, `check_api` über `SUPPORTED_APIS`, `instantiate_component` je `ApiVersion` mit eigenem `Linker` (`v0_2::Plugin::add_to_linker` bzw. `v0_3::Plugin::add_to_linker`), `Welt`-Verzweigung in allen `Instance`-Methoden. `test-faelle` auf `wit-0.3` und `api = "0.3"`, `Command { …, workspace: None }`, neue Exporte als Stubs (`Ok(())`, `vec![]`); `tools/build-plugins.ps1`; `beispiel-hallo` und sein Paket bleiben unangetastet.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-plugin-host` → PASS (auch `sources_match_packages`).
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 1: Vertrag 0.3, Host lädt 0.2 und 0.3`.

### Task 2: Zeichenbefehle als Bytes (`planora_plugin_api::draw`)

**Files:** Create `crates/planora-plugin-api/src/draw.rs`; Modify `crates/planora-plugin-api/src/lib.rs` (`pub mod draw;`); Test im Modul (`#[cfg(test)] mod tests`)

**Interfaces – Produces** (reiner Rust-Code ohne Abhängigkeit, auch für Plug-ins über `path`):
- Konstanten: `FORMAT_VERSION: u16 = 1`, `MAX_CALL_BYTES: usize = 16 << 20`, `MAX_WORKSPACE_ELEMENTS: usize = 1_000_000`, `MAX_TEXT_BYTES: usize = 4 << 10`, `MAX_PATH_BYTES: usize = 256`, `MIN_ELEMENT_BYTES: usize = 48`.
- Kopf (8 Bytes, LE): Kennung `[u8; 2]` (`b"PD"` Elemente, `b"PI"` Kennungen, `b"PP"` Punkte), `u16` Formatversion, `u32` Anzahl.
- Element: `u64` Kennung (0 = nicht wählbar), `u8` Art (1 Linie, 2 Polylinie, 3 Bogen, 4 Kreis, 5 Fläche, 6 Text, 7 Bild), Stil 15 Bytes (Farbe `u8` Art 0 Rolle/1 RGBA/2 Ebenenfarbe + `u32`; Breite `f32`; Schalter `u8`: Bit 0 Breite in Bildschirmpunkten, Bit 1 gestrichelt, Bit 2 gefüllt; Füllfarbe 5 Bytes), Geometrie in `f64` mm, y nach oben; Bogen gegen den Uhrzeigersinn in Grad; Polylinie `u8` geschlossen + `u32` n + Punkte; Fläche `u32` Ringe, je `u32` n + Punkte (erster Ring außen); Text Lage, `f32` Höhe, `u8` Schalter (Bit 0 Höhe in Bildschirmpunkten), `u8` Ausrichtung 0–8, `f32` Drehung, `u32` Länge + UTF-8; Bild `u32` Länge + Pfad im Paket, Ecke, Größe.
- Typen: `pub enum ColorRole { Foreground, Muted, Selection, Highlight, Grid, Warning, Error }`, `pub enum Color { Role(ColorRole), Rgba([u8; 4]), Layer }`, `pub enum Units { World, Screen }`, `pub struct Style { pub color: Color, pub width: f32, pub width_units: Units, pub dashed: bool, pub fill: Option<Color> }`, `pub enum Align { TopLeft, Top, TopRight, Left, Center, Right, BottomLeft, Bottom, BottomRight }`, `pub enum Geometry { Line { a, b }, Polyline { points: Vec<[f64; 2]>, closed: bool }, Arc { center, radius, start_deg, end_deg }, Circle { center, radius }, Area { outer: Vec<[f64; 2]>, holes: Vec<Vec<[f64; 2]>> }, Text { at, text: String, height: f32, height_units: Units, align: Align, rotation_deg: f32 }, Image { path: String, min: [f64; 2], size: [f64; 2] } }`, `pub struct Element { pub id: u64, pub style: Style, pub geometry: Geometry }`; `Element::bounds(&self) -> [[f64; 2]; 2]` (Text und Bildschirmbreiten ohne Rand).
- `pub enum DrawError { Truncated, BadMagic, BadVersion(u16), UnknownKind(u8), BadColor(u8), TooMany { count: u64, max: usize }, TooLarge { len: usize, max: usize }, NotFinite, TooFewPoints, TextTooLong, BadUtf8, TrailingBytes }` (+ `Display` deutsch, kein `tr!`: Crate ohne Abhängigkeit; der Host übersetzt).
- `pub struct Writer` mit `new() -> Writer`, `push(&mut self, e: &Element)`, `finish(self) -> Vec<u8>`; `pub fn read_elements(bytes: &[u8], max: usize) -> Result<Vec<Element>, DrawError>`; `pub fn write_ids(ids: &[u64]) -> Vec<u8>`, `pub fn read_ids(bytes: &[u8], max: usize) -> Result<Vec<u64>, DrawError>`; `pub fn write_points(p: &[[f64; 2]]) -> Vec<u8>`, `pub fn read_points(bytes: &[u8], max: usize) -> Result<Vec<[f64; 2]>, DrawError>`.
- Harte Zähler: zuerst `bytes.len() <= MAX_CALL_BYTES`, dann Anzahl ≤ `max` **und** ≤ `(len − 8) / MIN_ELEMENT_BYTES`, erst danach `Vec::with_capacity`; jede innere Länge (Punkte, Ringe, Text) vor dem Lesen gegen die restlichen Bytes; nicht-endliche Zahlen, Radius ≤ 0, Polylinie < 2, Ring < 3 Punkte ⇒ Fehler; übrige Bytes am Ende ⇒ `TrailingBytes`.

**Consumes:** —

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn roundtrip_every_kind() { let els = alle_arten(); // je Art ein Element, Kennungen 1..=7
      assert_eq!(read_elements(&Writer::from(&els).finish(), 100).unwrap(), els); }
  #[test] fn header_count_is_checked_before_alloc() {
      let mut b = Writer::new().finish(); b[4..8].copy_from_slice(&10_000_000u32.to_le_bytes());
      assert!(matches!(read_elements(&b, MAX_WORKSPACE_ELEMENTS), Err(DrawError::TooMany { .. })));
      b.extend([0u8; 64]);                       // 64 Bytes können höchstens 1 Element sein
      assert!(matches!(read_elements(&b, MAX_WORKSPACE_ELEMENTS), Err(DrawError::TooMany { .. })));
  }
  #[test] fn inner_lengths_bounded() { let b = polylinie_mit_laenge(u32::MAX);
      assert_eq!(read_elements(&b, 10), Err(DrawError::Truncated)); }
  #[test] fn too_large_call() { assert!(matches!(read_elements(&vec![0; MAX_CALL_BYTES + 1], 1),
      Err(DrawError::TooLarge { .. }))); }
  #[test] fn rejects_bad_values() {
      for (b, e) in [(mit_nan(), DrawError::NotFinite), (art(99), DrawError::UnknownKind(99)),
                     (text_von(MAX_TEXT_BYTES + 1), DrawError::TextTooLong), (mit_rest(), DrawError::TrailingBytes),
                     (version(2), DrawError::BadVersion(2)), (kennung(*b"PI"), DrawError::BadMagic)] {
          assert_eq!(read_elements(&b, 100), Err(e)); }
  }
  #[test] fn every_prefix_fails_cleanly() { let b = Writer::from(&alle_arten()).finish();
      for n in 0..b.len() { assert!(read_elements(&b[..n], 100).is_err()); } }
  #[test] fn ids_and_points_roundtrip() { assert_eq!(read_ids(&write_ids(&[1, 2, u64::MAX]), 3).unwrap(), [1, 2, u64::MAX]);
      assert!(read_ids(&write_ids(&[1, 2]), 1).is_err());
      assert_eq!(read_points(&write_points(&[[0.5, -1.0]]), 1).unwrap(), [[0.5, -1.0]]); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-api` → FAIL.
- [ ] **Step 3: Implement** `draw.rs` wie oben (`Writer::from(&[Element])` als Bequemlichkeit). Kein `unsafe`, kein `std`-Zugriff außer `Vec`/`String`.
- [ ] **Step 4: Run** → PASS; zusätzlich `cargo build -p planora-plugin-api --target wasm32-wasip2` (das Modul muss für Plug-ins bauen).
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 2: Zeichenbefehle als Bytes`.

### Task 3: Speicherlücke der 0.2-Aufrufe schließen

**Files:** Create `crates/planora-plugin-host/src/raw.rs`, `crates/planora-plugin-host/tests/grenzen_speicher.rs`; Modify `crates/planora-plugin-host/src/{runtime.rs,lib.rs,services.rs}`, `plugins/test-faelle/src/lib.rs`, `plugins/test-faelle/languages/{de,en}.ftl`, Pakete in `tests/data/`; `docs/superpowers/offene-punkte.md` (Lücke als geschlossen markieren, mit Weg je Stelle)

**Interfaces – Produces:**
- `raw.rs`: rohe Gegenstücke mit `#[derive(ComponentType, Lift)] #[component(record|variant)]` und Feldern `WasmStr`/`WasmList<…>`: `RawDialog { id, title_key, fields: WasmList<RawField> }`, `RawField`, `RawFieldKind` (inkl. `Preview(u32, WasmList<u8>)` für 0.3), `RawOption`, `RawColumn`, `RawRow`, `RawFilter { label_key: WasmStr, extensions: WasmList<WasmStr> }`, `RawTreeNode { id, parent: Option<WasmStr>, label, icon: Option<WasmStr>, visible: Option<bool>, commands: WasmList<WasmStr> }`, `RawSection { schema: u32, bytes: WasmList<u8> }`. Sie passen strukturell auf beide Welten (Typprüfung nach Feldnamen und Form).
- `raw::Budget { left: usize }` mit `fn take(&mut self, n: usize) -> Result<(), String>`; `raw::lift_dialog(store, &RawDialog, budget) -> Result<Dialog, String>` prüft Feldzahl (`MAX_FIELDS`), Optionen (`MAX_OPTIONS`), Zeilen/Spalten (`MAX_TABLE_ROWS`, `MAX_TABLE_COLUMNS`), je Text `MAX_DIALOG_STRING` und Summe `MAX_DIALOG_BYTES = 16 << 20` **bevor** ein Text kopiert wird (`WasmStr::len`, dann `to_str`); `raw::lift_tree(store, WasmList<RawTreeNode>) -> Result<Vec<TreeNode>, String>` mit `MAX_TREE_NODES`, `MAX_TREE_STRING`, `MAX_TREE_COMMANDS` (Tiefe/Eltern wie `check_tree` danach); `raw::lift_registration(store, &RawRegistration) -> Result<Registration, String>` (Befehle, Arbeitsbereiche, Gruppen, Knöpfe mit den Grenzen aus Task 4 vor dem Kopieren) und `raw::error_text(store, &WasmStr) -> String` (Fehlertexte aus `result<_, string>`, gekürzt auf `MAX_ERROR_TEXT` vor dem Kopieren); `raw::bytes(store, &WasmList<u8>, max) -> Result<Vec<u8>, String>`; `raw::text_clipped(store, &WasmStr, max) -> String` (kürzt vor dem Kopieren, wie `clip`).
- Bindung: nach `add_to_linker` mit `linker.allow_shadowing(true)` je Welt überschreiben (`linker.instance("planora:plugin/ui@0.2.0")?.func_wrap(…)` bzw. `@0.3.0`): `log.write`, `ui.message`, `ui.open-dialog`, `ui.choose-file`, `document.set`, `files.write`, `folder.write`. Lässt sich ein bestehender Name nicht überschreiben, diese Schnittstellen statt über `add_to_linker` ganz von Hand definieren (`bindgen!`-Option `only_interfaces`/Ausschluss) – Ergebnis zählt, nicht der Weg.
- Export `tree` (beide Welten) und `workspace-tree` (0.3) über `instance.get_typed_func::<(), (WasmList<RawTreeNode>,)>` bzw. `<(&str,), …>` statt `call_tree`; danach `post_return`.
- Der `ResourceLimiter`-Weg aus der Spec entfällt: Er zählt nur Speicher und Tabellen des Plug-ins, nicht die Kopien im Programm (siehe `offene-punkte.md`).

**Consumes:** Task 1 (`Welt`, Linker je Welt, `test-faelle` auf 0.3).

- [ ] **Step 1: Failing Tests** in `tests/grenzen_speicher.rs` (eigene Testdatei, damit der zählende Allokator nur hier gilt; Tests laufen hinter einem `Mutex` nacheinander):
  ```rust
  #[global_allocator] static ZAEHLER: Zaehler = Zaehler;      // aktuelle und höchste Bytes (Atomics)
  fn spitze(f: impl FnOnce()) -> usize { ZAEHLER.reset_peak(); let a = ZAEHLER.now(); f(); ZAEHLER.peak() - a }
  const REST: usize = 1 << 20;
  #[test] fn peak_stays_below_limit() {
      let (mut inst, _host) = faelle_gestartet();                 // Instanz und init vor dem Messen
      for (befehl, grenze) in [("riesenliste", 16 << 20), ("riesentext", 4 << 10),
                               ("riesenbaum", 10_000 * 512), ("riesen-bytes", 64 << 20),
                               ("riesenfilter", 16 * 1024)] {
          let s = spitze(|| { let _ = inst.run_command(befehl); });
          assert!(s < grenze + REST, "{befehl}: {s} Bytes");
      }
  }
  #[test] fn two_gb_text_is_refused() { let (mut inst, _) = faelle_gestartet();
      let s = spitze(|| assert!(inst.run_command("zwei-gb-text").is_err()));
      assert!(s < REST, "{s}"); }
  #[test] fn huge_tree_is_refused_before_copy() { let (mut inst, _) = faelle_gestartet();
      inst.run_command("riesenbaum-an").unwrap();                // tree() liefert danach 2 Mio. Knoten
      let mut r = Ok(vec![]); let s = spitze(|| r = inst.tree());
      assert!(r.is_err() && s < REST, "{s}"); }
  ```
  Die Fälle in `test-faelle` bauen die Riesenwerte ohne eigenen Speicher dafür: alle Einträge teilen sich über `String::from_raw_parts` in `ManuallyDrop` einen Text (nie freigegeben); `zwei-gb-text` gibt eine Länge von 2³¹ an einer gültigen Adresse an. Unit-Tests in `raw.rs`: `budget_counts_before_copy` (Budget 10, Texte 6+6 ⇒ zweiter `Err`, nichts kopiert), bestehende `grenzen`-Tests bleiben.
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test grenzen_speicher` → FAIL (Spitzen im GB-Bereich bzw. Befehle unbekannt).
- [ ] **Step 3: Implement** `raw.rs`, Überschreiben im Linker, roher `tree`-Aufruf; `check_dialog`, `check_file_dialog`, `check_tree`, `check_size` bleiben als zweite Prüfung auf den fertigen Werten. Fälle in `test-faelle` (+ Texte de/en), Pakete neu bauen.
- [ ] **Step 4: Run** `cargo test -p planora-plugin-host` und `cargo test -p planora-app --test plugin_dialog --test plugin_tree --test plugin_files --test plugin_document` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 3: Grenzen vor dem Kopieren`.

### Task 4: Anmeldung der Arbeitsbereiche

**Files:** Modify `crates/planora-plugin-host/src/lib.rs` (`check_registration`, `PluginCommand`, neuer `PluginWorkspace`, Mailbox-Feld `workspaces`), `crates/planora-i18n/languages/{de,en}.ftl`, `plugins/test-faelle/src/lib.rs` (Arbeitsbereich `pruef`), Pakete; Tests `lib.rs` (`mod grenzen`), `crates/planora-plugin-host/tests/host.rs`

**Interfaces – Produces:**
- Grenzen: `MAX_WORKSPACES = 8`, `MAX_TOOLBAR_GROUPS = 16`, `MAX_GROUP_BUTTONS = 32` (sichtbar plus `more`), Strings ≤ `MAX_COMMAND_STRING`; Kennung eines Arbeitsbereichs nicht leer, nur `[a-z0-9-]`, eindeutig; jeder Knopf nennt einen angemeldeten Befehl; `command.workspace` nennt einen angemeldeten Arbeitsbereich; ein Knopf eines Befehls mit fremdem `workspace` ist ein Fehler.
- `check_registration(r: &Registration) -> Result<(), PluginError>` mit neuen Schlüsseln `plugin-too-many-workspaces`, `plugin-workspace-invalid` (`$id`, `$reason`).
- `pub struct PluginWorkspace { pub plugin: String, pub id: String, pub label: String, pub icon: Option<String>, pub toolbar: Vec<PluginToolbarGroup> }`, `pub struct PluginToolbarGroup { pub id: String, pub label: String, pub buttons: Vec<String>, pub more: Vec<String> }` (Befehls-Kennungen im Plug-in); `PluginHost::workspaces(&self) -> Vec<PluginWorkspace>` (nur laufende Plug-ins, Reihenfolge: Plug-in-Kennung, dann Anmeldung).
- `PluginCommand` bekommt `pub workspace: Option<String>`.
- Mailbox kennt die angemeldeten Arbeitsbereiche (`workspaces: BTreeSet<String>`, nach `init` gesetzt) für die Prüfung der Canvas-Aufrufe in Task 5.

**Consumes:** Task 1 (`Registration`, `Workspace`, `ToolbarGroup`).

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn registration_checks_workspaces() {
      assert!(check_registration(&anmeldung(&["a", "b"])).is_ok());
      for kaputt in [anmeldung(&["a", "a"]), anmeldung(&[""]), anmeldung(&["Groß"]),
                     anmeldung(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]), mit_knopf("a", "gibt-es-nicht"),
                     mit_befehl_in("c"), mit_gruppen("a", 17), mit_knoepfen("a", 33)] {
          assert!(matches!(check_registration(&kaputt), Err(PluginError::Load(_))));
      }
  }
  #[test] fn host_lists_workspaces() {        // tests/host.rs, test-faelle meldet "pruef" an
      let (h, _p) = gestartet("faelle", &["test-faelle"]);
      let w = h.workspaces();
      assert_eq!(w.len(), 1); assert_eq!((w[0].plugin.as_str(), w[0].id.as_str()), ("planora.test-faelle", "pruef"));
      assert!(h.commands().iter().any(|c| c.workspace.as_deref() == Some("pruef")));
      assert!(gestartet("hallo", &["beispiel-hallo"]).0.workspaces().is_empty());
  }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host grenzen; cargo test -p planora-plugin-host --test host` → FAIL.
- [ ] **Step 3: Implement** wie oben; `test-faelle` meldet `pruef` mit Gruppe „Prüfen“ (Befehle `fl-werkzeug`, `fl-zeichnen`) an, Befehle mit `workspace: Some("pruef")`.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 4: Arbeitsbereiche anmelden`.

### Task 5: Canvas-Aufrufe und Ereignisse im Host

**Files:** Create `crates/planora-plugin-host/src/canvas.rs`; Modify `crates/planora-plugin-host/src/{runtime.rs,lib.rs,services.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`, `plugins/test-faelle/src/lib.rs`, Pakete; Tests `crates/planora-plugin-host/tests/canvas.rs`, `tests/grenzen_speicher.rs`

**Interfaces – Produces:**
- `pub enum CanvasCall { Upsert { workspace: String, layer: String, elements: Vec<draw::Element> }, Remove { workspace, layer, ids: Vec<u64> }, ClearLayer { workspace, layer }, SetLayers { workspace, layers: Vec<LayerInfo> }, SetSnapPoints { workspace, layer, points: Vec<[f64; 2]> }, SetDragLayer { workspace, ids: Vec<u64> }, SetSelection { workspace, ids: Vec<u64> }, SetCursorHint { text: Option<String> }, FitView { workspace }, SetGrid { workspace, spacing: f64 }, WantHover { workspace, on: bool }, BeginTool { workspace }, EndTool { workspace } }` (Felder `String`).
- `HostCalls::canvas(&mut self, call: CanvasCall) -> Result<(), String>` (Vorgabe: `Err(unavailable())`); `HostServices::canvas(&mut self, plugin: &str, call: CanvasCall) -> Result<(), String>` (Vorgabe ebenso). Der Recorder prüft den Arbeitsbereich gegen `Mailbox::workspaces` (`plugin-canvas-unknown-workspace`) und reicht über `services` weiter; erlaubt auch in Lese-Aufrufen (Zwischenspeicher, kein Dokument).
- `canvas::Host` für `State` (0.3): Bytes roh als `WasmList<u8>`, Länge gegen `MAX_CALL_BYTES` vor dem Kopieren, dann `draw::read_elements(…, MAX_WORKSPACE_ELEMENTS)` bzw. `read_ids`/`read_points`; `set-layers` roh mit höchstens `MAX_LAYERS = 64`; `set-cursor-hint` wird wie `document.begin` in der Sprache übersetzt; Fehlertexte über `tr!("plugin-canvas-bad-bytes", error = …)`. Die Zeit in den Diensten zählt nicht zur Frist (`dienst`).
- `PluginHost::canvas_event(&mut self, plugin: &str, workspace: &str, e: CanvasEvent, mode: CanvasMode) -> Result<(), PluginError>` mit `pub enum CanvasMode { Write, ReadOnly }` (`ReadOnly` für `tool-ended(cancelled)`); `PluginHost::workspace_tree(&mut self, plugin: &str, workspace: &str) -> Result<Vec<TreeNode>, PluginError>`, `PluginHost::workspace_tree_event(&mut self, plugin: &str, workspace: &str, node: &str, e: TreeEvent)`.
- Messung je Slot: `CanvasStats` (Ring der letzten 64 `on-canvas`-Dauern ohne Dienstzeit); Mittel > 8 ms ⇒ einmal je Instanz `HostEvent::Log { level: Warning, text: tr!("plugin-canvas-slow", plugin, ms, limit = 8) }` (Schwelle als eigenes Argument `limit`, Text enthält „8 ms“ unabhängig vom Messwert `ms`).

**Consumes:** Task 2 (`draw::*`), Task 3 (`raw::bytes`, Linker-Überschreiben), Task 4 (`Mailbox::workspaces`).

- [ ] **Step 1: Failing Tests** (`tests/canvas.rs`, Fake-Dienste zeichnen `CanvasCall`s auf; `test-faelle` antwortet auf Befehle und Ereignisse in `pruef`):
  ```rust
  #[test] fn upsert_reaches_services() { let (mut h, rec) = faelle_mit_diensten();
      h.run_command("planora.test-faelle", "fl-zeichnen");                // 3 Elemente in Ebene "a"
      let c = rec.calls();
      assert!(matches!(&c[..], [CanvasCall::Upsert { workspace, layer, elements }]
          if workspace == "pruef" && layer == "a" && elements.len() == 3)); }
  #[test] fn broken_bytes_are_an_error_not_a_failure() { let (mut h, rec) = faelle_mit_diensten();
      h.run_command("planora.test-faelle", "fl-kaputt");
      assert!(rec.calls().is_empty());
      assert!(meldungen(&h.poll()).iter().any(|t| t.contains("Zeichenbefehle")));
      assert_eq!(state(&h, FAELLE), EntryState::Running); }
  #[test] fn unknown_workspace_refused() { … "fl-fremd" … assert!(rec.calls().is_empty()); }
  #[test] fn pointer_down_echo() { let (mut h, rec) = faelle_mit_diensten();
      h.canvas_event(FAELLE, "pruef", CanvasEvent::PointerDown(zeiger(1.0, 2.0)), CanvasMode::Write).unwrap();
      assert!(matches!(&rec.calls()[..], [CanvasCall::Upsert { elements, .. }] if elements[0].bounds()[0] == [1.0, 2.0])); }
  #[test] fn canvas_event_deadline() { let (mut h, _) = faelle_mit_diensten();
      h.run_command(FAELLE, "fl-endlos-an");
      assert_eq!(h.canvas_event(FAELLE, "pruef", CanvasEvent::Escape, CanvasMode::Write), Err(PluginError::Timeout));
      assert!(matches!(state(&h, FAELLE), EntryState::Failed(_))); }
  #[test] fn slow_plugin_logged_once() { let (mut h, _) = faelle_mit_diensten();
      h.run_command(FAELLE, "fl-langsam-an");                            // on-canvas wartet 10 ms
      for _ in 0..130 { h.canvas_event(FAELLE, "pruef", CanvasEvent::PointerMove(zeiger(0.0, 0.0)), CanvasMode::Write).unwrap(); }
      assert_eq!(logs(&h.poll()).iter().filter(|t| t.contains("8 ms")).count(), 1); }
  #[test] fn read_only_event_cannot_commit() { … tool-ended(cancelled) mit CanvasMode::ReadOnly;
      test-faelle versucht document.begin/commit ⇒ Fakedienst sieht kein commit }
  // tests/grenzen_speicher.rs:
  #[test] fn canvas_header_count_checked_before_alloc() { let (mut inst, _) = faelle_gestartet();
      let s = spitze(|| { let _ = inst.run_command("fl-zehn-mio"); });  // Kopf 10 Mio., 16 MiB Bytes
      assert!(s < (16 << 20) + REST, "{s}"); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test canvas --test grenzen_speicher` → FAIL.
- [ ] **Step 3: Implement** wie oben; `test-faelle`: Befehle `fl-zeichnen`, `fl-kaputt`, `fl-fremd`, `fl-zehn-mio`, `fl-endlos-an`, `fl-langsam-an`, `fl-werkzeug` (startet `begin-tool`, Vorschau-Ebene `vorschau`, beim zweiten `pointer-down` ein `begin`/`set`/`commit`), `fl-fehler-an` (nächster `pointer-down` öffnet eine Transaktion und bricht mit `panic!` ab), `on-canvas` und `workspace-tree` (ein Knoten je Element).
- [ ] **Step 4: Run** `cargo test -p planora-plugin-host` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 5: Canvas-Aufrufe und Ereignisse`.

### Task 6: Ebenenspeicher je Tab und Arbeitsbereich

**Files:** Create `crates/planora-app/src/canvas/{mod.rs,registry.rs,store.rs}`, `crates/planora-app/src/plugin_canvas.rs`; Modify `crates/planora-app/src/{lib.rs,plugin_document.rs}` (`DocServices` reicht `canvas` an die Brücke), `crates/planora-i18n/languages/{de,en}.ftl`; Tests `crates/planora-app/tests/canvas_store.rs`, `crates/planora-app/tests/canvas_perf.rs` (erster Messtest)

**Interfaces – Produces:**
- `canvas::registry`: `#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)] pub struct WsRef(pub u16)`; `pub fn intern(plugin: &str, workspace: &str) -> WsRef` (Tabelle der Sitzung, nur anhängend, `OnceLock<Mutex<Vec<(String, String)>>>`), `pub fn name(r: WsRef) -> Option<(String, String)>`, `pub fn key(r: WsRef) -> Option<String>` (`"canvas:<plugin>/<workspace>"`).
- `canvas::store`: `pub enum LayerColor { Role(draw::ColorRole), Rgba([u8; 4]) }`, `pub struct LayerInfo { pub id: String, pub label: String, pub order: i32, pub visible: bool, pub selectable: bool, pub color: LayerColor }` (WIT `layer-color` kennt nur Rolle/RGBA, `draw::Color::Layer` nimmt die Ebenenfarbe an; `label` = übersetzter `label-key`, Umwandlung aus dem Host-`LayerInfo` in `CanvasShared::apply`); `pub struct Layer { pub info: LayerInfo, pub elements: BTreeMap<u64, Element>, pub anonymous: Vec<Element>, pub revision: u64 }`; `pub struct CanvasStore { layers: Vec<Layer>, owner: HashMap<u64, usize>, snap: BTreeMap<String, Vec<[f64; 2]>>, pub selection: BTreeSet<u64>, pub drag_layer: Vec<u64>, pub grid_mm: f64, pub hover: bool, pub tool: bool, pub fit_pending: bool, total: usize, pub revision: u64 }`.
- Methoden (jede Änderung erhöht `revision` und die der Ebene): `upsert(&mut self, layer: &str, els: Vec<Element>) -> Result<(), CanvasError>` (ganz oder gar nicht: unbekannte Ebene legt sie mit Vorgaben an; Kennung in anderer Ebene ⇒ `DuplicateId(u64)`; Summe > `MAX_WORKSPACE_ELEMENTS` ⇒ `TooMany`), `remove(&mut self, layer: &str, ids: &[u64])`, `clear_layer(&mut self, layer: &str)`, `set_layers(&mut self, infos: Vec<LayerInfo>)` (Elemente bleiben, Reihenfolge nach `order`), `set_snap_points(&mut self, layer: &str, p: Vec<[f64; 2]>)`, `set_selection(&mut self, ids: &[u64]) -> bool` (nur vorhandene, wählbare, sichtbare; `true` bei Änderung), `set_drag_layer(&mut self, ids: &[u64])`, `bounds(&self) -> Option<[[f64; 2]; 2]>`, `element(&self, id: u64) -> Option<(&Layer, &Element)>`, `len(&self) -> usize`.
- `pub enum CanvasError { DuplicateId(u64), TooMany { max: usize }, BadGrid }` → Text über `msg!`.
- `plugin_canvas`: `#[derive(Clone, Default)] pub struct CanvasShared(Arc<Mutex<CanvasBridge>>)`; `CanvasBridge { active_tab: Option<u64>, stores: HashMap<(u64, WsRef), CanvasStore>, cursor_hint: BTreeMap<String, String> }`; `CanvasShared::apply(&self, plugin: &str, call: CanvasCall) -> Result<(), String>` (Ziel: aktiver Tab), `with_store<T>(&self, tab: u64, w: WsRef, f: impl FnOnce(&mut CanvasStore) -> T) -> T`, `set_active_tab(&self, tab: u64)`, `forget_tab(&self, tab: u64)`. `PluginDocument` bekommt `pub canvas: CanvasShared`; `plugin_document::sync` setzt `active_tab` mit.

**Consumes:** Task 2 (`Element`), Task 5 (`CanvasCall`, `HostServices::canvas`).

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn upsert_replaces_by_id() { let mut s = CanvasStore::default();
      s.upsert("a", vec![linie(1, 0.0), linie(2, 0.0)]).unwrap(); s.upsert("a", vec![linie(1, 5.0)]).unwrap();
      assert_eq!(s.len(), 2); assert_eq!(s.element(1).unwrap().1.bounds()[0][0], 5.0); }
  #[test] fn ids_unique_across_layers() { let mut s = CanvasStore::default(); s.upsert("a", vec![linie(1, 0.0)]).unwrap();
      assert_eq!(s.upsert("b", vec![linie(2, 0.0), linie(1, 0.0)]), Err(CanvasError::DuplicateId(1)));
      assert_eq!(s.len(), 1); }                                        // nichts halb übernommen
  #[test] fn id_zero_is_kept_but_not_selectable() { let mut s = CanvasStore::default();
      s.upsert("a", vec![linie(0, 0.0), linie(0, 1.0)]).unwrap(); assert_eq!(s.len(), 2);
      assert!(!s.set_selection(&[0])); }
  #[test] fn million_limit() { let mut s = CanvasStore::default();
      s.upsert("a", (1..=MAX_WORKSPACE_ELEMENTS as u64).map(|i| punkt(i)).collect()).unwrap();
      assert!(matches!(s.upsert("a", vec![punkt(u64::MAX)]), Err(CanvasError::TooMany { .. }))); }
  #[test] fn selection_filters_hidden_and_locked() { … set_layers(a unsichtbar, b nicht wählbar) …
      s.set_selection(&[1, 2, 3]); assert_eq!(s.selection, BTreeSet::from([3])); }
  #[test] fn stores_are_per_tab() { let c = CanvasShared::default(); let w = intern("p", "a");
      c.set_active_tab(1); c.apply("p", upsert("a", "l", 1)).unwrap();
      c.set_active_tab(2); assert_eq!(c.with_store(2, w, |s| s.len()), 0);
      assert_eq!(c.with_store(1, w, |s| s.len()), 1); }
  #[test] fn registry_is_stable() { assert_eq!(intern("p", "a"), intern("p", "a"));
      assert_eq!(key(intern("p", "b")).unwrap(), "canvas:p/b"); }
  // canvas_perf.rs, #[ignore], nur Release:
  #[test] #[ignore] fn upsert_2000_under_5ms() { let b = Writer::from(&gemischt(2000)).finish();
      let t = Instant::now(); let els = read_elements(&b, MAX_WORKSPACE_ELEMENTS).unwrap();
      let mut s = CanvasStore::default(); s.upsert("a", els).unwrap(); let _ = LayerCache::build(&s, 1.0);
      assert!(t.elapsed() <= Duration::from_millis(5), "{:?}", t.elapsed()); }
  ```
  (Der Messtest in Task 6 endet nach `upsert` und kommt ohne `LayerCache` aus: die Zeile `let _ = LayerCache::build(&s, 1.0);` entfällt; Task 8 ergänzt sie.)
- [ ] **Step 2: Run** `cargo test -p planora-app --test canvas_store` → FAIL.
- [ ] **Step 3: Implement** wie oben; `DocServices::canvas` → `self.canvas.apply(plugin, call)`.
- [ ] **Step 4: Run** → PASS; `cargo test -p planora-app --test plugin_document` grün.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 6: Ebenenspeicher je Tab und Arbeitsbereich`.

### Task 7: Ansicht der Fläche: Transform, Zoom, Gitter, Lineal, Koordinaten

**Files:** Create `crates/planora-app/src/canvas/{xform.rs,paper.rs}`; Modify `crates/planora-app/src/canvas/mod.rs`; Test `crates/planora-app/tests/canvas_view.rs`

**Interfaces – Produces:**
- `#[derive(Clone, Debug, PartialEq)] pub struct CanvasXform { pub px_per_mm: f32, pub center_mm: [f64; 2], pub fit_pending: bool }` (Vorgabe 4 px/mm, Mitte 0, einpassen beim ersten Bild); `to_screen(&self, rect: Rect, p: [f64; 2]) -> Pos2` (y nach oben), `to_world(&self, rect: Rect, p: Pos2) -> [f64; 2]`, `zoom_about(&mut self, rect: Rect, at: Pos2, f: f32)` (Punkt unter dem Zeiger bleibt; `px_per_mm` in `[1e-3, 1e4]`), `pan(&mut self, delta: Vec2)`, `fit(&mut self, rect: Rect, bounds: [[f64; 2]; 2])` (Rand 5 %), `visible(&self, rect: Rect) -> [[f64; 2]; 2]`, `to_tst(&self, rect: Rect, origin: [f64; 2], built_px_per_mm: f32) -> egui::emath::TSTransform` (für Task 8).
- `pub fn input(ui: &egui::Ui, response: &egui::Response, rect: Rect, km: &Keymap, x: &mut CanvasXform) -> bool` (Rad und Pinch über `keymap::mouse::wheel_factor`/`pinch`, Schwenken über `keymap::mouse::pan_2d`; `true` bei Änderung).
- `paper`: `pub fn grid_step(px_per_mm: f32, base_mm: f64) -> f64` (Vielfaches 1/2/5·10ᵏ von `base_mm`, Abstand ≥ 8 px); `pub fn paint_grid(p: &Painter, rect: Rect, x: &CanvasXform, base_mm: f64, col: Color32)`; `pub fn paint_crosshair(p: &Painter, rect: Rect, at: Pos2, col: Color32)`; `pub fn ruler_ticks(x: &CanvasXform, rect: Rect, unit: DisplayUnit) -> Vec<(f32, Option<String>)>` (Lage in px, Beschriftung je großem Strich; Zoll mit Schritten 1/2/5·10ᵏ in Zoll); `pub fn coords_text(p: [f64; 2], unit: DisplayUnit) -> String` (über `tr!("canvas-coords", x, y, unit)`).
- Farben über `theme` (Rollen wie `draw::ColorRole`, hell/dunkel): `pub fn role_color(role: ColorRole, dark: bool) -> Color32` in `canvas/mod.rs`.

**Consumes:** —

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn world_screen_roundtrip_y_up() { let x = CanvasXform { px_per_mm: 2.0, center_mm: [10.0, 5.0], fit_pending: false };
      let r = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
      assert_eq!(x.to_screen(r, [10.0, 5.0]), pos2(200.0, 150.0));
      assert!(x.to_screen(r, [10.0, 6.0]).y < 150.0);
      let w = x.to_world(r, pos2(37.0, 91.0)); assert!((x.to_screen(r, w) - pos2(37.0, 91.0)).length() < 1e-3); }
  #[test] fn zoom_keeps_point_under_cursor() { let mut x = …; let at = pos2(300.0, 40.0); let vorher = x.to_world(r, at);
      x.zoom_about(r, at, 1.7); let nachher = x.to_world(r, at);
      assert!((vorher[0] - nachher[0]).abs() < 1e-6 && (vorher[1] - nachher[1]).abs() < 1e-6); }
  #[test] fn zoom_is_clamped() { x.zoom_about(r, at, 1e12); assert_eq!(x.px_per_mm, 1e4); }
  #[test] fn fit_shows_bounds() { x.fit(r, [[-50.0, -10.0], [50.0, 10.0]]); let v = x.visible(r);
      assert!(v[0][0] <= -50.0 && v[1][0] >= 50.0); }
  #[test] fn grid_step_grows_with_zoom_out() { assert_eq!(grid_step(10.0, 1.0), 1.0);
      assert_eq!(grid_step(1.0, 1.0), 10.0); assert_eq!(grid_step(3.0, 1.0), 5.0); }
  #[test] fn ruler_follows_unit() { let t = ruler_ticks(&x, r, DisplayUnit::Zoll);
      assert!(t.iter().filter_map(|(_, s)| s.as_ref()).any(|s| s.contains("in"))); }
  #[test] fn wheel_zooms_by_keymap() { // egui-Kontext, Rad-Ereignis über der Fläche ⇒ px_per_mm größer;
      // mittlere Taste ziehen ⇒ center_mm wandert, linke Taste ohne Umschalt ⇒ nicht }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test canvas_view` → FAIL.
- [ ] **Step 3: Implement** nach dem Vorbild von `ViewXform`/`zoom_about`/`paint_grid` auf `feature/platinen` (nur lesen, neu schreiben).
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 7: Ansicht, Gitter, Lineal`.

### Task 8: Zwischenspeicher je Ebene, Raster, Treffer und Auswahl

**Files:** Create `crates/planora-app/src/canvas/{mesh.rs,index.rs,select.rs}`; Modify `crates/planora-app/src/canvas/mod.rs`; Tests `crates/planora-app/tests/canvas_select.rs`, `crates/planora-app/tests/canvas_perf.rs`

**Interfaces – Produces:**
- Spec L65: Welt-Ebenen ohne Bildschirmeinheiten werden nur bei Änderung der Ebene neu gebaut (Skalieren über `TSTransform`); Neubau beim Zoom nur für Ebenen mit Bildschirm-Strichbreiten oder -Texthöhen.
- `mesh`: `pub struct LayerMesh { pub mesh: Arc<egui::Mesh>, pub origin: [f64; 2], pub built_px_per_mm: f32, pub revision: u64, pub screen_units: bool }`; `pub struct LayerCache { layers: HashMap<String, LayerMesh>, last_rebuild: Option<Instant> }`; `LayerCache::build(store: &CanvasStore, px_per_mm: f32) -> LayerCache`, `LayerCache::update(&mut self, store: &CanvasStore, px_per_mm: f32, now: Instant) -> usize` (Zahl neu gebauter Ebenen). Neubau nur bei anderer `revision` oder, wenn die Ebene Bildschirmeinheiten hat, bei Maßstab außerhalb `[0.8, 1.25] × built_px_per_mm`, höchstens alle 50 ms (dazwischen skaliert). Gezeichnet wird je Ebene als `Shape::Mesh` auf einer eigenen Ebene mit `ctx.set_transform_layer(id, x.to_tst(…))`, Clip auf die Fläche. Text über die Programmschrift (`fonts`), Bilder über `plugin_tree::icon_texture` (PNG aus dem Paket), Flächen mit Löchern über `epaint::tessellator` aus Ringen.
- `index`: `pub struct SpatialIndex { cell_mm: f64, cells: HashMap<(i32, i32), Vec<u64>>, boxes: HashMap<u64, [[f64; 2]; 2]> }`; `SpatialIndex::build(store: &CanvasStore) -> SpatialIndex` (Zellweite = größte Ausdehnung / 64, mindestens 1 µm; Element in allen berührten Zellen; nur Kennungen ≠ 0 in sichtbaren, wählbaren Ebenen), `query(&self, r: [[f64; 2]; 2]) -> Vec<u64>` (ohne Doppelte).
- `select`: `pub fn hit(store: &CanvasStore, idx: &SpatialIndex, p: [f64; 2], tol_mm: f64) -> Option<u64>` (kleinster Abstand zur Geometrie; gleich weit ⇒ obere Ebene; gefüllte Flächen treffen innen), `pub enum BoxMode { Window, Crossing }`, `pub fn box_mode(start: Pos2, now: Pos2) -> BoxMode` (von links nach rechts `Window`, wie `BoxSelect::is_window`), `pub fn in_box(store, idx, r, mode) -> Vec<u64>` (Window: ganz drin; Crossing: berührt), `pub fn click(sel: &mut BTreeSet<u64>, hit: Option<u64>, extend: bool)` (wie `SketchSession::select_item`: Umschalt/Strg schaltet um, ohne ersetzt, Leere ohne leert), `pub fn boxed(sel: &mut BTreeSet<u64>, ids: Vec<u64>, extend: bool)`.
- Hervorhebung: Element unter dem Zeiger und Auswahl werden als eigene kleine Meshes (Rolle `Highlight`/`Selection`) über den Ebenen gezeichnet, nicht durch Neubau der Ebene.

**Consumes:** Task 6 (`CanvasStore`), Task 7 (`CanvasXform`, `role_color`).

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn cache_rebuilds_only_changed_layer() { let mut s = zwei_ebenen(); let mut c = LayerCache::build(&s, 4.0);
      s.upsert("b", vec![linie(9, 1.0)]).unwrap(); assert_eq!(c.update(&s, 4.0, jetzt()), 1);
      assert_eq!(c.update(&s, 4.0, jetzt()), 0); }
  #[test] fn zoom_rebuild_is_throttled() { // Ebene mit Bildschirmbreiten
      assert_eq!(c.update(&s, 4.5, t0), 0);                 // innerhalb [0.8, 1.25]
      assert_eq!(c.update(&s, 8.0, t0), 1); assert_eq!(c.update(&s, 16.0, t0 + ms(10)), 0);
      assert_eq!(c.update(&s, 16.0, t0 + ms(60)), 1); }
  #[test] fn world_only_layer_never_rebuilds_on_zoom() { assert_eq!(c.update(&s, 400.0, t0 + ms(500)), 0); }
  #[test] fn hit_prefers_nearest_then_upper_layer() { … assert_eq!(hit(&s, &i, [0.0, 0.1], 0.5), Some(2)); }
  #[test] fn window_vs_crossing() { // Linie (0,0)-(10,0), Rahmen (−1,−1)-(5,1)
      assert!(in_box(&s, &i, r, BoxMode::Window).is_empty());
      assert_eq!(in_box(&s, &i, r, BoxMode::Crossing), vec![1]);
      assert_eq!(box_mode(pos2(10.0, 0.0), pos2(50.0, 0.0)), BoxMode::Window);
      assert_eq!(box_mode(pos2(50.0, 0.0), pos2(10.0, 0.0)), BoxMode::Crossing); }
  #[test] fn click_rules_like_sketch() { let mut sel = BTreeSet::new();
      click(&mut sel, Some(1), false); click(&mut sel, Some(2), true); assert_eq!(sel, [1, 2].into());
      click(&mut sel, Some(1), true); assert_eq!(sel, [2].into()); click(&mut sel, None, true); assert_eq!(sel, [2].into());
      click(&mut sel, None, false); assert!(sel.is_empty()); }
  #[test] fn hidden_and_zero_ids_not_hit() { … }
  // canvas_perf.rs:
  #[test] #[ignore] fn zoom_step_with_rebuild_under_5ms() { let s = gemischt_store(2000); let mut c = LayerCache::build(&s, 4.0);
      let t = Instant::now(); let n = c.update(&s, 8.0, Instant::now() + ms(100)); assert_eq!(n, 1); assert!(t.elapsed() <= ms(5)); }   // gemischter Store hat genau eine Ebene mit Bildschirmbreiten
  ```
  `upsert_2000_under_5ms` (Task 6) bekommt hier den `LayerCache::build`-Schritt.
- [ ] **Step 2: Run** `cargo test -p planora-app --test canvas_select` → FAIL.
- [ ] **Step 3: Implement** wie oben (Tessellieren über `epaint::Tessellator` mit Strichen in Weltmaß × `built_px_per_mm`; gestrichelt über `Shape::dashed_line`).
- [ ] **Step 4: Run** → PASS; `cargo test -p planora-app --release --test canvas_perf -- --ignored` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 8: Zwischenspeicher, Raster, Treffer, Auswahl`.

### Task 9: Ereignisse ans Plug-in und Werkzeuge

**Files:** Create `crates/planora-app/src/canvas/{input.rs,tool.rs,drag.rs,snap.rs}` (`drag.rs`, `snap.rs` hier nur Strukturen, Verhalten in Task 11); Modify `crates/planora-app/src/plugin_canvas.rs` (Zustellung), `crates/planora-app/src/plugin_document.rs` (Rückgängig/Tab-Wechsel melden), `crates/planora-app/src/state.rs` (`AppState::canvas_ui: CanvasUi`); Tests `crates/planora-app/tests/canvas_input.rs`, `crates/planora-app/tests/plugin_canvas.rs`

**Interfaces – Produces:**
- `input`: `pub struct FrameEvents { pub discrete: Vec<CanvasEvent>, pub last_move: Option<Pointer> }`; `pub fn collect(events: &[egui::Event], rect: Rect, x: &CanvasXform, snap: &dyn Fn([f64; 2]) -> ([f64; 2], SnapKind)) -> FrameEvents` (Ereignisse außerhalb der Fläche nur, solange ein Druck in ihr begann); `pub fn outgoing(fe: FrameEvents, wants_moves: bool) -> Vec<CanvasEvent>` = `discrete` in Reihenfolge, dann höchstens ein `PointerMove` (nur wenn `wants_moves` = Werkzeug läuft oder `hover`). `view-changed` höchstens einmal je Bild, nur bei Änderung von `visible()`/Maßstab.
- `CanvasUi { pub views: HashMap<WsRef, CanvasViewState>, pub outbox: Vec<(WsRef, CanvasEvent, CanvasMode)>, pub detached: BTreeSet<WsRef> }`; `CanvasViewState { pub xform: CanvasXform, pub cache: LayerCache, pub index: SpatialIndex, pub hover: Option<u64>, pub boxing: Option<(Pos2, Pos2, bool)>, pub drag: Option<Drag>, pub snap: SnapSettings }`. Task 9 legt dafür `canvas/drag.rs` mit der reinen Struktur `Drag { pub ids: Vec<u64>, pub start: [f64; 2], pub offset: [f64; 2], pub anchor: [f64; 2] }` und `canvas/snap.rs` mit `SnapSettings { pub grid: bool, pub points: bool }` (Vorgabe beide an) an; Task 11 füllt das Verhalten.
- `tool`: Werkzeugzustand steht in `CanvasStore::tool` (gesetzt über `begin-tool`/`end-tool`). Regeln: läuft ein Werkzeug, gehen Zeiger an das Plug-in statt an Auswahl und Rahmen; Esc ⇒ `ToolEnded(Escape)`, Rechtsklick ⇒ `ToolEnded(Context)`, anderer Befehl ⇒ `ToolEnded(Switched)` **vor** dem Befehl, Rückgängig/Tab-Wechsel ⇒ `ToolEnded(Cancelled)` mit `CanvasMode::ReadOnly`, danach `tool = false`; ohne Werkzeug: Esc leert die Auswahl (`selection-changed`) und schickt `escape`, Rechtsklick `context`. Fehler (Plug-in-Fehler oder Ausfall) in einem Ereignis während des Werkzeugs ⇒ `tool = false`, `ToolEnded(Cancelled)` nur bei weiter laufendem Plug-in.
- `plugin_canvas::deliver(ws: &mut Workspace)`: nach dem Malen im selben Bild alle `outbox`-Einträge der Reihe nach über `PluginHost::canvas_event`; nach jedem Aufruf `plugin_document::apply_commits` (ein `commit` = ein Schritt); `selection-changed` nach jeder Auswahländerung durch das Programm.
- Aufleuchten unter dem Zeiger ohne Plug-in-Aufruf (nur `hit` je Bild).

**Consumes:** Task 5 (`canvas_event`, `CanvasMode`), Task 6 (`CanvasShared`), Task 7, Task 8 (`hit`, `click`, `in_box`).

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn moves_coalesce_after_discrete() { // canvas_input.rs
      let fe = collect(&[bewegung(1.0), bewegung(2.0), druck(3.0), bewegung(4.0), los(5.0), bewegung(6.0)], r, &x, &kein_fang);
      let out = outgoing(fe, true);
      assert!(matches!(&out[..], [CanvasEvent::PointerDown(a), CanvasEvent::PointerUp(b), CanvasEvent::PointerMove(m)]
          if a.raw.0 == 3.0 && b.raw.0 == 5.0 && m.raw.0 == 6.0)); }
  #[test] fn no_moves_without_tool_or_hover() { assert!(outgoing(collect(&[bewegung(1.0)], r, &x, &kein_fang), false).is_empty()); }
  #[test] fn tool_end_reasons() { // plugin_canvas.rs mit test-faelle, Bereich "pruef"
      for (aktion, grund, modus) in [(Esc, ToolEnd::Escape, Write), (Rechtsklick, ToolEnd::Context, Write),
                                     (Befehl("fl-zeichnen"), ToolEnd::Switched, Write),
                                     (Rueckgaengig, ToolEnd::Cancelled, ReadOnly), (TabWechsel, ToolEnd::Cancelled, ReadOnly)] {
          let mut ws = mit_werkzeug(); ausfuehren(&mut ws, aktion);
          assert_eq!(letztes_ende(&ws), Some((grund, modus))); assert!(!werkzeug_laeuft(&ws)); } }
  #[test] fn tool_commits_one_step() { let mut ws = mit_werkzeug(); klick(&mut ws, 1.0, 1.0); klick(&mut ws, 5.0, 5.0);
      assert_eq!(schritte(&ws), 1); rueckgaengig(&mut ws); assert!(abschnitt(&ws).is_none()); }
  #[test] fn tool_error_leaves_nothing() { let mut ws = mit_werkzeug(); befehl(&mut ws, "fl-fehler-an");
      let vorher = dokument_stand(&ws); klick(&mut ws, 1.0, 1.0);
      assert_eq!(dokument_stand(&ws), vorher); assert_eq!(schritte(&ws), 0); assert!(!werkzeug_laeuft(&ws)); }
  #[test] fn preview_follows_pointer() { let mut ws = mit_werkzeug(); klick(&mut ws, 1.0, 1.0); bewege(&mut ws, 4.0, 2.0);
      assert_eq!(ebene(&ws, "vorschau").len(), 1); }
  #[test] fn escape_without_tool_clears_selection() { … assert!(auswahl(&ws).is_empty()); assert!(gesehen(&ws, "escape")); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test canvas_input --test plugin_canvas` → FAIL.
- [ ] **Step 3: Implement** wie oben. Rückgängig/Tab-Wechsel erkennt `plugin_document::sync` (bestehende `changed-by-undo`/`switched`) und legt `ToolEnded(Cancelled)` in die `outbox`, bevor `on-document` zugestellt wird.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 9: Ereignisse und Werkzeuge`.

### Task 10: Tasten: Bereich „Fläche“ und Befehle je Arbeitsbereich

**Files:** Modify `crates/planora-app/src/keymap/{mod.rs,defaults.rs,dispatch.rs,settings_ui.rs,overview.rs}`, `crates/planora-app/src/plugins.rs` (`sync_keys`, `run_keys`), `crates/planora-app/src/plugin_canvas.rs` (Taste → `key`), `crates/planora-i18n/languages/{de,en}.ftl`; Tests `crates/planora-app/tests/keymap_plugins.rs`, `crates/planora-app/tests/plugin_canvas.rs`

**Interfaces – Produces:**
- `Area::Canvas` (`tr!("area-canvas")` = „Zeichenfläche“/„Canvas“); `current_area(state)` liefert sie bei `WorkArea::Plugin(_)` (Task 12 setzt den Bereich; hier vorab `CanvasUi::active: Option<WsRef>` für Tests).
- Neue Aktionen (Tabelle `defaults.rs`): `CanvasToggleGridSnap, "flaeche.fang-raster", "action-canvas-toggle-grid-snap", Canvas, []`, `CanvasFit, "flaeche.einpassen", "action-canvas-fit", Canvas, [key(Key::F6)]` (F6 wie Fusion „Einpassen“); Löschen bleibt ein Befehl des Plug-ins.
- `Keymap::sync_plugin_commands(&mut self, cmds: &[(String, Option<String>, Option<String>)]) -> bool` (dritte Stelle: Bereich `"<plugin>/<workspace>"`); `Keymap::plugin_scope(&self, id: &str) -> Option<&str>`.
- `conflict_target` mit Bereich: Plug-in-Befehl ohne Bereich wie bisher (stört alles); mit Bereich `w` stören nur eingebaute Aktionen mit `Area::All`/`Area::Canvas`, Plug-in-Befehle ohne Bereich und solche mit demselben `w`; eingebaute Aktionen anderer Bereiche (Modell, Skizze, Zeichnung) stören nicht.
- `pressed_plugin_in(events: &mut Vec<egui::Event>, focus: bool, km: &Keymap, scope: Option<&str>) -> Vec<String>`: nur Befehle ohne Bereich oder mit `scope`.
- Vorrang (wie Fusion): erst eingebaute Aktionen und Plug-in-Befehle (verbrauchen ihr Ereignis), ein Befehl während eines Werkzeugs schickt zuerst `ToolEnded(Switched)`; was übrig bleibt (`Event::Key { pressed: true }` ohne Belegung, Fläche hat Fokus), geht als `CanvasEvent::Key(KeyEvent { key: key.name().into(), mods })` ans Plug-in.

**Consumes:** Task 4 (`PluginCommand::workspace`), Task 9 (`outbox`, Werkzeug).

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn scoped_commands_share_keys() { let mut km = Keymap::defaults();
      km.sync_plugin_commands(&[("p.a1".into(), Some("R".into()), Some("p/a".into())),
                                ("p.b1".into(), Some("R".into()), Some("p/b".into()))]);
      assert_eq!(km.plugin_bindings("p.a1"), &[key_r()]); assert_eq!(km.plugin_bindings("p.b1"), &[key_r()]); }
  #[test] fn global_vs_scoped_conflicts() { … ("p.g", Some("R"), None) und ("p.a1", Some("R"), Some("p/a"))
      ⇒ nur einer bekommt R; Vorschlag des späteren entfällt wie bisher }
  #[test] fn scoped_command_ignores_sketch_keys() { // R ist in der Skizze „Rechteck“ (Area::Sketch)
      assert_eq!(km.conflict_target(&Target::Plugin("p.a1".into()), &key_r()), None);
      assert!(km.conflict_target(&Target::Plugin("p.a1".into()), &ctrl_s()).is_some()); } // Speichern (All)
  #[test] fn pressed_respects_scope() { assert_eq!(pressed(&mut [taste(R)], &km, Some("p/a")), vec!["p.a1"]);
      assert!(pressed(&mut [taste(R)], &km, None).is_empty()); }
  #[test] fn bound_key_ends_tool() { // plugin_canvas.rs: Werkzeug läuft, Taste eines anderen Befehls
      let mut ws = mit_werkzeug(); taste(&mut ws, belegte_taste_von("fl-zeichnen"));
      assert_eq!(letztes_ende(&ws), Some((ToolEnd::Switched, CanvasMode::Write)));
      assert!(befehl_lief(&ws, "fl-zeichnen")); assert!(!gesehen(&ws, "key")); }
  #[test] fn unbound_key_goes_to_plugin() { let mut ws = mit_werkzeug(); taste(&mut ws, Key::Q);
      assert!(gesehen(&ws, "key:Q")); }
  #[test] fn canvas_actions_bindable() { assert!(Action::ALL.contains(&Action::CanvasFit));
      assert_eq!(Action::CanvasFit.area(), Area::Canvas); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test keymap_plugins --test keymap --test plugin_canvas` → FAIL.
- [ ] **Step 3: Implement** wie oben; Einstellungen und Übersicht zeigen den Bereich eines Plug-in-Befehls (Name des Arbeitsbereichs).
- [ ] **Step 4: Run** → PASS (alle `keymap_*`-Tests).
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 10: Tasten je Arbeitsbereich`.

### Task 11: Ziehen der Auswahl im Programm und Fangen

**Files:** Create `crates/planora-app/src/canvas/{drag.rs,snap.rs}`; Modify `crates/planora-app/src/canvas/mod.rs`, `crates/planora-app/src/plugin_canvas.rs`; Tests `crates/planora-app/tests/canvas_drag.rs`, `crates/planora-app/tests/plugin_canvas.rs`, `crates/planora-app/tests/canvas_perf.rs`

**Interfaces – Produces:**
- `snap`: `SnapSettings` (aus Task 9; liegt in `CanvasViewState::snap`, also je Tab und Arbeitsbereich; Gitter über `CanvasToggleGridSnap`, Vorgabe an); `pub fn snap(p: [f64; 2], store: &CanvasStore, grid_mm: f64, tol_mm: f64, s: SnapSettings) -> ([f64; 2], SnapKind)` (Fangpunkt vor Gitter; Toleranz 8 px in mm); Fangmarke wie in der Skizze (`sketch_view`-Farbe und Größe, eigene kleine Zeichnung).
- `drag`: `Drag` (Struktur aus Task 9) mit `Drag::begin(ids: Vec<u64>, start: [f64; 2], anchor: [f64; 2]) -> Drag`, `Drag::moved_to(&self, p: [f64; 2], store: &CanvasStore, grid_mm: f64, tol_mm: f64, s: SnapSettings) -> Drag` (neuer Versatz, Anker gefangen); `CanvasViewState::begin_drag(&mut self, ids: Vec<u64>, start: [f64; 2])` und `CanvasViewState::drag_frame(&mut self, painter: &Painter, pointer: Pos2)` (Programmseite je Bild: Fangen, Versatz, Shapes). Beginn: linker Druck auf einem gewählten Element ohne Werkzeug, über der egui-Ziehschwelle; während des Ziehens wird die Auswahl plus `drag_layer` als ein vorbereitetes Mesh (einmal bei Beginn gebaut) mit `TSTransform`-Versatz gezeichnet, Originale gedämpft; Versatz so gefangen, dass der Ankerpunkt (nächster Fangpunkt der gezogenen Elemente, sonst Druckpunkt) fängt. Kein Plug-in-Aufruf während des Ziehens.
- Loslassen ⇒ `outbox` `DragFinished((ids, dx, dy))`, Versatz bleibt in diesem Bild gezeichnet; nach `deliver` wird `drag` geleert: hat das Plug-in neu geschrieben, zeigt der Speicher den neuen Stand, sonst springt die Auswahl zurück. Esc während des Ziehens bricht ohne Ereignis ab.

**Consumes:** Task 6, Task 7, Task 8 (`LayerMesh`), Task 9 (`deliver`).

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn snap_prefers_points() { let s = mit_fangpunkt([10.0, 10.0]);
      assert_eq!(snap([10.3, 9.8], &s, 5.0, 1.0, an()), ([10.0, 10.0], SnapKind::Point));
      assert_eq!(snap([7.4, 2.6], &s, 5.0, 1.0, an()), ([5.0, 5.0], SnapKind::Grid));
      assert_eq!(snap([7.4, 2.6], &s, 5.0, 1.0, SnapSettings { grid: false, points: true }), ([7.4, 2.6], SnapKind::None)); }
  #[test] fn drag_offset_snaps_anchor() { let d = Drag::begin(vec![1], [0.0, 0.0], [0.0, 0.0]);
      assert_eq!(d.moved_to([4.6, 0.2], &s, 5.0, 1.0, an()).offset, [5.0, 0.0]); }
  #[test] fn drag_finished_once_and_one_step() { // plugin_canvas.rs mit test-faelle (verschiebt bei drag-finished)
      let mut ws = mit_element(1); waehlen(&mut ws, 1); ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 5);
      assert_eq!(gesehene(&ws, "drag-finished"), 1); assert_eq!(gesehene(&ws, "pointer-move"), 0);
      assert_eq!(schritte(&ws), 1); assert_eq!(lage(&ws, 1)[0], 10.0); }
  #[test] fn drag_failure_snaps_back() { let mut ws = mit_element(1); befehl(&mut ws, "fl-fehler-an");
      waehlen(&mut ws, 1); ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 5);
      assert_eq!(lage(&ws, 1)[0], 0.0); assert_eq!(schritte(&ws), 0); assert!(kein_ziehen(&ws)); }
  #[test] fn plugin_drag_layer_moves_along() { … set-drag-layer([7]) ⇒ Element 7 im Zieh-Mesh }
  #[test] fn escape_cancels_drag_silently() { … assert_eq!(gesehene(&ws, "drag-finished"), 0); }
  // canvas_perf.rs:
  #[test] #[ignore] fn drag_200_of_2000_under_1ms_per_frame() { let mut v = ansicht_mit(gemischt_store(2000));
      v.begin_drag(erste(200)); let t = Instant::now();
      for i in 0..100 { v.drag_frame(&painter, pos(i)); }               // Programmseite: Fangen, Versatz, Shapes
      assert!(t.elapsed() / 100 <= Duration::from_millis(1), "{:?}", t.elapsed() / 100); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test canvas_drag --test plugin_canvas` → FAIL.
- [ ] **Step 3: Implement** wie oben.
- [ ] **Step 4: Run** → PASS; `cargo test -p planora-app --release --test canvas_perf -- --ignored` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 11: Ziehen und Fangen`.

### Task 12: Arbeitsbereich im Programm: Umschalter, Leiste, Baum, Rückfall

**Files:** Create `crates/planora-app/src/canvas/{view.rs,toolbar.rs}`, `crates/planora-app/src/workarea_switcher.rs`; Modify `crates/planora-app/src/{drawing_state.rs,shell.rs,shell_panels.rs,app.rs,plugin_tree.rs,plugin_document.rs,browser.rs,commands.rs,keymap/dispatch.rs,drawing_browser.rs,lib.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`; Tests `crates/planora-app/tests/plugin_workspace.rs`

**Interfaces – Produces:**
- `WorkArea::Plugin(WsRef)` (bleibt `Copy`; die Spec L74 nennt `Plugin { plugin, workspace }` – Namen über `registry::name`, gleiches Verhalten; Abweichung in `docs/superpowers/offene-punkte.md` vermerken); alle `match`-Stellen (`app.rs` Mitte ~3327, `commands.rs`, `drawing_browser.rs`, `keymap/dispatch.rs`) behandeln ihn.
- `ShellMode::Canvas` mit dem Aufbau von `ShellMode::Drawing` (`shell::layout_in_mode`: `ShellMode::Drawing | ShellMode::Canvas`); `shell_panels::mode_of` liefert ihn.
- `canvas::view::show_in(ui: &mut egui::Ui, state: &mut AppState, shared: &CanvasShared, w: WsRef, tab: u64, enabled: bool)`: Handler der Aktionen `CanvasFit` (`fit_pending = true`) und `CanvasToggleGridSnap` (`CanvasViewState::snap.grid` umschalten) im Verteiler `keymap/dispatch.rs`; Malen (Gitter, Ebenen, Auswahl, Hover, Rahmen, Zieh-Mesh, Fangmarke, Fadenkreuz, Lineal, Koordinaten, Cursor-Hinweis in der Statuszeile), Eingabe nach Tasks 7–11, `fit-view` über `CanvasStore::fit_pending`.
- `canvas::toolbar::show(ui: &mut egui::Ui, w: &PluginWorkspace, cmds: &[PluginCommand], enabled: bool) -> Option<String>` (Befehls-Kennung): Fusion-Stil, je Gruppe Knöpfe mit Symbol und Name darunter, ▾ öffnet `more` (und alle Knöpfe der Gruppe); gezeichnet in `ShellRects::tool`.
- Baum: `plugin_tree` mit Schlüssel `(tab, plugin, Option<workspace>)`; im Bereich `Plugin(w)` zeigt das linke Feld nur `workspace_tree` (Augen, Rechtsklick-Befehle wie Etappe 2), Neuabfrage nach `commit`, Rückgängig, Tab-Wechsel.
- `workarea_switcher::show(ui: &mut egui::Ui, state: &mut AppState, list: &[(WsRef, String)]) -> Option<WorkArea>`: Klappliste im oberen Feld links, Einträge „Konstruktion“ (`workarea-design`), „Zeichnung“ (`workarea-drawing`, letzte offene oder erste Zeichnung, gesperrt ohne Zeichnung), danach die Arbeitsbereiche der Plug-ins mit Symbol.
- Wechsel: `plugin_canvas::switch_area(ws: &mut Workspace, to: WorkArea)` schickt `WorkspaceDeactivated` an den alten und `WorkspaceActivated` an den neuen Plug-in-Bereich, beendet ein laufendes Werkzeug mit `Switched`.
- Rückfall: `plugin_canvas::sync_areas(ws: &mut Workspace)` je Bild: Arbeitsbereich nicht mehr in `host.workspaces()` (Plug-in fehlt, aus, ausgefallen) ⇒ jeder Tab mit `Plugin(w)` auf `WorkArea::Model`, Meldung `plugin-workspace-gone`; sein Eintrag verschwindet aus dem Umschalter.
- Neu zeichnen: nach `opened`, `switched`, `changed-by-undo` (bestehend) und `workspace-activated`; bis dahin zeigt die Fläche den letzten Stand dieses Tabs.

**Consumes:** Tasks 4–11.

- [ ] **Step 1: Failing Tests** (`tests/plugin_workspace.rs`, test-faelle):
  ```rust
  #[test] fn switcher_lists_plugin_workspaces() { let (mut ws, ctx, _d) = arbeitsbereich("umschalter");
      let l = eintraege(&mut ws, &ctx); assert_eq!(&l[..2], ["Konstruktion", "Zeichnung"]); assert!(l.contains(&"Prüfen".to_string())); }
  #[test] fn activating_sends_events_and_mode() { wechseln(&mut ws, "pruef");
      assert_eq!(shell_panels::mode_of(&ws.active_tab().state), ShellMode::Canvas);
      assert!(gesehen(&ws, "workspace-activated")); wechseln_modell(&mut ws); assert!(gesehen(&ws, "workspace-deactivated")); }
  #[test] fn toolbar_runs_command() { klick_auf_knopf(&mut ws, &ctx, "fl-zeichnen"); assert_eq!(ebene(&ws, "a").len(), 3); }
  #[test] fn tree_is_per_workspace() { assert!(baumzeilen(&ws).iter().any(|z| z.starts_with("Element"))); }
  #[test] fn missing_plugin_falls_back() { wechseln(&mut ws, "pruef"); abschalten(&mut ws, FAELLE); bild(&mut ws, &ctx);
      assert_eq!(ws.active_tab().state.drawing_ui.area, WorkArea::Model); assert!(!eintraege(&mut ws, &ctx).contains(&"Prüfen".into())); }
  #[test] fn layers_are_per_tab_and_redrawn() { // zwei Tabs, Tab 2 leer; zurück ⇒ Stand von Tab 1 sofort sichtbar
      assert_eq!(ebene_in_tab(&ws, 1, "a").len(), 3); assert_eq!(ebene_in_tab(&ws, 2, "a").len(), 0); }
  #[test] fn file_stays_byte_identical() { // Dokument ohne Plug-in-Daten öffnen, Fläche benutzen (zeichnen ohne commit), speichern
      assert_eq!(std::fs::read(&datei).unwrap(), vorher); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_workspace` → FAIL.
- [ ] **Step 3: Implement** wie oben; `app.rs`: `WorkArea::Plugin(w) => canvas::view::show_in(ui, state, &shared, w, tab, enabled)` mit `shared = self.ws.plugins.document.canvas.clone()` vor der Closure, danach `plugin_canvas::deliver(&mut self.ws)`. Neue Texte de/en: `workarea-design`, `workarea-drawing`, `area-canvas`, `plugin-workspace-gone`, `canvas-coords` (Tooltips auf der Fläche sind Nicht-Ziel).
- [ ] **Step 4: Run** → PASS; alle `plugin_*`-, `drawing*`- und `shell*`-Tests grün.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 12: Arbeitsbereich, Umschalter, Leiste, Baum`.

### Task 13: Fläche im zweiten Fenster (`Place::Canvas`)

**Files:** Create `crates/planora-app/src/canvas/window.rs`; Modify `crates/planora-app/src/detach/{place.rs,tests.rs}`, `crates/planora-app/src/{app.rs,workarea_switcher.rs,plugin_canvas.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`; Tests `crates/planora-app/src/detach/tests.rs`, `crates/planora-app/tests/plugin_workspace.rs`

**Interfaces – Produces:**
- `Place::Canvas(u16)` (Index = `WsRef.0`); `Place::key()` ⇒ `registry::key(WsRef(i))` (`"canvas:<plugin>/<workspace>"`; unbekannter Index ⇒ `"canvas:?"`, wird nie gespeichert); `Place::is_field()` ⇒ nur `Tree | Right | SketchSide` (bisher „alles außer Dialog“); `FIELDS` bleibt.
- `canvas::window::show(ctx: &egui::Context, ws: &mut Workspace, w: WsRef)` nach dem Vorbild der Fenster in `detach::window` (`WindowSpec`/`Head` auf master; `board_view::window` gibt es nur auf `feature/platinen`): `WindowSpec { place: Place::Canvas(w.0), title: &tr!("canvas-window-title", name), resizable: true, closable: true, head: Head::Title, … }`, Inhalt: Leiste oben und Fläche (`view::show_in` mit dem Tab des Hauptfensters), Tasten des Fensters über denselben Verteiler mit Bereich `Area::Canvas` und `scope` dieses Arbeitsbereichs; Andocken (Knopf oder X) ⇒ `CanvasUi::detached.remove(&w)`.
- Abdocken: Rechtsklick auf den Arbeitsbereich im Umschalter „Abdocken“ (`canvas-detach`) oder Knopf rechts in der Leiste wie bei den Feldern; der abgedockte aktive Bereich lässt das Hauptfenster auf den anderen Arbeitsbereich desselben Plug-ins wechseln, sonst auf „Konstruktion“. Wahl eines abgedockten Bereichs im Umschalter holt sein Fenster nach vorn. Lage und Größe merkt `DetachState` unter dem Schlüssel; beim Start abgedockte Bereiche ohne laufendes Plug-in bleiben zu.
- Ereignisse aus dem Fenster gehen in dieselbe `outbox`; `view-changed` je Fläche getrennt.

**Consumes:** Task 6 (`registry`), Task 12 (`view::show_in`, Umschalter, `switch_area`).

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn canvas_place_key() { let w = intern("planora.beispiel-flaeche", "flaeche-a");
      assert_eq!(Place::Canvas(w.0).key(), "canvas:planora.beispiel-flaeche/flaeche-a");
      assert!(!Place::Canvas(w.0).is_field()); assert!(Place::Tree.is_field()); }
  #[test] fn detach_and_dock_with_x() { // plugin_workspace.rs
      wechseln(&mut ws, "pruef"); abdocken(&mut ws, &ctx, "pruef");
      assert!(abgedockt(&ws, "pruef")); assert_eq!(ws.active_tab().state.drawing_ui.area, WorkArea::Model);
      fenster_x(&mut ws, &ctx, "pruef"); assert!(!abgedockt(&ws, "pruef")); }
  #[test] fn detached_window_runs_while_main_shows_other() { abdocken(…); klick_im_fenster(&mut ws, &ctx, "pruef", [1.0, 1.0]);
      assert!(gesehen(&ws, "pointer-down")); assert_eq!(ws.active_tab().state.drawing_ui.area, WorkArea::Model); }
  #[test] fn position_is_remembered() { … `DetachState::get(Place::Canvas(i))` nach erneutem Abdocken gleich }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app detach; cargo test -p planora-app --test plugin_workspace` → FAIL.
- [ ] **Step 3: Implement** wie oben.
- [ ] **Step 4: Run** → PASS (`dialog_dock_keys` unverändert grün).
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 13: Fläche im zweiten Fenster`.

### Task 14: Vorschau im Dialog

**Files:** Create `crates/planora-app/src/canvas/preview.rs`; Modify `crates/planora-plugin-host/src/lib.rs` (`check_dialog_parts`: Vorschau prüfen), `crates/planora-plugin-host/src/raw.rs` (Budget zählt Vorschau-Bytes), `crates/planora-app/src/plugin_dialog.rs`, `plugins/test-faelle/src/lib.rs` (`bausteine` mit Vorschau), Pakete; Tests `crates/planora-plugin-host/src/lib.rs` (`mod grenzen`), `crates/planora-app/tests/plugin_dialog.rs`

**Interfaces – Produces:**
- Host: `FieldKind::Preview((height, bytes))` mit `height` in `1..=600`, Bytes über `draw::read_elements(bytes, MAX_PREVIEW_ELEMENTS = 100_000)`; Fehler ⇒ `open-dialog` gibt `Err` (`plugin-dialog-bad-preview`), Dialog öffnet nicht.
- App: `OpenPluginDialog` hält je Vorschau-Feld `PreviewCache { revision: u64, store: CanvasStore, cache: LayerCache }` (gebaut beim Öffnen/Ersetzen des Dialogs, nicht je Bild); `PreviewCache` bekommt `pub builds: u32` (zählt Neubauten); `OpenPluginDialog::preview(&self, field_id: &str) -> Option<&PreviewCache>`; `canvas::preview::show(ui: &mut egui::Ui, height: f32, p: &mut PreviewCache)`: eigene kleine Welt, Ansicht passt sich jedes Bild ein (`CanvasXform::fit`), kein Fangen, kein Ziehen, keine Auswahl, kein Ereignis ans Plug-in. Abgedockt (Dialog-Platz `plugin_dialog`) gleich.

**Consumes:** Task 2, Task 3 (`RawFieldKind::Preview`), Task 6, Task 7, Task 8.

- [ ] **Step 1: Failing Tests:**
  ```rust
  #[test] fn preview_bytes_are_checked() { // grenzen
      assert!(check_dialog(&dialog(vec![vorschau(120, Writer::from(&[linie(1)]).finish())])).is_ok());
      assert!(check_dialog(&dialog(vec![vorschau(120, vec![1, 2, 3])])).is_err());
      assert!(check_dialog(&dialog(vec![vorschau(0, leer())])).is_err());
      assert!(check_dialog(&dialog(vec![vorschau(601, leer())])).is_err()); }
  #[test] fn dialog_shows_preview_once_built() { // plugin_dialog.rs: Befehl "bausteine"
      let (mut ws, ctx, _d) = arbeitsbereich("vorschau"); befehl(&mut ws, "bausteine"); bild(&mut ws, &ctx); bild(&mut ws, &ctx);
      let d = &ws.plugins.dialogs[0]; assert_eq!(d.preview("vorschau").unwrap().store.len(), 4);
      assert_eq!(d.preview("vorschau").unwrap().builds, 1); }
  #[test] fn preview_follows_dialog_replace() { … Plug-in ersetzt Dialog mit 2 Elementen ⇒ len 2, builds 2 }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host grenzen; cargo test -p planora-app --test plugin_dialog` → FAIL.
- [ ] **Step 3: Implement** wie oben.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 3 Task 14: Vorschau im Dialog`.

### Task 15: `beispiel-flaeche`, Bauskripte, Doku und Abschlussprüfung

**Files:** Create `plugins/beispiel-flaeche/{Cargo.toml,plugin.toml,src/lib.rs,languages/de.ftl,languages/en.ftl,icons/*.png}`, `crates/planora-app/tests/beispiel_flaeche.rs`; Modify `plugins/Cargo.toml` (Mitglied, `planora-plugin-api = { path = "../crates/planora-plugin-api" }`), `tools/build-plugins.{ps1,sh}` (Name in der Liste), `crates/planora-plugin-host/tests/runtime.rs` (`sources_match_packages` mit drei Namen), Pakete `tests/data/beispiel-flaeche.*`, `docs/plugins/entwickler.md`, `docs/plug-ins.md`, `docs/superpowers/offene-punkte.md` (Abschnitt „Plug-ins Etappe 3“); Vault: Notiz, Übergabe in `Projekte/PlanoraCAD/Sessions/`, Roadmap, `Plugin-System Ideen.md` (Punkte 1, 2, 5, 6 erledigt)

**Interfaces – Produces:**
- `beispiel-flaeche` (`id = "planora.beispiel-flaeche"`, `version = "0.1.0"`, `api = "0.3"`, `document-schema = 1`): Arbeitsbereiche `flaeche-a` „Fläche A“ und `flaeche-b` „Fläche B“; Gruppen „Zeichnen“ (`rechteck` Taste R, `linie` Taste L, je Bereich) und „Ändern“ (`loeschen` Entf, `bearbeiten`), unter ▾ `zweitausend` („2000 Elemente erzeugen“); Ebenen `rahmen` und `linien` mit Augen als Baumknoten (`set-visible` ⇒ `set-layers`), Baumknoten je Element; Fangpunkte an Ecken und Enden; Werkzeuge mit Vorschau in `vorschau`, Ergebnis in einem `begin`/`commit`; `drag-finished` verschiebt die Elemente (ein Schritt); Daten im Abschnitt (Schema 1, eigene kleine Bytes); `on-document` und `workspace-activated` zeichnen neu; Dialog „Rechteck bearbeiten“ mit Breite/Höhe und `preview`. Nutzt `planora_plugin_api::draw::Writer`.
- `docs/plugins/entwickler.md`: neue Abschnitte „Versionsregel (0.2 und 0.3)“ (eine Nebenversion fügt nur hinzu; ein Programm lädt jede ältere Nebenversion seiner Reihe; `wit/` = 0.2 eingefroren, `wit-0.3/` aktuell; 1.0 friert ein), „Arbeitsbereiche, Leiste und Baum“, „Zeichenfläche und Zeichenbefehle (Bytes)“ (Format-Tabelle wie Task 2, Grenzen), „Werkzeuge und Ziehen“ (Transaktion nur im Aufruf, `tool-ended`-Gründe), „Tasten je Arbeitsbereich“, „Vorschau im Dialog“; Abschnitt „Zeitgrenzen und Speichergrenzen“ um 16 MiB/1 Mio. und den 8-ms-Hinweis ergänzt.
- `docs/plug-ins.md` (Nutzer): Arbeitsbereiche im Umschalter, Abdocken, Fangen am Gitter, was bei fehlendem Plug-in passiert.

**Consumes:** alle vorherigen Tasks.

- [ ] **Step 1: Failing Tests** (`tests/beispiel_flaeche.rs`):
  ```rust
  #[test] fn two_workspaces_in_switcher() { assert!(eintraege(&mut ws, &ctx).ends_with(&["Fläche A".into(), "Fläche B".into()])); }
  #[test] fn draw_select_move_delete_each_one_step() { wechseln(&mut ws, "flaeche-a");
      taste(&mut ws, Key::R); klick(&mut ws, [0.0, 0.0]); bewege(&mut ws, [20.0, 10.0]); klick(&mut ws, [20.0, 10.0]);
      assert_eq!(ebene(&ws, "rahmen").len(), 1); assert_eq!(schritte(&ws), 1);
      rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]); assert_eq!(auswahl(&ws).len(), 1);
      ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 3); assert_eq!(schritte(&ws), 2);
      taste(&mut ws, Key::Delete); assert_eq!(ebene(&ws, "rahmen").len(), 0); assert_eq!(schritte(&ws), 3);
      for _ in 0..3 { rueckgaengig(&mut ws); } assert!(abschnitt(&ws).is_none()); }
  #[test] fn both_canvases_visible_at_once() { abdocken(&mut ws, &ctx, "flaeche-b"); wechseln(&mut ws, "flaeche-a");
      assert!(fenster_offen(&ctx, "flaeche-b")); assert_eq!(bereich(&ws), "flaeche-a"); }
  #[test] fn two_thousand_command() { befehl(&mut ws, "zweitausend"); assert_eq!(gesamt(&ws), 2000); }
  #[test] fn hallo_still_runs_next_to_flaeche() { // beide Pakete installiert, beispiel-hallo 0.2.0 läuft
      assert_eq!(state(&ws, "planora.beispiel-hallo"), EntryState::Running); }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test beispiel_flaeche` → FAIL (Paket fehlt).
- [ ] **Step 3: Implement** Plug-in, Skripte, Doku; `tools/build-plugins.ps1`; Pakete einchecken.
- [ ] **Step 4: Abschlussprüfung Windows:**
  - `cargo fmt -p planora-plugin-api -- --check`, ebenso `-p planora-plugin-host`, `-p planora-app`, `-p planora-i18n`; im Ordner `plugins/`: `cargo fmt --all -- --check`.
  - `cargo clippy --workspace --all-targets -- -D warnings`; `plugins/`: `cargo clippy --release --target wasm32-wasip2 -- -D warnings`.
  - `cargo test --workspace` (mit den Umgebungsvariablen), dazu `cargo test -p planora-app --release --test canvas_perf -- --ignored` (drei Messtests: Ziehen ≤ 1 ms/Bild, Zoom-Neuaufbau ≤ 5 ms, `upsert` 2000 ≤ 5 ms).
  - `cargo deny check`; `plugins/`: `cargo deny --config ../deny.toml check`.
- [ ] **Step 5: Abschlussprüfung WSL (Ubuntu):** vorher `pgrep -af 'cargo|rustc|wsl-s6'` leer; `~/wsl-s6-full.sh` (holt den Worktree; bekannter Fehlschlag als root: `a_locked_old_json_never_ends_up_next_to_a_new_png`); Messtests im Release dort ebenso; danach `/root/target-s6` und `/root/PlanoraCAD/target` löschen, `df -h /`.
- [ ] **Step 6: Commit** `Plug-ins Etappe 3 Task 15: beispiel-flaeche, Doku, Abschluss`; Vault-Notiz, Übergabe und Roadmap; Meldung „Session PlanoraCAD: …“ an Dennis mit der Bitte um Go für den Handtest (Doppelklick-Start, 1920×1080, `tools/gui-drive.ps1`, APPDATA/USERPROFILE umgeleitet). Kein Merge ohne „bitte mergen“.

---

## Spec-Abdeckung

| Spec | Task |
|---|---|
| API 0.3, zwei Welten, Versionsliste, 0.1 aus, Regel in `entwickler.md` | 1, 15 |
| Anmeldung `workspaces`, Leiste mit ▾, Baum je Bereich, `check_registration` | 4, 12 |
| `canvas`-Import, `on-canvas`, Werkzeuge, `begin-tool` | 1, 5, 9 |
| Bytes-Format, Arten, Stil, Welt mm/y oben, Kennung 0 | 2, 6 |
| `CanvasView`: Transform, Zoom/Pan über Keymap, Gitter, Fadenkreuz, Lineal, mm/Zoll | 7 |
| Zwischenspeicher je Ebene, gedrosselter Neuaufbau, Raster | 8 |
| Auswahl wie Fusion (Klick, Shift/Strg, Rahmen links/rechts, Esc) | 8, 9 |
| Ziehen im Programm, Zieh-Ebene, `drag-finished`, Rücksprung | 11 |
| Fangen Gitter/Punkte, Schalter in der Keymap, Fangmarke | 10, 11 |
| Synchron, 200 ms, 8-ms-Hinweis, Bewegungen zusammengefasst | 5, 9 |
| Transaktion nur im Aufruf, Werkzeug-Ende ohne Ergebnis | 9 |
| Tasten: Befehle zuerst, `key` für unbelegte, `workspace` am Befehl, Konflikte | 10 |
| Ebenen je Tab und Bereich, nie im `Snapshot`, Neuzeichnen | 6, 12 |
| `WorkArea::Plugin`, Umschalter, Rückfall | 12 |
| `Place::Canvas`, Schlüssel `canvas:<plugin>/<workspace>`, X dockt an | 13 |
| Dialog-Vorschau | 14 |
| Speicherlücke 16 MiB / 1 Mio., 0.2-Aufrufe vor dem Kopieren | 3, 5 |
| `beispiel-flaeche`, `beispiel-hallo` 0.2 bleibt, `test-faelle`-Fälle | 1, 3, 5, 15 |
| Messtests im Release | 6, 8, 11, 15 |
