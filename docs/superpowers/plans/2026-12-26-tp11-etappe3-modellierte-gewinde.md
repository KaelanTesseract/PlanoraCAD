# TP 11 Etappe 3: Modellierte Gewinde – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Das Häkchen „Modelliert“ in „Bohrung“ und „Gewinde“ erzeugt wie in Fusion echte Gewindegänge im
Körper, die sich danach weiter bearbeiten, exportieren und drucken lassen.

**Architecture:** Der Kernel baut die Gewindeflächen direkt auf (Spitze und Grund als Zylinder, Flanken als
NURBS) und setzt sie anstelle der glatten Zylinderwand in den Körper ein, ohne Booleschen Schnitt. Nur wenn
die Wand schon Aussparungen hat, wird das fertige Gewinde an ihnen beschnitten. Die Schritte „Bohrung“ und
„Gewinde“ rufen das nach ihrer bisherigen Rechnung auf.

**Tech Stack:** Rust, egui, vorhandene Crates. Keine neuen Abhängigkeiten.

**Spec:** `docs/superpowers/specs/2026-12-23-tp11-bohrung-gewinde-design.md`, §3, §9 und §9.1. Bei
Widerspruch gilt die Spec. Versuchsprogramm als Vorlage (kein Produktcode): `TP11-Etappe3-Versuch/main.rs`
im Notizordner der Session.

## Global Constraints

- Verhalten wie Fusion (Spec §9.1); Abweichungen nur mit Grund in Spec und `offene-punkte.md`.
- Außen: Spitze `dims.major / 2`, Grund `dims.minor / 2`. Innen: Spitze `dims.minor / 2`, Grund
  `dims.major / 2`. Flanken durch `dims.pitch_diameter / 2`. Flankenwinkel 60°, bei
  `ThreadStandard::PipeParallel` 55°; eigene Gewinde 60°.
- Zwei Abschnitte je Gang; der erste ist `0.4137` eines halben Gangs lang. Keine Abschnittsgrenze auf einem
  runden Bruchteil der Steigung.
- Der Gang ist am unteren Ende der Zylinderwand verankert, auch bei Versatz und Teillänge.
- `MAX_MODELED_TURNS = 200` je Wand, darüber Fehler mit Grund.
- „Modelliert“ ist ab Werk aus. Kosmetische Gewinde rechnen und speichern genau wie bisher.
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. „Modelliert“ / „Modeled“ bleibt.
- Dateiformat: nächste freie Nummer beim Mergen, im Zweig vorläufig 51 (am 26.12.2026 hat kein Zweig mehr
  als 50). Sie gilt nur, wenn ein Gewinde modelliert ist; alle anderen Dateien bleiben bytegleich.
- Ein Befehl = ein Rückgängig-Schritt; Esc und Fenster zu hinterlassen nichts.
- Kein Autodesk-Material. Volumen aus Spec §9.1 sind eigene Messwerte und dürfen in Tests stehen.
- Kommentare deutsch. Neue Testdatei → `python tools/bundle-tests.py`.
- Vor jedem Commit je geändertem Crate grün: `cargo fmt -p <crate> -- --check`, `cargo clippy -p <crate>
  --all-targets -- -D warnings`, `cargo nextest run -p <crate>`. `debug=0`, ohne incremental.
- Commit mit `git -c user.email=info@dennis-guse.de commit`, letzte Zeile `Co-Authored-By: Claude Opus
  5.6 <noreply@anthropic.com>`. Nie pushen oder mergen. Nur im Ordner `D:\Testumgebung\PlanoraCAD-tp11`,
  Zweig `feature/tp11-modellierte-gewinde`.
- Volltest, Handtest und Fusion nur in einer Session zugleich; Belegungsdateien im Notizordner pflegen.
- Handtest nur nach ausdrücklichem Go von Dennis, jedes Mal neu.

## Review Focus

1. Schnitt genau an einer glatten Höhe (Vielfaches der halben Steigung ab Gewindeanfang): muss gehen
   (Task 1).
2. Das Gewinde endet an Fase, Rundung, Kopf oder Bohrgrund: ebener Abschluss, der Nachbar bleibt heil
   (Task 2).
3. Querloch oder Nut sind schon da, bevor das Gewinde kommt: Gänge werden durchgeschnitten; geht es nicht,
   ein Fehler mit Grund, nie ein stiller Rückfall auf glatt (Task 4).
4. „Modelliert“ wird später aus- oder eingeschaltet, während andere Schritte auf der Wand sitzen: Bezüge
   auf Wand und Stirn bleiben (Task 5).
5. Sehr langes oder feines Gewinde (M3 auf 100 mm, 200 Gänge): Die Oberfläche bleibt bedienbar, Abbrechen
   wirkt (Task 3 und 7).

## Dateien

| Datei | Aufgabe |
|---|---|
| `planora-kernel/src/thread_form/profile.rs` (neu) | `ThreadForm`, Prüfung der Maße, Umriss |
| `planora-kernel/src/thread_form/build.rs` (neu) | Gewindeflächen und freier Gewindekörper |
| `planora-kernel/src/thread_form/insert.rs` (neu) | Wand durch Gewinde ersetzen |
| `planora-kernel/src/thread_form/trimmed.rs` (neu) | Wand mit Aussparungen |
| `planora-kernel/src/boolean/{budget,mod}.rs` | Arbeitsgrenze nach Zahl der Freiformflächen |
| `planora-feature/src/modeled_thread.rs` (neu) | gemeinsamer Aufruf für Bohrung und Gewinde |
| `planora-feature/src/{thread,hole,hole_bodies,cosmetic_thread}.rs` | Schalter, Rechnung, keine Linie |
| `planora-project/src/{convert,format}.rs` | Dateiformat |
| `planora-mesh/src/tessellate.rs` | Nähte nicht als Kanten |
| `planora-app/src/{thread_choice,thread_dialog,hole_dialog,hole_state}.rs` | Häkchen |

---

### Task 1: Gewindekörper im Kernel

**Files:** Create `thread_form/{mod,profile,build}.rs`; Modify `planora-kernel/src/lib.rs`;
Test `planora-kernel/tests/thread_form.rs`

**Interfaces – Produces:**

```rust
pub struct ThreadForm {
    pub crest: f64, pub root: f64, pub flank: f64, // Radien; außen crest > root, innen crest < root
    pub pitch: f64, pub half_angle: f64,           // half_angle im Bogenmaß, 30° oder 27,5°
    pub right_handed: bool,
}
impl ThreadForm {
    pub fn check(&self) -> Result<(), ThreadFormError>;
    /// Halber Winkel, den das Material beim Radius `r` quer zur Achse einnimmt.
    pub fn half_width(&self, r: f64) -> f64;
}
/// Freier Gewindekörper von `z0` bis `z1` in `frame`; Gang bei Höhe `anchor` auf der +Y-Achse.
pub fn thread_body(form: &ThreadForm, frame: &Frame, z0: f64, z1: f64, anchor: f64) -> Result<Solid, ThreadFormError>;
pub enum ThreadFormError { Dimensions, TooManyTurns, TooShort, Wall, Neighbour, Trim(String) }
```

- [ ] **Step 1: Tests schreiben**
  - `volume_matches_fusion`: M10x1,5 (4,925 / 4,0705 / 4,464), 30 mm: Volumen 1897,398 mm³ auf 0,02 %;
    linksgängig gleich.
  - `twenty_turns_are_valid_and_watertight`: M3x0,5, M10x1, M10x1,5, M24x3, M64x6 je 3,3 und 20 Gänge:
    `validate` ohne Fehler, `is_watertight`, Volumen gegen die geschlossene Formel auf 0,001 %.
  - `edges_lie_on_both_faces`: jede Schraubenkante an 17 Stellen, Abstand zu beiden Flächen < 1e-6 mm.
  - `cuts_at_any_height_work`: M10x1,5, 3 Gänge, Ebene bei jedem Zwölftel der Steigung, dazu genau bei
    `0,75 · k` ab Anfang: Ergebnis gültig und dicht.
  - `cross_holes_and_tilted_cuts_work`: Querzylinder r = 0,15, 0,25 und 0,4 × Spitze in 12 Lagen, Ebenen
    unter 0,2 bis 1,2 rad.
  - `impossible_dimensions_are_refused`: Umriss schneidet sich (`half_width(crest) ≤ 0` oder
    `half_width(root) ≥ π`), nicht endlich, 0, 201 Gänge: Fehler, kein Absturz.
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^thread_form::/)'` → schlägt fehl.
- [ ] **Step 3: Umsetzen.** Außen gilt `half_width(r) = π (P/2 − 2 tan(half_angle)(r − flank)) / P`, innen mit
  umgekehrtem Vorzeichen vor dem Klammerglied. Flanke: Tensorfläche Grad 5 × 5, quer 3 und längs 8
  Stützabschnitte, durch Interpolation an den Greville-Stellen. Schraubenkanten nehmen **dieselben**
  Koeffizienten wie der Flächenrand. Links = Drehrichtung umgekehrt, nicht gespiegelte Fläche.
  Rollen der Marken: `gewinde:spitze`, `gewinde:grund`, `gewinde:flanke-a`, `gewinde:flanke-b`,
  `gewinde:ende`; gleiche Rolle in allen Abschnitten.
- [ ] **Step 4:** Test aus Step 2 → grün. **Step 5:** Commit `feat(kernel): Gewindekörper direkt aufbauen`.

### Task 2: Gewinde in eine Wand einsetzen

**Files:** Create `thread_form/insert.rs`; Test `planora-kernel/tests/thread_insert.rs`

**Interfaces – Consumes:** `ThreadForm`. **Produces:**

```rust
pub struct ThreadCut { pub form: ThreadForm, pub start: f64, pub end: f64 } // ab dem unteren Ende der Wand
/// `wall`: Zylinderfläche mit Radius `form.crest`. Behält die Marken aller übrigen Flächen.
pub fn insert_thread(solid: &Solid, wall: Id<Face>, cut: &ThreadCut, tol: &Tolerance,
    cancel: Option<&AtomicBool>) -> Result<Solid, ThreadFormError>;
```

- [ ] **Step 1: Tests schreiben.** Volumen aus Spec §9.1 je auf 0,02 %, dazu gültig und dicht:
  `bolt_with_chamfer` (1895,960), `part_length` (2156,495, ab beiden Enden), `bolt_on_head` (2270,230),
  `through_hole` (6663,563). Die Wand steht vorher schon auf dem Maß der Spitze. Weiter:
  - `offset_part_has_two_flat_ends`: Länge 10, Versatz 5: zwei Flächen `gewinde:ende` bei 5 und 15.
  - `thread_next_to_a_fillet`: Rundung am Bolzenende und am Kopf: ebenes Ende, Rundung unverändert.
  - `crest_and_shaft_keep_the_wall_tag`: Spitze und glatter Rest tragen die Marke der Wand.
  - `both_walls_of_a_tube`: außen M20, innen M10 im selben Rohr.
  - `cut_at_the_section_height`: Bolzen mit Gewinde, Schnitt genau an der Stirn des Kopfs und am Gewindeende.
  - `edits_after_the_thread`: Kopf anfügen, Fase am freien Kopfrand, Körper verschieben und spiegeln.
- [ ] **Step 2:** Lauf → schlägt fehl.
- [ ] **Step 3: Umsetzen.** Eine Wand ist **glatt**, wenn ihr Rand nur aus zwei vollen Kreisen quer zur Achse
  besteht; sonst `ThreadFormError::Wall` (Task 4 übernimmt). Ende an einer Ebene quer zur Achse: deren
  Schleife bekommt den Umriss. Jedes andere Ende: Kreis in Spitzenbogen und Restbogen teilen, ebene Fläche
  `gewinde:ende` einsetzen. Zum Schluss `validate`; ein ungültiger Körper ist ein Fehler.
- [ ] **Step 4:** Lauf → grün. **Step 5:** Commit `feat(kernel): Gewinde in Bolzen und Loch einsetzen`.

### Task 3: Spätere Schnitte an langen Gewinden

**Files:** Modify `boolean/budget.rs`, `boolean/mod.rs`; Test `planora-kernel/tests/nurbs_budget.rs`,
`planora-kernel/tests/thread_later_cuts.rs`

**Interfaces – Produces:** `pub fn evaluation_limit(freeform_faces: usize) -> u64`; die Konstante
`MAX_FREEFORM_EVALUATIONS` bleibt die Untergrenze.

- [ ] **Step 1: Tests schreiben.** M10x1,5 mit 20 Gängen: längs halbiert, Abflachung bei 0,8 × Spitze, Längsnut
  0,4 × Spitze breit, Querbohrung: je gültig und dicht. `limit_grows_with_the_faces`: bis 8 Freiformflächen
  genau 15 000 000. `cancel_stops_a_long_cut`: Abbruch nach höchstens einer weiteren Prüfstelle.
- [ ] **Step 2:** Lauf → Längsschnitte schlagen mit „Arbeitsgrenze“ fehl.
- [ ] **Step 3: Aufwand senken.** Messen, wo die Auswertungen anfallen (heute etwa 0,55 Mio. je Flanke und
  Ebene). Erst unnötige Arbeit streichen, dann Flächenpaare parallel rechnen; das Ergebnis muss bei jedem
  Lauf gleich sein. Ziel im Release auf diesem Rechner: alle vier Schnitte je unter 10 s (Versuch, mit
  neun weiteren Läufen nebenher: 17 bis 18 s für Halbieren und Abflachen, die Nut wurde bei 60 s Gesamtzeit
  nicht fertig).
- [ ] **Step 4: Grenze anpassen:** `max(15 Mio., Bedarf je Fläche × Zahl der Freiformflächen)`, Bedarf = gemessener
  Höchstwert × 1,5. Alle bisherigen Tests in `nurbs_budget.rs` bleiben unverändert grün.
- [ ] **Step 5:** Lauf → grün. Messwerte in den Dateikopf von `budget.rs`.
- [ ] **Step 6:** Commit `feat(kernel): Arbeitsgrenze wächst mit den Freiformflächen`.

**Haltepunkt:** Bleibt ein Schnitt trotz Step 3 über 30 s, geht die Etappe weiter, aber der Wert kommt mit
Messung in `offene-punkte.md` und in den Abschlussbericht. Dennis entscheidet dann vor dem Merge.

### Task 4: Wand mit vorhandenen Aussparungen

**Files:** Create `thread_form/trimmed.rs`; Modify `thread_form/insert.rs`;
Test `planora-kernel/tests/thread_trimmed.rs`

**Interfaces:** `insert_thread` bleibt gleich und wählt bei nicht glatter Wand diesen Weg.

- [ ] **Step 1: Tests schreiben:** Querloch Ø 3 vorher (1835,041), Nut vorher (1841,165), je auf 0,05 %; Querloch
  in der Gewindebohrung; Nut nur über einen Teil der Länge; zwei Querlöcher; Bolzen, dem längs die Hälfte
  fehlt. `unsolvable_cutout_names_the_reason`: `Trim` mit Text, Körper unverändert.
- [ ] **Step 2:** Lauf → schlägt mit `Wall` fehl.
- [ ] **Step 3: Umsetzen, innen** (Versuch: 12 von 12 Fällen). Lochwand mit `edit_faces` auf 0,95 × Spitze stellen,
  dann den Gewindekern abziehen: `thread_body` mit den Radien der Lochseite (Kern klein = `minor`, groß =
  `major`). An freien Stirnen 0,3 Steigungen überstehen lassen, im Material genau am Ende aufhören. Der glatte
  Rest der Wand kommt dabei wieder auf das Maß der Spitze.
- [ ] **Step 4: Umsetzen, außen.** Reihenfolge aus dem Versuch (Teile 1 bis 3: 6 von 6 Fällen; Teil 4 mit
  ebenem Kopf an 5 Größen):
  1. Aussparung = Zylinder mit 1,05 × Spitze minus Körper, dessen Wand mit `edit_faces` auf 1,05 × Spitze steht.
  2. Gewindekörper an beiden Enden um 0,3 Steigungen länger bauen, Aussparung um eine Steigung länger.
  3. Aussparung abziehen, dann mit einer Platte die Enden eben auf Länge schneiden.
  4. Mit dem übrigen Körper vereinigen (ebener Kontakt), Marken wie in Task 2.
- [ ] **Step 5:** Lauf → grün. **Step 6:** Commit `feat(kernel): Gewinde an Wänden mit Querloch oder Nut`.

### Task 5: Schritte „Gewinde“ und „Bohrung“

**Files:** Create `planora-feature/src/modeled_thread.rs`; Modify `thread.rs`, `hole.rs`, `hole_bodies.rs`,
`cosmetic_thread.rs`; Test `planora-feature/tests/modeled_threads.rs`

**Interfaces – Consumes:** `insert_thread`. **Produces:** Feld `modeled: bool` in `ThreadFeature` und in
`HoleTap::Tapped { thread, range, modeled }`;
`pub(crate) fn form_of(spec: &ThreadSpec, internal: bool) -> ThreadForm`.

- [ ] **Step 1: Tests schreiben**
  - `thread_step_cuts_real_turns`: Bolzen Ø 10 und Ø 12 mit M10x1,5: beide 1897,398.
  - `tapped_hole_matches_fusion`: Platte und Bohrung aus Spec §9.1: 7168,983.
  - `modeled_thread_has_no_line`: `cosmetic_threads` liefert für ihn nichts, für kosmetische wie bisher.
  - `switching_keeps_references`: Skizze auf der Stirn, Fase an der Stirn des Kopfs und ein zweites
    kosmetisches Gewinde überleben Aus- und Einschalten.
  - `hole_pattern_of_modeled_threads`: vier Punkte in einer Skizze, ein Punkt mit Querloch; scheitert nur
    einer, ist das eine Warnung mit der Zahl, wie bei nicht geschnittenen Bohrungen.
  - `modeled_step_of_two_walls`: scheitert eine der gewählten Flächen, ist der ganze Schritt ein Fehler.
  - `too_many_turns_is_an_error`, `pipe_thread_uses_55_degrees`.
- [ ] **Step 2:** Lauf → schlägt fehl.
- [ ] **Step 3: Umsetzen.** „Gewinde“: nach `resize` je Wand `insert_thread`, Bereich aus `ThreadFeature::range`.
  „Bohrung“: nach `hole_thread::check` je Bohrung und Körper, Bereich aus `hole_thread::span`. Erst alle
  Wände suchen, dann einsetzen; danach über die Marke neu finden. Fehlertexte `thread-error-modeled-*` nennen
  Grund und Abhilfe („Gewinde vor der Nut anlegen“).
- [ ] **Step 4:** Lauf der ganzen Crate → grün. **Step 5:** Commit `feat(feature): Modellierte Gewinde`.

### Task 6: Dateiformat

**Files:** Modify `planora-project/src/{convert,format}.rs`; Test `planora-project/tests/format_51_modeled.rs`

- [ ] **Step 1: Tests schreiben** nach dem Muster `format_49_thread.rs`: Hin- und Rückweg für beide Schritte;
  Nummer 51 nur bei `modeled = true`; Dateien mit kosmetischem Gewinde bleiben 49 und bytegleich;
  `modeled` in einer Datei unter 51 ist ein Ladefehler mit Grund.
- [ ] **Step 2:** Lauf → schlägt fehl. **Step 3:** `needs_format_51(s: &Snapshot) -> bool`, Feld nur schreiben,
  wenn wahr. **Step 4:** Lauf → grün. **Step 5:** Commit `feat(project): Format 51 für modellierte Gewinde`.

### Task 7: Fenster und Ansicht

**Files:** Modify `thread_choice.rs`, `thread_dialog.rs`, `hole_dialog.rs`, `hole_state.rs`,
`planora-mesh/src/tessellate.rs`, `de.ftl`, `en.ftl`; Test `tests/thread_dialog.rs`, `tests/hole_dialog.rs`,
`planora-mesh/tests/thread_seams.rs`

**Interfaces – Produces:** `pub(crate) fn modeled_row(ui: &mut egui::Ui, on: &mut bool) -> bool`.

- [ ] **Step 1: Tests schreiben**
  - `modeled_is_off_and_can_be_switched` in beiden Fenstern (ersetzt `modeled_is_locked`); OK, Rückgängig,
    Bearbeiten zeigt das Häkchen wieder; Esc hinterlässt nichts.
  - Bei „Gewinde mit Verjüngung“ fehlt das Häkchen, bei „Einfach“ und „Durchgang“ auch.
  - `preview_shows_the_turns_in_the_background`: die Vorschau läuft als `Job`, neue Eingaben brechen sie ab.
  - `seams_are_not_edges`: M10x1,5 mit 20 Gängen: in `edge_lines` keine Kante zwischen zwei Flächen gleicher
    Rolle `gewinde:*` und keine zwischen zwei Spitzenstücken derselben Wand; Schraubenkanten bleiben.
- [ ] **Step 2:** Lauf → schlägt fehl.
- [ ] **Step 3: Umsetzen.** Schlüssel `hole-modeled-later` entfernen. Hinweis am Häkchen: „Echte Gewindegänge im
  Körper. Rechnet länger.“ / „Real thread turns in the body. Takes longer to compute.“ Startwerte merken das
  Häkchen wie die übrigen Felder.
- [ ] **Step 4:** Lauf → grün. **Step 5:** Commit `feat(app): „Modelliert“ in Bohrung und Gewinde`.

### Task 8: Export, Messtest, Doku

**Files:** Test `planora-step/tests/modeled_thread.rs`, `planora-exchange/tests/modeled_thread.rs`,
`planora-feature/tests/modeled_threads.rs`; Modify `docs/funktionen.md`, `docs/superpowers/offene-punkte.md`

- [ ] **Step 1: Tests schreiben.** STEP hin und zurück (M10x1,5, 20 Gänge): Volumen auf 0,001 %, keine
  Warnungen. STL und 3MF: dicht. Schnittansicht und Zeichnungsansicht eines modellierten Bolzens: kein Fehler.
- [ ] **Step 2: Messtest** (Release, wie die übrigen): „Gewinde“ mit 20 Gängen samt Netz unter 3 s; Platte mit 16
  modellierten Bohrungen M6, 10 tief. Grenzwert = erste Messung × 2.
- [ ] **Step 3: Doku.** `funktionen.md`: die Sätze „nur gezeichnet“ und „steht noch grau“ in Bohrung und Gewinde
  ersetzen, Rat „erst Gewinde, dann Nut“ und die Grenze von 200 Gängen nennen. `offene-punkte.md`: Etappe 3
  abschließen, Abweichungen aus Spec §9.1 eintragen. Einen Hinweis für das Wiki an die Session „PlanoraCAD
  Wiki“ im Notizordner ablegen.
- [ ] **Step 4:** Lauf → grün. **Step 5:** Commit `docs: modellierte Gewinde`.

### Task 9: Gesamtprüfung

- [ ] **Step 1:** master einmergen, Formatnummer prüfen, Konflikte lösen.
- [ ] **Step 2:** Durchsicht des ganzen Zweigs durch einen frischen Prüfer, Befunde beheben.
- [ ] **Step 3:** Belegung prüfen und eintragen, dann `tools\pruefung.ps1`, danach mit `-Linux`. WSL aufräumen,
  Belegung freigeben.
- [ ] **Step 4:** Dennis um das Go für den Handtest bitten: Bolzen mit Fase, Mutter, Gewindebohrung, Querloch davor
  und danach, Ein- und Ausschalten, Export als STL.
- [ ] **Step 5:** Notiz, Übergabe in `Sessions/`, Roadmap. Mergen nur auf „bitte mergen“.
