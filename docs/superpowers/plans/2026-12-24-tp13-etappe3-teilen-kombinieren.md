# TP 13 Etappe 3: Teilen und Kombinieren - Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** am 2026-12-24 von Dennis freigegeben, mit den sechs Abweichungen unten.

**Goal:** Körper teilen, Fläche teilen, Silhouette teilen und Kombinieren mit mehreren Werkzeugkörpern samt „Behalten“, je ein Schritt in der Zeitleiste, mit denselben Ergebnissen wie Fusion.

**Architecture:** Körper teilen rechnet mit den vorhandenen Booleschen Operationen: Aus dem Werkzeug wird ein Hilfskörper, die Stücke sind Schnittmenge und Differenz. Fläche teilen prägt Schnittkurven nur in die gewählten Flächen (`split_face`) und näht neu (`sew`). Silhouette bestimmt eine Trennebene und nutzt danach die beiden anderen Wege. Kombinieren läuft über das vorhandene `combine.rs`.

**Tech Stack:** Rust-Workspace, egui/eframe mit wgpu, cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-23-tp13-direkt-aendern-design.md` (§7, §7.2, §9 „Nachmessung zu Etappe 3“)

**Ausführung:** in dieser Session (Native) wie Etappe 1 und 2; unabhängige Prüfung nach Task 4 und am Ende.

## Global Constraints

- Verhalten, Namen und Vorgaben wie Fusion; Abweichungen in Spec und `docs/superpowers/offene-punkte.md`.
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Kommentare deutsch.
- Alte Dateien bleiben bytegleich. Neue Nummer ist 46, nur geschrieben, wenn ein neuer Schritt im Dokument steht. Kommen TP 9 oder TP 11 vorher nach `master`: nächste freie.
- `FeatureKind::Boolean` bleibt in Datei, Berechnung und Kennungen unverändert.
- Ein Befehl = ein Rückgängig-Schritt.
- `boolean/` und `blend/` nur sichtbar machen oder herausziehen, nicht umschreiben. Alle vorhandenen Tests bleiben grün.
- Freiformflächen: nie ein halber Körper. Geht es nicht, Meldung am Schritt.
- Gemeinsame Dateien (`model.rs`, `compute.rs`, `app.rs`, `commands.rs`, `command_catalog.rs`, `.ftl`) klein ändern; TP 9 und TP 11 arbeiten parallel.
- Neue Testdatei → `python tools/bundle-tests.py`; `cargo fmt -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`.
- Neue Fenster brauchen `.dock_key(…)` aus `detach::DIALOG_KEYS`; alle Befehle stehen im Befehlskatalog und sind mit Tasten belegbar.
- Vor Fusion und vor jedem Volltest die Belegungslisten im gemeinsamen Notizordner prüfen und eintragen.
- Jeder Task endet mit einem Commit und einer Vault-Notiz.

## Review Focus

1. Eine geteilte Fläche übersteht spätere Schritte: Extrusion mit Verbinden, Verrunden und Kombinieren daneben dürfen sie nicht wieder verschmelzen (Task 2 und 5).
2. Eine Formel verschiebt die Trennebene so, dass aus zwei Stücken drei oder keins wird und wieder zurück: Spätere Schritte hängen weiter am richtigen Körper (Task 5).
3. Das Werkzeug liegt genau auf einer Fläche, Kante oder Ecke des Ziels: keine Splitter, sondern Fehler oder unverändert wie gemessen (Task 1 und 2).
4. Die Skizze des Werkzeugs wird gelöscht oder unterdrückt: Fehler am Schritt, kein falscher Körper (Task 5).
5. Ein Werkzeugkörper mit „Behalten“ wird später geändert: Das Ziel rechnet neu, der Werkzeugkörper behält seine Kennung (Task 5).

## Was bewusst anders ist als in Fusion

1. **S4, S7 „Nur Flächen“:** Fusion scheitert dort. PlanoraCAD teilt an derselben Ebene, die Fusion beim Volumen nimmt.
2. **S11 „Schalenkörper“ an offenen Kisten:** Fusion baut einen Falz von 1 mm. PlanoraCAD meldet, dass das noch nicht geht. Am geschlossenen Hohlkörper geht es.
3. **Freiformflächen** als Werkzeug (Fläche) und als zu teilende Fläche: Meldung. Splines in Skizzen gehen als Werkzeug beim Körperteilen (P17).
4. **Nächster Punkt am Zylinder (Q11c, Q17b):** Fusion lehnt manche Kurven ab, ohne erkennbare Regel. PlanoraCAD lotet sie auf die Fläche.
5. **Reihenfolge der neuen Körper** im Browser: nach Größe wie bisher bei Extrusionen; Fusion hat keine feste Regel (P3, P25). Beim Teilen stimmt mit Fusion überein, welches Stück den Platz behält. Beim Kombinieren behält ihn das größte Stück; Fusion nahm in C4 das kleinere, ohne erkennbare Regel.
6. **„Neue Komponente“** beim Kombinieren fehlt bis TP 17.

## Dateien

| Datei | Aufgabe |
|---|---|
| `planora-kernel/src/face_ops/cutter.rs` (neu) | Werkzeug → Hilfskörper, Verlängern |
| `planora-kernel/src/face_ops/split_body.rs` (neu) | Körper teilen |
| `planora-kernel/src/face_ops/split_faces.rs` (neu) | Flächen teilen |
| `planora-kernel/src/face_ops/parting.rs` (neu) | Trennebene und Silhouette |
| `planora-feature/src/split.rs` (neu) | Schritte Körper, Fläche und Silhouette teilen |
| `planora-feature/src/combine_step.rs` (neu) | Schritt Kombinieren mit mehreren Werkzeugen |
| `planora-app/src/split_body_dialog.rs`, `split_face_dialog.rs`, `silhouette_dialog.rs`, `combine_dialog.rs` (neu) | Fenster |
| `planora-app/src/tool_picks.rs` (neu) | gemeinsames Auswahlfeld „Trennwerkzeug“ |
| `planora-app/src/boolean_dialog.rs` | entfällt, ersetzt durch `combine_dialog.rs` |

---

### Task 0: Fenster in Fusion ablesen

Ohne Code. Braucht Dennis kurz an der Maus, weil Skripte in Fusion keine Fenster schließen dürfen.

- [ ] **Step 1:** `Fusion-Belegung.md` prüfen und eintragen. Dennis öffnet nacheinander „Kombinieren“, „Körper teilen“, „Fläche teilen“, „Silhouette teilen“ und meldet je „Ist offen“; jedes Fenster mit `activeCommand` lesen, Dennis schließt es mit Esc.
- [ ] **Step 2:** In Spec §7.2 eintragen: Feldnamen, Reihenfolge, Listenwerte, Vorgaben, Menünamen. Klären: Nimmt „Trennwerkzeuge“ mehrere Einträge? Welcher Vorgang ist beim Kombinieren vorgewählt? Ist „Verlängern“ an?
- [ ] **Step 3:** Nimmt das Fenster nur ein Werkzeug, bleibt `tools` im Schritt eine Liste, das Fenster lässt aber nur einen Eintrag zu. Commit, Fusion freigeben.

### Task 1: Körper teilen im Kernel

**Files:** Create `face_ops/cutter.rs`, `face_ops/split_body.rs`; Modify `face_ops/mod.rs`, `face_ops/error.rs`; Test `crates/planora-kernel/tests/split_body.rs`

**Interfaces** – Produces:
```rust
pub enum Cutter<'a> {
    /// Innenseite = Gegenseite von `frame.z`.
    Plane(Frame),
    Face { solid: &'a Solid, face: Id<Face> },
    /// Verbundener Kurvenzug in Weltlage, wird beidseitig entlang `normal` gezogen.
    Sweep { chain: Vec<Seg>, normal: DVec3 },
    Body(&'a Solid),
}
pub struct BodySplit { pub inside: Vec<Solid>, pub outside: Vec<Solid> }
pub fn split_body(solid: &Solid, cutter: &Cutter<'_>, extend: bool, tol: &Tolerance,
    cancel: Option<&AtomicBool>) -> Result<BodySplit, FaceOpError>;
// neue Fehlerarten
FaceOpError::NoIntersection   // „Das Trennwerkzeug schneidet den Körper nicht“
FaceOpError::ToolTooShort     // „Das Trennwerkzeug geht nicht ganz durch. Verlängern einschalten.“
```

**Regel:** Hilfskörper größer als der Hüllquader des Ziels (Zuschlag 10 % der Diagonale): Ebene → Quader auf der Innenseite; Zylinder, Kegel, Kugel, Torus → voller Grundkörper; Kurvenzug → geschlossen als Profil, offen tangential bis hinter den Hüllquader verlängert und dort auf der Innenseite geschlossen (Innenseite nach Spec §7.2), dann `extrude`. `inside` = Schnittmenge, `outside` = Differenz, je über `split_lumps`. Ohne Verlängern gilt der Schnitt nur, wenn jede neue Fläche ganz im unverlängerten Werkzeug liegt. Eine Seite leer → `NoIntersection`.

- [ ] **Step 1:** Failing tests, V je Stück auf 1e-6 relativ, F wo in §9 genannt:
  - `planes`: P1, P3 (9000 innen; 3000, 3000 außen), P20 → `NoIntersection`, P21, P24.
  - `faces`: P2 (innen 1570,7963), P4, P4b → `ToolTooShort`, P19, P19b, P22, P23, P28, P28b → `ToolTooShort`.
  - `curves`: P5, P13, P13b → `ToolTooShort`, P15, P15b, P16, P17 (auf 1e-4), P27.
  - `bodies`: P11, P12 (außen mit Hohlraum, zwei Hüllen).
  - `touching`: Ebene durch eine Quaderkante (45°, berührt nur) → `NoIntersection`; Ebene durch zwei gegenüberliegende Kanten → zweimal 12000.
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^split_body::/)'` → FAIL.
- [ ] **Step 3:** Umsetzen. Selbst kreuzende Kurvenzüge und Freiform-Werkzeugflächen: `Unsupported` mit eigenem Text.
- [ ] **Step 4:** Gleicher Befehl → PASS. Danach alle Kernel-Tests.
- [ ] **Step 5:** Commit.

### Task 2: Fläche teilen im Kernel

**Files:** Create `face_ops/split_faces.rs`; Test `crates/planora-kernel/tests/split_faces.rs`

**Interfaces** – Consumes: `Cutter`. Produces:
```rust
pub enum FaceCutter<'a> {
    Surface { cutter: Cutter<'a>, extend: bool },
    /// Fertige Kurven auf den Flächen (Vektor, nächster Punkt).
    Curves(Vec<Seg>),
}
pub struct FacesSplit { pub solid: Solid, pub changed: usize }
pub fn split_faces(solid: &Solid, faces: &[Id<Face>], cutters: &[FaceCutter<'_>],
    tol: &Tolerance, cancel: Option<&AtomicBool>) -> Result<FacesSplit, FaceOpError>;
```

**Regel:** Je gewählte Fläche alle Schnittkurven sammeln, `split_face` teilen; neue Randpunkte auch in die Kanten der Nachbarflächen eintragen, dann `sew`. Alle Stücke tragen die Marke der alten Fläche. Stücke, die nur in die Fläche hineinragen, ohne sie zu trennen, fallen weg. Kurve auf dem Rand: `changed == 0`, kein Fehler. Kein Kontakt: `NoIntersection`.

**Haltepunkt:** Kommt `sew` mit den zusätzlichen Randpunkten nicht zurecht, ohne dass `boolean/` umgeschrieben werden muss, stoppen und Dennis fragen.

- [ ] **Step 1:** Failing tests; bei jedem Fall V und Oberfläche unverändert, Validator grün:
  - `planes`: Q1, Q7, Q13, Q14 (`changed == 0`), Q15 → `NoIntersection`, Q10, Q10b (nur F).
  - `curves`: Q5, Q5b → `ToolTooShort`, Q6, Q8, Q8b, Q9, Q18.
  - `round`: Q11 (F 5), Q12.
  - `given_curves`: Kreis r 5 fertig auf der Deckfläche → F 7, E 13.
  - `twice`: Ergebnis von Q1 noch einmal mit Ebene x = 20 an den Seiten y teilen → F 14.
  - `survives`: Q1, danach Differenz mit einer Bohrung in der Deckfläche → die geteilten Seiten bleiben geteilt.
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^split_faces::/)'` → FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** PASS, danach alle Kernel-Tests. Schlägt `survives` fehl, weil `merge_same_faces` greift: vorhandene Grenze `tool` dort nutzen, Boolesche Ergebnisse alter Tests nicht ändern.
- [ ] **Step 5:** Commit.

### Task 3: Silhouette im Kernel

**Files:** Create `face_ops/parting.rs`; Test `crates/planora-kernel/tests/parting.rs`

**Interfaces** – Consumes: `split_body`, `split_faces`, `boolean::section::silhouette`. Produces:
```rust
pub enum Parting { Plane(Frame), NotPlanar }   // Frame.z zeigt zur Seite der Blickrichtung
pub fn parting(solid: &Solid, view: DVec3, tol: &Tolerance) -> Result<Parting, FaceOpError>;
pub enum SilhouetteKind { Faces, Shell, Solid }
/// Erstes Stück behält den Platz.
pub fn silhouette_split(solid: &Solid, view: DVec3, kind: SilhouetteKind, tol: &Tolerance,
    cancel: Option<&AtomicBool>) -> Result<Vec<Solid>, FaceOpError>;
FaceOpError::PartingNotPlanar  // „Volumenkörper teilen geht nur mit ebener Trennlinie“
FaceOpError::NoShell           // „Der Körper ist nicht hohl“
```

**Regel (Trennebene):**
1. Feste Linien: Kanten, deren Nachbarflächen entgegengesetzt zur Blickrichtung stehen (n·v wechselt das Vorzeichen), und die Umrisslinien aus `silhouette`. Wände: Flächen mit n·v = 0 überall.
2. Zum Umriss gehört ein Punkt nur, wenn die Gerade durch ihn in Blickrichtung, um 100 × `tol.linear` nach außen gerückt, den Körper nicht trifft. Linien an ihren Schnittpunkten in der Projektion zerlegen, je Stück die Mitte prüfen.
3. Feste Linien nicht auf einer Geraden: Ihre Ebene ist der Kandidat; jede Außenwand muss sie schneiden. Sonst Ebene senkrecht zu v: Höhenbereiche der Außenwände schneiden, feste Linien müssen darin liegen, ohne feste Linie die Mitte.
4. Nichts passt: `NotPlanar`. Liegt die Ebene genau am Rand des Körpers (S3), gibt es sie, sie teilt aber nichts.

**Haltepunkt:** Trifft diese Regel einen der Werte S1 bis S19 nicht, stoppen und Dennis fragen, nicht mit Sonderfällen nachhelfen.

- [ ] **Step 1:** Failing tests:
  - `planes`: Höhe der Trennebene S4 4; S5 2,5; S8 12,5; S13 7,5; S18 16; S19 15; S17 10. S10: Ebene durch zwei gegenüberliegende Kanten. S14, S15, S16 `NotPlanar`; S3 Ebene z = 0.
  - `solids`: R1, R2, R3, S1, S2, S6, S7, S9, S10, S11c, S12, S18 mit V je Stück; erstes Stück liegt in Blickrichtung. S14 → `PartingNotPlanar`, S3 → `NoIntersection`.
  - `faces`: F für R1, R2, R3, S1, S2, S5, S6, S8, S10, S12, S13, S15, S16, S17, S18, S19; S3 und S14 unverändert; Abweichung 1: S4 → F 12 (vier Außenwände), S7 → F 12 (vier Außenwände und die Bohrung), beide mit unverändertem V.
  - `shells`: R1 → `NoShell`; S11b 4512 zweimal; S11 → `Unsupported`.
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^parting::/)'` → FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** PASS, danach alle Kernel-Tests.
- [ ] **Step 5:** Commit.

### Task 4: Schritt „Kombinieren“ mit mehreren Werkzeugen

**Files:** Create `planora-feature/src/combine_step.rs`; Modify `combine.rs` (nur Aufruf), `model.rs`, `compute.rs`, `recompute.rs`, `timeline.rs`, `parts.rs`; Test `crates/planora-feature/tests/combine_step.rs`

**Interfaces** – Consumes: `combine::combine`. Produces:
```rust
pub struct CombineSpec { pub target: BodyRef, pub tools: Vec<BodyRef>, pub op: BoolOp, pub keep_tools: bool }
FeatureKind::Combine(CombineSpec)
```

**Regel:** Ziel ist fester Teilnehmer, Werkzeuge sind die Körper. Ohne Behalten werden sie verbraucht, mit Behalten bleiben Körper und Kennung unberührt. Ergebnisstücke werden eigene Körper; das größte behält den Platz des Ziels. Ausschneiden ohne Berührung: Ziel unverändert, Warnung am Schritt statt Fehler. Doppelte Werkzeuge und Ziel als Werkzeug werden abgewiesen, Netzkörper ebenso.

- [ ] **Step 1:** Failing tests: C (alle sechs Fälle), C1 bis C8 mit V, F und Zahl der Körper; `later_steps_follow_the_target`: Verrunden am Ziel nach dem Kombinieren, danach Werkzeug ändern → Rundung bleibt; `keep_tools_keeps_key`; `old_boolean_unchanged`: ein altes `Boolean` ergibt weiter genau einen Körper.
- [ ] **Step 2:** `cargo nextest run -p planora-feature -E 'test(/^combine_step::/)'` → FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** PASS, danach alle Tests von `planora-feature`.
- [ ] **Step 5:** Commit. Dann **unabhängige Prüfung** von Task 1 bis 4 gegen Spec §7.2 und §9; Funde mit zuerst rotem Test beheben.

### Task 5: Schritte „Teilen“ und Dateiformat

**Files:** Create `planora-feature/src/split.rs`; Modify `model.rs`, `compute.rs`, `recompute.rs`, `timeline.rs`, `planora-project/src/format.rs`, `convert.rs`; Test `crates/planora-feature/tests/split.rs`, `crates/planora-project/tests/split_format.rs`

**Interfaces** – Consumes: Task 1 bis 4, `surface_project::project_to_surface`. Produces:
```rust
pub enum SplitTool { Plane(PlaneBase), Face(FaceRef), Curve { sketch: FeatureId, curve: CurveId }, Body(BodyRef) }
pub struct SplitBodySpec { pub bodies: Vec<BodyRef>, pub tools: Vec<SplitTool>, pub extend: bool }
pub enum FaceSplitKind { Surface { extend: bool }, Vector(DirectionRef), Closest }
pub struct SplitFaceSpec { pub faces: Vec<FacePick>, pub tools: Vec<SplitTool>, pub kind: FaceSplitKind }
pub struct SilhouetteSpec { pub body: BodyRef, pub view: DirectionRef, pub kind: SilhouetteKind }
FeatureKind::{SplitBody(SplitBodySpec), SplitFace(SplitFaceSpec), SilhouetteSplit(SilhouetteSpec)}
```
`DirectionRef` ist der vorhandene Typ aus `planora-feature/src/pull_direction.rs`.

**Regel:** Eine Kurve bringt über `connected_chain` ihren Zug mit. Mehrere Werkzeuge schneiden nacheinander alle Stücke; jedes muss mindestens ein Stück treffen. Den Platz behält das größte Stück der Innenseite, der Rest bekommt Kennungen über `piece_key`. Skizze, Ebene und Werkzeugkörper sind harte Bezüge. Der Werkzeugkörper bleibt stehen.

- [ ] **Step 1:** Failing tests in `split.rs`: P1, P6, P7, P11, P27, Q1, Q19, Q17, S10 über das Dokument; `kept_place` (Verrunden am alten Körper bleibt nach P1 am unteren Stück); `count_changes` (U-Form, Formel für die Ebenenhöhe 10 → 3 → 25 → 10: drei, zwei, Fehler, drei Körper, Bezüge heil); `lost_sketch` (Fehler am Schritt); `split_face_then_join` (Extrusion mit Verbinden daneben, Teilung bleibt); `offset_after_split` („Fläche versetzen“ auf ein Teilstück von Q2 um +5 ändert nur dieses Stück).
- [ ] **Step 2:** Failing tests in `split_format.rs`: alle vier Schritte schreiben und lesen, Nummer 46; Dokument ohne neue Schritte bytegleich wie vorher; „zu neue“ Dateien stehen auf 47.
- [ ] **Step 3:** Beide Dateien laufen lassen → FAIL.
- [ ] **Step 4:** Umsetzen, dazu Name und Symbol in der Zeitleiste („Teilen“, „Fläche trennen“, „Silhouette geteilt“, „Kombinieren“), Eigenschaften, Rückgängig-Texte, Plug-in-Sicht wie bei `OffsetFaces`.
- [ ] **Step 5:** PASS, danach alle Tests von `planora-feature` und `planora-project`. Commit.

### Task 6: Fenster „Kombinieren“

**Files:** Create `combine_dialog.rs`; Delete `boolean_dialog.rs`; Modify `app.rs`, `feature_dialog.rs`, `commands.rs`, `command_catalog.rs`; Test `crates/planora-app/tests/combine_dialog.rs`

**Regel:** Felder und Vorgaben nach Task 0. Klick auf einen Körper füllt erst das Ziel, dann die Werkzeuge; ein zweiter Klick nimmt ihn heraus. Vorschau wie bei „Fläche versetzen“. Die drei Knöpfe Vereinigen, Abziehen und Schneiden sowie ihre Tasten bleiben und wählen den Vorgang vor. Ein altes `Boolean` öffnet sich im selben Fenster und bleibt `Boolean`, solange ein Werkzeug ohne „Behalten“ gewählt ist; sonst wird daraus `Combine`.

- [ ] **Step 1:** Failing tests: Auswahl per Klick und aus dem Browser; Vorauswahl von zwei Körpern (erster = Ziel); „Erzeugen“ gesperrt ohne Werkzeug; Vorschau V 23000 bei C; ein Rückgängig-Schritt; Esc lässt nichts zurück; altes `Boolean` öffnen und unverändert übernehmen → Datei bytegleich.
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(/^combine_dialog::/)'` → FAIL. Umsetzen → PASS.
- [ ] **Step 3:** Alle Tests, die `boolean` nennen, laufen lassen. Commit.

### Task 7: Fenster „Körper teilen“ und „Fläche teilen“

**Files:** Create `tool_picks.rs`, `split_body_dialog.rs`, `split_face_dialog.rs`; Modify `app.rs`, `commands.rs`, `command_catalog.rs`, `detach.rs`, `keymap/`; Test `crates/planora-app/tests/split_dialogs.rs`

**Interfaces** – Produces: `ToolPicks { fn click(&mut self, &AppState, PlaneClick) -> Result<(), Msg>; fn tools(&self) -> &[SplitTool]; fn marks(&self, &AppState) -> Vec<IncludePick> }`

**Regel:** Zwei Auswahlfelder; nach der ersten Wahl bleibt das Feld aktiv, bis das nächste angeklickt wird, außer Task 0 zeigt es anders. „Verlängern“ nur bei Flächenschnitt, das Richtungsfeld nur bei „Entlang Vektor“. Die Vorschau zeigt die Stücke; bei Flächen die neuen Trennlinien. Die Markierung der alten Fläche weicht der Vorschau (`marks_beside_preview`).

- [ ] **Step 1:** Failing tests: P1, P7 und P27 über Klicks; Q1, Q19 und Q17 über Klicks samt Umschalten der Art; Wechsel der Art leert das Werkzeugfeld nicht; Fehlertext bei P13b und Q15 im Fenster, „Erzeugen“ gesperrt; Bearbeiten per Doppelklick in der Zeitleiste; ein Rückgängig-Schritt; Netzkörper und gesperrte Körper abgewiesen; `dialog_dock_keys`.
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(/^split_dialogs::/)'` → FAIL. Umsetzen → PASS.
- [ ] **Step 3:** Commit.

### Task 8: Fenster „Silhouette teilen“

**Files:** Create `silhouette_dialog.rs`; Test in `crates/planora-app/tests/split_dialogs.rs`

- [ ] **Step 1:** Failing tests: Richtung aus Achse, Kante, Fläche und Ebene; R3 in allen drei Vorgängen (F 10; Fehlertext; zweimal 12000); S14 zeigt den Text der ebenen Trennlinie; Bearbeiten und Rückgängig.
- [ ] **Step 2:** FAIL, umsetzen, PASS. Commit.

### Task 9: Doku und Gesamtprüfung

- [ ] **Step 1:** `docs/funktionen.md`, `CHANGELOG.md`, `offene-punkte.md` (sechs Abweichungen), Vault-Notiz.
- [ ] **Step 2:** Unabhängige Gesamtprüfung des Zweigs mit Review Focus; Funde in einer Runde, je zuerst ein roter Test.
- [ ] **Step 3:** `tools\pruefung.ps1`, danach `tools\pruefung.ps1 -Linux`; beide GRUEN.
- [ ] **Step 4:** Handtest nur nach eigenem Go von Dennis. Liste: alle vier Fenster mit Anlegen, Bearbeiten, Rückgängig; Verlängern an und aus; Linienzug; U-Form; Silhouette an Kugel, L-Stufe und gekipptem Zylinder; Behalten; Speichern und Öffnen. Dabei die zwei offenen Korrekturen aus Etappe 2 ansehen (Klick ins Profil, Flimmern).
- [ ] **Step 5:** Mergen auf „bitte mergen“.
