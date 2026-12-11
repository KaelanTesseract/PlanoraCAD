# TP 10 Abschluss, Paket 3 (Flächenanalysen) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alle offenen Punkte aus Zebra (10e), Krümmungskarte und Minimalradius (10f), Entformschräge und Zugänglichkeit (10g) sowie Isokurven und Krümmungskamm (10h) abschließen. Am Ende ist jeder Punkt in `offene-punkte.md` erledigt, verschoben oder „bleibt eigene Festlegung“.

**Architecture:** Zuerst die Bestandsliste (Task 1) und die Fusion-Belege (Task 2); spätere Tasks verzweigen mit fester Regel auf deren Ergebnis. Danach von unten nach oben:
- `planora-kernel` (`src/curvature.rs`): Entartungen (Spindeltorus, Kegelspitze, Grenzwert-Normale), Torus-Radius auf dem getrimmten Teil, beweisbare Schranke für den kleinsten NURBS-Radius, diskrete Krümmung für Netze.
- `planora-render`: Grenzwert-Normale im Shader, Rückfall ohne Speicherpuffer über eine Eckentextur, NURBS-Grenzen, Teil-Hochladen zu großer Analysen, zweite Bezugsachse der Streifen, Tiefenkarten und Neuversuch.
- `planora-feature` (`src/isocurves.rs`, `src/edge_comb.rs`): Isokurven-Kleinpunkte und Fensterumrisse.
- `planora-app`: Fenster bei Rückgängig, Vorschau beim Bearbeiten, Menüsymbole, Zugänglichkeit, Isokurven-Cache, Schnittebene, Warnzeichen, Knopf „Erneut versuchen“.
- `planora-project`: Doppelprüfung der Kennungen beim Laden.

Zum Schluss die Doku mit Handtest-Abschnitt.

**Tech Stack:** Rust-Workspace PlanoraCAD (egui/wgpu, WGSL, cargo-nextest).
- Crates: `planora-kernel`, `planora-render`, `planora-feature`, `planora-sketch` (nur Kamm-Hilfen), `planora-project`, `planora-i18n`, `planora-app`.
- Keine neue Abhängigkeit.

**Spec:** `docs/superpowers/specs/2026-12-10-tp10-abschluss-design.md`.
- Gilt „Paket 3“ (Z. 221–286), dazu Z. 1–87 (Umfang, Nur-Verweis, Bestandsliste, Einträge Z. 74–77, Fusion-Regel), „Tempoziele“ (Z. 288–291), „Einschränkungen“ (Z. 293–305) und „Was dem Umsetzer überlassen bleibt“ (Z. 307 ff.).
- Quellen der Punkte:
  - `docs/superpowers/offene-punkte.md`: 10e Z. 4216–4233, 10f Z. 4235–4259, 10g Z. 4273–4290, 10h Z. 4292–4328 (Z. 4261–4271 gehört nicht dazu);
  - Specs `2026-12-07-zebra-design.md`, `2026-12-07-kruemmung-design.md`, `2026-12-08-entformung-design.md`, `2026-12-09-isokurven-design.md` (alle in `docs/superpowers/specs/`).

## Global Constraints

- **Arbeitsort:** nur Worktree `D:\Testumgebung\PlanoraCAD-tp10-p3`, Zweig `feature/tp10-abschluss-3`. Bei Code-Fragen zuerst `graphify query "<frage>"` im Repo `D:\Testumgebung\PlanoraCAD`, dann die Dateien lesen. Zeilennummern in diesem Plan stammen von master a470fdcf; vor dem Ändern im Editor prüfen.
- **Vorbild Fusion:** Verhalten wie Autodesk Fusion, aber kein Autodesk-Material im Repo, also keine Symbole, Texte, Bilder und keine Zitate über 15 Wörter. Die neuen Menüsymbole (Task 9) sind eigene Zeichnungen.
- **Texte:** nur über `tr!`/`msg!`. Jeder neue Schlüssel steht in `crates/planora-i18n/languages/de.ftl` **und** `en.ftl`.
- **Sprache im Code:** Kommentare deutsch. Log-, Panic- und Assert-Texte englisch; die Tests `*_speaks_english` bleiben grün.
- **Dateiformat:** master schreibt Format 34 (`FORMAT_VERSION` in `crates/planora-project/src/convert.rs:75`). Neue Daten entstehen höchstens in Task 11 (Felder der Zugänglichkeit, nur wenn Task 2 sie belegt). Dann und nur dann Format 35; alte Dateien laden weiter und speichern ohne die neuen Felder bytegleich. Jeder andere Task, der neue Daten bräuchte: anhalten und den Controller fragen.
- **Neue Dialoge:** keine. Neue Felder in vorhandenen Fenstern bleiben im Fenster (`.dock_key(...)` unverändert).
- **Rückgängig:** Ein Befehl ist ein Rückgängig-Schritt.
- **CPU und GPU gleich:** Jede Konstante oder Regel, die in `planora-kernel/src/curvature.rs` und in `planora-render` (Rust und WGSL) doppelt steht, wird in allen drei Stellen gleich geändert; die vorhandenen Paritätstests bleiben grün.
- **Cargo:** Jeder Lauf mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Nie `cargo … | head`; die Ausgabe ganz lesen oder in eine Datei im Scratchpad leiten.
- **Tests:** cargo-nextest, gebündelt in `tests/all.rs` je Crate.
  - Neue Testdatei: danach `python tools/bundle-tests.py` (sonst schlägt `all_test_files_are_listed` fehl).
  - Eine Datei: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`; ein Test: `-E 'test(=datei::name)'`.
  - Unit-Tests in `src`: `cargo nextest run -p <crate> --lib -E 'test(/name/)'`.
- **Standardprüfung** (am Ende jedes Code-Tasks):
  - `cargo nextest run -p <crate>` für jede geänderte Crate;
  - `cargo fmt -p <crate> -- --check` je geänderter Crate, nie `--all`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo deny check`, wenn `Cargo.toml` oder `Cargo.lock` geändert wurde.
- **Tempotests:** mit `#[ignore = "Laufzeit, nur im Release"]`, Aufruf `cargo nextest run -p <crate> --release --run-ignored only -E 'test(=…)'`, Median aus 5 Läufen, Ausgabe des Messwerts mit `eprintln!`. Paket 3 hat kein Ziel mit festem Wert, das den Merge blockiert (Spec Z. 291): Task 14 misst nur.
- **GPU-Tests:** über `analysis_common::{gpu, gpu_lock}` (`crates/planora-render/tests/analysis_common/mod.rs`). Ohne Adapter scheitern sie, außer `PLANORA_NO_GPU=1` ist gesetzt. Den Rückfall ohne Speicherpuffer erzwingt `GpuScene::new(device, format, false)` (wie `analysis_gpu.rs:633`).
- **Fusion-Regel:** Task 2 schreibt je Frage `belegt: …` oder `nicht belegt`.
  - „Belegt“ wird so gebaut.
  - „Nicht belegt“: Das heutige Verhalten bleibt (Ausnahme: wo die Spec selbst ein Verhalten vorgibt, steht das im Task). Status „bleibt eigene Festlegung“, dazu eine Zeile in „In Fusion nachsehen“ der Bestandsliste.
  - „Belegt, aber anders als heute“ bei einer Frage, für die der Task keine Bauvorschrift hat: den Controller fragen. Der Punkt bleibt bis dahin „offen“.
- **Commits:**
  - Autor `Dennis Guse <info@dennis-guse.de>`.
  - Deutsche Nachricht `TP 10 Paket 3 Task N: <Titel>`.
  - Letzte Zeile genau `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
  - Kein Push und kein `git stash` ohne Pfadangabe.
  - Testaufnahmen aus `.update-test` nie committen.
- **Nicht Teil des Plans:** voller Testlauf Windows + WSL (`tools/pruefung.ps1`, `-Linux`, nacheinander), Handtest (nur nach Go, 1920×1080), Merge und Vault-Notiz. Das macht der Controller.
- **Bestandsliste nachtragen:** Jeder Task trägt am Ende den Status seiner Punkte in `docs/superpowers/tp10-abschluss-paket3.md` ein (Spalte Status, mit „Task N“).

## Review Focus

1. **Rückgängig, während ein Analyse-Fenster eine Analyse bearbeitet, die durch das Rückgängig verschwindet.** Das Fenster bleibt offen, die Eingaben bleiben, OK legt die Analyse neu an; kein Absturz, keine verwaiste Vorschau. Test in Task 8: `undo_removing_the_edited_analysis_keeps_window_and_inputs`.
2. **Grafikkarte ohne Speicherpuffer im Fragment-Shader** (alte GL-Treiber). Zebra und Krümmung zeigen Farben aus der Eckentextur statt Grau, auch an Polen; nichts stürzt beim Wechsel zwischen Analysen ab. Test in Task 5: `forced_fallback_colours_curvature_from_vertex_texture`.
3. **Analyse über viele große NURBS-Körper, von denen nur einige in den Grafikspeicher passen.** Die passenden werden gefärbt, die übrigen bleiben normal schattiert, das Fenster nennt die Zahl; der Hinweis erscheint nicht bei jedem Bild neu. Test in Task 6: `oversized_analysis_uploads_what_fits_and_names_the_rest`.
4. **Isokurven an einem Körper mit 1000 Flächen, Wert im Fenster schnell mehrmals ändern.** Alte Aufträge enden je Fläche, nur die eigene Darstellung wird neu gebaut, alte Parameterergebnisse verschwinden aus dem Speicher. Test in Task 12: `rapid_count_changes_keep_one_job_and_drop_stale_params`.
5. **Kleinster Radius auf einer NURBS-Fläche mit schmaler Krümmungsspitze zwischen zwei Rasterpunkten.** Der gemeldete Radius liegt höchstens 1 % über dem wahren Wert. Test in Task 4: `narrow_curvature_peak_between_grid_points_is_found_within_one_percent`.

---

### Task 1: Bestandsliste anlegen

**Files:**
- Create: `docs/superpowers/tp10-abschluss-paket3.md`

**Interfaces:**
- Produces: die Kennungen, die alle Tasks nutzen.
  - `P3-1` … `P3-24` sind die Nummern der Spec, Paket 3 (Z. 223–282).
  - Einträge aus Spec Z. 74–77, die zu Paket 3 gehören: `S-10f-1` spitzer Kegel meldet „scharf“ statt 0 mm (Z. 75); `S-10f-2` Radien in Dokumenteinheit, nach der Fusion-Regel (Z. 76); `S-10g-1` Vorzeichenregeln der Richtung in der Doku belegt (Z. 77).
  - Zusatzpunkte nach der Lücken-Regel: `Z-10f-1` gescheiterter Minimalradius-Auftrag zeigt den Fehler bis zur nächsten Modelländerung (Z. 4250); `Z-10f-2` Palette und Formeln der Krümmungskarte unbestätigt (Z. 4239); `Z-10g-1` Querschnitt wirkt nicht auf die Tiefenkarte der Zugänglichkeit (Z. 4285, zweiter Halbsatz).
- Abschnitte der Datei: `## Bestand` (Tabelle), `## In Fusion nachsehen`, `## Handtest Paket 3`, `## Verschoben`.

**Zuordnung** (`offene-punkte.md`, Zeile → Punkt). Ohne Zusatz „offen“; „Entsch.“ = „Entscheidung, kein offener Punkt“; „Plug-in“ = „verschoben nach Plug-in-Schnittstelle (nach 1.1)“.
- **10e:** 4220 Plug-in · 4221 P3-1 · 4222 P3-2 · 4223 Entsch. · 4224 P3-3 · 4225 P3-4 · 4226 P3-5 · 4227 P3-6 · 4228 P3-7 · 4229 P3-8 · 4230 P3-9 · 4231 P3-10 · 4232 P3-11 · 4233 Entsch. (Gegenlesen im Handtest).
- **10f:** 4237 S-10f-1 · 4238 Plug-in · 4239 Z-10f-2 · 4240–4244 Entsch. · 4245 S-10f-2 · 4246 Entsch. · 4247 P3-15 · 4248 P3-1 · 4249 P3-12 · 4250 Z-10f-1 · 4251 P3-13 · 4252 P3-3 und P3-14 · 4253 Entsch. · 4254 P3-5 · 4255 Entsch. · 4256 Entsch. · 4257 Entsch. (Exporte: verschoben nach Zeichnungen Stufe 2) · 4258 P3-11 · 4259 Entsch.
- **10g:** 4275 Entsch. · 4276 P3-17 · 4277 P3-17 und P3-18 · 4278 P3-16 · 4279 P3-16 · 4280 Plug-in · 4281 P3-16 · 4282 verschoben nach TP 29 (Entformungsfarben) · 4283 P3-16 · 4284 S-10g-1 · 4285 P3-16 (Verdeckung) und Z-10g-1 (Schnitt) · 4286 Entsch. · 4287 P3-17 · 4288 P3-5 · 4289 Entsch. · 4290 P3-11.
- **10h:** 4294 Entsch. · 4295 P3-19 (Farben: verschoben nach TP 29) · 4296 P3-19 · 4297 P3-19 · 4298 Plug-in · 4302–4309 Entsch. (schon erledigt) · 4313 P3-20 · 4314 P3-20 · 4315 P3-24 · 4316 P3-20 · 4317–4322 P3-21 · 4323 P3-20 · 4324 P3-18 · 4325 P3-22 · 4326 P3-20 · 4327 P3-23 · 4328 P3-18.

- [ ] **Step 1: Datei anlegen.**
  - Kopf wie `docs/superpowers/tp10-abschluss-paket2.md` Z. 1–18: Zweck, Spalten `Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status`, die fünf Status-Werte, „fertig = kein Status offen“, Lücken-Regel.
  - Tabelle nach der Zuordnung, eine Zeile je Quellzeile (82 Zeilen; 4240–4244 und 4302–4309 je Zeile einzeln). Quelle in der Form `offene-punkte.md:4221`. Kurztext in eigenen Worten, höchstens 12 Wörter.
  - Unter der Tabelle die drei `S-`Punkte mit Quelle `tp10-abschluss-design.md:75` usw. (3 Zeilen, Status „offen“).
  - `## Handtest Paket 3`: Kästchen aus Spec Z. 283–286 und je ein sichtbarer Punkt dieses Plans (Pol-Normale, Rückfall ohne Speicherpuffer nur per Testschalter, Teil-Hochladen, Streifen am Pol, Rückgängig bei offenem Fenster, ältere Zebra-Analyse bearbeiten, Menüsymbole, Netzkörper-Krümmung, Zugänglichkeit, Erneut versuchen, Isokurven-Vorgaben und Zähne, Isokurven am Querschnitt, Warnzeichen, Strichkosten-Messung). Je Punkt ein leerer Unterpunkt „Worauf achten:“; Task 15 füllt ihn.
- [ ] **Step 2: Vollständigkeit prüfen.**
  - `for n in $(seq 1 24); do rg -q "P3-$n\b" docs/superpowers/tp10-abschluss-paket3.md || echo "fehlt P3-$n"; done` gibt nichts aus.
  - Dasselbe für `S-10f-1 S-10f-2 S-10g-1 Z-10f-1 Z-10f-2 Z-10g-1`.
  - `rg -c "^\| offene-punkte" docs/superpowers/tp10-abschluss-paket3.md` ergibt 82.
- [ ] **Step 3: Commit** `TP 10 Paket 3 Task 1: Bestandsliste`.

### Task 2: Fusion-Belege recherchieren

**Files:**
- Create: `docs/superpowers/tp10-abschluss-paket3-fusion.md`
- Modify: `docs/superpowers/tp10-abschluss-paket3.md` (Status der Punkte ohne Code, „In Fusion nachsehen“)

**Interfaces:**
- Produces: eine Tabelle mit den Spalten `ID | Frage | Ergebnis | Quelle | Aussage in eigenen Worten | Folge`. Ergebnis ist genau `belegt: <Regel in einem Satz>` oder `nicht belegt`. Die Tasks 10, 11 und 12 lesen nur die Spalte Ergebnis ihrer ID.

| ID | Frage | Für |
|---|---|---|
| F1 | Hat die Zugänglichkeitsanalyse einen Werkzeugdurchmesser? | P3-16 (Task 11) |
| F2 | Lässt die Zugänglichkeit (und die Entformschräge) Skizzenlinien als Richtung zu? | P3-16 (Task 11) |
| F3 | Gibt es bei der Zugänglichkeit eine Winkeltoleranz, und welchen Wert hat sie ab Werk? | P3-16 (Task 11) |
| F4 | Lassen sich Ursprungsachsen im Fenster der Zugänglichkeit als Richtung wählen? | P3-16 (Task 11) |
| F5 | Verdecken nicht gewählte Körper bei der Zugänglichkeit? | P3-16 (Task 11) |
| F6 | Kappt eine sichtbare Querschnittanalyse die Zugänglichkeit? | Z-10g-1 (Task 11) |
| F7 | Welche Vorgaben haben Isokurven (Anzahl U/V, Kamm-Dichte, Kamm-Maßstab)? | P3-19 (Task 12) |
| F8 | Haben die Kammzähne beim Herauszoomen eine Mindestlänge in Pixeln? | P3-19 (Task 12) |
| F9 | Beachten Isokurven und Krümmungskamm die Schnittebene einer Querschnittanalyse? | P3-22 (Task 13) |
| F10 | In welcher Einheit zeigt die Minimalradius-Analyse Radien? | S-10f-2 (Task 10) |
| F11 | Welche Farben und welche Formel nutzt die Krümmungskarte (Gauß, Hauptkrümmungen)? | Z-10f-2 |
| F12 | Was zeigt die Minimalradius-Analyse an einer Kegelspitze? | S-10f-1 (Task 3) |

- [ ] **Step 1: Lesen.**
  - Zählt als Beleg: die Autodesk-Hilfe zu Fusion (help.autodesk.com: „Zebra Analysis“, „Curvature Map Analysis“, „Minimum Radius Analysis“, „Draft Analysis“, „Accessibility Analysis“, „Isocurve Analysis“, „Curvature Comb Analysis“), die Fusion-API-Doku und Artikel im Autodesk Knowledge Network.
  - Zählt nicht als Beleg: Foren, Videos, Blogs.
  - Werkzeug: WebSearch/WebFetch, ohne Anmeldung.
- [ ] **Step 2: Datei schreiben.** Je ID eine Zeile mit Link. Höchstens ein Zitat unter 15 Wörtern je Zeile, sonst eigene Worte. Nichts abschreiben, keine Bilder.
- [ ] **Step 3: Folgen ohne Code eintragen** (F11):
  - „belegt“ und gleich wie heute → Status „erledigt (bestätigt)“;
  - „nicht belegt“ → „bleibt eigene Festlegung“ und eine Zeile in „In Fusion nachsehen“;
  - „belegt“, aber anders als heute → Status bleibt „offen“, Controller fragen.
- [ ] **Step 4: Zeile „Festlegungen von 10e zum Gegenlesen“** (Streifenbild, „Hohe Qualität“, Spec Z. 286) in „In Fusion nachsehen“ aufnehmen.
- [ ] **Step 5: Commit** `TP 10 Paket 3 Task 2: Fusion-Belege`.

### Task 3: Entartungen im Kernel (Spindeltorus, Kegelspitze, Torus getrimmt)

**Files:**
- Modify: `crates/planora-kernel/src/curvature.rs` (`torus_min_radius` ~Z. 377, `cone_min_radius` ~Z. 404, `face_min_radius` ~Z. 331)
- Modify: `crates/planora-feature/src/isocurves.rs` (`iso_jet`, Torus-Arm ~Z. 326)
- Modify: `crates/planora-render/src/surface_eval.wgsl` (Torus-Auswertung) und `crates/planora-render/src/analysis.rs` (gleiche Prüfung, siehe „CPU und GPU gleich“)
- Test: `crates/planora-kernel/tests/min_radius.rs`, `crates/planora-kernel/tests/curvature.rs`, `crates/planora-feature/tests/isocurves.rs`

**Interfaces:**
- Produces: `pub fn spindle_torus(major: f64, minor: f64) -> bool` in `planora-kernel/src/curvature.rs` (wahr, wenn `minor.abs() >= major.abs()`); `MinRadius` meldet eine Spitze als scharf: neue Variante oder Feld, das `face_min_radius` für eine Kegelspitze liefert und das die App wie eine scharfe Kante zeigt (Name: `MinRadiusHit::Sharp`; Variante neben dem bestehenden Radius-Ergebnis). Der Umsetzer liest den heutigen Rückgabetyp von `face_min_radius` und fügt die Variante dort hinzu; die App-Aufrufer (`crates/planora-app/src/min_radius_cache.rs`, `min_radius_dialog.rs`) zeigen dafür den Text des Schlüssels `min-radius-sharp` (de „scharf“, en „sharp“).

- [ ] **Step 1: Failing Tests.**
  - `min_radius.rs::pointed_cone_reports_sharp` ersetzt `pointed_cone_reports_zero`: Kegel mit Spitze → Ergebnis ist `Sharp`, nicht `0.0`. Gilt nur bei F12 „nicht belegt“ oder „belegt: scharf/0 wird nicht gezeigt“; bei „belegt: 0 mm“ bleibt der alte Test, S-10f-1 wird „erledigt (bestätigt)“, Step 3b entfällt.
  - `min_radius.rs::spindle_torus_does_not_divide_by_zero`: Torus `major = 2`, `minor = 3`, getrimmt auf das äußere Band `v ∈ [-1, 1]`; Ergebnis endlich, gleich `minor` auf 1e-9.
  - `min_radius.rs::trimmed_torus_band_ignores_the_inner_equator`: Torus R 10, r 2, Fläche als Boolesches Ergebnis, das den Innenäquator wegschneidet (Quader `x > 5` von einem Volltorus abziehen, die Torusfläche mit `x > 5` nehmen; Begrenzung kommt aus den Kanten, nicht aus `patch`); Ergebnis = 2 auf 1e-9 und der Ort liegt auf der getrimmten Fläche (Abstand zum Rand der Fläche ≥ 0).
  - `curvature.rs::spindle_torus_curvature_is_finite_or_nan_never_inf`: 100 Punkte auf einem Spindeltorus; jede Krümmung ist endlich oder `NaN`, nie `±inf`.
  - `isocurves.rs::spindle_torus_iso_lines_have_finite_teeth` (feature): Isokurven-Kamm auf einem Spindeltorus-Band; alle Zahnlängen endlich.
  - `crates/planora-render/tests/analysis_gpu.rs::spindle_torus_self_intersection_is_invalid_not_inf`: Spindeltorus in Zebra und Krümmung; kein Pixel mit `inf`/`NaN`-Farbe, entartete Pixel wie die anderen entarteten Punkte behandelt.
- [ ] **Step 2: Laufen lassen, rot.**
- [ ] **Step 3a: Spindeltorus.** `spindle_torus` einführen; in `torus_min_radius`, in `Surface::curvature` (Torus-Arm) und in `iso_jet` den Nenner `major + minor·cos v` gegen 0 schützen: Liegt `|major + minor·cos v| <= DEGENERATE_SIN · (|major| + |minor|)`, ist der Punkt entartet (`Curvature::nan()` bzw. Kandidat überspringen).
- [ ] **Step 3b: Kegelspitze.** `cone_min_radius` gibt an der Spitze (Radius < `APEX_RATIO · max(|r|, 1)`) `Sharp` zurück; `face_min_radius` reicht es durch; der kleinste Radius über mehrere Flächen behandelt `Sharp` wie eine scharfe Kante (gewinnt nicht gegen echte Radien, wird aber gemeldet). Bestehende Aufrufer in der App anpassen.
- [ ] **Step 3c: Torus getrimmt.** In `torus_min_radius` die `v`-Kandidaten aus den echten Randkanten der Fläche bestimmen (die Kanten der Fläche abtasten, `v` je Punkt aus `Surface::uv_of`/Projektion; dazu 0 und π, wenn sie innerhalb liegen und der Punkt `(u, v)` laut Enthaltensein-Test auf der Fläche liegt). Kein Rückgriff auf `patch`, wenn Kanten da sind.
- [ ] **Step 4: Laufen lassen, grün.** Dazu alle Tests in `min_radius.rs`, `curvature.rs`, `crates/planora-app/tests/min_radius_*.rs`.
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-2, P3-13, S-10f-1), **Commit** `TP 10 Paket 3 Task 3: Entartungen im Kernel`.

### Task 4: Kleinster NURBS-Radius mit Schranke

**Files:**
- Modify: `crates/planora-kernel/src/curvature.rs` (NURBS-Arm von `face_min_radius` ~Z. 349, `NurbsSearch` ~Z. 458)
- Create: `crates/planora-kernel/src/curvature_bound.rs` (Schranken-Suche), `mod` in `lib.rs`
- Test: `crates/planora-kernel/tests/min_radius.rs`, Tempotest `crates/planora-kernel/tests/min_radius_timing.rs`

**Interfaces:**
- Produces: `pub(crate) fn nurbs_max_curvature_bounded(face: &FaceGeom, rel: f64, cancel: Option<&AtomicBool>) -> Option<BoundedMax>` mit `pub struct BoundedMax { pub value: f64, pub upper: f64, pub at: (f64, f64) }`; Invariante `value <= true_max <= upper` und `upper <= value · (1 + rel)` beim Ende. `rel = 0.01`. `face_min_radius` meldet `1 / value`; der wahre kleinste Radius liegt dann in `[1/upper, 1/value]`, also höchstens 1 % daneben.
- Verfahren (dem Umsetzer überlassen, Spec Z. 309): Zerlegung des Parameterrechtecks (auf das Hüllrechteck der getrimmten Fläche) in Teilrechtecke mit Branch-and-Bound; obere Schranke je Teilrechteck aus Intervallauswertung der ersten und zweiten Ableitungen (zum Beispiel über Bézier-Zerlegung und Konvexe-Hülle-Eigenschaft der Ableitungsflächen) und der Formel für `max(|k1|, |k2|)`; Teilrechtecke außerhalb der getrimmten Fläche fallen weg (Enthaltensein über die vorhandene Trimmprüfung, die `trimmed_nurbs_ignores_curvature_outside_the_face` nutzt). Startwert aus der heutigen Rastersuche.
- Konstanten: `BOUND_REL = 0.01`, Höchstzahl Teilrechtecke `BOUND_MAX_CELLS = 1 << 16`; wird sie erreicht, meldet die Suche den besten Wert und protokolliert einmal `min radius bound not reached` (englisch); `upper` bleibt dann die echte Schranke.

- [ ] **Step 1: Failing Tests** in `min_radius.rs`:
  - `narrow_curvature_peak_between_grid_points_is_found_within_one_percent`: NURBS-Fläche (Grad 3×3, 8×8 Steuerpunkte), deren schärfste Stelle schmaler als ein Rasterfeld 1/64 ist und zwischen zwei Rasterpunkten liegt. Sollwert aus einer feinen Referenzabtastung 4096×4096 im Test. Behauptung: `(reported - truth) / truth <= 0.01` und `reported >= truth * 0.99`.
  - `bound_brackets_the_true_radius`: dieselbe Fläche über `nurbs_max_curvature_bounded`; `value <= truth_k <= upper` und `upper <= value * 1.01`.
  - `weighted_nurbs_sphere_bound_is_tight`: rationale NURBS-Kugel R 5; Radius 5 auf 1 %.
  - `cancel_returns_cancelled` bleibt grün (Abbruch auch innerhalb der Schrankensuche, Prüfung je Teilrechteck).
- [ ] **Step 2: rot.**
- [ ] **Step 3: Implementieren** wie oben.
- [ ] **Step 4: grün**, dazu alle `min_radius.rs`- und `curvature.rs`-Tests.
- [ ] **Step 5: Tempotest** `min_radius_timing.rs::bounded_search_on_filleted_nurbs_body` (ignored): Körper aus 200 NURBS-Flächen (eine verrundete Freiform-Platte aus den vorhandenen Test-Helfern); Median eintragen in den Bericht. Kein festes Ziel; liegt der Median über 2 s, im Bericht nennen.
- [ ] **Step 6: Standardprüfung, Bestandsliste** (P3-12), **Commit** `TP 10 Paket 3 Task 4: Kleinster NURBS-Radius mit Schranke`.

### Task 5: Grenzwert-Normale an Polen und Rückfall ohne Speicherpuffer

**Files:**
- Modify: `crates/planora-kernel/src/curvature.rs` (`nurbs_curvature` ~Z. 190, `Surface::curvature` Kegelarm ~Z. 221)
- Modify: `crates/planora-render/src/surface_eval.wgsl` (`face_normal_raw`/`face_normal` ~Z. 417–444, `face_curvature` ~Z. 556), `crates/planora-render/src/analysis.rs` (Konstanten Z. 27–49, `SURFACE_STUB_WGSL` Z. 57, `gpu_face` Z. 577), `crates/planora-render/src/surface_stub.wgsl`, `crates/planora-render/src/gpu.rs` (`GpuScene::new` Z. 524, `exact_from` Z. 475)
- Test: `crates/planora-kernel/tests/curvature.rs`, `crates/planora-render/tests/analysis_gpu.rs`, `crates/planora-render/tests/analysis_scene.rs`

**Interfaces:**
- Produces (Kernel): `pub fn limit_normal(surface: &Surface, u: f64, v: f64) -> Option<DVec3>` und `pub fn limit_curvature(surface: &Surface, u: f64, v: f64) -> Curvature` in `curvature.rs`: An einem entarteten Punkt (Bedingungen wie heute: `DEGENERATE_SIN`, `POLE_TANGENT_RATIO`, `APEX_RATIO`) wird der Grenzwert aus der Nachbarschaft auf der Fläche bestimmt (Auswertung in einem Ring kleiner Parameterabstände um den Punkt, Mittel der Normalen bzw. Krümmungen mit Ausreißerprüfung; Verfahren dem Umsetzer überlassen). Liefert die Nachbarschaft keinen eindeutigen Wert (Kegelspitze: Normalen laufen auseinander), bleibt `None` bzw. `Curvature::nan()`.
- Produces (Render): Der Shader nutzt an entarteten Punkten dieselbe Grenzwert-Regel (Auswertung bei verschobenem `(u, v)` zur Flächenmitte hin); die Netznormale bleibt nur Rückfall, wenn auch das scheitert.
- Produces (Rückfall ohne Speicherpuffer, P3-3): `pub struct VertexEval { pub normal: [f32; 3], pub k1: f32, pub k2: f32 }`, CPU-seitig je Netzecke exakt ausgewertet (über `limit_normal`/`Surface::curvature`, an Polen `limit_curvature`), hochgeladen als `Rgba32Float`-Textur (Breite 4096, Ecke `i` bei `(i % 4096, i / 4096)`); `surface_stub.wgsl` liest sie im Fragment-Shader per `textureLoad` mit der interpolierten Eckennummer (flat interpolierter Index plus baryzentrische Gewichte aus drei Lesungen), und die Krümmung färbt mit derselben Palette wie der exakte Weg statt `CURVATURE_GREY`.
- Name des Rückfall-Schalters bleibt `exact: bool` in `GpuScene::new`.

- [ ] **Step 1: Failing Tests.**
  - Kernel `curvature.rs::nurbs_sphere_pole_has_limit_normal_and_curvature`: rationale NURBS-Kugel R 5, Pol bei `v = 0`; `limit_normal` = Achsenrichtung auf 1e-6; `limit_curvature` gibt `k1 = k2 = 1/5` auf 1e-4.
  - Kernel `curvature.rs::cone_apex_has_no_limit_normal`: Kegelspitze → `limit_normal == None`.
  - Render `analysis_gpu.rs::pole_pixels_use_limit_normal_not_mesh`: NURBS-Kugel, Pixel in einem Umkreis 2 px um den projizierten Pol; Normale aus dem Shader auf 1e-3 gleich der Achse (heute Netznormale, Abweichung messbar größer).
  - Render `analysis_gpu.rs::pole_curvature_is_coloured_not_grey`: dieselbe Kugel in der Krümmungskarte; kein Pixel im Pol-Umkreis ist `CURVATURE_GREY`.
  - Render `analysis_gpu.rs::forced_fallback_colours_curvature_from_vertex_texture`: `GpuScene::new(device, format, false)`, Zylinder R 5; Krümmungspixel nicht grau, Farbe gleich der des exakten Wegs für `k = 0.2` innerhalb einer Paletten-Stufe.
  - Render `analysis_gpu.rs::forced_fallback_zebra_matches_exact_within_tolerance`: Zebra auf einem Torus, beide Wege; mittlere Abweichung der Streifenkoordinate < 0,02 Streifenbreiten (heute mit Netznormale größer; Wert im Test als Konstante mit Kommentar).
  - `analysis_shader.rs::stub_has_no_storage_buffers` bleibt grün (Rückfall nutzt nur Texturen und Uniforms).
- [ ] **Step 2: rot.**
- [ ] **Step 3: Kernel** `limit_normal`, `limit_curvature`; `nurbs_curvature` nutzt am Pol `limit_curvature`.
- [ ] **Step 4: Shader** Grenzwert-Regel; Zähler `pole_faces` bleibt, aber Polflächen sind nicht mehr grau.
- [ ] **Step 5: Rückfall-Textur** (`VertexEval`, Upload beim Bau der Analyse-Szene, nur wenn `exact == false`; sonst kein Speicher dafür).
- [ ] **Step 6: grün**, dazu alle `analysis_*.rs`, `zebra_*.rs`, `curvature_*.rs` in `planora-render/tests`.
- [ ] **Step 7: Standardprüfung, Bestandsliste** (P3-1, P3-3), **Commit** `TP 10 Paket 3 Task 5: Grenzwert-Normale und Rückfall-Textur`.

### Task 6: NURBS-Grenzen, Plätze und zu große Analysen

**Files:**
- Modify: `crates/planora-render/src/analysis.rs` (`MAX_GPU_DEGREE` Z. 27, `AnalysisLimits::default` Z. 470–492, `nurbs_face` Z. 613–634), `crates/planora-render/src/surface_eval.wgsl` (Gradkonstante, Arrays der de-Boor-Auswertung), `crates/planora-render/src/gpu.rs` (`upload_analysis` Z. 1114–1155, `analysis_fits` Z. 1558, `TOO_LARGE_WARNING` Z. 1573, `report_too_large` Z. 1579)
- Modify: `crates/planora-app/src/zebra.rs` (`slots_of` Z. 243, Protokoll Z. 465–494), die Fenster `zebra_dialog.rs`, `curvature_map_dialog.rs`, `min_radius_dialog.rs`, `draft_dialog.rs`, `access_dialog.rs` (Hinweiszeile)
- Test: `crates/planora-render/tests/analysis_scene.rs`, `crates/planora-render/src/gpu.rs` (Unit-Tests), `crates/planora-app/tests/curvature_view.rs`, `crates/planora-app/tests/zebra_view.rs`

**Interfaces:**
- Produces: `MAX_GPU_DEGREE = 10`; `max_face_controls = 131_072`, `max_total_controls = 8_388_608`, `max_total_knots = 2_097_152` — aber nur, wenn `analysis_fits` sie für das Gerät erlaubt; sonst die heutigen Werte (`AnalysisLimits::for_device(limits: &wgpu::Limits) -> AnalysisLimits`).
- Produces: `pub struct UploadReport { pub uploaded: Vec<usize>, pub too_large: Vec<usize>, pub over_limit_faces: Vec<(usize, Id<Face>)> }` als Rückgabe von `upload_analysis` (statt `Option`); passende Körper werden hochgeladen (in der Reihenfolge der Körper, bis der Puffer voll ist), die übrigen bleiben normal schattiert.
- Produces (App): eine Zeile im Fenster der betroffenen Analyse: Schlüssel `analysis-too-large` (`{ $n } Körper zu groß für die Grafikkarte` / `{ $n } bodies too large for the graphics card`) und `analysis-face-over-limit` (`{ $n } Flächen über der Grafikgrenze` / `{ $n } faces over the graphics limit`). Das Protokoll bleibt einmal je `geometry_version`.
- P3-5: Heute zählen ausgeblendete Analysen schon nicht (`slots_of` über `visible_assignment`). Der Task belegt das mit einem Test und stellt den Text um: „32 je sichtbarer Analyse“ heißt höchstens 32 sichtbare Analysen-Besitzer; der Test belegt, dass 40 Analysen mit 8 ausgeblendeten keine fallen lassen.

- [ ] **Step 1: Failing Tests.**
  - `analysis_scene.rs::degree_ten_nurbs_is_exact`: Fläche Grad 10×3; Zeile ist exakt (nicht `FACE_MESH`), Normale im Shader-Test auf 1e-4 gleich der CPU-Normale.
  - `analysis_scene.rs::degree_eleven_falls_back_with_face_message`: Grad 11 → `over_limit_faces` enthält die Fläche.
  - `gpu.rs` Unit `limits_double_only_when_the_device_allows`: `for_device` mit kleinen Limits ergibt die alten Werte, mit großen die doppelten.
  - `zebra_view.rs::oversized_analysis_uploads_what_fits_and_names_the_rest`: drei Körper, künstlich kleines Puffer-Limit (über `AnalysisLimits` im Test), zwei passen; zwei Körper gefärbt, einer nicht; Fenster zeigt `analysis-too-large` mit `n = 1`; nach zehn Bildern genau eine Protokollmeldung.
  - `curvature_view.rs::hidden_analyses_take_no_slot`: 40 Analysen, 8 ausgeblendet; keine fällt weg, kein Protokoll `dropped`.
- [ ] **Step 2: rot.**
- [ ] **Step 3: Implementieren.** Grad 10 im Shader: feste Arrays auf `MAX_GPU_DEGREE + 1`; prüfen, dass die Shader-Übersetzung unter D3D12 (FXC) weiter durchgeht (der GPU-Test lädt die Pipeline).
- [ ] **Step 4: grün**, dazu alle `analysis_*`, `zebra_*`, `curvature_*`, `draft_*`, `access_*` Tests in render und app.
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-4, P3-5, P3-6), **Commit** `TP 10 Paket 3 Task 6: NURBS-Grenzen und Teil-Hochladen`.

### Task 7: Zebra (Newton-Doku, Streifen am Pol, Vorschau beim Bearbeiten)

**Files:**
- Modify: `crates/planora-render/src/stripes.wgsl` (`stripe_coordinate` Z. 24–31)
- Modify: `docs/superpowers/specs/2026-12-07-zebra-design.md` (Z. 75, Z. 130)
- Modify: `crates/planora-app/src/zebra.rs` (`assignment` Z. 173–209, `preview_rank` Z. 209, `rank` Z. 214)
- Test: `crates/planora-render/tests/zebra_stripes.rs` (Z. 216–240), `crates/planora-app/tests/zebra_dialog.rs`

**Interfaces:**
- P3-7: kein Code. In der 10e-Spec „einen Newton-Schritt“ (Z. 75) und „Ein Newton-Schritt je Pixel“ (Z. 130) auf zwei Schritte berichtigen, mit einem Satz Begründung (ein Schritt ließ 5,7e-4 Parameterfehler, zwei etwa 1e-6). Kommentar in `analysis.rs:45–48` bleibt.
- P3-8: `stripe_coordinate` rechnet für `|y| > 0.9` mit einer zweiten Bezugsachse (Welt-X als Hochachse für den Azimut-Anteil, dann zurückgedreht), sodass `atan2` nie nahe `(0, 0)` ausgewertet wird. Der Übergang ist stetig (beide Formeln liefern im Überlappungsband `0.9 < |y| < 0.95` denselben Wert bis auf `1e-4` Streifen).
- P3-10: Beim Bearbeiten einer älteren Analyse gewinnt die Vorschau auf allen Körpern ihrer Auswahl: `preview_rank(editing)` gibt immer `u64::MAX` zurück, solange ein Fenster offen ist. Nach dem Schließen gilt die heutige Rangfolge (größte Kennung).

- [ ] **Step 1: Failing Tests.**
  - `zebra_stripes.rs`: Die Übersprung-Bedingung `if y.abs() > 0.95` (Z. 234) entfernen; der Test `vertical_ignores_elevation_and_horizontal_ignores_azimuth` muss mit `y` bis `0.9999` grün sein; neuer Test `stripes_are_continuous_across_the_second_axis_band`: 1000 Richtungen mit `0.85 < |y| < 0.99`; Sprung der Streifenkoordinate zwischen Nachbarn (Winkelabstand 1e-3) unter 1e-2.
  - `zebra_dialog.rs::editing_an_older_analysis_previews_over_a_newer_one`: Analyse 1 und 2 auf demselben Körper, 1 bearbeiten, Werte ändern; der Körper zeigt die Vorschau (Owner Preview), nicht Analyse 2. Nach Abbrechen wieder Analyse 2.
- [ ] **Step 2: rot.**
- [ ] **Step 3: Implementieren** (Shader und `preview_rank`); Spec 10e berichtigen.
- [ ] **Step 4: grün**, dazu `zebra_*.rs` in render und app.
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-7, P3-8, P3-10), **Commit** `TP 10 Paket 3 Task 7: Zebra am Pol und beim Bearbeiten`.

### Task 8: Rückgängig bei offenem Analyse-Fenster

**Files:**
- Modify: `crates/planora-app/src/zebra_dialog.rs` (`show_in_ws` Z. 392–403), ebenso `curvature_map_dialog.rs`, `min_radius_dialog.rs`, `draft_dialog.rs`, `access_dialog.rs`, `iso_dialog.rs`, `comb_dialog.rs`
- Test: `crates/planora-app/tests/zebra_dialog.rs`, `iso_dialog.rs`, Create `crates/planora-app/tests/analysis_undo.rs`

**Interfaces:**
- Heute: Strg+Z läuft bei offenem Analyse-Fenster schon (Fenster nicht in `dialog_open()`), das Fenster bleibt offen; nur wenn die bearbeitete Analyse verschwindet, schließt `show_in_ws` mit `zebra-gone`.
- Neu: Verschwindet die bearbeitete Analyse, bleibt das Fenster offen, die Eingaben bleiben, `editing` wird `None` (OK legt eine neue Analyse an), und eine Hinweiszeile zeigt `analysis-gone-recreate` (de „Die Analyse wurde rückgängig gemacht. OK legt sie neu an.“, en „The analysis was undone. OK creates it again.“). Die alten Schlüssel `*-gone` entfallen, wenn sie sonst nirgends genutzt werden.
- Die Vorschau folgt dem Modell: Sie wird aus den Eingaben gegen den neuen Dokumentstand neu bestimmt; Körper, die es nicht mehr gibt, fallen aus der Auswahl (Hinweis wie heute beim Löschen eines Körpers).
- Wiederholen (Strg+Y) bei offenem Fenster: Kommt die Analyse zurück, bleibt `editing == None` (keine stille Umschaltung).

- [ ] **Step 1: Failing Tests** in `analysis_undo.rs`, je Fenster eine Zeile über einen gemeinsamen Helfer (sieben Fenster):
  - `undo_removing_the_edited_analysis_keeps_window_and_inputs` (für alle sieben): Analyse anlegen, öffnen zum Bearbeiten, eine Eingabe ändern, Strg+Z über `undo_keys` (nicht `tab.undo()` direkt); Fenster offen, Eingabe gleich, `editing == None`, Hinweis sichtbar; OK → genau eine Analyse im Dokument, mit der geänderten Eingabe; ein Rückgängig-Schritt.
  - `undo_with_new_analysis_window_keeps_inputs_and_preview_follows`: neues Zebra-Fenster offen, Körper gewählt; Strg+Z nimmt eine vorherige Extrusion zurück; Fenster offen, Vorschau zeigt den neuen Körperstand (Körperversion in der Vorschau gleich der des Dokuments).
  - Die alten Tests `edited_analysis_gone_closes_the_window_with_a_message` (zebra_dialog.rs Z. 692) und `edited_analysis_gone_closes_with_message` (iso_dialog.rs Z. 908) werden auf das neue Verhalten umgestellt (Name `edited_analysis_gone_keeps_the_window`).
- [ ] **Step 2: rot.**
- [ ] **Step 3: Implementieren** in allen sieben Fenstern; gemeinsamen Teil als Funktion in `crates/planora-app/src/inspect_windows.rs` (`pub fn edited_gone(editing: &mut Option<u32>, message: &mut Option<String>)`).
- [ ] **Step 4: grün**, dazu alle `*_dialog.rs`-Tests und `undo_keys.rs`.
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-9), **Commit** `TP 10 Paket 3 Task 8: Rückgängig bei offenem Analyse-Fenster`.

### Task 9: Eigene Menüsymbole

**Files:**
- Modify: `crates/planora-app/src/icons.rs` (`IconSource` Z. 1831, `HandIcon`, `paint_hand_icon` Z. 1197), `crates/planora-app/src/app.rs` (Menü „Prüfen“ Z. 2880–3050)
- Test: `crates/planora-app/tests/icons.rs`

**Interfaces:**
- Neue Varianten `HandIcon::Zebra`, `CurvatureMap`, `MinRadius`, `Draft`, `Accessibility`, `Isocurves`, `CurvatureComb`; `paint_hand_icon` ruft für sie die vorhandenen `paint_row_glyph(p, rect, dark)` der Fenstermodule (`zebra_dialog.rs:238`, `curvature_map_dialog.rs:345`, `min_radius_dialog.rs:275`, `draft_dialog.rs:325`, `access_dialog.rs:200`, `iso_dialog.rs:488`, `comb_dialog.rs:262`). Menü und Feature-Baum zeigen damit dasselbe Bild.
- Interferenz bleibt außerhalb von P3-11 (die Spec nennt es nicht); ihr Ersatzsymbol bleibt.

- [ ] **Step 1: Failing Test** `icons.rs::inspect_menu_entries_have_their_own_icons`: Die sieben Menüeinträge liefern je eine andere `IconSource`, keine ist `Icon::Distance`; dazu `inspect_menu_icon_matches_browser_row` je Analyse (Menü-Variante zeichnet dieselben Pixel wie die Zeile im Ordner „Analyse“, über einen Offscreen-Painter-Vergleich wie in `center_of_mass_has_its_own_icon`, tests/icons.rs:507).
- [ ] **Step 2: rot. Step 3: Implementieren. Step 4: grün** (alle `icons.rs`).
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-11), **Commit** `TP 10 Paket 3 Task 9: Menüsymbole der Flächenanalysen`.

### Task 10: Krümmung (Netzkörper, scharfe Kanten, Einheit, Erneut versuchen)

**Files:**
- Create: `crates/planora-kernel/src/mesh_curvature.rs` (diskrete Krümmung), `mod` in `lib.rs`
- Modify: `crates/planora-app/src/zebra.rs` (`analysis_bodies` Z. 317–327), `crates/planora-render/src/analysis.rs` (Netzzeilen), `crates/planora-app/src/min_radius_cache.rs`, `crates/planora-app/src/min_radius_dialog.rs`
- Test: Create `crates/planora-kernel/tests/mesh_curvature.rs`; `crates/planora-app/tests/curvature_view.rs`, `min_radius_dialog.rs`, `min_radius_view.rs`

**Interfaces:**
- Produces: `pub fn vertex_curvatures(positions: &[DVec3], triangles: &[[u32; 3]]) -> Vec<Curvature>` (je Ecke `k1`, `k2` aus diskreten Operatoren: mittlere Krümmung über den Kotangens-Laplace, Gauß-Krümmung über den Winkeldefekt, beide auf die gemischte Voronoi-Fläche bezogen; Randecken `Curvature::nan()`). Die Krümmungskarte färbt Netzkörper damit je Ecke (über die Eckentextur aus Task 5 bzw. ein Eckenattribut auf dem exakten Weg); Ränder bleiben grau.
- P3-15: Die scharfen Kanten laufen schon im Hintergrund (`sharp_edges.rs` Z. 174). Der Task prüft das mit dem vorhandenen Test `sharp_edge_jobs_do_not_pile_up` und ergänzt nichts außer Status „erledigt (bestätigt im Code, Task 10)“.
- S-10f-2: nach F10. „belegt: Dokumenteinheit“ oder „nicht belegt“ → bleibt; „belegt: immer mm“ → Radien in mm (Format der Anzeige, keine Datei).
- Z-10f-1: Ein gescheiterter Minimalradius-Auftrag zeigt im Fenster und in der Zeile einen Knopf „Erneut versuchen“ (Schlüssel `analysis-retry`, de „Erneut versuchen“, en „Try again“), der den Auftrag neu startet; derselbe Schlüssel dient Task 11.

- [ ] **Step 1: Failing Tests.**
  - `mesh_curvature.rs::sphere_mesh_vertex_curvature_is_inverse_radius`: Ikosaeder-Kugel R 5, 4 Unterteilungen; Median `k1`, `k2` = 0,2 auf 2 %.
  - `mesh_curvature.rs::flat_grid_has_zero_curvature` und `boundary_vertices_are_nan`.
  - `curvature_view.rs::mesh_body_gets_discrete_curvature_colours` ersetzt `mesh_body_stays_in_the_analysis`: Netzkugel in der Krümmungskarte; Eckenwerte gesetzt, keine grau gezeichneten Innenecken.
  - `min_radius_dialog.rs::failed_job_offers_retry_and_retry_starts_a_job`: Auftrag scheitern lassen (Test-Schalter wie in `failing_face_is_skipped_and_logged`), Knopf sichtbar, Klick startet genau einen neuen Auftrag.
- [ ] **Step 2: rot. Step 3: Implementieren. Step 4: grün** (dazu `min_radius_view.rs`, `curvature_*.rs`).
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-14, P3-15, S-10f-2, Z-10f-1), **Commit** `TP 10 Paket 3 Task 10: Krümmung für Netzkörper und Erneut versuchen`.

### Task 11: Zugänglichkeit, Tiefenkarten und Neuversuch

**Files:**
- Modify: `crates/planora-app/src/access_dialog.rs` (`AccessForm` Z. 30, `show` Z. 151–198), `crates/planora-app/src/access_layers.rs` (`allocate_layers` Z. 22, `occluders` Z. 90), `crates/planora-feature/src/analyses.rs` (`AccessibilityDef` Z. 464), `crates/planora-feature/src/pull_direction.rs` (`DirectionRef` Z. 16)
- Modify: `crates/planora-render/src/access_map.rs` (`MAX_ACCESS_LAYERS` Z. 12, `access_fallback_sizes` Z. 170, `create_access_texture_checked` Z. 184), `crates/planora-render/src/gpu.rs` (Z. 125, `access_attempt` Z. 175, `ACCESS_RETRY_AFTER` Z. 152, Z. 1013–1043)
- Modify (nur bei neuen Feldern): `crates/planora-project/src/format.rs`, `convert.rs` (Format 35)
- Test: `crates/planora-app/tests/access_dialog.rs`, `access_layers.rs`; `crates/planora-render/tests/access_gpu.rs`; `crates/planora-render/src/gpu.rs` (Unit)

**Interfaces:**
- P3-16, je nach Task 2:
  - F1 belegt → Feld „Werkzeugdurchmesser“ (`tool_diameter_mm: Option<f64>`, Fläche zählt als zugänglich, wenn eine Kugel dieses Durchmessers sie aus der Richtung erreicht; Verfahren dem Umsetzer überlassen, Tiefenkarte mit Erosion um den Werkzeugradius ist eine Möglichkeit). Nicht belegt → kein Feld.
  - F2 belegt → `DirectionRef::SketchLine { sketch, curve }` (gerade Skizzenlinie) in `pull_direction.rs`, wählbar per Klick wie Kanten. Nicht belegt → nichts.
  - F3 belegt mit Wert → Toleranz als Feld (`tolerance_deg`) mit diesem Vorgabewert; „nicht belegt“ → ±3° bleibt fest.
  - F4 belegt → im Fenster eine Auswahl „Ursprungsachse X/Y/Z“ neben dem Richtungsfeld (setzt `DirectionRef::Axis`). Nicht belegt → bleibt nur der Klick im Ordner.
  - F5: Die Spec fordert die Verdeckung durch nicht gewählte Körper (Z. 255). „Belegt: verdecken“ oder „nicht belegt“ → `occluders` nimmt alle sichtbaren Körper (gewählt oder nicht), ausgeblendete nicht. „Belegt: verdecken nicht“ → bleibt.
  - F6 (Z-10g-1) belegt „kappt“ → die Tiefenkarte zeichnet nur die sichtbare Seite des Querschnitts (dieselbe Schnittebene wie `section_analysis::section_draw`). Sonst bleibt.
- Neue Felder (F1/F2/F3) → Format 35: in `format.rs` optionale Felder `werkzeugdurchmesserMm`, `toleranzGrad` und die neue Richtung; fehlen sie, gelten die heutigen Werte; ohne neue Werte wird weiter Format 34 geschrieben.
- P3-17: `MAX_ACCESS_LAYERS = 8`; Ebenen wachsen bis 8, wenn `create_access_texture_checked` sie anlegen kann; sonst die heutige Grenze und die Rückfallgrößen 4096 → 2048 → 1024. Zeichnen ohne Speicherpuffer: `access.wgsl` braucht schon keinen; im Rückfall (Task 5) wird die Fläche mit der Normalen aus der Eckentextur bewertet statt der Netznormale.
- P3-18: Bei zu wenig Grafikspeicher wird im selben Bild freigegeben (`AccessStep::Release` vor dem neuen Versuch, nicht im nächsten Bild); scheitert auch der eine automatische Neuversuch nach `ACCESS_RETRY_AFTER`, zeigt die Analyse-Zeile und das Fenster den Knopf `analysis-retry` (Task 10); ein Klick versucht genau einmal neu. Das Neuzeichnen alle 5 s nach dem zweiten Fehlschlag entfällt.

- [ ] **Step 1: Failing Tests** (nur die, deren Zweig gilt; die übrigen entfallen mit Vermerk in der Bestandsliste):
  - `access_layers.rs::unselected_visible_bodies_occlude` (F5-Zweig „verdecken“): Körper A gewählt, Körper B nicht gewählt, verdeckt A von oben; A an der verdeckten Stelle nicht zugänglich. `hidden_unselected_body_does_not_occlude`.
  - `access_layers.rs::eight_single_layers_fit_when_memory_allows` und `ninth_is_grey`.
  - `gpu.rs` Unit `oom_releases_in_the_same_frame`: nach einem Fehler ist die alte Textur noch im selben `prepare` freigegeben (Zähler im Test).
  - `gpu.rs` Unit `second_failure_shows_retry_and_stops_repainting`: zweiter Fehlschlag → `AccessFailure::NeedsRetry`, kein `request_repaint_after` mehr.
  - `access_dialog.rs::retry_button_tries_exactly_once`.
  - F1/F2/F3/F4/F6 je ein Test mit dem Namen `<feld>_…` nach demselben Muster, wenn belegt.
- [ ] **Step 2: rot. Step 3: Implementieren. Step 4: grün** (alle `access_*`, `draft_*` in app und render; `planora-project` Tests, falls Format 35).
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-16, P3-17, P3-18, Z-10g-1), **Commit** `TP 10 Paket 3 Task 11: Zugänglichkeit, Tiefenkarten und Neuversuch`.

### Task 12: Isokurven (Vorgaben, Zähne, Tempo, Kleinpunkte)

**Files:**
- Modify: `crates/planora-feature/src/isocurves.rs` (`clip` Z. 80, `line_range` Z. 87, `face_isocurves` Z. 101, `sag_of` Z. 154, `sample_span` Z. 181–263), `crates/planora-feature/src/edge_comb.rs` (`comb_piece` Z. 23, `curve_comb_piece` Z. 75), `crates/planora-sketch/src/comb.rs` (`comb_drawing` Z. 127, `COMB_MIN_PX` Z. 21, `is_flat`/`STRAIGHT_TURN` Z. 71)
- Modify: `crates/planora-app/src/isocurve_cache.rs` (`IsoCache::start` Z. 155, `poll` Z. 148, `update` Z. 247–257), `crates/planora-app/src/shape_view.rs` (`sync` Z. 203, `strokes` Z. 314)
- Modify: `crates/planora-project/src/convert.rs` (Doppelprüfung Z. 4268–4296)
- Test: `crates/planora-feature/tests/isocurves.rs`, `shape_comb.rs`; `crates/planora-app/tests/isocurve_cache.rs`, `iso_dialog.rs`; `crates/planora-project/tests/format_34.rs` (oder die Datei, die Format 34 lädt)

**Interfaces:**
- P3-19: Vorgaben nach F7 (belegt → diese Werte in `ISO_COUNT_DEFAULT` bzw. `CombSettings::default`; nicht belegt → 5 / 20 / 1 bleiben). Beschneiden: Der Task schreibt in `docs/funktionen.md` die Begründung, warum der Skizzen-Weg (Enthaltensein über die Fensterumrisse) dem Abtastrezept der 10h-Spec gleichwertig ist, und belegt es mit dem Test `clip_matches_the_sampling_recipe` (1000 zufällige Linien auf einer getrimmten Fläche: beide Wege geben dieselben Teilstücke auf 1e-6). Gibt der Test Abweichungen, wird auf das Abtastrezept umgestellt. Mindestlänge der Zähne nach F8: belegt → `comb_drawing(&refs, scale, min_len_mm)` mit `min_len_mm = COMB_MIN_PX / px_per_mm`, wie im Skizzenkamm; nicht belegt → ohne Mindestlänge, „bleibt eigene Festlegung“.
- P3-20:
  - `face_isocurves` bekommt die Fensterumrisse von außen: `pub struct FaceOutline` (Ergebnis von `face_polys` + `aligned_polys`) und ein Zwischenspeicher je `(Id<Face>, bodies_revision)` in `IsoCache` (`outlines: HashMap<(BodyKey, Id<Face>), Arc<FaceOutline>>`, verworfen mit dem Körperstand).
  - `poll` zählt die Generation je Analyse (`generation: HashMap<u32, u64>`), `ShapeKey::is_for` nimmt nur die eigene; ein fertiger Job baut nur seine Darstellung neu.
  - `IsoCache::start` übergibt `Arc<Solid>` aus dem Dokument statt `Solid::clone`. Gibt es den `Arc` im Dokument noch nicht, wird er dort eingeführt (Feld des Körpers als `Arc<Solid>`); passt das nicht ohne große Änderung, anhalten und Controller fragen.
  - Abbruch je Fläche: das Ergebnis kommt je Fläche (Teilergebnisse bleiben im Cache), der Abbruch wird vor jeder Fläche und in `sample_span` geprüft.
  - `entries.retain` verwirft zusätzlich Einträge, deren `IsoParams` keine sichtbare Analyse mehr braucht.
- P3-21:
  - `clip` gibt `Option<(f64, f64)>`; leerer Schnitt → `None` → keine Linie.
  - `sample_span(…, cancel: Option<&AtomicBool>)` prüft den Abbruch je Verfeinerungsschritt und gibt `IsoError::Cancelled`.
  - Pfeilhöhen-Test prüft die Punkte bei 1/4, 1/2 und 3/4 der Sehne.
  - Kamm: Krümmung unter `FLAT_KAPPA_REL = 1e-6 / L` (L = Länge des Stücks) zählt als 0; eine gerade NURBS-Kante hat keine Zähne.
  - Bogenlänge der Isokurve mit Gauß-Legendre (5 Punkte je Teilstück der Polylinie, über `|S_t|`), wie `curve_comb_piece`.
  - `convert.rs`: Kennungen verworfener Analysen zählen in der Doppelprüfung (zwei Einträge mit derselben Kennung, einer davon ungültig → Warnung über die doppelte Kennung bleibt bestehen); die Prüfung läuft auch, wenn alle Listen nach dem Verwerfen leer sind.

- [ ] **Step 1: Failing Tests.**
  - feature `isocurves.rs::empty_clip_gives_no_line`, `sample_span_honours_cancel`, `sag_checks_quarter_points` (Fläche, bei der die Mitte trifft, das Viertel nicht), `iso_arc_length_matches_gauss_reference` (Kreis R 10 als NURBS-Fläche: Länge `2π·10` auf 1e-9), `clip_matches_the_sampling_recipe`.
  - feature `shape_comb.rs::straight_nurbs_edge_has_no_teeth`: gerade NURBS-Kante Grad 3 mit Rauschen 1e-12 in den Steuerpunkten; null Zähne.
  - app `isocurve_cache.rs::finished_job_rebuilds_only_its_own_view`, `start_shares_the_solid`, `rapid_count_changes_keep_one_job_and_drop_stale_params` (Wert 5× in einem Bild ändern bei 1000 Flächen: höchstens ein laufender Job, alte `IsoParams` nach dem Ende nicht mehr im Cache), `cancel_keeps_finished_faces`, `outlines_are_cached_per_revision`.
  - app `iso_dialog.rs::comb_teeth_keep_a_minimum_pixel_length` (nur F8 belegt).
  - project `discarded_analysis_ids_still_count_as_duplicates`.
- [ ] **Step 2: rot. Step 3: Implementieren. Step 4: grün** (alle Isokurven-, Kamm-, `shape_*`-Tests in feature, sketch, app; Projekt-Format-Tests).
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-19, P3-20, P3-21), **Commit** `TP 10 Paket 3 Task 12: Isokurven Vorgaben, Tempo und Kleinpunkte`.

### Task 13: Isokurven am Querschnitt und Warnzeichen

**Files:**
- Modify: `crates/planora-app/src/shape_view.rs` (`strokes` Z. 314, `has_warning` Z. 274), `crates/planora-app/src/shape_targets.rs` (`visible_iso` Z. 159, `visible_comb` Z. 176), `crates/planora-app/src/viewport.rs` (Z. 1327–1353), `crates/planora-app/src/center_of_mass.rs` (`has_warning` Z. 330)
- Test: Create `crates/planora-app/tests/shape_section.rs`; `crates/planora-app/tests/isocurve_cache.rs`, `iso_dialog.rs`

**Interfaces:**
- P3-22 nach F9: belegt „beachten“ oder „nicht belegt“ → Isokurven und Kämme werden an der Schnittebene der sichtbaren Querschnittanalyse abgeschnitten (Linienstücke auf der weggeschnittenen Seite fallen weg, Zähne mit Fußpunkt auf der weggeschnittenen Seite ebenso); Skizzen bleiben unverändert. Die Ebene kommt aus derselben Quelle wie `section_analysis::section_draw`. Belegt „beachten nicht“ → bleibt, Status „erledigt (bestätigt)“.
- P3-23: `pub fn missing_targets(state: &AppState, analysis: &Analysis) -> usize` in `shape_targets.rs`, rechnet aus dem Dokument (nicht aus `shape_memo`); `shape_view::has_warning` nutzt sie, sodass ausgeblendete Isokurven- und Kamm-Analysen mit verlorenem Ziel das Warnzeichen zeigen. Der Task prüft `center_of_mass::has_warning` auf dieselbe Lücke (Quelle `state.com_view` nur für sichtbare?) und schließt sie gleich.

- [ ] **Step 1: Failing Tests.**
  - `shape_section.rs::isocurves_are_clipped_at_the_section_plane`: Zylinder, Isokurven U, Querschnitt bei halber Höhe; kein Strichpunkt auf der weggeschnittenen Seite (Abstand zur Ebene mit Vorzeichen ≥ −1e-6).
  - `shape_section.rs::comb_teeth_on_the_cut_side_are_dropped` und `sketches_are_not_clipped`.
  - `isocurve_cache.rs::hidden_analysis_with_lost_target_warns` (Isokurven und Kamm): Analyse ausblenden, Fläche löschen (Körper neu berechnen); Zeile zeigt das Warnzeichen.
  - `center_of_mass.rs::hidden_analysis_with_lost_target_warns` (falls die Lücke dort besteht).
- [ ] **Step 2: rot. Step 3: Implementieren. Step 4: grün** (alle `shape_*`, `iso_*`, `comb_*`, `section_analysis*`).
- [ ] **Step 5: Standardprüfung, Bestandsliste** (P3-22, P3-23), **Commit** `TP 10 Paket 3 Task 13: Isokurven am Querschnitt und Warnzeichen`.

### Task 14: Strichkosten messen

**Files:**
- Create: `crates/planora-app/tests/stroke_timing.rs`

**Interfaces:**
- Messtest `stroke_cost_1000_faces_1000_edges` (ignored): Körper mit 1000 Flächen (Raster aus Quadern, vereinigt) und 1000 Kanten mit Kamm, Isokurven auf allen Flächen, Kamm auf allen Kanten; Ansicht 1920×1080; misst die Zeit von `shape_view::strokes` plus Zeichnen der Striche je Bild über 100 Bilder; gibt Median und 95-%-Wert in ms aus.
- Das Ziel 4 ms gilt nur auf Dennis' Rechner im Handtest (Spec Z. 291) und blockiert nicht. Liegt der Wert im Test deutlich darüber (> 8 ms), sucht der Task die größte Kostenstelle (Profil im Bericht) und verbessert sie, wenn es ohne Umbau geht; sonst Bericht.

- [ ] **Step 1: Test schreiben, `python tools/bundle-tests.py`.**
- [ ] **Step 2: Laufen lassen** (Release, `--run-ignored only`), Median aus 5 Läufen in den Bericht und in die Bestandsliste (Spalte Status: „gemessen: x ms, Handtest offen“).
- [ ] **Step 3: Standardprüfung, Commit** `TP 10 Paket 3 Task 14: Strichkosten messen`.

### Task 15: Doku, offene Punkte, Handtest-Abschnitt

**Files:**
- Modify: `docs/funktionen.md` (Abschnitte Zebra, Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit, Isokurven, Krümmungskamm), `CHANGELOG.md`, `docs/superpowers/offene-punkte.md` (10e–10h), `docs/superpowers/tp10-abschluss-paket3.md`

**Interfaces:**
- S-10g-1: In `docs/funktionen.md` unter Entformschräge die Vorzeichenregel der Richtung: positiver Winkel heißt, die Fläche neigt sich von der Zugrichtung weg; „Umkehren“ dreht die Richtung (`draft_direction` in `crates/planora-app/src/curvature_map.rs:103`); mit einem Satz Beleg aus dem Code und, falls Task 2 Hilfe dazu fand, Link.
- Jede Zeile 4220–4328 in `offene-punkte.md` bekommt ihren Status aus der Bestandsliste (Form wie bei Paket 2: „erledigt (TP 10 Paket 3, Task N)“, „verschoben nach …“, „bleibt eigene Festlegung“).
- CHANGELOG: je sichtbarer Änderung ein Satz in Laiensprache (wie die Einträge von Paket 2).
- Handtest-Abschnitt: „Worauf achten:“ je Kästchen ausfüllen.

- [ ] **Step 1: Schreiben.**
- [ ] **Step 2: Prüfen:** `rg -n "\| offen \|" docs/superpowers/tp10-abschluss-paket3.md` gibt nichts aus; die Doku-Tests (`cargo nextest run -p planora-app -E 'test(/docs/)'`, falls vorhanden) bleiben grün.
- [ ] **Step 3: Commit** `TP 10 Paket 3 Task 15: Doku und offene Punkte`.
