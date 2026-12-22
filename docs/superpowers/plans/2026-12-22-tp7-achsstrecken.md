# TP 7 Nachtrag Achsstrecken – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Jede Achse hat eine endliche Strecke nach Fusions Regel. Einbeziehen und „Auf Fläche projizieren“ nehmen diese Strecke, und Achsen werden neue Quellen (Format 42).

**Architecture:**
- Die Strecke einer Konstruktionsachse rechnet `compute_axis` beim Neuberechnen, denn dort sind die Körper bekannt. Sie steht fertig, mit Überstand, in `AxisLine::span`.
- Ursprungs- und BKS-Achsen haben feste Strecken aus Konstanten.
- `display_segment` macht aus jeder `AxisLine` die beiden Endpunkte. Anzeige, Einbeziehen und „Auf Fläche projizieren“ rufen nur diese Funktion.

**Tech Stack:** Rust-Workspace (egui/wgpu), eigener B-Rep-Kern, cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-22-tp7-achsstrecken-design.md` (freigegeben 2026-12-22)

## Global Constraints

- **Längen in mm.** Ein Überstand `p` heißt: Strecke `[lo − p·L, hi + p·L]` mit `L = hi − lo`. Es gibt keine Mindestlänge mehr, außer bei „zwei Körperflächen“. `AXIS_MIN_OVERHANG_MM` entfällt.
- **Feste Strecken entlang der positiven Achsrichtung:**
  - Ursprungsachse: 1,75…22,5 ab dem Ursprung.
  - BKS-Achse: 11,75…22,5 ab dem BKS-Ursprung.
  - Achse aus zwei Ursprungsebenen: −1…23,5.
- **Loser Verweis:** Eine Konstruktionsachse als Quelle (Einbeziehen, Auf Fläche projizieren) ist ein schwacher Bezug wie ein Konstruktionspunkt. Fehlt sie, liegt sie hinter der Skizze oder hat sie einen Fehler, gibt es eine Warnung und die Kurve bleibt. Eine BKS-Achse ist ein harter Bezug wie `UcsOrigin`.
- **Texte** nur über `tr!`/`msg!`, Schlüssel in `de` und `en`. Kommentare deutsch. Keine Farbliterale.
- **Dateiformat 42** nur, wenn das Dokument eine neue Quelle enthält. Alle anderen Dokumente werden bytegleich wie bisher geschrieben. Eine Datei mit Format < 42, die eine neue Quelle enthält, wird mit `proj-since-format` abgelehnt.
- **Rückgängig:** Ein Befehl ist ein Rückgängig-Schritt; Abbruch hinterlässt nichts.
- **Neue Testdatei:** danach `python tools/bundle-tests.py`.
- **Commits:** `git -c user.email=info@dennis-guse.de commit`, mit Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Nie pushen, nie mergen.
- **Arbeitsordner:** nur `D:\Testumgebung\PlanoraCAD-tp7`, Zweig `feature/tp7-achsen`.
- **Einzelne Testdatei laufen lassen:** `cargo nextest run -p <crate> -E 'test(/^datei::/)'`.
- **Vor jedem Commit:**
  - `cargo check --workspace --all-targets`
  - `cargo clippy -p <crate> --all-targets -- -D warnings`
  - `cargo fmt -p <crate> -- --check`

## Festlegungen dieses Plans (Ergänzung zur Spec)

**Plan-Festlegung A: Die Anzeige der Ursprungs- und BKS-Achsen bleibt.**
- Gemessen ist nur, was Fusion einbezieht und projiziert. Beides hängt nicht vom Zoom ab.
- Fusion zeichnet Ursprung und BKS in Bildschirmgröße. PlanoraCAD tut das auch: Ursprungsachsen über das Raster, BKS-Kinder mit ±`axis_half`.
- Ein 10 mm kurzer Strich abseits des Ursprungs wäre in der Anzeige eine Verschlechterung. Deshalb bleibt die Anzeige, und die feste Strecke gilt nur als Quelle.
- **Folge:**
  - `Document::ucs_axis` behält `span: None`.
  - Die feste Strecke kommt aus eigenen Funktionen.
  - Der Abschnitt „Ziele 2“ der Spec wird in Task 4 angepasst.
- Kosten, falls falsch: Man setzt `span` in `ucs_axis`; das ist eine Zeile.

**Plan-Festlegung B: Die Bezugsstrecke enthält immer den Achspunkt.**
- Das betrifft „Lotrecht an Punkt“ und „Lotrecht zur Fläche“.
- Liegt der gewählte Punkt außerhalb des Körpers, wird das Intervall um `t = 0` erweitert, damit die Achse durch den Punkt reicht.

**Plan-Festlegung C: Zwei Ebenen ohne gemeinsame Überlappung entlang der Geraden** nehmen die Hülle beider Intervalle.

**Plan-Festlegung D: Mindestlänge `M` bei zwei Körperflächen aus zwei Körpern.** Maßgeblich ist die größte Hüllbox-Kante beider Körper.

## Review Focus

1. **Altes Dokument mit einbezogener Ursprungs- oder BKS-Achse:**
   - Es lädt ohne Fehler, die Linie wird kürzer, und es speichert weiter als Format 41.
   - Test in Task 2: `an_old_origin_axis_include_loads_and_stays_old`.
2. **Punkt außerhalb des Körpers bei „Lotrecht zur Fläche“:**
   - Die Achse reicht durch den Punkt (Festlegung B).
   - Test in Task 1: `perp_to_face_reaches_a_point_off_the_body`.
3. **Unterdrückte oder zurückgerollte Konstruktionsachse als Quelle:**
   - Es gibt eine Warnung und keinen Fehler; die Kurve bleibt.
   - Tests in Task 2 (`a_suppressed_construction_axis_include_is_lost`) und Task 3 (`a_deleted_construction_axis_source_is_lost_not_an_error`).
4. **Zwei Körperflächen ohne gemeinsamen Abschnitt:**
   - Es entsteht eine endliche Strecke über die Hülle beider Intervalle (Festlegung C).
   - Test in Task 1: `two_faces_without_overlap_use_the_hull`.
5. **Fläche ohne endliche Ausdehnung oder mit nicht endlichen Werten:**
   - `span` ist `None`, und die Anzeige fällt auf ±halbe Ebenengröße zurück, ohne NaN.
   - Test in Task 1: `a_span_without_finite_values_falls_back_to_the_half`.

---

### Task 1: Strecke der Konstruktionsachsen wie Fusion

**Files:**
- Modify: `crates/planora-feature/src/axes.rs`
  - Konstanten, `compute_axis`
  - `revolved_axis`, `perp_at_point`, `body_edge_axis`, `line_axis`, `sketch_curve_axis`
  - Zweig `TwoPlanes`, Zweig `PerpToFace`
  - `display_segment`
- Modify: `crates/planora-feature/src/compute.rs` (bei `FeatureKind::Axis`, ~L635): Die Körper gehen schon an `compute_axis`. Sie müssen auch für die Ebenenrechtecke reichen; dazu dienen `include_plane_half`, `plane_rect_center` und `mesh_face_points`.
- Modify: `crates/planora-feature/src/lib.rs`: Exporte; `AXIS_MIN_OVERHANG_MM` raus.
- Create: `crates/planora-feature/tests/axis_segment_rule.rs`
- Modify:
  - `crates/planora-feature/tests/axes.rs` (`display_segment_overhangs_the_source`, L636)
  - `crates/planora-app/tests/axis_state.rs` (`axis_segment_uses_the_display_rule`, L130, und die Hilfe `axis_below_box`, falls Werte kippen)

**Interfaces:**
- Produces, in `planora_feature` exportiert:
  - Konstanten in `axes.rs`:
    - `pub const EDGE_AXIS_OVERHANG: f64 = 0.1;`
    - `pub const TWO_POINTS_AXIS_OVERHANG: f64 = 0.2;`
    - `pub const REVOLVED_AXIS_OVERHANG: f64 = 0.5;`
    - `pub const PERP_AT_POINT_AXIS_OVERHANG: f64 = 0.2;`
    - `pub const PERP_TO_FACE_AXIS_OVERHANG: f64 = 0.5;`
    - `pub const TWO_PLANES_AXIS_OVERHANG: f64 = 0.2;`
    - `pub const TWO_FACES_MIN_PER_BOX_EDGE: f64 = 0.423;`
    - `pub const ORIGIN_PLANES_AXIS_SPAN_MM: (f64, f64) = (-1.0, 23.5);`
  - `AxisLine::span` heißt jetzt: **fertige Strecke mit Überstand**, entlang `dir` ab `point`. `None` gilt nur noch für „Lotrecht zur Fläche“ an einer Konstruktions- oder Ursprungsebene und für nicht endliche Werte.
  - `pub fn display_segment(line: &AxisLine, half: f64) -> (DVec3, DVec3)`:
    - Bei `Some((lo, hi))` gibt sie `point + dir·lo` und `point + dir·hi` zurück, ohne weiteren Überstand.
    - Bei `None` gibt sie `point ± dir·half` zurück.
  - `fn with_overhang(lo: f64, hi: f64, p: f64) -> (f64, f64)` (privat).

- [ ] **Step 1: Tests schreiben** in `axis_segment_rule.rs`.
  - Jeder Test baut sein Dokument mit den vorhandenen Hilfen aus `tests/axes.rs`, also Quader, Zylinder, Skizzenlinie oder -kreis und Konstruktionsebene. Falls nötig, als gemeinsames Modul.
  - Prüfen: `display_segment(&doc.axis_line(id).unwrap(), 999.0)` als ungeordnetes Endpunktpaar, Toleranz 1e-6, bei 26,14 jedoch 0,05.
  - Die Werte stammen aus der Spec-Tabelle.

  | Test | Aufbau | erwartete Endpunkte |
  |---|---|---|
  | `edge_axis_overhangs_ten_percent` | Quader (0,0,0)–(40,30,20), Kante (40,30,20)–(0,30,20) | (−4,30,20), (44,30,20) |
  | `sketch_line_axis_overhangs_ten_percent` | Skizzenlinie (0,100,0)–(60,100,0) | (−6,100,0), (66,100,0) |
  | `two_points_axis_overhangs_twenty_percent` | Ecken (0,0,0), (40,30,20) | (−8,−6,−4), (48,36,24) |
  | `revolved_axis_overhangs_half_the_face_height` | Zylinder r10 h30 um (100,0); r30 h10 um (300,0) | (100,0,−15),(100,0,45); (300,0,−5),(300,0,15) |
  | `perp_at_point_spans_the_body_plus_twenty_percent` | Quader wie oben: Deckfläche an (40,30,20); Frontfläche y=0 an (40,0,20) | z −4…24 bei (40,30); y −6…36 bei (40,·,20) |
  | `perp_to_face_spans_the_body_plus_half` | wie oben, `PerpToFace` | z −10…30; y −15…45 |
  | `perp_to_face_reaches_a_point_off_the_body` | Deckfläche, Punkt (40,30,60), z. B. eine Skizzenpunkt-Quelle über dem Quader | Intervall z 0…60 ±50 % → z −30…90 |
  | `perp_to_face_on_a_construction_plane_keeps_the_half_rule` | Ursprungsebene XY, Punkt (40,30,20) | `span == None`; `display_segment(…, 50.0)` → (40,30,−30), (40,30,70) |
  | `circle_edge_axis_spans_the_radius` | Skizzenkreis r20 um (100,100,0) auf XY | (100,100,−20), (100,100,20) |
  | `two_faces_axis_uses_the_common_edge` | Quader (2000,0,0)–(2030,40,20): Deck+Front; Deck+Rechts; Front+Rechts | x 1994…2036; y −8…48; z −4…24 |
  | `two_faces_axis_has_a_minimum_length` | Quader (1000,0,0)–(1100,10,10): Deck+Rechts; Deck+Front | (1100,−16,14,10)…(1100,26,14,10); x 980…1120 |
  | `two_faces_without_overlap_use_the_hull` | zwei Quader (0,0,0)–(10,10,10) und (20,0,0)–(30,10,10): Deck des ersten, Front des zweiten | Intervalle x 0…10 und 20…30 → Hülle 0…30 ±20 % → x −6…36 bei (·,0,10) |
  | `two_origin_planes_axis_is_fixed` | XY∩XZ, XY∩YZ, YZ∩XZ | (−1,0,0)…(23,5,0,0); y −1…23,5; z −1…23,5 |
  | `two_construction_planes_axis_uses_drawn_rectangles` | ohne Körper: XY+50 und XZ+50 | Rechteck halb 25 (`PLANE_MIN_HALF_MM`), Überlappung x −25…25 ±20 % → (−35,50,50), (35,50,50) |
  | `a_span_without_finite_values_falls_back_to_the_half` | `AxisLine { span: Some((f64::NAN, 1.0)), .. }` gegeben an `display_segment` mit half 50 | ±50 um `point`, alle Werte endlich |

  Für den letzten Test darf `display_segment` einen nicht endlichen `span` wie `None` behandeln.

- [ ] **Step 2: Rot prüfen.** `cargo nextest run -p planora-feature -E 'test(/^axis_segment_rule::/)'` muss scheitern; nach `python tools/bundle-tests.py`.

- [ ] **Step 3: Umsetzen in `axes.rs`.** Regeln je Art:
  - **Kante oder Skizzenlinie** (`line_axis`): `(0, L)` mit Überstand 10 %.
  - **Kreis oder Bogen**, Körperkante oder Skizze: `(−r, r)` um den Mittelpunkt.
  - **Zwei Punkte:** `(0, dist)` mit Überstand 20 %.
  - **Revolved:** die Bezugsstrecke, die die Funktion heute schon rechnet, mit Überstand 50 %.
  - **PerpAtPoint und PerpToFace mit Körperfläche:**
    - Kleinster und größter Wert von `(p − point)·dir` über die Netzpunkte des Körpers, zu dem die Fläche gehört.
    - Das Intervall um 0 erweitern (Festlegung B).
    - Überstand 20 % bzw. 50 %.
  - **PerpToFace mit Konstruktions-, BKS- oder Ursprungsebene:** `None`.
  - **TwoPlanes:**
    - Je Ebene ein Intervall entlang der Geraden:
      - Körperfläche: die Projektion von `mesh_face_points`.
      - Sonst: die vier Ecken des gezeichneten Rechtecks, `plane_rect_center` ± x·h ± y·h mit `h = include_plane_half(solids)`.
    - Beide Ebenen Grundebenen: `ORIGIN_PLANES_AXIS_SPAN_MM` entlang der **positiven** Weltachse, also `dir` dorthin drehen.
    - Sonst: Schnitt der Intervalle, leer → Hülle (Festlegung C); Überstand 20 %.
    - Sind beide Körperflächen und ist die Strecke kürzer als `M = 0,423 × größte Hüllbox-Kante` (Festlegung D), dann mittig auf `M` verlängern.

- [ ] **Step 4: Grün prüfen.**
  - Die neue Datei, dazu `axes::` und `axis_state::`.
  - Alte Erwartungen in `display_segment_overhangs_the_source` und `axis_segment_uses_the_display_rule` auf die neue Regel umstellen; keine Prüfung streichen.

- [ ] **Step 5: Commit** „TP 7 Achsen: Strecke der Konstruktionsachsen wie Fusion“.

### Task 2: Einbeziehen mit Fusions Strecke, Konstruktionsachse als Quelle, Format 42

**Files:**
- Modify: `crates/planora-feature/src/axes.rs`
  - `pub const ORIGIN_AXIS_SPAN_MM`
  - `pub const UCS_AXIS_SPAN_MM`
  - `origin_axis_segment`, `ucs_axis_segment`, `construction_axis_before`
- Modify: `crates/planora-feature/src/model.rs`:
  - `IncludeRef::ConstructionAxis(FeatureId)`
  - `loose_origin`: gibt die id zurück.
  - Die schwache Bezugsliste neben `construction_points()` (L288) bekommt die Achse, damit das Löschen die Skizze nicht mitlöscht.
- Modify: `crates/planora-feature/src/include.rs`, Arme `Axis` (L369), `UcsAxis` (L381) und neu `ConstructionAxis`.
- Modify: `crates/planora-app/src/state.rs`: `AppState::include_ref` macht aus `IncludePick::ConstructionAxis(id)` `IncludeRef::ConstructionAxis(id)`, statt abzulehnen.
- Modify: `crates/planora-project/src/format.rs`: `EinbezugDto::Konstruktionsachse { feature: u64 }`.
- Modify: `crates/planora-project/src/convert.rs`:
  - `FORMAT_VERSION = 42`
  - `needs_format_42` vor `needs_format_41` in `format_with` (L168)
  - `has_axis_42_data(file: &VersionFile) -> bool` neben `has_ucs_41_data` (L7404)
  - Ablehnung neben L8072 mit `what = tr!("proj-l-axis-source")`
- i18n: Schlüssel `proj-l-axis-source`: de „Achsen als Quelle“, en „axes as source“.
- Create: `crates/planora-project/tests/format_42_axes.rs`
- Tests ändern:
  - `planora-feature/tests/include_3d.rs` (`include_plane_axis_vertex_and_origin`, L505)
  - `planora-feature/tests/ucs_as_refs.rs` (`include_origin_axis_and_plane`, L611)
  - `planora-app/tests/sketch_include_3d.rs` (`origin_axis_pickable_along_drawn_length`, L905)
  - `planora-project/tests/format_41_ucs.rs` (`a_file_from_the_future_is_too_new` auf `FORMAT_VERSION + 1`)

**Interfaces:**
- Consumes: `display_segment`, `AxisLine` aus Task 1.
- Produces:
  - `pub const ORIGIN_AXIS_SPAN_MM: (f64, f64) = (1.75, 22.5);`
  - `pub const UCS_AXIS_SPAN_MM: (f64, f64) = (11.75, 22.5);`
  - `pub fn origin_axis_segment(axis: StdAxis) -> (DVec3, DVec3)`
  - `pub fn ucs_axis_segment(ucs: &Frame, axis: StdAxis) -> (DVec3, DVec3)`, nutzt `child_axis`.
  - `pub fn construction_axis_before(doc: &Document, id: FeatureId, at: usize) -> Option<AxisLine>`: `index_of(id) < at`, dann `axis_line(id)`, nach dem Muster von `construction_point_before`.
  - `IncludeRef::ConstructionAxis(FeatureId)`
  - `fn needs_format_42(s: &Snapshot) -> bool`, das Task 3 erweitert.
  - `fn has_axis_42_data(file: &VersionFile) -> bool`, das Task 3 erweitert.

- [ ] **Step 1: Tests schreiben.**
  - In `planora-feature/tests/include_3d.rs`, Strecken als Weltpunkte der Kopie:
    - `include_origin_axis_is_the_fixed_fusion_segment`: X-Achse in Skizze auf XY → (1,75,0,0)…(22,5,0,0); Z-Achse in Skizze auf XZ → (0,0,1,75)…(0,0,22,5).
    - `include_construction_axis_uses_its_segment`: Zwei-Punkte-Achse (0,0,0)–(40,30,20), Skizze auf XY danach → Linie (−8,−6,−4)…(48,36,24).
    - `a_suppressed_construction_axis_include_is_lost`: Achse unterdrücken → Skizze ohne Fehler, Warnung „verlorener Bezug“, Linie bleibt stehen.
    - `deleting_an_included_construction_axis_keeps_the_sketch`
  - In `ucs_as_refs.rs`:
    - `include_ucs_axis_is_the_fixed_fusion_segment`: BKS an (10,0,0) ohne Drehung, X-Achse → (21,75,0,0)…(32,5,0,0).
    - Mit angleX 30° die Y-Achse → `origin + child_axis·11,75 … ·22,5`.
  - In `sketch_include_3d.rs`: `include_pick_on_a_construction_axis_includes_it`: `include_into_sketch(IncludePick::ConstructionAxis(id))` → eine Linie, ein Rückgängig-Schritt.
  - `format_42_axes.rs`:
    - `an_included_construction_axis_needs_42_and_roundtrips`
    - `an_old_origin_axis_include_loads_and_stays_old`: Datei Format 41 mit `achse`-Einbezug lädt, und erneut geschrieben ist sie bytegleich mit Format 41.
    - `documents_without_axis_sources_stay_byte_identical`: das Muster `format39_probe_stays_byte_identical`.
    - `an_axis_source_in_an_older_file_is_rejected`: Kopf 41 plus `konstruktionsachse` → Fehler mit `proj-since-format`.
    - `a_file_from_the_future_is_too_new`: 43.
- [ ] **Step 2: Rot prüfen** (nach `python tools/bundle-tests.py`).
- [ ] **Step 3: Umsetzen.**
  - Die Include-Arme nehmen `origin_axis_segment`, `ucs_axis_segment` und `display_segment(&construction_axis_before(..)?, include_plane_half(ctx.solids))`.
  - Die Auswahl der Ursprungsachse über die gezeichnete Länge (`axis_pick_span`) bleibt.
- [ ] **Step 4: Grün prüfen.** Die Crates `planora-feature`, `planora-project` und `planora-app` mit den betroffenen Dateien.
- [ ] **Step 5: Commit** „TP 7 Achsen: Einbeziehen mit Fusions Strecke, Konstruktionsachse, Format 42“.

### Task 3: Achsen als Quelle für „Auf Fläche projizieren“

**Files:**
- Modify: `crates/planora-feature/src/surface_project.rs`:
  - `CurveSource`: neu `ConstructionAxis(FeatureId)`, `OriginAxis(StdAxis)`, `UcsAxis(FeatureId, StdAxis)`.
  - `resolve_source` (~L700): Die Quelle wird `Source::Curve` als Gerade zwischen den Endpunkten, so wie `resolve_edge` eine gerade Kante baut.
  - `origins`: `UcsAxis` ist hart wie `UcsOrigin`, auch in `IntersectionSpec`.
  - `loose_origins`: `ConstructionAxis` ist lose.
  - `with_hints`
  - Der Schnittkurven-Auflöser (~L400) gibt für die neuen Arten `None` zurück.
- Modify:
  - `crates/planora-feature/src/spun_profile.rs` (L63–85): gleiche Arme.
  - `model.rs`: schwache Liste wie in Task 2.
- Modify: `crates/planora-app/src/surface_project_dialog.rs`:
  - `curve_source` (L361) nimmt `IncludePick::ConstructionAxis`, `Axis` und `UcsAxis`.
  - `curve_source_label` (L532) bekommt Namen.
  - Vorhandene Schlüssel für „Konstruktionsachse“, „X-Achse“ usw. wiederverwenden; nur Fehlendes neu, in `de` und `en`.
- Modify: `crates/planora-project/src/format.rs`: `KurvenquelleDto::Konstruktionsachse { feature }`, `Achse { achse: String }`, `BksAchse { bks: u64, achse: String }`.
- Modify: `crates/planora-project/src/convert.rs`: Umwandlung hin und zurück; `needs_format_42` und `has_axis_42_data` erweitern.
- Tests:
  - `planora-feature/tests/surface_project.rs` (vorhandene Datei; sonst neu, dann bündeln)
  - `planora-app/tests/surface_project_dialog.rs`
  - `planora-project/tests/format_42_axes.rs`

**Interfaces:**
- Consumes aus Task 2: `origin_axis_segment`, `ucs_axis_segment`, `construction_axis_before`, `needs_format_42`, `has_axis_42_data`; aus Task 1: `display_segment`.
- Produces: die drei `CurveSource`-Varianten.

- [ ] **Step 1: Tests schreiben.** Fläche ist jeweils die Deckfläche (z = 20) eines Quaders (−50,−50,0)–(50,50,20), Art „nächster Punkt“.
  - `an_origin_axis_projects_onto_a_face`: X-Achse → Linie (1,75,0,20)…(22,5,0,20).
  - `a_ucs_axis_projects_onto_a_face`: BKS an (0,10,0), X-Achse → (11,75,10,20)…(22,5,10,20).
  - `a_construction_axis_projects_onto_a_face`: Achse durch Skizzenlinie (0,10,0)–(30,10,0) → (−3,10,20)…(33,10,20).
  - `a_deleted_construction_axis_source_is_lost_not_an_error`: Warnung, Kurve bleibt, abhängige Features rechnen weiter.
  - `a_ucs_axis_source_is_a_hard_reference`: `origins` enthält das BKS.
  - App: `axis_picks_become_curve_sources`: Die drei `IncludePick` ergeben die drei `CurveSource`, und `curve_source_label` liefert einen nicht leeren deutschen Text.
  - Format: `every_axis_source_needs_42_and_roundtrips`.
- [ ] **Step 2: Rot prüfen.**
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Grün prüfen.** `cargo nextest run -p planora-feature -p planora-project -p planora-app` auf die betroffenen Dateien.
- [ ] **Step 5: Commit** „TP 7 Achsen: Achsen als Quelle für Auf Fläche projizieren“.

### Task 4: Doku

**Files:**
- Modify: `docs/superpowers/specs/2026-12-22-tp7-achsstrecken-design.md`:
  - „Ziele 2“ nach Festlegung A ändern.
  - Die Festlegungen B–D ergänzen.
- Modify: `docs/superpowers/offene-punkte.md`, neuer Abschnitt „TP 7 Nachtrag Achsstrecken“:
  - die Festlegungen 1–7 der Spec und A–D
  - offen: „Projizieren (P) von Achsen“
  - offen: Anzeige von Ursprung und BKS in Fusion nicht gemessen
  - offen: Ebenengrößen wie Fusion
- Modify: `docs/superpowers/specs/2026-12-19-tp7-fusion-abgleich.md`:
  - Bei E3.5 (~L372) das Ergebnis des API-Vergleichs der BKS-Nutzungen eintragen:
    - angenommen: Extrusion bis BKS-Ebene, Arbeitsfläche, Drehprofil, Schnitt- und Formschrägenanalyse, Ursprung und Achsen als Quelle, Achse als Richtung
    - abgelehnt: „Auf Objekt“ mit BKS-Ursprung oder -Achse; BKS-Ebene als Zielfläche, nur API
  - E3.6 bekommt die Messtabelle der Achsstrecken.

- [ ] **Step 1: Texte schreiben.**
- [ ] **Step 2: Commit** „TP 7 Achsen: Doku“.

## Danach (Controller, keine Tasks)
1. Gesamt-Review des Zweigs.
2. `powershell -File tools\pruefung.ps1`, danach `-Linux`, im Hintergrund; anschließend WSL aufräumen.
3. Handtest erst nach Dennis' eigenem Go: Achsen jeder Art ansehen, einbeziehen und auf eine Fläche projizieren.
4. Merge nur auf „bitte mergen“.
