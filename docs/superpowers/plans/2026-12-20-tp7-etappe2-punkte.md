# TP 7 Etappe 2: Konstruktionspunkte – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Konstruktionspunkte wie in Fusion. Dazu gehören sechs Methoden im gemeinsamen Dialog „Konstruktionsgeometrie“ (Typ „Punkt“), ein neues Feature „Punkt“ im Baum und in der Ansicht. Punkte sind als Bezug in Ebenen, Achsen, „Auf Objekt“, „3D-Geometrie einbeziehen“ und Projizieren nutzbar.

**Architecture:**
- Die Rechnung liegt rein in einem neuen Modul `planora-feature/src/points.rs` (`PointDef`, `PointFeature`, `compute_point`), nach dem Vorbild von `axes.rs`.
- `FeatureKind::Point` und `FeatureResult.point: Option<DVec3>` laufen wie Achsen durch Verlauf, Neuberechnung und Snapshot (damit auch Datei und Rückgängig).
- `PointRef::Construction(FeatureId)` macht Punkte überall zum Bezug, wo heute Ecken und Skizzenpunkte gehen. Die Platzhalter `IncludeRef::ConstructionPoint` und `CurveSource::ConstructionPoint` werden angeschlossen.
- In der App kommt ein `PointDialog` (`point_dialog.rs`) als dritter Körper in `ConstructDialog`.
- In der Ansicht kommen `Pick::Point(FeatureId)`, ein Punktsymbol über die Striche und ein Filterschalter dazu.
- Die Datei bekommt Format 39, nur wenn ein Dokument Punkte oder Punktbezüge enthält.

**Tech Stack:** Rust, egui/eframe, serde, cargo-nextest, Fluent (`.ftl`).

**Spec:** `docs/superpowers/specs/2026-12-19-tp7-konstruieren-design.md`, Abschnitte 4, 6, 8–10. E3 ist nicht in diesem Plan. Code-Karte des Ausgangsstands: f0118bd0 (master nach E1).

## Global Constraints

- **Wie Fusion:** Verhalten, Namen und Dialoge wie Autodesk Fusion. Abweichungen nur mit Begründung in Spec und `docs/superpowers/offene-punkte.md`.
- **Texte:** nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Namen wie in der deutschen und englischen Fusion. Featurenamen „Punkt 1“, „Punkt 2“ … wie „Achse 1“ (`add_feature_with`/`next_name`).
- **Tasten:** Neue Aktionen ohne Vorgabetaste, in den Einstellungen belegbar. Vorhandene Kennungen `konstruieren.*` bleiben unverändert.
- **Dateiformat:** Alte Dateien (bis 38) werden bytegleich geschrieben.
  - Format 39 nur, wenn das Dokument ein Feature `Point` oder irgendwo einen `PointRef::Construction` / `IncludeRef::ConstructionPoint` / `CurveSource::ConstructionPoint` mit echtem Feature enthält.
  - Reihenfolge der Prüfungen: 39 → 38 → 37 → 36. „Zu neu“ ist dann 40.
- **Rückgängig:** Ein Befehl ist ein Rückgängig-Schritt. Abbruch (Esc, Rechtsklick, Werkzeugwechsel, Abbrechen, ✕) hinterlässt nichts.
- **Bezüge:**
  - Ein Punkt als Eingabe von Ebene, Achse oder Punkt ist ein **harter** Bezug, wie `AxisRef::Construction`.
  - In Einbeziehen/Projizieren ist er **schwach** (`weak_dependencies`). Das Löschen des Punkts löscht die Skizze nicht; die Kurve bleibt mit Warnung stehen.
- **Dialoge:** Der Punkt nutzt den Rahmen „Konstruktionsgeometrie“ (`dock_key("construct")`), kein eigenes Fenster. Dialog-Closures leeren außen angelegte Listen am Anfang.
- **Bearbeiten:** Beim Bearbeiten blendet die Ansicht den alten Punkt aus (`AppState::construct_editing`, wie bei Ebene/Achse).
- **Code-Regeln:**
  - Kommentare deutsch.
  - Keine Farb-Literale (Farben aus dem Thema).
  - Kein Autodesk-Material.
  - Neue Testdatei → `python tools/bundle-tests.py`.
- **Git:** Commits mit `git -c user.email=info@dennis-guse.de commit`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Nicht pushen, nicht mergen.
- **Fusion:** Fusion-Dokumente nie speichern. In Fusion nur über die API bauen und lesen, nie Befehle per `execute()` starten oder beenden (Abstürze in E1, siehe Abgleich-Datei Abschnitt 8).

## Review Focus

1. **Gelöschter Punkt als Bezug:** Ein Punkt wird gelöscht oder unterdrückt, den eine „Ebene durch drei Punkte“ nutzt. Erwartet: Fehler am Feature mit Namen, Abhängige werden übersprungen, keine Panik. → Test in Task 3.
2. **Unlösbare Lage:**
   - Drei Ebenen, von denen zwei parallel sind;
   - Kante parallel zur Ebene;
   - zwei parallele Kanten.

   Erwartet: Fehlermeldung am Feature, kein NaN in der Ansicht. → Tests in Task 2.
3. **Alte Dateien:**
   - Eine Datei im Format 38 mit Ebenen und Achsen wird bytegleich gespeichert.
   - Ein Dokument mit Punkt wird zu 39.
   - Eine 39-Datei mit unbekanntem Inhalt wird mit Meldung abgewiesen.

   → Tests in Task 4.
4. **Einbezogener Punkt gelöscht:** Ein Punkt ist in eine Skizze einbezogen und wird dann gelöscht. Erwartet: Die Skizze bleibt, die einbezogene Kurve bleibt mit Warnung „verlorene Projektion“. → Test in Task 7.
5. **Bearbeiten ohne Änderung:** Einen Punkt bearbeiten und ohne Änderung mit OK schließen. Erwartet: kein Rückgängig-Schritt, und der Punkt ist danach wieder sichtbar. → Test in Task 6.

---

### Task 1: Fusion-Abgleich (nur API)

Ohne Produktcode. Die Ergebnisse kommen als neuer Abschnitt „E2: Punkte“ in `docs/superpowers/specs/2026-12-19-tp7-fusion-abgleich.md`.

Arbeitsweise:
- Über `mcp__Autodesk_Fusion__*` ein neues, ungespeichertes Dokument anlegen.
- Ein Skript je Aufruf, kurz halten.
- Nie `execute()` und nie `terminateActiveCommand()`.

- [ ] **Step 1:** Namen ablesen. Deutsche Namen und Tooltips der sechs Punkt-Befehle über `ui.commandDefinitions` lesen (nur `name`, kein Start). Gesucht sind die IDs, die mit `ConstructionPoint` beginnen. Die englischen Namen aus der Fusion-Hilfe ergänzen, falls die Oberfläche deutsch ist.
- [ ] **Step 2:** Testkörper bauen. Einen Quader 40×30×20 und einen Zylinder (Radius 10) bauen, dazu eine Skizze mit Kreis und Linie. Danach mit `constructionPoints.createInput()` für jede API-Methode einen Punkt anlegen und `point.geometry` ablesen:
  - `setByPoint` (Ecke, Skizzenpunkt, Konstruktionspunkt)
  - `setByTwoEdges` (sich schneidende Kanten **und** windschiefe Kanten: Fehler oder Mittelpunkt?)
  - `setByThreePlanes`
  - `setByCenter` (Kreiskante, Skizzenkreis, Kugelfläche, Torusfläche)
  - `setByEdgePlane` (auch Schnitt außerhalb der Kante: in Verlängerung?)
  - eine Methode für „Entlang Pfad“, falls die API sie hat
- [ ] **Step 3:** Klären, was `setByPoint` annimmt. Akzeptiert die Methode Kantenmitten oder Flächenmitten (Spec 6 nennt Fangpunkte)? Laut API-Doku nimmt sie nur Ecke, Skizzenpunkt und Konstruktionspunkt. Gilt das, nimmt E2 nur diese drei. Fangpunkte (Kanten- und Flächenmitten) wandern zum UCS in E3. Das kommt in Spec 6 und in `offene-punkte.md`.
- [ ] **Step 4:** Ergebnisse für Task 2 übernehmen. Für jede Methode einen Testfall mit Eingabe und erwarteter Lage (auf 1e-6) in die Abgleich-Datei schreiben; Task 2 übernimmt sie als Tests. Was nicht messbar war, steht dort und in `offene-punkte.md`.
- [ ] **Step 5:** Commit `TP 7 E2: Fusion-Abgleich Punkte`.

Bricht die Fusion-Verbindung ab, wird nicht neu versucht. Dann nach der Hilfe bauen und die Lücke vermerken (Spec 10).

### Task 2: Modell – `points.rs` und `FeatureKind::Point`

**Files:**
- Create: `crates/planora-feature/src/points.rs`
- Modify: `model.rs`, `compute.rs`, `recompute.rs`, `lib.rs` (Export); dazu die Stellen, die `FeatureKind::Axis` erschöpfend abfragen
- Test: `crates/planora-feature/tests/points.rs`

**Interfaces – Produces:**
- `pub enum PointDef`:
  - `AtPoint(PointRef)`
  - `TwoEdges(AxisRef, AxisRef)`
  - `ThreePlanes([PlaneBase; 3])`
  - `Center(CenterRef)`
  - `EdgePlane(AxisRef, PlaneBase)`
  - `AlongPath { path, mode, value }`: Pfad- und Modus-Typen **dieselben wie bei `PlaneDef::AlongPath`**, ohne neue Typen.
- `pub enum CenterRef { Edge(EdgeRef), SketchCurve { sketch: FeatureId, curve: CurveId }, Face(FaceRef) }`. Die Varianten haben dieselben Ref-Typen wie in `planes.rs`.
- `pub struct PointFeature { pub def: PointDef }`
- `FeatureKind::Point(PointFeature)`, `FeatureResult.point: Option<DVec3>`, `Document::point_pos(id) -> Option<DVec3>` (Muster: `axis_line`).
- `pub(crate) fn path_point(...) -> Result<(DVec3, DVec3), …>`: Punkt und Tangente. Wird aus `along_path_frame` (`planes.rs`) herausgelöst; die Ebene nutzt es danach selbst.
- Fehlerschlüssel `point-error-*` in de/en.

- [ ] **Step 1:** Tests schreiben. Je Methode die Fälle aus Task 1 als Tests (Lage auf 1e-6). Dazu die Fehlerfälle:
  - zwei parallele Kanten;
  - drei Ebenen ohne einen Schnittpunkt;
  - Kante parallel zur Ebene;
  - `Center` auf einer geraden Kante;
  - Pfad der Länge 0.

  Abhängigkeiten: `dependencies()` nennt die Quellfeatures, und `reads_bodies` ist wie bei Achsen.
- [ ] **Step 2:** Prüfen, dass die Tests fehlschlagen: `cargo nextest run -p planora-feature -E 'test(/^points::/)'`.
- [ ] **Step 3:** Umsetzen.
  - Schnitt dreier Ebenen: `p = (d1 (n2×n3) + d2 (n3×n1) + d3 (n1×n2)) / (n1·(n2×n3))`. Liegt der Betrag des Nenners unter `1e-9`, gibt es einen Fehler.
  - Gerade mit Ebene: eine lokale Hilfsfunktion; der Schnitt in Verlängerung gilt, wenn Fusion das so tut (Task 1).
  - Zwei Kanten: Schnitt bzw. das Ergebnis aus Task 1 für windschiefe Kanten.
  - Den Ordner „Konstruktion“ und die Namen wie bei Achsen.
- [ ] **Step 4:** Tests grün; `cargo clippy -p planora-feature -- -D warnings`.
- [ ] **Step 5:** Commit.

### Task 3: Punkte als Bezug im Modell

**Files:**
- Modify:
  - `planes.rs`: `PointRef`, `dependencies`, `resolve_point`, `reads_bodies`
  - `axes.rs`
  - `include.rs`: Zeile ~376
  - `surface_project.rs`: Zeile ~718
  - `model.rs`: `IncludeRef`
- Test: `crates/planora-feature/tests/points_as_refs.rs`

**Interfaces:**
- `PointRef::Construction(FeatureId)`: Löst sich über `Document::point_pos` auf, ist ein harter Bezug und zählt nicht als Körperlesen.
- `IncludeRef::ConstructionPoint` und `CurveSource::ConstructionPoint` liefern die Lage des Punkts (statt `None`). Bezug schwach. Ist der Punkt weg, gilt eine verlorene Projektion: Die Kurve bleibt, Warnung am Feature.

- [ ] **Step 1:** Tests:
  - Ebene durch drei Punkte aus drei Konstruktionspunkten.
  - Achse durch zwei Punkte.
  - Versatzebene „Auf Objekt“ mit Konstruktionspunkt.
  - Gelöschter Punkt → Fehler am abhängigen Feature (Review Focus 1).
  - Einbezogener Punkt: Lage stimmt; nach Löschen eine Warnung, die Skizze bleibt (Review Focus 4, Modellseite).
- [ ] **Step 2:** Prüfen, dass die Tests fehlschlagen.
- [ ] **Step 3:** Umsetzen. Die Tests, die den Platzhalter festnageln (laut Code-Karte sechs Stück, u. a. `sketch_include_3d.rs:308`, `lost_projections_dialog.rs:865`), werden auf das neue Verhalten umgestellt, nicht gelöscht.
- [ ] **Step 4:** Tests grün, clippy.
- [ ] **Step 5:** Commit.

### Task 4: Dateiformat 39

**Files:** `crates/planora-project/src/convert.rs`, `format.rs`; Tests in `crates/planora-project/tests/`.

**Interfaces:**
- DTO für das Feature Punkt mit deutschen Schlüsseln wie die anderen, z. B. `"punkt"`, Methode `"an_scheitelpunkt"` usw. Die Namen vergibt der Implementierer im Stil der Ebenen-DTOs.
- `PunktDto` bekommt die Variante Konstruktion.
- `needs_format_39`, `FORMAT_VERSION = 39`, Lese-Sperre für 39-Inhalte in älteren Formaten (Muster: die 38-Sperre).
- Neuer Schlüssel `proj-l-points` für die Meldung.

- [ ] **Step 1:** Tests:
  - Rundlauf je Methode und je Bezugsart.
  - Datei 38 mit Ebenen/Achsen → bytegleich und bleibt 38.
  - Dokument mit Punkt → 39.
  - Datei, die „38“ sagt, aber Punkte enthält → abgewiesen.
  - Format 40 → „zu neu“.

  Die Tests, die heute `FORMAT_VERSION == 38` prüfen (laut Code-Karte 27 Dateien), auf 39 umstellen, wo sie „neuestes Format“ meinen. Wo sie „Ebenen brauchen 38“ meinen, bleiben sie bei 38.
- [ ] **Step 2:** Prüfen, dass die Tests fehlschlagen; umsetzen; Tests grün.
- [ ] **Step 3:** Commit.

### Task 5: Ansicht, Auswahl, Baum

**Files:**
- `planora-render` `scene.rs`: `Pick::Point`
- `planora-app`:
  - `state.rs`: `point_markers` o. ä. nach dem Muster `axis_segments`, Filter `construct_editing`, Hervorhebung
  - `sketch_view.rs`: Striche, Treffer
  - `select_filter.rs`: Schalter „Punkte“
  - `browser.rs`, `icons.rs`, Eigenschaften
  - alle erschöpfenden `match Pick`-Stellen

**Interfaces:**
- `Pick::Point(FeatureId)`, `PickFilter.points: bool`.
- `AppState::point_markers() -> Vec<(FeatureId, DVec3, bool /*hervorgehoben*/)>`: ohne ausgeblendete, unterdrückte, zurückgerollte und `construct_editing`.
- Symbol in Bildschirmgröße: kleiner Kreis mit Mittelpunkt, Farbe wie Konstruktionsachsen aus dem Thema, hervorgehoben in der Hervorhebungsfarbe.
- Treffer im Umkreis wie `Pick::Vertex` (8 px).

- [ ] **Step 1:** Tests:
  - `point_markers` lässt ausgeblendete und bearbeitete weg.
  - `pick_with` liefert `Pick::Point` nahe dem Symbol und nicht bei ausgeschaltetem Filter.
  - Baum: „Punkt 1“ im Ordner „Konstruktion“, Auge, Umbenennen, Löschen ist ein Schritt.
  - Eigenschaften zeigen Methode und Eingaben.
  - Auswahlliste (TP 8) und Fensterwahl nehmen Punkte auf, wenn der Filter es erlaubt.
- [ ] **Step 2:** Prüfen, dass die Tests fehlschlagen; umsetzen; Tests grün, clippy.
- [ ] **Step 3:** Commit.

### Task 6: Dialog – Typ „Punkt“

**Files:**
- Create: `crates/planora-app/src/point_dialog.rs`
- Modify:
  - `construct_dialog.rs`: `Body::Point`, `ConstructType::Point`, `ConstructMethod::Point(PointCommand)`, `methods()`, `editing()`, `set_method` beim Typwechsel nur beim Anlegen
  - `plane_dialog.rs`:
    - `SlotKind`: neuer Slot „Mittelpunkt-Objekt“ für Kreiskante, Skizzenkreis, Kugel- und Torusfläche;
    - `convert_raw`: Arm für `Pick::Point` bei Punktfeldern, nach dem Muster des Arms für `Pick::Axis`;
    - `uses_later_geometry`: `Construction(id)` später als das bearbeitete Feature heißt nicht wählbar.
  - `axis_dialog.rs`: Punktfelder nehmen `Pick::Point`
  - `workspace.rs`: `ConstructDialog::edit` für Punkte
- Test: `crates/planora-app/tests/point_dialog.rs`; `construct_dialog.rs`-Tests anpassen (Typliste Ebene/Achse/Punkt, `cancel_leaves_nothing` mit zwei Punktmethoden)

**Interfaces:** `pub enum PointCommand { AtPoint, TwoEdges, ThreePlanes, Center, EdgePlane, AlongPath }` mit `label()` und `slots()`. Die Felder sind wie in Fusion (Task 1); „Entlang Pfad“ hat dieselben Felder wie die Ebene entlang Pfad.

- [ ] **Step 1:** Tests:
  - Je Methode anlegen, ergibt einen Schritt.
  - Bearbeiten stellt alle Felder wieder her.
  - OK ohne Änderung ergibt keinen Schritt, und der Punkt ist danach wieder sichtbar (Review Focus 5).
  - Methodenwechsel beim Bearbeiten ist ein Schritt.
  - Abbrechen hinterlässt nichts.
  - Typwechsel beim Anlegen behält passende Felder (`keep_slots`).
  - Ein Konstruktionspunkt füllt das Punktfeld von „Ebene durch drei Punkte“ und „Achse durch zwei Punkte“.
  - Ein späterer Punkt ist beim Bearbeiten nicht wählbar.
- [ ] **Step 2:** Prüfen, dass die Tests fehlschlagen; umsetzen; Tests grün, clippy.
- [ ] **Step 3:** Commit.

### Task 7: Einbeziehen und Projizieren

**Files:**
- `sketch_view.rs`: `include_pick`, ein Arm für `Pick::Point`
- `state.rs`:
  - die Fehlermeldung `sketch-include-construction-point` bei ~6711 entfernen; der Schlüssel fällt weg, wenn er sonst nicht genutzt wird;
  - `relink_pickable` bei ~8044
- `surface_project_dialog.rs`

- [ ] **Step 1:** Tests:
  - „3D-Geometrie einbeziehen“ mit einem Konstruktionspunkt legt einen Skizzenpunkt an seiner Lage an.
  - Projizieren ebenso.
  - Punkt verschieben (Bearbeiten), die Projektion folgt.
  - Punkt löschen: Die Skizze bleibt, die Warnung kommt, und der Dialog „Verlorene Projektionen“ zeigt den Namen (Review Focus 4).
- [ ] **Step 2:** Prüfen, dass die Tests fehlschlagen; umsetzen; Tests grün, clippy.
- [ ] **Step 3:** Commit.

### Task 8: Menü, Tasten, Symbole, Texte

**Files:**
- `app.rs`: `construct_menu`, `CONSTRUCT_MENU_ORDER`
- `commands.rs`, `keymap/defaults.rs`, `icons.rs`
- `de.ftl`, `en.ftl`
- Tests: `axis_dialog.rs` (Menülänge 14 → 20), `keymap_model.rs`, `icons.rs`

- [ ] **Step 1:** Test `construct_menu_order_matches_fusion` erweitern. Die Reihenfolge ist 8 Ebenen, Trenner, 6 Achsen, Trenner, 6 Punkte, mit den Namen aus Task 1. Die neuen Aktionen `konstruieren.punkt.*` haben keine Vorgabetaste und sind in den Einstellungen belegbar.
- [ ] **Step 2:** Umsetzen.
  - Eigene Symbole für die sechs Methoden und für das Feature, im Stil der vorhandenen Symbole; kein Autodesk-Material.
  - Alle Texte in de und en.
- [ ] **Step 3:** Tests grün, clippy; Commit.

### Task 9: Doku

- [ ] **Step 1:** Doku nachführen.
  - In `offene-punkte.md` einen Abschnitt „TP 7 E2“: Abweichungen, Lücken im Fusion-Abgleich, Entscheidungen ohne Fusion-Beleg.
  - In Spec 6 den Stand aus Task 1 eintragen, besonders die Fangpunkte → E3.
  - Kommentare prüfen.
- [ ] **Step 2:** Commit. Die Zeilen für `CLAUDE.md` (Architektur: `points.rs`, `point_dialog.rs`, Format 39) erst beim Merge im Hauptordner eintragen; die Datei ist nicht im Git.

Danach folgen die Prüfung des ganzen Zweigs und die vollen Läufe (`tools\pruefung.ps1`, dann `-Linux`). Danach die WSL aufräumen. Den Handtest gibt es nur nach Dennis' Go, den Merge nur auf „bitte mergen“.
