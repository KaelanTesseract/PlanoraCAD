# Zeitleiste wie Fusion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eine durchgehende Zeitleiste über alle Features des Dokuments mit einem Marker – Einfügen am Marker samt Umhängen der Verbraucher, Bearbeiten mit vorübergehendem Markersprung, Mehrfachauswahl, Umordnen per Ziehen und Gruppen – so, wie Fusion sie bedient; die Rückrollstellen je Körper (Format 11) und die Sperre „zurückgesetzt“ fallen weg.

**Architecture:** `planora-feature`: `rollback.rs` wird `timeline.rs` (Ketten, Umhängen, `order_violations`, `check_move`, `move_steps`), Gruppen als Nebentabelle `TimelineGroups` am `Document` in `timeline_groups.rs` (im `Snapshot`, nicht im Modell). `planora-project`: Rückrollstellen nur noch lesen und zählen, Feld `zeitleistengruppen` ab Format 28. `planora-app`: `history_bar/` zeigt `doc.features()` statt einer Körperkette, aufgeteilt in Modell, Leiste, Ziehen und Gruppen; Auswahl, Klappzustand und Bearbeiten-Marker liegen je Tab im `AppState`.

**Tech Stack:** Rust 2024, egui/eframe 0.37 (AccessKit), planora-i18n (Fluent), serde.

**Spec:** `docs/superpowers/specs/2026-11-30-zeitleiste-wie-fusion-design.md` (von Dennis am 2026-11-30 freigegeben). Die Spec entscheidet; ihre „Festlegungen (Claude, nach Fusion-Regel)“ und Annahmen A1–A11 sind bindend. Was sie offen lässt (§9), steht hier als **Festlegung (Plan)**.

## Global Constraints

- Eigener Worktree und Zweig `feature/zeitleiste-wie-fusion` auf D:, abgezweigt von `master`. `D:\Testumgebung\PlanoraCAD` (master) und `C:\Users\denni\Documents\PlanoraCAD` nicht anfassen. **Nie auf C: bauen:** `CARGO_TARGET_DIR` bleibt im Worktree auf D:.
- Ziel „genau wie Fusion“; Abweichungen nur mit Begründung in Spec und `docs/superpowers/offene-punkte.md` (Task 15).
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` **und** `en.ftl`; Namen wie in der deutschen/englischen Fusion (A8). Kommentare deutsch.
- Jede Taste muss in den Einstellungen belegbar sein: neue Aktionen in `keymap/defaults.rs`, Bereich `Model`, Voreinstellung leer. Feste Ausnahme bleibt nur „Pfeiltasten am fokussierten Marker“ (`keymap-fixed-history-bar`).
- Ein Befehl = ein Rückgängig-Schritt; Abbruch (Esc, Rechtsklick, Werkzeugwechsel) hinterlässt nichts – weder Reihenfolge, Marker, Gruppen noch einen Eintrag in der Rückgängig-Liste.
- Dateiformat: Alte Dateien werden bytegleich geschrieben (einzige gewollte Ausnahme: das Feld `rueckrollstellen` entfällt, Spec §5.2). Format 28 nur, wenn das Dokument mindestens eine Zeitleistengruppe hat.
- Neue Dialoge (`Dialog::new`) brauchen `.dock_key("…")` mit einem Schlüssel aus `detach::DIALOG_KEYS`, sonst `.fixed()` (Test `dialog_dock_keys`). Dialog-Closures: außen angelegte Listen am Anfang der Closure leeren.
- Ein verlorener Bezug einer Projektion bleibt eine Warnung, kein Fehler. Plug-in-`document_rollback` (Transaktion eines Plug-ins) ist etwas anderes als Rückrollstellen und bleibt unberührt.
- Prüfen: `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`; `cargo fmt -p <crate> -- --check` je Crate (Windows: kein `--all`, „os error 206“); `cargo clippy -p <crate> --all-targets -- -D warnings`; App-Tests mit `-j 4`; bei LNK1285 die genannte PDB in `target/` löschen. Jeder Task endet mit fmt, clippy und den Tests aller berührten Crates; vor dem Merge (nicht je Task) volle Prüfung Windows + WSL samt `cargo deny check` und Messtests im Release (Task 14). Kein CI.
- Keine Testdatei bleibt zwischen zwei Tasks rot; wegfallender Code und seine Tests gehen im Task, der ihn ersetzt.
- Commit je Task: `Zeitleiste Task N: <Titel>` mit Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Kein Handtest in der GUI ohne Dennis' ausdrückliches Go (jedes Mal neu fragen; 1920 × 1080, `tools/gui-drive.ps1`, APPDATA/USERPROFILE umgeleitet).

## Review Focus

1. **Format-11-Datei mit kaputter Rückrollliste:** Eine Stelle nennt eine unbekannte Kennung (früher `proj-rollback-unknown`) → die Datei lädt jetzt, die Stelle zählt in `dropped_rollbacks`; dieselbe Liste in einer Datei mit `format < 11` bleibt ein Fehler (`proj-since-format`), eine zu lange Liste auch (`proj-l-rollbacks`). Das Dokument gilt nach dem Öffnen als unverändert – Tests `format_11_mit_unbekannter_stelle_laedt_und_zaehlt`, `rueckrollstellen_vor_format_11_bleiben_fehler` (Task 3) und `format11_oeffnen_gilt_als_unveraendert` (Task 3).
2. **Rückkehr des Bearbeiten-Markers, wenn sich die Liste während der Bearbeitung ändert** (Plug-in liefert beim Bestätigen zusätzliche Schritte oder bricht mit gelöschtem Schritt ab): `end_edit_marker` setzt `min(m0, len)` bzw. verschiebt `m0` um die vor ihm eingefügten Schritte; nie Panik, nie ein Marker hinter dem Ende – Test `rueckkehr_auf_m0_bleibt_in_der_liste` (Task 5).
3. **Ziehen ohne Wirkung:** Loslassen auf der eigenen Lücke (`NoChange`), auf einer Lücke zwischen zwei gewählten Schritten (`TargetInSelection`) oder nach Esc mitten im Ziehen → keine Version, kein `edit_count`, kein Rückgängig-Eintrag – Tests `ziehen_ohne_aenderung_legt_keinen_schritt_an` (Task 9) und `ablehnung_aendert_nichts` (Task 8).
4. **Unsaubere Id-Listen an `check_move`/`move_steps`:** doppelte Ids, unbekannte Ids, leere Liste, `Before` auf eine gelöschte Id, `Into` einer unbekannten Gruppe → `MoveRefusal::Unknown`, nichts geändert – Test `unsaubere_ids_werden_abgelehnt` (Task 8), für Gruppen `into_unbekannte_gruppe_ist_unknown` (Task 10).
5. **Kaputte Gruppen in einer Datei:** leere `schritte`, unbekannte Kennung, Schritt doppelt (in einer oder zwei Gruppen), nicht zusammenhängend, Gruppen nicht in Listenordnung, leerer oder zu langer Name, zu viele Gruppen → Laden lehnt mit Meldung ab, keine stille Reparatur; eine angelegte und wieder aufgelöste Gruppe hinterlässt nichts in der Datei (Kennung und `next` werden nie geschrieben) – Tests `kaputte_zeitleistengruppen_werden_abgelehnt` und `aufgeloeste_gruppe_bleibt_bytegleich` (Task 11).

## Dateistruktur

| Datei | Neu/Geändert | Verantwortung |
|---|---|---|
| `crates/planora-feature/src/rollback.rs` → `timeline.rs` | umbenannt (T3) | Ketten (`body_tips`, `chain`, `produces_body`, `present_weak_dependencies`), Umhängen (T4), `order_violations`/`check_move`/`move_steps` (T8) |
| `crates/planora-feature/src/timeline_groups.rs` | neu (T8 Id, T10 Rest) | `TimelineGroupId`, `TimelineGroup`, `TimelineGroups`, Anlegen/Umbenennen/Auflösen, Invarianten |
| `crates/planora-feature/src/{model,ops,recompute,snapshot,lib,error}.rs` | geändert | Felder `rollbacks` weg, `timeline_groups` dazu, `insert_feature` hängt um, `set_suppressed_many`, Pflege in Löschen |
| `crates/planora-project/src/{convert,format}.rs` | geändert | Rückrollstellen zählen, `zeitleistengruppen` lesen/schreiben, `FORMAT_VERSION = 28` |
| `crates/planora-app/src/history_bar/model.rs` | geändert | Schritte über alle Features, Farben, Marker ohne `tip`, Auswahl, `TimelineItem` |
| `crates/planora-app/src/history_bar/view.rs` | geändert | Leiste, Knöpfe, Marker, Kontextmenü, Tooltips, AccessKit |
| `crates/planora-app/src/history_bar/drag.rs` | neu (T9) | Ziehen: Schwelle, Ziehbild, Einfügelinie, Rollen am Rand, Abbruch |
| `crates/planora-app/src/history_bar/groups.rs` | neu (T12) | Gruppeneintrag, Klammer, Auf-/Zuklappen, Umbenennen inline, Auflösen-Rückfrage |
| `crates/planora-app/src/state.rs` | geändert | `history_choice` weg; `timeline_selection`, `timeline_anchor`, `edit_marker`, `timeline_expanded`; Hinweis nach dem Öffnen; `snapshot()` mit `m0` |
| `crates/planora-app/src/{browser,app,commands,undo_labels,theme}.rs` | geändert | Sperre weg, „In Zeitleiste suchen“, Mehrfach-Löschen, Beschriftungen, `STEP_NEUTRAL` |
| `crates/planora-app/src/keymap/defaults.rs` | geändert | 7 Aktionen `zeitleiste.*` |
| `crates/planora-i18n/languages/{de,en}.ftl` | geändert | neue Schlüssel, wegfallende Schlüssel (Spec §7) |
| Tests | siehe Tasks | `planora-feature/tests/timeline.rs` (neu, ersetzt `rollback.rs`), `timeline_groups.rs` (neu), `planora-project/tests/format_28.rs` (neu), `rollbacks_format.rs` (umgeschrieben), App: `history_bar*.rs`, `timeline_*.rs` (neu) |

---

### Task 1: Eine Leiste über alle Features, ein Marker

Die Leiste zeigt `doc.features()` statt `doc.chain(tip)`; Marker = globaler Marker. Behebt „Schritt 1 von 1“ und den fehlenden Plug-in-Netzkörper. Rückrollstellen bleiben im Modell vorerst bestehen (nur alte Dateien setzen sie noch), die UI setzt keine mehr.

**Files:**
- Modify: `crates/planora-app/src/history_bar/model.rs`, `history_bar/view.rs`, `crates/planora-app/src/state.rs` (`history_choice`, `select_body`, `history_body` weg), `browser.rs` (`select_body`-Aufrufe in `select_body_plain`/`Action::SelectBody` weg, Auswahl bleibt), `theme.rs` (`STEP_NEUTRAL`), `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/history_bar.rs` (umgeschrieben), `history_bar_actions.rs`, `history_bar_ui.rs`, `feature_tree.rs`, `tree_ui.rs` (Körper-Wahl-Fälle raus)

**Interfaces – Produces** (`history_bar/model.rs`):
```rust
pub struct StepView { pub id: FeatureId, pub name: String, pub icon: FeatureIcon,
    pub plugin: Option<String>, pub state: StepState, pub color: BodyColor }   // `shared` entfällt
pub fn steps(state: &AppState) -> Vec<StepView>;                 // ein Eintrag je Feature, Listenordnung
pub fn step_color(state: &AppState, id: FeatureId) -> BodyColor;
pub fn status(state: &AppState) -> String;                      // „Schritt n von m“ / „Vor Schritt 1“
pub fn marker_position(state: &AppState) -> usize;              // = doc.marker()
pub fn move_marker(state: &mut AppState, position: usize) -> Result<(), String>;
pub fn step(state: &mut AppState, forward: bool) -> Result<(), String>;
pub fn to_start(state: &mut AppState) -> Result<(), String>;
pub fn to_end(state: &mut AppState) -> Result<(), String>;
pub fn marker_here(state: &mut AppState, id: FeatureId) -> Result<(), String>;   // Index + 1
pub fn body_color(state: &AppState, tip: FeatureId) -> BodyColor;  // bleibt
pub fn body_root(state: &AppState, tip: FeatureId) -> Option<FeatureId>; // bleibt
// theme.rs
pub const STEP_NEUTRAL: BodyColor;   // Graphit-Grau, Festlegung (Plan): Wert aus der Graphit-Palette
```
Entfällt in diesem Task: `marker_position(tip)`, `move_marker(tip)`, `dropped_rollbacks`, `to_start(tip)`, `reachable_end`, `go_to(tip)`, `global_hint`, `Activity::rolled`, `StepView::shared`, `view.rs`: `reach`, `Bar::hidden`, Statuszweig „Alles aktivieren“/„Gesamter Verlauf zurückgesetzt“, `Action::ActivateAll`. Texte weg: `history-global-hint`, `history-body-gone`, `history-choose-body`, `history-choose-body-first`, `history-activate-all`, `history-global-reset`, `history-global-reset-hint`, `history-recompute-all`.

**Festlegung (Plan):** `step_color`: Skizze, Ebene, Leinwand → `STEP_NEUTRAL`; Plug-in-Körper mit `PluginRecipe::Mesh` → `BODY_COLORS[id.0 as usize % len]`; sonst `body_color` der ersten Spitze aus `body_tips()` in Baumreihenfolge (`body_root` aufsteigend), deren `chain` den Schritt enthält; kein Treffer → `STEP_NEUTRAL`. `move_marker` = `end_sketch_for(target)` + `document.set_marker` + `refresh` (wie `browser::set_marker`); Abspielen bleibt eine Geste (`is_playing`). Die Leiste ist auch bei leerem Dokument sichtbar (Status „Vor Schritt 1“, Knöpfe gesperrt).

- [ ] **Step 1: Failing tests schreiben** – `tests/history_bar.rs` neu (Rückrollfälle löschen, Marker-/Statusfälle auf die neuen Funktionen umschreiben):
```rust
#[test] fn zwei_plugin_koerper_ohne_eltern_schritt_2_von_2() {
    let s = doc_mit_zwei_plugin_koerpern();              // Rezept Solid, keine Eltern, Marker am Ende
    assert_eq!(steps(&s).len(), 2);
    assert_eq!(status(&s), "Schritt 2 von 2");
    assert!(steps(&s).iter().all(|v| v.state == StepState::Active));
}
#[test] fn plugin_netzkoerper_erscheint_in_eigener_farbe() {
    let (s, mesh) = doc_mit_plugin_netzkoerper();
    let v = steps(&s).into_iter().find(|v| v.id == mesh).expect("Netzkörper fehlt");
    assert_eq!(v.color, theme::BODY_COLORS[mesh.0 as usize % theme::BODY_COLORS.len()]);
}
#[test] fn skizzen_ebenen_leinwaende_neutral_koerperschritte_in_koerperfarbe() {
    // Skizze → Extrusion → Ebene an Körper → Leinwand
    assert_eq!(step_color(&s, sketch), theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, plane), theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, canvas), theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, extrude), body_color(&s, extrude));
}
#[test] fn schritt_in_zwei_ketten_nimmt_erste_spitze_in_baumreihenfolge() { /* zwei Körper aus einer Skizze, dann Vereinigen → Farbe der kleineren body_root */ }
#[test] fn marker_knoepfe_bis_ganz_ans_ende() {
    // 3 Features, Marker 3
    step(&mut s, false).unwrap(); assert_eq!(marker_position(&s), 2);
    to_start(&mut s).unwrap();    assert_eq!(marker_position(&s), 0); assert_eq!(status(&s), "Vor Schritt 1");
    to_end(&mut s).unwrap();      assert_eq!(marker_position(&s), 3);
    marker_here(&mut s, first).unwrap(); assert_eq!(marker_position(&s), 1);
}
```
`tests/history_bar_ui.rs` zusätzlich: `ziehen_des_markers_rastet_bis_ans_ende`, `pfeiltasten_am_marker_bewegen_ihn`, `abspielen_ist_ein_rueckgaengig_schritt` (Beschriftung `undo-timeline-marker`), `leiste_zeigt_keinen_koerper_waehlen_text`.

- [ ] **Step 2: Tests laufen lassen** – `cargo test -p planora-app -j 4 --test history_bar --test history_bar_ui` → FAIL (Signaturen mit `tip`, `color` fehlt).
- [ ] **Step 3: Umsetzen** – `steps()` über `doc.features()` mit Zustand aus `doc.is_active` und `FeatureStatus`; `view.rs` ohne `Bar.tip`/`reach`/`hidden`; `state.rs`/`browser.rs` ohne Körperwahl; Texte de+en entfernen; `history_bar_actions.rs`, `feature_tree.rs`, `tree_ui.rs`: Fälle „Körper wählen“, „Alles aktivieren“, Marker je Körper löschen oder auf den globalen Marker umschreiben.
- [ ] **Step 4: Tests grün** – `cargo test -p planora-app -j 4`; fmt/clippy `planora-app`; `no_hard_coded_colors` grün (Farbe nur über `theme`).
- [ ] **Step 5: Commit** – `Zeitleiste Task 1: Eine Leiste über alle Features`

---

### Task 2: Sperre „zurückgesetzt“ entfernen

**Files:**
- Modify: `crates/planora-app/src/history_bar/model.rs` (`lock_hint`, `is_locked`, `lock_reason`, `refuse_if_locked` weg), `state.rs` (~2129, ~2394, ~2449, ~4019, ~6276, ~6393), `app.rs` (~2619-2636: `create_blocked` ohne Sperre, `do_create`-Filter), `commands.rs` (~170-180), `browser.rs` (~673 gedämpfte Körperzeile, ~1925, ~2348), `de.ftl`/`en.ftl` (`history-lock-hint` weg)
- Test: `crates/planora-app/tests/feature_tree.rs`, `feature_state.rs`, `tree_ui.rs`, `plugin_bodies.rs`, `kontext_sperre.rs` (nur Fälle der Körpersperre)

**Interfaces – Consumes:** Task 1 (`marker_here`). **Produces:** keine neuen; entfallene Funktionen siehe oben.

- [ ] **Step 1: Failing tests schreiben** – `crates/planora-app/tests/timeline_no_lock.rs`:
```rust
#[test] fn aufbauen_hinter_dem_marker_ist_erlaubt() {
    // Quader, Extrusion, Marker hinter den Quader (marker_here)
    // Verrunden auf den Quader über den Befehlsweg → Ok, neuer Schritt an Index 1, Marker 2
    assert!(s.message.is_none());
    assert_eq!(s.document.features()[1].id, fillet);
}
#[test] fn keine_sperre_in_menue_befehlsfeld_und_baum() {
    // Datei mit Rückrollstelle (alter Stand, Modell kennt sie noch): Baumzeile nicht gedämpft,
    // `create_blocked` liefert None für „Skizze extrudieren“, Kontextmenü ohne gesperrte Einträge
}
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test timeline_no_lock` → FAIL (Sperrtext erscheint).
- [ ] **Step 3: Umsetzen** – alle Sperr-Aufrufer löschen; der Fehler „Zuerst die Skizze beenden“ und Schreibschutz bleiben. Alte Tests der Sperre löschen (Anti-Ziel „Sperre taucht irgendwo noch auf“: ein `grep`-Test ist nicht nötig, die Funktionen gibt es nicht mehr).
- [ ] **Step 4:** `cargo test -p planora-app -j 4`; fmt/clippy `planora-app`.
- [ ] **Step 5: Commit** – `Zeitleiste Task 2: Sperre entfernt`

---

### Task 3: Rückrollstellen aus Modell und Datei entfernen, Hinweis beim Öffnen

**Files:**
- Move: `crates/planora-feature/src/rollback.rs` → `timeline.rs` (behält `body_tips`, `chain`, `produces_body`, `present_weak_dependencies`, `is_active` = `index < marker`)
- Modify: `crates/planora-feature/src/{model,ops,recompute,snapshot,lib}.rs` (Spec §5.1: alles Aufgezählte weg, `recompute_features` nur „Index ≥ Marker → `NotComputed`“), `crates/planora-project/src/convert.rs` (`rollbacks_from` → `count_rollbacks`, Regel 11 in `format_with` weg), `format.rs` (`rueckrollstellen` Lesefeld mit `skip_serializing_if = "Vec::is_empty"`), `crates/planora-app/src/{state,undo_labels}.rs`, `de.ftl`/`en.ftl`
- Delete: `crates/planora-feature/tests/rollback.rs` (Marker- und Löschfälle wandern nach neu `tests/timeline.rs`)
- Test: `crates/planora-feature/tests/{timeline,weak_refs,snapshot,plugin_bodies,dimensions,drawings,step_bodies}.rs`, `crates/planora-project/tests/rollbacks_format.rs` (umgeschrieben), `project_speaks_english.rs`, `crates/planora-app/tests/{undo_labels,plugin_bodies,timeline_open}.rs`

**Interfaces – Produces:**
```rust
// planora-feature snapshot.rs
pub struct Snapshot { /* … */ pub dropped_rollbacks: usize /* statt rollbacks; nicht gespeichert, nicht in same_model */ }
// planora-project convert.rs (privat)
fn count_rollbacks(origin: &str, file: &VersionFile) -> Result<usize>;
```
Texte weg: `undo-history-marker`, `feature-step-not-in-history`, `feature-rollback-unknown`, `feature-rollback-twice`, `feature-rollback-same-body`, `proj-rollback-unknown`. Bleiben: `history-rolled-back`, `history-before-step-one`, `proj-feat-rollbacks`, `proj-l-rollbacks`. Neu: `open-rollbacks-dropped` (Text Spec §5.2) und `open-rollbacks-dropped-readonly` (ohne den Satz zum Speichern).

**Festlegung (Plan):** Format-Nummer einer Datei mit Rückrollstellen beim Speichern = was `format_with` für den übrigen Inhalt liefert (Spec §5.2 „kleinere Nummer“; Beispiel: Format-11-Datei ohne andere Merkmale ab 11 → 10). `is_active` behält seinen Namen. Der Hinweis steht neben `dissolved_patterns` in `AppState::from_snapshot`; für schreibgeschützte Versionen eines `.pcad`-Projekts die `-readonly`-Fassung.

- [ ] **Step 1: Failing tests schreiben** – `crates/planora-project/tests/rollbacks_format.rs` (alt: `file_with_rollbacks_roundtrips_as_format_11`, `format_11_with_unknown_step_id_is_rejected`, `rollback_behind_the_global_marker_survives_a_file_round_trip` löschen; `file_without_rollbacks_is_byte_identical_to_format_10`, `older_program_limit` bleiben):
```rust
#[test] fn format_11_wird_gelesen_gezaehlt_und_ohne_feld_geschrieben() {
    let snap = decode_version(FORMAT_11_MIT_ZWEI_STELLEN).unwrap();
    assert_eq!(snap.dropped_rollbacks, 2);
    assert_eq!(snap.marker, MARKER_IN_DER_DATEI);           // Marker bleibt, wo er war
    let bytes = encode_version(&snap).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("rueckrollstellen"));
    assert_eq!(required_format(&snap), 10);                // nur Rückrollstellen als 11er-Merkmal
}
#[test] fn format_11_mit_unbekannter_stelle_laedt_und_zaehlt() { /* Stelle 999 → Ok, dropped_rollbacks == 1 */ }
#[test] fn rueckrollstellen_vor_format_11_bleiben_fehler() { /* format 10 + Liste → Err mit proj-since-format; Liste > Grenze → Err proj-l-rollbacks */ }
```
`crates/planora-feature/tests/timeline.rs`: `alle_koerper_werden_ganz_berechnet` (Snapshot mit Marker am Ende → jedes Feature `Ok`), `loeschen_passt_den_marker_an` und `marker_setzen_und_neu_rechnen` (aus `rollback.rs` übernommen). `crates/planora-app/tests/timeline_open.rs`:
```rust
#[test] fn format11_oeffnen_zeigt_hinweis_und_rechnet_alles() {
    let ws = open_fixture("format11_zwei_stellen.json");
    assert_eq!(ws.active_tab().state.info.as_deref(), Some(tr!("open-rollbacks-dropped").as_str()));
    assert!(ws.active_tab().state.document.features().iter().all(|f| f.status == FeatureStatus::Ok));
}
#[test] fn format11_oeffnen_gilt_als_unveraendert() { assert!(ws.active_tab().history.is_saved()); }
#[test] fn aeltere_version_zeigt_hinweis_ohne_speichersatz() { /* read_only → open-rollbacks-dropped-readonly */ }
```
- [ ] **Step 2:** `cargo test -p planora-project --test rollbacks_format; cargo test -p planora-feature --test timeline` → FAIL (`dropped_rollbacks` fehlt).
- [ ] **Step 3: Umsetzen** – Modell-Code laut Spec §5.1 löschen; `undo_labels.rs` ohne `before.rollbacks`-Zweig; Rückrollfälle in den genannten Testdateien löschen; Fixture `format11_zwei_stellen.json` aus einem bestehenden Format-11-Test ableiten (keine Aufnahmen aus `.update-test`).
- [ ] **Step 4:** `cargo test -p planora-feature; cargo test -p planora-project; cargo test -p planora-app -j 4`; fmt/clippy für alle drei.
- [ ] **Step 5: Commit** – `Zeitleiste Task 3: Rückrollstellen entfernt`

---

### Task 4: Umhängen der Verbraucher beim Einfügen am Marker

**Files:**
- Modify: `crates/planora-feature/src/recompute.rs` (`insert_feature` ruft das Umhängen), `timeline.rs`
- Test: `crates/planora-feature/tests/timeline.rs`

**Interfaces – Produces** (`timeline.rs`, crate-intern):
```rust
impl Document {
    /// Schreibt hinter `new_idx` jeden `BodyRef`, der einen von N verbrauchten Stand meint, auf
    /// den neuen Stand von N um; liefert die umgeschriebenen Features (je neue Version).
    pub(crate) fn rewire_consumers(&mut self, new_idx: usize) -> Vec<FeatureId>;
}
```
**Festlegung (Plan):** Körperbezüge als `BodyRef` gibt es nur in `Boolean { target, tool }`, `Move { body }`, `Verrunden { body }`. Flächenleser (Skizze auf Fläche, Ebene an Körper, Leinwand auf Fläche, Kopierquellen) tragen `FaceRef`/`EdgeRef` mit `origin` und finden ihre Fläche über die sichtbaren Körper an ihrer Stelle (`reads_visible`, `cache_key`); sie folgen dem neuen Stand darum ohne Umschreiben – die Spec-Pflicht „Leser folgen“ wird per Test belegt, nicht per Code. Neuer Stand: `BodyRef { feature: N, index: 0 }` für Verschieben/Verrunden und für das Ergebnis von Vereinigen; Werkzeugbezüge nur bei `BoolOp::Union`. Umhängen nur, wenn vor dem Einfügen `marker < features.len()`. `edits` steigt einmal (wie heute), jedes umgeschriebene Feature bekommt `bump()`.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn verrunden_vor_vereinigen_eingefuegt_c_nutzt_f() {
    // X = Quader, Y = Quader, C = Vereinigen(X, Y); Marker vor C; F = Verrunden auf X einfügen
    assert_eq!(kind_of(C).consumed_bodies()[0], BodyRef { feature: F, index: 0 });
    doc.set_marker(doc.features().len()).unwrap();
    assert_eq!(doc.feature(C).unwrap().status, FeatureStatus::Ok);
}
#[test] fn einfuegen_vor_verschieben_und_vor_verrunden_haengt_um() { /* je assert BodyRef { feature: N, index: 0 } */ }
#[test] fn skizze_auf_flaeche_hinter_dem_marker_folgt_dem_neuen_stand() { /* Status Ok, keine Warnung */ }
#[test] fn vereinigen_eingefuegt_ziel_umgehaengt_werkzeug_nur_bei_vereinigung() {
    // Union: Bezug aufs Werkzeug → BodyRef{N,0}; Difference: Bezug aufs Werkzeug bleibt, Verbraucher wird rot
}
#[test] fn umgehaengte_haben_neue_version_unbeteiligte_werden_wiederverwendet() {
    let report = doc.set_marker(len).unwrap_or_default(); // über recompute-Bericht
    assert!(report.reused.contains(&unbeteiligt));
}
#[test] fn einfuegen_ohne_verbrauch_und_am_ende_haengt_nichts_um() { /* Versionen hinter N unverändert */ }
#[test] fn ein_schritt_rueckgaengig_stellt_alte_bezuege_her() {
    let before = doc.snapshot(); let e0 = doc.edit_count();
    /* einfügen */ assert_eq!(doc.edit_count(), e0 + 1);
    doc.restore(before.clone()).unwrap(); assert_eq!(kind_of(C), kind_in(&before, C));
}
```
- [ ] **Step 2:** `cargo test -p planora-feature --test timeline` → FAIL (C verbraucht noch X).
- [ ] **Step 3: Umsetzen** – `rewire_consumers` in `insert_feature` vor `recompute()`.
- [ ] **Step 4:** `cargo test -p planora-feature`; fmt/clippy `planora-feature`; `cargo test -p planora-app -j 4 --test undo_labels` (Name des Schritts = Name des neuen Schritts).
- [ ] **Step 5: Commit** – `Zeitleiste Task 4: Umhängen beim Einfügen`

---

### Task 5: Bearbeiten mit vorübergehendem Markersprung

**Files:**
- Modify: `crates/planora-app/src/state.rs` (`EditMarker`, `snapshot()`), `browser.rs` (`edit`: Anfang), `feature_dialog.rs`/`workspace.rs` (`open_edit_in`, OK/Abbrechen), `canvas.rs` (Leinwand-Bearbeiten), `state.rs` (`open_sketch`, `try_close_sketch`, Skizze verwerfen), `plugin_bodies.rs` (Ergebnis/Abbruch des Plug-ins), `history_bar/view.rs` (Leiste gesperrt, solange `edit_marker` steht)
- Test: `crates/planora-app/tests/timeline_edit.rs` (neu)

**Interfaces – Produces** (`state.rs`):
```rust
pub struct EditMarker { pub m0: usize, pub step: FeatureId }
pub edit_marker: Option<EditMarker>,                                  // Feld in AppState, je Tab
impl AppState {
    pub fn begin_edit_marker(&mut self, step: FeatureId) -> Result<(), String>; // m0 merken, Marker = idx + 1
    pub fn end_edit_marker(&mut self);                                          // Marker = m0 (begrenzt), recompute
    pub fn snapshot(&self) -> Snapshot;   // während edit_marker: marker = m0 (Rückgängig-Bilder, Speichern, Autosave)
}
```
**Festlegung (Plan):** Ein Anfang (`browser::edit`, gemeinsamer Weg von Leiste und Baum), mehrere Enden: Dialog OK/Abbrechen, „Skizze fertig stellen“/Verwerfen, Leinwand, Plug-in-Ergebnis/-Abbruch. `begin_edit_marker` setzt den Marker direkt über `document.set_marker` (ohne `end_sketch_for`), damit das Öffnen keinen Rückgängig-Schritt erzeugt: `AppState::snapshot()` liefert `m0`, also bleibt `same_content` wahr. Beim Bestätigen entsteht über den `Tracker` genau ein Schritt, dessen Bilder beide `m0` tragen. `end_edit_marker` setzt `m0.min(len)` und zählt vor `m0` eingefügte Schritte dazu (Review Focus 2). Ein zweites `begin` bei offenem `edit_marker` behält das erste `m0`.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn doppelklick_auf_fruehen_schritt_setzt_marker_dahinter() {
    // 4 Features, Marker 4, Doppelklick auf Index 1
    assert_eq!(s.document.marker(), 2);
    assert_eq!(s.edit_marker.as_ref().unwrap().m0, 4);
    assert_eq!(s.snapshot().marker, 4);
}
#[test] fn ok_uebernimmt_und_kehrt_zurueck_ein_rueckgaengig_schritt() {
    let n0 = ws.active_tab().history.undo_len();
    /* Wert ändern, OK */
    assert_eq!(doc.marker(), 4);
    assert_eq!(ws.active_tab().history.undo_len(), n0 + 1);
    let before = ws.active_tab().history.peek_undo().unwrap();
    assert_eq!(before.marker, 4); assert_eq!(ws.active_tab().history.current().marker, 4);
}
#[test] fn abbrechen_laesst_inhalt_gleich_ohne_rueckgaengig_eintrag() {
    // Inhalt same_content, Marker 4, undo_len unverändert; edit_count darf steigen
}
#[test] fn skizze_oeffnen_und_fertig_stellen_ebenso() {}
#[test] fn schritt_hinter_dem_marker_springt_nach_vorn_und_zurueck() { /* m0 = 1, Schritt 3 → Marker 4, danach 1, Rest NotComputed */ }
#[test] fn speichern_waehrend_der_bearbeitung_schreibt_m0() {}
#[test] fn leinwand_und_plugin_koerper_ebenso() {}
#[test] fn leiste_ist_waehrend_der_bearbeitung_gesperrt() { /* kein Abspielen, kein Markerziehen */ }
#[test] fn rueckkehr_auf_m0_bleibt_in_der_liste() { /* Plug-in fügt beim Bestätigen einen Schritt ein bzw. Abbruch nach Löschen → Marker ≤ len, kein Panik */ }
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test timeline_edit` → FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p planora-app -j 4` (u. a. `undo_flow`, `undo_sketch`, `plugin_bodies`, `feature_dialog`); fmt/clippy `planora-app`.
- [ ] **Step 5: Commit** – `Zeitleiste Task 5: Bearbeiten mit Markersprung`

---

### Task 6: Mehrfachauswahl, Kontextmenü, Suchen in Browser und Zeitleiste

**Files:**
- Modify: `crates/planora-app/src/state.rs` (`timeline_selection`, `timeline_anchor`; `refresh` entfernt gelöschte Ids), `history_bar/model.rs`, `history_bar/view.rs` (`step_menu_items`, Klick mit Strg/Umschalt, Klick ins Leere, Esc), `browser.rs` (Körperzeile: „In Zeitleiste suchen“), `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/history_bar_actions.rs`, `timeline_select.rs` (neu)

**Interfaces – Produces:**
```rust
pub timeline_selection: Vec<FeatureId>,      // AppState, Listenordnung, nicht im Rückgängig
pub timeline_anchor: Option<FeatureId>,      // letzter einfacher/Strg-Klick
#[derive(Clone, Copy, Default)] pub struct SelectMods { pub ctrl: bool, pub shift: bool }
pub fn click_step(state: &mut AppState, id: FeatureId, mods: SelectMods);   // history_bar/model.rs
pub fn clear_selection(state: &mut AppState);
pub fn find_in_browser(state: &mut AppState, ids: &[FeatureId]);            // wählt Baumzeilen, rollt hin
pub fn find_in_timeline(state: &mut AppState, tip: FeatureId);              // wählt chain(tip), rollt zum letzten
pub fn step_menu_labels(state: &AppState, id: FeatureId) -> Vec<String>;    // bleibt (Tests)
```
Neue Texte: `history-marker-here` „Marker hierhin“, `history-find-in-browser` „Im Browser suchen“, `history-edit-sketch` „Skizze bearbeiten“, `tree-find-in-timeline` „In Zeitleiste suchen“ (en nach englischer Fusion, A8).

**Festlegung (Plan):** `selected_feature` = erste Id der Auswahl in Klickreihenfolge des Ankers; die Auswahl selbst steht in Listenordnung. Menüpunkte 4 und 9 gelten für die ganze Auswahl, wenn der Schritt in ihr liegt, sonst nur für ihn (Auswahl wird dann dieser Schritt). Menüpunkt 6 kommt in Task 12.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn klick_strg_umschalt() {
    click_step(&mut s, a, SelectMods::default());            assert_eq!(s.timeline_selection, [a]);
    click_step(&mut s, c, SelectMods { ctrl: true, ..Default::default() }); assert_eq!(s.timeline_selection, [a, c]);
    click_step(&mut s, a, SelectMods { ctrl: true, ..Default::default() }); assert_eq!(s.timeline_selection, [c]);
    click_step(&mut s, e, SelectMods { shift: true, ..Default::default() }); assert_eq!(s.timeline_selection, [c, d, e]);
    assert_eq!(s.selected_feature, Some(c));
}
#[test] fn klick_ins_leere_und_esc_leeren_die_auswahl() {}
#[test] fn auswahl_verliert_geloeschte_ids_auch_nach_rueckgaengig() {}
#[test] fn kontextmenue_reihenfolge() {
    assert_eq!(step_menu_labels(&s, extrude), ["Bearbeiten", "Marker hierhin", "Umbenennen", "Unterdrücken", "Im Browser suchen", "Löschen"]);
    assert_eq!(step_menu_labels(&s, sketch), ["Skizze bearbeiten", "Marker hierhin", "Umbenennen", "Unterdrücken", "Im Browser suchen", "Skizzenebene neu festlegen", "Löschen"]);
}
#[test] fn im_browser_suchen_und_in_zeitleiste_suchen() { /* Baumauswahl = Ids; Zeitleistenauswahl = chain(tip) */ }
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test timeline_select --test history_bar_actions` → FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p planora-app -j 4`; fmt/clippy.
- [ ] **Step 5: Commit** – `Zeitleiste Task 6: Auswahl und Kontextmenü`

---

### Task 7: Tastenaktionen, Mehrfach-Löschen und -Unterdrücken

**Files:**
- Modify: `crates/planora-app/src/keymap/defaults.rs`, `keymap/dispatch.rs`, `browser.rs` (`request_delete_many`, `toggle_suppress_many`), `crates/planora-feature/src/recompute.rs` (`set_suppressed_many`), `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/keymap_model.rs`, `keymap.rs`/`keymap_overview.rs` (Zählungen), `timeline_select.rs`; `crates/planora-feature/tests/recompute.rs`

**Interfaces – Produces:**
```rust
// keymap/defaults.rs (Bereich Model, Vorgabe [])
TimelineStart, "zeitleiste.anfang", "action-timeline-start", Model, [];
TimelineBack, "zeitleiste.zurueck", "action-timeline-back", Model, [];
TimelineForward, "zeitleiste.vor", "action-timeline-forward", Model, [];
TimelineEnd, "zeitleiste.ende", "action-timeline-end", Model, [];
TimelinePlay, "zeitleiste.abspielen", "action-timeline-play", Model, [];
TimelineMarkerHere, "zeitleiste.marker_hierhin", "action-timeline-marker-here", Model, [];
// planora-feature
pub fn set_suppressed_many(&mut self, ids: &[FeatureId], suppressed: bool) -> Result<RecomputeReport, FeatureError>;
// browser.rs
pub fn request_delete_many(state: &mut AppState, ids: &[FeatureId]);   // ein Plan, eine Rückfrage
pub fn toggle_suppress_many(state: &mut AppState, ids: &[FeatureId]) -> Result<(), String>;
```
**Festlegung (Plan):** `set_suppressed_many`: unbekannte Id → Fehler ohne Änderung; nur Features mit anderem Zustand bekommen `bump()`; `edits += 1` einmal; eine Neuberechnung; nichts zu tun → leerer Bericht, kein Zähler. Ziel des Umschaltens: alle unterdrückt → aktivieren, sonst unterdrücken (A10: Abhängige werden übersprungen, nicht unterdrückt). `request_delete_many` vereinigt die Folgen aller Ids in einem `DeletePlan`. `modell.loeschen` (Entf) nimmt `timeline_selection`, wenn die Leiste den Fokus hat bzw. die Auswahl nicht leer ist. `zeitleiste.gruppe_erstellen` folgt in Task 12.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn zeitleisten_aktionen_sind_belegbar_und_leer() {
    for a in [Action::TimelineStart, Action::TimelineBack, Action::TimelineForward, Action::TimelineEnd,
              Action::TimelinePlay, Action::TimelineMarkerHere] {
        assert_eq!(a.area(), Area::Model); assert!(Keymap::defaults().bindings(a).is_empty());
    }
}
#[test] fn belegte_taste_setzt_marker() { /* TimelineMarkerHere mit F9 belegt, Schritt gewählt → Marker = idx + 1 */ }
#[test] fn mehrfach_unterdruecken_ist_ein_rueckgaengig_schritt() {}
#[test] fn entf_loescht_auswahl_mit_einer_rueckfrage_und_einem_schritt() {}
// planora-feature/tests/recompute.rs
#[test] fn set_suppressed_many_rechnet_einmal_und_zaehlt_einmal() {}
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test keymap_model --test timeline_select; cargo test -p planora-feature --test recompute` → FAIL.
- [ ] **Step 3: Umsetzen**; Zählungen in `keymap.rs` (`Keymap::from_overrides(&o).1.len()`, falls betroffen) und `keymap_overview.rs` nachziehen.
- [ ] **Step 4:** `cargo test -p planora-feature; cargo test -p planora-app -j 4`; fmt/clippy beider Crates.
- [ ] **Step 5: Commit** – `Zeitleiste Task 7: Tasten und Mehrfachbefehle`

---

### Task 8: `check_move` und `move_steps` im Modell

**Files:**
- Modify: `crates/planora-feature/src/timeline.rs`, `lib.rs`, `error.rs`; Create: `crates/planora-feature/src/timeline_groups.rs` (nur `TimelineGroupId`); `crates/planora-app/src/undo_labels.rs` (`undo-timeline-move`); `de.ftl`/`en.ftl`
- Test: `crates/planora-feature/tests/timeline_move.rs` (neu), `crates/planora-app/tests/undo_labels.rs`, `plugin_model.rs`, `parts_sheet.rs`

**Interfaces – Produces:**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)] pub struct TimelineGroupId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum DropTarget { Before(FeatureId), End }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum DropGroup { Outside, Into(TimelineGroupId) }
#[derive(Clone, Debug, PartialEq, Eq)] pub enum MoveRefusal { MarkerNotAtEnd, Unknown, TargetInSelection,
    ParentAfter { step: FeatureId, parent: FeatureId }, ChildBefore { step: FeatureId, child: FeatureId },
    BodyConsumed { reader: FeatureId, consumer: FeatureId }, NestedGroup, NoChange }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Violation { Parent { step: FeatureId, parent: FeatureId }, Body { reader: FeatureId, consumer: FeatureId } }
impl MoveRefusal { pub fn message(&self, doc: &Document) -> String; }
impl Document {
    pub fn order_violations(&self, order: &[FeatureId]) -> BTreeSet<Violation>;
    pub fn check_move(&self, ids: &[FeatureId], to: DropTarget, group: DropGroup) -> Result<(), MoveRefusal>;
    pub fn move_steps(&mut self, ids: &[FeatureId], to: DropTarget, group: DropGroup) -> Result<RecomputeReport, FeatureError>;
}
pub enum FeatureError { /* … */ MoveRefused(MoveRefusal) }   // Display = MoveRefusal::message ohne Namen
```
Texte: `history-move-needs-end` „Zum Umordnen zuerst ans Ende der Zeitleiste springen.“, `timeline-refuse-parent` „„{ $step }“ braucht „{ $parent }“ davor.“, `timeline-refuse-child` „„{ $child }“ braucht „{ $step }“ davor.“, `timeline-refuse-body` „„{ $reader }“ liest einen Körper, den „{ $consumer }“ verbraucht.“, `timeline-refuse-target` „Das Ziel liegt in der Auswahl.“, `timeline-refuse-nested` „Gruppen lassen sich nicht verschachteln.“, `timeline-refuse-unknown`, `undo-timeline-move` „Schritte verschieben“.

**Festlegung (Plan):**
- Reihenfolge der Prüfungen: Marker ≠ Ende → `MarkerNotAtEnd`; leere/doppelte/unbekannte Ids, unbekanntes `Before`, unbekannte Gruppe → `Unknown`; `Before(x)` mit x in `ids` → `TargetInSelection`; Kandidat = Rest in alter Reihenfolge, `ids` in alter Reihenfolge zusammenhängend vor `x` bzw. am Ende; gleiche Reihenfolge und gleiche Gruppen → `NoChange`; dann Regeln.
- Eltern je Schritt (einmal aus der heutigen Reihenfolge): `dependencies()` immer; `weak_dependencies()` und `CopySource::loose_origins()` nur, wenn die Quelle heute vorhanden und davor steht (A1).
- Regel 3 – gelesene Stände (einmal aus heute): `BodyRef` von `Boolean`/`Move`/`Verrunden`; für Flächenleser (`reads_visible`) jeder heute an ihrer Stelle sichtbare Stand `b`, in dessen `chain(b.feature)` eine Herkunft ihrer `FaceRef`/`EdgeRef` liegt. Verstoß `Body { reader, consumer }`, wenn ein anderer Schritt `b` verbraucht (`consumed_bodies`) und in `order` vor `reader` steht.
- Abgelehnt nur bei `nachher \ vorher ≠ ∅`; der erste neue Verstoß (kleinster in `BTreeSet`-Ordnung) wird `MoveRefusal`: `Parent` mit `step ∈ ids` → `ParentAfter`, sonst `ChildBefore { step: parent, child: step }`; `Body` → `BodyConsumed`.
- `move_steps`: `NoChange` → `Ok(RecomputeReport::default())`, kein Zähler; Ablehnung → `Err(MoveRefused)` ohne jede Änderung; Erfolg: Liste umstellen, keine Versionen ändern, `edits += 1`, `recompute()`. Gruppenpflege kommt in Task 10.
- `describe_change`: gleiche Id-Menge, andere Reihenfolge → `undo-timeline-move` (vor dem Vergleich der Arten).

- [ ] **Step 1: Failing tests schreiben** (`timeline_move.rs`):
```rust
#[test] fn harte_eltern_blockieren() {
    assert_eq!(doc.check_move(&[extrude], DropTarget::Before(sketch), DropGroup::Outside),
               Err(MoveRefusal::ParentAfter { step: extrude, parent: sketch }));
    assert_eq!(doc.check_move(&[sketch], DropTarget::End, DropGroup::Outside),
               Err(MoveRefusal::ChildBefore { step: sketch, child: extrude }));
}
#[test] fn schwache_intakte_eltern_blockieren_verlorene_nicht() { /* Projektion vor ihre Quelle → ParentAfter; Quelle gelöscht → Ok */ }
#[test] fn skizze_auf_flaeche_nicht_hinter_vereinigen() { /* BodyConsumed { reader: skizze, consumer: vereinigen } */ }
#[test] fn mehrfachauswahl_landet_zusammenhaengend_in_alter_reihenfolge() {}
#[test] fn ziel_in_auswahl_und_marker_nicht_am_ende() { /* TargetInSelection; MarkerNotAtEnd */ }
#[test] fn unsaubere_ids_werden_abgelehnt() { /* [], [a, a], [FeatureId(999)], Before(FeatureId(999)) → Unknown */ }
#[test] fn ablehnung_aendert_nichts() {
    let (e, m, v) = (doc.edit_count(), doc.model_edit_count(), versions(&doc));
    assert!(doc.move_steps(&[extrude], DropTarget::Before(sketch), DropGroup::Outside).is_err());
    assert_eq!((doc.edit_count(), doc.model_edit_count(), versions(&doc)), (e, m, v));
}
#[test] fn bestehender_verstoss_blockiert_unbeteiligtes_verschieben_nicht() {}
#[test] fn verschieben_das_einen_verstoss_behebt_ist_erlaubt() {}
#[test] fn verringern_und_neu_erzeugen_wird_abgelehnt_meldung_nennt_den_neuen() {}
#[test] fn move_steps_zaehlt_einmal_und_verwendet_unbeteiligte_wieder() {
    let r = doc.move_steps(&[c], DropTarget::Before(b), DropGroup::Outside).unwrap();
    assert!(r.reused.contains(&a)); assert_eq!(doc.model_edit_count(), m + 1);
}
#[test] fn rueckgaengig_ist_voller_weg() { assert_eq!(doc.restore(before).unwrap(), RestoreKind::Full); }
#[test] fn koerpernamen_und_stuecklistenschluessel_bleiben() {}
#[test] fn no_change_ist_ok_ohne_zaehler() {}
```
App: `undo_labels.rs` `umordnen_heisst_schritte_verschieben`; `plugin_model.rs` `model_cache_ist_nach_umordnen_ungueltig`.
- [ ] **Step 2:** `cargo test -p planora-feature --test timeline_move` → FAIL (Typen fehlen).
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p planora-feature; cargo test -p planora-app -j 4 --test undo_labels --test plugin_model --test parts_sheet`; fmt/clippy.
- [ ] **Step 5: Commit** – `Zeitleiste Task 8: Umordnen im Modell`

---

### Task 9: Ziehen in der Leiste mit Rückmeldung

**Files:**
- Create: `crates/planora-app/src/history_bar/drag.rs`; Modify: `history_bar/view.rs`, `mod.rs`, `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/history_bar_ui.rs`, `timeline_drag.rs` (neu)

**Interfaces – Produces** (`drag.rs`):
```rust
pub const DRAG_THRESHOLD_PX: f32 = 4.0;
pub(crate) struct DragState { pub ids: Vec<FeatureId>, pub start: Pos2, pub active: bool }   // egui-Speicher je Leiste
pub(crate) fn gap_target(steps: &[StepView], gap: usize) -> DropTarget;   // Lücke i → Before(steps[i].id) bzw. End
pub fn can_start_drag(state: &AppState) -> Result<(), String>;            // Marker am Ende, keine offene Skizze/Dialog, nicht schreibgeschützt
```
Texte: `timeline-step-label` „Schritt { $n }: { $name }, { $state }“, `timeline-drop-here` „Hier einfügen“, `timeline-drop-refused` „Hier nicht möglich: { $why }“, `history-move-hint` „Zum Umordnen erst ans Ende springen.“

**Festlegung (Plan):** Gezogen werden: Schritt unter der Maus, bzw. die ganze Auswahl, wenn er in ihr liegt. Ab 4 px Weg Ziehbild (halbdurchsichtig), Rollen am Rand; Einfügelinie in Akzentfarbe bzw. rot mit Mauszeiger `NotAllowed` und Tooltip `MoveRefusal::message`. `check_move` läuft nur beim Wechsel der Lücke. Loslassen erlaubt → `move_steps` + `refresh`; verboten/Esc/Rechtsklick → nichts. Startet kein Ziehen, weil der Marker nicht am Ende steht, steht `history-move-needs-end` in der Statuszeile; Tooltip am Schritt dann zusätzlich `history-move-hint`.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn unter_vier_pixeln_bleibt_es_ein_klick() {}
#[test] fn erlaubtes_ziehen_ist_ein_schritt_schritte_verschieben() { assert_eq!(ws.active_tab().history.undo_label(), Some("Schritte verschieben")); }
#[test] fn verbotenes_ziehen_zeigt_grund_und_aendert_nichts() { /* Tooltip „‚Extrusion 1‘ braucht ‚Skizze 1‘ davor.“ */ }
#[test] fn esc_und_rechtsklick_brechen_ohne_spur_ab() {}
#[test] fn ziehen_ohne_aenderung_legt_keinen_schritt_an() { /* eigene Lücke; Lücke zwischen zwei Gewählten */ }
#[test] fn marker_nicht_am_ende_startet_kein_ziehen_und_meldet() { assert_eq!(s.message.as_deref(), Some("Zum Umordnen zuerst ans Ende der Zeitleiste springen.")); }
#[test] fn schreibgeschuetzt_und_offene_skizze_ziehen_nicht() {}
#[test] fn accesskit_texte_fuer_schritt_und_einfuegelinie() {}
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test timeline_drag` → FAIL.
- [ ] **Step 3: Umsetzen** (Aufteilung von `view.rs` nach §9: Ziehen hierher, Gruppen in Task 12).
- [ ] **Step 4:** `cargo test -p planora-app -j 4`; fmt/clippy.
- [ ] **Step 5: Commit** – `Zeitleiste Task 9: Ziehen in der Leiste`

---

### Task 10: Gruppen im Modell und ihre Pflege

**Files:**
- Modify: `crates/planora-feature/src/timeline_groups.rs`, `model.rs` (Feld `timeline_groups`), `snapshot.rs` (`timeline_groups` im `Snapshot`, nicht in `same_model`, schneller Weg in `restore` übernimmt sie), `ops.rs` (`check_invariants`, `delete_with_dependents`), `recompute.rs` (`insert_feature`), `timeline.rs` (`check_move`/`move_steps` mit Gruppen), `lib.rs`, `de.ftl`/`en.ftl`
- Test: `crates/planora-feature/tests/timeline_groups.rs` (neu), `timeline_move.rs`, `snapshot.rs`

**Interfaces – Produces:**
```rust
#[derive(Clone, Debug, PartialEq)] pub struct TimelineGroup { pub id: TimelineGroupId, pub name: String, pub members: Vec<FeatureId> }
#[derive(Clone, Debug, PartialEq, Default)] pub struct TimelineGroups { pub groups: Vec<TimelineGroup>, pub next: u64 }
pub const MAX_TIMELINE_GROUP_NAME_CHARS: usize = 200;
impl TimelineGroups { pub fn is_empty(&self) -> bool; pub fn group(&self, id: TimelineGroupId) -> Option<&TimelineGroup>;
    pub fn group_of(&self, f: FeatureId) -> Option<TimelineGroupId>;
    pub fn check(&self, order: &[FeatureId]) -> Result<(), FeatureError>; }
impl Document {
    pub fn timeline_groups(&self) -> &TimelineGroups;
    pub fn create_timeline_group(&mut self, ids: &[FeatureId]) -> Result<TimelineGroupId, FeatureError>;
    pub fn rename_timeline_group(&mut self, id: TimelineGroupId, name: &str) -> Result<(), FeatureError>;
    pub fn dissolve_timeline_group(&mut self, id: TimelineGroupId) -> Result<(), FeatureError>;   // Inhalt bleibt
}
pub struct Snapshot { /* … */ pub timeline_groups: TimelineGroups }
```
Texte: `timeline-group-name` „Gruppe{ $n }“ (Form wie `tree-group-name`, A5/A8), `timeline-group-not-contiguous` „Nur zusammenhängende Schritte lassen sich gruppieren.“, `timeline-refuse-nested` (Task 8), `timeline-group-name-empty`, `timeline-group-unknown`.

**Festlegung (Plan):** Gruppenänderungen zählen wie Skizzengruppen über `drawing_edits` (`edit_count` steigt, `model_edit_count` nicht). Anlegen: Ids zusammenhängend, keine schon gruppiert, Name „Gruppe n“ mit kleinstem freien n, Gruppe an ihre Listenstelle einsortiert, `next += 1`. Umbenennen mit leerem Namen = alter Name (kein Fehler, keine Änderung). Grenzen: Anzahl über `check_len` beim Laden; Name ≤ 200 Zeichen. Pflege: `insert_feature` → Mitglied nur, wenn die Nachbarn links und rechts der Einfügestelle Mitglieder derselben Gruppe sind (A4); `delete_with_dependents` → Ids entfernen, leere Gruppen fallen weg; `move_steps` → `Into(g)`: verschobene Schritte werden Mitglieder von g an ihrer neuen Stelle, und `Before`/`End` muss innerhalb oder am Innenrand von g liegen, sonst `Unknown`; `Outside`: verschobene Schritte verlassen ihre Gruppe, außer `ids` ist genau eine ganze Gruppe (die Gruppe wandert mit); `ids` enthält eine ganze Gruppe und `Into(h)` → `NestedGroup`; leere Gruppen entfallen.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn anlegen_zusammenhaengend_und_nicht() {
    let g = doc.create_timeline_group(&[b, c]).unwrap();
    assert_eq!(doc.timeline_groups().group(g).unwrap().name, "Gruppe1");
    assert!(doc.create_timeline_group(&[a, c]).is_err());            // nicht zusammenhängend
    assert!(doc.create_timeline_group(&[c, d]).is_err());            // c schon gruppiert
}
#[test] fn einzelner_schritt_darf_eine_gruppe_bilden() {}
#[test] fn gruppen_zaehlen_nicht_zum_modell() { /* edit_count +1, model_edit_count gleich, same_model true */ }
#[test] fn einfuegen_nur_strikt_zwischen_mitgliedern() { /* Marker zwischen b|c → Mitglied; vor b oder hinter c → außerhalb */ }
#[test] fn loeschen_entfernt_mitglieder_leere_gruppe_entfaellt() {}
#[test] fn ziehen_in_und_aus_der_gruppe() { /* Into(g) → Mitglied; Outside aus der Klammer → kein Mitglied; leere Gruppe entfällt */ }
#[test] fn ganze_gruppe_wandert_mit_verschachteln_ist_verboten() {}
#[test] fn into_unbekannte_gruppe_ist_unknown() {}
#[test] fn invarianten_werden_beim_bauen_geprueft() { /* Snapshot mit Lücke/doppelt/unbekannt/leer → from_snapshot Err */ }
#[test] fn rueckgaengig_stellt_reihenfolge_und_gruppen_her() {}
```
- [ ] **Step 2:** `cargo test -p planora-feature --test timeline_groups` → FAIL.
- [ ] **Step 3: Umsetzen.** `planora-project` setzt `timeline_groups: TimelineGroups::default()` beim Lesen und schreibt nichts (Format folgt in Task 11) – so bleibt `planora-project` grün.
- [ ] **Step 4:** `cargo test -p planora-feature; cargo test -p planora-project; cargo test -p planora-app -j 4 --test undo_labels`; fmt/clippy.
- [ ] **Step 5: Commit** – `Zeitleiste Task 10: Gruppen im Modell`

---

### Task 11: Dateiformat 28 mit allen Versionstests

**Files:**
- Modify: `crates/planora-project/src/convert.rs` (`FORMAT_VERSION = 28`, `format_with` neue Spitze, Lesen/Schreiben), `format.rs` (`zeitleistengruppen`), `de.ftl`/`en.ftl` (`proj-feat-timeline-groups`, `proj-l-timeline-groups`, Meldungen für kaputte Gruppen)
- Create: `crates/planora-project/tests/format_28.rs`
- Modify (Versionstests `assert_eq!(FORMAT_VERSION, 27)` → 28, alle 18): `canvas_format.rs`, `dimensions_format.rs`, `drawings_format.rs`, `format18_text.rs`, `format2.rs`, `format21.rs`, `format22.rs`, `format3.rs`, `format_23.rs`, `format_25.rs`, `format_27.rs`, `parameter_format.rs`, `parts_format.rs`, `plugin_koerper.rs`, `plugin_sections.rs`, `section_format.rs`, `sheet_format.rs`, `step_format.rs`; dazu jede Stelle mit `FORMAT_VERSION + 1`/„neuer als“ in `docstore.rs`- und `plugin_blobs.rs`-Tests prüfen

**Interfaces – Produces:**
```rust
// format.rs
#[derive(Serialize, Deserialize)] pub struct ZeitleistengruppeDto { pub name: String, pub schritte: Vec<u64> }
// VersionFile
#[serde(default, skip_serializing_if = "Vec::is_empty")] pub zeitleistengruppen: Vec<ZeitleistengruppeDto>,
// convert.rs
pub const FORMAT_VERSION: u32 = 28;
fn timeline_groups_from(origin: &str, file: &VersionFile) -> Result<TimelineGroups>;  // Kennungen 1..n, next = n + 1
fn timeline_groups_to(g: &TimelineGroups) -> Vec<ZeitleistengruppeDto>;
```
**Festlegung (Plan):** `format_with` beginnt mit `if !s.timeline_groups.groups.is_empty() { 28 }`; `next` und Kennungen gehen nie in die Datei (anders als Skizzengruppen, deren `next != 0` schon Format 22 auslöst). Prüfung beim Lesen in dieser Reihenfolge: Format < 28 und Feld nicht leer → `proj-since-format`; `check_len`; je Gruppe Name nicht leer und ≤ 200 Zeichen, `schritte` nicht leer, bekannt, nicht doppelt, zusammenhängend in Listenordnung; Gruppen in Listenordnung; danach `TimelineGroups::check`.

- [ ] **Step 1: Failing tests schreiben** (`format_28.rs`):
```rust
#[test] fn ohne_gruppen_bytegleich() { /* jede Probe aus tests/fixtures* und den Format-Tests 1–27: decode → encode == Bytes */ }
#[test] fn mit_gruppe_format_28_hin_und_zurueck() {
    assert_eq!(required_format(&snap), 28);
    let back = decode_version(&encode_version(&snap).unwrap()).unwrap();
    assert_eq!(back.timeline_groups.groups[0].members, snap.timeline_groups.groups[0].members);
    assert_eq!(back.timeline_groups.groups[0].id, TimelineGroupId(1)); assert_eq!(back.timeline_groups.next, 2);
}
#[test] fn gruppenfeld_vor_format_28_ist_ein_fehler() {}
#[test] fn kaputte_zeitleistengruppen_werden_abgelehnt() { /* je Fall aus Review Focus 5 → Err(Corrupt) */ }
#[test] fn aufgeloeste_gruppe_bleibt_bytegleich() { /* anlegen, auflösen, speichern == Ausgangsbytes, Format wie vorher */ }
#[test] fn neuestes_format_ist_28() { assert_eq!(FORMAT_VERSION, 28); }
```
- [ ] **Step 2:** `cargo test -p planora-project --test format_28` → FAIL.
- [ ] **Step 3: Umsetzen**; alle 18 Versionsprüfungen im selben Commit auf 28.
- [ ] **Step 4:** `cargo test -p planora-project; cargo test -p planora-app -j 4 --test project --test zip_store --test versions_ui`; fmt/clippy `planora-project`.
- [ ] **Step 5: Commit** – `Zeitleiste Task 11: Dateiformat 28`

---

### Task 12: Gruppen in der Oberfläche

**Files:**
- Create: `crates/planora-app/src/history_bar/groups.rs`; Modify: `history_bar/model.rs` (`TimelineItem`), `view.rs`, `state.rs` (`timeline_expanded`), `undo_labels.rs`, `keymap/defaults.rs` (`zeitleiste.gruppe_erstellen`), `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/timeline_groups_ui.rs` (neu), `undo_labels.rs`, `keymap_model.rs`, `dialog_dock_keys.rs` (läuft mit)

**Interfaces – Produces:**
```rust
pub enum TimelineItem { Step(StepView), Group(GroupView) }
pub struct GroupView { pub id: TimelineGroupId, pub name: String, pub members: Vec<StepView>,
                       pub expanded: bool, pub worst: StepState }
pub fn items(state: &AppState) -> Vec<TimelineItem>;                   // flach, Gruppen als ein Eintrag
pub timeline_expanded: BTreeSet<TimelineGroupId>,                      // AppState, je Tab, nicht gespeichert
pub fn can_group(state: &AppState) -> Result<(), String>;              // Grund für den gesperrten Menüpunkt
pub fn create_group(state: &mut AppState) -> Result<TimelineGroupId, String>;   // aufgeklappt, Umbenennen aktiv
pub fn set_expanded(state: &mut AppState, g: TimelineGroupId, open: bool) -> Result<(), String>;
TimelineGroupCreate, "zeitleiste.gruppe_erstellen", "action-timeline-group-create", Model, [];
```
Texte: `history-group-create` „Gruppe erstellen“, `history-group-expand`/`-collapse`, `timeline-group-marker-inside` „Der Marker steht in der Gruppe.“, `timeline-group-delete-title`, `timeline-group-delete-only` „Nur Gruppe löschen“, `timeline-group-delete-all` „Gruppe und Inhalt löschen“, `timeline-group-label` „Gruppe { $name }, { $count } Schritte, { $open }“, `undo-timeline-group-create`, `-dissolve`, `-rename`.

**Festlegung (Plan):** Nach dem Öffnen eines Dokuments ist nur die Gruppe aufgeklappt, in der der Marker zwischen zwei Mitgliedern steht. Umbenennen inline in der Klammer (Enter übernimmt, Esc/Fokusverlust ohne Enter bricht ab; leer = alter Name). Rückfrage „Löschen“ an der Gruppe als `.fixed()`-Dialog; „Gruppe und Inhalt löschen“ = `request_delete_many(members)` samt Abhängigen-Rückfrage. `describe_change`: mehr Gruppen bei gleichen Features → create; weniger Gruppen bei gleichen Features → dissolve; gleiche Ids, anderer Name → rename; gleiche Reihenfolge, andere Mitglieder → `undo-timeline-move`. Kontextmenü an der Gruppe: Aufklappen/Zuklappen, Umbenennen, Unterdrücken/Aktivieren, Im Browser suchen (alle Mitglieder), Löschen; kein „Marker hierhin“. Schrittmenü bekommt Punkt 6 „Gruppe erstellen“ (gesperrt mit Tooltip aus `can_group`); er steht auch bei nur einem gewählten Schritt, weil ein einzelner Schritt eine Gruppe bilden darf (Spec §4.5 geht dem „nur mit Mehrfachauswahl“ in §4.6 vor). Die Rückfrage „Löschen“ ist `.fixed()`, braucht also keinen `dock_key`.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn gruppe_erstellen_nur_zusammenhaengend() { /* can_group Err("Nur zusammenhängende Schritte lassen sich gruppieren.") */ }
#[test] fn teil_einer_gruppe_oder_ganze_gruppe_sperrt() { /* Err("Gruppen lassen sich nicht verschachteln.") */ }
#[test] fn neue_gruppe_ist_aufgeklappt_und_im_umbenennen_modus() {}
#[test] fn zuklappen_gesperrt_wenn_marker_innen() { assert_eq!(set_expanded(&mut s, g, false), Err("Der Marker steht in der Gruppe.".into())); }
#[test] fn umbenennen_enter_uebernimmt_esc_laesst_nichts() {}
#[test] fn aufloesen_nur_gruppe_und_mit_inhalt() {}
#[test] fn klappzustand_kein_rueckgaengig_und_nach_oeffnen_zu() {}
#[test] fn undo_beschriftungen_der_gruppen() {}
#[test] fn gruppe_erstellen_ist_belegbar() {}
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test timeline_groups_ui` → FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p planora-app -j 4`; fmt/clippy.
- [ ] **Step 5: Commit** – `Zeitleiste Task 12: Gruppen in der Oberfläche`

---

### Task 13: Marker, Ziehen und Unterdrücken mit Gruppen

**Files:**
- Modify: `crates/planora-app/src/history_bar/{model,view,drag,groups}.rs`, `browser.rs`
- Test: `crates/planora-app/tests/timeline_groups_ui.rs`, `timeline_drag.rs`

**Interfaces – Consumes:** `items`, `GroupView`, `move_steps(…, DropGroup::Into(g))`, `set_suppressed_many`. **Produces:**
```rust
pub(crate) fn gap_drop(items: &[TimelineItem], gap: usize) -> (DropTarget, DropGroup);  // Innenrand/Mitgliederlücke → Into(g)
pub fn suppress_group(state: &mut AppState, g: TimelineGroupId) -> Result<(), String>;  // alle oder keine, ein Schritt
```
**Festlegung (Plan):** Zugeklappte Gruppe: `step`/Abspielen springen über alle Mitglieder (A3), Marker-Lücken nur vor und hinter der Gruppe, Ziehen am Eintrag zieht alle Mitglieder, Klick wählt alle Mitglieder. Aufgeklappt: Lücken zwischen Mitgliedern und Innenränder → `Into(g)`, Außenränder → `Outside`. Unterdrücken am Gruppeneintrag: sind alle Mitglieder unterdrückt → aktivieren, sonst alle unterdrücken (A6). Abzeichen der zugeklappten Gruppe: Fehler vor Warnung.

- [ ] **Step 1: Failing tests schreiben:**
```rust
#[test] fn zugeklappte_gruppe_wird_beim_vor_und_zurueck_uebersprungen() { /* b,c gruppiert, Marker 1 → step(true) → 3 */ }
#[test] fn abspielen_springt_ueber_die_gruppe() {}
#[test] fn marker_hierhin_fehlt_an_der_gruppe() {}
#[test] fn ziehen_auf_innenrand_macht_zum_mitglied_aussen_nicht() {}
#[test] fn mitglied_aus_der_klammer_ziehen_nimmt_es_heraus_leere_gruppe_entfaellt() {}
#[test] fn zugeklappte_gruppe_ziehen_zieht_alle_mitglieder() {}
#[test] fn gruppe_unterdruecken_ein_schritt_aktivieren_ebenso() {}
#[test] fn abzeichen_zeigt_schlimmstes_mitglied() {}
```
- [ ] **Step 2:** `cargo test -p planora-app -j 4 --test timeline_groups_ui --test timeline_drag` → FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p planora-app -j 4`; fmt/clippy.
- [ ] **Step 5: Commit** – `Zeitleiste Task 13: Marker und Ziehen mit Gruppen`

---

### Task 14: Messtests

**Files:**
- Modify: `crates/planora-app/tests/history_perf.rs`; `crates/planora-feature/tests/timeline_move.rs` (Messfall `#[ignore]` wie die anderen Messtests)
- Test: dieselben

**Festlegung (Plan):** Grenzen wie die bestehenden Messtests des Projekts (Release): Leiste mit 500 Features zeichnen < 16 ms je Bild, `check_move` bei 500 Features < 10 ms, Rückkehr des Bearbeiten-Markers bei 500 Features rechnet nur Geänderte (`RecomputeReport::computed` ≤ Schritte ab dem bearbeiteten bis `m0`). Liegt ein Wert darüber: Ursache beheben (Eltern/gelesene Stände einmal je Aufruf vorberechnen), nicht die Grenze heben.

- [ ] **Step 1: Messtests schreiben** – `leiste_mit_500_features_zeichnen`, `check_move_bei_500_features`, `rueckkehr_des_markers_rechnet_nur_geaendertes`.
- [ ] **Step 2:** `cargo test --release -p planora-app --test history_perf -- --ignored; cargo test --release -p planora-feature --test timeline_move -- --ignored` → zuerst FAIL (Tests fehlen), dann Werte notieren.
- [ ] **Step 3: Nötige Beschleunigung umsetzen.**
- [ ] **Step 4:** dieselben Befehle grün; volle Prüfung Windows + WSL (`~/wsl-s6-full.sh`, danach WSL-Platte aufräumen laut Projektregel), `cargo deny check`.
- [ ] **Step 5: Commit** – `Zeitleiste Task 14: Messtests`

---

### Task 15: Doku und Handliste

**Files:**
- Modify: `docs/superpowers/offene-punkte.md` (Abschnitt „Verlaufsleiste und Feature-Baum“ → „Zeitleiste“), `docs/funktionen.md` (Abschnitt „Verlaufsleiste“ → „Zeitleiste“, Inhaltsverzeichnis), `CHANGELOG.md` (Eintrag „Unreleased“)

**Inhalt (Entscheidungen):**
- „Stand und Geliefertes“ neu: eine Leiste, ein Marker, Einfügen samt Umhängen, Bearbeiten mit Markersprung, Umordnen, Gruppen, Mehrfachauswahl, Tasten (alle ohne Vorgabe), Format 28 nur mit Gruppen, Format-11-Dateien mit Hinweis.
- „Abweichungen von Fusion“: A2 (Grund beim verbotenen Ziehen im Tooltip), A1 (schwache Bezüge blockieren), A10 (Mehrfach-Unterdrücken je Feature).
- „Annahmen“: A3, A4, A5, A6, A7, A8, A9, A11 je ein Satz mit Verweis auf die Spec; A11 (Gegenstück beim Löschen) als offener Punkt.
- „Handliste“ (nur nach Dennis' Go, 1920 × 1080): Format-11-Datei öffnen, zwei Plug-in-Körper, Einfügen vor Vereinigen, Doppelklick-Bearbeiten mit OK/Abbrechen, Ziehen erlaubt/verboten mit Tooltip, Gruppe anlegen/zuklappen/umbenennen/auflösen, Tasten belegen.
- Die alte Beschreibung „Schritte des gewählten Körpers“ und jede Erwähnung der Sperre „zurückgesetzt“ entfernen.

- [ ] **Step 1:** Abschnitte schreiben; Plattformliste nennt Windows und Ubuntu.
- [ ] **Step 2:** `grep -n "Körper ist zurückgesetzt\|gewählten Körpers" docs/` → keine Treffer in Zeitleisten-Abschnitten.
- [ ] **Step 3: Commit** – `Zeitleiste Task 15: Doku`; danach Vault-Notiz nach Projektregel (nicht im Repo).

---

## Selbstprüfung (erledigt)

- **Spec-Abdeckung:** §1/§4.1 → T1; §4.2 → T1 (Marker), T13 (Gruppen); §4.3 → T2 (Sperre), T4 (Umhängen), T10 (Gruppenrand); §4.4 → T8/T9; §4.5 → T10/T12/T13; §4.6 → T6 (Schritt), T12 (Gruppe, Punkt 6); §4.7 → T6; §4.8 → T9 (Tooltips, AccessKit), T13 (Abzeichen); §4.9 → T7/T12; §4.10 → T5; §5.1/§5.2 → T3; §5.3 → T10/T11; §5.4 → T8 (+ Gruppen T10); §5.5 → T4/T5/T7/T8/T12; §5.6 → T8; §5.7 → T8; §6 → T1/T2/T6; §7 → in den Tasks verteilt, Messtest T14; §8 → T15; §9 → Festlegungen (Plan) in T1/T9/T10/T12; §10 → Reihenfolge T1–T15.
- **Typen:** `TimelineGroupId` entsteht in T8 und wird in T10 nur ergänzt; `DropGroup::Into` ist ab T8 da und liefert bis T10 `Unknown`; `StepView.color` (T1) speist `GroupView.members` (T12); `set_suppressed_many` (T7) nutzt T13; `request_delete_many` (T7) nutzt T12; `MoveRefusal::message` (T8) speist den Tooltip (T9).
- **Rot zwischen Tasks:** T1 nimmt der UI das Setzen von Rückrollstellen, T2 entfernt den letzten App-Leser vor T3; T10 lässt `planora-project` mit leeren Gruppen grün, T11 schreibt sie.
