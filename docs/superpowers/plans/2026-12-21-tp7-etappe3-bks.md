# TP 7 Etappe 3: Benutzerkoordinatensystem und Ebenennamen – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Das Benutzerkoordinatensystem (BKS) wie in Fusion, mit Fangpunkt, Achsausrichtung, Winkeln und Versatz; seine Ebenen, Achsen und sein Ursprung sind überall als Bezug nutzbar. Dazu die Namen der Ebenen in der Ansicht und das Menü „Objektsichtbarkeit“.

**Architecture:**
- Die Rechnung liegt rein in `planora-feature/src/ucs.rs`, nach dem Vorbild von `points.rs`. Ergebnis ist ein `Frame` in `FeatureResult.ucs`.
- Kinder sind keine eigenen Features. Jeder Bezugstyp bekommt eine Variante, die BKS und Kind nennt; der Compiler zeigt so alle Stellen.
- Die App bekommt ein eigenes Fenster `ucs_dialog.rs`, Griffe nach dem Muster der Skizzentriade, `Pick`-Arten für das BKS und seine Kinder und Kindzeilen im Baum.
- Namen und Objektsichtbarkeit sind Einstellungen der App, nicht des Dokuments.

**Tech Stack:** Rust, egui/eframe, serde, cargo-nextest, Fluent (`.ftl`).

**Spec:** `docs/superpowers/specs/2026-12-19-tp7-konstruieren-design.md`, Abschnitte 7–10. Messwerte: `docs/superpowers/specs/2026-12-19-tp7-fusion-abgleich.md`, Abschnitt **E3** (Fälle U1–U34); er geht der Spec vor. Ausgangsstand: 90ff2de6.

## Global Constraints

- **Wie Fusion:** Abweichungen nur mit Begründung in Spec und `docs/superpowers/offene-punkte.md`. Kein Autodesk-Material.
- **Texte:** nur `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Befehl „Benutzerkoordinatensystem (BKS)“ / „User Coordinate System (UCS)“. Featurename „Benutzerkoordinatensystem 1“ / „UCS 1“ über `next_name`. Kinder: O, X, Y, Z, XY, XZ, YZ.
- **Tasten:** `konstruieren.bks` und je Schalter der Objektsichtbarkeit eine Aktion, alle ohne Vorgabetaste, belegbar.
- **Dateiformat:** Alte Dateien bytegleich. Die neue Nummer nur, wenn das Dokument ein BKS enthält (Bezüge auf Kinder und ihre Augen gibt es nur dann). Nummer: die nächste freie, also 40, oder 41, falls TP 8 E2 vorher auf master ist. Festgelegt beim Einmergen von master (TP 8 E2, benannte Ansichten = 40): **41**, „zu neu“ ist 42.
- **Rückgängig:** Ein Befehl ist ein Schritt; Abbruch (Esc, Rechtsklick, Werkzeugwechsel, Abbrechen, ✕) hinterlässt nichts.
- **Bezüge:** Ein Kind als Skizzenebene oder als Eingabe von Ebene, Achse, Punkt, BKS, Extrusion, Drehung ist hart. In `copies` einer Skizze ist es schwach (`weak_dependencies`).
- **Verlorener Fangpunkt:** Fehler am Feature, wie bei Ebene, Achse und Punkt in PlanoraCAD. Fusion warnt und behält die Lage; das steht als Abweichung aller Konstruktionsgeometrie in `offene-punkte.md`.
- **XZ:** Die Kinderebenen sind `ucs_frame · StandardPlane::frame()`, also mit PlanoraCADs XZ-Richtung (−Y) wie bei den Grundebenen.
- **Code:** Kommentare deutsch, keine Farb-Literale, neue Testdatei → `python tools/bundle-tests.py`.
- **Git:** `git -c user.email=info@dennis-guse.de commit`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Nicht pushen, nicht mergen.
- **Bauen:** `CARGO_INCREMENTAL=0` (D: ist knapp). Kein App-Start; der Handtest braucht Dennis' Go.

## Review Focus

1. **BKS gelöscht oder unterdrückt, während Skizze, Ebene und Drehung seine Kinder nutzen:** Löschen nimmt die harten Abhängigen mit wie bei Ebenen; Unterdrücken gibt Fehler mit Namen, keine Panik. → Task 2
2. **Fast parallele oder senkrechte Richtung** (`h` springt dort): kein NaN, Achsen immer orthonormal und rechtshändig. → Task 1
3. **Kreisbezug:** Beim Bearbeiten eines BKS dürfen seine eigenen Kinder und spätere Features nicht wählbar sein. → Task 5
4. **Einbezogenes Kind, dessen BKS gelöscht wird:** Die Skizze bleibt, die Kurve bleibt mit Warnung. → Task 7
5. **Objektsichtbarkeit aus:** Ausgeblendetes ist auch nicht anklickbar, aber im Baum wählbar; das Auge im Dokument ändert sich nicht. → Task 9

---

### Task 1: Rechnung – `ucs.rs` und `FeatureKind::Ucs`

**Files:**
- Create: `crates/planora-feature/src/ucs.rs`
- Modify: `model.rs`, `compute.rs`, `recompute.rs`, `formulas.rs`, `face_refs.rs`, `timeline.rs`, `visibility.rs`, `lib.rs`; alle Stellen, die `FeatureKind::Point` erschöpfend abfragen
- Test: `crates/planora-feature/tests/ucs.rs`

**Interfaces – Produces:**
- `enum CurveAt { Start, Middle, End, Center }`
- `enum FaceAt { Center, OnEdge { edge: EdgeRef, at: CurveAt }, AxisStart, AxisMiddle, AxisEnd }` (Achsstellen nur Zylinder und Kegel)
- `enum SnapRef { Point(PointRef), Curve { curve: AxisEdgeRef, at: CurveAt }, Face { face: FaceRef, at: FaceAt }, Profile { sketch: FeatureId, profile: ProfileSel } }` (Profil: Mitte der Fläche)
- `enum DirRef { Axis(AxisRef), Plane(PlaneBase), Revolved(FaceRef) }`
- `struct UcsFeature { snap: SnapRef, z_axis: Option<DirRef>, x_axis: Option<DirRef>, angles: [f64; 3] /* Grad */, offsets: [f64; 3] /* mm */ }`
- `enum UcsPart { Origin, Axis(StdAxis), Plane(StandardPlane) }` mit `UcsPart::ALL` in der Reihenfolge O, X, Y, Z, XY, XZ, YZ
- `Document::ucs_frame(&self, id: FeatureId) -> Option<Frame>`; `None`, wenn der Status nicht `Ok` ist
- `fn hint_dir(z: DVec3, x: DVec3, fallback: DVec3, tol: Tolerance) -> DVec3` (Regel `h`, Abgleich E3.2)
- `fn snap_frame(…) -> Result<Frame, FeatureError>` und `fn compute_ucs(…) -> Result<Frame, FeatureError>`, Parameter wie `compute_point`

- [ ] **Step 1:** Tests für U1–U15 (Grundsystem), U20–U28 (Achsausrichtung) und U30–U34 (Winkel, Versatz) mit den Werten aus dem Abgleich, Toleranz 1e-4. Kanten so wählen, dass ihre Richtung im PlanoraCAD-Kernel der Tabelle entspricht; sonst Vorzeichen aus der Kernelrichtung ableiten und im Test begründen.
- [ ] **Step 2:** Tests für die Randfälle:
  - `hint_dir` für Winkel 0°, 1e-9°, 1e-3°, 90° ± 1e-9°: endlich, Länge 1, senkrecht zu `z`.
  - Mitte an offenem Bogen, Achsstelle an ebener Fläche, Achsausrichtung an nicht gerader Kante: Fehler mit eigenem Schlüssel.
  - Kante Kasten 20 → 35: Der Ursprung folgt.
- [ ] **Step 3:** Tests laufen lassen, Fehlschlag prüfen; umsetzen. Lage = `B · Rx · Ry · Rz`, Versatz entlang der Achsen von `B`. „Mitte“ einer Kurve ist die Hälfte der Bogenlänge. Alle sechs Zahlen sind Formelfelder (`numbers()`/`formulas.rs`).
- [ ] **Step 4:** `cargo nextest run -p planora-feature` und `cargo clippy -p planora-feature --all-targets -- -D warnings` grün; Commit `TP 7 E3: Rechnung des Benutzerkoordinatensystems`.

### Task 2: Kinder als Bezug im Modell

**Files:**
- Modify: `planes.rs`, `axes.rs`, `points.rs`, `model.rs`, `include.rs`, `compute.rs`, `recompute.rs`, `extent.rs`, `extrude_build.rs`, `revolve_build.rs`, `revolve_options.rs`, `spun_profile.rs`, `analyses.rs`, `surface_project.rs`
- Test: `crates/planora-feature/tests/ucs_as_refs.rs`

**Interfaces – Produces:**
- `PlaneBase::Ucs(FeatureId, StandardPlane)`, `SketchPlane::OnUcs(FeatureId, StandardPlane)`, `PlaneId::Ucs(FeatureId, StandardPlane)`
- `AxisRef::Ucs(FeatureId, StdAxis)`, `IncludeRef::UcsAxis(FeatureId, StdAxis)`
- `PointRef::Ucs(FeatureId)`, `IncludeRef::UcsOrigin(FeatureId)`

- [ ] **Step 1:** Tests, je mit einem um X 30° gedrehten BKS an der Ecke (40,30,20):
  - Skizze auf XY, XZ, YZ: Normale nach der Regel „XZ“ oben. Lage des Skizzenursprungs wie bei `OnPlane`.
  - Versatzebene 10 auf XY: Lage (40; 25; 28,66).
  - Punkt aus Z-Achse und Welt-XY: (40; 41,547; 0).
  - Achse durch O und einen Punkt; Drehung um Z; Extrusion „Auf Objekt“ bis XY.
  - Winkel des BKS ändern: Alle folgen.
- [ ] **Step 2:** Tests zu Review Focus 1: Löschen und Unterdrücken des BKS; BKS hinter seinen Abhängigen in der Zeitachse wird abgelehnt wie bei Ebenen.
- [ ] **Step 3:** Einbeziehen: O gibt einen Punkt, X eine Linie, XY das Rechteck wie bei einer Konstruktionsebene. BKS löschen: Kurve bleibt mit Warnung.
- [ ] **Step 4:** Umsetzen, Tests und clippy grün; Commit.

### Task 3: Dateiformat

**Files:**
- Modify: `crates/planora-project/src/format.rs`, `convert.rs`
- Test: `crates/planora-project/tests/format_41_ucs.rs`, Probedatei nach dem Muster `probe_format38/`; bestehende Tests, die „zu neu“ prüfen

- [ ] **Step 1:** Tests:
  - Eine 39-Datei mit Ebenen, Achsen und Punkten wird bytegleich geschrieben.
  - Rundlauf für jede `SnapRef`-, `FaceAt`-, `CurveAt`- und `DirRef`-Variante, mit Formeln, und für jede Bezugsvariante aus Task 2.
  - Augen der Kinder (Task 4) im Rundlauf; Dokument ohne BKS bleibt bei der alten Nummer.
  - Kaputte Datei: Bezug auf ein Feature, das kein BKS ist, unbekanntes Kind, nicht endliche Zahl. Erwartet: Meldung, keine Panik.
- [ ] **Step 2:** Umsetzen. `Visibility` bekommt `ucs_parts: BTreeSet<(FeatureId, UcsPart)>` = eingeschaltete Kinder; `pruned_visibility` entfernt Verweise auf fehlende BKS. Tests und clippy grün; Commit.

### Task 4: Ansicht, Auswahl, Baum

**Files:**
- Modify: `planora-render/src/scene.rs`, `sketch_view.rs`, `state.rs`, `select_filter.rs`, `selection_sets.rs`, `window_select.rs`, `browser.rs`, `history_bar/model.rs`, `measure_target.rs`
- Test: `crates/planora-app/tests/ucs_state.rs`

**Interfaces – Produces:**
- `Pick::Ucs(FeatureId)` und `Pick::UcsPart(FeatureId, UcsPart)`
- `PickFilter.ucs: bool`; Kinder laufen über die vorhandenen Schalter `planes`, `axes`, `points`
- `fn ucs_strokes(state: &AppState, view: &StrokeView, out: &mut Vec<StrokeVertex>)`

- [ ] **Step 1:** Tests:
  - Ein sichtbares BKS zeichnet drei Pfeile in Bildschirmgröße, Achsfarben aus dem Thema wie die Skizzentriade; Kinder zeichnet es nicht.
  - Kind-Auge an: Ebene, Achse oder Punkt erscheint, gezeichnet wie die eigene Konstruktionsgeometrie, und ist wählbar. BKS-Auge aus: alles weg, das Kind-Auge bleibt an.
  - Klick auf den Pfeil gibt `Pick::Ucs`. Reihenfolge am selben Ort: Punkt, BKS-Ursprung, Ecke, dann wie bisher.
- [ ] **Step 2:** Baum: Zeile unter „Konstruktion“, aufklappbar, sieben Kindzeilen mit Auge, ohne Umbenennen und Löschen. „Skizze erstellen“ im Kontextmenü von XY, XZ, YZ. Test für Zeilen, Augen und einen Rückgängig-Schritt je Augenklick.
- [ ] **Step 3:** Umsetzen, Tests und clippy grün; Commit.

### Task 5: Fenster „Benutzerkoordinatensystem (BKS)“ und Fangpunkte

**Files:**
- Create: `crates/planora-app/src/ucs_dialog.rs`, `crates/planora-app/src/snap_pick.rs`
- Modify: `detach/place.rs` (`DIALOG_KEYS`: `"ucs"`), `state.rs`, `lib.rs`, `formula_field`-Anbindung, `undo_labels.rs`
- Test: `crates/planora-app/tests/ucs_dialog.rs`

**Interfaces – Produces:**
- `struct SnapHit { snap: SnapRef, pos: DVec3 }`
- `fn snap_candidates(state: &AppState, pick: &Pick) -> Vec<SnapHit>`
- `fn snap_at(state: &AppState, pointer: Vec2, viewport: Vec2, held_face: Option<&FaceRef>) -> Option<SnapHit>`
- `struct UcsDialog` mit `new()`, `edit(state, id)`, `definition(state)`, `preview(state) -> Result<Frame, Msg>`, `ok(state)`, wie `PointDialog`

- [ ] **Step 1:** Tests für `snap_at`:
  - Zeiger auf Ecke, Skizzen- oder Konstruktionspunkt: `SnapRef::Point`.
  - Auf Kante oder Skizzenkurve: der nächste Punkt aus Anfang, Mitte, Ende; bei geschlossenem Kreis und geschlossener Ellipse nur der Mittelpunkt.
  - Auf ebener Fläche: der nächste Punkt aus Flächenmitte und den Punkten ihrer Kanten (`FaceAt::OnEdge`); auf Zylinder und Kegel die drei Achsstellen; auf Kugel und Torus der Mittelpunkt.
  - Mit `held_face` (Strg gehalten) zählen nur die Punkte dieser Fläche.
- [ ] **Step 2:** Tests für das Fenster:
  - Felder in dieser Reihenfolge: Fangpunkt; X-, Y-, Z-Winkel; Versatz X, Y, Z; Achsausrichtung mit Z-Achse und X-Achse. Winkel und Versatz sind erst mit Fangpunkt bedienbar.
  - OK ohne Fangpunkt ist gesperrt. OK ist ein Schritt; jeder Abbruchweg hinterlässt nichts.
  - Bearbeiten füllt alle Felder samt Formeln; OK ohne Änderung ist kein Schritt; das alte BKS ist währenddessen ausgeblendet (`construct_editing`).
  - Review Focus 3: eigene Kinder und spätere Features sind nicht wählbar.
- [ ] **Step 3:** Umsetzen. Die Fangpunkte der überfahrenen Geometrie als Punktsymbole zeigen, den getroffenen hervorgehoben; Vorschau als Dreibein. Tests (auch `dialog_dock_keys`) und clippy grün; Commit.

### Task 6: Griffe in der Ansicht

**Files:**
- Create: `crates/planora-app/src/ucs_grip.rs`
- Modify: `sketch_triad.rs` (Geometrie wiederverwendbar machen, Verhalten unverändert), `viewport.rs`
- Test: `crates/planora-app/tests/ucs_grip.rs`

**Interfaces:**
- Consumes: `UcsDialog` (Task 5), `Triad`, `triad_layout`, `triad_hit`, `snap_angle`
- Produces: `struct UcsGrip`, `fn input(ui, rect, state, hover) -> bool`, `fn paint(painter, rect, state)`, wie `plane_grip.rs`

- [ ] **Step 1:** Tests:
  - Ziehen am Pfeil ändert nur den Versatz dieser Achse, entlang der Achsen **vor** den Winkeln (U32: Versatz X verschiebt in Welt-Z).
  - Ziehen am Bogen um X, Y, Z ändert nur diesen Winkel; Achse des Bogens passt zu `Rx · Ry · Rz` (der Y-Bogen dreht um das mitgedrehte Y nach X, der X-Bogen um das X des Grundsystems).
  - Der Wert im Feld und der Griff laufen in beide Richtungen mit; Ziehen ersetzt eine Formel durch den Wert wie bei `plane_grip`.
  - Esc beim Ziehen stellt den Wert vor dem Ziehen her.
- [ ] **Step 2:** Umsetzen, Tests und clippy grün; Commit.

### Task 7: Kinder in den Dialogen und Skizzen der App

**Files:**
- Modify: `plane_dialog.rs`, `axis_dialog.rs`, `point_dialog.rs`, `method_fields.rs`, `extrude_dialog.rs`, `revolve_dialog.rs`, `pull_pick.rs`, `pull_dialog.rs`, `spun_profile_dialog.rs`, `section_analysis.rs`, `insert/pick.rs`, `insert/canvas_dialog.rs`, `surface_project_dialog.rs`, `state.rs`, `sketch_view.rs`, `properties.rs`, `plugin_model.rs`
- Test: `crates/planora-app/tests/ucs_use.rs`

- [ ] **Step 1:** Tests. Jedes Feld, das heute eine Konstruktionsebene, -achse oder einen Konstruktionspunkt nimmt, nimmt das passende Kind, per Klick in der Ansicht (Auge an) und per Klick im Baum (Auge egal). Eine Tabelle im Test zählt die Felder auf.
- [ ] **Step 2:** „Skizze erstellen“ auf einem Kind, mit Vorauswahl und im Wahlmodus. „3D-Geometrie einbeziehen“ mit O, X, XY; danach Review Focus 4, auch im Dialog „Verlorene Projektionen“.
- [ ] **Step 3:** Plug-in-Schnittstelle: Eine Skizze auf einem Kind meldet dieselbe Art wie eine auf einer Konstruktionsebene; der Vertrag ändert sich nicht. Test in den vorhandenen Plug-in-Tests.
- [ ] **Step 4:** Umsetzen, Tests und clippy grün; Commit.

### Task 8: Menü, Tasten, Symbole, Eigenschaften

**Files:**
- Modify: `app.rs` (`construct_menu`, `CONSTRUCT_MENU_ORDER`), `commands.rs`, `keymap/defaults.rs`, `icons.rs`, `properties.rs`, `de.ftl`, `en.ftl`
- Test: `axis_dialog.rs` (Menülänge und Reihenfolge), `keymap_model.rs`, `icons.rs`

- [ ] **Step 1:** Tests: „Benutzerkoordinatensystem (BKS)“ steht im Menü „Konstruieren“ als erster Eintrag, danach ein Trenner, dann die Ebenen (gemessen, Abgleich E3.1). Eigenschaften zeigen Ursprung, die drei Achsrichtungen, Winkel und Versatz.
- [ ] **Step 2:** Umsetzen mit eigenen Symbolen für Befehl, Feature und Kinder. Doppelklick auf Zeile oder Zeitachse öffnet das Fenster zum Bearbeiten. Tests und clippy grün; Commit.

### Task 9: Ebenennamen und „Objektsichtbarkeit“

**Files:**
- Create: `crates/planora-app/src/object_visibility.rs`
- Modify: `workspace.rs` (Einstellung, Muster `show_triad_planes`), `state.rs`, `sketch_view.rs`, `viewport.rs`, `app.rs`; `nav_bar.rs`, falls TP 8 E2 auf master ist
- Test: `crates/planora-app/tests/object_visibility.rs`

**Interfaces – Produces:**
- `struct ObjectVisibility { origin_planes, origin_plane_names, construction_planes, construction_plane_names, construction_axes, construction_points, sketches, ucs: bool }`, Vorgabe alle `true`
- `fn plane_labels(state: &AppState, …) -> Vec<PlaneLabel>` mit Text und Ecke

- [ ] **Step 1:** Tests:
  - Jede sichtbare Grund- und Konstruktionsebene hat ihren Namen an einer Ecke des Rechtecks, in fester Bildschirmgröße; Umbenennen ändert ihn; ausgeblendete Ebene oder ausgeschalteter Namensschalter: kein Text, die Ebene bleibt. Kinderebenen eines BKS zählen als Konstruktionsebenen und zeigen „XY“, „XZ“, „YZ“.
  - Namen fangen keine Klicks ab.
  - „Alle Arbeitselemente“ schaltet alle Einträge; es ist an, wenn alle an sind.
  - Review Focus 5. In einer offenen Skizze bleibt die Skizze selbst sichtbar.
  - Die Schalter überstehen einen Neustart und machen ein Dokument nicht „geändert“.
- [ ] **Step 2:** Umsetzen. Das Untermenü „Objektsichtbarkeit“ steht im Menü „Ansicht“. Ist TP 8 E2 auf master, steht es stattdessen in der Navigationsleiste unter „Anzeigeeinstellungen“ (Ort in Fusion). Einträge ohne Objekte in PlanoraCAD (Ursprungsachsen, Ursprungspunkte, Gelenke) fehlen; Vermerk in `offene-punkte.md`.
- [ ] **Step 3:** Tests und clippy grün; Commit.

### Task 10: Doku

- [ ] **Step 1:** `offene-punkte.md`, Abschnitt „TP 7 E3“: Abweichungen (verlorener Bezug = Fehler, XZ-Richtung, Kantenrichtung des Kernels), Lücken aus E3.6, fehlende Einträge der Objektsichtbarkeit, offene Nutzung in Verbindungen und Fertigung. Den E2-Punkt „Fangpunkte bei An Scheitelpunkt“ schließen: Fusion nimmt sie dort nicht.
- [ ] **Step 2:** Commit. Zeilen für `CLAUDE.md` (`ucs.rs`, `ucs_dialog.rs`, `snap_pick.rs`, `ucs_grip.rs`, `object_visibility.rs`, Format) erst beim Merge im Hauptordner.

Danach: Prüfung des ganzen Zweigs, volle Läufe (`tools\pruefung.ps1`, dann `-Linux`), WSL aufräumen. Handtest nur nach Dennis' Go, Merge nur auf „bitte mergen“.
