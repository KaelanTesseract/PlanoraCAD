# TP 6 Raumkurven, Etappe 1 – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Zwei Zylinder in jeder Lage werden exakt geschnitten (Querbohrung, T-Stück, Kreuzstück). Die Kanten bleiben im Körper „exakt“, und keine Boolesche Operation liefert mehr still eine Lücke.

**Architecture:**
- Ein neues Modul `boolean/quadric_pair.rs` rechnet Zylinder–Zylinder über den Winkel θ auf Zylinder A. Je θ ergibt sich eine quadratische Gleichung in der Höhe.
  - Singuläre Lagen (gleiche Radien, sich schneidende Achsen) liefern zwei `Curve::Ellipse`.
  - Alle anderen Lagen liefern eine eng interpolierte `Curve::Nurbs`. Sie trägt das Kennzeichen `exact_quadric` in `NurbsCurve`.
- Alle Freiform-Abfragen im Kernel gehen über eine neue Funktion `curve_is_freeform`. Sie wertet das Kennzeichen aus.
- Die Lückenprüfung sitzt an zwei Stellen: als Vollständigkeitsprüfung in `nurbs_ssi` und als Endenprüfung nach `imprint`.

**Tech Stack:** Rust-Workspace PlanoraCAD (`planora-math`, `planora-kernel`, `planora-step`, `planora-drawing`, `planora-i18n`), cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-17-tp6-raumkurven-design.md`. Etappe 1 umfasst die Abschnitte 1, 2, 4, 5 und 6 der Spec (Fälle 1–7). Etappe 2 bekommt einen eigenen Plan.

## Global Constraints

- **Arbeitsort:** nur Worktree `D:\Testumgebung\PlanoraCAD-tp6`, Zweig `feature/tp6-raumkurven`. Bei Code-Fragen zuerst `graphify query "<frage>"` im Repo `D:\Testumgebung\PlanoraCAD` (der Graph liegt nur dort), dann die Dateien lesen. Zeilennummern stammen von master 8eba1750.
- **Vorbild Fusion:** Verhalten wie Autodesk Fusion. Kein Autodesk-Material im Repo, also keine Symbole, Texte, Bilder und keine Zitate über 15 Wörter. Messwerte sind erlaubt.
- **Texte:** nur über `tr!`. Jeder neue Schlüssel steht in `crates/planora-i18n/languages/de.ftl` **und** `en.ftl`. Kommentare deutsch; Log-, Panic- und Assert-Texte englisch.
- **Genauigkeit:** Kurvenpunkte der exakten Wege liegen auf beiden Flächen innerhalb von `0.5 * tol.linear`, auch zwischen den Stützpunkten.
- **Toleranzen:** Schwellen werden aus `Tolerance` abgeleitet, keine neuen festen Epsilon-Werte. Ausnahme ist eine benannte Konstante mit Kommentar, deren Wert ein Test belegt (z. B. `MAX_EXACT_POINTS`).
- **Kein neues Dateiformat:** `FORMAT_VERSION` bleibt 36. Keine neue Abhängigkeit.
- **Schalter:** Die neuen exakten Wege laufen nur, wenn `compare::shortcuts()` gilt, wie bei `plane_cone` in `imprint::meeting`. Ohne Schalter läuft der bisherige C15-Weg unverändert. (Vermerk nach der Schlussprüfung: Die Prüfungen aus Task 7 und 8 laufen auch ohne `shortcuts()`; der C15-Weg rechnet dieselben Schnitte, meldet Lücken aber jetzt. Siehe `offene-punkte.md`, TP 6, „Grenzen der Sicherheitsnetze“.)
- **Budget und Parallelität:** Die neuen Wege rufen `super::budget::check()?` auf wie die übrigen Schnittwege. Paare ohne Freiform laufen parallel (`budget::par_map`).
- **Cargo:** Jeder Lauf mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Nie `cargo … | head`; die Ausgabe in eine Datei im Scratchpad leiten und ganz lesen.
- **Tests:**
  - Neue Testdatei: danach `python tools/bundle-tests.py`.
  - Eine Datei: `cargo nextest run -p planora-kernel -E 'test(/^datei::/)'`.
  - Unit-Tests in `src`: `cargo nextest run -p <crate> --lib -E 'test(/name/)'`.
- **Volltest vor dem Merge:** `powershell -File tools\pruefung.ps1`, danach `-Linux`, beide GRUEN. Danach WSL aufräumen.
- **Ablauf:** Handtest nur mit Go von Dennis. Merge nur auf „bitte mergen“.

## Review Focus

1. **Bohrung genau auf der Naht der Welle:** Die Naht von Zylinder A liegt bei θ = 0. Eine Bohrung, deren Schnittkurve die Naht kreuzt, muss eine geschlossene Kante ohne Sprung ergeben (Test in Task 3: `cross_hole_across_the_seam_is_closed`).
2. **Bohrung durch eine schon gebohrte Welle (zweite Operation):** Der Körper mit exakter NURBS-Kante darf nicht in den Freiform-Weg fallen (Test in Task 5: `second_cross_hole_stays_on_the_simple_path`).
3. **Fast gleiche Radien (r_b = r_a − 1e-4):** Die Äste liegen sehr dicht beieinander. Erwartet wird ein richtiges Ergebnis oder der Rückfall auf C15, nie ein falscher Körper (Test in Task 4: `nearly_equal_radii_are_right_or_fall_back`).
4. **Gedrehter oder verschobener Körper mit exakter Kante:** Nach `Solid::transformed` muss das Kennzeichen erhalten bleiben (Test in Task 1: `transformed_keeps_exact_quadric`).
5. **Sehr schlanke Bohrung (r_b = 0,05 in r_a = 50):** Die Interpolation braucht dort mehr Punkte. Erwartet werden die Genauigkeit `0.5 * tol.linear` oder der Rückfall, nie ein Abbruch durch Panik (Test in Task 3: `thin_hole_in_thick_shaft_meets_the_accuracy`).

---

### Task 0: Fusion-Messung

**Files:**
- Modify: `docs/superpowers/specs/2026-12-17-tp6-raumkurven-design.md` (Abschnitt 6, Tabelle um Messwerte ergänzen)

**Interfaces:**
- Produces: Die Messwerte je Fall 1–7. Sie sind die Sollwerte der Tests in Task 3, 4 und 6.
  - Flächenzahl, Kantenzahl und Eckenzahl
  - Kantenart (geschlossen / offen / Kreuzung)
  - Volumen auf 6 Stellen
  - ob „Abrunden r = 1“ an der Schnittkante gelingt

- [ ] **Step 1:** Fusion-Werkzeuge laden. Ein ToolSearch mit `select:mcp__Autodesk_Fusion__fusion_mcp_execute,mcp__Autodesk_Fusion__fusion_mcp_read`. Fusion muss laufen. Läuft es nicht, Dennis fragen und anhalten.
- [ ] **Step 2:** Die Fälle 1–7 der Spec per API in einem neuen, nicht gespeicherten Dokument bauen. Messen über `BRepBody.faces/edges/vertices.count`, `edge.geometry.curveType`, `body.physicalProperties.volume` (Fusion rechnet in cm³, umrechnen) und einen Abrunden-Versuch r = 1 mm an allen Schnittkanten.
- [ ] **Step 3:** Die Werte als Tabelle in Abschnitt 6 der Spec eintragen. Weicht Fusion vom Entwurf ab (Kanten am T-Stück ungeteilt, Fall 3 abgelehnt), steht das unter „Abweichung vom Entwurf“, und die betroffenen Tasks werden angepasst. Wächst der Umfang deutlich: anhalten und Dennis fragen.
- [ ] **Step 4:** Das Fusion-Dokument ohne Speichern schließen.
- [ ] **Step 5: Commit** `TP 6 Task 0: Fusion-Messung der Prüfkörper`

### Task 1: Kennzeichen `exact_quadric` und `curve_is_freeform`

**Files:**
- Modify: `crates/planora-math/src/nurbs/curve.rs:10-14` (Feld) und `:178` (`transformed` behält das Feld)
- Modify: `crates/planora-kernel/src/boolean/mod.rs:84-90` (`face_is_freeform`, `seg_is_freeform`, `has_freeform`)
- Modify: alle 12 Stellen `matches!(…Curve::Nurbs…)` in `crates/planora-kernel/src/{blend/build.rs, boolean/imprint.rs, boolean/mod.rs, boolean/roots.rs, boolean/section.rs, validate.rs}`, soweit sie „Freiform?“ fragen. Stellen, die die Darstellung brauchen (Parameterbereich, Auswertung), bleiben.
- Modify: `crates/planora-kernel/src/transform.rs:63` (`transform_curve`)
- Test: `crates/planora-math/tests/nurbs_exact_flag.rs` (neu), `crates/planora-kernel/tests/exact_quadric_flag.rs` (neu)

**Interfaces:**
- Produces:
  - `NurbsCurve::with_exact_quadric(self) -> NurbsCurve`, `NurbsCurve::is_exact_quadric(&self) -> bool`. Neues privates Feld `exact_quadric: bool`, Vorgabe `false`. Es zählt nicht zur Gleichheit (`PartialEq` von Hand oder Feld beim Vergleich auslassen). Alte Vergleiche bleiben so bitgleich.
  - `pub fn curve_is_freeform(c: &Curve) -> bool` in `crates/planora-kernel/src/geometry.rs`: `matches!(c, Curve::Nurbs(n) if !n.is_exact_quadric())`.
  - `validate::edge_surface_tol` gibt für exakte Kurven `point_surface_tol(surface, tol)` zurück.

- [ ] **Step 1: Failing tests**
  - `nurbs_exact_flag::flag_defaults_to_false_and_survives_transform`: `fit(...)` → `!is_exact_quadric()`. Dann `with_exact_quadric()` → `true`, und `transformed(|p| p + DVec3::X)` liefert weiter `true`.
  - `exact_quadric_flag::transformed_keeps_exact_quadric`: Ein Körper mit einer Kante `Curve::Nurbs(c.with_exact_quadric())`, gedreht mit `Solid::transformed`. Danach ist die Kante weiter exakt und `curve_is_freeform` ist `false`.
  - `exact_quadric_flag::edge_tolerance_of_an_exact_curve_is_linear`: `edge_surface_tol(&exact, &cyl, &tol) == tol.linear`, für eine nicht gekennzeichnete NURBS `== 1e-5`.
- [ ] **Step 2:** Die Tests laufen lassen. Erwartet: FAIL, weil die Funktionen fehlen.
- [ ] **Step 3:** Feld, Methoden und `curve_is_freeform` umsetzen. Die 12 Abfragestellen umstellen.
- [ ] **Step 4:** Die Tests laufen lassen. Erwartet: PASS. Dazu `cargo nextest run -p planora-kernel` ganz grün, weil sich ohne gesetztes Kennzeichen nichts ändert.
- [ ] **Step 5: Commit** `TP 6 Task 1: Kennzeichen exact_quadric, curve_is_freeform`

### Task 2: Lücken nachweisen (rote Tests zuerst)

**Files:**
- Modify: `crates/planora-kernel/tests/nurbs_ssi_stress.rs:266-340`
- Create: `crates/planora-kernel/tests/boolean_gap_stress.rs`

**Interfaces:**
- Produces:
  - `run_set` zählt zusätzlich `st.silent_gap`: Kreuzungspunkte der Bodenwahrheit, die weiter als `GAP_TOL = 10.0 * NURBS_FIT_TOL` von jeder ausgegebenen Kurve liegen. Das prüft jetzt `check` mit `assert_eq!(st.silent_gap, 0)`.
  - In `boolean_gap_stress.rs`: dieselben Zufallspaare (gleiche `Rng`-Saat) als Körper, gerechnet über `boolean(.., BoolOp::Difference, ..)`. Ein Ergebnis ist entweder `Err(..)` oder ein Körper, dessen Volumen zur Bodenwahrheit passt (Rasterintegral, relative Abweichung ≤ 1e-3).

- [ ] **Step 1:** In `truth` die Kreuzungspunkte auf beide Flächen verfeinern (Newton auf die beiden Implizitfunktionen), damit `GAP_TOL` messbar ist. Den Test `a_small_random_set_is_never_wrong_and_rarely_refused` mit `silent_gap` laufen lassen.
- [ ] **Step 2:** Den großen Satz im Release laufen lassen: `cargo nextest run -p planora-kernel --release --run-ignored only -E 'test(/random_pairs_are_never_wrong/)'`. Erwartet: FAIL mit silent_gap > 0, also das Nachstellen der „7 von 1000“. Zahl und Art der Fälle ins Protokoll (Scratchpad) schreiben: Teil eines Astes oder ganzer kleiner Ast, offene Enden ja/nein.
- [ ] **Step 3:** `boolean_gap_stress.rs` mit `#[ignore = "Belastungstest, nur --release"]` anlegen, `python tools/bundle-tests.py`. Erwartet: FAIL an denselben Fällen.
- [ ] **Step 4: Commit** `TP 6 Task 2: stille Lücken in der Zufallsprüfung sichtbar` (rote Tests ignoriert lassen, damit der Zweig grün bleibt; die Fallnummern stehen im Kommentar).

### Task 3: Zylinder–Zylinder allgemein

**Files:**
- Create: `crates/planora-kernel/src/boolean/quadric_pair.rs`
- Modify: `crates/planora-kernel/src/boolean/mod.rs` (`mod quadric_pair;`)
- Test: `crates/planora-kernel/tests/quadric_cylinders.rs` (neu)

**Interfaces:**
- Consumes: `NurbsCurve::with_exact_quadric` (Task 1), `NurbsCurve::fit` (`planora-math/src/nurbs/fit.rs:47`).
- Produces:
  - `pub(super) fn cylinder_cylinder(fa: &Frame, ra: f64, fb: &Frame, rb: f64, tol: &Tolerance) -> SurfaceIntersection` für nicht parallele Achsen. Ergebnis: `Curves` (exakt gekennzeichnet), `Touch`, `None` oder `Unsupported` (Rückfall auf C15).
  - `pub(super) const MAX_EXACT_POINTS: usize`: Höchstzahl der Stützpunkte je Ast. Der Wert ist im Test belegt.
  - Tangentiale Lage (Fall 3): `Touch`, wenn sich die Flächen nur berühren. Schneiden und Berühren zugleich ergibt `Unsupported`. Gilt nach Task 0 etwas anderes, gilt Fusion.

- [ ] **Step 1: Failing tests** in `quadric_cylinders.rs`. Alle Prüfpunkte (1000 je Kurve) liegen auf beiden Zylindern ≤ `0.5e-6`, und jede Kurve ist `is_exact_quadric()`.
  - `through_hole_gives_two_closed_curves`: Welle r 10 (Achse Z), Bohrung r 4 (Achse X, durch die Mitte) → 2 geschlossene Kurven.
  - `offset_hole_gives_two_closed_curves`: Bohrung um 3 versetzt → 2 geschlossene Kurven.
  - `grazing_hole_gives_one_closed_curve`: Achsabstand 8, r 4 → 1 geschlossene Kurve.
  - `oblique_hole_60_degrees`: → 2 geschlossene Kurven.
  - `tangent_hole_is_touch`: Achsabstand 6, r 4 → `Touch`.
  - `apart_is_none`: Achsabstand 15 → `None`.
  - `cross_hole_across_the_seam_is_closed` (Review Focus 1): Bohrung auf θ = 0 der Welle → geschlossen, kein Sprung > `tol.linear`.
  - `thin_hole_in_thick_shaft_meets_the_accuracy` (Review Focus 5): r 0,05 in r 50 → Genauigkeit erreicht oder `Unsupported`, keine Panik.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL, weil die Funktion fehlt.
- [ ] **Step 3:** `cylinder_cylinder` umsetzen. Der Rechenweg, den Signatur und Tests offen lassen:
  ```text
  Mantellinie von A bei θ:  P(θ,h) = o_a + ra(cosθ x_a + sinθ y_a) + h z_a
  Abstand² zur Achse von B = rb²  →  α h² + β(θ) h + γ(θ) = 0,  α = 1 − (z_a·z_b)²
  D(θ) = β² − 4αγ;  Nullstellen von D (Bisektion auf 4096 gleichen θ-Stücken, dann Newton)
  teilen [0, 2π) in Bereiche mit D > 0. Jeder Bereich gibt zwei Äste h±(θ);
  an Nullstellen von D treffen sie sich (Wende). Zwei Äste eines Bereichs bilden eine geschlossene
  Kurve; ein Bereich über die Naht wird über θ = 2π hinweg fortgesetzt.
  Stützpunkte: θ-Schritte adaptiv bis Abstand zwischen Sehne und Kurve ≤ 0.25 * tol.linear,
  dichter in der Nähe der Nullstellen von D (dort ist h(θ) nicht glatt in θ: über die Bogenlänge
  oder über h parametrisieren). Dann `NurbsCurve::fit(pts, 0.25 * tol.linear)`, Prüfung an
  1000 Stellen gegen beide Flächen; über 0.5 * tol.linear oder mehr als MAX_EXACT_POINTS → Unsupported.
  ```
- [ ] **Step 4:** Laufen lassen. Erwartet: PASS.
- [ ] **Step 5: Commit** `TP 6 Task 3: Zylinder–Zylinder exakt`

### Task 4: Singuläre Lagen (T-Stück, Kreuzstück)

**Files:**
- Modify: `crates/planora-kernel/src/boolean/quadric_pair.rs`
- Test: `crates/planora-kernel/tests/quadric_cylinders.rs`

**Interfaces:**
- Produces:
  - In `cylinder_cylinder` gilt: Achsabstand ≤ `tol.linear` und `|ra − rb| ≤ tol.linear` → zwei `Curve::Ellipse` in den beiden Winkelhalbierenden-Ebenen der Achsen. Halbachsen: `r` und `r / sin(φ/2)` bzw. `r / cos(φ/2)`, φ = Winkel der Achsen.
  - `pub(super) fn curve_crossings(cs: &[Curve], tol: &Tolerance) -> Vec<DVec3>`: Schnittpunkte der Kurven untereinander. Für zwei Ellipsen exakt, sonst über `planora_math`-Abstand, Newton bis `tol.linear`.

- [ ] **Step 1: Failing tests**
  - `equal_radii_perpendicular_give_two_ellipses`: r 10/10, Achsen Z und X durch den Ursprung → 2 Ellipsen (Halbachsen 10 und 10·√2), 2 Kreuzungspunkte `(0, ±10, 0)` aus `curve_crossings`.
  - `equal_radii_oblique_give_two_ellipses`: φ = 60° → Halbachsen 10/sin30° und 10/cos30°.
  - `offset_equal_radii_are_two_curves`: Achsabstand 0,5 → kein singulärer Fall, 2 geschlossene exakte NURBS (Fall 6).
  - `nearly_equal_radii_are_right_or_fall_back` (Review Focus 3): r 10 und 10 − 1e-4 → Genauigkeit erreicht oder `Unsupported`.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Laufen lassen. Erwartet: PASS.
- [ ] **Step 5: Commit** `TP 6 Task 4: T-Stück und Kreuzstück als zwei Ellipsen`

### Task 5: Einbinden in den Booleschen Weg

**Files:**
- Modify: `crates/planora-kernel/src/boolean/surfsurf.rs:128-145` (Zweig `Cylinder, Cylinder` ruft `quadric_pair::cylinder_cylinder` statt `Unsupported`, nur mit `compare::shortcuts()`)
- Modify: `crates/planora-kernel/src/boolean/imprint.rs:369-433` (`meeting`): `freeform` aus `curve_is_freeform` der Ergebniskurven statt `true`; Kreuzungspunkte (`curve_crossings`) zu den Haltepunkten in `pair_sections`
- Modify: `crates/planora-kernel/tests/imprint.rs:70-86` (`crossing_equal_cylinders_are_refused_with_a_reason` → wird `crossing_equal_cylinders_imprint_two_ellipses`)
- Modify: Vergleichstests mit `legacy_paths_for_tests`, die Zylinder–Zylinder treffen: Vergleich innerhalb `NURBS_EDGE_TOL`
- Test: `crates/planora-kernel/tests/boolean_cross_hole.rs` (neu)

**Interfaces:**
- Consumes: `cylinder_cylinder`, `curve_crossings` (Task 3/4), `curve_is_freeform` (Task 1).

- [ ] **Step 1: Failing tests** in `boolean_cross_hole.rs`. Jeder Ergebniskörper besteht `validate`. Die Sollwerte (Flächen, Kanten, Ecken, Volumen auf 1e-6 relativ) stammen aus Task 0.
  - `cross_hole_through_the_middle` (Fall 1): Welle Ø20 × 40 minus Bohrung Ø8.
  - `offset_cross_hole` (Fall 2), `tangent_cross_hole` (Fall 3, Ergebnis wie Fusion).
  - `tee_of_equal_pipes` (Fall 4): Vereinigen zweier Ø20-Zylinder; die Kanten treffen sich an zwei Ecken wie gemessen.
  - `cross_of_equal_pipes` (Fall 5), `offset_equal_pipes` (Fall 6), `oblique_hole` (Fall 7).
  - `second_cross_hole_stays_on_the_simple_path` (Review Focus 2): Fall 1, dann eine zweite Bohrung Ø6 um 90° gedreht. `has_freeform` des Zwischenkörpers ist `false`, das Ergebnis ist gültig.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `boolean_cross_hole` muss PASS sein. Danach `cargo nextest run -p planora-kernel` und `-p planora-drawing` ganz grün; angepasste Vergleichstests einzeln begründen.
- [ ] **Step 5:** Messtests im Release (`--run-ignored only`, Filter wie in `tools/pruefung.ps1`) prüfen. Die Zeiten dürfen nicht schlechter werden als auf master.
- [ ] **Step 6: Commit** `TP 6 Task 5: Querbohrung und T-Stück im Booleschen Weg`

### Task 6: STEP-Import setzt das Kennzeichen

**Files:**
- Modify: `crates/planora-step/src/read/topo.rs:468` (Kante mit `Curve::Nurbs`)
- Test: `crates/planora-step/tests/read_weld.rs` (Fall „Querbohrung“ um Z. 1165) oder neue Datei `read_exact_quadric.rs`

**Interfaces:**
- Produces: `pub fn exact_on_quadrics(c: &NurbsCurve, a: &Surface, b: &Surface, tol: &Tolerance) -> bool` in `crates/planora-kernel/src/validate.rs`. Bedingung: beide Flächen Zylinder, Kegel oder Kugel und 256 gleichmäßige Prüfpunkte ≤ `tol.linear` auf beiden.

- [ ] **Step 1: Failing test** `step_cross_hole_edges_are_exact`: Den eigenen Körper aus Fall 1 nach STEP schreiben und wieder lesen. Alle Kanten zwischen den zwei Zylinderflächen sind danach `is_exact_quadric()`.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL.
- [ ] **Step 3:** Umsetzen: Beim Lesen jede NURBS-Kante zwischen zwei Quadriken mit `exact_on_quadrics` prüfen und gegebenenfalls kennzeichnen.
- [ ] **Step 4:** Laufen lassen. Erwartet: PASS, `-p planora-step` grün.
- [ ] **Step 5: Commit** `TP 6 Task 6: STEP-Import erkennt exakte Schnittkanten`

### Task 7: Vollständigkeitsprüfung im Schnittrechner

**Files:**
- Modify: `crates/planora-kernel/src/boolean/nurbs_ssi/mod.rs:421-470` (`run`), `nurbs_ssi/edges.rs`, `nurbs_ssi/seeds.rs`
- Modify: `crates/planora-i18n/languages/{de,en}.ftl` (neuer Schlüssel `kernel-ssi-incomplete`)
- Test: `crates/planora-kernel/tests/nurbs_ssi_stress.rs`, `crates/planora-kernel/tests/nurbs_ssi.rs`

**Interfaces:**
- Produces:
  - `fn check_complete(&mut self, branches: &[Branch]) -> Result<(), String>` in `nurbs_ssi/mod.rs`. Sie läuft in `run` nach `march::join` und vor `fit_branch`.
  - Prüfungen nach Spec Abschnitt 4 (i)–(iii):
    - Jeder Randtreffer aus dem Kantenlauf liegt ≤ `self.same` an einem Ast.
    - Jeder innere Startpunkt, der zu einem Ast führte, ebenso.
    - Jede Stelle mit parallelen Normalen, die der Rechner als möglichen Schleifenkern kennt, liegt in einer gefundenen geschlossenen Schleife oder ist als Berührung erklärt.
  - Verletzung: einmal `march` ab der Stelle neu starten und erneut `join`. Bleibt sie, folgt `Err(msg_incomplete())` (Text `kernel-ssi-incomplete`, sinngemäß „Der Schnitt ist unvollständig; das Ergebnis wäre falsch“).

- [ ] **Step 1:** Mit den Fällen aus Task 2 (Fallnummern im Kommentar) einen festen Test `a_short_piece_next_to_a_closed_loop_is_not_lost` in `nurbs_ssi.rs` anlegen. Er erwartet Kurven ohne Lücke oder `Unsupported`, nie eine Lücke. Erwartet zuerst: FAIL.
- [ ] **Step 2:** `check_complete` umsetzen, mit Neustart und Meldung, dazu Schlüssel in `de.ftl` und `en.ftl`.
- [ ] **Step 3:** Laufen lassen: der feste Test PASS. Dazu `random_pairs_are_never_wrong_and_rarely_refused` im Release mit `silent_gap == 0`; der Ignore-Hinweis aus Task 2 entfällt. Die übrigen Grenzen in `check` (Ablehnungsquote) bleiben erfüllt.
- [ ] **Step 4: Commit** `TP 6 Task 7: Vollständigkeitsprüfung im Schnittrechner`

### Task 8: Endenprüfung nach `imprint`

**Files:**
- Modify: `crates/planora-kernel/src/boolean/imprint.rs` (nach dem Sammeln der `PairSections`)
- Modify: `crates/planora-kernel/src/boolean/error.rs` (neue Variante), `crates/planora-i18n/languages/{de,en}.ftl` (`kernel-boolean-intersection-gap`)
- Test: `crates/planora-kernel/tests/imprint.rs`, `crates/planora-kernel/tests/boolean_gap_stress.rs`

**Interfaces:**
- Produces:
  - `BooleanError::IntersectionGap { a: &'static str, b: &'static str }`. Der Text kommt über `tr!` mit beiden Flächennamen (`surface_label`). In `is_limit` (error.rs Z. 83) zählt die Variante wie `FreeformLimit`.
  - `fn check_ends(work: &[FaceWork], origin: &[Vec<(usize, f64)>]) -> Result<(), BooleanError>`. Je Stück merkt `origin` das Partnerpaar und `ptol`. Jedes Ende liegt (a) auf dem Rand der Fläche, (b) an einem anderen Ende derselben Fläche oder (c) an einem Halte- bzw. Kreuzungspunkt. Toleranz: die eigene `ptol`, bei zwei Enden die größere der beiden.
  - ~~Abgleich der Stücklänge zwischen den Partnerflächen eines Paars: Abweichung ≤ `4 * ptol` je Stückende.~~ Entfallen: Beide Seiten kommen aus derselben Stückliste, der Abgleich könnte nichts prüfen (Kommentar in `pair_sections`).

- [ ] **Step 1: Failing test** `a_cut_curve_with_an_open_end_is_reported`: Ein `FaceWork` mit einem künstlich gekürzten Stück (Test-Hilfe im Modul, `#[cfg(test)]`) → `Err(IntersectionGap)`.
- [ ] **Step 2:** Umsetzen.
- [ ] **Step 3:** Laufen lassen: der Test PASS. Dazu `cargo nextest run -p planora-kernel -p planora-feature -p planora-drawing` ganz grün; es darf keinen neuen Fehlalarm in vorhandenen Tests geben. Danach `boolean_gap_stress` im Release: 0 falsche Körper.
- [ ] **Step 4: Commit** `TP 6 Task 8: Endenprüfung nach dem Einprägen`

### Task 9: Doku, Prüfkörper, Aufräumen

**Files:**
- Modify: `docs/superpowers/offene-punkte.md` (Z. 28 „Nur Stufe A“, Z. 236 ff. „Seltene stille Fehler“, Z. 448 „Kernel-Grenze“, Abschnitt TP 6 neu mit Abweichungen gegen Fusion aus Task 0 und dem Ergebnis „Abrunden r = 1“ als offenem Punkt für später)
- Modify: `crates/planora-drawing/tests/common/model.rs:1091-1110` (`cylinder_cross_hole` mit echter runder Bohrung); die betroffenen Referenzen in `planora-drawing` neu erzeugen und Unterschiede begründen
- Modify: `crates/planora-kernel/tests/blend_stage1_fixes.rs:173` (Kommentar)
- Modify: `CHANGELOG.md` (unveröffentlichter Abschnitt: Querbohrung und T-Stück exakt, keine stillen Lücken)

- [ ] **Step 1:** Doku und Kommentare nachziehen.
- [ ] **Step 2:** Prüfkörper umstellen. `cargo nextest run -p planora-drawing` grün.
- [ ] **Step 3:** In `D:\Testumgebung\PlanoraCAD` (nach dem Merge) bzw. hier `graphify . --update --code-only`. `graphify-out/` nicht committen.
- [ ] **Step 4:** Volltests `tools\pruefung.ps1` und `-Linux` nacheinander im Hintergrund, beide GRUEN. Danach WSL aufräumen (`/root/target-s6`, `/root/PlanoraCAD/target` löschen, `df -h /`).
- [ ] **Step 5:** Abschnitt „Handtest“ in `offene-punkte.md`, Liste für Dennis:
  - Querbohrung und T-Stück per Menü bauen
  - zweite Bohrung
  - Abrunden versuchen
  - Meldung bei Berührung
- [ ] **Step 6: Commit** `TP 6 Etappe 1: Doku und Prüfkörper`
