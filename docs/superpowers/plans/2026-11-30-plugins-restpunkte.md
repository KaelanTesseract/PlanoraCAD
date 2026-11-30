# Plug-ins Restpunkte (vor dem Push) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alle offenen Plug-in-Punkte aus Etappe 1 bis 7 und dem Katalog (Status OFFEN, OPEN, ZWEIG in den Inventaren) sind erledigt oder begründet als VERALTET vermerkt, bevor master gepusht wird; die Schnittstelle `planora:plugin@1.0.0` bleibt unverändert.

**Architecture:** Kein neues Teilsystem. Die vier Commits des nie gemergten Zweigs `fix/plugins-kleinpunkte` werden sinngemäß auf den heutigen Stand übertragen (Paketcode liegt jetzt in `sdk/planora-plugin-package`, Quell-Hash-Werkzeug heißt `examples/source_hash.rs`). Danach Aufräumen nach Bereichen: Host-Laufzeit (`crates/planora-plugin-host`), Daten und Jobs im Host, Dateien und Dokumentspeicher (`planora-app/src/plugin_files.rs`, `planora-project`), Plug-in-Dokument, Jobs in der App, Verwaltung „Zusatzmodule“, Dialoge, Zeichenfläche (zwei Tasks), Tastatur, Baum/Symbole/Modell lesen, Plug-in-Körper, Beispiel-Plug-ins, SDK/Abhängigkeiten, Kandidaten 1.1, Doku. Punkte, die die WIT bräuchten, werden nur vermerkt.

**Tech Stack:** Rust 2024 (rust-version 1.95), wasmtime 50.0.3, wit-bindgen 0.63, egui/eframe 0.37, usvg 0.50 (vorhanden), tiny-skia (im Baum); Arbeitsbereiche: Programm (Wurzel), `sdk/` (eigenes `Cargo.lock`, `sdk/deny.toml`), `plugins/` (wasm32-wasip2).

**Spec:** `docs/superpowers/specs/2026-11-30-plugins-restpunkte-design.md`. Quelle der Punkte: `.superpowers/sdd/plugins-restpunkte/` (nicht im Git): `inventar-e1-katalog.md` (alle Zeilen), `inventar-e2.md` (nur Zeilen mit Quellzeile bis L3446, also E2-001 bis E2-041), `inventar-e3-e4.md`, `inventar-e5-e7.md`. Was die Spec offen lässt, steht hier als **Festlegung (Plan)**.

## Global Constraints

- Worktree `D:\Testumgebung\PlanoraCAD-plugins-rest`, Zweig `fix/plugins-restpunkte` (ab master efe7bfa9). `D:\Testumgebung\PlanoraCAD` (master) nicht anfassen. **Nie auf C: bauen** (`CARGO_TARGET_DIR` bleibt im Worktree auf D:).
- **WIT unverändert:** `sdk/planora-plugin/wit/plugin.wit` wird in keinem Task geändert. Bräuchte ein Punkt eine WIT-Änderung (neue Funktion, neuer Enum-Fall, neues Feld), wird er nicht gebaut, sondern im Bericht als „Kandidat 1.1“ gemeldet und in Task 17 vermerkt. Feste Fehlerkennungen (Präfix vor `": "`) bleiben gleich; neue Kennungen nur, wo der Task es ausdrücklich festlegt.
- **Verhalten wie Autodesk Fusion**; Abweichungen nur mit Begründung in `docs/superpowers/offene-punkte.md`.
- **Texte nur über `tr!`/`msg!`**, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl` (Plug-in-eigene Texte in `plugins/<name>/languages/*.ftl`). Kommentare deutsch.
- **Dateiformat:** alte Dateien werden bytegleich geschrieben; kein neues Dokument-Format (`FORMAT_VERSION` bleibt). `config.json` ist kein Dokument, aber auch dort bleiben vorhandene Felder bytegleich.
- **Jede Taste belegbar** (Keymap); neue Aktionen in den Einstellungen sichtbar (Test `keymap_plugins`/`keymap_settings`).
- **Neue Dialoge** (`Dialog::new`) mit `.dock_key("…")` aus `detach::DIALOG_KEYS` (Test `dialog_dock_keys`), sonst `.fixed()`; abgedockte Closures leeren außen angelegte Listen am Anfang.
- **Ein Befehl = ein Rückgängig-Schritt**; Abbruch (Esc, Rechtsklick, Werkzeugwechsel) hinterlässt nichts.
- **Pakete neu bauen:** Ändert ein Task Quellen unter `plugins/` oder `sdk/planora-plugin*/` (oder nach Task 1a die Bauskripte `tools/build-plugins.*`), läuft im selben Task `powershell -File tools/build-plugins.ps1` (packt alle vier Plug-ins mit `cargo planora pack` und schreibt über `cargo run -p planora-plugin-host --example source_hash -- plugins/<name> crates/planora-plugin-host/tests/data` die `<name>.quelle-sha256`, ab Task 1a auch `<name>.paket-sha256`). Einchecken: `crates/planora-plugin-host/tests/data/*.pcplugin`, `*.quelle-sha256`, `*.paket-sha256`. Prüft Test `sources_match_packages` (`crates/planora-plugin-host/tests/runtime.rs:298`). Keine Aufnahmen aus `.update-test` einchecken.
- **test-faelle hat 100 Befehle** (`MAX_COMMANDS`, `crates/planora-plugin-host/src/lib.rs:86`): Neue Testfälle bekommen keinen neuen Befehl, sondern laufen über einen vorhandenen Sammelbefehl mit dem Ziel als Fallnummer (Muster `koerper`: Fall = Ziel % 100, siehe Kopfkommentar `plugins/test-faelle/src/lib.rs:60-84`).
- **Prüfen (Programm):** `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`; `cargo fmt -p <crate> -- --check` je Crate (Windows: nie `--all`, os error 206); `cargo clippy -p <crate> --all-targets -- -D warnings`; App-Tests mit `-j 4`; bei Abhängigkeitsänderung `cargo deny check`. LNK1285: genannte PDB in `target/` löschen.
- **Prüfen (`sdk/`):** `cargo test --manifest-path sdk/Cargo.toml -p <crate>`; `cargo clippy --manifest-path sdk/Cargo.toml --all-targets --all-features -- -D warnings`; `cargo fmt --manifest-path sdk/Cargo.toml -p <crate> -- --check`; `cargo deny --manifest-path sdk/Cargo.toml check`.
- **Prüfen (`plugins/`):** `cargo test --manifest-path plugins/Cargo.toml -p <plugin>`; `cargo clippy --manifest-path plugins/Cargo.toml --all-targets -- -D warnings`; `cargo fmt --manifest-path plugins/Cargo.toml -p <plugin> -- --check`.
- **Kein Handtest** in der GUI ohne eigenes Go von Dennis (jedes Mal neu fragen). Kein CI, kein Push.
- **Commit je Task:** `Plug-ins Restpunkte Task N: <Titel>`, letzte Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **Jeder Task** beginnt mit der Prüfung „trifft der Punkt noch zu?“ und endet mit dem Abhaken in `docs/superpowers/offene-punkte.md` (Punkt durchstreichen oder „erledigt (Task N, Commit)“; VERALTET mit Grund) und dem Commit.
- **Volle Prüfung** (Windows und WSL `~/wsl-s6-full.sh`, Ubuntu-Kopie `~/PlanoraCAD`, danach `bash tools/build-plugins.sh` mit gleichen Hashes; danach WSL-Platte aufräumen) macht der Controller nach dem letzten Task, nicht jeder Task.

## Review Focus

1. **Zweig-Übertragung vollständig und ohne alten Pfad:** Keine Datei `crates/planora-plugin-host/src/package.rs` und kein `examples/pack.rs` entstehen wieder; `PackageError::Duplicate` ist eine feste Kennung mit Übersetzung im Programm und in der Tabelle des Test-Hosts – Tests `package_rejects_duplicate_entries`, `package_skips_unsafe_icon_and_language_names` und `kennungen` (Task 1a).
2. **Quell-Hash streng:** Bauskripte zählen mit, Verknüpfungen scheitern, Paketbytes stehen in `<name>.paket-sha256` – Tests `source_hash_rejects_links`, `sources_match_packages`, `packages_match_byte_hash` (Task 1a).
3. **Esc schließt die oberste Rückfrage zuerst** und eine veraltete Ersetzen-Frage wird neu gestellt – Tests `escape_closes_topmost_first`, `stale_replace_question_asks_again` (Task 1c).
4. **Langer Schritt bricht an allen Wegen ab** (anderes Tab, Skizze öffnen, Strg+Y, gesperrtes Tab) mit `step-cancelled` statt `commit`-Fehler – Tests in `crates/planora-app/tests/plugin_document.rs` (Task 6).
5. **Wartende Job-Ergebnisse haben eine Obergrenze** und der Balken bleibt, solange ein Ergebnis wartet – Tests `held_results_have_a_limit`, `bar_stays_while_result_waits` (Task 7).
6. **Keine WIT-Änderung:** `git diff master -- sdk/planora-plugin/wit` ist leer; der Test `linker_kennt_beide_fassungen` bzw. die Vertragstests (`vertrag_belegt`, `vertrag_nebenversion`) bleiben grün.

---

### Task 1a: Zweig übertragen – Paket, Quell-Hash, test-faelle, Laufzeit

Commits `65d0f2db` (Test-Plug-in, Quell-Hash) und der Host-Teil von `ac887df7`/`8b41ec03` für Paket und Laufzeit. Mit `git show <sha> -- <datei>` lesen, sinngemäß übertragen, nicht cherry-picken.

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E1-001 – Icon-Namen und Sprach-Id beim Auspacken auf sichere Zeichen beschränken (`safe_component`); master `sdk/planora-plugin-package/src/package.rs:230-237` nimmt jeden Namen ohne `/`.
- E1-002 – doppelte Einträge (auch doppeltes `plugin.wasm`) ablehnen; master `package.rs:206-212` überschreibt still.
- E1-005 – Quell-Hash zählt `tools/build-plugins.ps1` und `.sh` mit (`ZUSATZ_QUELLEN`, `crates/planora-plugin-host/tests/support/source_hash.rs:42`).
- E1-006 – Hash der Paketbytes als `<name>.paket-sha256` (Zweig: `examples/pack.rs`; master: `examples/source_hash.rs`).
- E1-007 – Verknüpfungen in den Quellen sind ein Fehler (`collect` in `source_hash.rs:12`).
- E1-008 – `shutdown()` markiert die Instanz als tot (`crates/planora-plugin-host/src/runtime.rs:2818-2826`).
- E1-010 – Testfall Args (test-faelle + Host-Test).
- E1-011 – Testfall `subscribe-instant` (Linker `runtime.rs:871`).
- E1-012 – Testfall mehrere kurze Wartezeiten innerhalb der Frist (neben `host_sleep_cannot_outlast_deadline`, `tests/runtime.rs:468`).
- E1-013 – Testfall volle Ressourcentabelle (`MAX_RESOURCES`, `runtime.rs:911`).
- E1-024 – test-faelle zählt `on_result` (`plugins/test-faelle/src/lib.rs:2271`), damit `late_net_result_dropped` die Host-Prüfung erreicht.
- E1-025 – drei deutsche `format_err!`-Texte in `runtime.rs:749,788,810` auf Englisch (interne Fehler, kein Nutzertext).

**Files:**
- Modify: `sdk/planora-plugin-package/src/package.rs`, `sdk/planora-plugin-package/src/lib.rs` (Kennung), `crates/planora-plugin-host/src/texts.rs` (Übersetzung der neuen Kennung), Tabelle des Test-Hosts bzw. `sdk/cargo-planora/src/texte.rs` (wo die Kennungen de/en stehen), `crates/planora-i18n/languages/{de,en}.ftl`
- Modify: `crates/planora-plugin-host/tests/support/source_hash.rs`, `crates/planora-plugin-host/examples/source_hash.rs`, `crates/planora-plugin-host/src/runtime.rs`
- Modify: `plugins/test-faelle/src/lib.rs`, `plugins/test-faelle/languages/{de,en}.ftl`, ggf. `plugins/test-faelle/Cargo.toml`
- Test: `crates/planora-plugin-host/tests/package.rs`, `tests/runtime.rs`, `sdk/planora-plugin-package/tests/kennungen.rs`
- Regenerate: `crates/planora-plugin-host/tests/data/*.pcplugin`, `*.quelle-sha256`, neu `*.paket-sha256`

**Festlegung (Plan):**
- **Neue feste Kennung `duplicate-entry`** (`PackageError::Duplicate { name }`) in `planora-plugin-package`; Programm und Test-Host übersetzen sie; der Gleichheitstest `kennungen.rs` bekommt sie mit.
- **`safe_component`:** erlaubt `[A-Za-z0-9._-]`, kein führender Punkt, nicht leer; unsichere Icon-/Sprachnamen werden übersprungen (nicht das ganze Paket abgelehnt), wie im Zweig.
- **Paket-Hash:** `examples/source_hash.rs` liest nach dem Quell-Hash `<ziel>/<name>.pcplugin` (das Skript kopiert es vorher dorthin) und schreibt `<name>.paket-sha256`. `ZUSATZ_QUELLEN` wird um `tools/build-plugins.ps1` und `tools/build-plugins.sh` erweitert (Zeilenenden werden schon ignoriert).
- **Neue test-faelle-Fälle** (Args, kurze Wartezeiten, `subscribe-instant`, Tabelle füllen, Ergebniszähler) laufen über einen vorhandenen Sammelbefehl mit Fallnummer im Ziel (100 Befehle voll); den Kopfkommentar der Datei ergänzen.

**Tests (neu, Name → prüft):**
- `package_rejects_duplicate_entries` → zweimal `plugin.wasm` bzw. zweimal dieselbe Sprachdatei ergibt `Duplicate`.
- `package_skips_unsafe_icon_and_language_names` → `icons/..x.png`, `languages/a b.ftl` fehlen im Ergebnis, das Paket lädt.
- `source_hash_rejects_links` → Verknüpfung im Plug-in-Ordner (unter Windows nur, wenn das Anlegen gelingt, sonst Test überspringt sich mit Hinweis) ergibt Fehler.
- `packages_match_byte_hash` → SHA-256 jedes `tests/data/<name>.pcplugin` = Inhalt `<name>.paket-sha256`.
- `instance_unusable_after_shutdown` → Aufruf nach `shutdown` meldet tote Instanz statt zu rechnen.
- `args_are_reported`, `subscribe_instant_wakes`, `short_waits_within_deadline_succeed`, `full_resource_table_traps`, `on_result_is_counted_by_the_plugin` (Namen wie im Zweig `8b41ec03`).
- `limiter_error_texts_are_english` → Fehlertexte des Limiters enthalten keine deutschen Wörter.

**Prüfbefehle:**
- `cargo test --manifest-path sdk/Cargo.toml -p planora-plugin-package`; clippy/fmt sdk wie oben
- `powershell -File tools/build-plugins.ps1`
- `cargo test --manifest-path plugins/Cargo.toml -p test-faelle`; `cargo clippy --manifest-path plugins/Cargo.toml --all-targets -- -D warnings`
- `cargo test -p planora-plugin-host`; `cargo clippy -p planora-plugin-host --all-targets -- -D warnings`; `cargo fmt -p planora-plugin-host -- --check`
- `cargo test -p planora-app -j 4 --test plugins --test plugin_dialog` (Kennungs-Übersetzung)

**Abschluss:** Punkte in `docs/superpowers/offene-punkte.md` (Abschnitt „Plug-ins Etappe 1“) als erledigt markieren; committen (`Plug-ins Restpunkte Task 1a: Zweig Paket, Quell-Hash, test-faelle`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 1b: Zweig übertragen – Host: Rechte, Orte, Warteschlangen, `replaced`

Host-Teil von `ac887df7` und `8b41ec03` (ohne Paket/Laufzeit aus Task 1a) plus `planora-update`.

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E1-014 – zusätzliche URL-Fälle in `net_url_rules` (`crates/planora-plugin-host/tests/rights.rs:145`).
- E1-015 – nutzloses `assert_eq!(p.clone(), p)` entfernen (`tests/rights.rs:141`).
- E1-016 – SAFETY-Kommentar zum Zwischenspeicher richtigstellen (`src/places.rs:496-501`).
- E1-017 – Test Deaktivieren während Loading (neben `disabled_not_started`, `tests/host.rs:107`).
- E1-018 – Test Verweigern beantwortet alle wartenden Netzanfragen (neben `deny_saved`, `tests/rights.rs:44`).
- E1-019 – Rollback beim Installieren testbar: `install_with` bekommt ein einspeisbares `rename` (`places.rs:355`).
- E1-020 – volle Warteschlange (1024) bei `deliver()`/`event()` protokolliert einmal einen Hinweis (`src/lib.rs:1025-1110`, `1226-1241`).
- E1-021 – liegen gebliebenes, nicht löschbares `.alt-<id>` blockiert keine Installation (`places.rs`, `install_with`, `remove_dir_all(leftover)?`).
- E1-033 – Test Deinstallieren im Lauf stoppt das Plug-in (neben `uninstall_bundled_refused`, `tests/places.rs:173`).
- E1-034 – `replaced` startet ein Plug-in im Zustand Loading neu (Doc `lib.rs:3160` „Lädt es schon neu, bleibt es dabei“ anpassen).
- E1-036 – veralteten Kommentar „nie in Tests benutzt“ in `crates/planora-update/src/net.rs` (~Z. 120) richtigstellen.

**Files:**
- Modify: `crates/planora-plugin-host/src/{lib.rs,places.rs}`, `crates/planora-update/src/net.rs`
- Test: `crates/planora-plugin-host/tests/{host.rs,rights.rs,places.rs}`

**Festlegung (Plan):**
- **Warteschlangen-Hinweis:** je Plug-in und Warteschlange ein Merker „schon gemeldet“, zurückgesetzt, sobald wieder Platz ist; Text über `msg!` im Plug-in-Protokoll (kein Statuszeilen-Spam).
- **`.alt-<id>`:** ist der Rest nicht löschbar, wird ein neuer Name `.alt-<id>-<n>` gewählt und der alte beim nächsten Start erneut versucht; Fehler nur, wenn auch das scheitert.
- **`replaced` bei Loading:** Lade-Faden wird verworfen (Ergebnis bei Ankunft ignoriert), Neustart mit dem neuen Paket.

**Tests (neu):** `net_url_rules` (erweitert: IPv6-Literale, Port 0, Großschreibung im Host, Benutzerinfo, Prozentkodierung), `disable_while_loading_stays_off`, `deny_answers_all_waiting_net_requests`, `failed_install_rolls_back` (einspeisbares `rename` scheitert beim zweiten Umbenennen → alter Stand liegt wieder an seinem Ort), `full_event_queue_notes_drop_once`, `full_delivery_queue_notes_drop_once`, `undeletable_stale_old_does_not_block_install`, `uninstall_while_running_stops_plugin`, `replaced_restarts_loading_plugin`.

**Prüfbefehle:** `cargo test -p planora-plugin-host`; `cargo test -p planora-update`; clippy und `cargo fmt -p <crate> -- --check` für beide Crates.

**Abschluss:** Punkte in `offene-punkte.md` als erledigt markieren; committen (`Plug-ins Restpunkte Task 1b: Zweig Host-Rechte, Orte, Warteschlangen`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 1c: Zweig übertragen – Oberfläche (Protokoll, Esc, Dialog, Installieren)

App-Teil von `ac887df7` und Commit `40fab9b3`.

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E1-022 – jede Plug-in-Meldung eines Bildes protokollieren, nicht nur die letzte (`crates/planora-app/src/plugins.rs:2233` `.pop()`).
- E1-023 – Esc schließt die oberste Rückfrage zuerst (`plugin_prompts.rs:73,131,184`, `escape_ok` wie im Zweig).
- E1-026 – NaN/inf als Startwerte im Plug-in-Dialog werden 0 (`plugin_dialog.rs`, keine `is_finite`-Prüfung).
- E1-027 – Riesenzahlen wissenschaftlich anzeigen (`value_text_short`, Grenzen ≥ 1e15 und < 1e-9).
- E1-028 – lange Beschriftungen brechen um (`plugin_dialog.rs:430` `layout_no_wrap`, `MAX_LABEL_W = 280`).
- E1-029 – Ausfall-Test über die Knöpfe des Dialogs (statt `dialogs_close_on_failure`, `tests/plugin_dialog.rs:443`).
- E1-030 – Schließen mit dem X-Symbol bricht ab (Test).
- E1-031 – Warnung beim Installieren einer älteren Version als der mitgelieferten (`plugin_prompts.rs`, `plugin_repo.rs`).
- E1-032 – veraltete Ersetzen-Frage neu stellen (`plugin_prompts.rs:349,448`, `plugins.rs:1207`, `existing_version`).
- E1-035 – Einstellungen zeigen bei `model-write` den Hinweis „noch nicht verfügbar“ (Schlüssel `plugin-install-right-unavailable`, bisher nur `plugin_prompts.rs:378`) in `addins_window.rs`/`plugin_settings.rs`.
- E1-037 – dieselbe Herabstufungs-Warnung bei Neuinstallation über den Repo-Link (`plugin_repo.rs`).

**Files:**
- Modify: `crates/planora-app/src/{plugins.rs,plugin_prompts.rs,plugin_dialog.rs,plugin_repo.rs,addins_window.rs,plugin_settings.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`
- Test: `crates/planora-app/tests/{plugins.rs,plugin_dialog.rs,addins_window.rs,plugin_repo.rs}`

**Festlegung (Plan):**
- **Vorher prüfen, ob `model-write` heute noch „nicht verfügbar“ ist** (seit Etappe 6 schreiben Plug-ins Körper). Ist das Recht verfügbar, ist E1-035 VERALTET und der Schlüssel `plugin-install-right-unavailable` wird nur noch für tatsächlich nicht verfügbare Rechte gezeigt.
- **Warntext Herabstufen:** ein Schlüssel `plugin-install-older-than-bundled` (de/en) mit `{ $installing }` und `{ $bundled }`, im Installations- und im Aktualisieren-Dialog; Installieren bleibt möglich (Warnung, kein Verbot).

**Tests (neu):** `every_plugin_message_is_logged`, `escape_closes_topmost_first`, `non_finite_start_values_become_zero`, `huge_numbers_show_scientific`, `long_labels_wrap`, `failure_through_the_dialog_buttons`, `close_icon_cancels`, `install_older_version_warns`, `repo_link_older_version_warns`, `stale_replace_question_asks_again`, `settings_show_unavailable_right` (falls nicht VERALTET).

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test plugins --test plugin_dialog --test addins_window --test plugin_repo --test plugin_settings`; `cargo test -p planora-app -j 4 --lib` (wegen `dialog_dock_keys`); `cargo clippy -p planora-app --all-targets -- -D warnings`; `cargo fmt -p planora-app -- --check`; `cargo test -p planora-i18n`.

**Abschluss:** Punkte in `offene-punkte.md` als erledigt markieren; committen (`Plug-ins Restpunkte Task 1c: Zweig Oberfläche`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 2: Host-Laufzeit, Grenzen und Fehlertexte

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E2-002 – WASI-Aufrufe (z. B. `output-stream.write`) heben bis 128 MiB je Aufruf (Brennstoff `raw.rs:39`); enger begrenzen.
- E2-003 – `WasmStr::to_str` wandelt UTF-16 ganz um, bevor die Länge bekannt ist (`raw.rs`); Länge vorher prüfen.
- E2-018 – langsamer Dienstaufruf überzieht die Wanduhr (2 s/30 s), Frist nur vor dem Warten (`runtime.rs:854`) und danach geprüft.
- E3-025 – Meldung zu `section-upgrade` nennt 65 statt 64 MiB (`runtime.rs:146` `UPGRADE_BYTES`, `runtime.rs:1762`, `raw.rs:1040`).
- E3-026 – Brennstoff-Fehler am Text erkannt (`raw.rs:1039` `contains("fuel allocated for hostcalls …")`).
- E3-027 – Fehlertext `command-string-too-long` steht auch für Bereichs- und Gruppentexte (`lib.rs:440-448`, `de.ftl:4150`).
- E7-019 – wasmtime baut bei jedem Trap einen addr2line-Kontext (`runtime.rs:1540`, `wasm_backtrace_details(Enable)` für die ganze Engine).
- L-E7-018 – Speicherzahlen 1 MiB / 2 MiB / 0,6 MiB vereinheitlichen (`tests/grenzen_speicher.rs:101`, `offene-punkte.md` Z. 3914).
- L-E7-019 – tautologische Prüfungen in `tests/stacktrace.rs` ersetzen.
- L-E7-020 – Test für `MAX_TRACE` 16 KiB (`lib.rs:80,3929`).
- L-E7-036 – Meldung „lädt 1.0“ als Bereich aus der Konstante bilden (wirkt ab 1.1).

**Files:**
- Modify: `crates/planora-plugin-host/src/{runtime.rs,raw.rs,lib.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`
- Test: `crates/planora-plugin-host/tests/{runtime.rs,grenzen_speicher.rs,stacktrace.rs}`

**Festlegung (Plan):**
- **E2-002:** WASI-Ausgabe läuft über eigene `StdoutStream`/`StderrStream`, die je Schreibaufruf höchstens 64 KiB annehmen und den Rest kürzen (Protokoll hat eine eigene Grenze). Lässt wasmtime 50 keine engere Grenze für andere WASI-Aufrufe zu, nur die Ausgabe begrenzen und den Rest im Bericht als Grenze nennen.
- **E2-003:** Vor `to_str` die Länge in Code-Einheiten gegen die Grenze des jeweiligen Feldes prüfen (dieselbe Grenze wie bei UTF-8); Überschreitung ist derselbe Fehler wie heute bei zu langen Texten.
- **E2-018:** Dienste mit Schleifen (Lesen in Stücken, Modellabfragen über viele Elemente) fragen die Restfrist über den Store ab und brechen mit der vorhandenen Fristkennung ab; einzelne Kern-Operationen bleiben unteilbar (siehe E6-010, nicht in diesem Plan).
- **E3-025:** Meldung nennt `MAX_BYTES` (64 MiB), nicht `UPGRADE_BYTES`.
- **E3-026:** Erkennung über den Fehlertyp (`wasmtime::Trap`/`downcast_ref`), falls wasmtime 50 einen eigenen Typ liefert; sonst bleibt der Textvergleich, abgesichert durch einen Test, der genau diesen Text erzeugt (dann VERALTET mit Grund „kein Typ in wasmtime 50“).
- **E3-027:** Kennung `command-string-too-long` bleibt (Plug-ins sehen sie); nur der übersetzte Text nennt „Befehl, Arbeitsbereich oder Gruppe“, mit Platzhalter für die Art.
- **E7-019:** zwei Engines: die normale mit `wasm_backtrace_details(Disable)`, eine zweite für Entwicklungs-Einträge (`Origin::Dev`) mit `Enable`; der Stacktrace im Entwicklermodus bleibt wie heute.
- **L-E7-036:** Text mit `{ $from }`/`{ $to }`; solange Minor 0 ist, zeigt er „1.0“ wie heute.

**Tests (neu):** `wasi_write_is_capped` (Schreiben von 1 MiB über stdout kommt gekürzt an, kein Brennstofffehler), `utf16_length_checked_before_conversion`, `slow_service_respects_deadline`, `section_upgrade_message_names_64_mib`, `fuel_exhaustion_is_detected` (falls Typ vorhanden), `area_and_group_texts_have_own_message`, `release_engine_has_no_backtrace_details` / `dev_engine_has_backtrace_details`, `trace_is_cut_at_max_trace`; `stacktrace.rs` ohne Prüfungen, die immer wahr sind.

**Prüfbefehle:** `cargo test -p planora-plugin-host`; `cargo test -p planora-plugin-host --release --test grenzen_speicher`; `cargo test -p planora-app -j 4 --test plugin_dev`; clippy/fmt für `planora-plugin-host`.

**Abschluss:** Punkte in `offene-punkte.md` als erledigt markieren (Speicherzahl in Z. 3914 angleichen); committen (`Plug-ins Restpunkte Task 2: Host-Laufzeit und Grenzen`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 3: Host – Datenordner und Stückweises Schreiben

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E5-013 – kein Verzeichnis-fsync nach dem Umbenennen unter Unix (`crates/planora-plugin-host/src/stuecke.rs:169` nur `file.sync_all()`).
- E5-014 – Groß/Klein-Schlüssel bei neuer Datei (`stuecke.rs`): zwei Namen, die sich nur in der Schreibweise unterscheiden, auf Windows/macOS als dieselbe Datei behandeln.
- E5-015 – leere `.planora-part` bleibt nach abgelehntem erstem `append` (`stuecke.rs`).
- E5-016 – Test für eine Verknüpfung `<rel>.planora-part` (`tests/data.rs`).
- E5-019 – mitgelieferte Kopie gleicher Kennung teilt den Datenordner; Entfernen löscht auch ihre Daten (`src/data.rs`).
- E5-020 – nach `data-full` bleiben leere Ordner (`data.rs`).
- E5-022 – TOCTOU-Kommentar in `data.rs` ergänzen (Grenze benennen).
- E5-050 – reproduzierbarer Test für das Wettrennen Entfernen gegen Start-Faden (neben `remove_while_loading_leaves_no_data_folder`, `tests/data.rs:596`).

**Files:** Modify `crates/planora-plugin-host/src/{stuecke.rs,data.rs}`, ggf. `src/places.rs` (Datenordner-Wurzel); Test `crates/planora-plugin-host/tests/data.rs`.

**Festlegung (Plan):**
- **E5-019:** Entfernen eines installierten Plug-ins löscht den Datenordner nur, wenn keine mitgelieferte Kopie gleicher Kennung bleibt (gemeinsame Daten wie bei Fusion-Add-ins je Kennung); kein eigener Ordner je Fundort (wäre eine Datenwanderung).
- **E5-014:** Schlüssel der offenen Anhänge ist der Pfad nach `to_lowercase` auf Windows und macOS, unverändert auf Linux.
- **E5-050:** Wettrennen über einen Test-Haken (Schranke im Start-Faden, nur `#[cfg(test)]`/Feature der Tests), damit der Ablauf deterministisch ist.

**Tests (neu):** `dir_synced_after_rename` (Unix, `#[cfg(unix)]`, prüft Aufruf über einen Zähler-Haken), `case_variants_share_one_append`, `rejected_first_append_leaves_no_part`, `part_link_is_refused`, `remove_keeps_data_of_bundled_copy`, `data_full_leaves_no_empty_dirs`, `remove_races_start_thread_deterministic`.

**Prüfbefehle:** `cargo test -p planora-plugin-host --test data`; `cargo test -p planora-plugin-host`; clippy/fmt `planora-plugin-host`.

**Abschluss:** Punkte in `offene-punkte.md` (Abschnitt „Plug-ins Etappe 5“) als erledigt markieren; committen (`Plug-ins Restpunkte Task 3: Datenordner und Anhänge`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 4: Host – Jobs, Entwicklermodus, Rechteprotokoll; Tests `plugin_dev`

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E5-024 – `end_long_step` ohne Dienste (`crates/planora-plugin-host/src/lib.rs:3880`): Dienste mitgeben, damit offene Abschnitte sauber enden.
- E5-033 – Doku-Kommentar „greift/lebt“ in `src/jobs.rs` an die richtige Stelle.
- E5-034 – Panik nach dem Abbruch meldet `crashed` statt `cancelled` (`jobs.rs`).
- E5-035 – direkte Tests für die Review-Funde 2 und 5 aus Etappe 5 T9 (`tests/jobs.rs`; Funde im Ledger E5 nachlesen).
- E5-041 – Test für Reihenfolge und zweiten Absturz in `Loading` (`tests/host.rs`).
- E4-013 – Prüfung des Schreibens in die Zwischenablage je Aufrufer (Hauptinstanz, Job, Dialog) statt nur über test-faelle (`tests/host.rs`, `crates/planora-app/tests/plugin_clipboard.rs`).
- L-E7-010 – `watch_dev` stempelt nach dem Laden; Schreiben dazwischen geht verloren (`src/dev.rs`).
- L-E7-011 – Dev-Plug-in nach gescheitertem Laden weiter überwacht, Neuzeichnen je Sekunde (`dev.rs`).
- L-E7-012 – unlesbare mtime gilt als fehlende Datei (`dev.rs`).
- L-E7-017 – Protokoll überlebt Entfernen; `revoke` protokolliert auch ohne Recht (`src/rights.rs`).
- L-E7-001 – Test `taste_neu_laden_ist_belegbar` nutzt `set_global` statt `with_lang` (`crates/planora-app/tests/plugin_dev.rs:91,565,572`).
- L-E7-002 – Changed-Prüfung `plugin_dev.rs:494` prüft womöglich nichts.
- L-E7-009 – `SETTLE` im Fokustest ungeprüft (Abfrage 1 s länger als `SETTLE`).
- L-E7-044 – Verdrahtung der Fenster (`load_folder`, Einstellungen) testen, nicht nur Bestandteile (`plugin_dev.rs:81-108`).
- L-E7-045 – Rückweg in den Grundzustand und Host-Zustände nach `set_dev_mode` prüfen (`plugin_dev.rs:89-107`).

**Files:** Modify `crates/planora-plugin-host/src/{lib.rs,jobs.rs,dev.rs,rights.rs}`; Test `crates/planora-plugin-host/tests/{jobs.rs,host.rs,dev.rs,rights.rs}`, `crates/planora-app/tests/{plugin_dev.rs,plugin_clipboard.rs,plugin_watch.rs}`.

**Festlegung (Plan):**
- **E5-034:** Ist das Abbruch-Merkmal gesetzt, meldet jede spätere Panik `cancelled` (feste Kennung aus Etappe 7), nicht `crashed`.
- **L-E7-010:** Stempel (Größe, Zeit) vor dem Laden nehmen; weicht er nach dem Laden ab, sofort erneut laden.
- **L-E7-011:** nach gescheitertem Laden weiter überwachen (damit ein neuer Bau lädt), aber Neuzeichnen nur bei geändertem Stempel.
- **L-E7-012:** unlesbare mtime = „unverändert“ plus einmaliger Protokollhinweis; nur `NotFound` gilt als fehlend.
- **L-E7-017:** Entfernen leert das Protokoll des Plug-ins; `revoke` ohne gewährtes Recht protokolliert nichts.
- **L-E7-009:** Fokustest wartet in einer Schleife mit Obergrenze auf den Zustand statt fester Zeit; `SETTLE` wird als Konstante geprüft.

**Tests (neu):** `end_long_step_closes_sections`, `panic_after_cancel_reports_cancelled`, `review_find_2_*`/`review_find_5_*` (konkreter Name nach Fund), `second_crash_while_loading_keeps_order`, `clipboard_write_checked_per_caller`, `write_during_load_triggers_reload`, `failed_dev_load_no_idle_repaint`, `unreadable_mtime_is_not_missing`, `remove_clears_log`, `revoke_without_right_logs_nothing`, `dev_windows_are_wired`, `dev_mode_off_restores_state`; bestehende `plugin_dev.rs`-Tests auf `with_lang` umstellen.

**Prüfbefehle:** `cargo test -p planora-plugin-host`; `cargo test -p planora-app -j 4 --test plugin_dev --test plugin_clipboard --test plugin_watch`; clippy/fmt `planora-plugin-host`, `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 4, 5, 7) als erledigt markieren; committen (`Plug-ins Restpunkte Task 4: Jobs, Entwicklermodus, Rechteprotokoll`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 5: Dateien, atomares Schreiben, Dokumentspeicher, Konfiguration

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E2-009 – TOCTOU bei `folder.*` (Prüfung und Zugriff getrennt, kein `openat`); Lösung `cap-std` (`crates/planora-app/src/plugin_files.rs`).
- E2-012 – mehrere Dateifilter werden zu einer Endungsliste zusammengelegt; Filterwahl im Dialog anbieten (`plugin_files.rs`).
- E2-033 – `write_atomic` versucht bei `AlreadyExists` der Hilfsdatei nicht erneut (`plugin_files.rs:427-455`).
- E2-034 – Schreiblogik dreifach (`plugin_files.rs:427`, `crates/planora-plugin-host/src/places.rs:554`, `crates/planora-project/src/fsutil.rs:109`/`atomic_write_unique`); auf eine Funktion in `planora-project::fsutil` zusammenführen.
- E2-035 – `fsutil::atomic_copy` folgt Verweisen auf die feste `<to>.tmp` (`fsutil.rs:109-125`).
- E2-036 – Endungen wie `tar.gz` fallen aus den Filtern (`crates/planora-plugin-host/src/services.rs:491`).
- E2-037 – Testlücken: `folder.write`-Fehlerpfad, Griffe alter Generation, egui-Klicks auf Ordner-Nachfrage und Datei-Dialog (`tests/plugin_files.rs`).
- E5-017 – `anhaenge()` verliert den Eintrag bei Panik in `f` (`plugin_files.rs`).
- E5-018 – Append-Pfad fest; zwei Plug-ins auf demselben Ziel teilen ihn (`plugin_files.rs`).
- E2-014 – Aufräum-Meldungen (Format 24) nur nach stderr (`crates/planora-project/src/docstore.rs:617,627,636` `eprintln!`).
- E2-015 – Aufräumen nach jeder Autosicherung mit geänderten Bytes (Leistung) (`docstore.rs`).
- E2-016 – „Speichern unter“ kopiert beschädigte Daten ohne Größengrenze (`docstore.rs`).
- E2-017 – liegt am Pfad einer `.bin` ein Ordner, kommt nur ein allgemeiner Fehler (`docstore.rs`).
- E4-001 – `Config` verliert unbekannte Felder beim Schreiben (`crates/planora-project/src/config.rs:30-35`); künftig erhalten.

**Files:** Modify `crates/planora-app/src/plugin_files.rs`, `crates/planora-plugin-host/src/{places.rs,services.rs}`, `crates/planora-project/src/{fsutil.rs,docstore.rs,config.rs}`, ggf. `Cargo.toml` (cap-std), `deny.toml`, `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-app/tests/{plugin_files.rs,plugin_save_as.rs,plugin_settings.rs}`, `crates/planora-project/tests/*` (docstore, config).

**Festlegung (Plan):**
- **E2-009:** `cap-std` nur einbauen, wenn `cargo deny check` die Lizenz (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT) annimmt; Ordnerzugriffe öffnen dann den freigegebenen Ordner einmal als `cap_std::fs::Dir` und arbeiten relativ. Scheitert die Lizenzprüfung oder wird der Umbau größer als der Task, Punkt im Bericht mit Grund offen lassen (nicht halb bauen).
- **E2-034:** eine gemeinsame Funktion `fsutil::write_atomic(path, bytes)` (eindeutiger Hilfsname, Neuversuch bei `AlreadyExists`, Verweisprüfung, Datei- und unter Unix Ordner-sync); Host und App rufen sie. Damit sind E2-033 und E2-035 mit erledigt.
- **E2-012/E2-036:** Filter bleiben getrennt (je Filter ein Eintrag im System-Dialog, wie Fusion); mehrteilige Endungen werden per Endungsvergleich auf den ganzen Namen geprüft.
- **E5-018:** Append-Pfad enthält die Plug-in-Kennung (`<ziel>.<id>.planora-part`).
- **E2-014:** Meldungen gehen ins Programmprotokoll (vorhandener Logger der App), nicht mehr nach stderr; kein Dialog.
- **E2-015:** Aufräumen nur, wenn sich die Liste der Abschnitte geändert hat (nicht bei jeder Byte-Änderung).
- **E2-016:** „Speichern unter“ prüft die Größe jeder Abschnittsdatei gegen dieselbe Grenze wie das Lesen, beschädigte werden nicht kopiert (Meldung).
- **E4-001:** `Config` bekommt `#[serde(flatten)] extra: serde_json::Map` und schreibt unbekannte Felder zurück; eine Datei ohne unbekannte Felder bleibt bytegleich (Test). Ältere Programmversionen bleiben, wie sie sind (Grenze im Bericht).

**Tests (neu):** `folder_access_survives_swapped_link` (nur mit cap-std), `filters_stay_separate`, `write_atomic_retries_on_existing_temp`, `atomic_copy_refuses_link_at_temp`, `multi_part_extension_matches`, `folder_write_error_path`, `stale_generation_handle_refused`, `folder_prompt_click_through_egui`, `append_entry_survives_panic`, `two_plugins_have_own_append_path`, `cleanup_messages_go_to_log`, `save_as_skips_oversized_section`, `dir_at_bin_path_has_own_error`, `config_keeps_unknown_fields`, `config_without_extras_is_byte_identical`.

**Prüfbefehle:** `cargo test -p planora-project`; `cargo test -p planora-plugin-host`; `cargo test -p planora-app -j 4 --test plugin_files --test plugin_save_as --test plugin_settings`; `cargo deny check`; clippy/fmt für `planora-project`, `planora-plugin-host`, `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 2, 4, 5) als erledigt markieren; committen (`Plug-ins Restpunkte Task 5: Dateien, atomares Schreiben, Dokumentspeicher`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 6: Plug-in-Dokument – lange Schritte, Abschnitte, Budget

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E2-013 – Zeichnungs-Zwischenspeicher laufen bei jedem Plug-in-Commit ab, auch ohne Modelländerung (`crates/planora-app/src/plugin_document.rs`, `apply_commits` :966).
- E2-019 – nach dem Verdrängen alter Rückgängig-Schritte zählt das Speicherbudget geteilte Abschnitte nicht (`crates/planora-feature/src`, `plugin_document.rs`).
- E2-020 – ausgeschaltetes Plug-in: Öffnen nimmt Schema aus `found[0]` (Stelle suchen, ggf. VERALTET).
- E2-022 – Plug-in-Update bei offenem Dokument lässt ausstehenden Abschnitt still gesperrt.
- E2-023 – Testlücken: Speichern während Umstellung, leerer Schlüssel bei `begin`, Wachstum über die Summe.
- E5-023 – `publish_tab` ruft `cancel_stale_long_steps` nicht (`plugin_document.rs:848` ff.).
- E5-025 – gesperrtes Tab bricht langen Schritt nicht ab (bisher nur Doku).
- E5-026 – Skizze öffnen bricht den langen Schritt erst beim nächsten `publish`/`sync` ab (`plugin_document.rs:269` ff.).
- E5-027 – Strg+Y bricht ebenfalls nur verzögert ab.
- E5-028 – Test `no_document_no_state` schwach.
- E5-029 – kein Test für `replace_state`/Texte.
- E5-030 – `section_revs` wird je `publish` geklont.
- E5-031 – Prüfung auf verlorenen Commit vergleicht `model_rev` statt `section_rev`.
- E5-032 – `counted_sections` startet leer.
- E5-040 – Doku von `sync` erwähnt `recovered` nicht.

**Files:** Modify `crates/planora-app/src/plugin_document.rs`, ggf. `crates/planora-app/src/{app.rs,commands.rs}` (Aufrufstellen Skizze öffnen, Wiederholen), `crates/planora-feature/src/` (Budget-Zählung); Test `crates/planora-app/tests/plugin_document.rs`.

**Festlegung (Plan):**
- **Langer Schritt:** Ein Helfer `cancel_long_steps_now(reason)` wird an allen Stellen gerufen, die den Tab für Plug-ins sperren oder ihn wechseln (`publish_tab`, Skizze öffnen, Wiederholen, `plugin_block` wird wahr); das Plug-in bekommt `step-cancelled`, kein Verlaufsschritt bleibt. Rückgängig/Wiederholen selbst bleiben ein Schritt.
- **E2-013:** Zwischenspeicher nur ablaufen lassen, wenn der Commit das Modell (nicht nur Plug-in-Abschnitte) ändert.
- **E2-019:** Budget zählt geteilte Abschnitte einmal je Inhalt (Zählung über die Kennung des geteilten Puffers), auch nach dem Verdrängen.
- **E2-022:** Nach einem Update mit offenem Dokument wird die Umstellung angestoßen wie beim Öffnen; scheitert sie, sichtbare Meldung statt stiller Sperre.
- **E5-030/E5-032:** `section_revs` als geteilte Struktur (Rc/Arc) mit Kopie nur bei Änderung; `counted_sections` wird beim Öffnen aus dem Dokument gefüllt.

**Tests (neu):** `commit_without_model_change_keeps_drawing_cache`, `budget_counts_shared_sections_after_eviction`, `disabled_plugin_open_uses_active_schema`, `update_with_open_document_migrates`, `save_during_migration`, `begin_with_empty_key`, `growth_over_sum_refused`, `publish_tab_cancels_long_step`, `locked_tab_cancels_long_step`, `open_sketch_cancels_long_step`, `redo_cancels_long_step`, `no_document_no_state` (verschärft), `replace_state_texts`, `lost_commit_uses_section_rev`, `counted_sections_filled_on_open`.

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test plugin_document --test plugin_jobs --test plugin_publish_perf`; `cargo test -p planora-feature`; `cargo test -p planora-app --release --test plugin_publish_perf -- --ignored` (Messtest, falls so markiert); clippy/fmt `planora-app`, `planora-feature`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 2, 5) als erledigt markieren; committen (`Plug-ins Restpunkte Task 6: Plug-in-Dokument`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 7: Job-Ergebnisse, Fortschrittsbalken, Statusmeldungen

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E5-036 – zurückgestellte Ergebnisse bei offenem langem Schritt ohne Obergrenze (`crates/planora-app/src/plugins.rs`, `deliver_jobs`).
- E5-046 – Ergebnisse warten bei gesperrtem Tab ohne Obergrenze der Wartezeit (gleiche Ursache).
- E5-037 – Test für gehaltene Jobs nach dem Ende des Plug-ins.
- E5-038 – Balken verschwindet, während ein Ergebnis noch wartet (`plugin_status.rs`).
- E5-039 – eine überlange Kommentarzeile (Stelle per `rg` über 100 Zeichen in den T10-Dateien finden).
- L-E7-008 – `late_net_result_dropped` zeitabhängig (ein Bild); stabil machen (nutzt den Zähler aus Task 1a).
- E4-028 – reiner Hinweis (`info`) des aktiven Tabs weicht einer Plug-in-Meldung aus einer Fläche in einem anderen Fenster (`state.rs`).

**Files:** Modify `crates/planora-app/src/{plugins.rs,plugin_status.rs,state.rs}`; Test `crates/planora-app/tests/{plugin_jobs.rs,plugin_status.rs,plugins.rs}`.

**Festlegung (Plan):**
- **Obergrenze:** höchstens 64 wartende Ergebnisse je Plug-in und höchstens 256 MiB Ergebnisbytes; darüber wird das älteste mit `cancelled: …` an `on-job` zugestellt, sobald zugestellt werden darf, und protokolliert. Keine Zeitgrenze (Fusion bricht laufende Befehle auch nicht nach Zeit ab).
- **E4-028:** Eine Meldung verdrängt `info` nur im Tab bzw. Fenster, aus dem sie kommt.

**Tests (neu):** `held_results_have_a_limit`, `held_results_dropped_after_plugin_end`, `bar_stays_while_result_waits`, `late_net_result_dropped` (ohne Bildzählung, wartet auf Zustand), `info_kept_for_message_from_other_window`.

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test plugin_jobs --test plugin_status --test plugins`; clippy/fmt `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 4, 5, 7) als erledigt markieren; committen (`Plug-ins Restpunkte Task 7: Job-Ergebnisse und Status`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 8: Verwaltung „Zusatzmodule“, Katalog, Protokollfenster, Orte

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- K-003 – Katalog-Details: neueste Version und verlangte Rechte beim Öffnen aus dem Plug-in-Repo holen (`crates/planora-app/src/addins_window.rs`, `plugin_catalog.rs`, `planora-update` plugin_source).
- E5-009 – Katalog-Merker nach Kennung statt (Kennung, Fassung); nach Installation aus Datei nicht geleert (`addins_window.rs`).
- E5-010 – Katalogtest prüft die ganze Seite auf „Installieren“ (`tests/addins_window.rs`).
- E5-021 – Anzeige der Belegung veraltet (`usage_for` nur bei Kennungswechsel zurückgesetzt, `addins_window.rs:377-380`).
- L-E7-005 – Test `settings_have_no_plugin_section` umbenennen (`tests/addins_window.rs:721`).
- L-E7-006 – `is_choosing`-Doku „eine Paketdatei“ und Kommentar „Abschnitt wie vorher“ richtigstellen (`addins_window.rs`).
- L-E7-014 – Testlücken `dev/<id>`, Leeren/Kopieren, Failed Crash/Error, `answer_folder`.
- L-E7-015 – Protokollsuche kleinschreibt jeden Eintrag je Bild (`plugin_log_window.rs`).
- L-E7-016 – Knopfzeile Einstellungen/Protokoll bricht nicht um (`addins_window.rs`).
- L-E7-024 – eigene Lizenz doppelt angezeigt (`addins_window.rs:968` `plugin-settings-license` und `:1092` `addins-licenses-own`).
- L-E7-025 – Aufklapp-Test und Test für leere SPDX fehlen.
- E4-007 – zwei Einträge gleicher Beschriftung teilen die Bedienkennung (`plugin_places.rs:189` `IdSalt(label)`).

**Files:** Modify `crates/planora-app/src/{addins_window.rs,plugin_catalog.rs,plugin_log_window.rs,plugin_places.rs}`, ggf. `crates/planora-update/src/` (Abruf), `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-app/tests/{addins_window.rs,plugin_catalog.rs,plugin_log.rs,plugin_places.rs}`.

**Festlegung (Plan):**
- **K-003:** Beim Öffnen der Details ein Hintergrund-Abruf über den vorhandenen Repo-Weg (gleicher Client, gleiche Grenzen wie Update-Prüfung); bis zur Antwort „wird geladen“, offline bleibt die Katalogangabe stehen. Ergebnis je (Kennung, Repo) für die Sitzung gemerkt. Tests offline mit dem vorhandenen Test-Server/Fake.
- **L-E7-024:** Die eigene Lizenz steht nur im Lizenzabschnitt (`addins-licenses-own`); `plugin-settings-license` entfällt (Schlüssel aus beiden ftl löschen).
- **L-E7-015:** Kleinschreibung je Eintrag einmal beim Anfügen merken.
- **E4-007:** Bedienkennung aus (Plug-in-Kennung, Orts-Kennung), nicht aus der Beschriftung.

**Tests (neu):** `catalog_details_fetch_latest`, `catalog_marker_per_version`, `catalog_marker_cleared_after_file_install`, `catalog_install_button_in_row` (statt ganzer Seite), `usage_refreshed_after_change`, `settings_window_has_no_plugin_section` (umbenannt), `dev_entry_state_root`, `log_clear_and_copy`, `failed_crash_and_error_shown`, `answer_folder_wired`, `log_search_lowercases_once`, `button_row_wraps`, `own_license_shown_once`, `license_section_expands`, `empty_spdx_shows_no_details`, `same_label_places_have_own_ids`.

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test addins_window --test plugin_catalog --test plugin_log --test plugin_places`; `cargo test -p planora-update`; clippy/fmt `planora-app`, `planora-update`.

**Abschluss:** Punkte in `offene-punkte.md` (Katalog, Etappe 4, 5, 7) als erledigt markieren; committen (`Plug-ins Restpunkte Task 8: Verwaltung, Katalog, Protokoll`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 9: Plug-in-Dialog, Einstellungsdialog, Dialog-Vorschau

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E2-030 – Einheitenwechsel bei offenem Zahlenfeld nicht eigens behandelt (`crates/planora-app/src/plugin_dialog.rs`).
- E2-031 – Klappzustand einer Gruppe überdauert das Schließen des Dialogs (`plugin_dialog.rs`).
- E2-032 – Testlücken: Bearbeiten-Fenster, Ebenenfenster, Kalibrieren beim Plug-in-Wählen (`crates/planora-app/tests/`).
- E3-030 – Dialog-Vorschau baut im Dunkelmodus beim ersten Bild doppelt (`canvas/preview.rs:45`, `:77` `set_dark(true)`).
- E3-047 – Vorschau im Dialog nimmt die volle Zeilenbreite (`canvas/preview.rs:55` `available_width()`).
- E4-008 – abgelehnte Einstellung (zu groß): Dialog schließt, Eingabe weg, keine Meldung am Feld (`plugin_settings.rs:72-79`).

**Files:** Modify `crates/planora-app/src/{plugin_dialog.rs,plugin_settings.rs,canvas/preview.rs}`, `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-app/tests/{plugin_dialog.rs,plugin_settings.rs,canvas_calibrate.rs}`.

**Festlegung (Plan):**
- **E2-030:** Wie Fusion: Beim Einheitenwechsel wird ein unverändertes Feld in der neuen Einheit neu geschrieben; ein vom Nutzer bearbeiteter Text bleibt stehen und wird in seiner Einheit ausgewertet.
- **E2-031:** Klappzustand gilt je Dialog-Öffnung (wird beim Schließen verworfen), wie Fusion-Gruppen.
- **E3-030:** Vorschau baut beim ersten Bild direkt mit dem richtigen `dark`.
- **E3-047:** Vorschau nimmt die Breite der Wertespalte (wie andere Felder), nicht die ganze Zeile.
- **E4-008:** Einstellungsdialog bleibt offen, Fehler unter dem Feld (`msg!`), Eingabe bleibt.

**Tests (neu):** `unit_switch_rewrites_untouched_field`, `unit_switch_keeps_edited_text`, `group_fold_reset_on_close`, `edit_window_with_plugin_dialog`, `plane_window_with_plugin_dialog`, `calibrate_during_plugin_pick`, `preview_builds_once_in_dark_mode`, `preview_uses_value_column_width`, `too_large_setting_keeps_dialog_open`.

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test plugin_dialog --test plugin_settings --test canvas_calibrate`; `cargo test -p planora-app -j 4 --lib`; clippy/fmt `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 2, 3, 4) als erledigt markieren; committen (`Plug-ins Restpunkte Task 9: Dialoge`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 10: Zeichenfläche – Werkzeug, Ziehen, Fang, Tooltip, Speicher

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E3-029 – Ebenen mit Text in Bildschirmhöhe werden beim Zoomen neu gebaut (`crates/planora-app/src/canvas/mesh.rs:431`, `KEEP_BAND` `mesh.rs:130`).
- E3-031 – `set-snap-points` zählt die Revision auch ohne Änderung hoch (`canvas/store.rs:482` `bump()`).
- E3-032 – Netz des laufenden Ziehens veraltet bei `view-changed` (`canvas/drag.rs:206-219`, `:257`).
- E3-037 – Druck mit 3 bis 6 px Bewegung wird Rahmenauswahl statt Klick (`canvas/tool.rs:33` `BOX_MIN_PX = 3.0` gegen `drag.rs:31` `DRAG_MIN_PX = 6.0`).
- E3-038 – Drücken, Ziehen und Loslassen in einem Bild ist kein Ziehen (`canvas/drag.rs`).
- E3-039 – Fang-Ausschlussliste gilt nur ab Zugbeginn (`drag.rs:208-218`).
- E4-012 – Tooltip: gemerkte Antwort bleibt bis zur Änderung; nach `upsert` flackert er ein Bild (`canvas/tooltip.rs`).
- E4-023 – Plug-in, das bei jeder Änderung alles neu schreibt, lässt den Tooltip neu warten (`canvas/tooltip.rs`).
- E5-011 – Test `too_much_text…apply` prüft nur `is_err` (`crates/planora-app/tests/canvas_store.rs:519-541`); Kommentar mit „17000“ richtigstellen.

**Files:** Modify `crates/planora-app/src/canvas/{mesh.rs,store.rs,drag.rs,tool.rs,tooltip.rs}`; Test `crates/planora-app/tests/{canvas_drag.rs,canvas_select.rs,canvas_store.rs,canvas_view.rs,plugin_tooltip.rs,canvas_perf.rs}`.

**Festlegung (Plan):**
- **E3-037:** Eine gemeinsame Schwelle `CLICK_SLOP_PX = 6.0` für Rahmen und Ziehen (wie Fusion: kleine Bewegung bleibt Klick).
- **E3-038:** Liegen Druck und Loslassen im selben Bild mehr als die Schwelle auseinander, gilt es als Ziehen von A nach B (ein `drag-start`/`drag-end`).
- **E3-039:** Ausgeschlossen werden nur die eigenen Fangpunkte des gezogenen Elements (nach Element-Kennung), nicht Punkte an derselben Lage.
- **E4-012/E4-023:** Tooltip-Antwort wird an die Element-Revision und den Inhalt (Hash der Elementdaten) gebunden; ein `upsert` mit gleichem Inhalt behält die Antwort, kein Leerbild dazwischen.
- **E3-029:** Text in `Units::Screen` setzt `screen` nicht, da er als `labels` gemalt wird.

**Tests (neu):** `screen_text_no_rebuild_on_zoom`, `same_snap_points_keep_revision`, `drag_mesh_follows_view_change`, `small_move_is_click`, `press_drag_release_same_frame_drags`, `foreign_snap_on_dragged_corner_kept`, `tooltip_kept_for_identical_upsert`, `tooltip_no_blank_frame_after_upsert`, `too_much_text_apply_reports_kind` (prüft `TooMuchText`, nicht nur `is_err`).

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test canvas_drag --test canvas_select --test canvas_store --test canvas_view --test plugin_tooltip`; `cargo test -p planora-app --release --test canvas_perf` (Messtest); clippy/fmt `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 3, 4, 5) als erledigt markieren; committen (`Plug-ins Restpunkte Task 10: Zeichenfläche Werkzeug und Ziehen`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 11: Zeichenfläche – Arbeitsbereich, Fenster, Umschalter, Leiste

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E3-004 – Knöpfe der Leiste zeigen nur das Dateisymbol (`crates/planora-app/src/canvas/toolbar.rs:58` `Icon::File`); das Kontextmenü hat Befehlssymbole (`canvas/context_menu.rs`, Feld `icons`).
- E3-033 – `end_tools` verwirft auch wartende `view-changed`/`selection-changed` (`plugin_canvas.rs:303`).
- E3-040 – Rückgängig in offener Skizze oder mit leerem Verlauf beendet kein Plug-in-Werkzeug (`app.rs:1751-1767` `history_step`; `commands.rs:594`).
- E3-043 – Symbol steht neben statt im gewählten Text des Umschalters (`workarea_switcher.rs:123-125`).
- E3-044 – Tastenfokus der Fläche bleibt nach Bereichswechsel gemerkt (`plugin_canvas.rs:449-530`, `canvas/view.rs`).
- E3-045 – `plugin-workspace-gone` nennt die Kennung statt des Namens (`plugin_canvas.rs:522-524`).
- E3-046 – Rückfall `canvas_workspace` auf `canvas_ui.active` dient nur Tests (`state.rs:3622-3635`).
- E3-048 – Abdock-Bildschirmprüfung je Bild (`canvas/window.rs:129`).
- E3-049 – Bildschirm abgezogen: Fenster schließt, laufendes Werkzeug endet nicht (`canvas/window.rs:129`, `dock` `:163-186`).
- E3-050 – Test für Abdocken über Rechtsklick im Umschalter (`workarea_switcher.rs:157-166` `Choice::Detach`).
- E4-006 – offenes Kontextmenü überlebt einen Wechsel des Arbeitsbereichs (`plugin_canvas.rs:465`, `sync_areas` `:518-526`).
- E7-002 – `canvas.remove`, `want-hover`, `set-snap-points`, `set-cursor-hint`, `set-layers`, `set-selection`, `fit-view`, `set-grid`, `clear-layer`, `document.remove` bis zur gezeichneten Fläche testen (bisher nur bis `HostServices`).

**Files:** Modify `crates/planora-app/src/{plugin_canvas.rs,workarea_switcher.rs,state.rs,app.rs,canvas/toolbar.rs,canvas/window.rs,canvas/view.rs,canvas/context_menu.rs}`; Test `crates/planora-app/tests/{plugin_canvas.rs,plugin_workspace.rs,workspace.rs,plugin_context_menu.rs}`.

**Festlegung (Plan):**
- **E3-004:** Die Leiste nimmt dieselbe Symbolquelle wie das Kontextmenü (Paket-Symbol des Befehls über `plugin_icons`); ohne Datei bleibt `Icon::File`. Braucht das eine neue Angabe in der WIT, ist der Punkt Kandidat 1.1 (Task 17).
- **E3-040:** `history_step` beendet ein laufendes Plug-in-Werkzeug mit `switched` auch dann, wenn nichts rückgängig zu machen ist (wie Fusion: Strg+Z beendet den aktiven Befehl).
- **E3-046:** Rückfall entfernen, Tests setzen den Bereich ausdrücklich.
- **E3-048/E3-049:** Bildschirmprüfung nur bei geänderter Monitorliste (wie Felder und Dialoge); verschwindet der Bildschirm, wird angedockt über denselben Weg wie „Andocken“ (Werkzeuge enden).
- **E3-033:** `end_tools` verwirft nur Werkzeug-Ereignisse; `view-changed`/`selection-changed` bleiben.

**Tests (neu):** `toolbar_shows_command_icon`, `end_tools_keeps_view_and_selection_events`, `undo_with_empty_history_ends_plugin_tool`, `undo_in_sketch_ends_plugin_tool`, `switcher_icon_inside_combo`, `focus_reset_on_area_switch`, `workspace_gone_names_workspace`, `screen_check_only_on_monitor_change`, `lost_screen_docks_and_ends_tool`, `detach_via_switcher_context_menu`, `context_menu_closes_on_area_switch`, `canvas_services_reach_drawn_surface` (je Dienst ein Fall).

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test plugin_canvas --test plugin_workspace --test workspace --test plugin_context_menu --test insert_canvas`; `cargo test -p planora-app -j 4 --lib`; clippy/fmt `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 3, 4, 7) als erledigt markieren; committen (`Plug-ins Restpunkte Task 11: Arbeitsbereich und Fenster`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 12: Tastatur – Plug-in-Befehle in Übersicht und Belegung

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E2-024 – Tastenübersicht zeigt Plug-in-Befehle nicht (`crates/planora-app/src/keymap/overview.rs:122-131` nur `Action::ALL`; `Target::Plugin`, `keymap/mod.rs:123`).
- E2-025 – abgelehnte Plug-in-Einträge der Konfiguration werden nicht roh erhalten (`keymap/mod.rs`).
- E3-041 – Bereich `Canvas` wird nicht geprüft, wenn im Canvas-Tab eine Skizze offen ist (`keymap/dispatch.rs:11-18`).
- E3-042 – gespeicherte F6-Belegung eines Plug-in-Befehls verliert die Taste an „Einpassen“ (`keymap/defaults.rs:371`, `tests/keymap_plugins.rs:361-364`).
- E4-025 – Strg+Einfg, Umschalt+Einfg, Umschalt+Entf (Windows) werden nicht in Kopieren/Einfügen/Ausschneiden umgewandelt (`keymap/clipboard_keys.rs:52-54`).

**Files:** Modify `crates/planora-app/src/keymap/{overview.rs,mod.rs,dispatch.rs,defaults.rs,clipboard_keys.rs}`; Test `crates/planora-app/tests/{keymap_overview.rs,keymap_plugins.rs,keymap_dispatch.rs,keymap.rs}`.

**Festlegung (Plan):**
- **E2-024:** Übersicht listet Plug-in-Befehle unter dem Namen des Plug-ins als eigene Gruppe, durchsuchbar wie die anderen.
- **E2-025:** Nicht angenommene Plug-in-Einträge werden als Rohtext im Konfigurationsobjekt mitgeführt und unverändert zurückgeschrieben (Plug-in später wieder installiert → Belegung kommt zurück).
- **E3-042:** Eine gespeicherte Nutzerbelegung hat Vorrang vor einer Vorgabe (F6 geht an den Plug-in-Befehl, „Einpassen“ verliert die Vorgabe und zeigt den Hinweis wie bei E3-021).
- **E4-025:** Windows-Klassiker werden wie Strg+C/V/X behandelt (Fusion unter Windows nimmt sie an); belegbar bleiben sie über die Keymap.
- **E3-041:** Mit offener Skizze im Canvas-Tab werden nach dem Bereich „Skizze“ auch Belegungen des Bereichs `Canvas` geprüft, die keine Skizzen-Taste verdecken.

**Tests (neu):** `overview_lists_plugin_commands`, `rejected_plugin_entries_kept_raw`, `canvas_area_checked_with_open_sketch`, `saved_f6_wins_over_default`, `classic_windows_clipboard_keys_convert`.

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test keymap --test keymap_overview --test keymap_plugins --test keymap_dispatch --test keymap_settings`; clippy/fmt `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 2, 3, 4) als erledigt markieren; committen (`Plug-ins Restpunkte Task 12: Tastatur`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 13: Baum, Symbole, Modell lesen

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E2-026 – Klappzustand im Baum gilt für alle Tabs (`crates/planora-app/src/plugin_tree.rs:366` `fold_key(plugin,node)`).
- E2-027 – je gezeichneter Zeile `fs::metadata` (`plugin_tree.rs:412` `icon_texture`).
- E2-028 – alte Symboltexturen bleiben nach Update im Speicher (`plugin_tree.rs:415-426`).
- E3-036 – `package_image` prüft keine Verknüpfungen (`plugin_tree.rs:393-405`; Prüfung gibt es in `plugin_files.rs:471-548`).
- K-002 – SVG-Symbole annehmen (`plugin_catalog.rs:68`, `plugin_icons.rs` kennt nur `.png`).
- E2-038 – Toleranz 0,01 mm bei Splines nur an Stützstellen geprüft (`crates/planora-app/src/plugin_model.rs`).
- E2-039 – beim Ziehen eines Maßes wird die geänderte Skizze jedes Bild umgerechnet (`plugin_model.rs`).
- E2-040 – Test für „Profil lesen“ und Rechtsklick am Knoten „Hallo ({n})“ (`crates/planora-app/tests/plugin_*.rs`).

**Files:** Modify `crates/planora-app/src/{plugin_tree.rs,plugin_icons.rs,plugin_catalog.rs,plugin_model.rs}`, ggf. `crates/planora-app/Cargo.toml`, `Cargo.toml` (resvg), `deny.toml`; Test `crates/planora-app/tests/{plugin_tree.rs,plugin_catalog.rs,plugin_model.rs,plugin_context_menu.rs}`.

**Festlegung (Plan):**
- **K-002:** SVG wird angenommen (Fusion-Add-ins nutzen PNG, SVG ist eine Erweiterung, kein Widerspruch): Datei ≤ 256 KiB, mit `usvg` 0.50 geparst (vorhanden), mit `resvg` gleicher Reihe auf höchstens 256 × 256 gerastert; `resvg` nur, wenn `cargo deny check` grün. Gilt für Paket-Symbole und Katalog-Symbole. Weil das Inventar „entscheidet Dennis“ nennt, im Bericht ausdrücklich zur Bestätigung melden.
- **E2-026:** Klappschlüssel enthält die Tab-Kennung.
- **E2-027/E2-028:** Dateizeit einmal je Paketstand (beim Laden/Update) merken; beim Update werden die Texturen des alten Stands freigegeben (`ctx.forget_image`).
- **E3-036:** dieselbe Verweisprüfung wie `plugin_files.rs` (gemeinsamer Helfer, kein Kopieren).
- **E2-038:** Toleranz zusätzlich an Zwischenpunkten je Spanne prüfen (feste Zahl wie beim Vernetzen der Skizze).
- **E2-039:** Umrechnung für das Plug-in erst beim Loslassen bzw. gedrosselt wie die übrige Plug-in-Veröffentlichung.

**Tests (neu):** `tree_fold_per_tab`, `icon_mtime_read_once`, `old_icon_textures_freed_after_update`, `package_image_refuses_link`, `svg_icon_accepted`, `oversized_svg_refused`, `spline_tolerance_between_knots`, `dimension_drag_no_per_frame_recompute`, `hallo_profile_read`, `hallo_node_context_menu`.

**Prüfbefehle:** `cargo test -p planora-app -j 4 --test plugin_tree --test plugin_catalog --test plugin_model --test plugin_context_menu`; `cargo deny check`; clippy/fmt `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Katalog, Etappe 2, 3) als erledigt markieren; committen (`Plug-ins Restpunkte Task 13: Baum, Symbole, Modell lesen`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 14: Plug-in-Körper – Leistung und Summengrenze

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E6-020 – keine Summengrenze für alle Plug-in-Netze im Dokument (wie `MAX_IMAGES_TOTAL_BYTES`).
- E7-016 – Summengrenze und Bündeln der Neuberechnung (Etappe-7-Fassung von E6-020/E6-022).
- E6-021 – Bauanleitung wird dreimal gebaut (`crates/planora-feature/src/plugin_bodies.rs:720` `check_body`, `:869` `check_plugin_ops`, Neuberechnung).
- E6-022 – jedes `insert` rechnet das Dokument neu (`plugin_bodies.rs:1010` `self.recompute()`).
- L-E7-033 – Test als Unit-Test, Interferenz-Pfad ohne App-Test.

**Files:** Modify `crates/planora-feature/src/plugin_bodies.rs`, `crates/planora-app/src/plugin_bodies.rs`, `crates/planora-i18n/languages/{de,en}.ftl`; Test `crates/planora-feature/tests/*` (Plug-in-Körper), `crates/planora-app/tests/{plugin_bodies.rs,plugin_publish_perf.rs}`.

**Festlegung (Plan):**
- **Summengrenze:** `MAX_DOCUMENT_PLUGIN_MESH_BYTES = 1 GiB` (Netzbytes aller Plug-in-Körper im Dokument); Überschreitung lehnt `insert`/`replace` mit der vorhandenen Kennung `step-too-large: …` ab (keine neue Kennung, Text nennt die Dokumentgrenze). Bestehende Dokumente über der Grenze laden weiter (nur Wachsen wird verhindert).
- **Bündeln:** Ops eines Schritts sammeln, eine Neuberechnung beim `commit`; die Probe aus `check_body` wird an `check_plugin_ops` und die Neuberechnung weitergegeben (Zwischenspeicher je Schritt). Ergebnisse und Fehlerkennungen bleiben gleich (Gleichheitstest gegen den alten Weg).

**Tests (neu):** `document_mesh_sum_limit`, `existing_document_over_limit_still_loads`, `recipe_built_once_per_insert`, `thousand_inserts_one_recompute` (Messtest im Release), `interference_through_app` (App-Test über test-faelle `koerper` Fall 17).

**Prüfbefehle:** `cargo test -p planora-feature`; `cargo test -p planora-app -j 4 --test plugin_bodies`; `cargo test -p planora-app --release --test plugin_publish_perf`; clippy/fmt `planora-feature`, `planora-app`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 6, 7) als erledigt markieren; committen (`Plug-ins Restpunkte Task 14: Plug-in-Körper Leistung`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 15: Beispiel-Plug-ins (Fläche, Hallo, Zahnrad)

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E4-014 – Beispiel-Fläche: „Rückgängig“ legt nur zuletzt gelöschte Elemente neu an; zweites „Löschen“ vergisst frühere (`plugins/beispiel-flaeche/src/lib.rs:645-686`, Einzelspeicher `GELOESCHT`).
- E5-044 – eigener Test für `recovered` in `beispiel-flaeche` (`crates/planora-app/tests/beispiel_flaeche.rs`).
- L-E7-028 – Zahnrad: Rechteabfrage vor Eigentumsprüfung (Reihenfolge umdrehen).
- L-E7-029 – Zahnrad: Abstand ohne Obergrenze; Kommentar M10.
- L-E7-031 – Zahnrad-Tests: Ablehnung zweiter Satz; Kommentar „Gegenrad bleibt erreichbar“ prüfen (`tests/beispiel_zahnrad.rs`).
- L-E7-032 – Zahnrad: Zeilengrenze zählt Bytes, Text sagt Zeichen (`plugins/beispiel-zahnrad/src/csv.rs:55`, Text `satz-grund-zu-lang`).
- L-E7-039 – `beispiel-hallo`/`beispiel-flaeche` nutzen noch `static` (`plugins/beispiel-flaeche/src/lib.rs:151-166,529`).
- L-E7-040 – Kosmetik Zahnrad-Test/`satz.rs`.

**Files:** Modify `plugins/beispiel-flaeche/src/lib.rs`, `plugins/beispiel-hallo/src/lib.rs`, `plugins/beispiel-zahnrad/src/{lib.rs,csv.rs,satz.rs}`, `plugins/*/languages/{de,en}.ftl`; Test `crates/planora-app/tests/{beispiel_flaeche.rs,beispiel_zahnrad.rs}`, Tests in `plugins/*`; Regenerate `crates/planora-plugin-host/tests/data/{beispiel-flaeche,beispiel-hallo,beispiel-zahnrad}.{pcplugin,quelle-sha256,paket-sha256}`.

**Festlegung (Plan):**
- **E4-014:** Beispiel-Fläche führt einen eigenen Stapel gelöschter Sätze (je „Löschen“ ein Eintrag, „Rückgängig“ nimmt den obersten); eine Verbindung zum Rückgängig-Verlauf des Programms gibt es in 1.0 nicht (Grenze, in Task 17 als Kandidat 1.1 vermerken, falls gewünscht).
- **L-E7-039:** Zustand in die Plug-in-Struktur (`Plugin`-Trait-Instanz) statt `static`; Verhalten gleich.
- **L-E7-029:** Obergrenze Achsabstand 10 000 mm (Zahnradmaße bleiben im Bereich des Kerns); Fehlertext über `tr!`.
- **L-E7-032:** Grenze in Zeichen zählen (`chars().count()`), Text unverändert.

**Tests (neu):** `delete_twice_undo_restores_both` (Plug-in-Test nativ), `beispiel_flaeche_recovered_clears_selection`, `rights_after_owner_check`, `axis_distance_limit`, `second_set_rejected`, `opposite_gear_reachable`, `line_limit_counts_chars`.

**Prüfbefehle:** `cargo test --manifest-path plugins/Cargo.toml`; `cargo clippy --manifest-path plugins/Cargo.toml --all-targets -- -D warnings`; `cargo fmt --manifest-path plugins/Cargo.toml -p <plugin> -- --check` je Plug-in; `powershell -File tools/build-plugins.ps1`; `cargo test -p planora-plugin-host --test runtime` (`sources_match_packages`, `packages_match_byte_hash`); `cargo test -p planora-app -j 4 --test beispiel_flaeche --test beispiel_zahnrad --test plugin_tree`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 4, 5, 7) als erledigt markieren; committen samt neu gebauter Pakete und Prüfsummen (`Plug-ins Restpunkte Task 15: Beispiel-Plug-ins`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 16: SDK, cargo-planora, Plug-in-API, Texte, Abhängigkeiten

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- L-E7-026 – `check.rs` meldet `package-not-utf8` auch für die Lizenzliste (`sdk/cargo-planora/src/check.rs:157`).
- L-E7-037 – doppelte Negativliste in `crates/planora-plugin-api/src/lib.rs`.
- L-E7-021 – verwaiste ftl-Texte (`crates/planora-i18n/languages/{de,en}.ftl`, Plug-in-Schlüssel).
- L-E7-046 – Minor „bleiben“ aus dem Ledger E7: Testnachbau Schlüsselabbildung, `assert_ne`-Reihenfolge, Literale in Tests, doppelte Konstanten mit Spiegeltest, `cargo metadata` ohne `--offline`, deny-duplicate-Warnungen, Blockkommentare in `production()`, 260-MB-Test, PNG nur Kopf, `WASI_VERSION` nur per Semver.
- E1-003 – `miniz_oxide` 0.9.1 doppelt neben 0.8.9 (`Cargo.lock:2495-2506`, 0.8.9 über `png 0.18.1`).

**Files:** Modify `sdk/cargo-planora/src/check.rs`, `crates/planora-plugin-api/src/lib.rs`, `crates/planora-i18n/languages/{de,en}.ftl`, je nach Unterpunkt `sdk/*/tests/*`, `crates/planora-plugin-host/tests/*`, `Cargo.lock`/`deny.toml`; Test `sdk/cargo-planora/tests/check.rs`, `crates/planora-plugin-api` Tests.

**Festlegung (Plan):**
- **L-E7-026:** eigene feste Kennung für die Lizenzliste nur, wenn `planora-plugin-package` sie schon kennt; sonst `license-list-not-utf8` als neue Kennung in Paket-Crate, Programm und Test-Host-Tabelle (Gleichheitstest `kennungen.rs`).
- **L-E7-021:** Verwaiste Schlüssel per Skript finden (`rg` über alle `tr!`/`msg!`-Schlüssel gegen ftl), nur Plug-in-Schlüssel löschen, de und en gleich.
- **L-E7-046:** jeden Unterpunkt einzeln: `cargo metadata --offline` mit Rückfall ohne, wenn offline nichts da ist; die übrigen nur ändern, wenn klein und ohne Folgen für `sdk/planora-plugin*` (sonst Pakete neu bauen); was bleibt, als VERALTET mit Grund „bewusst belassen (Ledger E7)“.
- **E1-003:** `cargo update -p png` prüfen; bringt eine neuere `png` `miniz_oxide` 0.9, aktualisieren und `cargo deny check`; sonst lassen und im Bericht als VERALTET „nur über png lösbar, deny warnt nur“ melden.
- Ändert ein Unterpunkt `sdk/planora-plugin*`: `powershell -File tools/build-plugins.ps1` und Pakete einchecken.

**Tests (neu):** `check_names_license_list_not_utf8`, `api_negative_list_single_source`, `no_orphan_plugin_ftl_keys` (oder vorhandenen ftl-Vollständigkeitstest erweitern).

**Prüfbefehle:** `cargo test --manifest-path sdk/Cargo.toml -p cargo-planora -p planora-plugin-package -p planora-plugin --all-features`; `cargo test --manifest-path sdk/Cargo.toml -p cargo-planora -- --ignored`; clippy/fmt/deny für `sdk/`; `cargo test -p planora-plugin-api -p planora-i18n -p planora-plugin-host`; `cargo deny check`; bei SDK-Änderung `powershell -File tools/build-plugins.ps1` und `cargo test -p planora-plugin-host --test runtime`.

**Abschluss:** Punkte in `offene-punkte.md` (Etappe 1, 7) als erledigt markieren; committen (`Plug-ins Restpunkte Task 16: SDK, API, Texte, Abhängigkeiten`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 17: Kandidaten für 1.1 vermerken

Nur Doku, kein Code. Diese Punkte brauchen eine Änderung der WIT (neue Funktion, neuer Enum-Fall oder neues Feld) und werden nach Ruling 41 nicht in 1.0 gebaut.

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- E5-007 – Ereignis `drag-moved` (Zwischenstände beim Ziehen); neuer Enum-Fall, nicht additiv → nur mit eigener 1.0-Bindung (`linker_kennt_beide_fassungen`) oder 2.0.
- E6-008 – B-Rep lesen (Flächen, Kanten, Punkte); neue Typen additiv möglich.
- E7-013 – Befehlszeile mit Seitenleiste (Lü38); nicht rein additiv.
- E7-014 – B-Rep lesen mit Wählbarkeit (`pick-kind`, `picked`); Wählbarkeit nicht additiv.
- E7-017 – `bodies.params(id)` (Ruling 32); additiv; Zahnrad hält Werte bis dahin doppelt.
- Dazu alles, was die Tasks 1a–16 als „Kandidat 1.1“ gemeldet haben (z. B. E3-004, falls die Leiste ein Befehlssymbol aus der WIT bräuchte; E4-014 Rückgängig-Anbindung).

**Files:** Modify `docs/superpowers/offene-punkte.md` (Abschnitt „Plug-ins Etappe 7“, Unterpunkt „Kandidaten für 1.1“ neu), ggf. `docs/plugins/entwickler.md` (Abschnitt Ausblick, nur wenn dort schon Nebenversionen beschrieben sind).

**Festlegung (Plan):** Je Kandidat eine Zeile: was, warum nicht in 1.0, additiv ja/nein nach dem Maßstab in `offene-punkte.md` Z. 3906-3907, Abhängigkeit (Kern, Programm). E6-008 und E7-014 zu einem Kandidaten zusammenfassen, E7-016 steht nicht hier (in Task 14 ohne WIT gebaut).

**Prüfbefehle:** `git diff master -- sdk/planora-plugin/wit` ist leer.

**Abschluss:** Punkte in `offene-punkte.md` als „Kandidat 1.1“ markieren; committen (`Plug-ins Restpunkte Task 17: Kandidaten für 1.1`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`).

---

### Task 18: Doku nachziehen und Abschnitt „Plug-ins Restpunkte“

Vor jedem Punkt prüfen, ob er noch zutrifft; sonst im Bericht als VERALTET mit Grund.

**Punkte:**
- L-E7-004 – Abweichung notieren: Pfad in der Liste des Entwicklermodus nur als Tooltip.
- L-E7-042 – Veröffentlichungskasten sagt „beide“ statt vier Crates (`docs/plugins/entwickler.md:165`).
- L-E7-043 – Satz „Import passt nur bei gleichen Typen“ präzisieren: neue Funktionen in bestehender Schnittstelle sind erlaubt (`docs/plugins/entwickler.md:958`).

**Files:** Modify `docs/superpowers/offene-punkte.md`, `docs/plugins/entwickler.md`; ggf. `README.md`/`docs/plugins/*.md`, wenn ein Task Verhalten geändert hat, das dort beschrieben ist (Liste aus den Task-Berichten).

**Festlegung (Plan):**
- Neuer Abschnitt `## Plug-ins Restpunkte (2026-11-30, Zweig fix/plugins-restpunkte)` am Ende von `offene-punkte.md` mit drei Listen: **VERALTET** (ID, Grund, aus allen Task-Berichten), **Kandidaten für 1.1** (Verweis auf Task 17), **nicht umgesetzt in diesem Teilprojekt** (die unten unter „Nicht zugeordnet“ stehenden IDs mit Grund, dazu was ein Task als nicht machbar gemeldet hat, z. B. E2-009 ohne cap-std, K-002 zur Bestätigung durch Dennis), **Handtest steht aus** (Bereiche mit sichtbarer Änderung: Esc-Reihenfolge, Dialog-Umbruch, Leistensymbole, Tastenübersicht, SVG-Symbole).
- In den alten Abschnitten (Etappe 1 bis 7, Katalog) ist jeder Punkt erledigt, VERALTET oder verweist auf den neuen Abschnitt; Zählprüfung gegen die Inventare (189 Punkte).
- Entwickler-Doku: geänderte Grenzen (Task 2 WASI-Ausgabe, Task 14 Summengrenze) unter „Grenzen“/„Fehlerkennungen“ nachtragen; neue Kennungen aus Task 1a/16 in die Liste der Fehlerkennungen.

**Prüfbefehle:** `rg -n "ZWEIG|fix/plugins-kleinpunkte" docs/superpowers/offene-punkte.md` (nur noch Verweise im neuen Abschnitt); `cargo test -p planora-plugin-host --test vertrag_belegt` (falls die Doku-Tabellen geprüft werden).

**Abschluss:** Punkte in `offene-punkte.md` als erledigt markieren; committen (`Plug-ins Restpunkte Task 18: Doku`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`). Danach Aufgaben-Notiz im Vault (`Projekte/PlanoraCAD/`) durch den Controller.

---

## Übersicht

| Task | Punkte | Hauptdateien |
|---|---|---|
| 1a Zweig: Paket, Quell-Hash, test-faelle, Laufzeit | 12 | `sdk/planora-plugin-package/src/package.rs`, `crates/planora-plugin-host/tests/support/source_hash.rs`, `examples/source_hash.rs`, `src/runtime.rs`, `plugins/test-faelle/src/lib.rs`, `tests/data/*` |
| 1b Zweig: Host Rechte, Orte, Warteschlangen | 11 | `crates/planora-plugin-host/src/{lib.rs,places.rs}`, `tests/{host,rights,places}.rs`, `crates/planora-update/src/net.rs` |
| 1c Zweig: Oberfläche | 11 | `crates/planora-app/src/{plugins.rs,plugin_prompts.rs,plugin_dialog.rs,plugin_repo.rs,addins_window.rs,plugin_settings.rs}` |
| 2 Host-Laufzeit und Grenzen | 11 | `crates/planora-plugin-host/src/{runtime.rs,raw.rs,lib.rs}`, `tests/{grenzen_speicher,stacktrace}.rs` |
| 3 Datenordner und Anhänge | 8 | `crates/planora-plugin-host/src/{stuecke.rs,data.rs}`, `tests/data.rs` |
| 4 Jobs, Entwicklermodus, Rechteprotokoll | 15 | `crates/planora-plugin-host/src/{jobs.rs,dev.rs,rights.rs}`, `crates/planora-app/tests/plugin_dev.rs` |
| 5 Dateien, atomares Schreiben, Dokumentspeicher | 14 | `crates/planora-app/src/plugin_files.rs`, `crates/planora-project/src/{fsutil.rs,docstore.rs,config.rs}` |
| 6 Plug-in-Dokument | 15 | `crates/planora-app/src/plugin_document.rs`, `tests/plugin_document.rs` |
| 7 Job-Ergebnisse und Status | 7 | `crates/planora-app/src/{plugins.rs,plugin_status.rs,state.rs}` |
| 8 Verwaltung, Katalog, Protokoll | 12 | `crates/planora-app/src/{addins_window.rs,plugin_catalog.rs,plugin_log_window.rs,plugin_places.rs}` |
| 9 Dialoge | 6 | `crates/planora-app/src/{plugin_dialog.rs,plugin_settings.rs,canvas/preview.rs}` |
| 10 Zeichenfläche Werkzeug und Ziehen | 9 | `crates/planora-app/src/canvas/{drag.rs,tool.rs,tooltip.rs,store.rs,mesh.rs}` |
| 11 Arbeitsbereich und Fenster | 12 | `crates/planora-app/src/{plugin_canvas.rs,workarea_switcher.rs,app.rs,state.rs,canvas/window.rs,canvas/toolbar.rs}` |
| 12 Tastatur | 5 | `crates/planora-app/src/keymap/*` |
| 13 Baum, Symbole, Modell lesen | 8 | `crates/planora-app/src/{plugin_tree.rs,plugin_icons.rs,plugin_catalog.rs,plugin_model.rs}` |
| 14 Plug-in-Körper Leistung | 5 | `crates/planora-feature/src/plugin_bodies.rs`, `crates/planora-app/src/plugin_bodies.rs` |
| 15 Beispiel-Plug-ins | 8 | `plugins/beispiel-{flaeche,hallo,zahnrad}/src/*`, `tests/data/*` |
| 16 SDK, API, Texte, Abhängigkeiten | 5 | `sdk/cargo-planora/src/check.rs`, `crates/planora-plugin-api/src/lib.rs`, `crates/planora-i18n/languages/*.ftl`, `Cargo.lock` |
| 17 Kandidaten für 1.1 | 5 | `docs/superpowers/offene-punkte.md` |
| 18 Doku | 3 | `docs/superpowers/offene-punkte.md`, `docs/plugins/entwickler.md` |
| **Summe** | **182** | |

Überschneidungen, auf die die Reihenfolge achtet: `plugin_dialog.rs` (1c, 9), `addins_window.rs` (1c, 8), `plugins.rs` (1c, 7), `runtime.rs`/`lib.rs` im Host (1a, 1b, 2, 4), `plugin_catalog.rs` (8, 13), `plugin_files.rs` (5, 13 nur Helfer-Aufruf). Die Tasks laufen in Nummernfolge; keine zwei davon parallel.

## Nicht zugeordnet

Diese OFFEN-Punkte bekommen keinen Umsetzungs-Task; Task 18 vermerkt sie mit Grund im neuen Abschnitt.

- **E6-001** – Späte Fehler nach `commit = Ok`: laut Quelle nur mit synchronem Anlegen innerhalb von `commit` lösbar (der Dienst hält das Dokument nicht); Umbau des Commit-Wegs, eigenes Vorhaben.
- **E6-004** – Drehen mit Löchern und Teilwinkel: wartet auf den Kern (`planora-kernel`), keine Plug-in-Arbeit.
- **E6-005** – Geometrieabgleich der Bezüge bei `replace`: großes Kernthema (topologische Benennung), in der Entwickler-Doku als Pflicht des Plug-ins beschrieben.
- **E6-006** – Gruppe je Befehl im Verlauf: hängt an Z-001 (Zeitleiste je Körper), das ausdrücklich ausgeschlossen ist und Dennis' Entscheidung braucht.
- **E6-010** – `distance`/`interference` nicht unterbrechbar: Grenze des Kerns (einzelne Boolesche Operation nicht abbrechbar).
- **E6-016** – Farbe, Ordner, Bemerkung für eigene Körper: neue Felder im Dokument, also neues Dateiformat (verboten in diesem Teilprojekt) und eigenes Fusion-Thema.
- **E7-025** – Python-SDK über `componentize-py`: eigenes Vorhaben nach 1.0; die Doku nennt es schon als ungetestet.

Zählung: 189 Punkte im Umfang (E1/Katalog 37, E2 bis L3446 30, E3/E4 34, E5–E7 88 ohne Z-001) = 182 zugeordnet + 7 nicht zugeordnet. Ausgeschlossen nach Spec: Z-001 und alle HAND-Punkte; E2-042 bis E2-143 liegen hinter L3446.
