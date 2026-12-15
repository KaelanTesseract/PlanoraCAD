# Nicht-mannigfaltige Kanten und Ecken – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Körper, die sich nach einer Operation nur entlang gerader Kanten oder an Punkten berühren, bleiben wie in Fusion ein gültiger Körper (1 Shell, 1 Lump) – im Kernel, in der Feature-Schicht, in Netz/Masse/Messen und im STEP-Austausch.

**Architecture:** Die Topologie erlaubt mehrfach benutzte Kanten schon (`HalfEdge {edge, forward}`, Partner per Suche). Gelockert werden die Gültigkeitsprüfung (gerade Benutzung, vorwärts == rückwärts, Euler verallgemeinert) und der Shell-Zusammenhang (auch über gemeinsame Ecken). Der Boolean teilt Kanten/Flächen an geraden Berührstellen und vereint Ecken, statt `AmbiguousContact` zu melden. Danach folgen Netz-/Masseprüfung, Kantenbezüge, Verrunden-Meldung, Feature-Schicht (Behelfe entfernen) und STEP (Export trennt in mannigfaltige Volumen).

**Tech Stack:** Rust-Workspace; `planora-kernel`, `planora-mesh`, `planora-measure`, `planora-feature`, `planora-step`, `planora-i18n`, `planora-app`, `planora-drawing`; Tests mit cargo nextest.

**Spec:** `docs/superpowers/specs/2026-12-15-nichtmannigfaltige-kanten-design.md` (Commit 95ed7d7a). Erkundung: Abschnitt „Fundstellen“ unten.

## Global Constraints

- Verhalten wie Autodesk Fusion (Messwerte in der Spec-Tabelle). Keine Autodesk-Texte übernehmen.
- Umfang: alle geraden Berührungen (Kante auf Kante, teilweise überdeckte Kante, Kante in fremder Fläche, Ecke auf Ecke/Kante/Fläche). Gekrümmte tangentiale Berührungen bleiben wie heute.
- Dateiformat unverändert. Gewöhnliche Modelle ändern Körperzahl, -reihenfolge und Körper-Schlüssel nicht.
- Echte Fehler (Lücke, falsch orientierte/doppelte Fläche, ungerade Kantenbenutzung) bleiben Fehler.
- Neue Texte nur über `tr!`/.ftl, de **und** en; der Test `no_german_literals` verbietet deutsche Literale im Code (auch in `debug_assert!`). Keine Farb-Literale in der App.
- Neue Integrations-Testdateien mit `python tools/bundle-tests.py` in `tests/all.rs` des Crates eintragen.
- Bei Code-Fragen zuerst `graphify query` versuchen, falls `graphify-out/` existiert.
- Je Task vor Commit: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, Tests der geänderten Crates. Kein `tools/pruefung.ps1` (macht der Controller).
- Commits: E-Mail `info@dennis-guse.de`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Nicht pushen, nicht mergen.
- Testhilfen in `planora-kernel/tests/boolean_basic.rs`: `k()`, `cube(size)`, `moved(&Solid, DVec3)`; Maße in mm, ein Würfel 10 mm.

## Review Focus

1. Ein Modell, das vorher gültig war (z. B. Würfel mit Hohlraum, Schalen mit Bohrungen), wird durch die gelockerte Prüfung oder den neuen Shell-Zusammenhang anders gezählt → Test in Task 1 (Hohlraum bleibt 2 Shells, Lump-Zahl gleich).
2. Eine nicht-mannigfaltige Kante bei Folge-Booleans: Punkt-im-Körper genau auf der Klemmkante klassifiziert falsch → Test in Task 3 (dritter Körper an der Klemmkante, Schlitz).
3. Kantenbezug auf die Klemmkante springt nach Neuberechnung auf das andere Flächenpaar → Test in Task 5.
4. Verrunden einer normalen Kante, die an einer Klemmecke endet, stürzt ab oder liefert ungültigen Körper → Test in Task 5.
5. Netz-Dichtheit bei feiner Tessellierung der Klemmkante (Teilung an verschiedenen Stellen je Fläche) → Test in Task 4.

---

### Task 1: Gültigkeitsprüfung und Shell-Zusammenhang

**Files:**
- Modify: `crates/planora-kernel/src/validate.rs:200-291` (Kantenregel, Euler)
- Modify: `crates/planora-kernel/src/boolean/sew.rs:318-339` (Shell-Bildung per union-find)
- Modify: `crates/planora-kernel/src/topology.rs:147-177` (`edges_between`)
- Test: `crates/planora-kernel/tests/nonmanifold.rs` (neu, in all.rs eintragen)

**Interfaces:**
- Produces: `validate`/`validate_with` akzeptieren Kanten mit gerader Benutzung ≥ 2 und vorwärts == rückwärts; `ValidationError::EdgeUseCount(e, n)` nur noch für ungerade oder < 2, `EdgeOrientation(e)` für vorwärts ≠ rückwärts. `ValidationReport` bekommt `nonmanifold_edges: usize` und `nonmanifold_vertices: usize`.
- Produces: `pub fn nonmanifold_edges(s: &Solid) -> Vec<Id<Edge>>` in `topology.rs` (Kanten mit > 2 Benutzungen), von späteren Tasks genutzt.
- Produces: Shells umfassen Flächen, die über gemeinsame Kanten **oder** gemeinsame Ecken zusammenhängen.

- [ ] **Step 1: Failing tests** in `nonmanifold.rs`: Hilfsfunktion baut zwei 10-mm-Würfel-Topologien, die eine Kante bzw. eine Ecke teilen (direkt als `Solid` zusammengesetzt, ohne Boolean). Tests:
  - `edge_sharing_cubes_validate` → `validate` Ok, `nonmanifold_edges == 1`, Flächen 12, Kanten 23, Ecken 14.
  - `corner_sharing_cubes_validate` → Ok, Flächen 12, Kanten 24, Ecken 15, 1 Shell.
  - `odd_edge_use_is_still_an_error` (eine Fläche des zweiten Würfels fehlt → `EdgeUseCount`), `unbalanced_edge_is_still_an_error` (eine Fläche umgedreht → `EdgeOrientation`).
  - `cavity_stays_its_own_shell` (Würfel 30 mit Hohlraum 10 innen, frei schwebend → 2 Shells, wie bisher).
  - `edges_between_finds_both_wedges` (`edges_between` liefert die Klemmkante für jedes Flächenpaar desselben Keils).
- [ ] **Step 2:** `cargo test -p planora-kernel --test all nonmanifold::` → FAIL.
- [ ] **Step 3:** Kantenregel ändern; Euler-Poincaré je Shell so verallgemeinern, dass beide Richtungen getestet stimmen (Verfahren frei, z. B. Korrektur je Klemmkante/-ecke). Shell-Bildung über Kanten **und** Ecken. `edges_between` über alle Flächenpaare.
- [ ] **Step 4:** Tests grün; dazu `cargo test -p planora-kernel` – Tests, die altes Verhalten festschreiben (Liste in Task 3), dürfen hier noch rot sein, wenn sie erst in Task 3 umgeschrieben werden: im Bericht auflisten.
- [ ] **Step 5:** Commit „Kernel: Prüfung erlaubt nicht-mannigfaltige Kanten und Ecken“.

### Task 2: Boolean teilt an geraden Berührungen

**Files:**
- Modify: `crates/planora-kernel/src/boolean/split.rs` (Stellen mit `AmbiguousContact`, :594-815, :869 nur soweit gerade Berührungen betroffen)
- Modify: `crates/planora-kernel/src/boolean/sew.rs:126-182` (Ecken gleicher Lage vereinen)
- Test: `crates/planora-kernel/tests/nonmanifold.rs`

**Interfaces:**
- Consumes: Task 1 (Prüfung, Shells).
- Produces: `AnalyticKernel::boolean(a, b, BoolOp::Union)` liefert für gerade Berührungen ein gültiges `Solid` mit 1 Shell.

- [ ] **Step 1: Failing tests** (Union, je `validate` Ok, `shells.len() == 1`, Volumen per `planora_mesh`/vorhandener Volumenhilfe):
  - `union_edge_on_edge` (cube(10) und moved(cube(10), (10,10,0))) → 12 Flächen, 23 Kanten, 14 Ecken, 2000 mm³.
  - `union_corner_on_corner` (moved um (10,10,10)) → 2000 mm³.
  - `union_partial_edge_overlap` (moved um (10,10,5)) → 2000 mm³, Klemmkante Länge 5.
  - `union_edge_inside_foreign_face` (Würfel 10 auf (10,−5..)… so gelegt, dass eine Würfelkante in der Mitte einer Seitenfläche des anderen liegt, z. B. zweiter Würfel um 45° um Z gedreht, Kante auf der Fläche x=10) → gültig, 1 Shell, Volumen 2000.
  - `union_corner_on_foreign_edge` und `union_corner_inside_foreign_face` → gültig, 1 Shell, 2000.
- [ ] **Step 2:** FAIL bestätigen.
- [ ] **Step 3:** Im Split/Imprint die Berührkante bzw. den Berührpunkt in die beteiligten Kanten/Flächen einprägen (Kante an Überdeckungsenden teilen, Fläche entlang der Kante teilen, Ecke einfügen); im Nähen gleich liegende Ecken vereinen. `AmbiguousContact` bleibt für gekrümmte/tangentiale Fälle.
- [ ] **Step 4:** Tests grün; vorhandene Tests zu gekrümmten Berührungen (`trimmed.rs`, `spindle_torus.rs`, `nurbs_boolean_robust.rs`) unverändert grün.
- [ ] **Step 5:** Commit.

### Task 3: Alte Abbildungen und Behelfe im Kernel entfernen, Folge-Booleans

**Files:**
- Modify: `crates/planora-kernel/src/boolean/mod.rs:283-289, 498-516, 596` (`result_error`-Zweig, Aufruf `split_edge_touching_lumps`)
- Modify: `crates/planora-kernel/src/boolean/sew.rs:357-508` (`split_edge_touching_lumps`, `wedge_pairs` → umbauen zu `split_into_manifold(&Solid) -> Vec<Solid>`, erweitert um Klemmecken; wird nur noch vom STEP-Export genutzt)
- Modify: `crates/planora-kernel/src/boolean/classify.rs` (Punkt-im-Körper an Klemmkante robust)
- Modify: `crates/planora-kernel/src/lumps.rs:130` (`gather_lumps`: bleibt oder entfällt nach Bedarf der Feature-Schicht in Task 6)
- Test: `crates/planora-kernel/tests/boolean_basic.rs`, `tests/lumps.rs`, `tests/kernel_speaks_english.rs`, `tests/nonmanifold.rs`

**Interfaces:**
- Produces: `pub fn split_into_manifold(s: &Solid) -> Vec<Solid>` (in `planora_kernel::boolean` oder `lumps`), jedes Teil `validate` Ok und ohne nicht-mannigfaltige Kanten/Ecken; Teile teilen keine Ids mit dem Eingang.

- [ ] **Step 1:** Alte Tests auf neues Verhalten umschreiben: `boxes_touching_only_at_an_edge_do_not_panic` (Union jetzt Ok, 1 Shell), `edge_touch_union_is_reported_as_contact` → `edge_touch_union_is_one_shell`, `cut_below_boss_with_same_footprint_leaves_two_lumps_touching_at_edges` (1 Shell, 1 Lump), `union_overlapping_one_lump_and_edge_touching_another_is_valid` (1 Shell), `body_touching_itself_at_an_edge_stays_an_error` → gültig, `boxes_touching_only_at_a_corner_give_two_shells` → 1 Shell; Unit-Test `edge_use_count_is_contact_only_without_interior_overlap` anpassen/entfernen; `lumps.rs gathered_lumps_are_valid_and_split_back`; `kernel_speaks_english.rs`.
- [ ] **Step 2: Neue failing tests** Folge-Booleans auf dem Kante-an-Kante-Körper `nm`: `slot_through_one_cube` (Difference mit Quader x 4.5..5.5, y −10..30, z −10..20 → `split_lumps` ergibt 2 Körper: 450 mm³ (x 0..4.5, abgetrennt) und 1450 mm³ (x 5.5..10 plus Würfel B, über die Klemmkante verbunden)), `cut_one_cube_away` (Difference mit Quader x 10..20, y 10..20 → 1 Körper, 1000 mm³, keine nicht-mannigfaltige Kante), `third_body_at_pinch_edge` (Union mit moved(cube(10),(0,10,0)) → gültig, 1 Shell, 3000 mm³), `split_into_manifold_gives_two_cubes` (2 Teile, je 1000 mm³, je validate Ok).
- [ ] **Step 3:** FAIL bestätigen, dann umsetzen.
- [ ] **Step 4:** `cargo test -p planora-kernel` vollständig grün.
- [ ] **Step 5:** Commit.

### Task 4: Netz-Dichtheit, Masse, Messen, Kanten-Schärfe

**Files:**
- Modify: `crates/planora-mesh/src/check.rs:9-43` (`is_watertight`)
- Modify: `crates/planora-measure/src/mass.rs:475-488` (`closed`)
- Modify: `crates/planora-kernel/src/curvature.rs:987-1010` (`sharp_edges`)
- Test: `crates/planora-mesh/tests/…` (neue Datei `nonmanifold_mesh.rs`), `crates/planora-measure/tests/…`

**Interfaces:**
- Consumes: Task 2 (`AnalyticKernel::boolean` für Testkörper).
- Produces: `is_watertight` true, wenn je gerichteter Netzkante Anzahl == Anzahl der Gegenrichtung (≥ 1); `MassProperties.closed == true` für den Kante-an-Kante-Körper.

- [ ] **Step 1: Failing tests:** `edge_touching_union_mesh_is_watertight` (tessellieren, `is_watertight` true, Volumen 2000 ± 1e-6·2000), `edge_touching_union_mass_is_exact` (planora-measure Masse ok, Volumen 2000), `pinch_edge_is_sharp` (`sharp_edges` enthält die Klemmkante), `open_mesh_still_not_watertight` (eine Fläche weggelassen → false), `fine_tessellation_of_pinch_edge_stays_watertight` (Würfel mit Zylinderbohrung neben der Klemmkante, feine Toleranz → true).
- [ ] **Step 2–4:** FAIL, umsetzen, grün (`cargo test -p planora-mesh -p planora-measure -p planora-kernel`).
- [ ] **Step 5:** Commit.

### Task 5: Kantenbezüge und Verrunden

**Files:**
- Modify: `crates/planora-feature/src/refs.rs:223-251, 288-320` (`EdgeRef::from_edge_cached`, `edge_candidates`)
- Modify: `crates/planora-kernel/src/blend/topo.rs:52-102` (`edge_sides`), `blend/corner.rs` nach Bedarf
- Modify: `crates/planora-i18n/languages/de.ftl:2913`, `en.ftl:2930` (`kernel-blend-edge-used-times`)
- Test: `crates/planora-feature/tests/…`, `crates/planora-kernel/tests/blend_topo.rs`

**Interfaces:**
- Produces: `EdgeRef` einer Klemmkante speichert das Flächenpaar desselben Keils mit der kleineren stabilen Flächenkennung zuerst; Auflösung nach Neuberechnung trifft dieselbe Kante.
- Text neu: de `kernel-blend-edge-used-times = Diese Kante grenzt an mehr als zwei Flächen und lässt sich nicht verrunden.`; en `kernel-blend-edge-used-times = This edge borders more than two faces and cannot be filleted.` (Platzhalter `$n` entfällt; Aufrufer anpassen.)

- [ ] **Step 1: Failing tests:** `pinch_edge_ref_survives_recompute` (Feature-Dokument: Würfel, zweiter Würfel Kante an Kante verbunden, Verrunden-Feature auf eine Nachbarkante; Parameter ändern, neu berechnen → Bezug trifft dieselbe Kante), `fillet_pinch_edge_is_named_error` (Fehlertext enthält „mehr als zwei Flächen“), `fillet_normal_edge_of_nm_body` (oberste freie Kante von Würfel 1, Radius 1 → gültig, 1 Körper), `fillet_edge_ending_at_pinch_vertex` (Kante, die an der Klemmecke endet → gültig oder klare Meldung, kein Panic).
- [ ] **Step 2–4:** FAIL, umsetzen, grün.
- [ ] **Step 5:** Commit.

### Task 6: Feature-Schicht – Berührung, Behelfe entfernen

**Files:**
- Modify: `crates/planora-feature/src/combine.rs:322-362, 471-519, 583-642` (`merge_piece`, `split_if_touching`, `largest_first`)
- Modify: `crates/planora-feature/src/compute.rs:477-482` (Boolean-Feature ohne Teilen an Kanten)
- Modify: `crates/planora-feature/src/extrude_build.rs:708-726` (`merge_touching`)
- Modify: `crates/planora-i18n/languages/{de,en}.ftl` (`extrude-self-touch-edge` entfernen)
- Test: `crates/planora-feature/tests/extrude_ops.rs`, `extrude_handtest.rs`, `ops.rs`; `crates/planora-app/tests/extrude_state.rs`

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces: Kanten- und Eckberührung zählen als Berührung (Liste, Vorschlag, Verbinden). Mehrere Werkzeuge einer Extrusion, die sich an Kante/Ecke berühren, werden ein Körper.

- [ ] **Step 1:** Tests umschreiben: `join_with_edge_touching_neighbour_joins_only_the_face_contact` → `join_with_edge_touching_neighbour_joins_both` (1 Körper aus Quader 2, Quader 3 und Werkzeug), `one_tool_touching_by_face_and_by_edge_is_a_named_error` → `…_is_one_body`, `boolean_splits_pieces_touching_at_edges_into_bodies` → `…_keeps_one_body`, `cut_below_boss_with_same_footprint_is_valid` (1 Körper), App `edge_touching_neighbour_keeps_face_contact_in_the_list` → beide Quader in der Liste.
- [ ] **Step 2: Neue failing tests:** `two_profiles_edge_to_edge_new_body_is_one_body` (eine Skizze, Rechtecke (0,0)-(10,10) und (10,10)-(20,20), Neuer Körper, Abstand 10 → 1 Körper, 2000 mm³), `ordinary_models_keep_body_keys` (vorhandenes Mehrkörper-Beispiel: Körper-Schlüssel und Reihenfolge vor/nach unverändert – gegen festgehaltene Erwartung).
- [ ] **Step 3–4:** umsetzen, `cargo test -p planora-feature -p planora-app` grün.
- [ ] **Step 5:** Commit.

### Task 7: STEP-Export und -Import

**Files:**
- Modify: `crates/planora-step/src/topology.rs:81-147` und `lib.rs:159` (`write_step`)
- Modify: `crates/planora-step/src/read/topo.rs:1101-1104, 2155-2162`
- Test: `crates/planora-step/tests/nonmanifold.rs` (neu, in all.rs eintragen)

**Interfaces:**
- Consumes: `split_into_manifold` (Task 3).
- Produces: Export schreibt je Teil aus `split_into_manifold` ein `MANIFOLD_SOLID_BREP`.

- [ ] **Step 1: Failing tests:** `export_nm_body_writes_two_manifold_solids` (Text enthält genau 2 `MANIFOLD_SOLID_BREP` und 2 `CLOSED_SHELL`), `roundtrip_gives_two_bodies` (Export → Import → 2 Körper, je 1000 mm³), `import_single_closed_shell_with_pinch_edge` (handgeschriebene STEP-Datei mit einer `CLOSED_SHELL` und 4-fach benutzter Kante → 1 Körper, 2000 mm³).
- [ ] **Step 2–4:** FAIL, umsetzen, grün; gewöhnlicher Export byte-gleich zu vorher (vorhandene STEP-Tests grün).
- [ ] **Step 5:** Commit.

### Task 8: App, Zeichnung, Kollision, Doku

**Files:**
- Modify nach Befund: `crates/planora-app/src/interference_job.rs:121-154`, `crates/planora-drawing/src/section.rs:665,696`, `crates/planora-app/src/state.rs:3247` (mesh_inexact)
- Modify: `docs/superpowers/offene-punkte.md` (TP 5a: Behelfe entfernt, nicht-mannigfaltig wie Fusion, gekrümmte Berührung offen), `docs/funktionen.md`
- Test: `crates/planora-app/tests/…`

- [ ] **Step 1: Failing tests:** `nm_body_is_not_inexact` (App-Zustand mit Kante-an-Kante-Körper: kein „ungenau“, Volumen 2000 in den Eigenschaften), `interference_of_edge_touching_boxes_is_contact_not_overlap` (wie bisher keine Durchdringung), `section_through_pinch_edge` (Schnitt durch die Klemmkante liefert gültige Schnittfläche).
- [ ] **Step 2–4:** umsetzen, `cargo test -p planora-app -p planora-drawing` grün.
- [ ] **Step 5:** Doku nachziehen, Commit.

## Fundstellen (Erkundung 2026-12-15)

- Prüfung: `validate.rs:237` (`total != 2`), `:240` (`forward != 1 || backward != 1`), Euler `:267-291`.
- Boolean: `boolean/mod.rs:283-289` (Split-Zweig), `:509-516` (`result_error`), `sew.rs:126-182` (Nähen hängt weitere Benutzungen an), `:318-339` (Shells), `:357-508` (Keil-Trennung).
- Lumps: `lumps.rs:22-69` shell-basiert, `:130` `gather_lumps`.
- Netz/Masse: `planora-mesh/src/check.rs:9-43`, `mass.rs:77`; `planora-measure/src/mass.rs:475-488`; App `state.rs:3247`, `mass_cache.rs:322`.
- Verrunden: `blend/topo.rs:52-102` (einzige Sperre), `blend/corner.rs`, `topo.rs:186-208`.
- Feature: `combine.rs:322-362, 471-519, 583-642`, `compute.rs:477-482`, `extrude_build.rs:708-726`, `refs.rs:223-320`.
- STEP: `planora-step/src/topology.rs:81-215`, `read/topo.rs:1101-1104, 2155-2162`.
