# Plug-ins Etappe 4 – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Plug-ins bedienen sich wie eingebaute Fusion-Befehle: Befehle an festen Plätzen in Menü, Modell-Werkzeugleiste und Körper-Kontextmenü, Kontextmenü und Tooltips auf der Fläche, Statusmeldungen mit Verlauf und Fortschritt, eigene Einstellungen, Zwischenablage, Meldung von Design-, Einheits- und Sprachwechsel, Symbole für Dunkel und hohe DPI, und `run-command-in` mit Arbeitsbereich und Ziel. Dazu Vertrag 0.4 neben 0.2 und 0.3 (alle drei laden).

**Architecture:** `planora-plugin-api` bekommt `wit-0.4/plugin.wit` (0.2 und 0.3 bleiben eingefroren). `planora-plugin-host` bindet drei Welten (`bindings::v0_2`, `v0_3`, `v0_4`); die öffentlichen Typen in `runtime` werden die 0.4-Typen, `compat_0_3.rs` wandelt 0.3 ↔ 0.4, und die Kette 0.2 → 0.3 → 0.4 bleibt (die 0.2-Host-Spiegel rufen die 0.3-Spiegel, diese die 0.4-Umsetzung). Neue Exporte gehen nur an 0.4-Instanzen; neue Host-Aufrufe landen über `HostCalls` als `HostEvent` im Programm. `planora-app` hängt Plätze in Menü, Leiste und Baum ein, bekommt `plugin_icons.rs`, `plugin_status.rs`, `plugin_settings.rs`, ein Kontextmenü und Tooltips der Fläche (`canvas/`), Kopieren/Ausschneiden/Einfügen der Fläche (`keymap`) und die Meldung der Umgebung aus `workspace.rs`.

**Tech Stack:** Rust 2024, wasmtime 50.0.3 (Component Model, `WasmStr`/`WasmList`), wit-bindgen 0.63 (Plug-ins), egui 0.37 (`Area`, `on_hover_text`, `copy_text`), png. Keine neuen Abhängigkeiten.

**Spec:** `docs/superpowers/specs/2026-11-26-plugins-etappe-4-design.md` (mit allen „Vorschlag (Claude)“ und den „Festlegungen nach der Prüfung“; Grundlagen: `2026-11-25-plugins-etappe-3-design.md`, `2026-11-26-plugin-schnittstelle-1-0-design.md`)

## Global Constraints

- Worktree `D:\Testumgebung\PlanoraCAD-plugins-1-0`, Zweig `feature/plugins-1-0`; nur dort arbeiten, nie in `D:\Testumgebung\PlanoraCAD`.
- WIT `planora:plugin@0.4.0` in `crates/planora-plugin-api/wit-0.4/`, `API_VERSION = "0.4"`, `SUPPORTED_APIS = ["0.2","0.3","0.4"]`; 0.4 fügt nur hinzu; `wit/` (0.2) und `wit-0.3/` werden nicht mehr geändert; 0.1 bleibt ausgesperrt.
- **Nur 0.4:** `context-menu`, `tooltip`, `on-environment`, `on-settings`, `on-paste`, `on-copy`, `on-cut`, `run-command-in` gehen nur an 0.4-Plug-ins. 0.2/0.3 bekommen nichts Neues; ihre Befehle stehen wie bisher unter Zusatzmodule.
- **Keine neuen Rechte;** `tree.body` braucht `model-read` (sonst ausgegraut mit Hinweis). Schreiben in die Zwischenablage nur während eines vom Nutzer ausgelösten Aufrufs (Befehl, Flächen-Ereignis, Dialog-Ereignis, `on-copy`/`on-cut`), sonst Fehler „nicht erlaubt“.
- Grenzen (Vorschlag Claude, verbindlich): Kontextmenü Tiefe 3, höchstens 64 Einträge; Tooltip höchstens 1 KiB Text, Ruhezeit 500 ms; Verlauf 50 Meldungen; Einstellungen 200 Felder, je Wert 4 KiB, zusammen 64 KiB; Zwischenablage höchstens 1 MiB; Symbole PNG, 256 KiB, 256×256, `@2x` bis 512×512, `@2x` ab `pixels_per_point` ≥ 1,5.
- `context-menu` und `tooltip` sind `CallKind::Ui` (200 ms), synchron; Zeitüberschreitung oder Trap ist ein Ausfall wie bisher (nach drei Ausfällen aus bis zum Neustart, `MAX_FAILURES`); bei Fehler oder leerer Antwort kein Menü bzw. kein Tooltip, nichts wartet im Bild.
- Eingebaute Menüs und Leisten bleiben ohne Plug-in-Befehle an einem Platz bytegleich: kein neuer Eintrag, keine Trennlinie.
- Kommentare deutsch; Texte nur über `tr!`/`msg!` mit Schlüsseln in `crates/planora-i18n/languages/de.ftl` **und** `en.ftl`; Namen wie in Fusion.
- Jede Taste belegbar (neue Aktionen in `keymap/defaults.rs`); neue Dialoge mit `.dock_key(…)` aus `detach::DIALOG_KEYS` (Test `dialog_dock_keys`); Dialog-Closures leeren außen angelegte Listen am Anfang.
- Ein Befehl = ein Rückgängig-Schritt (Befehle aus Menü, Leiste, Kontextmenü und Statusknopf laufen über `plugin_document::run_command_in` mit `apply_commits`); Abbruch hinterlässt nichts.
- Kein neues Dokumentformat; `settings` ist nur ein zusätzliches Feld in `config.json` (leer nicht geschrieben, alte Konfiguration bytegleich).
- Tests: `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`; nie echtes Netz/AppData.
- fmt unter Windows je Crate: `cargo fmt -p <crate> -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo deny check` (Plug-ins im Ordner `plugins/` mit `--config ../deny.toml`).
- Ändert eine Task Quellen unter `plugins/`: `tools/build-plugins.ps1`, Pakete und `*.quelle-sha256` in `crates/planora-plugin-host/tests/data/` mit einchecken (Test `sources_match_packages`).
- Kein CI, kein Push; WSL (Ubuntu) prüft der Controller; GUI-Handtest nur nach Dennis' Go (1920×1080, `tools/gui-drive.ps1`); Merge nur auf „bitte mergen“.
- Commit je Task: `Plug-ins Etappe 4 Task N: <Titel>`, letzte Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; danach Vault-Notiz in `D:\Vault\Vault\Projekte\PlanoraCAD\` (verlinkt in `PlanoraCAD.md`).

## Review Focus

1. **Eingebautes verändert:** Ein laufendes 0.3-Plug-in oder ein 0.4-Plug-in ohne Plätze darf weder in „Erstellen“, „Einfügen“, „Prüfen“ noch in der Modell-Leiste oder im Körper-Kontextmenü einen Eintrag oder eine Trennlinie erzeugen. Tests `builtin_menus_unchanged_without_places` und `builtin_toolbar_unchanged_without_places` (Task 5).
2. **Zwischenablage hinter dem Rücken:** `clipboard.write-text` aus `init`, `on-environment`, `on-settings`, `tooltip` oder `context-menu` muss „nicht erlaubt“ liefern; `on-paste` kommt nur bei Strg+V mit Fokus auf Fläche/Plug-in-Dialog, nie bei Fokus im Modell oder in einem Textfeld. Tests `clipboard_write_only_when_user_triggered` (Task 10) und `paste_without_canvas_focus_sends_nothing` (Task 10).
3. **Bild ruckelt:** Ein Plug-in, das in `tooltip` oder `context-menu` endlos rechnet, kostet höchstens eine Frist (200 ms) je Kennung bzw. Rechtsklick, danach kein Wiederholen bis zur nächsten Änderung; nach drei Ausfällen ist es aus. Tests `tooltip_asked_once_per_id` (Task 7) und `endless_context_menu_counts_as_failure` (Task 6).
4. **Einstellungen gehen verloren:** `write_states` baut `config.plugins` neu – Einstellungen müssen in `PluginState` mitlaufen und auch für ein gerade nicht gefundenes oder abgeschaltetes Plug-in erhalten bleiben; Felder, die der jetzige Dialog nicht kennt, bleiben. Tests `settings_survive_write_states` und `unknown_setting_fields_are_kept` (Task 9).
5. **0.3 bricht still:** Die eingefrorene 0.3-Fassung von `beispiel-flaeche` und `beispiel-hallo` 0.2 laufen durch die Kette 0.2 → 0.3 → 0.4 mit Baum, Fläche, Dialog und Befehl; ein Feld, das dabei verloren geht (`tree-node`, `command`, `host-info`), fiele sonst nur im Handtest auf. Tests `flaeche_0_3_frozen_still_runs` und `hallo_0_2_full_roundtrip` (Task 1).

---

### Task 1: Vertrag 0.4 und dritte Welt im Host

**Files:** Create `crates/planora-plugin-api/wit-0.4/plugin.wit`, `crates/planora-plugin-host/src/compat_0_3.rs`, `crates/planora-plugin-host/tests/data/beispiel-flaeche-0-3.pcplugin` (Kopie des heutigen Pakets, eingefroren); Modify `crates/planora-plugin-api/src/lib.rs`, `crates/planora-plugin-host/src/{bindings.rs,runtime.rs,lib.rs,compat.rs}`, `plugins/test-faelle/{plugin.toml,src/lib.rs}` (auf 0.4, Stub-Exporte), `crates/planora-plugin-host/tests/data/test-faelle.*`; Test `crates/planora-plugin-host/tests/runtime.rs`

**Interfaces – Produces:**
- `planora_plugin_api::{API_VERSION = "0.4", SUPPORTED_APIS = &["0.2","0.3","0.4"], WIT (wit-0.4), WIT_0_3 (wit-0.3), WIT_0_2 (wit)}`.
- WIT 0.4 = 0.3 plus (in `types`; `unit` ist schon die Feldeinheit, darum `length-unit`):
  ```wit
  record command { id: string, label-key: string, icon: option<string>, shortcut: option<string>, workspace: option<string>, places: list<string> }
  record registration { commands: list<command>, workspaces: list<workspace>, settings: option<dialog> }
  enum theme { light, dark }
  enum length-unit { mm, inch }
  record host-info { api-version: string, program-version: string, language: string, theme: theme, unit: length-unit, decimal: string, settings: list<tuple<string, string>> }
  record environment { theme: theme, unit: length-unit, decimal: string, language: string }
  record tree-node { id: string, parent: option<string>, label: string, icon: option<string>, visible: option<bool>, commands: list<string>, tooltip: option<string> }
  record command-context { workspace: option<string>, target: option<u64> }
  variant menu-kind { command(string), separator, submenu(string) }   // submenu: label-key
  record menu-item { level: u8, kind: menu-kind }                     // flach, Kinder folgen mit level+1
  enum status-level { info, warning, error, success }
  record status-button { label-key: string, command: string }
  record status { level: status-level, text-key: string, args: list<tuple<string, string>>, expires: u32, button: option<status-button> }
  variant clip-target { canvas(string), dialog(string) }
  ```
  `interface ui` plus `status: func(s: status); progress: func(key: string, label-key: string, fraction: option<f32>); progress-done: func(key: string);` Neu `interface settings { get: func(key: string) -> option<string>; }`, `interface clipboard { write-text: func(text: string) -> result<_, string>; }`. `world plugin` = 0.3 plus `import settings; import clipboard;` und
  ```wit
  export run-command-in: func(id: string, ctx: command-context) -> result<_, string>;
  export context-menu: func(workspace: string, at: tuple<f64, f64>, ids: list<u64>) -> list<menu-item>;
  export tooltip: func(workspace: string, id: u64) -> option<string>;
  export on-settings: func(changed: list<string>);
  export on-environment: func(e: environment);
  export on-paste: func(target: clip-target, text: string) -> result<_, string>;
  export on-copy: func(target: clip-target) -> result<_, string>;
  export on-cut: func(target: clip-target) -> result<_, string>;
  ```
  `run-command` bleibt im 0.4-Vertrag (nur hinzufügen), wird bei 0.4 aber nie gerufen (Kommentar in der WIT-Datei).
- `bindings::v0_4` (dritter `bindgen!`-Lauf, Pfad `../planora-plugin-api/wit-0.4`); `runtime` re-exportiert die 0.4-Typen (bisherige Liste plus `CommandContext, MenuItem, MenuKind, StatusLevel, Status, StatusButton, Theme, LengthUnit, Environment, ClipTarget`).
- `ApiVersion::V0_4` (`parse("0.4")`, `as_str() == "0.4"`), `enum Welt { V2(..), V3(..), V4(v0_4::Plugin) }`; `instantiate_component` mit `ApiVersion::V0_4 => v0_4::Plugin::add_to_linker … roh_binden::<RawFieldKind>(&mut linker, "0.4.0") … canvas_roh_binden_at(&mut linker, "0.4.0")` (die bisherige `canvas_roh_binden` bekommt den Versionsparameter).
- `State` setzt die 0.4-Host-Traits um; die bisherigen 0.3-Umsetzungen werden Spiegel `impl p3::…::Host for State`, die über `compat_0_3` wandeln und die 0.4-Umsetzung rufen; die 0.2-Spiegel rufen die 0.3-Spiegel. 0.4-Stubs bis zu ihrer Task: `ui.status`/`progress`/`progress-done` ohne Wirkung, `settings.get → None`, `clipboard.write-text → Err(unavailable())`.
- `compat_0_3.rs`: `From` in beiden Richtungen für alle geteilten Typen; 0.3 → 0.4 setzt `places: vec![]`, `settings: None`, `tooltip: None`; 0.4 → 0.3 für `HostInfo` lässt `theme`, `unit`, `decimal`, `settings` weg.
- Exporte mit `get_typed_func` und Struktur-Typen (`init`, `tree`, `workspace-tree`) heben bei V2/V3 die **0.3**-Typen (`p3::types::TreeNode`, `p3::types::Registration`) und wandeln; die 0.4-Typen passen strukturell nicht mehr.
- Neue `Instance`-Aufrufe (bei V2/V3 ohne Plug-in-Aufruf `Ok`/leer), Umsetzung je Task, hier als Stubs mit Typen:
  `run_command_in(&mut self, id: &str, ctx: &CommandContext) -> Result<(), PluginError>` (V2/V3: `run-command(id)`), `context_menu(&mut self, workspace: &str, at: (f64, f64), ids: &[u64]) -> Result<Vec<MenuItem>, PluginError>`, `tooltip(&mut self, workspace: &str, id: u64) -> Result<Option<String>, PluginError>`, `on_settings(&mut self, changed: &[String]) -> Result<(), PluginError>`, `on_environment(&mut self, e: &Environment) -> Result<(), PluginError>`, `on_paste(&mut self, t: &ClipTarget, text: &str) -> Result<(), PluginError>`, `on_copy(&mut self, t: &ClipTarget) -> Result<(), PluginError>`, `on_cut(&mut self, t: &ClipTarget) -> Result<(), PluginError>`.
- Der Host baut `HostInfo` mit `theme: Theme::Light, unit: LengthUnit::Mm, decimal: ".", settings: vec![]` (Task 9 und 11 füllen es).

**Consumes:** —

- [ ] **Step 1: Failing Tests** (`planora-plugin-api/src/lib.rs`, `tests/runtime.rs`):
  ```rust
  #[test] fn wit_0_4_names_the_package() {
      assert!(WIT.starts_with("package planora:plugin@0.4.0;"));
      assert!(WIT_0_3.starts_with("package planora:plugin@0.3.0;"));
      assert!(WIT_0_2.starts_with("package planora:plugin@0.2.0;"));
      assert!(WIT.contains("export run-command-in") && WIT.contains("interface clipboard"));
      assert_eq!(SUPPORTED_APIS, &["0.2", "0.3", "0.4"]);
  }
  #[test] fn api_version_mismatch() {           // ersetzt den alten (der 0.4 als falsch erwartete)
      for wanted in ["0.1", "0.5", "1.0"] {
          let (mut m, p) = laden("beispiel-hallo"); m.api = wanted.into();
          let Err(PluginError::Load(t)) = Engine::new().unwrap()
              .instantiate(&m, &p.wasm, &p.languages, Box::new(FakeHost::default())) else { panic!() };
          assert!(t.contains(wanted) && t.contains("0.2, 0.3, 0.4"), "{t}");
      }
  }
  #[test] fn faelle_0_4_loads() { let (i, _) = starten("test-faelle", &Engine::new().unwrap());
      assert_eq!(i.api(), ApiVersion::V0_4); }
  #[test] fn flaeche_0_3_frozen_still_runs() {
      let (mut i, _) = starten("beispiel-flaeche-0-3", &Engine::new().unwrap());
      assert_eq!(i.api(), ApiVersion::V0_3);
      assert!(i.workspace_tree("plan").is_ok());
      assert_eq!(i.on_canvas("plan", &CanvasEvent::WorkspaceActivated), Ok(()));
      assert_eq!(i.context_menu("plan", (0.0, 0.0), &[1]), Ok(vec![]));
      assert_eq!(i.tooltip("plan", 1), Ok(None));
  }
  #[test] fn old_worlds_get_nothing_new() {
      let (mut i, _) = starten("beispiel-hallo", &Engine::new().unwrap());
      let ctx = CommandContext { workspace: Some("x".into()), target: Some(3) };
      assert!(i.run_command_in("hallo", &ctx).is_ok());      // 0.2: über run-command
      assert_eq!(i.on_settings(&["a".into()]), Ok(()));
      assert!(i.tree().unwrap().iter().all(|n| n.tooltip.is_none()));
  }
  ```
  `hallo_0_2_full_roundtrip` bleibt unverändert und muss weiter grün sein. Die Kennung der Arbeitsbereiche von `beispiel-flaeche` aus `plugins/beispiel-flaeche/src/lib.rs` übernehmen (oben `"plan"` als Platzhalter ersetzen).
- [ ] **Step 2: Run** `cargo test -p planora-plugin-api; cargo test -p planora-plugin-host --test runtime` → FAIL (Konstanten, `V0_4`, Typen fehlen).
- [ ] **Step 3: Implement** zuerst `Copy-Item crates/planora-plugin-host/tests/data/beispiel-flaeche.pcplugin crates/planora-plugin-host/tests/data/beispiel-flaeche-0-3.pcplugin` (vor jeder Änderung an `plugins/beispiel-flaeche`; kein `.quelle-sha256`, `sources_match_packages` prüft es nicht). Dann WIT-Datei, `bindings.rs` mit drei Modulen, `compat_0_3.rs`, Spiegel-Kette, `Welt::V4` in allen `Instance`-Methoden, `INIT_BYTES` um `places` (je Befehl höchstens 8 Plätze à `MAX_COMMAND_STRING`) und den Einstellungsdialog (`MAX_DIALOG_BYTES`) erweitert. `test-faelle`: `wit-0.4`, `api = "0.4"`, `places: vec![]`, `settings: None`, `tooltip: None`, neue Exporte als Stubs (`Ok(())`, `vec![]`, `None`); `tools/build-plugins.ps1`. `beispiel-hallo` und `beispiel-flaeche` bleiben in dieser Task unangetastet.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-plugin-host` und `cargo test -p planora-app --test plugin_workspace --test plugin_canvas` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 1: Vertrag 0.4, Host lädt 0.2, 0.3 und 0.4`.

### Task 2: Befehlsplätze in der Anmeldung

**Files:** Create `crates/planora-plugin-host/src/command_places.rs`; Modify `crates/planora-plugin-host/src/lib.rs` (`PluginCommand`, `commands()`, `check_registration`, `finish_start`), `crates/planora-i18n/languages/{de,en}.ftl`, `plugins/test-faelle/src/lib.rs`, `crates/planora-plugin-host/tests/data/test-faelle.*`; Test `crates/planora-plugin-host/src/command_places.rs` (Modultests), `crates/planora-plugin-host/tests/host.rs`

**Interfaces – Produces:**
- ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
  pub enum CommandPlace { MenuCreate, MenuInsert, MenuInspect, MenuAddins, ToolbarCreate, ToolbarModify, ToolbarInspect, TreeBody }
  impl CommandPlace {
      pub const ALL: [CommandPlace; 8];
      pub fn parse(s: &str) -> Option<CommandPlace>;   // "menu.create", …, "tree.body"
      pub fn id(self) -> &'static str;
  }
  /// Plätze eines Befehls: ohne Angabe `[MenuAddins]`; ein unbekannter Platz wird genannt und fügt
  /// `MenuAddins` hinzu (Spec). Doppelte einmal, Reihenfolge wie `ALL`.
  pub fn resolve_places(raw: &[String]) -> (Vec<CommandPlace>, Vec<String>);
  pub const MAX_PLACES: usize = 8;
  ```
- `PluginCommand` bekommt `pub places: Vec<CommandPlace>` und `pub icon: Option<String>` (Symbolschlüssel, wie angemeldet). 0.2/0.3-Befehle: immer `[MenuAddins]`.
- `check_registration`: mehr als `MAX_PLACES` Einträge oder einer länger als `MAX_COMMAND_STRING` ⇒ `Load(plugin-too-many-places)`. Unbekannte Plätze sind kein Fehler: je Plug-in-Start ein `HostEvent::Log { level: Warning, text: tr!("plugin-unknown-place", command, place) }`.

**Consumes:** Task 1 (`Command.places`).

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn places_resolve() {
      let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
      assert_eq!(resolve_places(&[]), (vec![CommandPlace::MenuAddins], vec![]));
      assert_eq!(resolve_places(&s(&["toolbar.create", "menu.create", "menu.create"])),
                 (vec![CommandPlace::MenuCreate, CommandPlace::ToolbarCreate], vec![]));
      assert_eq!(resolve_places(&s(&["menu.nirgends"])),
                 (vec![CommandPlace::MenuAddins], vec!["menu.nirgends".into()]));
      assert_eq!(resolve_places(&s(&["menu.create", "menu.nirgends"])),      // Mischfall
                 (vec![CommandPlace::MenuCreate, CommandPlace::MenuAddins], vec!["menu.nirgends".into()]));
      for p in CommandPlace::ALL { assert_eq!(CommandPlace::parse(p.id()), Some(p)); }
  }
  #[test] fn commands_carry_places() {   // tests/host.rs, mit laufendem test-faelle
      let c = befehl(&host, "platz-erstellen");
      assert_eq!(c.places, vec![CommandPlace::MenuCreate, CommandPlace::ToolbarCreate]);
      assert_eq!(befehl(&host, "platz-unbekannt").places, vec![CommandPlace::MenuAddins]);
      assert!(logs(&host).iter().any(|t| t.contains("menu.nirgends")));
  }
  #[test] fn old_commands_stay_in_addins() {   // beispiel-hallo
      assert!(host.commands().iter().all(|c| c.places == vec![CommandPlace::MenuAddins]));
  }
  #[test] fn too_many_places_refused() { /* 9 Plätze ⇒ check_registration Err(Load) */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host command_places; cargo test -p planora-plugin-host --test host` → FAIL.
- [ ] **Step 3: Implement** Modul, Felder, Prüfung, Log-Hinweis; Schlüssel `plugin-unknown-place`, `plugin-too-many-places` (de/en). `test-faelle` meldet Befehle an: `platz-erstellen` (`["menu.create","toolbar.create"]`), `platz-erstellen-2` (`["menu.create"]`), `platz-koerper` (`["tree.body"]`), `platz-pruefen` (`["toolbar.inspect"]`), `platz-unbekannt` (`["menu.nirgends"]`); alle schreiben bei Ausführung in `run-command-in` (gemeinsamer Helfer) `ui.message(info, "befehl <id>")`; `run-command` leitet nur dorthin weiter. Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-plugin-host` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 2: Befehlsplätze in der Anmeldung`.

### Task 3: Symbole für dunkles Design und hohe DPI

**Files:** Create `crates/planora-app/src/plugin_icons.rs`; Modify `crates/planora-app/src/{lib.rs,plugin_tree.rs,plugin_canvas.rs,browser.rs,workarea_switcher.rs}`; Test Modultests in `plugin_icons.rs`

**Interfaces – Produces:**
- ```rust
  /// Ein Symbol eines Plug-ins: Ordner `icons/` seines Pakets und Schlüssel (mit oder ohne `.png`).
  #[derive(Clone, Debug, PartialEq, Eq, Hash)]
  pub struct IconRef { pub dir: PathBuf, pub key: String }
  /// Die beste vorhandene Datei für Design und Maßstab.
  pub fn resolve(icon: &IconRef, dark: bool, pixels_per_point: f32) -> Option<PathBuf>;
  /// Wie `resolve`, als Textur (gemerkt je Datei und Stand wie bisher `icon_texture`).
  pub fn texture(ctx: &egui::Context, icon: &IconRef, dark: bool) -> Option<egui::TextureHandle>;
  /// Das Symbol `key` des laufenden Plug-ins `plugin` (Paketordner aus `plugin_tree::package_dir`).
  pub fn icon_ref(host: &PluginHost, plugin: &str, key: &str) -> Option<IconRef>;
  pub const HI_DPI: f32 = 1.5;
  ```
  Reihenfolge (erste vorhandene gilt): hell 1×: `k`, `k@2x`; hell 2×: `k@2x`, `k`; dunkel 1×: `k-dark`, `k-dark@2x`, `k`, `k@2x`; dunkel 2×: `k-dark@2x`, `k-dark`, `k@2x`, `k`; zuletzt die Datei `k` ohne Endung (wie heute `icon_file`). Schlüssel: eine Endung `.png` wird abgetrennt, danach ⇒ `None` bei leer, über 256 Bytes oder mit `/`, `\`, `:` oder `.` (also auch `.`/`..`; `stern.png` bleibt gültig).
- `plugin_tree::load_png` bekommt die Größengrenze als Parameter: 512×512 für Dateinamen mit `@2x`, sonst 256×256; Datei immer ≤ 256 KiB.
- Baum, Umschalter und Arbeitsbereichs-Baum speichern statt `Option<PathBuf>` ein `Option<IconRef>` und lösen beim Zeichnen mit `state.dark` und `ctx.pixels_per_point()` auf. `icon_file` entfällt zugunsten von `resolve`.

**Consumes:** —

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn variants_fall_back() {
      let dir = tmp_icons(&["stern.png", "stern-dark.png", "stern@2x.png"]);
      let r = IconRef { dir: dir.clone(), key: "stern".into() };
      assert_eq!(resolve(&r, false, 1.0), Some(dir.join("stern.png")));
      assert_eq!(resolve(&r, false, 2.0), Some(dir.join("stern@2x.png")));
      assert_eq!(resolve(&r, true, 1.0), Some(dir.join("stern-dark.png")));
      assert_eq!(resolve(&r, true, 1.5), Some(dir.join("stern-dark.png")));  // kein dark@2x
      assert_eq!(resolve(&IconRef { key: "stern.png".into(), ..r.clone() }, true, 1.0),
                 Some(dir.join("stern-dark.png")));
      for bad in ["../x", "a/b", "c:", ".", ".."] {
          assert_eq!(resolve(&IconRef { key: bad.into(), ..r.clone() }, false, 1.0), None);
      }
  }
  #[test] fn hi_dpi_allows_512() {
      // 512×512 als stern@2x.png lädt, 512×512 als stern.png nicht; 300 KiB nie.
  }
  ```
  Die bisherigen Tests `icon_keys_cannot_leave_the_icons_folder` gehen auf `resolve` über.
- [ ] **Step 2: Run** `cargo test -p planora-app --lib plugin_icons` → FAIL.
- [ ] **Step 3: Implement** Modul und Umstellung der drei Stellen; Baum und Umschalter bleiben ohne Plug-in-Symbole unverändert.
- [ ] **Step 4: Run** `cargo test -p planora-app --lib plugin_icons; cargo test -p planora-app --test plugin_tree --test plugin_workspace` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 3: Symbole für dunkles Design und hohe DPI`.

### Task 4: `run-command-in` mit Arbeitsbereich und Ziel

**Files:** Create `crates/planora-app/tests/common/plugin_rig.rs` (aus `tests/plugin_workspace.rs` gezogen: `orte`, `Rig`, `raw`; Einstiege mit den Namen der Task-5-Tests: `rig()` (mit `test-faelle`), `rig_mit(&[Pakete])`, `rig_ohne_plugins()`); Modify `crates/planora-plugin-host/src/{lib.rs,runtime.rs}`, `crates/planora-app/src/{plugin_document.rs,plugins.rs,shell_panels.rs,canvas/window.rs,app.rs}`, `crates/planora-app/tests/plugin_workspace.rs` (nutzt `plugin_rig`), `plugins/test-faelle/src/lib.rs`, Pakete; Test `crates/planora-plugin-host/tests/runtime.rs`, `crates/planora-app/tests/plugin_command_context.rs`

**Interfaces – Produces:**
- `Instance::run_command_in` (Task 1) mit Umsetzung: V4 ruft `run-command-in` (Frist Befehl, Fehlertext `Begrenzt<_, ERROR_BYTES>`), V2/V3 `run-command(id)`.
- `PluginHost::run_command_in(&mut self, plugin: &str, command: &str, ctx: CommandContext)`; `PluginHost::run_command(plugin, command)` bleibt als Kurzform mit `CommandContext { workspace: None, target: None }`.
- `plugin_document::run_command_in(ws: &mut Workspace, plugin: &str, command: &str, ctx: CommandContext)` ersetzt `run_command` (gleicher Ablauf: Werkzeuge beenden, `deliver`, `publish`, Aufruf, `apply_commits`).
- Aufrufer: `canvas/window.rs` und `shell_panels.rs` (Leiste der Fläche) mit `workspace: Some(<Arbeitsbereich>)`; `plugins::run_keys` mit dem Arbeitsbereich aus `c.workspace`; `Plugins::addins_menu` führt nicht mehr selbst aus, sondern liefert die Wahl: `pub fn addins_menu(&mut self, ui: &mut egui::Ui, manage: bool) -> (MenuRequest, Option<(String, String)>)`; `app.rs` ruft damit `plugin_document::run_command_in(ws, …, CommandContext { workspace: <angemeldeter Command.workspace>, target: None })` (damit gilt auch hier ein Befehl = ein Schritt). Menü, Leiste, Zusatzmodule und Statusknopf reichen den angemeldeten `Command.workspace` als Kontext durch; kein Aktivieren oder Wechseln des Arbeitsbereichs.

**Consumes:** Task 1.

- [ ] **Step 1: Failing Tests**
  ```rust
  // planora-plugin-host/tests/runtime.rs
  #[test] fn context_reaches_0_4() {
      let (mut i, host) = starten("test-faelle", &Engine::new().unwrap());
      i.run_command_in("kontext", &CommandContext { workspace: Some("pruef".into()), target: Some(42) }).unwrap();
      assert!(meldungen(&host).iter().any(|t| t == "kontext Some(\"pruef\") Some(42)"));
  }
  // planora-app/tests/plugin_command_context.rs
  #[test] fn canvas_toolbar_passes_workspace() { /* Knopf „kontext“ in der Leiste von „pruef“ ⇒ Meldung mit Some("pruef") */ }
  #[test] fn addins_menu_runs_as_one_step() {
      // Befehl „transaktion“ über Datei → Zusatzmodule: genau ein Rückgängig-Schritt
      assert_eq!(r.undo_len(), vorher + 1);
  }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test runtime context_reaches; cargo test -p planora-app --test plugin_command_context` → FAIL.
- [ ] **Step 3: Implement** Host, die vier Aufrufer, `plugin_rig.rs`; `test-faelle`: Befehl `kontext` (in Arbeitsbereich `pruef` und in der Leiste) meldet `format!("kontext {:?} {:?}", ctx.workspace, ctx.target)`; `run-command` in `test-faelle` reicht an `run-command-in` mit leerem Kontext weiter. Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test plugin_workspace --test plugins --test keymap_plugins` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 4: run-command-in mit Arbeitsbereich und Ziel`.

### Task 5: Einhängepunkte in Menü, Modell-Leiste und Körper-Kontextmenü

**Files:** Create `crates/planora-app/src/plugin_places.rs`; Modify `crates/planora-app/src/{lib.rs,app.rs (create_menu, insert_menu, inspect_menu),shell_panels.rs (bottom_field),browser.rs (Körperzeile),plugins.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-app/tests/plugin_places.rs`

**Interfaces – Produces:**
- ```rust
  /// Die Plug-in-Befehle an `place`, gruppiert nach Plug-in (Name, Kennung), in Anmeldereihenfolge.
  pub fn commands_at(ws: &Workspace, place: CommandPlace) -> Vec<PlacedGroup>;
  pub struct PlacedGroup { pub plugin: String, pub name: String, pub commands: Vec<PluginCommand> }
  /// Hängt die Befehle an `place` ans Ende eines Menüs: nichts ohne Befehle; sonst eine Trennlinie,
  /// je Plug-in mit einem Befehl ein Eintrag (Symbol, Beschriftung, Taste), mit mehreren ein
  /// Untermenü mit dem Plug-in-Namen. `enabled` sperrt wie die eingebauten Einträge des Menüs.
  /// Liefert die Wahl.
  pub fn menu_entries(ui: &mut egui::Ui, ws: &Workspace, place: CommandPlace, enabled: bool) -> Option<(String, String)>;
  /// Dasselbe für eine Gruppe der Modell-Werkzeugleiste (`ToolbarCreate` nach den Erstellen-Knöpfen,
  /// `ToolbarModify` nach Verrunden/Fase); Knöpfe mit Symbol (Task 3) und Tooltip, `seen` wie die
  /// eingebauten Knöpfe.
  pub fn toolbar_entries(ui: &mut egui::Ui, ws: &Workspace, place: CommandPlace, enabled: bool, dark: bool, seen: &mut Vec<(String, egui::Rect)>) -> Option<(String, String)>;
  /// Die Plätze der Leiste, die es gibt; `ToolbarInspect` fehlt (keine Prüfen-Gruppe) und fällt
  /// auf `MenuInspect` zurück.
  pub fn effective(place: CommandPlace) -> CommandPlace;
  ```
- `create_menu` → `MenuCreate`, `insert_menu` → `MenuInsert`, `inspect_menu` → `MenuInspect` und (über `effective`) `ToolbarInspect`, **der Rückfall nur für Befehle, die nicht schon `MenuInspect` haben (kein Doppeleintrag; Test `inspect_fallback_no_duplicate`)**; Sperre wie das Menü (`read_only`, offene Skizze bzw. Zeichnung wie die eingebauten Einträge). Gewählt ⇒ `plugin_document::run_command_in(ws, plugin, cmd, CommandContext { workspace: <angemeldeter Command.workspace>, target: None })` (kein Wechsel des Arbeitsbereichs).
- Körper-Kontextmenü (`browser.rs`, nach Material/Eigenschaften): `TreeBody`-Befehle; ohne `model-read` (`ws.plugins.host.allowed_now(id, Right::ModelRead)`) gesperrt mit `on_disabled_hover_text(tr!("plugin-place-needs-model-read"))`; gewählt ⇒ `Action::PluginCommand(plugin, command, tip)` ⇒ `run_command_in(…, CommandContext { workspace: None, target: Some(tip.0) })`. **Kennung des Körpers = `FeatureId` seiner Spitze (`BodyRow::tip`)**, dieselbe Zahlenart wie `sketch-info.id`.
- `menu.addins` bleibt `addins_menu` (nur Befehle mit `MenuAddins`).

**Consumes:** Task 2 (`PluginCommand.places`, `icon`), Task 3 (`plugin_icons::icon_ref`, `texture`), Task 4 (`run_command_in`).

- [ ] **Step 1: Failing Tests** (`tests/plugin_places.rs`, Beschriftungen über accesskit wie `tests/center_of_mass.rs::inspect_entries_disabled`):
  ```rust
  #[test] fn builtin_menus_unchanged_without_places() {
      let leer = menu_labels(&mut rig_ohne_plugins(), app::create_menu);
      let alt = menu_labels(&mut rig_mit(&["beispiel-flaeche-0-3"]), app::create_menu);
      assert_eq!(leer, alt);
      for m in [app::insert_menu, app::inspect_menu] { /* ebenso */ }
  }
  #[test] fn builtin_toolbar_unchanged_without_places() {
      // die Beschriftungen und Rechtecke der Modell-Leiste (Funktion in `shell_panels.rs` beim Bau benennen, `bottom_buttons` ist nur ein Arbeitsname) nach einem Bild: gleiche Beschriftungen und Rechtecke
  }
  #[test] fn placed_commands_at_end_of_create() {
      let leer = menu_labels(&mut rig_ohne_plugins(), app::create_menu);   // lokal gebildet
      let l = menu_labels(&mut rig(), app::create_menu);
      assert_eq!(&l[..leer.len()], &leer[..]);
      assert_eq!(l.last().unwrap(), "Test-Fälle");          // Untermenü: zwei Befehle an menu.create
  }
  #[test] fn toolbar_create_button_runs() { /* Knopf „platz-erstellen“ in bottom_buttons; Klick ⇒ Meldung „befehl platz-erstellen“ */ }
  #[test] fn toolbar_inspect_falls_back_to_menu() { /* „platz-pruefen“ steht in inspect_menu, nicht in bottom_buttons */ }
  #[test] fn body_menu_needs_model_read() {
      // ohne Recht: Eintrag „platz-koerper“ gesperrt; mit Recht: Klick ⇒ Meldung „kontext None Some(<tip>)“
  }
  #[test] fn open_sketch_locks_placed_entries() { /* wie eingebaute Einträge gesperrt */ }
  ```
  (`platz-koerper` meldet in `test-faelle` seinen Kontext wie `kontext`.)
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_places` → FAIL.
- [ ] **Step 3: Implement** `plugin_places.rs` und die fünf Einhängepunkte (je ein Aufruf am Ende der Gruppe, `ui.separator()` nur innerhalb von `menu_entries`/`toolbar_entries`); Schlüssel `plugin-place-needs-model-read` (de/en).
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test center_of_mass --test shell_commands --test context_menu_edges --test graphit_style` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 5: Befehle in Menü, Leiste und Körper-Kontextmenü`.

### Task 6: Kontextmenü auf der Fläche

**Files:** Create `crates/planora-app/src/canvas/context_menu.rs`; Modify `crates/planora-plugin-host/src/{runtime.rs,lib.rs}`, `crates/planora-app/src/{canvas.rs,canvas/tool.rs,canvas/view.rs,plugin_canvas.rs}`, `plugins/test-faelle/src/lib.rs`, Pakete; Test `crates/planora-plugin-host/tests/canvas.rs`, `crates/planora-app/tests/plugin_context_menu.rs`

**Interfaces – Produces:**
- `Instance::context_menu` (V4: Export `context-menu`, Frist Oberfläche, Ergebnis `Begrenzt<Vec<MenuItem>, MAX_MENU_BYTES>` mit `MAX_MENU_BYTES = 64 * (size_of::<MenuItem>() + MAX_COMMAND_STRING) + REST`).
- `PluginHost::context_menu(&mut self, plugin: &str, workspace: &str, at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem>`: Ausfall oder Fehler ⇒ `vec![]` (Ausfall zählt wie bisher); danach `check_menu`:
  ```rust
  /// Kürzt auf höchstens `MAX_MENU_ITEMS` (64) Einträge, entfernt Einträge mit `level` ≥ `MAX_MENU_DEPTH` (3)
  /// oder `level` > vorheriges + 1, Befehle, die das Plug-in nicht angemeldet hat, leere Untermenüs
  /// und doppelte/führende/abschließende Trennlinien. Gekürzt ⇒ ein Log-Hinweis je Plug-in-Start.
  pub fn check_menu(items: Vec<MenuItem>, known: &dyn Fn(&str) -> bool) -> (Vec<MenuItem>, bool);
  pub const MAX_MENU_ITEMS: usize = 64; pub const MAX_MENU_DEPTH: u8 = 3;
  ```
- `canvas::tool`: Rechtsklick ohne Werkzeug legt zusätzlich zum unveränderten `CanvasEvent::Context` in `CanvasViewState.context_ask: Option<ContextAsk>` ab:
  `pub struct ContextAsk { pub screen: egui::Pos2, pub at: [f64; 2], pub ids: Vec<u64> }` – `ids` = Treffer unter dem Zeiger (`SpatialIndex::query` mit Pick-Toleranz), ausgewählte zuerst. Mit Werkzeug bleibt es `tool-ended(context)` ohne Menü.
- `plugin_canvas::deliver`: nach dem Zustellen des `Context`-Ereignisses einer 0.4-Instanz `host.context_menu(…)`; nicht leer ⇒ `CanvasViewState.menu = Some(CanvasMenu { screen, items, target: ids.first().copied() })`.
- `canvas::context_menu::show(ui: &mut egui::Ui, menu: &CanvasMenu, labels: &dyn Fn(&str) -> String) -> MenuOutcome` mit `pub enum MenuOutcome { Open, Closed, Chosen(String) }`: `egui::Area` am Punkt, Stil `theme::menu_style`, Untermenüs über `icons::submenu`; Esc, Klick daneben oder Werkzeugstart schließen. `Chosen(cmd)` ⇒ `run_command_in(ws, plugin, cmd, CommandContext { workspace: Some(ws_id), target })`. Beschriftung eines Befehls = seine angemeldete Beschriftung, eines Untermenüs der Text seines Schlüssels.

**Consumes:** Task 1, Task 4.

- [ ] **Step 1: Failing Tests**
  ```rust
  // planora-plugin-host: Modultest
  #[test] fn menu_is_checked() {
      let m = |level, kind| MenuItem { level, kind };
      let (out, cut) = check_menu(vec![m(0, MenuKind::Separator), m(0, MenuKind::Command("a".into())),
          m(0, MenuKind::Submenu("s".into())), m(1, MenuKind::Command("b".into())),
          m(3, MenuKind::Command("b".into())), m(0, MenuKind::Command("fremd".into()))], &|c| c != "fremd");
      assert_eq!(out.len(), 3); assert!(cut);
      let (out, _) = check_menu((0..100).map(|_| m(0, MenuKind::Command("a".into()))).collect(), &|_| true);
      assert_eq!(out.len(), MAX_MENU_ITEMS);
  }
  // planora-app/tests/plugin_context_menu.rs
  #[test] fn right_click_shows_plugin_menu_with_submenu() {
      // Element 1 auf „pruef“, Rechtsklick darauf ⇒ Menü mit „fl-zeichnen“, Trennlinie, Untermenü „Ebene“
  }
  #[test] fn choosing_runs_command_with_workspace() { /* Wahl „kontext“ ⇒ Meldung „kontext Some(\"pruef\") Some(1)“, ein Schritt */ }
  #[test] fn right_click_with_tool_ends_tool_without_menu() { /* tool-ended(context), kein Menü */ }
  #[test] fn empty_answer_shows_nothing() { /* Rechtsklick ins Leere (ids leer) ⇒ test-faelle antwortet [] ⇒ kein Area */ }
  #[test] fn giant_menu_is_cut() { /* id 99 ⇒ 1000 Einträge Tiefe 5 ⇒ höchstens 64 gezeigt */ }
  #[test] fn endless_context_menu_counts_as_failure() {
      // „menue-endlos-an“, dann Rechtsklick: kein Menü, Bild < 2,5 s; dreimal ⇒ Plug-in aus (EntryState)
  }
  #[test] fn zero_three_gets_no_menu() { /* beispiel-flaeche-0-3: Rechtsklick ⇒ nur `context`, kein Area */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host menu_is_checked; cargo test -p planora-app --test plugin_context_menu` → FAIL.
- [ ] **Step 3: Implement** Host-Aufruf, `check_menu`, `ContextAsk`, Zustellung, `context_menu.rs`. `test-faelle` `context-menu`: Arbeitsbereich `pruef`, `ids` leer ⇒ `[]`; `ids` enthält 99 ⇒ 1000 Einträge mit `level` 0..5; sonst `[command("fl-zeichnen"), separator, submenu("menue-ebene"), level 1 command("kontext")]`; Schalter-Befehl `menue-endlos-an` ⇒ Endlosschleife. Schlüssel `menue-ebene` in den Sprachdateien von `test-faelle`. Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test plugin_canvas --test canvas_input --test canvas_select` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 6: Kontextmenü auf der Fläche`.

### Task 7: Tooltips auf der Fläche und an Baumknoten

**Files:** Create `crates/planora-app/src/canvas/tooltip.rs`; Modify `crates/planora-plugin-host/src/{runtime.rs,lib.rs,services.rs (Baumprüfung: tooltip ≤ MAX_TEXT)}`, `crates/planora-app/src/{canvas/view.rs,canvas/tool.rs,plugin_canvas.rs,plugin_tree.rs,browser.rs}`, `plugins/test-faelle/src/lib.rs`, Pakete; Test Modultests in `canvas/tooltip.rs`, `crates/planora-app/tests/plugin_tooltip.rs`

**Interfaces – Produces:**
- `Instance::tooltip` (V4: Export `tooltip`, Frist Oberfläche, Ergebnis `Begrenzt<Option<String>, ERROR_BYTES>`); `PluginHost::tooltip(&mut self, plugin: &str, workspace: &str, id: u64) -> Option<String>`: Fehler/Ausfall ⇒ `None`; Text gekürzt auf `MAX_TOOLTIP = 1 << 10` Bytes (`raw::clip_to`), leerer Text ⇒ `None`.
- ```rust
  pub const TOOLTIP_REST: f64 = 0.5;      // Sekunden Ruhe
  #[derive(Default)]
  pub struct TooltipCache { /* je (WsRef, id): Option<String>; Stand der Ebenen */ }
  impl TooltipCache {
      /// Antwort aus dem Speicher oder über `fetch` (genau einmal je Kennung bis zum Leeren).
      pub fn get_or_fetch(&mut self, w: WsRef, id: u64, fetch: impl FnOnce() -> Option<String>) -> Option<String>;
      /// Leert die Einträge von `ids` (nach `upsert`/`remove`, aus `CanvasCall`).
      pub fn forget(&mut self, w: WsRef, ids: &[u64]);
      /// Leert alles eines Bereichs (Bereichswechsel, `clear-layer`) bzw. alles (Umgebung, Task 11).
      pub fn forget_workspace(&mut self, w: WsRef);
      pub fn clear(&mut self);
  }
  ```
  `TooltipCache` liegt im `CanvasBridge` (je Tab), `CanvasBridge::apply` ruft `forget` für die Kennungen in `upsert`/`remove`.
- `canvas::view::show_in`: ruht der Zeiger `TOOLTIP_REST` s über `view.hover = Some(id)` ohne Werkzeug (Zeit aus `ui.input(|i| i.time)` seit letzter Bewegung), wird `tooltip_ask = Some((w, id))` gesetzt; `plugin_canvas::deliver` holt die Antwort (nur 0.4) in den Speicher; gezeichnet wird mit `response.on_hover_text` aus dem Speicher. Während des Wartens nichts.
- Baum: `TreeNode.tooltip` (geprüft ≤ `MAX_TEXT` in `services::check_tree`) erscheint als `on_hover_text` der Baumzeile in `browser.rs` und im Arbeitsbereichs-Baum.

**Consumes:** Task 1.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn tooltip_asked_once_per_id() {
      let mut c = TooltipCache::default(); let mut n = 0;
      for _ in 0..3 { c.get_or_fetch(w(), 1, || { n += 1; Some("a".into()) }); }
      c.get_or_fetch(w(), 2, || { n += 1; None });
      c.get_or_fetch(w(), 2, || { n += 1; None });
      assert_eq!(n, 2);
      c.forget(w(), &[1]);
      c.get_or_fetch(w(), 1, || { n += 1; None });
      assert_eq!(n, 3);
  }
  // tests/plugin_tooltip.rs
  #[test] fn tooltip_after_rest() { /* Zeiger über Element 1, 0,4 s ⇒ kein Tooltip; 0,6 s ⇒ „Maß 10 × 5“ */ }
  #[test] fn giant_tooltip_is_clipped() { /* Element 2 ⇒ 2-KiB-Text ⇒ gezeigt höchstens 1024 Bytes */ }
  #[test] fn upsert_clears_cached_tooltip() { /* Befehl „tooltip-neu“ ändert Element 1 ⇒ neue Antwort */ }
  #[test] fn tree_node_tooltip_shows() { /* Baumknoten mit tooltip ⇒ Hover-Text */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --lib canvas::tooltip; cargo test -p planora-app --test plugin_tooltip` → FAIL.
- [ ] **Step 3: Implement** Host, Speicher, Ruhe-Erkennung, Zeichnen. `test-faelle` `tooltip`: id 1 ⇒ `"Maß 10 × 5"` (nach `tooltip-neu`: `"Maß 20 × 5"`), id 2 ⇒ 2048 × `'x'`, sonst `None`; Baumknoten `knoten-a` mit `tooltip: Some("Knoten A")`. Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test canvas_perf --test plugin_tree` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 7: Tooltips auf Fläche und Baum`.

### Task 8: Statuszeile: Meldungen, Verlauf, Fortschritt

**Files:** Create `crates/planora-app/src/plugin_status.rs`; Modify `crates/planora-plugin-host/src/{runtime.rs (ui.status, ui.progress, ui.progress-done roh in roh_binden_0_4),lib.rs (HostEvent, Recorder)}`, `crates/planora-app/src/{lib.rs,plugins.rs (handle, show),shell_panels.rs (status_line, Klick, Fortschritt),state.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`, `plugins/test-faelle/src/lib.rs`, Pakete; Test `crates/planora-app/src/plugin_status.rs` (Modultests), `crates/planora-app/tests/plugin_status.rs`

**Interfaces – Produces:**
- `HostCalls` (mit leeren Vorgaben): `fn status(&mut self, _s: StatusText) {}`, `fn progress(&mut self, _key: &str, _label: &str, _fraction: Option<f32>) {}`, `fn progress_done(&mut self, _key: &str) {}`, mit
  `pub struct StatusText { pub level: StatusLevel, pub text: String, pub expires_s: u32, pub button: Option<(String, String)> }` (Text und Knopfbeschriftung schon übersetzt über `PluginTexts`, Knopf = (Beschriftung, Befehls-Id); Texte ≤ `MAX_TEXT`, Argumente wie `i18n.text`).
- `HostEvent::Status { plugin: String, status: StatusText }`, `HostEvent::Progress { plugin: String, key: String, label: String, fraction: Option<f32> }`, `HostEvent::ProgressDone { plugin: String, key: String }`. `ui.message` bleibt `HostEvent::Message`.
- `fraction` wird auf [0, 1] begrenzt, `NaN` ⇒ unbestimmt; höchstens 16 Balken je Plug-in (mehr: der älteste fällt weg).
- ```rust
  pub const HISTORY: usize = 50;
  pub struct StatusEntry { pub plugin: String, pub level: StatusLevel, pub text: String, pub at: f64, pub expires_s: u32, pub button: Option<(String, String)> }
  #[derive(Default)]
  pub struct StatusLog { /* VecDeque<StatusEntry>, Balken je (plugin, key) mit Reihenfolge */ }
  impl StatusLog {
      pub fn push(&mut self, e: StatusEntry);                       // ältere als HISTORY fallen weg
      /// Die Meldung für die Statuszeile zur Zeit `now`: die jüngste, solange nicht abgelaufen
      /// (`expires_s == 0`: bis zur nächsten).
      pub fn current(&self, now: f64) -> Option<&StatusEntry>;
      pub fn history(&self) -> impl Iterator<Item = &StatusEntry>;   // jüngste zuerst
      pub fn progress(&mut self, plugin: &str, key: &str, label: String, fraction: Option<f32>);
      pub fn progress_done(&mut self, plugin: &str, key: &str);
      /// Der jüngste Balken und die Zahl aller Balken.
      pub fn shown_progress(&self) -> Option<(&ProgressBar, usize)>;
      /// Ein Plug-in läuft nicht mehr: Balken weg, Knöpfe im Verlauf gesperrt.
      pub fn plugin_stopped(&mut self, plugin: &str);
  }
  pub struct ProgressBar { pub plugin: String, pub key: String, pub label: String, pub fraction: Option<f32> }
  ```
  `StatusLog` liegt in `Plugins`. `HostEvent::Message` kommt zusätzlich in den Verlauf (Stufe aus `Level`, `expires_s: 0`), läuft für die Anzeige aber wie heute über `state.message`/`plugin_message` (`take_messages().pop()` bleibt für die Anzeige); `StatusLog::current` zeigt `Status`-Einträge, bei beiden gewinnt die jüngste Meldung; `expires_s: 0` = bis zur nächsten Meldung. Alle Meldungen gehen in den Verlauf.
- `shell_panels::status_line`: steht eine aktuelle Plug-in-Meldung an, zeigt sie Text in der Farbe der Stufe (Erfolg: `theme::palette(dark).success` oder vorhandene Erfolgsfarbe) und rechts den Knopf; Klick auf die Statuszeile öffnet `egui::Popup` mit dem Verlauf (Liste, Knöpfe bedienbar, solange das Plug-in läuft). Rechts ein `egui::ProgressBar` (ohne Anteil `.animate(true)`) mit Text und „+n“. Knopf ⇒ `run_command_in(ws, plugin, cmd, CommandContext { workspace: aktueller Arbeitsbereich des Tabs, target: None })`.

**Consumes:** Task 1, Task 4.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn status_expires_and_stays_in_history() {
      let mut l = StatusLog::default();
      l.push(entry("a", 0.0, 2)); assert_eq!(l.current(1.0).unwrap().text, "a");
      assert!(l.current(2.5).is_none()); assert_eq!(l.history().count(), 1);
      l.push(entry("b", 3.0, 0)); assert_eq!(l.current(1e6).unwrap().text, "b");
  }
  #[test] fn history_keeps_fifty() { /* 60 ⇒ 50, jüngste zuerst */ }
  #[test] fn newest_progress_shown_with_count() { /* a, b ⇒ (b, 2); done(b) ⇒ (a, 1); done(a) ⇒ None */ }
  // tests/plugin_status.rs
  #[test] fn status_with_button_runs_command() { /* „status-knopf“ ⇒ Text „Fertig: 3“, Knopf „Rückgängig“ ⇒ Meldung „befehl status-ziel“ */ }
  #[test] fn all_messages_of_a_frame_reach_history() { /* „status-viele“ ⇒ 50 Einträge, Statuszeile zeigt die letzte */ }
  #[test] fn progress_appears_and_goes() { /* „fortschritt“ ⇒ Balken; „fortschritt-fertig“ ⇒ weg */ }
  #[test] fn stopped_plugin_locks_history_buttons() { /* set_enabled(false) ⇒ Knopf gesperrt, Balken weg */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --lib plugin_status; cargo test -p planora-app --test plugin_status` → FAIL.
- [ ] **Step 3: Implement** rohe Bindung `ui.status`/`ui.progress`/`ui.progress-done` (Texte, Schlüssel und Argumente gezählt vor dem Kopieren wie `ui.message`), `Recorder`, `StatusLog`, Statuszeile, Verlauf. Schlüssel: `status-history-title`, `status-history-empty`, `status-progress-more` (de/en). `test-faelle`: `status-knopf` (`success`, `"status-fertig"` mit `n = 3`, 2 s, Knopf `"status-rueck"` → `status-ziel`), `status-ziel`, `status-viele` (60 Meldungen), `fortschritt` (`"a"`, 0,5), `fortschritt-fertig`. Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test plugins --test plugins_language` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 8: Statusmeldungen, Verlauf und Fortschritt`.

### Task 9: Einstellungen eines Plug-ins

**Files:** Create `crates/planora-plugin-host/src/settings.rs`, `crates/planora-app/src/plugin_settings.rs`; Modify `crates/planora-project/src/config.rs` (`PluginConfig.settings`), `crates/planora-plugin-host/src/{lib.rs (PluginState, plugin_states, start, check_registration),runtime.rs (settings.get roh)}`, `crates/planora-app/src/{lib.rs,plugins.rs (states_from_config, write_states),addins_window.rs,detach/place.rs (DIALOG_KEYS)}`, `crates/planora-i18n/languages/{de,en}.ftl`, `docs/superpowers/offene-punkte.md`, `plugins/test-faelle/src/lib.rs`, Pakete; Test `crates/planora-project/src/config.rs` (Modultests), `crates/planora-plugin-host/src/settings.rs` (Modultests), `crates/planora-app/tests/plugin_settings.rs`

**Interfaces – Produces:**
- `PluginConfig.settings: BTreeMap<String, String>` mit `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`; `PluginState.settings: BTreeMap<String, String>` (zählt für „Vorgabewerte fallen weg“ nicht als Vorgabe, wenn nicht leer); `states_from_config` und `write_states` reichen es durch.
- `settings.rs`:
  ```rust
  pub const MAX_SETTINGS: usize = 200; pub const MAX_SETTING_VALUE: usize = 4 << 10; pub const MAX_SETTINGS_TOTAL: usize = 64 << 10;
  pub fn check_settings(s: &BTreeMap<String, String>) -> Result<(), String>;   // Schlüssel ≤ MAX_COMMAND_STRING, Summe Schlüssel+Werte
  /// Werte eines Dialogs als Text: Text → Text, Zahl → Wert in mm/Grad (`f64` mit Punkt, wie `format_number`),
  /// Schalter → "true"/"false", Auswahl → Kennung, Tabelle → gewählte Zeile oder "".
  pub fn values_to_settings(values: &[(String, FieldValue)]) -> BTreeMap<String, String>;
  /// Der Dialog mit den gespeicherten Werten vorbelegt (unbekannte Schlüssel stören nicht).
  pub fn prefill(d: &Dialog, s: &BTreeMap<String, String>) -> Dialog;
  /// `old` mit `new` überschrieben; geändert = Schlüssel mit anderem Wert. Schlüssel, die nur in `old` stehen, bleiben.
  pub fn merge(old: &BTreeMap<String, String>, new: BTreeMap<String, String>) -> (BTreeMap<String, String>, Vec<String>);
  ```
- `check_registration`: `settings`-Dialog wie andere Dialoge geprüft, höchstens `MAX_SETTINGS` Felder, keine `Pick`- und keine `Preview`-Felder ⇒ sonst `Load(plugin-settings-invalid)`.
- `PluginHost::settings_dialog(&self, id: &str) -> Option<Dialog>` (vorbelegt), `PluginHost::settings(&self, id: &str) -> BTreeMap<String, String>`, `PluginHost::apply_settings(&mut self, id: &str, values: &[(String, FieldValue)]) -> Result<(), String>`: `merge`, `check_settings`, speichern im Zustand, `HostEvent::Changed`, bei Änderungen `on_settings(changed)` (nur 0.4, Aufruf nicht vom Nutzer ausgelöst im Sinne von Task 10). `HostInfo.settings` beim Start aus dem Zustand (über der Grenze: leer plus Log). `settings.get(key)` liest den Zustand der laufenden Instanz über das Postfach (`HostCalls::settings_get(&self, key: &str) -> Option<String>`, Vorgabe `None`).
- `plugin_settings.rs`: `pub struct SettingsDialog { plugin: String, dialog: OpenPluginDialog }`, `pub fn open(ws: &mut Workspace, plugin: &str)`, `pub fn show(ctx: &egui::Context, ws: &mut Workspace)` – zeigt den Dialog mit `.dock_key("plugin_settings")` (neuer Schlüssel in `DIALOG_KEYS`), `Changed` geht nicht ans Plug-in, OK ⇒ `apply_settings` und `plugins::persist`, Abbrechen ⇒ nichts. Zahlen in der Anzeigeeinheit (vorhandene Umrechnung der Dialogfelder), gespeichert in mm/Grad; ein Einheitenwechsel ändert keine Werte und löst kein `on-settings` aus.
- `addins_window.rs`: neue `Action::Settings(String)`, Knopf `tr!("addins-settings")` („Einstellungen …“) beim gewählten, laufenden 0.4-Plug-in mit `settings`.

**Consumes:** Task 1.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn empty_settings_not_written() {        // config.rs
      let json = serde_json::to_string(&PluginConfig::default()).unwrap();
      assert!(!json.contains("settings"));
  }
  #[test] fn settings_roundtrip_in_config() { /* settings {"gitter": "5"} ⇒ lesen ⇒ gleich */ }
  #[test] fn settings_limits() {                  // settings.rs
      assert!(check_settings(&n_werte(200, 10)).is_ok());
      assert!(check_settings(&n_werte(201, 1)).is_err());
      assert!(check_settings(&n_werte(1, 4097)).is_err());
      assert!(check_settings(&n_werte(20, 4000)).is_err());   // > 64 KiB zusammen
  }
  #[test] fn unknown_setting_fields_are_kept() {
      let (m, changed) = merge(&map(&[("alt", "1"), ("gitter", "5")]), map(&[("gitter", "10")]));
      assert_eq!(m, map(&[("alt", "1"), ("gitter", "10")])); assert_eq!(changed, vec!["gitter"]);
  }
  #[test] fn number_stored_in_mm() { /* FieldValue::Number((25.4, "1 in")) ⇒ "25.4" */ }
  // tests/plugin_settings.rs
  #[test] fn settings_button_opens_dialog_and_ok_notifies() {
      // Zusatzmodule → test-faelle → „Einstellungen …“ ⇒ Dialog; gitter = 10; OK ⇒ Meldung „einstellungen [\"gitter\"]“
  }
  #[test] fn settings_survive_restart() { /* nach OK neue App mit derselben config.json ⇒ „einstellung-lesen“ meldet 10 */ }
  #[test] fn settings_survive_write_states() { /* Plug-in abgeschaltet, persist ⇒ config.plugins[id].settings bleibt */ }
  #[test] fn unit_change_sends_no_on_settings() { /* set_length_unit(Zoll) ⇒ keine Meldung „einstellungen …“, Wert bleibt "10" */ }
  #[test] fn settings_dialog_has_dock_key() { /* tests/dialog_dock_keys.rs bleibt grün */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-project config; cargo test -p planora-plugin-host settings; cargo test -p planora-app --test plugin_settings` → FAIL.
- [ ] **Step 3: Implement** Konfiguration, Host, Dialog, Knopf. Schlüssel `addins-settings`, `plugin-settings-invalid`, `plugin-settings-too-large` (de/en). `test-faelle`: `settings: Some(dialog { id: "einstellungen", fields: [gitter: number length 5, name: text ""] })`, `on-settings` meldet `format!("einstellungen {changed:?}")`, Befehl `einstellung-lesen` meldet `settings::get("gitter")`. Pakete neu bauen. In `offene-punkte.md` vermerken: Ältere Programmversionen verlieren beim Schreiben von `config.json` die Plug-in-Einstellungen (unbekannte Felder, siehe oben); diese Version behält sie (Test `settings_survive_write_states`).
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test addins_window --test dialog_dock_keys --test plugins` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 9: Einstellungen eines Plug-ins`.

### Task 10: Zwischenablage: Schreiben, Einfügen, Kopieren, Ausschneiden

**Files:** Modify `crates/planora-plugin-host/src/{lib.rs (Mailbox.user_call, HostEvent::ClipboardWrite, paste/copy/cut),runtime.rs (clipboard.write-text roh)}`, `crates/planora-app/src/{keymap/defaults.rs,keymap/clipboard_keys.rs,keymap/dispatch.rs,commands.rs,plugin_canvas.rs,plugins.rs (show_dialogs, handle)}`, `crates/planora-i18n/languages/{de,en}.ftl`, `plugins/test-faelle/src/lib.rs`, Pakete; Test `crates/planora-plugin-host/tests/host.rs`, `crates/planora-app/tests/plugin_clipboard.rs`, `crates/planora-app/tests/keymap_dispatch.rs`

**Interfaces – Produces:**
- `pub const MAX_CLIPBOARD: usize = 1 << 20;` `HostCalls::clipboard_write(&mut self, _text: &str) -> Result<(), String>` (Vorgabe `Err(unavailable())`); `Recorder`: nur wenn `Mailbox.user_call` ⇒ `HostEvent::ClipboardWrite { plugin, text }`, sonst `Err(tr!("plugin-clipboard-not-allowed"))`; länger als `MAX_CLIPBOARD` (roh vor dem Kopieren geprüft) ⇒ `Err(plugin-clipboard-too-large)`.
- `PluginHost` setzt `user_call = true` nur für `run_command_in`, `canvas_event` mit `CanvasMode::Write`, `dialog_event`, `paste`, `copy`, `cut` (privates `fn invoke_user<T>(…)` neben `invoke`); alle anderen Aufrufe (`init`, Baum, Tooltip, Kontextmenü, Umgebung, Einstellungen, Dokument-Ereignisse) laufen mit `false`.
- `PluginHost::paste(&mut self, plugin: &str, target: ClipTarget, text: &str)`, `copy(&mut self, plugin: &str, target: ClipTarget)`, `cut(&mut self, plugin: &str, target: ClipTarget)` (nur 0.4; Text über `MAX_CLIPBOARD` wird nicht gesendet).
- Neue Aktionen (belegbar): `CanvasCopy, "flaeche.kopieren", "action-canvas-copy", Canvas, [ctrl(Key::C)]`, `CanvasCut, "flaeche.ausschneiden", "action-canvas-cut", Canvas, [ctrl(Key::X)]`, `CanvasPaste, "flaeche.einfuegen", "action-canvas-paste", Canvas, [ctrl(Key::V)]`.
- `clipboard_keys`: `convert_input(ctx, typing, convert: bool)` wandelt auch für `Area::Canvas` (`dispatch.rs`: `area == Area::Sketch || area == Area::Canvas`); `PasteLatch` bekommt `pub text: Option<String>` (Text des letzten umgewandelten `Event::Paste` im Bild); `pub fn take_paste_text(ctx: &egui::Context) -> Option<String>`.
- `commands.rs`: `CanvasCopy`/`CanvasCut` ⇒ `plugin_canvas::clipboard(ws, Clip::Copy | Clip::Cut)`, `CanvasPaste` ⇒ `Clip::Paste(text)` nur mit Text aus `take_paste_text` (leere Zwischenablage ⇒ nichts). Ziel `ClipTarget::Canvas(<Arbeitsbereich>)` der Fläche mit Tastaturfokus.
- Plug-in-Dialog: hat ein Plug-in-Dialog den Fokus und kein Textfeld die Tastatur, gehen `Event::Copy`/`Cut`/`Paste(text)` des Fensters als `copy`/`cut`/`paste` mit `ClipTarget::Dialog(<Dialog-Id>)` an sein Plug-in (in `Plugins::show_dialogs`).
- `HostEvent::ClipboardWrite` ⇒ `ctx.copy_text(text)` in `Plugins::frame`.

**Consumes:** Task 1, Task 4.

- [ ] **Step 1: Failing Tests**
  ```rust
  // planora-plugin-host/tests/host.rs
  #[test] fn clipboard_write_only_when_user_triggered() {
      host.run_command("planora.test-faelle", "ablage-schreiben");
      assert!(events(&mut host).iter().any(|e| matches!(e, HostEvent::ClipboardWrite { text, .. } if text == "hallo")));
      host.apply_settings("planora.test-faelle", &[("gitter".into(), zahl(7.0))]).unwrap(); // on-settings: nicht vom Nutzer
      assert!(meldungen(&mut host).iter().any(|t| t.contains("ablage-verboten")));
      assert!(!events(&mut host).iter().any(|e| matches!(e, HostEvent::ClipboardWrite { .. })));
  }
  #[test] fn giant_clipboard_refused() { /* „ablage-riesig“ (2 MiB) ⇒ Fehlermeldung, kein Event */ }
  // planora-app/tests/plugin_clipboard.rs
  #[test] fn paste_on_canvas_reaches_plugin() { /* Fokus auf „pruef“, Event::Paste("abc") ⇒ Meldung „eingefuegt canvas pruef abc“ */ }
  #[test] fn paste_without_canvas_focus_sends_nothing() { /* Modell aktiv bzw. Textfeld fokussiert ⇒ keine Meldung */ }
  #[test] fn copy_writes_system_clipboard() { /* Event::Copy auf „pruef“ ⇒ platform_output enthält Copied("kopiert") */ }
  #[test] fn paste_into_plugin_dialog() { /* Dialog offen, kein Textfeld fokussiert ⇒ „eingefuegt dialog <id> abc“ */ }
  #[test] fn zero_three_gets_no_paste() { /* beispiel-flaeche-0-3 ⇒ nichts, kein Fehler */ }
  // tests/keymap_dispatch.rs
  #[test] fn canvas_clipboard_keys_are_bindable() { /* CanvasPaste auf Strg+Umschalt+V umbelegt ⇒ Strg+V tut nichts */ }
  ```
  Der Test deckt auch `init`, `tooltip` und `context-menu` ab (Meldung `ablage-verboten`, kein `ClipboardWrite`). Task 11 ergänzt im ersten Test denselben Fall für `on-environment`.
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test host clipboard; cargo test -p planora-app --test plugin_clipboard --test keymap_dispatch` → FAIL.
- [ ] **Step 3: Implement** Host, Tasten, Umwandlung, Zustellung. Schlüssel `plugin-clipboard-not-allowed`, `plugin-clipboard-too-large`, `action-canvas-copy`, `action-canvas-cut`, `action-canvas-paste` (de/en). `test-faelle`: `ablage-schreiben` ⇒ `clipboard::write_text("hallo")`; `ablage-riesig`; `on-paste` meldet `format!("eingefuegt {art} {id} {text}")`; `on-copy` ⇒ `write_text("kopiert")`; `on-cut` meldet `"ausgeschnitten"`; `init`, `tooltip`, `context-menu`, `on-settings` und `on-environment` versuchen `write_text` und melden bei `Err` `"ablage-verboten"`. Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test keymap_plugins` (die Skizzen-Zwischenablage-Tests in `keymap_dispatch` bleiben grün) → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 10: Zwischenablage für Plug-ins`.

### Task 11: Umgebung: Design, Einheit, Sprache

**Files:** Modify `crates/planora-plugin-host/src/lib.rs` (`set_environment`, `deliver_environment`, `HostInfo` beim Start), `crates/planora-app/src/{workspace.rs (set_theme, set_length_unit, set_language),plugins.rs (environment, show),plugin_canvas.rs (Tooltip-Speicher leeren)}`, `plugins/test-faelle/src/lib.rs`, Pakete; Test `crates/planora-plugin-host/tests/host.rs`, `crates/planora-app/tests/plugin_environment.rs`

**Interfaces – Produces:**
- `PluginHost::set_environment(&mut self, e: Environment)`: merkt den Stand (für `HostInfo` später gestarteter Instanzen: `theme`, `unit`, `decimal`; `language` wie `set_language`) und setzt ein Merkzeichen, wenn er sich geändert hat. `PluginHost::deliver_environment(&mut self) -> bool`: höchstens einmal je Aufruf an jede laufende 0.4-Instanz `on_environment(&e)`; `true`, wenn etwas zugestellt wurde.
- `plugins::environment(dark: bool) -> Environment` aus `planora_i18n::current()` (`id()`, `decimal()`) und `planora_i18n::current_unit()` (`Millimeter` ⇒ `LengthUnit::Mm`, `Zoll` ⇒ `LengthUnit::Inch`).
- `Workspace::set_theme`, `set_length_unit`, `set_language` rufen `self.plugins.host.set_environment(plugins::environment(dark))` (Design aus dem aktiven Tab, wo nicht übergeben); `plugins::show` ruft einmal je Bild `deliver_environment()` und leert bei `true` alle `TooltipCache` (Task 7) und die Baumknoten der Plug-ins (`plugin_tree` neu holen). Beim Start wird die Umgebung vor `start_all` gesetzt (`HostInfo` stimmt ab dem ersten `init`).

**Consumes:** Task 1, Task 7 (`TooltipCache::clear`).

- [ ] **Step 1: Failing Tests**
  ```rust
  // planora-plugin-host/tests/host.rs
  #[test] fn environment_once_per_frame() {
      host.set_environment(env(Theme::Dark, LengthUnit::Mm, "de"));
      host.set_environment(env(Theme::Dark, LengthUnit::Inch, "de"));
      assert!(host.deliver_environment());
      assert_eq!(meldungen_mit(&mut host, "umgebung"), vec!["umgebung dark inch , de"]);
      assert!(!host.deliver_environment());
  }
  #[test] fn host_info_carries_environment() { /* set_environment vor start_all ⇒ init meldet „start dark inch , de“ */ }
  // planora-app/tests/plugin_environment.rs
  #[test] fn theme_unit_language_reach_plugin() {
      // ws.set_theme(false); ws.set_length_unit(Zoll); ws.set_language(&english()) im selben Bild ⇒ genau eine Meldung
      // „umgebung light inch . en“
  }
  #[test] fn environment_clears_tooltips() { /* Tooltip gespeichert; set_language ⇒ nächster Hover fragt neu */ }
  #[test] fn zero_three_gets_no_environment() { /* beispiel-flaeche-0-3 läuft weiter, kein Aufruf */ }
  ```
  Dazu im Test `clipboard_write_only_when_user_triggered` (Task 10) den Fall `on-environment` ergänzen.
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test host environment; cargo test -p planora-app --test plugin_environment` → FAIL.
- [ ] **Step 3: Implement** Host, Setter, Zustellung. `test-faelle`: `on-environment` meldet `format!("umgebung {theme} {unit} {decimal} {language}")` (Fälle klein: `light`/`dark`, `mm`/`inch`); `init` meldet `start …` mit denselben Werten aus `host-info`. Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 plus `cargo test -p planora-app --test plugins_language --test plugin_tooltip --test settings_window` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 11: Umgebung an Plug-ins melden`.

### Task 12: `beispiel-flaeche` 0.4, Doku und Abschlussprüfung

**Files:** Modify `plugins/beispiel-flaeche/{plugin.toml,src/lib.rs,languages/de.ftl,languages/en.ftl,icons/}` (neu `flaeche-dark.png`, `flaeche@2x.png`), `crates/planora-plugin-host/tests/data/beispiel-flaeche.*`, `crates/planora-app/tests/beispiel_flaeche.rs`, `docs/plugins/entwickler.md`, `docs/plug-ins.md`, `docs/superpowers/offene-punkte.md`; Test `crates/planora-app/tests/beispiel_flaeche.rs`

**Interfaces – Produces:**
- `beispiel-flaeche` `api = "0.4"`, `version = "0.2.0"`: `context-menu` mit „Löschen“ und Untermenü „Ebene“ (Befehle zum Verschieben in eine andere Ebene), `tooltip` mit Maßen (`"{b} × {h} mm"` bzw. Länge), Einstellung „Gitterweite“ (`number`, `length`, Vorgabe aus heutigem Wert; `on-settings` ⇒ `canvas::set_grid`), nach „Löschen“ `ui.status(success, …, 5 s, Knopf „Rückgängig“ → Befehl `rueckgaengig`)`, Befehl „Rechteck“ zusätzlich `places: ["menu.create"]` (in Leiste des Arbeitsbereichs bleibt er; der Befehl bekommt `ctx.workspace` aus der Anmeldung, die App wechselt den Bereich nicht), `on-copy` schreibt die Auswahl als Text, `on-paste` legt Text als Elemente an (ein Schritt), `on-environment` holt Beschriftungen neu.
- `beispiel-hallo` bleibt 0.2.0, unverändert (Paket bytegleich).
- Doku: `entwickler.md` neue Abschnitte „Befehlsplätze“, „Kontextmenü und Tooltips“, „Statuszeile und Fortschritt“, „Einstellungen“, „Zwischenablage“, „Umgebung“, „Symbole (dunkel, @2x)“, „Versionsregel (0.2, 0.3 und 0.4)“ inkl. `run-command-in` (und dass `run-command` bei 0.4 nie gerufen wird) und der Körperkennung (`FeatureId` der Spitze); Grenzen-Tabelle ergänzt. `plug-ins.md` (Nutzer): „Einstellungen …“, Verlauf der Statuszeile, Kopieren/Einfügen auf der Fläche.

**Consumes:** Tasks 1–11.

- [ ] **Step 1: Failing Tests** (`tests/beispiel_flaeche.rs`):
  ```rust
  #[test] fn flaeche_0_4_context_menu_deletes_with_undo_button() {
      // Rechteck zeichnen, Rechtsklick ⇒ „Löschen“ ⇒ Element weg, ein Schritt; Statuszeile mit „Rückgängig“ ⇒ Element zurück
  }
  #[test] fn flaeche_tooltip_shows_size() { /* Rechteck 20×10 ⇒ „20 × 10 mm“ */ }
  #[test] fn flaeche_grid_setting_applies_and_persists() { /* Gitterweite 2 ⇒ Raster 2 mm, nach Neustart ebenso */ }
  #[test] fn flaeche_rectangle_in_create_menu() { /* „Rechteck“ unter Erstellen, Klick ⇒ der Befehl meldet `ctx.workspace` = Arbeitsbereich der Anmeldung und startet dort das Werkzeug (kein Bereichswechsel durch die App) */ }
  #[test] fn hallo_still_0_2() { /* Manifest api "0.2", version "0.2.0", Befehl nur unter Zusatzmodule */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test beispiel_flaeche` → FAIL.
- [ ] **Step 3: Implement** Plug-in (Kopie der Ebenen-Logik aus dem vorhandenen Code, keine neuen Abhängigkeiten), Symbole (aus `flaeche.png` abgeleitet, eigenes Material), Doku; `tools/build-plugins.ps1`; `cd plugins; cargo deny check --config ../deny.toml`.
- [ ] **Step 4: Run** Abschlussprüfung Windows (alle mit `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`):
  - `cargo fmt -p planora-plugin-api -- --check`, ebenso `-p planora-plugin-host`, `-p planora-app`, `-p planora-project`, `-p planora-i18n` → keine Ausgabe;
  - `cargo clippy --workspace --all-targets -- -D warnings` → 0 Warnungen;
  - `cargo test --workspace` → alles grün (bekannte Ausnahmen nur unter WSL/root);
  - `cargo test --workspace --release` für die Messtests (`canvas_perf`, `app_perf_timing`) → grün;
  - `cargo deny check` und in `plugins/` `cargo deny check --config ../deny.toml` → ok;
  - `git status` sauber bis auf die Commit-Dateien. WSL (Ubuntu) und Aufräumen übernimmt der Controller.
- [ ] **Step 5: Commit** `Plug-ins Etappe 4 Task 12: beispiel-flaeche 0.4, Doku und Abschluss`; danach Vault-Notiz, Übergabe in `Projekte/PlanoraCAD/Sessions/` und Roadmap pflegen; Handtest erst nach Dennis' Go.

---

## Spec-Abdeckung

| Spec | Task |
|---|---|
| Vertrag 0.4, `SUPPORTED_APIS`, dritte Welt, „nur 0.4“ | 1 |
| Befehlsplätze: feste Liste, Vorgabe, Unbekannte + Protokoll | 2 |
| Einhängepunkte Menü/Leiste, Untermenü je Plug-in, Trennlinie, eingebaut unverändert, Sperre bei offener Skizze, `toolbar.*`-Rückfall | 5 |
| `tree.body` mit `model-read`, Körperkennung | 5 |
| Kontextmenü: Export, Tiefe 3, 64 Einträge, leer = kein Menü, Werkzeug bleibt `context`, `Ui`-Frist, Fehlerregeln | 6 |
| Tooltips: 500 ms, 1 KiB, Zwischenspeicher bis `upsert`/`remove`/Bereichswechsel, `tree-node.tooltip` | 7 |
| Tooltip-Speicher bei `on-environment` leeren | 11 |
| Statuszeile: `ui.status`, Stufen, Ablauf, Knopf, Verlauf 50, Fortschritt, Regel „letzte Meldung je Bild“ fällt | 8 |
| Einstellungen: Dialog, Knopf, `config.json`, `host-info.settings`, `settings-get`, `on-settings`, Grenzen, unbekannte Felder, Einheit | 9 |
| Zwischenablage: `write-text` (1 MiB, nur Nutzeraufruf), `on-paste`, `on-copy`, `on-cut`, belegbare Tasten | 10 |
| Umgebung: `host-info`-Felder, `on-environment` aus den drei Settern, einmal je Bild | 11 |
| Symbole dunkel/@2x, Grenzen, alle Stellen | 3 (Baum, Umschalter), 5 (Menü, Leiste) |
| `run-command-in`, vier Aufrufer, neue Plätze | 4, 5, 6, 8 |
| Beispiel und Grenzfälle in `test-faelle` | 2, 4, 6–11, 12 |
| 0.2/0.3 laufen unverändert | 1 (eingefrorenes Paket), 6, 10, 11 |
| Konfigurationsregel / offene-punkte-Vermerk | 9 |
| Doku | 12 |

## Abweichungen vom Wortlaut der Spec (mit Grund)

- `host-info.unit` heißt im WIT `length-unit` (mm/inch): `unit` ist schon die Einheit der Zahlenfelder (`none, length, angle`).
- `on-paste`/`on-copy`/`on-cut` bekommen statt `workspace` ein `clip-target` (`canvas(<Arbeitsbereich>)` oder `dialog(<Dialog-Id>)`), weil die Spec auch Plug-in-Dialoge als Ziel nennt.
- „`beispiel-flaeche` (0.3) läuft unverändert“ und „`beispiel-flaeche` wird 0.4“ widersprechen sich; gelöst durch das eingefrorene 0.3-Paket `beispiel-flaeche-0-3.pcplugin` in den Testdaten (Task 1).
- Zwischenablage schreiben „jederzeit“ (Abschnitt Zwischenablage) gilt nicht; es gilt die spätere Festlegung „nur während eines vom Nutzer ausgelösten Aufrufs“.
- Die Modell-Werkzeugleiste hat keine Gruppe „Prüfen“: `toolbar.inspect` steht im Menü „Prüfen“ (Spec-Regel „fällt auf das gleichnamige Menü zurück“).
- `Plugins::addins_menu` führte Befehle bisher direkt am Host aus (ohne `apply_commits` und Werkzeugende); Task 4 leitet ihn über `plugin_document::run_command_in`.

## Selbstprüfung

- Spec-Abdeckung: jede Zeile der Spec hat eine Task (Tabelle oben); Nicht-Ziele (Jobs/Abbrechen, Kontextmenü im 3D/Skizze, SVG) werden nirgends angefasst.
- Namen: `CommandPlace`, `resolve_places`, `CommandContext`, `run_command_in` (Instance, PluginHost, plugin_document), `MenuItem`/`MenuKind`/`check_menu`, `TooltipCache`, `StatusLog`/`StatusText`, `apply_settings`/`settings_dialog`, `ClipTarget`/`paste`/`copy`/`cut`, `set_environment`/`deliver_environment`, `IconRef`/`resolve` – in allen Tasks gleich geschrieben.
- Review Focus 1–5 haben ihre Tests in Task 5, 10, 7/6, 9 und 1.
