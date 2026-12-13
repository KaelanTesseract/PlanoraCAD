# TP 10 Zweig 2 – Spindeltorus-Pole (Z-10h-1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eine Spindeltorus-Fläche, deren Profilbogen auf der Drehachse endet, bekommt Pole in `Surface::pole_vs()`. Damit hat sie Isolinien in beiden Richtungen. Boolean, Verrunden und STEP werden dabei nicht schlechter.

**Architecture:** Zuerst halten Absicherungstests das heutige Verhalten aller `pole_vs`-Aufrufer fest. Dazu gehören Drehkörper mit Spindel- und Horntorus, Boolean, Verrunden und STEP. Danach liefert `pole_vs()` für `minor > major` die Werte `±acos(−major/minor)` und für `minor == major` den Wert `π`. Die Aufrufer werden nur so weit angepasst, wie die Absicherung es verlangt.

**Tech Stack:** Rust, Crates `planora-kernel`, `planora-feature`, `planora-step`, cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-12-tp10-nacharbeit-design.md`, Abschnitt „Zweig 2 – Spindeltorus (Z-10h-1)“, dazu der Eintrag Z-10h-1 in `docs/superpowers/offene-punkte.md` (Abschnitt „Isokurven (10h)“).

## Global Constraints

- Nur Z-10h-1. Spindel- und Horntorus werden keine neuen Grundkörper (`primitives.rs` verbietet `major ≤ minor` weiter). Der STEP-Leser überspringt Spindeltori weiter (`step-r-torus-self-intersecting`).
- Anti-Ziel: eine Kernel-Änderung, die Boolean, Verrunden oder STEP-Import verschlechtert. Nach der Änderung dürfen sich nur die erwarteten Ergebnisse ändern: Isolinien vorhanden, Netze geschlossen.
- Normaler Torus (`minor < major`): `pole_vs()` bleibt `[]`.
- Rückzug: Kann ein Aufrufer mit dem neuen Pol nicht umgehen und lässt sich das nicht im Rahmen lösen, bleibt `pole_vs` unverändert. Dann bekommt nur der Isolinien-Weg (`planora-feature/src/isocurves.rs` bzw. `boolean/uv.rs::face_polys`) eine eigene Polbehandlung, und das wird in `offene-punkte.md` vermerkt.
- Texte nur über `tr!`/`msg!` in de und en. Kommentare deutsch, Logs englisch. Kein Autodesk-Material.
- Commit-Autor `Dennis Guse <info@dennis-guse.de>`, letzte Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Testen: nextest über die ganze betroffene Crate (`--test-threads 16`), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`. Speicher höchstens 80 %. Keine GUI.

**Abweichung von der Spec (Entscheidung beim Planen):** Die Spec nennt „Verrunden, das eine Spindeltorus-Fläche erzeugt“. Das gibt es heute nicht. `blend/analytic.rs:514` lehnt eine Kugelbahn ab, die der Achse näher kommt als der Radius (`kernel-blend-ball-near-axis`, `AXIS_MARGIN`). Darum hält Task 1 diese Ablehnung fest, statt eine solche Fläche zu erzeugen. Dazu kommt ein Verrunden neben einer Spindeltorus-Fläche.

## Review Focus

- **Innenteil des Spindeltorus („Zitrone“):** Ein Bogen über die Achse hinaus, mit Mittelpunkt auf der anderen Seite. Hier liegt `v` zwischen den Polen, über `π` hinweg, statt um `0`. Der Polsprung in `points_to_uv_indexed` (`pole_dir`, v vor/nach dem Pol) muss für beide Seiten stimmen. Test: Task 1 nimmt die Zitrone auf, wenn `revolve` sie heute als Torusfläche baut. Sonst vermerkt Task 1, dass es sie nicht gibt.
- **Nur ein Ende auf der Achse:** Die Fläche hat einen Pol und eine normale Randkante. Hier fehlen heute die V-Isolinien (Z-10h-1). Test: Körper `half_spindle` in Task 1 und Task 2.
- **Horntorus:** Der Pol bei `v = π` ist tangential, die Fläche berührt die Achse. Test: Körper `horn` in Task 1 und Task 2. Bei Problemen gilt der Rückzug nur für den Horntorus, mit Vermerk.
- **Boolean mit einem Körper, dessen Pol auf einer Schnittkurve liegt:** Ein Quader schneidet genau durch die Polspitze. `breaks.rs` setzt am Pol einen Haltepunkt, `split.rs` nimmt dort die Achsnormale. Test: `boolean_through_pole` in Task 1.
- **Torus nahe der Grenze (`minor` knapp unter oder über `major`):** Keine Pole erfinden, wo keine sind. Test: Unit-Test in Task 2 mit `minor = major·(1 − 1e-9)` liefert `[]`.

---

### Task 1: Absicherung – heutiges Verhalten aller Aufrufer festhalten

**Files:**
- Create: `crates/planora-kernel/tests/spindle_torus.rs` (in `crates/planora-kernel/tests/all.rs` als `#[path = "spindle_torus.rs"] mod spindle_torus;` eintragen, wie die anderen Module)
- Modify: `crates/planora-feature/tests/isocurves.rs` (neue Tests am Ende, Abschnitt `// ---- TP 10 Zweig 2 (Z-10h-1) ----`)
- Modify: `crates/planora-step/tests/writer.rs` (ein Test)

**Interfaces:**
- Produces: in `spindle_torus.rs` die Körperbauer `fn apple() -> Solid`, `fn half_spindle() -> Solid`, `fn horn() -> Solid`, wenn möglich auch `fn lemon() -> Option<Solid>`, und zwar als `pub(crate)` in `crates/planora-kernel/tests/common/mod.rs`, damit Task 2 sie nutzt. Der Feature-Test baut dieselben Profile mit seinem eigenen Helfer `revolved` (`isocurves.rs:227`) nach.

Maße, alle über `k().revolve(&ProfileLoop{..}, &Frame::WORLD)` in der XZ-Profilebene (`DVec2(x = Abstand zur Achse, y = Höhe)`), `major = 10`, `minor = 15`, Pol bei `pv = acos(−10/15) ≈ 2,30052`, Polhöhe `h = 15·sin(pv) ≈ 11,1803`:
- `apple`: Start `(0, −h)`, Bogen um `(10, 0)` mit Sweep `2·pv` (über außen) bis `(0, h)`, Linie entlang der Achse zurück zum Start. Beide Enden liegen auf der Achse.
- `half_spindle`: Start `(0, 0)`, Linie nach `(25, 0)`, Bogen um `(10, 0)` mit Sweep `pv` bis `(0, h)`, Linie entlang der Achse zurück. Nur ein Ende liegt auf der Achse. Das ist der Fall aus Z-10h-1.
- `horn`: `major = minor = 10`. Start `(0, 0)`, Linie nach `(20, 0)`, Bogen um `(10, 0)` mit Sweep `π` bis `(0, 0)`.
- `lemon`: Bogen von `(0, −h)` nach `(0, h)` mit Mittelpunkt `(−10, 0)`, bauchig nach außen, Radius 15. Gibt `revolve` dafür einen Fehler oder keine Torusfläche zurück, liefert der Bauer `None`, und der Test hält genau das fest.

- [ ] **Step 1: Tests schreiben, die das heutige Verhalten auf master messen und wörtlich festschreiben**

Die Zahlen misst du einmal auf dem unveränderten Stand und schreibst sie als Konstanten in den Test (mit `// gemessen auf master b43afdaa`). Mit `// ÄNDERT SICH IN TASK 2` kennzeichnest du die Werte, die sich durch Pole ändern dürfen: Isolinien und Netz-Geschlossenheit. Alle übrigen Werte müssen nach Task 2 gleich bleiben.

```rust
// crates/planora-kernel/tests/spindle_torus.rs
#[test]
fn spindle_bodies_build_and_validate() {
    for (name, s) in [("apple", apple()), ("half", half_spindle()), ("horn", horn())] {
        // heutiges Ergebnis von validate (Ok oder genau der heutige Fehler)
        // Volumen gegen den Pappus-Wert des Profils, Toleranz 1e-6 relativ
        // Flächenzahl und Art (genau eine Torusfläche)
    }
}

#[test]
fn boolean_with_spindle_bodies_as_today() {
    // je Körper: minus Quader 8×8×8 an (−4, −4, 0) (schneidet durch die Achse und beim apple
    // nicht durch den Pol) und minus Quader 4×4×4 an (−2, −2, h − 2) (genau durch die
    // Polspitze, `boolean_through_pole`). Festgehalten werden: Ok/Fehler, validate, Volumen.
}

#[test]
fn blend_near_spindle_as_today() {
    // Verrunden der Kreiskante zwischen Boden und Torus von half_spindle mit r 2:
    // heutiges Ergebnis (Ok + Volumen oder Fehlertext-Schlüssel).
    // Verrunden mit r 30 an einer Kreiskante um die Achse: weiter
    // Err(BlendError::Unsupported) mit tr!("kernel-blend-ball-near-axis").
}

#[test]
fn spindle_mesh_closedness_as_today() {
    // Tessellierung jedes Körpers mit dem Netzbau, den die App nutzt (wie in den
    // bestehenden Netztests des Kernels): geschlossen ja/nein  // ÄNDERT SICH IN TASK 2
}
```

```rust
// crates/planora-feature/tests/isocurves.rs
#[test]
fn spindle_pole_face_iso_lines_as_today() {
    // half_spindle, apple, horn: Torusfläche, iso(.., params(IsoUv::Both, 5)).
    // Anzahl der Stücke je Richtung U und V festhalten.  // ÄNDERT SICH IN TASK 2
}
```

```rust
// crates/planora-step/tests/writer.rs
#[test]
fn revolved_spindle_body_export_is_unchanged() {
    // apple-Profil gedreht, write_step mit fester Zeit/Namen wie die übrigen Writer-Tests;
    // Ergebnis (Text) gegen eine im Test gespeicherte Prüfsumme (FNV/sha aus vorhandener
    // Abhängigkeit, sonst Länge + Anzahl Entitäten) vergleichen. Muss nach Task 2 gleich bleiben.
}
```

- [ ] **Step 2: Tests auf master laufen lassen, Zahlen eintragen, grün machen**

Run: `cargo nextest run -p planora-kernel -p planora-feature -p planora-step --test-threads 16`
Expected: alles grün, die neuen Tests mit den eingetragenen Werten.

Den Z-10h-1-Fehler belegst du im Bericht: Bei `half_spindle` ist die Stückzahl in V heute 0, oder es gibt keinen Linienbereich. Zeigt sich ein anderes Bild, beschreibe es genau.

- [ ] **Step 3: Commit**

```bash
git commit -m "TP 10 Zweig 2 Task 1: Absicherung Spindeltorus (heutiges Verhalten)"
```

---

### Task 2: Pole für Spindel- und Horntorus

**Files:**
- Modify: `crates/planora-kernel/src/geometry.rs:470` (`pole_vs`, Doc-Kommentar ergänzen)
- Modify nach Bedarf: `crates/planora-kernel/src/boolean/uv.rs` (`points_to_uv_indexed`), `boolean/breaks.rs`, `boolean/split.rs`, `blend/overlap.rs`, `crates/planora-step/src/read/{seam,topo,weld}.rs`. Ändere nur, was die Absicherung aus Task 1 rot werden lässt.
- Test: `crates/planora-kernel/tests/surface_ops.rs`, `spindle_torus.rs`, `crates/planora-feature/tests/isocurves.rs`
- Docs: `docs/superpowers/offene-punkte.md` (Z-10h-1), `docs/funktionen.md` (Isokurvenanalyse, falls dort Spindeltori oder Pole erwähnt sind), `CHANGELOG.md` (oberste Version, „Behoben“)

**Interfaces:**
- Consumes: die Körperbauer aus Task 1 (`common/mod.rs`).
- Produces: `Surface::pole_vs()`. Für `Surface::Torus { major, minor, .. }` gilt:
  - `minor > major + ε`: `vec![-a, a]` mit `a = (−major/minor).acos()`
  - `|minor − major| ≤ ε`: `vec![PI]`
  - sonst `vec![]`
  - Dabei ist `ε = 1e-12 · major.max(minor)`. Das ist dieselbe Grenze wie `curvature::spindle_torus`; nutze diese Funktion, wenn ihre Grenze passt.

- [ ] **Step 1: Failing Tests schreiben**

```rust
// crates/planora-kernel/tests/surface_ops.rs, im bestehenden pole_vs-Test oder daneben
#[test]
fn spindle_and_horn_torus_have_poles() {
    let f = Frame::WORLD;
    let p = Surface::Torus { frame: f, major: 10.0, minor: 15.0 }.pole_vs();
    let a = (-10.0_f64 / 15.0).acos();
    assert_eq!(p.len(), 2);
    assert!((p[0] + a).abs() < 1e-12 && (p[1] - a).abs() < 1e-12);
    // Polpunkt liegt auf der Achse
    for pv in &p {
        let q = Surface::Torus { frame: f, major: 10.0, minor: 15.0 }.point(0.7, *pv);
        assert!(q.x.hypot(q.y) < 1e-9);
    }
    let h = Surface::Torus { frame: f, major: 10.0, minor: 10.0 }.pole_vs();
    assert_eq!(h, vec![PI]);
    assert!(Surface::Torus { frame: f, major: 10.0, minor: 10.0 * (1.0 - 1e-9) }.pole_vs().is_empty());
    assert!(Surface::Torus { frame: f, major: 3.0, minor: 1.0 }.pole_vs().is_empty());
}
```

```rust
// crates/planora-feature/tests/isocurves.rs
#[test]
fn spindle_pole_face_has_iso_lines_in_both_directions() {
    // half_spindle, apple, horn: Torusfläche, params(IsoUv::Both, 5):
    // U und V haben je mindestens ein Stück, alle Punkte endlich,
    // jede V-Linie endet höchstens 1e-6 mm neben der Achse oder auf dem Rand.
}
```

Die Werte mit `// ÄNDERT SICH IN TASK 2` aus Task 1 stellst du auf das Soll um: In V gibt es Stücke, und das Netz ist geschlossen, wo es heute offen war. Alle anderen Werte aus Task 1 bleiben unverändert.

- [ ] **Step 2: RED belegen**

Run: `cargo nextest run -p planora-kernel -p planora-feature --test-threads 16 -E 'test(spindle) | test(pole)'`
Expected: Die neuen Tests sind rot, die Absicherungstests aus Task 1 grün.

- [ ] **Step 3: `pole_vs` ändern und nur nötige Aufrufer-Anpassungen machen**

Danach läuft die volle Absicherung. Wird ein Wert rot, der nicht mit `ÄNDERT SICH` gekennzeichnet ist, gilt:
- Behebe die Ursache im betroffenen Aufrufer. Typische Stellen sind:
  - `pole_dir` in `points_to_uv_indexed`, weil `v` periodisch ist und der Pol von beiden Seiten erreicht wird;
  - die Achsnormale am Pol in `split.rs:245`;
  - der Abgleich `at_pole` in `seam.rs`.
- Gelingt das nicht im Rahmen, greift der Rückzug aus den Global Constraints. Für den Horntorus darf der Rückzug auch einzeln greifen. Das schreibst du in den Bericht und in `offene-punkte.md`.

- [ ] **Step 4: Volle Crates grün**

Run: `cargo nextest run -p planora-kernel -p planora-feature -p planora-step -p planora-drawing --test-threads 16`
Danach `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check`.
Expected: Alles grün. Alle STEP-Testdateien lesen wie vorher (`planora-step/tests/all.rs` liest alle Dateien unter `data`). `revolved_spindle_body_export_is_unchanged` ist grün. `stage8_merge_series::horn_and_spindle_tori_give_a_result_or_a_named_error` ist grün.

- [ ] **Step 5: Doku**

- `offene-punkte.md`, Zeile Z-10h-1: Vermerk „*TP 10 Zweig 2: erledigt (pole_vs ±acos(−major/minor), Horntorus π)*“, samt Rückzug-Vermerk, falls er nötig war.
- `CHANGELOG.md`: Unter der obersten Version, „Behoben“, steht: „Isokurven auf Drehflächen, deren Profilbogen auf der Achse endet (Spindeltorus), jetzt auch in der zweiten Richtung.“

- [ ] **Step 6: Commit**

```bash
git commit -m "TP 10 Zweig 2 Task 2: Spindel- und Horntorus haben Pole (Isolinien bis zur Achse)"
```

---

## Danach (Controller, kein Task)

- Schlussreview des ganzen Zweigs, dann `tools/pruefung.ps1` und `-Linux` nacheinander. Danach die WSL-Ordner aufräumen.
- Handtest nur nach Dennis' Go: Einen Bogen über die Achse hinaus drehen, an der Spindeltorus-Fläche die Isokurven ansehen, danach eine Boolesche Operation damit machen.
- Merge nur auf „bitte mergen“.
