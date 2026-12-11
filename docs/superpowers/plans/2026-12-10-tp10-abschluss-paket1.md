# TP 10 Abschluss, Paket 1 (Messen und Material) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alle offenen Punkte aus Messen (10a) und Material (10b) abschließen: Fusion-Verhalten belegen und bauen, die Tempoziele (150/50 ms, 20 ms, 1 s, Faktor 1,3) erreichen, Richtigkeit und Aufräumen, Testlücken schließen. Am Ende ist jeder Punkt in `offene-punkte.md` erledigt, verschoben oder „bleibt eigene Festlegung“.

**Architecture:** Zuerst die Bestandsliste (Task 1) und die Fusion-Belege (Task 2); spätere Tasks verzweigen mit fester Regel auf deren Ergebnis. Danach von unten nach oben:
- `planora-math` bekommt die einzige Gauß-Legendre-Regel.
- `planora-measure` bekommt Integration mit Betrag, exakteren Fußpunkt, Erkennung von NURBS-Kreisen und ein Grobnetz je Fläche über das neue `planora_mesh::tessellate_face`.
- Die App bekommt:
  - einen Körperstand je Körper (`Arc<Solid>` und Stempel);
  - Wiederfinden von Flächen und Kanten;
  - Änderungen am Messen-Fenster, am Schwerpunkt, an den Eigenschaften, den Einheiten und am Material.
- `planora-step` dreht verkehrte Schalen und bekommt die 500-Flächen-Probe.

Zum Schluss folgen Aufräumen, Testlücken und Doku.

**Tech Stack:** Rust-Workspace PlanoraCAD (egui/wgpu).
- Crates: `planora-math`, `planora-mesh`, `planora-measure`, `planora-kernel`, `planora-step`, `planora-material`, `planora-project`, `planora-feature`, `planora-i18n`, `planora-drawing`, `planora-sketch`, `planora-app`.
- `rayon` nur als Reserve in Task 6.

**Spec:** `docs/superpowers/specs/2026-12-10-tp10-abschluss-design.md`.
- Gilt nur „Paket 1“, dazu die Abschnitte „Bestandsliste je Paket“, „Regel für ‚wie Fusion, aber unbestätigt‘“, „Tempoziele“, „Einschränkungen“ und „Nur Verweis“.
- Quellen der Punkte:
  - `docs/superpowers/offene-punkte.md` (10a ab Z. 3614, 10b ab Z. 3706);
  - `docs/superpowers/specs/2026-11-24-messen-design.md`;
  - `docs/superpowers/specs/2026-11-25-material-design.md`.

## Global Constraints

- **Arbeitsort:** nur Worktree `D:\Testumgebung\PlanoraCAD-tp10-p1`, Zweig `feature/tp10-abschluss-1`. Bei Code-Fragen zuerst `graphify query "<frage>"` im Repo `D:\Testumgebung\PlanoraCAD`, dann die Dateien lesen.
- **Vorbild Fusion:** Verhalten wie Autodesk Fusion, aber kein Autodesk-Material im Repo, also keine Symbole, Texte, Bilder, Materiallisten und keine Zitate über 15 Wörter. Neue Symbole sind eigene Zeichnungen (`HandIcon`).
- **Texte:** nur über `tr!`/`msg!`. Jeder neue Schlüssel steht in `crates/planora-i18n/languages/de.ftl` **und** `en.ftl`.
- **Sprache im Code:** Kommentare deutsch. Log-, Panic- und Assert-Texte englisch; die Tests `*_speaks_english` bleiben grün.
- **Dateiformat:** Paket 1 speichert keine neuen Daten, also keine neue Formatnummer. Alte Dateien laden und speichern bytegleich. Braucht ein Task doch neue Daten, anhalten und den Controller fragen (dann Format 35).
- **Neue Dialoge:** keine geplant. Entsteht doch einer, bekommt er `.dock_key(...)` mit einem Schlüssel aus `detach::DIALOG_KEYS`.
- **Rückgängig:** Ein Befehl ist ein Rückgängig-Schritt.
- **Cargo:** Jeder Lauf mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Nie `cargo test … | head`; die Ausgabe ganz lesen oder in eine Datei im Scratchpad leiten.
- **Standardprüfung** (am Ende jedes Code-Tasks):
  - `cargo test -p <crate>` für jede geänderte Crate;
  - `cargo fmt -p <crate> -- --check` je geänderter Crate, nie `--all`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo deny check`, wenn `Cargo.toml` oder `Cargo.lock` geändert wurde.
- **Tempotests:** markiert mit `#[ignore = "…"]`. Aufruf: `cargo test -p <crate> --release --test <datei> -- --ignored --nocapture`. Gemessen wird der Median aus 5 Läufen. Verfehlt ein Test sein Ziel, blockiert das den Merge.
- **Fusion-Regel:** Task 2 schreibt je Frage „belegt: …“ oder „nicht belegt“.
  - „Belegt“ wird so gebaut.
  - „Nicht belegt“: Das heutige Verhalten bleibt. Status „bleibt eigene Festlegung“, dazu eine Zeile in „In Fusion nachsehen“ der Bestandsliste.
  - „Belegt, aber anders als heute“ bei einer Bedienfrage, für die der Task keine Bauvorschrift hat: den Controller fragen. Der Punkt bleibt bis dahin „offen“.
- **Commits:**
  - Autor `Dennis Guse <info@dennis-guse.de>`.
  - Deutsche Nachricht `TP 10 Paket 1 Task N: <Titel>`.
  - Letzte Zeile genau `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
  - Kein Push und kein `git stash` ohne Pfadangabe.
  - Testaufnahmen aus `.update-test` nie committen.
- **Nicht Teil des Plans:** voller Testlauf Windows + WSL, Handtest (nur nach Go, 1920×1080), Merge und Vault-Notiz. Das macht der Controller.
- **Bestandsliste nachtragen:** Jeder Task trägt am Ende den Status seiner Punkte in `docs/superpowers/tp10-abschluss-paket1.md` ein (Spalte Status, mit „Task N“).

## Review Focus

1. **Rückgängig/Wiederholen bei offenem Messen**, über eine Neuberechnung mit umnummerierten Flächen hinweg. Die Auswahl findet dieselbe Fläche wieder oder wird mit Hinweis leer; sie springt nie auf eine andere. Test in Task 8: `undo_redo_never_jumps_to_another_face`.
2. **Sprachwechsel, während Messen und Eigenschaften rechnen.** Beschriftungen und Fehlertexte stehen im nächsten Bild in der neuen Sprache. Test in Task 9: `language_switch_while_computing_updates_labels_and_errors`.
3. **Körper weit vom Ursprung (5e4 mm) und sehr kleine Körper (0,01 mm).** Cache, Berührung und Punktvergleich arbeiten relativ zur Größe: kein falsches 0, kein neues Grobnetz. Test in Task 4: `far_and_tiny_bodies_measure_exactly_and_reuse_the_cache`.
4. **Von Hand bearbeitete oder schreibgeschützte `config.json`:** Genauigkeit fehlt, doppelte Namen, Datei nicht schreibbar. Die App startet, die Genauigkeit bleibt „Hoch“, nichts geht still verloren. Test in Task 11: `readonly_config_without_accuracy_still_reads_high`.
5. **Mehrfachauswahl mit Netzkörpern und ausgeblendeten Körpern** bei Entf, Ziehen und Färben. Alle gewählten Körper zählen, ein Rückgängig-Schritt stellt alle wieder her. Test in Task 13: `delete_multi_selection_with_mesh_and_hidden_bodies`.

---

### Task 1: Bestandsliste anlegen

**Files:**
- Create: `docs/superpowers/tp10-abschluss-paket1.md`

**Interfaces:**
- Produces: die Kennungen, die alle Tasks nutzen.
  - `P1-1` … `P1-40` sind die Nummern der Spec, Paket 1.
  - Dazu die Zusatzpunkte aus „Bestandsliste je Paket“:
    - `Z-10a-1`: Messen schließt bei anderem Befehl (Fusion-Regel).
    - `Z-10a-2`: Winkelbereiche und ΔXYZ-Regeln (Fusion-Regel).
    - `Z-10a-3`: entartete Richtungen und nicht endliche Hüllen geben einen Hinweis statt 0°/90°/NaN.
    - `Z-10a-4`: Schilder überlappen nach dem Klemmen nicht.
    - `Z-10a-5`: Mindestabstand gekreuzter Zylinder wird genau gerechnet.
    - `Z-10a-6`: Testlücken (Klemmtest-Mutationsprobe, Warm-Test prüft den Speicher, Strg/Umschalt im Fenster, Tempotest mit genau 490 Flächen).
    - `Z-10b-1`: Material färbt den Körper.
    - `Z-10b-2`: Rechtsklick „Physisches Material …“.
    - `Z-10b-3`: Ziehen und Mehrfachauswahl färben den ganzen Körper statt nur den Umriss. Die Mehrfachauswahl kommt über die Lücken-Regel dazu: dieselbe Abweichung von Fusion, Z. 3725.
    - `Z-10b-4`: Einheiten cm und m sind erreichbar.
- Abschnitte der Datei: `## Bestand` (Tabelle), `## In Fusion nachsehen`, `## Verschoben`.

**Zuordnung.** Links die Zeile in `offene-punkte.md`, rechts Paket-Punkt und Anfangsstatus. Ohne Zusatz ist der Status „offen“; „Entsch.“ steht für „Entscheidung, kein offener Punkt“.
- **10a:** 3617 Z-10a-5 · 3618 P1-16 · 3619 Entsch. · 3620 P1-17 · 3621 Entsch. · 3622 P1-3 · 3623 P1-4 · 3624 P1-5 · 3625 P1-1 · 3626 verschoben nach TP 17 · 3627 P1-2 · 3628 verschoben nach TP 29 · 3629 P1-23 · 3630 Z-10a-1 · 3631 Z-10a-2 · 3634 Z-10a-3 · 3635 P1-26 · 3636 P1-27 · 3637 P1-28 · 3638 P1-29 · 3639 P1-30 · 3640 P1-31 · 3641 geteilt: Umrisse → verschoben nach TP 29, Schilder → Z-10a-4 · 3642 P1-19 · 3643 geteilt: Sprache → P1-24, Schreibfehler der Konfiguration → P1-35 (Lücke, Messen) · 3644 P1-18 · 3645 P1-25.
- **10a, Handtest-Liste:** 3648 P1-23 · 3649 Z-10a-1 · 3650 verschoben nach TP 29 · 3651 P1-25 · 3652 P1-4 · 3653 P1-1 · 3654 Z-10a-2 · 3655 P1-3.
- **10a, Später:** 3658 P1-32 · 3659 P1-20 · 3660 P1-29 · 3661 P1-33 · 3662 P1-38 und Z-10a-6 · 3663 P1-34 · 3664 P1-37.
- **10b:** 3712 Z-10b-1 · 3713 verschoben nach TP 17 · 3714 P1-6 · 3715 Z-10b-2 · 3716 Entsch. · 3717 P1-7 · 3718 P1-8 · 3719–3721 Entsch. · 3725 geteilt: Färben → Z-10b-3, Rest Entsch. · 3726–3729 Entsch. · 3730 Z-10b-3 · 3731–3736 Entsch. · 3737 geteilt: Z-10b-4 und P1-12 · 3738 Entsch.
- **10b, Laufzeiten und Schlussreview:** 3742 erledigt (Ziel erreicht) · 3743 P1-40 · 3744 P1-21 · 3745 P1-37 · 3749 P1-36, erledigt (Klärung, kein Code) · 3750 P1-10 · 3751 P1-9, verschoben nach TP 17 · 3752 P1-11 · 3753 P1-15 · 3755 P1-35 · 3756 P1-24 · 3757 P1-21 · 3758 P1-12 · 3759 P1-13 · 3760 P1-14 · 3761 verschoben nach Zeichnungen Stufe 2 · 3762–3764 P1-35 · 3765 P1-22 · 3766 P1-35 · 3767 P1-22 · 3768 P1-35 · 3769 P1-39 · 3770 P1-35.
- **Nicht-Ziele `2026-11-24-messen-design.md`:** 25 verschoben nach TP 17 · 26 erledigt (10b) · 27 verschoben nach Zeichnungen Stufe 2 · 28–29 Entsch.
- **Nicht-Ziele `2026-11-25-material-design.md`:** 39–40 erledigt (Erscheinungsbild) · 41 verschoben nach TP 17 · 42–45 Entsch.

- [ ] **Step 1: Datei anlegen.**
  - Kopf: Zweck, Spalten `Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status`, die fünf Status-Werte der Spec, die Regel „fertig = kein Status offen“ und die Lücken-Regel.
  - Tabelle nach der Zuordnung. Kurztext in eigenen Worten, höchstens 15 Wörter.
  - Hat ein Punkt `P1-n` keine Zeile in `offene-punkte.md`, bekommt er eine Zeile mit der Quelle `Spec 2026-12-10 Paket 1 Nr. n`.
- [ ] **Step 2: Z-10b-1 prüfen.** Aufruf: `cargo test -p planora-app --test appearance_render material_color_reaches_vertex_buffer`.
  - Grün: Status „erledigt (Erscheinungsbild)“.
  - Rot: Status „offen“, Controller melden.
- [ ] **Step 3: Vollständigkeit prüfen.**
  - `for n in $(seq 1 40); do rg -q "P1-$n\b" docs/superpowers/tp10-abschluss-paket1.md || echo "fehlt P1-$n"; done` gibt nichts aus.
  - Dasselbe für die zehn Z-Kennungen.
- [ ] **Step 4: Commit** `TP 10 Paket 1 Task 1: Bestandsliste`.

### Task 2: Fusion-Belege recherchieren

**Files:**
- Create: `docs/superpowers/tp10-abschluss-paket1-fusion.md`
- Modify: `docs/superpowers/tp10-abschluss-paket1.md` (Status der Punkte ohne Code, Abschnitt „In Fusion nachsehen“)

**Interfaces:**
- Produces: eine Tabelle mit den Spalten `ID | Frage | Ergebnis | Quelle | Aussage in eigenen Worten | Folge`.
  - Ergebnis ist genau `belegt: <Regel in einem Satz>` oder `nicht belegt`.
  - Die Tasks 4, 5, 9, 11, 12 und 13 lesen nur die Spalte Ergebnis ihrer ID.

| ID | Frage | Für |
|---|---|---|
| F1 | Rastet Strg beim Messen auf den Fangpunkt, der dem 3D-Trefferpunkt am nächsten liegt, oder dem nächsten am Bildschirm? | P1-1 (Task 9) |
| F2 | Ein Körper ganz in einem anderen: zeigt Messen 0 oder den Abstand Oberfläche–Oberfläche? | P1-3 (Task 4) |
| F3 | Was zeigt das Eigenschaften-Fenster für Netzkörper (Mesh Bodies)? | P1-6 (Task 11) |
| F4 | Klassen und Dichten (g/cm³) der Fusion-Materialbibliothek für die Werkstoffe unserer Startliste (`crates/planora-material/data/materials.txt`) | P1-8 (Task 13) |
| F5 | Wie rundet Fusion bei genau .5 in angezeigten Werten? | P1-23 (Task 11) |
| F6 | Bietet das Kontextmenü eines Körpers „Physical Material“? | Z-10b-2 |
| F7 | Schließt Messen, wenn ein anderer Befehl, Wahlmodus oder ein Werkzeugwechsel beginnt? | Z-10a-1 (Task 9) |
| F8 | Wertebereiche der Winkel (0–180°, 0–90°?) und Vorzeichen von ΔX/ΔY/ΔZ im Messen | Z-10a-2 (Task 9) |
| F9 | Welche Längeneinheiten kann ein Dokument haben (mm, cm, m, in, ft)? Folgen die Eigenschaften der Dokumenteinheit? | Z-10b-4 (Task 12) |
| F10 | Färbt ein physisches Material den Körper (Erscheinungsbild des Materials)? | Z-10b-1 |
| F11 | Hebt Fusion gewählte Körper (Mehrfachauswahl, Ziehen eines Materials) als ganze Körper farbig hervor? | Z-10b-3 (Task 13), nur Begründung |

- [ ] **Step 1: Lesen.**
  - Zählt als Beleg: die Autodesk-Hilfe zu Fusion (help.autodesk.com), die Fusion-API-Doku (etwa `MeasureManager`, `PhysicalProperties`, `CalculationAccuracy`, `Material`, `UnitsManager`) und Artikel im Autodesk Knowledge Network.
  - Zählt nicht als Beleg: Foren, Videos, Blogs.
  - Werkzeug: WebSearch/WebFetch, ohne Anmeldung.
- [ ] **Step 2: Datei schreiben.**
  - Je ID eine Zeile mit Link.
  - Höchstens ein Zitat unter 15 Wörtern je Zeile, sonst eigene Worte.
  - Nichts abschreiben, keine Bilder.
  - F4: nur unsere Abweichungen nennen (Werkstoff, unser Wert, Abweichung in %), nicht die Fusion-Liste.
- [ ] **Step 3: Folgen ohne Code eintragen.**
  - F6 und F10: „belegt“ → Status „erledigt (bestätigt)“; „nicht belegt“ → „bleibt eigene Festlegung“ und eine Zeile in „In Fusion nachsehen“.
  - Für alle anderen IDs steht nur das Ergebnis in der Datei; ihre Tasks setzen den Status.
- [ ] **Step 4: Prüfen.** `rg -c "\| (belegt: |nicht belegt)" docs/superpowers/tp10-abschluss-paket1-fusion.md` ergibt 11. `rg -n "Autodesk" crates` findet keine neue Fundstelle.
- [ ] **Step 5: Commit** `TP 10 Paket 1 Task 2: Fusion-Belege`.

### Task 3: Integration: eine Gauß-Legendre-Regel, Stammfunktionen mit Betrag, Pole, Tempo der Fläche (P1-29, P1-31, P1-17)

**Files:**
- Create: `crates/planora-math/src/quadrature.rs`, `crates/planora-math/tests/quadrature.rs`
- Modify:
  - `crates/planora-math/src/lib.rs` (`pub mod quadrature;`)
  - Diese Kopien fallen weg:
    - `crates/planora-drawing/src/out2d.rs:54-70` (`GL5`, `gauss5`);
    - `crates/planora-feature/src/edge_comb.rs:16-22` (`GAUSS5`);
    - `crates/planora-kernel/src/blend/march.rs:104-109` (`GAUSS`);
    - `crates/planora-sketch/src/text_layout.rs:22-28` (`GAUSS_5`);
    - `crates/planora-measure/src/values.rs` (`legendre_rule`, `rule`, `gauss`);
    - `crates/planora-measure/src/mass.rs:513` (`gauss_n`);
    - in den Tests: `crates/planora-step/tests/read_seams.rs:133`, `crates/planora-step/tests/read_splines.rs:108`, `crates/planora-mesh/tests/blend_variable.rs`.
  - `crates/planora-measure/src/values.rs`: `loop_length` (Z. 178), `antiderivative` (um Z. 329), `freeform_area` (Z. 405; `continue` an Polpunkten um Z. 459).
- Test: `crates/planora-measure/tests/values.rs`, `crates/planora-measure/tests/values_perf.rs`

**Interfaces:**
- Produces (`planora_math::quadrature`):

```rust
pub const MAX_POINTS: usize = 64;
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QuadratureError {
    #[error("invalid Gauss-Legendre point count {0} (allowed 1..=64)")]
    InvalidPoints(usize),
}
/// Knoten und Gewichte auf [-1, 1], Knoten aufsteigend.
pub struct GaussLegendre { /* nodes: Vec<f64>, weights: Vec<f64> */ }
impl GaussLegendre {
    pub fn points(&self) -> usize;
    pub fn nodes(&self) -> &[f64];
    pub fn weights(&self) -> &[f64];
    pub fn integrate(&self, a: f64, b: f64, f: impl FnMut(f64) -> f64) -> f64;
}
/// Je `n` einmal berechnet (OnceLock), danach geteilt.
pub fn gauss_legendre(n: usize) -> Result<&'static GaussLegendre, QuadratureError>;
```

- Festgelegt:
  - `n = 4` und `n = 5` sind bitgleich die heutigen Literale aus `march.rs` und `text_layout.rs`. So bleiben Kernergebnisse bitgleich.
  - Alle anderen `n` rechnet das Newton-Verfahren, das heute `legendre_rule` in `values.rs` ist.
  - Rufer mit fester Ordnung behandeln `Err`: Fläche gibt `NaN`, Masse gibt `MassError::NotMeasurable`, und es gibt keinen Panic.

- [ ] **Step 1: Tests in `crates/planora-math/tests/quadrature.rs`.**

```rust
#[test] fn gauss_legendre_is_exact_for_even_powers_up_to_2n_minus_2() {
    for n in 1..=MAX_POINTS {
        let k = (2 * n - 2) as i32;
        let got = gauss_legendre(n).unwrap().integrate(-1.0, 1.0, |x| x.powi(k));
        let want = 2.0 / (k as f64 + 1.0);
        assert!((got - want).abs() <= 1e-12 * want, "n={n}: {got} vs {want}");
    }
}
#[test] fn invalid_point_counts_are_reported() {
    assert_eq!(gauss_legendre(0).unwrap_err(), QuadratureError::InvalidPoints(0));
    assert_eq!(gauss_legendre(65).unwrap_err(), QuadratureError::InvalidPoints(65));
}
#[test] fn four_and_five_point_rules_are_bitwise_the_old_tables() { /* alle Knoten und Gewichte per to_bits() gegen die Literale */ }
```

- [ ] **Step 2: Tests in `crates/planora-measure/tests/values.rs`.**
  - `cone_area_across_the_apex_counts_both_nappes`: Kegelfläche, deren Parameterbereich die Spitze kreuzt; Mantellinien 3 und 5 beidseits der Spitze, halber Öffnungswinkel 30°. Erwartet `PI * 30f64.to_radians().sin() * (9.0 + 25.0)`, relativ 1e-9.
  - `spindle_torus_area_uses_the_absolute_value`: Torus mit großem Radius `a = 2` und kleinem Radius `b = 5`, voller Patch. Mit `c = a/b` und `v0 = acos(-c)` ist die Erwartung `2π·b²·(4·c·v0 − 2π·c + 4·√(1−c²))`, relativ 1e-9.
  - `freeform_pole_with_slanted_trim_matches_the_fine_mesh`: NURBS-Drehfläche einer Strecke, die die Achse trifft (Pol), beschnitten mit einem Rand unter 30° zur Achse. Referenz ist `mesh_area` desselben Körpers bei Sehne 1e-5 mm; Abweichung unter 1e-5 relativ.
  - `loop_length_is_bitwise_stable`: 20 Aufrufe `loop_length` auf eine Fläche mit 6 Kanten ergeben dieselben Bits.
- [ ] **Step 3: Tempotest.** Erweitere `freeform_area_on_a_knot_rich_face` in `values_perf.rs` um den Median aus 5 Läufen je Spannenzahl (1, 10, 20) und `assert!(median < Duration::from_millis(20), "{spans} spans: {median:?}")`.
- [ ] **Step 4: Tests laufen lassen, sie schlagen fehl.**
  - `cargo test -p planora-math --test quadrature` → `quadrature` fehlt.
  - `cargo test -p planora-measure --test values` → Kegel, Torus und Pol rot.
- [ ] **Step 5: `planora_math::quadrature` bauen.** Dann alle Kopien darauf umstellen. Summiert wird in aufsteigender Knotenreihenfolge.
  - Ändert sich danach eine Bild- oder Ausgabevergleichsdatei nur in der letzten Stelle, wird sie angepasst.
  - Jede andere Änderung: anhalten und melden.
- [ ] **Step 6: `antiderivative` mit Betrag.**
  - Kegel: Integrand `|r + s·v|`, geteilt an `v* = −r/s`, wenn `v*` im Bereich liegt.
  - Torus: Integrand `b·|a + b·cos v|`, geteilt an `cos v = −a/b`.
- [ ] **Step 7: `loop_length` in fester Reihenfolge.** Summiert in Schleifenreihenfolge, die Halbkanten nach `he.edge` entdoppelt. Die `HashMap` mit ihrer Reihenfolge entfällt.
- [ ] **Step 8: Pole.** In `freeform_area` wird ein Polpunkt (`None`) durch den Pol-Parameterpunkt der Nachbarstufe ersetzt; der Zuwachs wird nicht übersprungen.
- [ ] **Step 9: Tempo.** Erst messen (`cargo test -p planora-measure --release --test values_perf -- --ignored --nocapture`).
  - Dann die UV-Abtastpunkte stufenweise wiederverwenden: Stufe k+1 ist Stufe k plus die Mittelpunkte. Heute werden je Stufe alle Punkte neu projiziert.
  - Weitere Maßnahmen nur nach erneuter Messung. Ziel unter 20 ms für alle drei Spannenzahlen.
- [ ] **Step 10: Prüfen.**
  - `rg -n "legendre_rule|0\.906_179_845_938_664|0\.861_136_311_594_052_6" crates` findet nur `crates/planora-math/src/quadrature.rs`.
  - Tests aus Step 1 und 2 grün, Tempotest grün.
  - Standardprüfung für planora-math, planora-measure, planora-kernel, planora-drawing, planora-feature, planora-sketch, planora-step, planora-mesh.
- [ ] **Step 11: Bestandsliste** (P1-29, P1-31, P1-17). **Commit** `TP 10 Paket 1 Task 3: eine Gauß-Legendre-Regel, Integration mit Betrag`.

### Task 4: Abstand: Fußpunkt, Berührung, Cache-Schlüssel, gekreuzte Zylinder, Körper in Körper (P1-30, P1-27, P1-26, Z-10a-5, P1-3)

**Files:**
- Modify:
  - `crates/planora-measure/src/exact.rs`: `CURVE_SAMPLES`, `point_to_curve` Z. 60, `local_minima` Z. 95, `surface_foot_near` Z. 138, `point_to_face_in` Z. 275.
  - `crates/planora-measure/src/closest.rs`: `TOUCH`, `closest` Z. 28, `warm` Z. 60, `chord` Z. 74, `search` Z. 128.
  - `crates/planora-measure/src/angle.rs`: `CirclePair` Z. 135, `circle_pair` Z. 143.
  - `crates/planora-app/src/measure_dialog.rs`: `compute_pair` Z. 521.
- Test: `crates/planora-measure/tests/{point_distance,closest,angle}.rs`, `crates/planora-app/tests/measure_dialog.rs`

**Interfaces:**
- Consumes: `planora_kernel::boolean::{solid_faces, solid_contains, Location}` (nur im Fall F2 „0“).
- Produces:
  - `pub struct CirclePair { pub center_distance: f64, pub min: f64, pub max: f64, pub crossed: bool }`. `crossed` heißt: zwei Zylinderachsen, nicht parallel (Winkel über 1e-9 rad). `min` ist dann nur genähert.
  - `pub(crate) fn element_chord(el: &Element) -> Option<f64>` (closest.rs): die Sehne aus der eigenen Hülle des Elements. `warm` und `closest` nutzen sie beide; die Hülle des Paars bestimmt die Sehne nicht mehr.
  - `const TOUCH_REL: f64 = 1e-12` ersetzt `TOUCH` und das Flag `touching`.
  - `#[doc(hidden)] pub fn built_faces_for_tests() -> usize` (planora_measure): zählt, wie oft Grobstücke einer Fläche gebaut werden (`FacePieces::new`, `AtomicUsize`).

- [ ] **Step 1: Tests in `point_distance.rs`.**
  - `torus_inner_minimum_inside_a_trimmed_face`: Der globale Fuß liegt außerhalb des Beschnitts, ein inneres Minimum innerhalb. Erwartet wird der analytische Wert des inneren Minimums, auf 1e-9.
  - `point_inside_a_half_cylinder_finds_the_far_wall`: Patch u ∈ [0, π], Punkt innen auf der offenen Seite. Erwartet `r + Abstand zur Achse`.
  - `cone_foot_beyond_the_apex_is_the_apex`: Punkt auf der verlängerten Achse jenseits der Spitze; Abstand gleich Abstand zur Spitze.
  - `long_ellipse_edge_finds_the_true_foot`: Ellipse mit a = 1000, b = 1; Punkt nahe dem schmalen Ende; Abstand auf 1e-9 wie analytisch. Mit fest 256 Abtastungen rot.
- [ ] **Step 2: Tests in `closest.rs`.**
  - `grazing_cylinder_on_a_plane_is_exactly_zero`: Zylinder liegt auf einer Quaderfläche (Linienberührung); `assert_eq!(c.distance, 0.0)`.
  - `gap_of_1e_7_mm_is_not_zero`: `assert!((c.distance - 1e-7).abs() < 1e-12)`.
  - `far_and_tiny_bodies_measure_exactly_and_reuse_the_cache` (Review Focus 3): zwei Würfel mit 0,01 mm Kante und 0,005 mm Spalt bei x = 5e4. Ablauf: `warm(&a)`, `warm(&b)`, Zähler `built_faces_for_tests()` merken, dann `closest`.
    - `assert!((c.distance - 0.005).abs() < 1e-9)`.
    - Zählerzuwachs 0.
- [ ] **Step 3: Tests in `angle.rs` und `measure_dialog.rs`.**
  - `crossed_cylinder_axes_are_flagged`: Achsen X und Y gibt `crossed == true`; parallele Achsen geben `false`.
  - App: `crossed_cylinders_show_the_exact_min_distance`: Zylinder r = 2, Achse X von x = 0 bis 10, und Zylinder r = 2, Achse Y bei x = 20, z = 10. Der Wert `ValueId::Min` ist gleich `closest(face_a, face_b).distance` auf 1e-9.
- [ ] **Step 4: Körper in Körper.** Test in `closest.rs`: Würfel 2 mm zentriert in Würfel 10 mm. Verzweigung nach F2:
  - **F2 „belegt: 0“:** Test `body_inside_body_measures_zero` mit `assert_eq!(c.distance, 0.0)`. Bauen: Ist der Abstand von Body–Body größer 0 und liegt ein Eckpunkt des einen Körpers laut `solid_contains(&solid_faces(..), p, &Tolerance::default())` `Inside` im anderen, dann gilt Abstand 0 und beide Punkte sind dieser Eckpunkt.
  - **Sonst** (nicht belegt, oder belegt „Oberfläche“): Test `body_inside_body_measures_the_surface_gap` mit `assert!((c.distance - 4.0).abs() < 1e-9)`. Kein Code. Status nach der Fusion-Regel.
- [ ] **Step 5: Tests laufen lassen**, alle neuen rot außer dem Zweig „Oberfläche“: `cargo test -p planora-measure --test point_distance --test closest --test angle`.
- [ ] **Step 6: Fußpunkt.**
  - Alle stationären Punkte der Fläche als Kandidaten: Torus bis zu 4, Zylinder 2 (nahe und ferne Seite), Kegel einschließlich der zweiten Mantelhälfte und der Spitze. Nur die im Beschnitt zählen; der Rand bleibt Kandidat.
  - Abtastung `CURVE_SAMPLES` nach Größe statt fest 256: `n = clamp(ceil(Bogenlänge / (0,01 · Abstand Punkt–Hülle + Sehne)), 64, 4096)`.
- [ ] **Step 7: Berührung, Sehne, Paarwerte.**
  - Berührung: Das Flag fällt weg. Der beste genaue Abstand wird 0, wenn er `≤ TOUCH_REL · scale` ist (`scale` wie heute in `search`).
  - Sehne: `element_chord` je Element.
  - `circle_pair` setzt `crossed`. `compute_pair` nimmt bei `crossed` als `Min` den Abstand von `closest`.
- [ ] **Step 8:** Tests aus Step 1–4 grün. Standardprüfung für planora-measure und planora-app.
- [ ] **Step 9: Bestandsliste** (P1-30, P1-27, P1-26, Z-10a-5, P1-3; bei „nicht belegt“ eine Zeile in „In Fusion nachsehen“). **Commit** `TP 10 Paket 1 Task 4: Fußpunkt, Berührung, Sehne je Element, Körper in Körper`.

### Task 5: Erkennung und Schleifen: NURBS-Kreise, Richtungen, Halbkanten, nicht ebene Profile (P1-5, Z-10a-3, P1-32, P1-28 Teil 1)

**Files:**
- Create: `crates/planora-measure/src/recognize.rs`
- Modify:
  - `crates/planora-measure/src/values.rs`: `edge_circle` Z. 228, `face_circle` Z. 243, `face_radius` Z. 288, `profile_area` Z. 196.
  - `crates/planora-measure/src/angle.rs`: `direction` Z. 23, `center` Z. 101.
  - `crates/planora-measure/src/region.rs`: `Region::new` Z. 67.
  - `crates/planora-measure/src/coarse.rs`: `face_rough_points` Z. 313, `loop_segments` Z. 801.
  - `crates/planora-measure/src/closest.rs`: nicht endliche Hülle.
  - `crates/planora-app/src/measure_dialog.rs`: Winkelzeile.
  - ftl: neuer Schlüssel `measure-direction-undefined`.
- Test: `crates/planora-measure/tests/{values,angle,closest}.rs`, `#[cfg(test)]` in `coarse.rs`, `crates/planora-app/tests/measure_dialog.rs`

**Interfaces:**
- Produces:
  - `pub(crate) fn nurbs_circle(curve: &NurbsCurve, t0: f64, t1: f64, tol: f64) -> Option<Circle>`: Kreis durch drei Punkte; erkannt, wenn 64 gleichmäßige Abtastpunkte auf höchstens `tol` am Kreis liegen.
  - `pub(crate) fn nurbs_cylinder(face: &FaceGeom, tol: f64) -> Option<(f64, DVec3, DVec3)>`: Die Isolinien an beiden v-Enden sind gleich große, koaxiale Kreise, und die u-Isolinien an 8 Stellen sind Geraden, je auf `tol`. Rückgabe `(Radius, Punkt auf der Achse, Achsrichtung)` wie bei `face_radius`.
  - `tol = planora_math::Tolerance::default().linear` (1e-6 mm, „Kerntoleranz“).
  - `direction` gibt `None` für Richtungen der Länge ≤ 1e-12 · scale.
  - `closest` gibt `Err(MeasureError::Unsupported)` für nicht endliche Eingaben oder Hüllen.
  - `profile_area` gibt `NaN`, wenn ein Abtastpunkt der Randkurven mehr als `tol` von der Profilebene entfernt liegt.

- [ ] **Step 1: Tests.**
  - `nurbs_circle_edge_is_recognized_as_circle`: rationaler quadratischer Kreis mit r = 3; `edge_circle(..).unwrap().radius` auf 1e-9.
  - `nurbs_cylinder_face_has_radius_and_axis`: wie `nurbs_cylinder` in `crates/planora-step/tests/stage3.rs:115` (Revolve einer Strecke, r = 3, Achse Z). `face_radius` gibt `(3.0, _, ±Z)`.
  - `curve_off_a_circle_by_more_than_tolerance_is_not_a_circle`: ein Kontrollpunkt um 1e-4 verschoben gibt `None`.
  - `zero_length_direction_is_none` (angle.rs).
  - `non_finite_point_is_unsupported` (closest.rs): `Element::Point(DVec3::INFINITY)` gegen eine Fläche gibt `Err(MeasureError::Unsupported)`.
  - `profile_with_reversed_first_curve_has_the_right_area`: Kreis aus zwei Halbkreisen, der erste umgedreht. Erwartet `PI * r * r`, relativ 1e-12.
  - `gap_after_a_dropped_tiny_piece_is_closed`: zwischen zwei Kurven ein Stück der Länge 1e-8; Fläche genau. Ist der Test ohne Änderung grün, ist der Punkt seit `83b26c7e` erledigt; so vermerken.
  - `non_planar_profile_area_is_nan`: eine Kurve 0,1 mm aus der Ebene; dazu `planar_profile_within_tolerance_still_measures` mit 1e-9 aus der Ebene.
  - `seam_edge_is_used_once_per_face` (`#[cfg(test)]` in coarse.rs): Zylindermantel mit Naht. Jede Kante kommt in `face_rough_points` und `loop_segments` genau einmal vor.
  - App, in `measure_dialog.rs`:
    - `step_nurbs_cylinder_shows_radius_and_diameter`: Körper per `shape()` wie in `tests/step_state.rs:60`, mit NURBS-Zylinder. Erwartet `ValueId::Radius` = 3 und `ValueId::Diameter` = 6.
    - `degenerate_direction_shows_a_hint`: Zeile Winkel zeigt `tr!("measure-direction-undefined")`, nirgends steht „NaN“.
- [ ] **Step 2:** Tests rot (außer möglicherweise `gap_after_a_dropped_tiny_piece_is_closed`).
- [ ] **Step 3: Erkennung.** `recognize.rs` bauen. Rufer:
  - `edge_circle` und `face_circle` fragen bei `Curve::Nurbs` `nurbs_circle`;
  - `face_radius` fragt bei `Surface::Nurbs` `nurbs_cylinder`;
  - `angle::center` zählt NURBS-Zylinder als `Center::Axis`.
- [ ] **Step 4: Schleifen.**
  - `Region::new` dreht die erste Kurve, wenn ihr Anfang näher am Anschluss der zweiten liegt als ihr Ende.
  - Ebenheitsprüfung in `profile_area`.
  - `face_rough_points` und `loop_segments` entdoppeln nach `he.edge` (je Fläche ein `HashSet`).
- [ ] **Step 5: Richtung und Hülle.**
  - `direction` gibt `None` für Nullrichtungen.
  - `closest` prüft die Eingaben auf Endlichkeit.
  - App: Ist eine Richtung `None`, steht `measure-direction-undefined` (de „Richtung nicht bestimmbar“, en „Direction cannot be determined“) statt eines Winkels.
- [ ] **Step 6:** Tests grün. Standardprüfung für planora-measure und planora-app.
- [ ] **Step 7: Bestandsliste** (P1-5, Z-10a-3, P1-32, P1-28). **Commit** `TP 10 Paket 1 Task 5: NURBS-Kreise, Richtungen, Schleifen`.

### Task 6: Grobnetz je Fläche, sichere Schranken, Tempo 150/50 ms (P1-20, P1-28 Teil 2, P1-16, Z-10a-6 Teil)

**Files:**
- Modify:
  - `crates/planora-mesh/src/tessellate.rs:44-120`. Das ist ein geschützter Pfad: nur Herauslösen des Rumpfs der Flächenschleife, keine Verhaltensänderung.
  - `crates/planora-mesh/src/lib.rs` (Export).
  - `crates/planora-measure/src/coarse.rs`: `SolidEntry`, `with_entry` Z. 229, `solid_mesh` Z. 253 (fällt weg), `warm_faces` Z. 269, `face_pieces` Z. 284, `loop_segments` Z. 801, `hull_box` Z. 846.
  - `crates/planora-measure/src/closest.rs`: `search`, `refine` Z. 283.
  - `crates/planora-measure/src/lib.rs` (Testzähler).
- Create: `crates/planora-measure/src/bounds.rs`
- Test: `crates/planora-mesh/tests/tessellate.rs`, `crates/planora-measure/tests/closest.rs`, `#[cfg(test)]` in `bounds.rs`, `crates/planora-measure/tests/closest_perf.rs`

**Interfaces:**
- Produces:

```rust
// planora_mesh (tessellate.rs)
/// Netz nur der Fläche `face`: genau ein FaceRange; Dreiecke bitgleich mit dem Abschnitt dieser
/// Fläche in `tessellate_with(solid, disc)`. `edge_lines` nur der Kanten dieser Fläche (Zugriff
/// über `EdgeLine::edge`, nicht über den Index).
pub fn tessellate_face(solid: &Solid, face: Id<Face>, disc: &Discretizer) -> Result<Mesh, MeshError>;
// planora_measure (doc(hidden), Zähler für Tests)
pub fn meshed_faces_for_tests() -> usize;          // Aufrufe von tessellate_face
pub fn foot_stats_for_tests() -> (u64, u64);       // (gerechnete Lote, wiederverwendete Lote)
// planora_measure::bounds
/// Achsparalleler Quader, der jeden Punkt der Fläche enthält (NURBS: Kontrollpunkte des Patches;
/// analytische Flächen: Quader aus Patch-Rechteck und Flächenart; Ebene: sichere Kantenquader).
pub(crate) fn face_box(solid: &Solid, face: Id<Face>) -> (DVec3, DVec3);
```

- `loop_segments` sucht die Kantenzüge über `EdgeLine::edge`.
- Für Flächen in `Mesh::inexact_faces` ist die Hülle der Stücke `face_box` (sichere Schranke statt Schätzung).

- [ ] **Step 1: Test in `crates/planora-mesh/tests/tessellate.rs`.** `tessellate_face_matches_whole_body_slice`:
  - Körper: Zylinder, Kugel, Torus, Platte mit NURBS-Loch (`ProfileLoop::nurbs_loop`, gebaut wie in `crates/planora-app/tests/section_measure.rs` um Z. 270–281) und ein verrundeter Quader.
  - Für jede Fläche sind die Dreiecke als Positions-Tripel von `tessellate_face` bitgleich und in gleicher Reihenfolge wie der FaceRange-Abschnitt von `tessellate`.
- [ ] **Step 2: Tests in `planora-measure`.**
  - `face_box_contains_the_whole_face` (`bounds.rs`): je Flächenart und für eine beschnittene NURBS-Fläche liegen alle Positionen von `tessellate` bei Sehne 1e-4 im Quader.
  - `inexact_face_hull_is_the_face_box` (`#[cfg(test)]` in coarse.rs).
  - `measuring_one_face_meshes_only_that_face` (closest.rs): Lochplatte 22×22 (wie `plate` in `closest_perf.rs`), Face-Element gegen einen Punkt. Zuwachs von `meshed_faces_for_tests()` ist 1.
  - `warm_fills_the_cache_for_every_face` (Z-10a-6): Nach `warm(body)` ist der Zuwachs von `meshed_faces_for_tests()` gleich der Flächenzahl; das folgende `closest` hat Zuwachs 0.
  - `refine_reuses_known_feet`: zwei Quader Fläche an Fläche mit 1 mm Spalt. Nach `closest` ist `foot_stats_for_tests().1 > 0`.
- [ ] **Step 3: Tempotest in `closest_perf.rs`.** Ersetze `bodies_with_500_faces_under_300_ms` durch `bodies_with_490_faces_cold_150_warm_50_ms`, `#[ignore = "Laufzeit, nur im Release"]`:
  - `assert_eq!(faces, 490)`.
  - Kalt: Median aus 5 Läufen, jeder mit frischen `Arc`s (neue `moved`-Kopien).
  - Warm: Median aus 5 Läufen auf denselben `Arc`s nach einem ersten Lauf.
  - Beide Anordnungen (nebeneinander 5 mm Spalt, übereinander 3 mm Spalt): `assert!(cold < Duration::from_millis(150))` und `assert!(warm < Duration::from_millis(50))`.
- [ ] **Step 4:** Tests rot: `cargo test -p planora-mesh --test tessellate`, `cargo test -p planora-measure`.
- [ ] **Step 5: `tessellate_face` bauen.**
  - Den Rumpf der Flächenschleife in `fn mesh_face(solid, fid, face, disc, polylines: &dyn Fn(Id<Edge>) -> Vec<DVec3>, mesh: &mut Mesh)` herauslösen.
  - `tessellate_with` ruft ihn mit vorab berechneten Kantenzügen; `tessellate_face` nur mit denen der eigenen Kanten.
  - Danach `cargo test -p planora-mesh` komplett grün, ohne geänderte Erwartungen.
- [ ] **Step 6: Grobnetz je Fläche.**
  - `face_pieces` vernetzt über `tessellate_face`; `solid_mesh` und `SolidEntry::mesh` fallen weg.
  - Zähler `meshed_faces_for_tests` als `AtomicUsize`.
- [ ] **Step 7: Suche und Lote.**
  - `search` ordnet die Flächen nach der unteren Schranke ihres `face_box`-Abstands und vernetzt eine Fläche erst, wenn diese Schranke kleiner ist als der beste bisherige Abstand (minus `MARGIN`).
  - `refine` merkt sich je Aufruf die Lote je `(Stück, Punktbits)` in einer `HashMap` und rechnet ein bekanntes Lot nicht neu.
- [ ] **Step 8: Messen.** `cargo test -p planora-measure --release --test closest_perf -- --ignored --nocapture`.
  - Grün: weiter mit Step 9.
  - Kalt über 150 ms: **Reserve**. `rayon = "1"` (wie in `planora-kernel`) in `crates/planora-measure/Cargo.toml`, `warm_faces` und das erste Vernetzen der Kandidatenflächen über `par_iter`. Danach `cargo deny check` und erneut messen.
  - Verfehlt auch das: anhalten, Messwerte melden.
- [ ] **Step 9:** Standardprüfung für planora-mesh und planora-measure, und `cargo test -p planora-app --test measure_dialog`.
- [ ] **Step 10: Bestandsliste** (P1-20, P1-28, P1-16, Z-10a-6 Teil). **Commit** `TP 10 Paket 1 Task 6: Grobnetz je Fläche, sichere Schranken, Tempo`.

### Task 7: Körperstand je Körper, MassCache je Körper, Fehlertexte als Schlüssel (P1-19, P1-21, P1-35 Teil, P1-24 Teil)

**Files:**
- Modify:
  - `crates/planora-app/src/state.rs`: `Body` Z. 180, `make_body`, `refresh_with` Z. 1448.
  - `crates/planora-app/src/mesh_body.rs`: `make_body` Z. 77.
  - `crates/planora-app/src/measure_target.rs`: `MeasureBodies` Z. 198, `get` Z. 215.
  - `crates/planora-app/src/measure_dialog.rs`: `stand` Z. 326, `sync` Z. 948.
  - `crates/planora-app/src/mass_cache.rs`: `MassState` Z. 33, `Input`, `Entry`, `get` Z. 99.
  - `crates/planora-app/src/properties_dialog.rs:256`, `crates/planora-app/src/properties.rs:884`, `crates/planora-app/src/center_of_mass.rs:140` (`ComStatus::Unavailable`).
  - `crates/planora-app/src/viewport.rs:927`.
- Test: `crates/planora-app/tests/{measure_dialog,properties_dialog,center_of_mass}.rs`

**Interfaces:**
- Produces:

```rust
// state.rs
pub struct Body { /* … */ pub solid: Arc<Solid>, pub stamp: u64, /* … */ }
/// Bitmuster-Hash des Körpernetzes (Positionen, Indizes, FaceRanges mit Flächen-Id, Kanten-Ids
/// der edge_lines). Gleich ⇔ Geometrie und Nummerierung unverändert (bis auf Hash-Kollision).
pub(crate) fn mesh_stamp(mesh: &Mesh) -> u64;
// mass_cache.rs
pub enum MassFailure { BodyGone, Failed, NotSolid, NotMeasurable }
impl MassFailure { pub fn text(self) -> String; } // tr! beim Zeichnen: properties-body-gone, properties-failed, properties-not-solid, properties-not-measurable
pub enum MassState { Pending, Exact(BodyMass), Approx(BodyMass), Open { area: f64, bbox: (DVec3, DVec3) }, Failed(MassFailure) }
impl MassCache { pub fn end_frame(&mut self); } // bricht laufende Aufträge ab, die seit dem letzten Aufruf niemand angefragt hat
// measure_target.rs
impl MeasureBodies {
    pub fn get(&self, state: &AppState, body: usize) -> Option<SharedBody>; // Solid: Arc::clone(&b.solid), O(1); Netzkörper: fertiges Netz oder None, solange es im Hintergrund entsteht
    pub fn is_pending(&self, body: usize) -> bool;
}
```

- `ComStatus::Unavailable` trägt `MassFailure` statt `String`.
- Ein Netzkörper wird im Hintergrund (`crate::jobs::Job`) platziert, Schlüssel `(BodyRef, stamp)`.

- [ ] **Step 1: Tests.**
  - `unchanged_body_keeps_its_solid_and_stamp` (`measure_dialog.rs`): zwei Würfel, Länge des zweiten ändern. Würfel 1 hat danach `Arc::ptr_eq` auf `solid` und denselben `stamp`; Würfel 2 hat einen neuen `stamp`.
  - `editing_another_body_does_not_restart_the_measurement`: Fläche von Würfel 1 gewählt, Würfel 2 geändert. Kein neuer Eintrag im Auftragsprotokoll (wie `job_log_keeps_only_the_last_entries`).
  - `sketch_edit_restarts_only_measurements_of_the_sketch`: offene Skizze, gemessen wird eine Körperfläche, eine Skizzenlinie wird verschoben: kein neuer Auftrag. Ist eine Skizzenkurve gewählt: genau ein neuer Auftrag.
  - `mesh_body_is_placed_in_the_background` (`measure_dialog.rs`): Netzkörper wählen. `is_pending` ist zuerst `true`; nach `settle` gibt es das volle Netz (`mesh_body_measure_uses_full_mesh_and_cancels` bleibt grün).
  - `mass_cache_keeps_results_of_unchanged_bodies` (`properties_dialog.rs`): zwei Körper, einen ändern. Der andere ist sofort `Exact`, nicht `Pending`.
  - `deselected_body_job_is_cancelled`: `MassCache::delay` = 500 ms, Körper 1 anfragen, im nächsten Bild nur Körper 2, `end_frame()`. Der Auftrag von Körper 1 meldet Abbruch, sein Eintrag ist weg.
  - `failure_text_follows_the_language`: offene Schale gibt `Failed(NotSolid)`. Sprache wechseln, nächstes Bild: der Text in der neuen Sprache.
- [ ] **Step 2:** Tests rot.
- [ ] **Step 3: Körperstand.**
  - `Body::solid` wird `Arc<Solid>`. Der Compiler zeigt jede Stelle, die einen eigenen `Solid` braucht; dort `Solid::clone(&b.solid)`.
  - `stamp` in beiden `make_body` aus `mesh_stamp`.
  - `refresh_with` übernimmt `Arc<Solid>` des alten Körpers, wenn `source` und `stamp` gleich sind.
- [ ] **Step 4: MeasureBodies.** Schlüssel `(source, stamp)` statt `bodies_revision`. Netzkörper als Hintergrundauftrag.
  - `MeasureDialog::sync` hält die Auswahl, solange `is_pending` gilt, ohne neue Rechnung.
  - `stand()` zählt den Skizzenstand nur, wenn ein gewähltes Element zur offenen Skizze gehört (`SketchCurve`, `SketchProfile`, `Point` mit `PointOrigin::SketchPoint`).
- [ ] **Step 5: MassCache.**
  - `Entry::rev` wird `stamp`; `get` verwirft nur Einträge, deren Körper einen anderen `stamp` hat oder fehlt.
  - `Input::Solid(Arc<Solid>)`, ohne Kopie.
  - `MassFailure` statt Text im Rechen-Thread.
  - `end_frame()` einmal je Bild, direkt vor `crate::center_of_mass::update(state)` in `viewport.rs:927`.
- [ ] **Step 6:** Tests grün, die bestehenden Tests in `properties_dialog.rs`, `center_of_mass.rs`, `measure_*.rs` und `material_dialog.rs` ebenfalls. Standardprüfung für planora-app.
- [ ] **Step 7: Bestandsliste** (P1-19, P1-21; P1-35 „Aufträge abgewählter Körper“; P1-24 Teil Eigenschaften). **Commit** `TP 10 Paket 1 Task 7: Körperstand je Körper`.

### Task 8: Flächen und Kanten in der laufenden Messung wiederfinden (P1-4)

**Files:**
- Create: `crates/planora-app/src/measure_topo.rs` (in `lib.rs` eintragen)
- Modify: `crates/planora-app/src/measure_dialog.rs`: `revalidate` Z. 900, `sync` Z. 948. ftl: `measure-selection-lost`.
- Test: `crates/planora-app/tests/measure_dialog.rs`, `#[cfg(test)]` in `measure_topo.rs`

**Interfaces:**
- Consumes: `Body::solid: Arc<Solid>` (Task 7), `Solid::faces_with_tag`, `Face::tag: Option<FaceTag>`.
- Produces:

```rust
/// Spielraum für „gleicher Ort“: relativ zur Diagonale des neuen Körpers (eigene Festlegung).
pub const REFIND_TOL_REL: f64 = 1e-2;
/// Fläche `face` des alten Körpers im neuen: gleiche Id mit gleicher Flächenart und gleichem
/// Schwerpunkt → dieselbe; sonst genau eine Fläche mit gleichem `FaceTag`; sonst genau eine
/// Fläche gleicher Art mit Schwerpunkt innerhalb `REFIND_TOL_REL · Diagonale`; sonst `None`.
pub fn refind_face(old: &Solid, face: Id<Face>, new: &Solid) -> Option<Id<Face>>;
/// Wie oben für Kanten, ohne Tag-Stufe: Kurvenart, Mittelpunkt (t = (t0+t1)/2) und Endpunkte.
pub fn refind_edge(old: &Solid, edge: Id<Edge>, new: &Solid) -> Option<Id<Edge>>;
```

- Der Schwerpunkt einer Fläche ist der Mittelwert der Randpunkte: je Kante 16 gleichmäßige Parameterwerte, ohne Netz.
- „Eindeutig“ heißt: genau ein Kandidat innerhalb des Spielraums.
- Gilt nur für das offene Messen-Fenster; gespeicherte Bezüge (Querschnitt, Analysen) bleiben, wie sie sind.

- [ ] **Step 1: Tests.**
  - `face_is_refound_by_role_after_recompute`: Extrusion, Deckfläche gewählt, eine Skizze davor geändert, sodass die Ids verschoben sind. Die Auswahl zeigt wieder die Deckfläche: gleiche Normale, gleiche Fläche.
  - `step_face_is_refound_by_geometry_when_ids_shift`: Körper ohne `FaceTag` (`shape()` wie in `tests/step_state.rs:60`), Ids neu gemischt, Geometrie gleich: dieselbe Fläche.
  - `edge_is_refound_by_geometry`: wie oben, für eine Kante.
  - `ambiguous_match_clears_the_selection_with_a_hint`: Zwei gleichartige Flächen liegen nach der Änderung im Spielraum. Die Auswahl ist leer, und `state.info == Some(tr!("measure-selection-lost"))`.
  - `undo_redo_never_jumps_to_another_face` (Review Focus 1): Fläche gewählt, Änderung, Rückgängig, Wiederholen. Nach jedem Schritt ist die gewählte Fläche dieselbe (Normale und Schwerpunkt auf 1e-9) oder die Auswahl ist leer mit Hinweis.
  - Bestehend und weiter grün: `selection_cleared_when_face_disappears`, `selection_follows_its_body_when_indices_shift`, `chosen_corner_follows_changes_and_undo_and_vanishes_with_its_body`.
- [ ] **Step 2:** Tests rot.
- [ ] **Step 3: Bauen.** `measure_topo.rs` bauen. `revalidate` ruft `refind_face`/`refind_edge` mit dem alten `Arc<Solid>` aus `Chosen::element` und dem neuen Körper.
  - Bei `None`: Auswahl leer und `state.info = Some(tr!("measure-selection-lost"))`. Text de „Die Auswahl gibt es nach der Änderung nicht mehr eindeutig.“, en „The selection is no longer unique after the change.“
- [ ] **Step 4:** Tests grün. Standardprüfung für planora-app.
- [ ] **Step 5: Bestandsliste** (P1-4). **Commit** `TP 10 Paket 1 Task 8: Auswahl in Messen wiederfinden`.

### Task 9: Messen-Fenster: Ziehen, Paar-Linie, Sprache, Profile, Schilder, Neustart-Symbol, Fusion-Zweige (P1-18, P1-25, P1-24, P1-33, Z-10a-4, P1-2, P1-35 Teil, P1-1, Z-10a-1, Z-10a-2)

**Files:**
- Modify:
  - `crates/planora-app/src/measure_dialog.rs`: `Value` Z. 124, `same_element` Z. 208, `set_chosen` Z. 760, `restart` Z. 851, `show` Z. 1018, Knopf Z. 1150–1160, `show_in_ws` Z. 1276.
  - `crates/planora-app/src/measure_overlay.rs`: `label` Z. 378, `labels_of` Z. 413, `hover_outlined`.
  - `crates/planora-app/src/measure_target.rs`: `MeasureProfiles`, `depth_tolerance` Z. 570, `profile_under` Z. 576, `snapped` Z. 616.
  - `crates/planora-app/src/icons.rs`: `HandIcon` Z. 1065, `HAND_DRAWN` Z. 1147, `paint_hand_icon` Z. 1188.
  - ftl: `measure-settings-not-saved`.
- Test: `crates/planora-app/tests/{measure_dialog,measure_overlay,measure_target,measure_sketch,icons}.rs`

**Interfaces:**
- Consumes: `MassFailure` (Task 7); `Body::solid: Arc<Solid>` (Task 7).
- Produces:
  - `Value { id, kind, mm }`: Das Feld `label` entfällt, gezeichnet wird `id.label()`.
  - `HandIcon::RestartSelection`, in `HAND_DRAWN`.
  - `MeasureProfiles::prune(&self, doc: &planora_feature::Document)`.
  - `fn same_point(a: DVec3, b: DVec3) -> bool { a.distance(b) <= 1e-9 * (1.0 + a.abs().max_element().max(b.abs().max_element())) }`.

- [ ] **Step 1: Tests.**
  - `dragging_keeps_values_visible` (measure_dialog): Punkt gewählt, Körper verschoben. In jedem Bild bis zum neuen Ergebnis stehen Werte (die alten).
  - `unchanged_point_within_tolerance_does_not_restart`: Punkt um 1e-12 verschoben: kein neuer Auftrag.
  - `changing_selection_two_drops_the_old_pair_line_at_once`: Nach dem Wechsel von Auswahl 2 hat schon das nächste Bild keine Paar-Linie und kein Schild (`measure_overlay`).
  - `copy_never_returns_a_stale_pair_value`: Klick auf den Paarwert während der neuen Rechnung kopiert nichts. Nach dem Ergebnis kopiert er den neuen Wert.
  - `language_switch_while_computing_updates_labels_and_errors` (Review Focus 2): Rechnung mit `delay`, Sprache de → en. Das nächste Bild zeigt `measure-value-distance` auf Englisch, und das Eigenschaftenfeld zeigt den Fehlertext auf Englisch.
  - `deleted_sketch_profiles_are_pruned` (measure_target): Profil gemessen, Skizze gelöscht, `sync` → Eintrag weg.
  - `edge_behind_a_profile_does_not_win`: Profil vor einer Kante (gleiche Bildstelle) → `MeasureTarget::SketchProfile`. Der Punkt der Spec („Profil ohne Tiefe“) wird als Tiefenvergleich gebaut, siehe Step 4.
  - `hover_without_element_shows_nothing`: Zeiger über einem Punkt oder Profil, das kein Element ergibt → keine Umrisslinien.
  - `labels_do_not_overlap_after_clamping` (measure_overlay): zwei Schilder am unteren Rand; ihre Rechtecke überlappen nicht und liegen im Viewport.
  - Mutationsprobe zu `labels_stay_inside_the_viewport` (Z-10a-6): Der Test bekommt einen Fall, in dem ein Schild ohne Klemmen über den Rand ragen würde; ohne Klemmen schlägt er nachweislich fehl. Einmal lokal mit auskommentiertem Klemmen prüfen, nicht committen.
  - `measure_settings_write_error_is_shown`: Der Konfigurationspfad zeigt auf einen Ordner. Nach dem Schließen gilt `state.message == Some(tr!("measure-settings-not-saved"))`.
  - `restart_has_its_own_icon` (icons.rs): `HandIcon::RestartSelection` ist in `HAND_DRAWN`. Der Knopf „Auswahl neu“ nutzt `IconSource::Hand(HandIcon::RestartSelection)`, nicht `Icon::Redo`. `every_hand_drawn_icon_draws_with_the_theme_width` bleibt grün.
- [ ] **Step 2:** Tests rot.
- [ ] **Step 3: Fenster.**
  - `same_element` vergleicht Punkte mit `same_point`.
  - `set_chosen` behält die alten Werte bis zum neuen Ergebnis.
  - Wechsel von Auswahl 2: `result.pair`, `result.closest` und `result.angle` sofort `None`.
  - Kopieren ist für Werte einer laufenden Rechnung gesperrt.
  - `Value::label` entfällt; Overlay-Schilder übersetzen beim Zeichnen.
  - `show_in_ws`: Misslingt `Config::update_at`, wird `state.message = Some(tr!("measure-settings-not-saved"))`. Text de „Die Messen-Einstellungen konnten nicht gespeichert werden.“, en „The measure settings could not be saved.“
- [ ] **Step 4: Ziele.**
  - `MeasureProfiles::prune` in `sync`.
  - `profile_under` gibt die Tiefe des Profilpunkts unter dem Zeiger zurück. `measure_pick` nimmt das Profil, wenn es nicht hinter dem Modelltreffer liegt (Spielraum `depth_tolerance`).
  - `hover_outlined` nur, wenn `to_element` ein Element ergibt.
- [ ] **Step 5: Schilder.** `label()` prüft nach dem Klemmen erneut gegen die platzierten Rechtecke und schiebt in Gegenrichtung (nach oben). Reicht der Platz nicht, bleibt das Schild am Rand, und das folgende weicht aus.
- [ ] **Step 6: Neustart-Symbol.**
  - `HandIcon::RestartSelection` als eigene Zeichnung in `paint_hand_icon`: Strichstärken wie die übrigen, anders als alle anderen `HandIcon`, kein Fusion-Motiv.
  - Das genaue Motiv ist offen und kommt in die Sichtprüfung des Handtests.
- [ ] **Step 7: Fusion-Zweige.**
  - **F1 (P1-1).** „belegt: 3D-Trefferpunkt“: `snapped` wählt mit Strg den Fangpunkt mit dem kleinsten 3D-Abstand zum Trefferpunkt des Strahls auf der echten Fläche (Spec 10a §12.2), Test `ctrl_snap_picks_the_point_nearest_to_the_3d_hit`. Sonst kein Code.
  - **F7 (Z-10a-1).** „belegt“ und gleich wie heute: erledigt (bestätigt). Abweichend: Controller fragen (Bedienfrage). Nicht belegt: bleibt eigene Festlegung.
  - **F8 (Z-10a-2).** Belegte Wertebereiche oder Vorzeichen, die von heute abweichen, werden übernommen. Dazu die Tests `angle_range_follows_fusion` und `delta_signs_follow_fusion` mit den Werten aus der Belegdatei. Sonst kein Code.
- [ ] **Step 8:** Tests grün. Standardprüfung für planora-app.
- [ ] **Step 9: Bestandsliste.** Punkte P1-18, P1-25, P1-24, P1-33, Z-10a-4, P1-2, P1-35 (Schreibfehler Messen), P1-1, Z-10a-1, Z-10a-2 und Z-10a-6 (Mutationsprobe). Nicht belegte Punkte kommen nach „In Fusion nachsehen“. **Commit** `TP 10 Paket 1 Task 9: Messen-Fenster`.

### Task 10: Schwerpunkt, Massenrechnung, Schriftfeld (P1-14, P1-13, P1-35 Teil, P1-22)

**Files:**
- Modify:
  - `crates/planora-measure/src/mass.rs`: `mass_properties` Z. 160, zweiter Durchlauf Z. 190–200, Budget Z. 287, `converged` Z. 808.
  - `crates/planora-app/src/center_of_mass.rs`: `point_of` Z. 213, `CenterOfMassDialog::apply` Z. 479.
  - `crates/planora-app/src/measure_target.rs:881` (`to_element` für `CenterOfMass`).
  - `crates/planora-app/src/app.rs:3035-3047` (Menüsymbol).
  - `crates/planora-app/src/icons.rs` (`HandIcon::CenterOfMass`).
  - `crates/planora-app/src/drawing_view.rs:668,683` und `crates/planora-app/src/state.rs` (Zwischenspeicher).
  - ftl: `analysis-limit-reached`.
- Test: `crates/planora-measure/tests/{mass,mass_perf}.rs`, `crates/planora-app/tests/{center_of_mass,icons,parts_sheet}.rs`

**Interfaces:**
- Produces:
  - `HandIcon::CenterOfMass`, in `HAND_DRAWN`. Das Menü „Prüfen → Schwerpunkt“ nutzt `IconSource::Hand(HandIcon::CenterOfMass)`.
  - `AppState::title_material(&self) -> String`, zwischengespeichert in `RefCell<Option<((u64, planora_i18n::Lang), String)>>` mit dem Schlüssel `(document.content_edit_count(), planora_i18n::current())`. `drawing_view.rs` ruft es statt `document.title_material_auto()`.
- Festgelegt in `mass.rs`:
  - `converged` prüft zusätzlich die ersten Momente (`MOM..MOM+3`) gegen das Budget `share · V · Diagonale`. Damit hat der Schwerpunkt eine eigene Fehlerschranke: Fehler ≤ tol/10 · Diagonale.
  - Die Gewichte für dünne Körper (heute ein zweiter Durchlauf in Z. 195–199) werden vor dem einzigen Durchlauf aus einer Schätzung von Fläche und Volumen gesetzt, etwa aus Stufe 0.

- [ ] **Step 1: Tests.**
  - `center_of_mass_meets_its_own_tolerance` (`mass.rs`): halber NURBS-Zylinder (r = 10, h = 20) bei `Accuracy::Low` (1e-3). Analytisch liegt der Schwerpunkt `4r/(3π)` von der Schnittebene. Abweichung ≤ 1e-4 · Diagonale.
  - `thin_freeform_body_at_most_1_3_times_a_thick_one` (`mass_perf.rs`, `#[ignore]`): NURBS-Platte 100 × 100 mm, einmal 0,5 mm und einmal 20 mm dick, gleiche Flächen. Median aus 5: `assert!(thin <= thick.mul_f64(1.3))`. Die Werte beider Körper stimmen auf `tol` mit dem heutigen Ergebnis überein.
  - `hidden_center_of_mass_is_not_a_measure_point` (`center_of_mass.rs`): Analyse gewählt und dann ausgeblendet; die Messauswahl wird leer. `glyph_at` gibt für ausgeblendete `None` (bestehend).
  - `limit_of_analyses_gives_a_message`: Dokument bis `MAX_ANALYSES` füllen, dann `apply`. Erwartet `state.message == Some(tr!("analysis-limit-reached", max = MAX_ANALYSES))`, keine neue Analyse.
  - `center_of_mass_has_its_own_icon` (`icons.rs`): `HandIcon::CenterOfMass` in `HAND_DRAWN`; der Menüeintrag nutzt nicht `Icon::Distance`.
  - `title_material_is_computed_once_per_document_state` (`parts_sheet.rs`): Zähler (`#[doc(hidden)] pub fn title_material_computations_for_tests()`). Zweimal `sheet_context` gibt eine Rechnung; nach einer Materialzuweisung oder einem Sprachwechsel kommt eine neue Rechnung mit neuem Text.
- [ ] **Step 2:** Tests rot.
- [ ] **Step 3: `mass.rs`.** Momentenschranke; Gewichte vor dem Durchlauf statt zweitem Durchlauf. `cargo test -p planora-measure --test mass` grün, ohne geänderte Erwartungen.
- [ ] **Step 4: App.**
  - `to_element(CenterOfMass(id))` gibt `None`, wenn die Analyse nicht sichtbar ist.
  - `apply` meldet bei Rückgabe 0 `tr!("analysis-limit-reached", max)`. Text de „Es gibt schon { $max } Analysen; mehr gehen nicht.“, en „There are already { $max } analyses; no more can be added.“
  - Symbol `HandIcon::CenterOfMass` als eigene Zeichnung; Motiv offen für die Sichtprüfung.
  - `title_material` mit Zwischenspeicher.
- [ ] **Step 5:** Tests grün, Tempotest im Release grün. Standardprüfung für planora-measure und planora-app.
- [ ] **Step 6: Bestandsliste** (P1-14, P1-13, P1-35 Grenze und Fehlerschranke, P1-22 beide Teile). **Commit** `TP 10 Paket 1 Task 10: Schwerpunkt, dünne Körper, Schriftfeld`.

### Task 11: Eigenschaften, Genauigkeit, Rundung (P1-12, P1-7, P1-6, P1-23)

**Files:**
- Modify:
  - `crates/planora-app/src/properties.rs:829-880` (`mass_rows`).
  - `crates/planora-project/src/config.rs`: `MaterialConfig` Z. 313, Default Z. 321, Deserialize um Z. 430, Feld `materials` Z. 226–228, `load_from` Z. 1149.
  - `crates/planora-app/src/main.rs:23`.
  - Nur bei F3 belegt: `crates/planora-app/src/properties_dialog.rs`.
  - Nur bei F5 belegt: `crates/planora-i18n/src/lib.rs:695` (`fmt_num`).
- Test: `crates/planora-project/tests/config_material.rs`, `crates/planora-app/tests/properties_dialog.rs`, `crates/planora-i18n` (Unit-Tests)

**Interfaces:**
- Produces:

```rust
impl Default for MaterialConfig { /* accuracy: "low" */ }   // neue Einstellungen wie Fusion
// Vorhandene Datei ohne gültiges `materials.accuracy` liest sich als "high" (Feld `materials` mit
// `#[serde(default = "MaterialConfig::legacy")]`, `legacy()` = Default mit "high"; im eigenen
// Deserialize fehlt der Schlüssel → "high").
impl Config {
    /// Schreibt bei einer vorhandenen, lesbaren Datei ohne `materials.accuracy` einmal "high"
    /// hinein (Ok(true)); sonst nichts (Ok(false)); Lesefehler/Schreibfehler → Err.
    pub fn pin_legacy_accuracy_at(path: &Path) -> Result<bool>;
}
```

- `main.rs` ruft das vor `Config::load()` auf. Ein `Err` geht englisch ins Protokoll (`diag`); die Genauigkeit bleibt dann trotzdem „high“ (gelesen).
- Eigenschaftenfeld: Volumen und Fläche über `fmt3` mit den Einheiten aus `current_mass_units()`, wie die Masse.

- [ ] **Step 1: Tests.**
  - `new_config_defaults_to_low_accuracy`: `Config::default().materials.accuracy() == Accuracy::Low`.
  - `existing_config_without_accuracy_reads_as_high`: Datei `{"language":"de"}` gibt `Accuracy::High`.
  - `pin_writes_high_once`: Der erste Aufruf gibt `Ok(true)`, und die Datei enthält danach `"accuracy": "high"`. Der zweite Aufruf gibt `Ok(false)`, und die Datei ist bytegleich.
  - `pinning_does_not_create_a_missing_file`: Ergebnis `Ok(false)`, die Datei gibt es nicht.
  - `readonly_config_without_accuracy_still_reads_high` (Review Focus 4): Datei schreibgeschützt. `pin` gibt `Err`, `load_from` gibt `High`, und der Inhalt ist unverändert.
  - `property_panel_shows_three_decimals` (`properties_dialog.rs`): Würfel 10 mm zeigt Volumen „1 000,000 mm³“ und Fläche „600,000 mm²“ (de).
  - Bestehende Tests, die stillschweigend „Hoch“ annehmen, setzen die Genauigkeit ausdrücklich.
- [ ] **Step 2:** Tests rot.
- [ ] **Step 3: Bauen.** Config-Änderungen, `main.rs`-Aufruf, `mass_rows` mit drei Nachkommastellen.
- [ ] **Step 4: F3 (P1-6).**
  - „belegt“: Für Netzkörper zeigt das Eigenschaften-Fenster genau die Netzangaben, die die Belegstelle nennt und die die App hat. Jede Zeile hat einen eigenen Schlüssel `props-mesh-<name>` (de/en); Masse und Trägheit entfallen für Netzkörper. Test `mesh_body_properties_show_mesh_data_only`. Nennt die Quelle Angaben, die die App nicht hat: dem Controller melden.
  - „nicht belegt“: kein Code, bleibt „≈“.
- [ ] **Step 5: F5 (P1-23).**
  - „belegt: halb aufwärts“: `fmt_num` rundet exakte dezimale Hälften vom Nullpunkt weg; maßgeblich ist der exakte Dezimalwert des `f64`. Tests: `fmt_num(12.5, 0) == "13"`, `fmt_num(-12.5, 0) == "-13"`, `fmt_num(0.125, 2) == "0,13"` (de), `fmt_num(0.375, 2) == "0,38"`. Danach `rg -n "\"12\"|,5\b" crates/*/tests` zum Finden nutzen und `cargo test --workspace` laufen lassen (Ausgabe in eine Datei). Nur Erwartungen mit echter dezimaler Hälfte anpassen, je Datei begründet im Commit.
  - Sonst kein Code; Zeile in „In Fusion nachsehen“.
- [ ] **Step 6:** Tests grün. Standardprüfung für planora-project, planora-app und, bei F5, planora-i18n samt `cargo test --workspace` (Rundung betrifft alle).
- [ ] **Step 7: Bestandsliste** (P1-12, P1-7, P1-6, P1-23). **Commit** `TP 10 Paket 1 Task 11: Eigenschaften, Genauigkeit, Rundung`.

### Task 12: Einheiten cm und m (Z-10b-4, bedingt)

**Vorbedingung:** Der Controller bestätigt vorher, dass cm und m als zwei weitere Einträge der vorhandenen Einstellung „Maßeinheit“ kommen. Das entspricht der Dokumenteinheit in Fusion (F9). Ohne Bestätigung: Task überspringen, Z-10b-4 bleibt „offen“ mit Vermerk „Frage an Dennis“.

**Files:**
- Modify:
  - `crates/planora-i18n/src/lib.rs:442` (`DisplayUnit`) und jede Stelle mit `DisplayUnit::Zoll` außerhalb der Tests. Heute 26 Stellen in 18 Dateien: `rg -n "DisplayUnit::Zoll" crates --glob '!**/tests/**'`.
  - `crates/planora-app/src/properties_dialog.rs` (`length_unit`).
  - `crates/planora-drawing/src/sheet_info.rs:251-270`.
  - `crates/planora-app/src/settings_window.rs`.
  - ftl: `drawing-units-cm`, `drawing-units-m` und die Namen der Einheiten in der Auswahl.
- Test: `crates/planora-app/tests/{units_settings,properties_dialog,drawing_units}.rs`, Unit-Tests in `planora-i18n`

**Interfaces:**
- Produces:
  - `pub enum DisplayUnit { Millimeter, Zentimeter, Meter, Zoll }`.
  - Kennungen `"cm"` und `"m"`; `mm_per_unit` 10 und 1000.
  - `decimals` 3 und 5: dieselbe Auflösung wie mm mit 2 Stellen.
  - Symbole `cm²/cm³`, `m²/m³`.
  - `length_unit` gibt `LengthUnit::Cm` bzw. `LengthUnit::M`; die Masse zeigt dann g bzw. kg laut `mass_units`.
  - Zeichnungsnotizen für cm/m: metrische Kantennotiz wie mm; `units_note` gibt `Some(tr!("drawing-units-cm"))` bzw. `Some(tr!("drawing-units-m"))`.
- Konfiguration: `length_unit` speichert die Kennung. Alte Dateien bleiben gültig; kein Dateiformat, weil die Einheit nicht im Dokument steht.

- [ ] **Step 1: Tests.**
  - `centimeter_and_meter_can_be_chosen_and_are_saved` (units_settings).
  - `properties_in_cm_show_g_and_cm3`: Würfel 10 mm zeigt „1,000 cm³“.
  - `properties_in_m_show_kg_and_m3`.
  - `lengths_parse_and_format_in_cm_and_m` (i18n): „2,5 cm“ = 25 mm, „0,02 m“ = 20 mm.
  - `drawing_note_in_cm_and_m`.
- [ ] **Step 2:** Tests rot.
- [ ] **Step 3:** Varianten und alle Zweige ergänzen; der Compiler führt über die `match`-Stellen.
- [ ] **Step 4:** Tests grün. Standardprüfung für planora-i18n, planora-drawing, planora-app und planora-kernel (`boolean/budget.rs` nutzt `DisplayUnit`).
- [ ] **Step 5: Bestandsliste** (Z-10b-4). **Commit** `TP 10 Paket 1 Task 12: Einheiten cm und m`.

### Task 13: Material und Mehrfachauswahl (P1-15, P1-35 Rest, P1-10, Z-10b-3, P1-8)

**Files:**
- Modify:
  - `crates/planora-feature/src/materials.rs` (neue Funktion neben `edit_design_material`).
  - `crates/planora-app/src/material_dialog.rs`: `design_menu` Z. 512, `drop_outline`/`selection_outline` Z. 760–780, `show_in_ws` Z. 956–1000.
  - `crates/planora-material/src/units.rs:79` (`parse_density`).
  - `crates/planora-project/src/config.rs` (Deserialize `MaterialConfig`, doppelte Namen).
  - `crates/planora-app/src/state.rs`: direkte Zuweisungen Z. 2646, 2728, 6864, 7111; `scene_marks` Z. 3235.
  - `crates/planora-app/src/commands.rs` (`delete_selection`).
  - `crates/planora-material/data/materials.txt` (nur bei F4-Abweichungen).
  - ftl: `material-refresh-from-library`, `material-config-renamed`.
- Test: `crates/planora-feature/tests/` (Materialtests), `crates/planora-material/tests/{units,library}.rs`, `crates/planora-project/tests/config_material.rs`, `crates/planora-app/tests/{material_dialog,material_undo}.rs`

**Interfaces:**
- Produces:

```rust
// planora_feature::Document
/// Ersetzt die Kopie des Materials `from.id` „In diesem Entwurf“ durch die Werte von `from`
/// (Dichte, Farbe, Glanz, Name, Gruppe). Eine Änderung (ein Rückgängig-Schritt, Beschriftung wie
/// „Material bearbeiten“); `false`, wenn es keine Kopie gibt oder sie schon gleich ist.
pub fn refresh_design_material(&mut self, from: &planora_material::Material) -> bool;
// planora_project::config::MaterialConfig
#[serde(skip)] pub renamed: Vec<(String, String)>, // (alter Name, neuer Name) beim Laden
// AppState
/// Setzt `selected_body` und beendet die Strg-Liste (jede Zuweisung außerhalb von
/// `set_body_selection`/`toggle_body_selected`).
pub fn select_single_body(&mut self, b: Option<usize>);
```

- Doppelte Namen: Der zweite und jeder weitere bekommt den Zusatz „ (2)“, „ (3)“ … Dazu kommt ein Protokolleintrag (englisch) und einmal `state.info = Some(tr!("material-config-renamed", old, new))` im aktiven Tab beim Start.
- `parse_density`: Die Einheit beginnt am ersten Buchstaben, der kein Exponent ist. Ein Exponent ist `e`/`E`, auf den eine Ziffer oder Vorzeichen plus Ziffer folgt.

- [ ] **Step 1: Tests.**
  - `parse_density_accepts_exponents` (units.rs):
    - `parse_density("7.85e3 kg/m^3") == Some(7850.0)`;
    - `parse_density("7.85e0") == Some(7850.0)` (g/cm³ ist die Vorgabe);
    - `parse_density("1e-3 g/mm^3") == Some(1000.0)`;
    - `parse_density("7,85e3 kg/m^3") == Some(7850.0)`.
  - `duplicate_names_get_a_suffix_and_are_reported` (config_material): zwei Einträge „PLA rot“ mit verschiedenen Kennungen geben die Namen „PLA rot“ und „PLA rot (2)“, und `renamed` hat einen Eintrag.
  - `refresh_from_library_is_one_undo_step` (material_undo):
    - Dichte der Dokumentkopie ändern, dann „Aus Bibliothek aktualisieren“.
    - Danach Bibliothekswert, ein Rückgängig-Schritt mit Beschriftung `undo-material-edit`.
    - Rückgängig stellt die Kopie wieder her.
    - Der Menüeintrag fehlt bei Materialien ohne Bibliothekseintrag.
  - `write_error_on_close_is_shown` (material_dialog): Schreiben schlägt fehl, Fenster im selben Bild geschlossen. Erwartet `state.message == Some(material_dialog::save_failed_text())`.
  - `direct_body_assignment_ends_the_ctrl_list`: Strg-Wahl A, B (Anker B), dann ein Befehl, der den Körper direkt setzt (etwa Boolesche Operation, Z. 2646), sodass derselbe Index wieder gewählt ist. `body_selection()` hat danach genau einen Körper. So gelesen ist der Punkt eine Fehlerbeschreibung aus `offene-punkte.md:3755`.
  - `delete_removes_all_ctrl_selected_bodies_in_one_undo_step`: drei Würfel, zwei per Strg gewählt, Entf, Rückfrage bestätigen. Ein Körper bleibt; ein Rückgängig gibt drei.
  - `delete_multi_selection_with_mesh_and_hidden_bodies` (Review Focus 5): Netzkörper plus ausgeblendeter Körper (im Browser per Strg gewählt) plus Würfel. Alle drei weg, ein Rückgängig stellt alle wieder her.
  - `dragging_material_marks_every_face_of_the_body`: Während des Ziehens enthält `scene_marks().1` für jede Fläche des Körpers unter dem Zeiger ein `Pick::Face`.
  - `ctrl_selection_marks_every_face_of_each_body`: dasselbe für alle Körper einer Mehrfachauswahl (≥ 2).
  - `mesh_body_drag_keeps_the_outline`: Netzkörper ohne Kernelflächen behalten beim Ziehen den Umriss (`drop_outline` bleibt nur für sie).
- [ ] **Step 2:** Tests rot.
- [ ] **Step 3: Material.**
  - `refresh_design_material` bauen.
  - Menüeintrag in `design_menu`, nur wenn `planora_material::builtin(id)` oder ein eigenes Material gleicher Kennung in `config.json` existiert. Text de „Aus Bibliothek aktualisieren“, en „Update from library“.
  - `parse_density` mit Exponenten.
  - Doppelte Namen beim Laden auflösen.
  - Schreibfehler beim Schließen: `show_in_ws` setzt bei `!keep && !written` `tab.state.message`.
- [ ] **Step 4: Auswahl.**
  - `select_single_body` statt der vier direkten Zuweisungen.
  - `delete_selection`: nach dem Analyse-Zweig, vor der Zeitleiste. Hat `body_selection()` mehr als einen Körper: deren `naming_origin(..).feature` entdoppeln und dann `request_delete_many`.
  - `scene_marks` markiert alle Flächen von `material_drop` und, bei mindestens zwei gewählten Körpern, alle Flächen jedes gewählten Körpers. `rebuild_scene` nur, wenn sich der Körper unter dem Zeiger ändert.
  - Für Körper mit Flächen entfallen `drop_outline` und `selection_outline`.
- [ ] **Step 5: F4 (P1-8).**
  - Für jede in der Belegdatei genannte Abweichung über 1 %: Der Wert wird nur korrigiert, wenn eine öffentliche Quelle, die nicht von Autodesk stammt, ihn stützt. Diese Quelle kommt in die Spalte `quelle` von `materials.txt`, nie Autodesk.
  - Eine Klasse, die anders heißt: nur den Anzeigenamen in der ftl angleichen; Kennungen bleiben.
  - Ohne solche Quelle: Wert bleibt, Zeile in „In Fusion nachsehen“.
  - Test `library_densities_match_the_checked_values` (library.rs) mit der Tabelle der geprüften Werte.
  - Nicht belegt: bleibt eigene Festlegung.
- [ ] **Step 6:** Tests grün. Standardprüfung für planora-feature, planora-material, planora-project und planora-app.
- [ ] **Step 7: Bestandsliste** (P1-15; P1-35 Dichte, Namen, Schreibfehler, Strg-Liste; P1-10, Z-10b-3, P1-8). **Commit** `TP 10 Paket 1 Task 13: Material und Mehrfachauswahl`.

### Task 14: STEP: verkehrte Schale drehen, 500-Flächen-Probe (P1-11, P1-40)

**Files:**
- Modify:
  - `crates/planora-kernel/src/topology.rs` (`impl Solid`).
  - `crates/planora-step/src/read/import.rs:292-370` (`import_one`).
  - `crates/planora-step/tests/stage3.rs` (Generator).
  - ftl: `step-r-shell-turned`.
- Create: `crates/planora-step/tests/data/freiform_platte_500.step` (vom Generator)
- Test: `crates/planora-kernel/tests/topology.rs`, `crates/planora-step/tests/read_import.rs`, `crates/planora-measure/tests/mass_perf.rs`

**Interfaces:**
- Produces:
  - `pub fn turned_inside_out(&self) -> Solid` (Solid): jede Fläche `same_sense` umgekehrt, jede Schleife `Loop::reversed()`. Ein zweimal gedrehter Körper ist gleich dem Original.
  - `import_one` misst nach `normalize_until` das Netzvolumen (`planora_mesh::mass_properties` auf `tessellate` mit `CLASSIFY_CHORD`). Ist es kleiner als 0: `turned_inside_out()` und die Warnung `tr!("step-r-shell-turned", name)`. Text de „„{ $name }“: Die Schale war nach innen gekehrt und wurde gedreht.“, en „"{ $name }": the shell was inside out and has been turned.“

- [ ] **Step 1: Tests.**
  - `turning_twice_gives_the_same_solid` (topology.rs).
  - `inside_out_shell_is_turned_and_measurable` (read_import.rs):
    - Würfel 10 mm exportieren. Im Text bei allen `ADVANCED_FACE` `.T.` → `.F.` tauschen (Schale nach innen gekehrt), einlesen.
    - Ergebnis `Ok`, Netzvolumen ≈ 1000 auf 1e-6.
    - Die Warnung ist vorhanden.
    - `planora_measure::mass_properties` gibt kein `NotSolid`. Liegt `planora-measure` nicht in den Dev-Abhängigkeiten von `planora-step`, gilt Volumen > 0 über `planora_mesh`.
  - `mass_perf_freeform_plate_500` (mass_perf.rs, `#[ignore]`):
    - Datei `freiform_platte_500.step` lesen; mindestens 480 NURBS-Flächen: `assert!(nurbs_faces >= 480)`.
    - `mass_properties` bei „Hoch“: Median aus 5 `assert!(t < Duration::from_secs(1))`.
    - `mass_perf_step_samples` erfasst die Datei ebenfalls.
- [ ] **Step 2:** Tests rot (die Probe fehlt noch).
- [ ] **Step 3: Drehen.** `turned_inside_out` und den Schritt in `import_one` bauen.
- [ ] **Step 4: Generator.**
  - `write_freeform_plate_sample` in `stage3.rs` (`#[ignore = "schreibt die Probe tests/data/freiform_platte_500.step"]`).
  - Platte 225 × 225 × 5 mm mit 22 × 22 Löchern r = 2 im Raster 10 mm. Jedes Loch ist ein `ProfileLoop::nurbs_loop` eines rationalen NURBS-Kreises, extrudiert mit `extrude`.
  - Ergebnis: 484 NURBS-Mantelflächen und 6 ebene.
  - Export über `common::export`, schreiben nach `crates/planora-step/tests/data/`.
  - Kopfzeile der Datei: Projektlizenz, eigene Arbeit; keine fremden Namen.
  - Einmal laufen lassen. Dateigröße notieren; über 5 MB den Controller fragen.
- [ ] **Step 5:** Tests grün (Tempotest im Release). Standardprüfung für planora-kernel, planora-step und planora-measure.
- [ ] **Step 6: Bestandsliste** (P1-11, P1-40). **Commit** `TP 10 Paket 1 Task 14: STEP-Schale drehen, 500-Flächen-Probe`.

### Task 15: Aufräumen, Testlücken, Wackeltests (P1-34, P1-38, P1-39, Z-10a-6 Rest, P1-37)

**Files:**
- Modify:
  - `crates/planora-measure/src/{closest,region,exact,mass,section}.rs`: Sehne, `to2` (region.rs Z. 72 und 169), Quaderfaltung (exact.rs Z. 191/202/222, mass.rs Z. 882, section.rs Z. 115).
  - `crates/planora-project/src/config.rs:489` und `crates/planora-app/src/measure_format.rs` (Einheitenliste, `value_text`).
  - `crates/planora-app/src/measure_overlay.rs:262` (Doku zu `axis_color`).
  - `crates/planora-app/tests/addins_window.rs` (`katalog_warten`).
- Test: `crates/planora-app/tests/{measure_dialog,measure_format,measure_overlay,measure_sketch,measure_target,center_of_mass,parts_sheet,material_dialog,addins_window}.rs`, `crates/planora-measure/tests/closest.rs`

**Interfaces:**
- Produces:
  - `pub const MEASURE_UNIT_IDS: [&str; 5] = ["mm", "cm", "m", "in", "ft"]` in `planora_project::config`. `SecondaryUnit` (app) baut darauf auf.
  - `pub(crate) fn to2(frame: &Frame, p: DVec3) -> DVec2` (region.rs).
  - Alle Quader laufen über `coarse::bounds`.
  - Die Sehnenformel `min(0,01 · Diagonale, 0,01)` steht nur in `closest::element_chord` (Task 4). `rg -n "min\(0\.01\)" crates` findet sonst nichts.

- [ ] **Step 1: Aufräumen.**
  - Code zusammenlegen; `value_text` mit einem `match` über `ValueKind`; Doc-Kommentar für `axis_color`.
  - Test `secondary_units_match_the_config_ids` (measure_format).
  - Standardprüfung für planora-measure, planora-project und planora-app, ohne geänderte Testerwartungen.
- [ ] **Step 2: Testlücken 10a (P1-38).** Jeweils ein Test in der passenden Datei:
  - `values_in_inch_use_inch_and_three_decimals`;
  - `secondary_unit_shows_bracket_values`;
  - `area_bracket_value_uses_square_units`;
  - `angles_of_opposite_directions_stay_between_0_and_180`;
  - `arc_without_full_circle_shows_radius_and_center`;
  - `annulus_face_shows_area_and_loop_length`;
  - `cone_face_direction_is_its_axis`;
  - `body_filter_picks_whole_bodies_only`;
  - `value_tooltip_is_shown_on_hover`;
  - `cancel_inside_the_search_loop_stops_quickly` (planora-measure: `cancel` wird nach 3 Aufrufen `true` → `Err(Cancelled)` in unter 50 ms);
  - `finishing_the_sketch_with_measure_open_keeps_a_valid_selection`;
  - `measure_on_a_sketch_on_a_slanted_plane`.
  - Der Tempotest mit 490 Flächen stammt aus Task 6.
- [ ] **Step 3: Testlücken Z-10a-6.** `ctrl_click_snaps_to_the_nearest_snap_point` und `shift_click_hides_snap_points_and_picks_the_whole_element` mit echten Tasten-Ereignissen (Spec 10a §5).
- [ ] **Step 4: Testlücken 10b (P1-39).**
  - `com_glyph_moves_after_a_geometry_change`;
  - `measuring_after_deleting_the_body_clears_the_point`;
  - `edge_next_to_the_glyph_is_still_pickable`;
  - `parts_list_follows_assignment_and_language_switch`;
  - `multi_selection_assigns_material_to_every_body`.
- [ ] **Step 5: Wackeltests (P1-37).**
  - `katalog_warten` wartet nicht mehr auf „2 Bilder und 50 ms Ruhe“, sondern auf einen festen Zustand. Neu dafür: `#[doc(hidden)] pub fn settled(&self) -> bool` an `crate::plugins::Plugins` (`ws.plugins`): Katalog geladen, Details des gewählten Eintrags geladen oder kein Eintrag gewählt, kein Holen und kein Prüfen offen. Die Zeitgrenze von 60 s bleibt nur als Fehlerwächter.
  - Plug-in-Tests unter Last: dreimal parallel `cargo test -p planora-plugin-host` und `cargo test -p planora-app --test addins_window`. Jeden Test, der einmal rot wird, auf eine Zeitannahme prüfen und sie durch eine Bedingung ersetzen.
  - Nachweis: `for i in $(seq 1 20); do cargo test -p planora-app --test addins_window install_button_starts_link_install || break; done` läuft 20-mal grün.
- [ ] **Step 6:** Standardprüfung für alle geänderten Crates.
- [ ] **Step 7: Bestandsliste** (P1-34, P1-38, P1-39, Z-10a-6, P1-37). **Commit** `TP 10 Paket 1 Task 15: Aufräumen, Testlücken, Wackeltests`.

### Task 16: Doku

**Files:**
- Modify:
  - `docs/superpowers/offene-punkte.md` (10a Z. 3614–3664, 10b Z. 3706–3770, neuer Abschnitt am Ende);
  - `CHANGELOG.md` (Abschnitt `## 0.0.2-dev.7`);
  - `docs/funktionen.md` (Inhaltsverzeichnis Z. 7–40, zwei neue Abschnitte);
  - `docs/superpowers/tp10-abschluss-paket1.md`.

**Interfaces:**
- Consumes: die Status aller Tasks in der Bestandsliste.

- [ ] **Step 1: `offene-punkte.md`.**
  - Jede Zeile der Bestandsliste bekommt am Zeilenende in `offene-punkte.md` ihren Status kursiv: `— *TP 10 Abschluss: erledigt (Task N)*`, `— *verschoben nach TP 17*` oder `— *bleibt eigene Festlegung*`.
  - Neuer Abschnitt `## Vorgemerkt für andere Teilprojekte (aus TP 10 Abschluss, Paket 1)`:
    - **TP 17:** Stückliste je Komponente; Komponentenwahl in Messen; Standardmaterial an der Stammkomponente; Material an Komponenten mit Vererbung; Schnittfarbe; Komponentenfarben.
    - **TP 29:** Auswahl 2 heller nur im Umriss; Umrisse für Punkte, Ebenen und Körper.
    - **Zeichnungen Stufe 2:** Messen in der Zeichnung; Schwerpunkt-Werte in der Zeichnungsansicht.
- [ ] **Step 2: CHANGELOG** unter `## 0.0.2-dev.7`, in Laiensprache, je Zeile ein Punkt.
  - `### Neu`: „Aus Bibliothek aktualisieren“, Einheiten cm/m (falls Task 12 gelaufen), eigene Symbole für „Auswahl neu“ und „Schwerpunkt“.
  - `### Geändert`: Messen schneller (große Körper, Freiformflächen), drei Nachkommastellen, Genauigkeit „Niedrig“ für neue Einstellungen, Ziehen und Mehrfachauswahl färben ganze Körper, Entf löscht alle gewählten Körper.
  - Neuer Unterabschnitt `### Behoben`: Fußpunkt, Berührung, Kegel über der Spitze, NURBS-Kreise, verkehrte STEP-Schalen, Sprachwechsel, Schreibfehler werden gemeldet.
- [ ] **Step 3: `docs/funktionen.md`.**
  - Neue Abschnitte `## Messen` und `## Material und physikalische Eigenschaften`, mit Einträgen im Inhaltsverzeichnis vor „Feature-Baum“.
  - Je Abschnitt: Status, Bedienung, Grenzen. Grenzen sind die Punkte mit „bleibt eigene Festlegung“ und die verschobenen Punkte.
  - Ubuntu wird nicht ausgeschlossen.
- [ ] **Step 4: Prüfen.**
  - `rg -n "\| offen" docs/superpowers/tp10-abschluss-paket1.md` findet nichts, außer Z-10b-4 bei übersprungenem Task 12; das dem Controller melden.
  - `cargo deny check`.
  - `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 5: Commit** `TP 10 Paket 1 Task 16: Doku`.
