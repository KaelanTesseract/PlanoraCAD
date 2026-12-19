# TP 6 Raumkurven, Etappe 2 – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Diese Flächenpaare werden exakt geschnitten wie Zylinder–Zylinder in Etappe 1:
- Zylinder–Kegel
- Kegel–Kegel
- Kugel–Zylinder
- Kugel–Kegel außerhalb der Achse

Beispiele sind die Kegelsenkung schräg zur Welle und die Kugel außermittig auf der Welle. Die Kanten tragen das Kennzeichen `exact_quadric` und bleiben damit auf dem einfachen Weg.

**Architecture:**
- `boolean/quadric_pair.rs` wird zu einem Ordner. Der Rechenweg aus Etappe 1 (Winkel θ, quadratische Gleichung, Nullstellen von D(θ), Schleifen, Hermite-Kette) wird verallgemeinert. Er arbeitet dann mit einer **Geradenschar** (Mantellinien eines Zylinders oder Kegels) gegen eine **Quadrik** in impliziter Form (Zylinder, Kegel, Kugel).
- Eine Wahlfunktion legt fest, welche Fläche den Parameter θ gibt: Zylinder vor Kegel; ein Kegel nur, wenn seine Spitze nicht auf der anderen Fläche liegt; die Kugel nie.
- Ergebnisse auf dem falschen Kegelast werden verworfen. Ein unbeschränkter Ast führt zum Rückfall auf C15.
- Monge-Fälle (gemeinsame eingeschriebene Kugel) werden als zwei exakte Kegelschnitte gebaut. Die vorhandenen Schnitte von Ebene und Quadrik liefern sie.
- `imprint::meeting` ruft den allgemeinen Einstieg statt `cylinders` auf.

**Tech Stack:** Rust-Workspace PlanoraCAD (`planora-kernel`, `planora-step`, `planora-i18n`), cargo-nextest, Fusion-MCP für die Messung.

**Spec:** `docs/superpowers/specs/2026-12-17-tp6-raumkurven-design.md`, Abschnitte 1, 3, 5 und 6 (Fälle 8 und 9). Dazu der Etappe-1-Plan `docs/superpowers/plans/2026-12-17-tp6-raumkurven-etappe1.md`; dessen Kennzeichen, Lückenprüfung und STEP-Weg sind fertig und werden hier nur genutzt.

## Global Constraints

- **Arbeitsort:** nur Worktree `D:\Testumgebung\PlanoraCAD-tp6e2`, Zweig `feature/tp6-etappe2` (von master 6d915518). Bei Code-Fragen zuerst `graphify query "<frage>"` im Repo `D:\Testumgebung\PlanoraCAD` (der Graph liegt nur dort), dann die Dateien lesen. Zeilennummern stammen von master 6d915518.
- **Vorbild Fusion:** Verhalten wie Autodesk Fusion. Kein Autodesk-Material im Repo, also keine Symbole, Texte, Bilder und keine Zitate über 15 Wörter. Messwerte sind erlaubt.
- **Texte:** nur über `tr!`. Jeder neue Schlüssel steht in `crates/planora-i18n/languages/de.ftl` **und** `en.ftl`. Kommentare deutsch; Log-, Panic- und Assert-Texte englisch.
- **Genauigkeit:** Kurvenpunkte der exakten Wege liegen auf beiden Flächen innerhalb von `0.5 * tol.linear`, auch zwischen den Stützpunkten (Prüfung an `VERIFY_SAMPLES` Stellen wie in Etappe 1).
- **Toleranzen:** Schwellen werden aus `Tolerance` abgeleitet, keine neuen festen Epsilon-Werte. Ausnahme ist eine benannte Konstante mit Kommentar, deren Wert ein Test belegt. `MAX_EXACT_POINTS` (1024) bleibt.
- **Kein neues Dateiformat:** `FORMAT_VERSION` bleibt 36. Keine neue Abhängigkeit.
- **Schalter:** Die neuen exakten Wege laufen nur mit `compare::shortcuts()`, wie Zylinder–Zylinder in `imprint::meeting`. Ohne Schalter bleibt der C15-Weg unverändert.
- **Kein Rückschritt für Etappe 1:** `quadric_cylinders`, `boolean_cross_hole`, `exact_quadric_flag`, `imprint` und `read_exact_quadric` bleiben unverändert grün.
- **Budget und Parallelität:** `super::budget::check()?` je Paar wie bisher. Paare ohne Freiform laufen weiter parallel (`budget::par_map`).
- **Cargo:** Jeder Lauf mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Nie `cargo … | head`; die Ausgabe in eine Datei im Scratchpad leiten und ganz lesen.
- **Tests:** Neue Testdatei → `python tools/bundle-tests.py`. Eine Datei: `cargo nextest run -p planora-kernel -E 'test(/^datei::/)'`.
- **Volltest vor dem Merge:** `powershell -File tools\pruefung.ps1`, danach `-Linux`, beide GRUEN. Danach WSL aufräumen.
- **Ablauf:** Handtest nur mit Go von Dennis. Merge nur auf „bitte mergen“. Wächst die Etappe deutlich: anhalten und Dennis fragen.

## Review Focus

1. **Kegel über die Spitze hinaus:** `Surface::Cone` ist in der Parameterform doppelt (v jenseits der Spitze), in `distance` aber nur ein Ast. Eine Schleife auf dem falschen Ast darf nie als Kante erscheinen (Test in Task 2: `wrong_nappe_loops_are_dropped`).
2. **Unbeschränkter Ast:** Ein Zylinder genau unter dem Öffnungswinkel des Kegels ergibt einen parabelartigen Ast ins Unendliche. Erwartet wird `Unsupported` (Rückfall), nie eine abgeschnittene Kurve (Test in Task 2: `cylinder_along_a_cone_generatrix_falls_back`).
3. **Kegelspitze genau auf der anderen Fläche:** Erwartet werden ein Körper wie in Fusion mit der Spitze als Ecke oder ein benannter Fehler, nie eine Panik und nie ein stiller falscher Körper (Tests in Task 4: `apex_on_cylinder_is_a_vertex`, `apex_on_sphere_is_named`).
4. **Kugel berührt den Zylinder innen oder außen:** Berührung ohne Schnitt ergibt `Touch`, Berührung und Schnitt zugleich wird wie die Acht in Etappe 1 behandelt (Test in Task 3: `sphere_touching_cylinder_inside_is_touch`).
5. **Zweite Operation am Körper mit exakter Kegel- oder Kugelkante:** `has_freeform` bleibt `false` (Test in Task 5: `second_cut_on_countersunk_shaft_stays_simple`).

---

### Task 0: Fusion-Messung der Fälle 8–13

**Files:**
- Modify: `docs/superpowers/specs/2026-12-17-tp6-raumkurven-design.md` (Abschnitt 6: Prüfkörper 10–13 ergänzen, Messwerte 8–13)

**Interfaces:**
- Produces: je Fall die Flächen-, Kanten- und Eckenzahl, die Kantenart (geschlossen/offen, Freiform/Ellipse) und das Volumen auf 6 Stellen. Ob „Abrunden r = 1“ gelingt, nur messen. Das sind die Sollwerte von Task 5.

Aufbau wie Etappe 1, also Welle r 10, Achse Z, z −20…20. Volumen in mm³. Die Fälle 10–13 sind neu (Entscheidung Claude), damit jedes Paar und jede Sonderlage einen Prüfkörper hat:

| Nr. | Prüfkörper | Operation |
|---|---|---|
| 8 | Kegel, Spitze im Ursprung, Achse in der XZ-Ebene 60° zur Z-Achse, Höhe 30, Grundkreis r 16 | Welle minus Kegel |
| 9 | Kugel r 6, Mittelpunkt (8, 3, 5) | Welle plus Kugel |
| 10 | Kegelstumpf A: Achse Z, r 10 bei z −20, r 5 bei z 20. Kegelstumpf B: Achse X, r 2 bei x −30, r 6 bei x 30 | A minus B |
| 11 | Kegelstumpf A wie 10; Kugel r 5, Mittelpunkt (8, 0, 0) | A minus Kugel |
| 12 | Monge: Kegel mit Spitze bei (−20, 0, 0), Achse X, halber Öffnungswinkel 30°, bis x 30 (Abstand Ursprung–Mantel = 10 = Wellenradius) | Welle minus Kegel |
| 13 | Kegelspitze auf dem Mantel: Spitze bei (10, 0, −10), Achse Z, Höhe 20, Grundkreis r 8 (nach der Messung geändert, siehe Spec) | Welle minus Kegel |

- [ ] **Step 1:** Fusion-Werkzeuge laden. Ein ToolSearch mit `select:mcp__Autodesk_Fusion__fusion_mcp_execute,mcp__Autodesk_Fusion__fusion_mcp_read`. Fusion muss laufen. Läuft es nicht, Dennis fragen und anhalten.
- [ ] **Step 2:** Die Fälle 8–13 per API in einem neuen, nicht gespeicherten Dokument bauen und messen wie in Etappe 1 Task 0.
- [ ] **Step 3:** Die Werte in Abschnitt 6 der Spec eintragen, Abweichungen vom Entwurf unter „Abweichung vom Entwurf“. Liefert Fusion in Fall 12 keine zwei Ellipsen oder lehnt es Fall 13 ab, gilt Fusion, und Task 4 wird angepasst.
- [ ] **Step 4:** Das Fusion-Dokument ohne Speichern schließen.
- [ ] **Step 5: Commit** `TP 6 E2 Task 0: Fusion-Messung der Fälle 8–13`

### Task 1: Geradenschar gegen Quadrik (Umbau ohne neues Verhalten)

**Files:**
- Move: `crates/planora-kernel/src/boolean/quadric_pair.rs` → `crates/planora-kernel/src/boolean/quadric_pair/mod.rs`
- Create: `crates/planora-kernel/src/boolean/quadric_pair/ruled.rs` (Geradenschar und implizite Quadrik)
- Create: `crates/planora-kernel/src/boolean/quadric_pair/crossings.rs` (bisher `curve_crossings`, `cylinder_crossings` und Hilfen ab `quadric_pair.rs:776`)
- Test: `crates/planora-kernel/tests/quadric_cylinders.rs` (bleibt unverändert grün)

**Interfaces:**
- Produces:
  - `pub(super) enum Ruled { Cylinder { frame: Frame, radius: f64 }, Cone { frame: Frame, radius: f64, slope: f64 } }` mit `fn line(&self, t: f64) -> (DVec3, DVec3)` (Fußpunkt bei v = 0 und Richtung der Mantellinie bei θ, wie `Surface::point` in `geometry.rs:286`) und den ersten beiden Ableitungen nach θ.
  - `pub(super) struct Quadric` mit `fn from_surface(s: &Surface) -> Option<Quadric>` für Zylinder, Kegel, Kugel. `fn line_coeffs(&self, p: DVec3, d: DVec3) -> (f64, f64, f64)` liefert α, β, γ von `Q(p + h d) = α h² + β h + γ`.
    - Kegel: `|x⊥|² − (r + s·h)²`, also beide Äste.
    - `fn on_sheet(&self, x: DVec3, tol: &Tolerance) -> bool` ist beim Kegel `r + s·h ≥ −tol.linear`, sonst immer `true`.
  - `Pair` rechnet α(θ), β(θ), γ(θ), D(θ) und deren Ableitungen über `Ruled` und `Quadric`. In Etappe 1 war α konstant, jetzt hängt es von θ ab.
  - `cylinder_cylinder` und `cylinder_cylinder_counted` behalten Signatur und Ergebnis.

- [ ] **Step 1:** Den Ordner anlegen und die Kreuzungssuche verschieben. `cargo nextest run -p planora-kernel -E 'test(/^quadric_cylinders::|^boolean_cross_hole::|^imprint::|^exact_quadric_flag::/)'` muss grün sein.
- [ ] **Step 2: Failing unit test** in `ruled.rs`: `line_coeffs_match_the_implicit_form`. Für Zylinder, Kegel und Kugel ist `α h² + β h + γ` an 5 Stellen h gleich `Quadric::value(p + h d)` bis 1e-9 relativ. Beim Kegel ist `value` 0 für Punkte beider Äste.
- [ ] **Step 3:** `Ruled`, `Quadric` und den Umbau von `Pair` umsetzen. Die analytischen Ableitungen von D(θ) folgen aus α', β', γ' (Produktregel). Die Ableitungen prüft der Unit-Test `disc_derivs_match_finite_differences` gegen Differenzen mit Schritt `DIRECTION_STEP`.
- [ ] **Step 4:** Alle Tests aus Step 1 und `cargo nextest run -p planora-kernel` grün. Die Kurven der Etappe-1-Tests sind bitgleich zu vorher, gesichert über den Test `cylinder_results_unchanged`: Kontrollpunkte von Fall 1, 2 und 6 auf 1e-12 gegen vor dem Umbau gespeicherte Werte im Test.
- [ ] **Step 5: Commit** `TP 6 E2 Task 1: Geradenschar gegen Quadrik`

### Task 2: Zylinder–Kegel und Kegel–Kegel

**Files:**
- Modify: `crates/planora-kernel/src/boolean/quadric_pair/mod.rs`
- Modify: `crates/planora-kernel/src/boolean/mod.rs` (Testzugang `quadric_quadric_for_tests` wie `cylinder_cylinder_for_tests`, `mod.rs:76`)
- Test: `crates/planora-kernel/tests/quadric_cones.rs` (neu)

**Interfaces:**
- Consumes: `Ruled`, `Quadric`, `Pair` (Task 1).
- Produces:
  - `pub(super) fn quadric_quadric(a: &Surface, b: &Surface, tol: &Tolerance) -> SurfaceIntersection` und `quadric_quadric_counted(…) -> (SurfaceIntersection, usize)`. Ergebnis: `Curves` (exakt gekennzeichnet), `Touch`, `None` oder `Unsupported`. Zylinder–Zylinder geht unverändert an `cylinder_cylinder`.
  - `fn parameter_side(a: &Surface, b: &Surface, tol: &Tolerance) -> Option<(Ruled, Quadric)>`: zuerst ein Zylinder, dann ein Kegel, dessen Spitze mehr als `tol.linear` von der anderen Fläche entfernt ist, nie die Kugel. `None` heißt: kein sicherer Parameter (Task 4).
  - Nur Paare, die `intersect_surfaces` mit `Unsupported` ablehnt. Koaxiale Paare rechnet `revolve_pair` schon exakt.

- [ ] **Step 1: Failing tests** in `quadric_cones.rs`. Alle Prüfpunkte (1000 je Kurve) liegen auf beiden Flächen ≤ `0.5e-6`, jede Kurve ist `is_exact_quadric()`, und jede Kurve liegt auf dem richtigen Kegelast (`r + s·h ≥ 0`).
  - `countersink_oblique_to_shaft` (Fall 8): 1 geschlossene Kurve.
  - `cone_through_cone` (Fall 10): 2 geschlossene Kurven.
  - `cone_hole_off_centre`: Fall 10, Kegel B um 2 in Y versetzt → 2 geschlossene Kurven.
  - `wrong_nappe_loops_are_dropped` (Review Focus 1): Kegel mit Achse Z, Rahmen im Ursprung, r 5, Steigung 0,5 (Spitze bei z −10, Öffnung nach +Z), gegen Zylinder r 3 mit Achse X durch (0, 0, −30). Der Schnitt liegt nur auf dem Gegenast → `None`.
  - `cylinder_along_a_cone_generatrix_falls_back` (Review Focus 2): Zylinderachse parallel zu einer Mantellinie des Kegels → `Unsupported`.
  - `cone_apart_is_none`, `cone_touching_cylinder_is_touch`: Kegel tangential am Zylinder → `Touch`.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL.
- [ ] **Step 3:** Umsetzen. Was Signatur und Tests offen lassen:
  ```text
  α(θ) ≈ 0 (|α| ≤ tol.angular² bezogen auf |d|²): eine Wurzel wandert ins Unendliche.
    Das Paar hat dann einen unbeschränkten Ast → Unsupported (Rückfall C15).
    Wurzeln sonst über die stabile Form (q = −(β + sign(β)√D)/2, h = q/α, h = γ/q).
  Schleifen wie Etappe 1; danach je Schleife ein Punkt prüfen: auf beiden Flächen
    `on_sheet`? Nein → Schleife verwerfen (falscher Ast; ein Ast wechselt nur über die
    Spitze, die nach `parameter_side` nicht auf der Fläche liegt).
  Parameterkegel: die Mantellinie gilt nur für v mit r + s·v ≥ 0 (eigener Ast), sonst
    gehört der Punkt zum Gegenast desselben Kegels → mit `on_sheet` beider Flächen prüfen.
  ```
- [ ] **Step 4:** Laufen lassen. Erwartet: PASS. Dazu `quadric_cylinders` unverändert grün.
- [ ] **Step 5: Commit** `TP 6 E2 Task 2: Zylinder–Kegel und Kegel–Kegel exakt`

### Task 3: Kugel gegen Zylinder und Kegel

**Files:**
- Modify: `crates/planora-kernel/src/boolean/quadric_pair/mod.rs`
- Test: `crates/planora-kernel/tests/quadric_spheres.rs` (neu)

**Interfaces:**
- Consumes: `quadric_quadric`, `parameter_side` (Task 2). Die Kugel ist immer die `Quadric`-Seite.

- [ ] **Step 1: Failing tests** in `quadric_spheres.rs`, Prüfung wie Task 2:
  - `sphere_off_centre_on_shaft` (Fall 9): 1 geschlossene Kurve.
  - `sphere_off_axis_on_cone` (Fall 11): 1 geschlossene Kurve.
  - `sphere_through_shaft`: Kugel r 12, Mittelpunkt (3, 0, 0) gegen Welle r 10 → 2 geschlossene Kurven.
  - `sphere_touching_cylinder_inside_is_touch` (Review Focus 4): Kugel r 4, Mittelpunkt (6, 0, 0) gegen r 10 → `Touch`. Außen: Mittelpunkt (14, 0, 0) → `Touch`.
  - `sphere_apart_is_none`.
  - `sphere_centre_on_axis_stays_coaxial`: Mittelpunkt auf der Wellenachse. `intersect_surfaces` liefert schon zwei Kreise (`revolve_pair`); `quadric_quadric` wird dort nicht gebraucht, das Ergebnis bleibt zwei `Curve::Circle`.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL.
- [ ] **Step 3:** Umsetzen. Bei der Kugel ist α(θ) > 0 für jede Mantellinie, also gibt es keinen unbeschränkten Ast.
- [ ] **Step 4:** Laufen lassen. Erwartet: PASS.
- [ ] **Step 5: Commit** `TP 6 E2 Task 3: Kugel gegen Zylinder und Kegel exakt`

### Task 4: Kegelspitze und Monge-Fälle

**Files:**
- Modify: `crates/planora-kernel/src/boolean/quadric_pair/mod.rs`
- Modify: `crates/planora-kernel/src/boolean/imprint.rs` (Meldung bei Spitze ohne sicheren Weg)
- Modify: `crates/planora-i18n/languages/de.ftl`, `en.ftl` (Schlüssel `kernel-boolean-cone-apex`)
- Test: `crates/planora-kernel/tests/quadric_cones.rs`, `quadric_spheres.rs`

**Interfaces:**
- Consumes: `quadric_quadric` (Task 2, 3), `plane_cylinder` und `plane_cone_conic` (`surfsurf.rs`, `section.rs:565`) für die Kegelschnitte.
- Produces:
  - **Spitze der Nicht-Parameter-Fläche auf der Parameterfläche** (Fall 13): Der Weg findet dort eine doppelte Nullstelle von D wie die Acht in Etappe 1 (`Kind::Vertex`). Die Spitze wird Haltepunkt über `pair_crossings` (bisher `cylinder_crossings`, umbenannt, jetzt für alle Quadrikpaare).
  - **Keine sichere Parameterfläche** (`parameter_side` = `None`: Kugel–Kegel mit Spitze auf der Kugel, Kegel–Kegel mit beiden Spitzen auf der anderen Fläche): `Unsupported`. Der C15-Weg darf es versuchen. Scheitert auch er, meldet `meeting` statt `UnsupportedIntersection` den Fehler `BooleanError::Unsupported(tr!("kernel-boolean-cone-apex", a, b))`.
    - de: `Der Schnitt von { $a } mit { $b } läuft durch die Kegelspitze und lässt sich dort nicht sicher berechnen`
    - en: `The intersection of { $a } with { $b } passes through the cone apex and cannot be computed reliably there`
  - **Monge-Fall:** Die Achsen schneiden sich (Abstand ≤ `tol.linear`) in c, und c hat zu beiden Flächen denselben Abstand ρ > `tol.linear` (Unterschied ≤ `tol.linear`). Dann entstehen zwei Kegelschnitte.
    - Jede Ebene geht durch die zwei Kreuzungspunkte und einen dritten Punkt ihrer Schleife.
    - Die Kurve liefert der vorhandene Ebenenschnitt mit der Parameterfläche.
    - Liegen die Prüfpunkte nicht innerhalb `0.5 * tol.linear` auf der anderen Fläche, bleibt die NURBS-Lösung.
    - Zylinder–Zylinder mit gleichen Radien bleibt bei `equal_radii_ellipses`.

- [ ] **Step 1: Failing tests**
  - `apex_on_cylinder_is_a_vertex` (Fall 13, Review Focus 3): Kurven exakt; `pair_crossings` liefert die Spitze (10, 0, −10) bis `tol.linear`.
  - `apex_on_sphere_is_named` (Review Focus 3): Kugel r 5 im Ursprung, Kegel mit Spitze bei (5, 0, 0), Achse X → `quadric_quadric` gibt `Unsupported`, keine Panik. Im Booleschen Weg ist das Ergebnis gültig (C15) oder `BooleanError::Unsupported` mit dem Text aus `kernel-boolean-cone-apex`.
  - `monge_cylinder_cone_gives_two_ellipses` (Fall 12): 2 `Curve::Ellipse`, 2 Kreuzungspunkte.
  - `monge_cone_cone_gives_two_conics`: zwei gleiche Kegel (halber Öffnungswinkel 30°, Spitzen bei (−20, 0, 0) und (0, −20, 0), Achsen X und Y) → 2 Kegelschnitte.
  - `nearly_monge_is_right_or_falls_back`: Fall 12 mit Spitze bei x −20,001 → Genauigkeit erreicht oder `Unsupported`.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL.
- [ ] **Step 3:** Umsetzen. Die Schwelle „fast Monge“ wird aus `Tolerance` abgeleitet wie „fast singulär“ in Etappe 1.
- [ ] **Step 4:** Laufen lassen. Erwartet: PASS.
- [ ] **Step 5: Commit** `TP 6 E2 Task 4: Kegelspitze und Monge-Fälle`

### Task 5: Einbinden in den Booleschen Weg

**Files:**
- Modify: `crates/planora-kernel/src/boolean/imprint.rs:416-436` (`cylinders` → `quadrics`, ruft `quadric_quadric` für Zylinder/Kegel/Kugel-Paare; Kreuzungen über `pair_crossings`)
- Modify: Vergleichstests mit `legacy_paths_for_tests`, die eines der neuen Paare treffen: Vergleich innerhalb `NURBS_EDGE_TOL`, einzeln begründet
- Test: `crates/planora-kernel/tests/boolean_cone_sphere.rs` (neu), `crates/planora-step/tests/read_exact_quadric.rs` (ein Kegelfall dazu)

**Interfaces:**
- Consumes: `quadric_quadric`, `pair_crossings` (Task 2–4); `mark_exact_edges` (`planora-step/src/read/topo.rs:2102`, deckt Kegel und Kugel schon ab).

- [ ] **Step 1: Failing tests** in `boolean_cone_sphere.rs`. Jeder Ergebniskörper besteht `validate`. Flächen-, Kanten- und Eckenzahl sind gleich Fusion (Task 0), das Volumen stimmt mit Fusion auf `FUSION_VOLUME_REL` (2e-4). Der Ergebniskörper hat `has_freeform == false`.
  - `countersink_oblique` (8), `sphere_on_shaft` (9), `cone_through_cone` (10), `sphere_in_cone` (11), `monge_cone_hole` (12), `apex_on_shaft` (13).
  - `second_cut_on_countersunk_shaft_stays_simple` (Review Focus 5): Fall 8, danach eine Querbohrung Ø6 (Achse Y) → gültig, `has_freeform` des Zwischenkörpers `false`.
  - In `read_exact_quadric.rs`: `countersink_edge_is_exact_after_step_round_trip`. Fall 8 schreiben und lesen, die Schnittkante ist `is_exact_quadric()`.
- [ ] **Step 2:** Laufen lassen. Erwartet: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** `boolean_cone_sphere` PASS. Danach `cargo nextest run -p planora-kernel -p planora-step -p planora-drawing -p planora-feature` ganz grün.
- [ ] **Step 5:** Die Messtests im Release (`--run-ignored only`, Filter wie in `tools/pruefung.ps1`) dürfen nicht langsamer werden als auf master.
- [ ] **Step 6: Commit** `TP 6 E2 Task 5: Kegel und Kugel im Booleschen Weg`

### Task 6: Doku und Abschluss

**Files:**
- Modify: `docs/superpowers/offene-punkte.md` (Abschnitt TP 6: Etappe 2, Abweichungen von Fusion mit Begründung, Rundungsmessung der Fälle 8–13, Grenzen: unbeschränkter Ast und Spitze ohne sicheren Weg auf C15)
- Modify: `docs/superpowers/specs/2026-12-17-tp6-raumkurven-design.md` (Folgearbeit: Prüfvermerk, ob schräge Projektionsachsen und „Auf Objekt“ jetzt freiliegen)

- [ ] **Step 1:** Doku schreiben. Für jeden Fall, in dem Fusion abrunden kann und wir nicht, einen Eintrag für das spätere Teilprojekt „Abrundung an Schnittkanten“ anlegen.
- [ ] **Step 2:** `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt -p planora-kernel -- --check` sauber.
- [ ] **Step 3: Commit** `TP 6 E2 Task 6: Doku`
- [ ] **Step 4:** Volltest Windows, dann Linux. Danach WSL aufräumen.
- [ ] **Step 5:** Handtest nur mit Go von Dennis: Fall 8 und 9 in der App nachbauen, Zählung und Volumen mit Fusion vergleichen, Netz-Hinweis prüfen.
