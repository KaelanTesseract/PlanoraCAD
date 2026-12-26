# TP 11 Etappe 2: Befehl „Gewinde“ und eigene Gewinde – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Zylindrische Flächen (Bolzen und vorhandene Löcher) bekommen über „Gewinde“ ein kosmetisches
Gewinde wie in Fusion, auch aus einer eigenen, erweiterbaren Liste.

**Architecture:** Neuer Schritt `FeatureKind::Thread` in `planora-feature`. Er bringt die Zylinder mit
dem Flächenversatz aus TP 13 (`edit_faces`) auf das Maß des Gewindes. Die Schraubenlinie läuft über
`CosmeticThread` und `thread_strokes.rs` aus Etappe 1. Eigene Gewinde liegen in `threads.json` neben der
`config.json`; das Dokument speichert die Maße selbst.

**Tech Stack:** Rust, egui, vorhandene Crates; `serde_json` nur in `planora-project`.

**Spec:** `docs/superpowers/specs/2026-12-23-tp11-bohrung-gewinde-design.md`, §3 (Gewinde), §7, §8, §10
(freigegeben 2026-12-23). Bei Widerspruch gilt die Spec.

## Global Constraints

- Verhalten wie Fusion (Spec §3); Abweichungen nur mit Grund in Spec und `offene-punkte.md`.
- Auch ein kosmetisches Gewinde ändert den Zylinder: außen auf `dims.major` (M10x1,5 6g: 9,850), innen
  auf `dims.minor` (M10x1,5 6H: 8,526), immer die ganze Fläche, auch bei Teillänge und großer Abweichung.
- Länge und Versatz zählen ab dem gewählten Ende. Länge 10, Versatz 5 sind 10 mm Gewinde von 5 bis 15.
  Über die Fläche hinaus ist ein Fehler.
- Größenvorschlag nach dem Nenndurchmesser: `thread_library::suggest`, nicht `suggest_for_hole`.
- Kein Autodesk-Material: keine Tabellen, Texte oder Dateien aus Fusion, auch nicht als Beispiel.
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl`.
  Namen (de / en): Gewinde / Thread; Flächen / Faces; Modelliert / Modeled; Volle Länge / Full Length;
  Länge / Length; Versatz / Offset; Gewindetyp / Thread Type; Größe / Size; Bezeichnung / Designation;
  Klasse / Class; Richtung / Direction; Rechts / Right hand; Links / Left hand; Größe speichern /
  Remember Size; Eigene Gewinde / Custom Threads.
- Dateiformat: die nächste freie Nummer beim Mergen, im Zweig vorläufig `FORMAT_VERSION + 1` nach dem
  letzten Einmergen von master (TP 9 nimmt voraussichtlich 47). Sie gilt nur, wenn das Dokument einen
  Schritt „Gewinde“ oder ein eigenes Gewinde enthält; alle anderen Dateien bleiben bytegleich.
- Ein Befehl = ein Rückgängig-Schritt; Esc, Fenster zu und Werkzeugwechsel hinterlassen nichts.
- Kein Standardkürzel (Fusion hat keins), aber in den Einstellungen belegbar.
- Fenster braucht `.dock_key("thread")`, Schlüssel in `detach::DIALOG_KEYS`.
- Kommentare deutsch. Neue Testdatei → `python tools/bundle-tests.py`. Keine neuen Abhängigkeiten.
- Vor jedem Commit je geändertem Crate grün: `cargo fmt -p <crate> -- --check`, `cargo clippy -p <crate>
  --all-targets -- -D warnings`, `cargo nextest run -p <crate>`. `debug=0`, ohne incremental.
- Commit mit `git -c user.email=info@dennis-guse.de commit`, letzte Zeile `Co-Authored-By: Claude Opus
  5.6 <noreply@anthropic.com>`. Nie pushen oder mergen. Nur im Ordner `D:\Testumgebung\PlanoraCAD-tp11`,
  Zweig `feature/tp11-gewinde`.
- Volltest, Handtest und Fusion nur in einer Session zugleich; Belegungsdateien im Notizordner pflegen.
- Handtest nur nach ausdrücklichem Go von Dennis, jedes Mal neu.

## Review Focus

1. Der Zylinder hat schon das richtige Maß (Ø 9,85 und M10x1,5 6g): kein Fehler „Abstand 0“, der Körper
   bleibt, die Linie erscheint (Task 3).
2. Der Bolzen wird später kürzer als Versatz plus Länge: Fehler mit Grund am Schritt; wird er wieder
   länger, ist alles heil (Task 3).
3. `threads.json` ist kaputt, leer oder riesig: das Programm startet, die Normgewinde gehen, das Fenster
   nennt den Grund und den Eintrag (Task 5).
4. Eine Datei mit eigenem Gewinde auf einem Rechner ohne `threads.json`: gleiche Maße, bearbeitbar, die
   gespeicherte Bezeichnung bleibt stehen (Task 4 und 7).
5. Eine spätere Bohrung durchs Gewinde oder ein Versatz der Gewindefläche: keine Linie in der Luft oder
   im Material (Task 2).

## Dateien

| Datei | Aufgabe |
|---|---|
| `planora-feature/src/thread.rs` (neu) | `ThreadFeature`, Prüfung, Berechnung |
| `planora-feature/src/hole_thread.rs` → `cosmetic_thread.rs` | Linien für Bohrung **und** Gewinde; `check` der Bohrung bleibt in `hole_thread.rs` |
| `planora-feature/src/thread_library/custom.rs` (neu) | `CustomThread`, Prüfung der Einträge |
| `planora-feature/src/thread_library/mod.rs` | `ThreadStandard::Custom`, `ThreadLibrary` |
| `planora-project/src/custom_threads.rs` (neu) | `threads.json` lesen, Vorlage schreiben |
| `planora-project/src/{convert,format}.rs` | Dateiformat |
| `planora-app/src/thread_dialog.rs` (neu) | Fenster |
| `planora-app/src/thread_choice.rs` (neu) | Listen für Größe, Bezeichnung, Klasse; die Bohrung nutzt sie mit (heute in `hole_state.rs`) |
| `planora-app/src/thread_step.rs` (neu) | Schritt anlegen, bearbeiten, Vorschau auf der Kopie (Muster `face_edit_step.rs`) |

---

### Task 1: In Fusion messen, was die Spec offen lässt

**Files:** Modify: Spec §3 (Abschnitt „Gewinde“), `docs/superpowers/offene-punkte.md`

Nur über die Schnittstelle, eigenes neues Dokument, keine Maus, nichts speichern. Vorher `Fusion-Belegung.md`
prüfen und BELEGT eintragen, danach FREI. Fenster nicht per Skript öffnen (`Fusion-Stolperfallen.md`).

- [x] **Step 1: Messen** (am 25.12.2026, Ergebnisse in Spec §3) (`ThreadFeatures.createInput`, Zylinder Ø 10 × 30, M10x1,5 6g, wenn nichts anderes steht)

| Nr. | Frage | Vorgabe, falls nicht messbar |
|---|---|---|
| G1 | Bolzen mit Fase 1 × 45° am Ende: Bleibt der Kegel stehen, oder wandert die Fase mit? | Kegel bleibt stehen |
| G1b | Dasselbe mit Ø 12: Der Zylinder wird dünner (Ø 9,85) als das Ende des Kegels (Ø 10). | Fehler mit Grund |
| G2 | Zwei Zylinder Ø 10 und Ø 12 in einem Schritt: beide auf 9,85? | ja |
| G3 | Außen- und Innenfläche in einem Schritt | Fehler mit Grund |
| G4 | Zweites Gewinde auf derselben Fläche; Gewinde an der Wand einer Gewindebohrung | erlaubt, das spätere bestimmt Maß und Linie |
| G5 | Halber Zylinder (Halbrohr) | erlaubt |
| G6 | Ausgangsmaß genau 9,85 | erlaubt, Körper unverändert |
| G7 | Verrundung am Rand der Fläche | wie G1 |
| G8 | Kegel oder Ebene als Fläche | Fehler |
| G9 | Welches Ende ist die Vorgabe bei Teillänge? | das Ende, das dem Klick näher liegt |

- [ ] **Step 2: Eintragen.** Ergebnisse mit Messwerten in Spec §3; was nicht messbar war, mit „nicht
  gemessen“ und der Vorgabe in `offene-punkte.md`. Weicht ein Ergebnis von der Vorgabe ab, gilt das
  Ergebnis, und die Tests in Task 3 übernehmen den Messwert.
- [ ] **Step 3: Commit** `Spec: Gewinde in Fusion nachgemessen`

---

### Task 2: Gewindelinien an beliebigen Zylindern

**Files:**
- Create: `crates/planora-feature/src/cosmetic_thread.rs`
- Modify: `crates/planora-feature/src/hole_thread.rs`, `lib.rs`, `crates/planora-app/src/thread_strokes.rs`
- Test: `crates/planora-feature/tests/cosmetic_threads.rs`, `crates/planora-app/tests/thread_strokes.rs`

**Interfaces:**
- Consumes: `hole_face`, `hole_faces`, `depth_range`, `thread_shape` aus Etappe 1.
- Produces: `CosmeticThread` mit neuem Feld `internal: bool`; `pub(crate) fn depth_range(...)` für Task 3.
  `cosmetic_threads(doc: &Document) -> Vec<CosmeticThread>` bleibt der einzige Einstieg.

- [ ] **Step 1: Tests schreiben (rot)**
  - `a_resized_tapped_wall_has_no_line`: Gewindebohrung M10x1,5, danach `OffsetFaces` −1 an der Wand →
    `cosmetic_threads(&d).is_empty()`; Schritt unterdrückt → wieder 1 Eintrag.
  - `outer_lines_lie_outside_the_wall`: `CosmeticThread { internal: false, radius: 4.925, .. }` → alle
    Punkte von `thread_polyline` haben Abstand `4.925 + WALL_INSET` (±1e-9) zur Achse; mit
    `internal: true` und `radius: 4.263` Abstand `4.263 - WALL_INSET`.
- [ ] **Step 2: Rot prüfen:** `cargo nextest run -p planora-feature -p planora-app -E 'test(/cosmetic|thread_strokes/)'`
- [ ] **Step 3: Umsetzen.** `CosmeticThread`, `cosmetic_threads`, `depth_range` nach `cosmetic_thread.rs`
  verschieben. Eine Wand zählt nur, wenn ihr heutiger Radius bei `start` höchstens
  `kernel.tolerance.linear` vom Gewinderadius abweicht. Vorzeichen des Abstands in `thread_strokes.rs`
  nach `internal`.
- [ ] **Step 4: Grün prüfen**, dazu alle Tests aus Etappe 1: `-E 'test(/^(hole|thread|cosmetic)/)'`
- [ ] **Step 5:** Den Punkt „Gewindelinie bleibt auf dem alten Durchmesser stehen“ in `offene-punkte.md` streichen.
- [ ] **Step 6: Commit** `Gewindelinien: Außenseite, keine Linie an geänderter Wand`

---

### Task 3: Schritt „Gewinde“

**Files:**
- Create: `crates/planora-feature/src/thread.rs`, `crates/planora-feature/tests/thread_feature.rs`
- Modify: `hole.rs` (`ThreadSpec::from_library`), `model.rs`, `compute.rs`, `recompute.rs`, `face_refs.rs`,
  `formulas.rs`, `timeline.rs`, `parts.rs`, `plugin_bodies.rs`, `cosmetic_thread.rs`, `lib.rs`

**Interfaces:**
- Consumes: `FacePick`, `edit_faces(&Solid, &FaceEdit, &Tolerance, Option<&AtomicBool>)`,
  `FaceChange::Offset(f64)`, `depth_range` (Task 2).
- Produces:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadEnd { Low, High } // entlang `frame().z` der Fläche im Körper vor dem Schritt

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadPart { pub end: ThreadEnd, pub length: f64, pub offset: f64 }

#[derive(Clone, Debug, PartialEq)]
pub struct ThreadFeature {
    pub picks: Vec<FacePick>,
    pub thread: ThreadSpec,
    pub internal: bool,
    /// `None` = volle Länge.
    pub part: Option<ThreadPart>,
}
// FeatureKind::Thread(Box<ThreadFeature>)

/// Durchmesser und Seite einer Zylinderfläche; `None`, wenn es kein Zylinder ist.
pub struct ThreadWall { pub diameter: f64, pub internal: bool, pub length: f64 }
pub fn thread_wall(solid: &Solid, face: Id<Face>, tol: &Tolerance) -> Option<ThreadWall>;

impl ThreadSpec {
    pub fn from_library(standard: ThreadStandard, designation: &str, class: &str,
        internal: bool, right_handed: bool) -> Result<ThreadSpec, FeatureError>;
}
```

Bestehende Aufrufe von `from_library` (Bohrung) übergeben `internal = true`.

- [ ] **Step 1: Tests schreiben (rot).** Bolzen: Zylinder Ø 10 × 30, Achse Z ab Ursprung. Volumen `V(d) = π·d²/4·30`, Toleranz 1e-6 relativ.

| Test | Erwartung |
|---|---|
| `outer_thread_sets_the_major_diameter` | M10x1,5 6g → Ø = `dims.major`, auf 0,001 gleich 9,850 |
| `inner_thread_sets_the_minor_diameter` | Loch Ø 9 durch 60×60×40, M10x1,5 6H → Ø 8,526 (±0,001), 8 Ecken des Quaders unverändert |
| `a_far_diameter_is_forced` | Ø 12, M10x1,5 6g → Ø 9,850, Status Ok |
| `a_matching_cylinder_is_left_alone` | Ø gleich `dims.major` → Ok, Volumen gleich, 1 Gewindelinie |
| `partial_length_still_resizes_the_whole_face` | `Low`, Länge 10, Versatz 5 → ganzer Zylinder Ø 9,850; Linie `start` 5, `end` 15 |
| `the_high_end_counts_from_the_other_side` | `High`, Länge 10, Versatz 5 → Linie bei z 15 bis 25 |
| `too_long_is_an_error_and_heals` | Länge 28, Versatz 5 → Fehler `thread-error-length`; Bolzen auf 40 → Ok |
| `mixed_sides_are_refused` | Außen- und Innenfläche → Fehler `thread-error-mixed` |
| `a_plane_or_cone_is_refused` | Fehler `thread-error-not-cylinder` |
| `two_cylinders_share_one_thread` | Ø 10 und Ø 12 an zwei Körpern → beide 9,850, 2 Linien |
| `chamfer_and_fillet_travel` | Fase 1 × 45° an Ø 10 und Ø 12 → je V 2271,614; Fase 3 an Ø 12 → 2175,062; Rundung R 1 an Ø 10 und Ø 12 → 2279,699 (±0,01) |
| `the_shaft_may_outgrow_its_head` | Kopf Ø 20 × 10, Schaft Ø 10 × 30, M24x3 6g → V 16448,235 (±0,05), Schaft Ø 23,7645 |
| `half_a_cylinder_works` | Quaderhälfte mit halbem Loch Ø 9, 6H → Ø 8,526 |
| `zero_length_resizes_without_a_line` | Länge 0, Versatz 0 → Ø 9,850, keine Linie; negative Länge oder negativer Versatz → Fehler |
| `a_tangent_fillet_is_threaded` | Quader 20 × 20 × 30 mit Rundung R 5, Rundung gewählt, 6g → Ø 9,85, V 11754,010 (±0,01) |
| `slots_take_their_flats_along` | Langloch 25 × 9 in 40 × 30 × 30, ein Ende oder beide, 6H → V 30194,739; Langbolzen 26 × 10 × 30, 6g → V 7014,039 (±0,01) |
| `the_length_must_fit_every_picked_face` | Stufen Ø 12 × 10 und Ø 10 × 20: Länge 5 → 1 Linie z 0 bis 5, Ø 9,85; Länge 15 → Fehler `thread-error-length` |
| `a_later_thread_wins` | M10x1,5, dann M8x1,25 → Ø 7,866, 1 Linie, die des späteren |
| `both_ends_can_carry_a_thread` | zwei Teilgewinde M10x1,5, `Low` und `High`, je 10 lang → 2 Linien, z 0 bis 10 und 20 bis 30 |
| `the_line_ends_at_a_later_cut` | Bolzen später bei z = 20 abgeschnitten → Linie endet bei 20 |
| `formulas_drive_length_and_offset` | Schlüssel `GewindeLaenge`, `GewindeVersatz`; nur bei Teillänge vorhanden |

- [ ] **Step 2: Rot prüfen:** `cargo nextest run -p planora-feature -E 'test(/^thread_feature/)'`
- [ ] **Step 3: Umsetzen.** Versatz je Fläche: außen `dims.major/2 − r`, innen `r − dims.minor/2` (positiv
  aus dem Körper heraus). Flächen mit gleichem Versatz und Körper gehen zusammen in einen `edit_faces`-Aufruf,
  Beträge bis `tolerance.linear` gelten als fertig. Reihenfolge der Ergebniskörper wie `face_edit::compute`.
  Der Kernel bleibt unverändert: Fasen und Rundungen wandern in Fusion mit, wie bei `edit_faces`.
  `FeatureKind::Thread` überall ergänzen, wo `OffsetFaces` steht (`git grep -n "OffsetFaces"`).
- [ ] **Step 4: Grün prüfen**, danach ganz `-p planora-kernel -p planora-feature`
- [ ] **Step 5: Commit** `Schritt „Gewinde“ an zylindrischen Flächen`

---

### Task 4: Eigene Gewinde in Bibliothek und Dokument

**Files:**
- Create: `crates/planora-feature/src/thread_library/custom.rs`, `crates/planora-feature/tests/custom_threads.rs`
- Modify: `thread_library/mod.rs`, `hole.rs`, Aufrufer von `thread_library::*` in `planora-app`

**Interfaces:**
- Produces:

```rust
pub struct CustomClass { pub name: String, pub major: f64, pub pitch_diameter: f64, pub minor: f64 }
pub struct CustomThread {
    pub size: String, pub designation: String, pub nominal: f64, pub pitch: f64,
    pub external: Vec<CustomClass>, pub internal: Vec<CustomClass>,
}
pub enum CustomFault { Empty, Number, Order, Duplicate, TooMany }
impl CustomThread { pub fn check(&self) -> Result<(), CustomFault>; }

/// Normgewinde und eigene zusammen.
#[derive(Default)] pub struct ThreadLibrary { /* eigene Einträge */ }
impl ThreadLibrary {
    /// Übernimmt gültige Einträge; je abgelehntem Eintrag Platz und Grund.
    pub fn new(custom: Vec<CustomThread>) -> (ThreadLibrary, Vec<(usize, CustomFault)>);
    pub fn standards(&self, tapered: bool) -> Vec<ThreadStandard>; // Custom nur, wenn es Einträge gibt
    pub fn sizes(&self, s: ThreadStandard) -> Vec<(String, f64)>;
    pub fn designations(&self, s: ThreadStandard, size: &str) -> Vec<String>;
    pub fn classes(&self, s: ThreadStandard, internal: bool) -> Vec<String>;
    pub fn dims(&self, s: ThreadStandard, designation: &str, class: &str, internal: bool) -> Option<ThreadDims>;
    pub fn suggest(&self, s: ThreadStandard, diameter: f64, internal: bool) -> Option<String>;
    pub fn suggest_for_hole(&self, s: ThreadStandard, drill: f64) -> Option<String>;
}
// ThreadSpec::from_library bekommt `&ThreadLibrary` als ersten Parameter.
```

`ThreadStandard` erhält die Variante `Custom`; die freien Funktionen liefern dafür leer bzw. `None`.

- [ ] **Step 1: Tests schreiben (rot)**
  - `custom_entries_join_the_library`: Eintrag „Test 20x2“, nominal 20, Steigung 2, außen Klasse „a“
    19,9 / 18,6 / 17,4 → `dims(Custom, "Test 20x2", "a", false)` liefert genau diese Werte; innen `None`.
  - `without_custom_entries_nothing_changes`: `standards(false)` gleich der heutigen Liste; für alle
    Normfamilien stimmen `sizes`, `designations`, `classes`, `suggest` mit den freien Funktionen überein.
  - `bad_entries_are_named`: leerer Name → `Empty`; NaN, 0, −1, unendlich → `Number`; `minor >= pitch_diameter`,
    `pitch_diameter >= major` oder `pitch >= nominal` → `Order`; doppelte Bezeichnung → `Duplicate`;
    mehr als 2000 Einträge → `TooMany`. Gute Einträge daneben bleiben.
  - `a_thread_step_computes_without_the_library`: `ThreadSpec` mit `Custom` rechnet ohne `ThreadLibrary`.
- [ ] **Step 2: Rot prüfen**, **Step 3: Umsetzen**, **Step 4: Grün prüfen:** `cargo nextest run -p planora-feature -p planora-app`
- [ ] **Step 5: Commit** `Gewindebibliothek: eigene Einträge`

---

### Task 5: `threads.json` im Einstellungsordner

**Files:**
- Create: `crates/planora-project/src/custom_threads.rs`, `crates/planora-project/tests/custom_threads.rs`
- Modify: `crates/planora-project/src/lib.rs`

**Interfaces:**
- Consumes: `CustomThread`, `ThreadLibrary::new` (Task 4), `Config::config_path()`.
- Produces:

```rust
pub fn custom_threads_path() -> PathBuf; // `threads.json` neben config.json
pub struct LoadedThreads { pub library: ThreadLibrary, pub problems: Vec<String> } // Texte für das Fenster
pub fn load_custom_threads(path: &Path) -> LoadedThreads; // Datei fehlt: leer, ohne Meldung
pub fn write_custom_template(path: &Path) -> Result<(), ProjectError>; // nur, wenn die Datei fehlt
```

Aufbau der Datei (die Vorlage enthält genau dieses erfundene Beispiel):

```json
{
  "version": 1,
  "threads": [
    { "size": "20", "designation": "Beispiel 20x2", "nominal": 20.0, "pitch": 2.0,
      "external": [{ "class": "a", "major": 19.9, "pitch_diameter": 18.6, "minor": 17.4 }],
      "internal": [{ "class": "A", "major": 20.1, "pitch_diameter": 18.8, "minor": 17.8 }] }
  ]
}
```

- [ ] **Step 1: Tests schreiben (rot)**
  - `the_template_loads`: schreiben, laden → 1 Eintrag, keine Meldung; zweites Schreiben ändert die Datei nicht.
  - `a_missing_file_is_silent`; `broken_json_names_the_line`; `an_unknown_version_is_named` (Version 2 →
    keine Einträge, Meldung); `a_bad_entry_names_itself` (Meldung enthält die Bezeichnung, der gute
    Eintrag daneben geht); `a_huge_file_is_refused` (über 1 MiB: nicht gelesen, Meldung).
  - `unknown_fields_are_ignored`: zusätzliches Feld `"note"` stört nicht.
- [ ] **Step 2: Rot prüfen**, **Step 3: Umsetzen** (nur lesen; geschrieben wird nur die Vorlage),
  **Step 4: Grün prüfen:** `cargo nextest run -p planora-project -E 'test(/custom_threads/)'`
- [ ] **Step 5: Commit** `Eigene Gewinde aus threads.json lesen`

---

### Task 6: Dateiformat

**Files:**
- Modify: `crates/planora-project/src/convert.rs`, `format.rs`, `lib.rs`
- Create: `crates/planora-project/tests/format_<N>_thread.rs` (`<N>` = neue Nummer)

**Interfaces:**
- Consumes: `ThreadFeature`, `ThreadStandard::Custom`.
- Produces: `needs_format_<N>(&Snapshot) -> bool`, `FORMAT_VERSION = N`, `KindDto::Gewinde(Box<GewindeDto>)`,
  `GewindeNormDto::Eigene`.

- [ ] **Step 1: master einmergen**, `FORMAT_VERSION` ablesen, `N` = Wert + 1.
- [ ] **Step 2: Tests schreiben (rot)**
  - `only_threads_need_it`: Dokument ohne Gewinde behält Nummer und Bytes; mit Schritt „Gewinde“ `N`;
    unterdrückt auch `N`; nach dem Löschen wieder die alte Nummer.
  - `a_hole_with_a_custom_thread_needs_it`: Bohrung mit Normgewinde bleibt 46, mit `Custom` wird es `N`.
  - `everything_comes_back`: innen/außen, volle Länge und beide Enden, rechts/links, Formeln.
  - `older_numbers_are_refused`: Schritt „Gewinde“ in einer Datei mit `N − 1` → `proj-since-format` mit `N`.
  - `bad_numbers_are_refused`: NaN, negative Länge, mehr als `MAX_FACE_PICKS` Flächen → Fehler, kein Absturz.
  - alle „zu neu“-Tests auf `N + 1` heben.
- [ ] **Step 3: Umsetzen**, **Step 4:** `cargo nextest run -p planora-project` grün
- [ ] **Step 5: Commit** `Dateiformat N: Gewinde`

---

### Task 7: Fenster „Gewinde“

**Files:**
- Create: `crates/planora-app/src/{thread_dialog,thread_choice,thread_step}.rs`, `crates/planora-app/tests/thread_dialog.rs`
- Modify: `create_dialog.rs`, `feature_dialog.rs`, `extrude_preview.rs`, `hole_state.rs`, `hole_choice.rs`,
  `hole_dialog.rs`, `state.rs`, `detach/place.rs`, `properties.rs`, `undo_labels.rs`, `browser.rs`, `.ftl`

**Interfaces:**
- Consumes: `FaceList` (`from_selection`, `click`, `picks`), `ThreadFeature`, `thread_wall`, `LoadedThreads`.
- Produces: `ThreadForm::new_create(&mut AppState)`, `ThreadForm::edit(&mut AppState, FeatureId)`,
  `CreateDialog::Thread(Box<ThreadForm>)`, `PreviewSpec::Thread(ThreadStep)`,
  `AppState::thread_library: Arc<ThreadLibrary>` (beim Öffnen von „Gewinde“ und „Bohrung“ neu gelesen).

Felder in dieser Reihenfolge: Flächen, Modelliert (gesperrt, Hinweis `hole-modeled-later`), Volle Länge (an),
bei Teillänge Länge, Versatz und Ende umkehren, Gewindetyp, Größe, Bezeichnung, Klasse (6g bzw. 6H),
Richtung (Rechts), Größe speichern (aus). Unter „Gewindetyp“ der Knopf „Eigene Gewinde …“: legt die Vorlage
an, falls sie fehlt, und öffnet den Ordner (`system_open.open_folder`).

- [ ] **Step 1: Tests schreiben (rot)**
  - `a_preselected_cylinder_fills_the_form`: Ø 10 außen → M10x1,5, 6g, Vorschau da. Loch Ø 8,5 → M8x1,25, 6H.
  - `only_cylinders_can_be_picked`: Klick auf Ebene, Kegel oder Kugel ändert nichts, Hinweis erscheint.
  - `the_first_face_fixes_the_side`: nach einer Außenfläche nimmt der Klick auf eine Innenfläche nichts an (G3).
  - `changing_the_standard_keeps_the_diameter_choice`: Unified bei Ø 10 → Größe 3/8.
  - `a_far_diameter_warns`: Ø 12 mit M10x1,5 → Warnung `thread-warning-diameter`, OK bleibt frei; bei
    Ø 11,3 (Abweichung unter einer Steigung) keine.
  - `remember_size_counts_across_documents`: an → nächstes Fenster beginnt mit derselben Größe; aus → Vorschlag.
  - `custom_threads_show_up` und `file_problems_are_shown` (Meldung aus `LoadedThreads::problems`).
  - `an_unknown_designation_stays`: Schritt mit `Custom`, Bibliothek leer → Bearbeiten zeigt Bezeichnung und
    Klasse, OK ohne Änderung lässt das Dokument gleich.
  - `one_undo_step`, `escape_leaves_nothing`, `editing_shows_the_face_before_the_step`.
  - `dialog_dock_keys` läuft mit `thread`.
- [ ] **Step 2: Rot prüfen:** `cargo nextest run -p planora-app -E 'test(/^thread_dialog/)'`
- [ ] **Step 3: Umsetzen.** `thread_classes`, `thread_designations`, `thread_sizes`, `size_of`, `propose` aus
  `hole_state.rs` nach `thread_choice.rs` ziehen, mit `&ThreadLibrary` und `internal: bool`. Der Marker steht
  beim Bearbeiten **vor** dem Schritt (`edit_position` wie bei der Schale).
- [ ] **Step 4: Grün prüfen:** ganz `-p planora-app`
- [ ] **Step 5: Commit** `Fenster „Gewinde“ mit Vorschau und eigenen Gewinden`

---

### Task 8: Befehl, Menüs, Symbol

**Files:** Modify: `keymap/defaults.rs`, `command_catalog.rs`, `commands.rs`, `app.rs` (`CreateKind`), `icons.rs`,
`marking_menu/list.rs`, `create_dialog.rs` (`KEYS`), `.ftl`. Test: `command_catalog.rs`, `keymap_model.rs`,
`crates/planora-app/tests/thread_command.rs`

**Interfaces:** Produces: `Action::Thread` (`"modell.gewinde"`, `"action-thread"`, `Model`, `[]`), `CreateKind::Thread`.

- [ ] **Step 1: Tests schreiben (rot)**
  - `thread_sits_below_hole_in_the_create_menu`; `it_is_grey_without_a_body` (Grund genannt);
    `it_is_grey_in_sketch_and_drawing`; `a_custom_key_starts_it` (Strg+Alt+G belegt → Fenster offen);
    `it_can_be_repeated`; `the_command_box_finds_it` („Gewinde“, „Thread“, „Bolzen“).
- [ ] **Step 2: Rot prüfen**, **Step 3: Umsetzen** (Symbol selbst gezeichnet: Bolzen mit drei schrägen Gängen),
  **Step 4: Grün prüfen:** `-p planora-app -p planora-i18n`
- [ ] **Step 5: Commit** `Befehl „Gewinde“ in Menü, Katalog und Einstellungen`

---

### Task 9: Doku und Gesamtprüfung

**Files:** Modify: `docs/funktionen.md`, `CHANGELOG.md`, `README.md`, `docs/superpowers/offene-punkte.md`, Spec §3/§8/§10

- [ ] **Step 1:** Doku: Befehl, eigene Gewinde mit Aufbau der Datei und den Pfaden für Windows und Ubuntu
  (`%APPDATA%\PlanoraCAD\threads.json`, `~/.config/planora-cad/threads.json`), Format, Grenzen. Etappe 2 in
  `offene-punkte.md` abhaken, Etappe 3 stehen lassen.
- [ ] **Step 2:** Gesamtprüfung des Zweigs durch einen unabhängigen Prüfer, Funde beheben.
- [ ] **Step 3:** Handtest: Dennis um ein Go bitten (1920×1080, `tools/gui-drive.ps1`, umgeleitete Ordner). Fenster
  und Startwerte mit Fusion vergleichen, dafür Maus-Go getrennt erfragen.
- [ ] **Step 4:** `powershell -File tools\pruefung.ps1`, danach `powershell -File tools\pruefung.ps1 -Linux`. Beide
  Male letzte Zeile `ERGEBNIS: GRUEN`. WSL aufräumen, Belegung freigeben.
- [ ] **Step 5:** Vault-Notiz, dann auf „bitte mergen“ warten.

## Bewusst nicht enthalten

- Modellierte Gewinde (Etappe 3), kegelige Gewinde am Bolzen (kann Fusion auch nicht).
- Ein Editor für eigene Gewinde im Programm: Fusion hat auch keinen, die Datei wird im Texteditor geändert.
- Mehrere eigene Bibliotheken: Alle eigenen Einträge stehen in einer Liste „Eigene Gewinde“.
