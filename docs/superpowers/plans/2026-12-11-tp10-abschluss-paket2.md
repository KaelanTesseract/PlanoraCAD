# TP 10 Abschluss, Paket 2 (Querschnitt und Kollision) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alle offenen Punkte aus Querschnittanalyse (10c) und Kollision (10d) abschließen: Torus genau schneiden, Teilkonturen, abbrechbare Konturrechnung im Pool, Fangpunkte an Schnittkanten, Netzkörper füllen, GPU-Test der Füllung, Sichtbarkeit beim Laden, Berührungen an Torus- und Freiformflächen, Volumen statt „nicht berechenbar“, wachsende Überlappungsschwelle. Am Ende ist jeder Punkt in `offene-punkte.md` erledigt, verschoben oder „bleibt eigene Festlegung“.

**Architecture:** Zuerst die Bestandsliste (Task 1) und die Fusion-Belege (Task 2); spätere Tasks verzweigen mit fester Regel auf deren Ergebnis. Danach von unten nach oben:
- `planora-kernel`: Ebenenschnitt mit Teilergebnis und Abbruch, Torus in allgemeiner Lage über den vorhandenen Weg `general::intersect_general` (Freiform-Toleranz); Berührung deckungsgleicher Tori und Freiformflächen.
- `planora-measure`: Teilkontur (offene Ketten nur als Kanten), Ringe der Regionen einmal gerechnet.
- `planora-app`: ein Auftrag je Schnittstand mit begrenztem Arbeiterpool; Linienzüge und Ringe im Cache statt je Bild; Fangpunkte an Schnittkanten; zwei Griffe; Füllung geschlossener Netzkörper; Kollisions-Schwelle, Ersatzvolumen, Fusion-Zweige.
- `planora-render`: nur ein neuer Offscreen-Test der Stencil-Füllung.
- `planora-project`: Laden behält die gespeicherte Sichtbarkeit.

Zum Schluss die Doku mit Handtest-Abschnitt.

**Tech Stack:** Rust-Workspace PlanoraCAD (egui/wgpu, cargo-nextest).
- Crates: `planora-kernel`, `planora-measure`, `planora-exchange` (nur `Progress`), `planora-render` (nur Test), `planora-project`, `planora-feature` (nur Test), `planora-i18n`, `planora-app`.
- Keine neue Abhängigkeit: Der Pool ist `std::thread::scope` mit fester Arbeiterzahl.

**Spec:** `docs/superpowers/specs/2026-12-10-tp10-abschluss-design.md`.
- Gilt nur „Paket 2“ (Z. 187–219), dazu Z. 1–87 (Umfang, Nur-Verweis, Bestandsliste, Fusion-Regel), „Tempoziele“ (Z. 288–291) und „Einschränkungen“ (Z. 293–315).
- Quellen der Punkte:
  - `docs/superpowers/offene-punkte.md` (10c Z. 4162–4202, 10d Z. 4204–4214);
  - `docs/superpowers/specs/2026-12-05-querschnittanalyse-design.md`, Plan `docs/superpowers/plans/2026-12-05-querschnittanalyse.md`;
  - `docs/superpowers/specs/2026-12-06-kollision-design.md`, Plan `docs/superpowers/plans/2026-12-06-kollision.md`.

## Global Constraints

- **Arbeitsort:** nur Worktree `D:\Testumgebung\PlanoraCAD-tp10-p2`, Zweig `feature/tp10-abschluss-2`. Bei Code-Fragen zuerst `graphify query "<frage>"` im Repo `D:\Testumgebung\PlanoraCAD`, dann die Dateien lesen.
- **Vorbild Fusion:** Verhalten wie Autodesk Fusion, aber kein Autodesk-Material im Repo, also keine Symbole, Texte, Bilder und keine Zitate über 15 Wörter.
- **Texte:** nur über `tr!`/`msg!`. Jeder neue Schlüssel steht in `crates/planora-i18n/languages/de.ftl` **und** `en.ftl`.
- **Sprache im Code:** Kommentare deutsch. Log-, Panic- und Assert-Texte englisch; die Tests `*_speaks_english` bleiben grün.
- **Dateiformat:** master schreibt Format 34 (`FORMAT_VERSION` in `crates/planora-project/src/convert.rs:75`). Paket 2 speichert keine neuen Daten, also keine neue Formatnummer. Alte Dateien laden und speichern bytegleich. Braucht ein Task doch neue Daten, anhalten und den Controller fragen (dann Format 35).
- **Neue Dialoge:** keine geplant. Entsteht doch einer, bekommt er `.dock_key(...)` mit einem Schlüssel aus `detach::DIALOG_KEYS`.
- **Rückgängig:** Ein Befehl ist ein Rückgängig-Schritt.
- **Cargo:** Jeder Lauf mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Nie `cargo … | head`; die Ausgabe ganz lesen oder in eine Datei im Scratchpad leiten.
- **Tests:** cargo-nextest, gebündelt in `tests/all.rs` je Crate.
  - Neue Testdatei: danach `python tools/bundle-tests.py` (sonst schlägt `all_test_files_are_listed` fehl).
  - Eine Datei: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`; ein Test: `-E 'test(=datei::name)'`.
  - Unit-Tests in `src`: `cargo nextest run -p <crate> --lib -E 'test(/name/)'`.
- **Standardprüfung** (am Ende jedes Code-Tasks):
  - `cargo nextest run -p <crate>` für jede geänderte Crate;
  - `cargo fmt -p <crate> -- --check` je geänderter Crate, nie `--all`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo deny check`, wenn `Cargo.toml` oder `Cargo.lock` geändert wurde.
- **Tempotests:** Paket 2 hat keine Ziele mit festem Wert (Spec Z. 290 nennt nur Paket 1). Entsteht doch eine Zeitmessung, dann mit `#[ignore = "Laufzeit, nur im Release"]`, Aufruf `cargo nextest run -p <crate> --release --run-ignored only -E 'test(=…)'`, Median aus 5 Läufen.
- **GPU-Tests:** über `analysis_common::{gpu, gpu_lock}` (`crates/planora-render/tests/analysis_common/mod.rs`). Ohne Adapter scheitern sie, außer `PLANORA_NO_GPU=1` ist gesetzt.
- **Fusion-Regel:** Task 2 schreibt je Frage `belegt: …` oder `nicht belegt`.
  - „Belegt“ wird so gebaut.
  - „Nicht belegt“: Das heutige Verhalten bleibt (Ausnahme: wo die Spec selbst einen Standard nennt, steht das im Task). Status „bleibt eigene Festlegung“, dazu eine Zeile in „In Fusion nachsehen“ der Bestandsliste.
  - „Belegt, aber anders als heute“ bei einer Frage, für die der Task keine Bauvorschrift hat: den Controller fragen. Der Punkt bleibt bis dahin „offen“.
- **Commits:**
  - Autor `Dennis Guse <info@dennis-guse.de>`.
  - Deutsche Nachricht `TP 10 Paket 2 Task N: <Titel>`.
  - Letzte Zeile genau `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
  - Kein Push und kein `git stash` ohne Pfadangabe.
  - Testaufnahmen aus `.update-test` nie committen.
- **Nicht Teil des Plans:** voller Testlauf Windows + WSL (`tools/pruefung.ps1`, `-Linux`), Handtest (nur nach Go, 1920×1080), Merge und Vault-Notiz. Das macht der Controller.
- **Bestandsliste nachtragen:** Jeder Task trägt am Ende den Status seiner Punkte in `docs/superpowers/tp10-abschluss-paket2.md` ein (Spalte Status, mit „Task N“).

## Review Focus

1. **Schneller Wechsel des Schnittstands bei vielen Körpern** (Feld tippen, Griff loslassen, Rückgängig, Marker ziehen, während Aufträge laufen). Alte Aufträge enden im Kern, der Pool wird nie überschritten, ein veraltetes Ergebnis erscheint nie. Test in Task 5: `rapid_key_changes_never_show_stale_contours_or_exceed_pool`.
2. **Ebene tangential an einen Torus oder quer durch die Torusmitte** (Berührkreis außen, Ebene durch die Achse bei schräger Lage). Keine Stücke der Länge null, keine Panik, ein Berührkreis gibt nichts. Test in Task 3: `tangent_planes_on_torus_give_no_zero_length_pieces`.
3. **Fangpunkt an einer Schnittkante gewählt, dann Ebene geändert oder Modell neu berechnet.** Die Auswahl verschwindet oder findet dieselbe Kante; sie springt nie auf eine andere. Test in Task 6: `section_snap_dropped_when_plane_changes`.
4. **Kollision sehr großer Körper mit kleiner echter Überlappung** (Stift Ø 1 mm in einem Block 1000 mm) neben großen berührenden Flächen. Der Stift zählt, die Berührung bleibt Berührung. Test in Task 11: `pin_in_large_block_counts_and_large_touching_faces_do_not`.
5. **Datei mit mehreren sichtbaren Querschnitten** (nach P2-6 möglich), dann Einblenden über Zeile oder Ordner-Auge. Es schneidet immer genau einer (der erste sichtbare); Einblenden eines anderen blendet die übrigen aus. Test in Task 9: `two_visible_after_load_cut_with_first_and_showing_another_hides_rest`.

---

### Task 1: Bestandsliste anlegen

**Files:**
- Create: `docs/superpowers/tp10-abschluss-paket2.md`

**Interfaces:**
- Produces: die Kennungen, die alle Tasks nutzen.
  - `P2-1` … `P2-16` sind die Nummern der Spec, Paket 2 (Z. 189–206).
  - Zusatzpunkte nach der Lücken-Regel (Annahmen „zum Prüfen“ und eine Grenze aus `offene-punkte.md`):
    - `Z-10c-1`: Drehachse des Winkels (Welt-X in die Ebene, sonst Welt-Y; Rechte-Hand-Regel), Z. 4171.
    - `Z-10c-2`: höchstens ein Querschnitt sichtbar, Z. 4172.
    - `Z-10c-3`: Querschnitt nicht in der Zeitleiste, Ebene am Marker, Z. 4173.
    - `Z-10c-4`: Ebene auf einer Fläche bei Abstand 0 zeigt nur Luft, Z. 4174.
    - `Z-10c-5`: Ausblend-Seite für Körper, Kanten, Netzkörper; Skizzen und Hilfsgeometrie nicht geschnitten, Z. 4175.
    - `Z-10c-6`: Schraffur unter 45°, Z. 4176 (Teil).
    - `Z-10c-7`: Querschnitt wirkt überall, auch auf Vorschau-Körper, Z. 4177.
    - `Z-10c-8`: Fangen von 3D-Skizzen an Körperecken beachtet Schnitt und Slice, Z. 4190.
- Abschnitte der Datei: `## Bestand` (Tabelle), `## In Fusion nachsehen`, `## Handtest Paket 2`, `## Verschoben`.

**Zuordnung.** Links die Zeile, rechts Paket-Punkt und Anfangsstatus. Ohne Zusatz ist der Status „offen“; „Entsch.“ steht für „Entscheidung, kein offener Punkt“.
- **offene-punkte.md, 10c:** 4164 P2-12 · 4165 P2-3 · 4166 Entsch. (Testnotiz) · 4169 Entsch. (Handtest-Korrektur Dennis) · 4170 Entsch. (Handtest-Korrektur) · 4171 Z-10c-1 · 4172 Z-10c-2 · 4173 Z-10c-3 · 4174 Z-10c-4 · 4175 Z-10c-5 · 4176 geteilt: 45° → Z-10c-6, Abstand → verschoben nach TP 29 · 4177 Z-10c-7 · 4178 P2-5 · 4179 P2-2 · 4181 P2-3 · 4182 Entsch. · 4183 P2-1 und P2-12 · 4185 Entsch. · 4186 P2-6 · 4187 P2-7 · 4188 Entsch. · 4189 P2-4 · 4190 Z-10c-8 · 4191 Entsch. (Regel), Doku-Teil → P2-11 · 4192 verschoben nach TP 29 · 4193 verschoben nach TP 29 (Nahebene, Darstellung) · 4194 verschoben nach TP 29 · 4195 P2-5 · 4196 P2-1 · 4198 P2-8 · 4199 P2-9 · 4200 P2-10 · 4201 P2-11 · 4202 Handtest Paket 2.
- **offene-punkte.md, 10d:** 4208 P2-13 · 4209 P2-13 · 4210 verschoben nach TP 29 (Interferenz-Farben) · 4211 P2-14 · 4212 P2-15 · 4213 P2-16 · 4214 verschoben nach Plug-in-Schnittstelle (nach 1.1).
- **Spec 10c (`2026-12-05-querschnittanalyse-design.md`):** 28 Entsch. (Viertelschnitt, Spec Z. 17) · 29 verschoben nach TP 17 (Schnittfarbe „aus Komponente“) · 31 Entsch. · 32 verschoben nach Zeichnungen Stufe 2 · 33 Entsch. (10e ff. gebaut) · 144 P2-7 · 178 P2-5.
- **Spec 10d (`2026-12-06-kollision-design.md`):** 20 Entsch. (Dennis 2026-12-06) · 21 Entsch. · 22 Entsch. · 23 verschoben nach TP 17 (Komponentenwahl) · 24 Entsch. (Spec Z. 19) · 116 P2-13 · 117 P2-13 · 118 verschoben nach TP 29.

- [ ] **Step 1: Datei anlegen.**
  - Kopf wie `docs/superpowers/tp10-abschluss-paket1.md` Z. 1–18: Zweck, Spalten `Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status`, die fünf Status-Werte, „fertig = kein Status offen“, Lücken-Regel (für 10c und 10d).
  - Tabelle nach der Zuordnung (56 Zeilen). Quelle in der Form `offene-punkte.md:4164`, `querschnittanalyse-design.md:28`, `kollision-design.md:20`. Kurztext in eigenen Worten, höchstens 15 Wörter.
  - `## Handtest Paket 2`: Liste aus Spec Z. 208–219 als Kästchen (Quader mit Bohrung, Rohr, mehrere Körper, Umkehren, Farbe, Schraffur, Wandstärke messen, Speichern und Laden, ungültige Bezugsfläche, Torus-Schnitt, Kollision an Torus und Freiform, Liste „In Fusion nachsehen“). Je Punkt ein leerer Unterpunkt „Worauf achten:“; Task 12 füllt ihn.
- [ ] **Step 2: Vollständigkeit prüfen.**
  - `for n in $(seq 1 16); do rg -q "P2-$n\b" docs/superpowers/tp10-abschluss-paket2.md || echo "fehlt P2-$n"; done` gibt nichts aus.
  - Dasselbe für `Z-10c-1` … `Z-10c-8`.
  - `rg -c "^\| (offene-punkte|querschnitt|kollision)" docs/superpowers/tp10-abschluss-paket2.md` ergibt 56.
- [ ] **Step 3: Commit** `TP 10 Paket 2 Task 1: Bestandsliste`.

### Task 2: Fusion-Belege recherchieren

**Files:**
- Create: `docs/superpowers/tp10-abschluss-paket2-fusion.md`
- Modify: `docs/superpowers/tp10-abschluss-paket2.md` (Status der Punkte ohne Code, „In Fusion nachsehen“)

**Interfaces:**
- Produces: eine Tabelle mit den Spalten `ID | Frage | Ergebnis | Quelle | Aussage in eigenen Worten | Folge`.
  - Ergebnis ist genau `belegt: <Regel in einem Satz>` oder `nicht belegt`.
  - Die Tasks 7, 8, 9 und 11 lesen nur die Spalte Ergebnis ihrer ID.

| ID | Frage | Für |
|---|---|---|
| F1 | Zeigt die Querschnittanalyse den Pfeil (Abstand) und den Drehgriff (Winkel) gleichzeitig? | P2-3 (Task 7) |
| F2 | Werden Netzkörper (Mesh Bodies) in der Querschnittanalyse mit einer Schnittfläche gefüllt? | P2-5 (Task 8) |
| F3 | Hat das Ergebnisfenster von „Interferenz“ einen Weg zurück zur Auswahl, ohne den Befehl neu zu starten? | P2-13 (Task 11) |
| F4 | Prüft „Interferenz“ Netzkörper? | P2-15 (Task 11) |
| F5 | Prüft „Interferenz“ ausgeblendete Körper? | P2-15 (Task 11) |
| F6 | Um welche Achse dreht der Winkel der Querschnittanalyse? | Z-10c-1 |
| F7 | Können mehrere Querschnittanalysen gleichzeitig sichtbar sein? | Z-10c-2, P2-6 (Task 9) |
| F8 | Steht eine Querschnittanalyse in der Zeitleiste? | Z-10c-3 |
| F9 | Was zeigt die Analyse, wenn die Ebene genau auf einer Modellfläche liegt? | Z-10c-4 |
| F10 | Welche Objekte schneidet die Querschnittanalyse (Körper, Netzkörper, Skizzen, Konstruktionsgeometrie)? | Z-10c-5 |
| F11 | Unter welchem Winkel steht die Schraffur? | Z-10c-6 |
| F12 | Wirkt eine sichtbare Querschnittanalyse auch in anderen Befehlen (Auswahl, Vorschau)? | Z-10c-7 |

- [ ] **Step 1: Lesen.**
  - Zählt als Beleg: die Autodesk-Hilfe zu Fusion (help.autodesk.com: „Section Analysis“, „Interference“), die Fusion-API-Doku (etwa `SectionAnalysis`, `SectionAnalysisInput`, `InterferenceInput`, `InterferenceResult`) und Artikel im Autodesk Knowledge Network.
  - Zählt nicht als Beleg: Foren, Videos, Blogs.
  - Werkzeug: WebSearch/WebFetch, ohne Anmeldung.
- [ ] **Step 2: Datei schreiben.** Je ID eine Zeile mit Link. Höchstens ein Zitat unter 15 Wörtern je Zeile, sonst eigene Worte. Nichts abschreiben, keine Bilder.
- [ ] **Step 3: Folgen ohne Code eintragen** (F6, F8–F12):
  - „belegt“ und gleich wie heute → Status „erledigt (bestätigt)“;
  - „nicht belegt“ → „bleibt eigene Festlegung“ und eine Zeile in „In Fusion nachsehen“;
  - „belegt“, aber anders als heute → Status bleibt „offen“, Controller fragen.
  - F7 trägt zusätzlich den Status von Z-10c-2 nach derselben Regel ein (P2-6 baut Task 9 unabhängig davon).
  - Für F1–F5 steht nur das Ergebnis in der Datei; ihre Tasks setzen den Status.
- [ ] **Step 4: Prüfen.** `rg -c "\| (belegt: |nicht belegt)" docs/superpowers/tp10-abschluss-paket2-fusion.md` ergibt 12. `rg -n "Autodesk" crates` findet keine neue Fundstelle.
- [ ] **Step 5: Commit** `TP 10 Paket 2 Task 2: Fusion-Belege`.

### Task 3: Kern: Torus in allgemeiner Lage, Teilergebnis, Abbruch (P2-1, P2-2 Kern, P2-8 Kern)

**Files:**
- Modify:
  - `crates/planora-kernel/src/boolean/section.rs`: `section_by_plane` Z. 151–260 (Schleife wird `section_by_plane_partial`), Tests `oblique_cone_gives_an_ellipse_and_a_general_torus_is_refused` Z. 1050, `torus_solid` Z. 1229;
  - `crates/planora-kernel/src/boolean/imprint.rs:623` (`rim_points` wird `pub(crate)`);
  - `crates/planora-kernel/src/boolean/mod.rs:40` und `crates/planora-kernel/src/lib.rs:22-25` (Exporte);
  - `crates/planora-kernel/tests/section_cone.rs:661` (`torus_still_refused`).
- Test: `#[cfg(test)]` in `section.rs`.

**Interfaces:**
- Produces:

```rust
// planora_kernel::boolean::section (exportiert wie section_by_plane)
/// Ebenenschnitt mit Teilfehlern: `pieces` aus allen Flächen, die sich schneiden ließen;
/// `failed` je Fläche, die der Kern nicht schneiden kann (Freiform), mit ihrem Fehler.
#[derive(Clone, Debug, Default)]
pub struct SectionPartial { pub pieces: Vec<SectionPiece>, pub failed: Vec<SectionError> }

/// Wie `section_by_plane`, bricht aber bei einer Fläche nicht ab. `cancel`: an der Prüfstelle je
/// Fläche (und in den Freiform-Wegen über `budget::Scope`) gelesen; `None` = abgebrochen.
pub fn section_by_plane_partial(
    solid: &Solid, plane: &Frame, faces: Option<&[Id<Face>]>, tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Option<SectionPartial>;
```

- `section_by_plane` behält Signatur und Verhalten: ruft `section_by_plane_partial(.., None)` und gibt bei nicht leerem `failed` den ersten Fehler zurück.
- `SectionError` bekommt keine neue Variante.

- [ ] **Step 1: Tests in `section.rs`.** Neuer Helfer `full_torus(major: f64, minor: f64) -> Solid`: Vollring als B-rep von Hand, Aufbau wie `torus_solid` in `crates/planora-drawing/tests/common/model.rs:122` (Revolve kann keinen ganzen Torus). Mit R = 10, r = 2, Achse z, Mitte im Ursprung:
  - `plane_through_axis_gives_two_circles_of_minor_radius`: Ebene durch den Ursprung, Normale y. Jeder Abtastpunkt (17 je Stück) liegt auf einem der Kreise um (±10, 0, 0) mit Radius 2: `(p.distance(c) - 2.0).abs() < 1e-9` und `p.y.abs() < 1e-9`. Summe der Stücklängen `8π ± 1e-6`.
  - `plane_normal_to_axis_gives_concentric_circles`: Ebene z = 1. Jeder Abtastpunkt hat `z = 1 ± 1e-9` und `hypot(x, y)` gleich `10 + √3` oder `10 − √3` (± 1e-9). Summe der Längen `40π ± 1e-6`. Dasselbe für z = 0 mit Radien 12 und 8.
  - `oblique_plane_goes_through_the_freeform_path`: Ebene durch (0, 0, 0.5), Normale `(0, sin 20°, cos 20°)`. `section_by_plane` gibt `Ok`, nicht leer. Für jeden Abtastpunkt `p`: Abstand zur Ebene `< 2e-5` und Torus-Rest `|(hypot(x, y) − 10)² + z² − 4| < 1e-4` (entspricht Abstand < 2e-5 = `NURBS_NODE_TOL`). `planora_measure` ist hier nicht verfügbar: Die Stücke ketten sich zu geschlossenen Schleifen (Anfang des nächsten = Ende des vorigen, ± 2e-5).
  - `tangent_planes_on_torus_give_no_zero_length_pieces` (Review Focus 2): Ebene z = 2 (Berührkreis oben) → keine Stücke; Ebene x = 12 (Berührpunkt außen, Normale x) → keine Stücke; schräge Ebene durch den Berührpunkt (12, 0, 0) mit Normale `normalize(1, 0, 0.3)` → `assert_no_duplicates` und jedes Stück länger als `1e-6`.
  - `partial_lists_the_nurbs_face_and_keeps_the_rest`: Körper wie in `nurbs_face_away_from_plane_is_skipped` (Z. 1178), Ebene durch die Freiformfläche. `section_by_plane_partial(.., None)` gibt `Some`; `failed == [SectionError::Freeform(<NURBS-Fläche>)]`; `pieces` nicht leer und keines gehört zur NURBS-Fläche. `section_by_plane` gibt für denselben Fall weiter `Err(SectionError::Freeform(..))`.
  - `cancelled_partial_returns_none`: `AtomicBool::new(true)` → `None`. Und mit `cancel_at_check_for_tests(2)` auf einem Quader → `None`.
  - Umbau `oblique_cone_gives_an_ellipse_and_a_general_torus_is_refused` → `oblique_cone_gives_an_ellipse_and_a_general_torus_is_cut`: Der Torus-Teil erwartet `Ok`, nicht leer.
- [ ] **Step 2: Umbau `torus_still_refused`** in `section_cone.rs` → `general_torus_is_cut`: `Ok`, nicht leer, jedes Stück liegt in der Ebene (`< 2e-5`).
- [ ] **Step 3:** Tests rot: `cargo nextest run -p planora-kernel --lib -E 'test(/section::tests/)'` (die analytischen Torus-Tests dürfen schon grün sein; der schräge, der Teilfehler- und der Abbruchtest sind rot).
- [ ] **Step 4: `section_by_plane_partial` bauen.**
  - Schleife aus `section_by_plane` übernehmen; Prüfstelle `budget::check()` je Fläche unter `let _scope = Scope::start(None, cancel)`; `Err(BooleanError::Cancelled)` → `None`.
  - NURBS-Fläche, deren Hüllquader die Ebene trifft: `failed.push(SectionError::Freeform(id))`, weiter mit der nächsten Fläche.
  - `SurfaceIntersection::Unsupported` (Torus allgemein und alle übrigen Lagen ohne exakten Weg): zuerst `general::intersect_general(&cut, &[], &geom.surface, &imprint::rim_points(&geom), tol)`. Liefert das `Some(m)`, weiter mit `m` und `ptol = pipeline_tol(tol, true)`. `None` oder `UnsupportedBecause` → `failed.push(Unsupported {..})` bzw. `Freeform(id)`.
- [ ] **Step 5:** Tests grün; dazu `cargo nextest run -p planora-kernel -E 'test(/^section_cone::/)'` und `cargo nextest run -p planora-feature -E 'test(/^(projection|section_analysis|weak_refs)::/)'` ohne geänderte Erwartungen. Wird dort ein Torus jetzt geschnitten statt gemeldet, die Erwartung nur dort anpassen und im Commit nennen.
- [ ] **Step 6:** Standardprüfung für planora-kernel, planora-feature.
- [ ] **Step 7: Bestandsliste** (P2-1 Kern, P2-2 Kern, P2-8 Kern: Status bleibt „offen“ bis Task 5). **Commit** `TP 10 Paket 2 Task 3: Torus-Schnitt, Teilergebnis, Abbruch im Kern`.

### Task 4: Messen-Crate: Teilkontur, Ringe einmal, Torus-Test mit Bohrung (P2-2, P2-10 Teil, P2-12)

**Files:**
- Modify: `crates/planora-measure/src/section.rs` (`chain` Z. 56, `section_contour` Z. 148, `edge_paths` Z. 230, `SectionRegion::contains` Z. 246), `crates/planora-measure/src/lib.rs:22` (Exporte, Testzähler).
- Test: `crates/planora-measure/tests/section.rs` (u. a. `torus_plane_is_unsupported_not_wrong` Z. 183).

**Interfaces:**
- Consumes: `section_by_plane_partial`, `SectionPartial` (Task 3).
- Produces:

```rust
// planora_measure (section.rs)
pub enum ContourError { Section(SectionError), NotClosed, /* neu */ Cancelled }

/// Kontur trotz fehlender Flächen: geschlossene Schleifen werden Regionen, offene Ketten nur
/// Kanten (`contour.edges` enthält beide). `missing` = Fehler der Flächen ohne Beitrag.
#[derive(Clone, Debug)]
pub struct PartialContour { pub contour: SectionContour, pub missing: Vec<SectionError> }

pub fn section_contour_partial(
    solid: &Solid, plane: &Frame, tol: &Tolerance, cancel: Option<&AtomicBool>,
) -> Result<PartialContour, ContourError>;

impl SectionRegion {
    /// Linienzüge aller Schleifen in Ebenenkoordinaten (dieselbe Sehne wie `contains`).
    pub fn rings(&self, frame: &Frame, tol: &Tolerance) -> Vec<Vec<DVec2>>;
}
/// Gerade-ungerade über vorab gerechnete Ringe (wie `SectionRegion::contains`).
pub fn rings_contain(rings: &[Vec<DVec2>], frame: &Frame, p: DVec3) -> bool;
/// Zahl der Aufrufe von `edge_paths` und `rings` im laufenden Thread (nur Tests).
#[doc(hidden)] pub fn section_polylines_for_tests() -> usize;
```

- `section_contour` bleibt: ruft `section_contour_partial(.., None)`; nicht leeres `missing` → `Err(ContourError::Section(missing[0].clone()))`.
- Ohne fehlende Flächen ist `section_contour_partial` so streng wie heute (offene Kette → `NotClosed`). Mit fehlenden Flächen gibt es kein `NotClosed` wegen offener oder mehrdeutiger Ketten: Was sich nicht eindeutig schließt, bleibt als Kante ohne Region.
- `SectionRegion::contains` ruft `rings` und `rings_contain` (gleiches Ergebnis).

- [ ] **Step 1: Tests in `tests/section.rs`.**
  - `partial_contour_keeps_open_edges`: Profil 20×20 in xy, rechte Seite eine NURBS-Kurve von (20, 0) nach (20, 20) über (25, 5) und (25, 15) (`Segment::Nurbs`), extrudiert 10. Ebene y = 10. `missing.len() == 1` (`SectionError::Freeform`), `contour.edges.len() == 3`, `contour.regions.is_empty()`. `section_contour` gibt für denselben Fall `Err(ContourError::Section(SectionError::Freeform(_)))`.
  - `partial_without_missing_faces_is_strict`: Quader, Ebene z = 5 → `missing` leer, eine Region mit vier Kanten, Fläche 800 über `profile_area` (Werte wie `box_gives_one_region_with_four_edges`).
  - `cancelled_contour_is_reported`: `AtomicBool::new(true)` → `Err(ContourError::Cancelled)`.
  - `rings_contain_matches_contains`: Rohr R 10/8 bei z = 10; für 50 Punkte auf einem Gitter ist `rings_contain(&region.rings(..), ..) == region.contains(..)`.
  - P2-12: `torus_plane_is_unsupported_not_wrong` ersetzen durch `filleted_bore_oblique_plane_gives_closed_contour`.
    - Körper: Quader von (−20, −20, 0) bis (20, 20, 20), Bohrung r = 8 mit Achse z durch den Ursprung (Differenz mit Zylinder), obere Bohrungskante verrundet mit r = 2 über `planora_kernel::blend::blend` (Aufbau des `BlendRequest` wie `filleted_box` in `crates/planora-kernel/tests/min_radius.rs:58`). `assert!` der Körper hat eine `Surface::Torus`-Fläche.
    - Ebene durch (9, 0, 19) (liegt in der Rundung), Normale `normalize(0.3, 0.1, 1)`.
    - `section_contour` gibt `Ok`; `regions` nicht leer; mindestens eine Kante ist `Curve::Nurbs` (Torusstück über den Freiformweg); jeder Kantenendpunkt hat Abstand `< 2e-5` zur Ebene.
- [ ] **Step 2:** Tests rot: `cargo nextest run -p planora-measure -E 'test(/^section::/)'`.
- [ ] **Step 3: Bauen.** `chain` bekommt den Schalter `lenient: bool` und gibt `(geschlossen, offen)` zurück; nur `lenient == false` kennt `NotClosed`. Zähler als `thread_local!` `Cell<usize>`.
- [ ] **Step 4:** Tests grün. Standardprüfung für planora-measure.
- [ ] **Step 5: Bestandsliste** (P2-12 erledigt; P2-2 und P2-10 bleiben bis Task 5 „offen“). **Commit** `TP 10 Paket 2 Task 4: Teilkontur, Ringe, Torus-Test mit Bohrung`.

### Task 5: Konturrechnung: ein Auftrag, begrenzter Pool, Abbruch, Teilkontur, Linienzüge im Cache (P2-8, P2-2, P2-10)

**Files:**
- Modify:
  - `crates/planora-exchange/src/progress.rs` (Zugriff auf das Abbruchflag);
  - `crates/planora-app/src/section_cache.rs` (`BodyContour` Z. 33, `Running`/`Done` Z. 70–81, `compute` Z. 155, `start` Z. 215, `poll` Z. 257, `hint` Z. 332);
  - `crates/planora-app/src/measure_target.rs` (`section_contour_of` Z. 472, `section_edge_under` Z. 482, `section_region_under` Z. 530, `SECTION_PICK_CHORD` Z. 560 fällt weg);
  - `crates/planora-i18n/languages/de.ftl`, `en.ftl` (neben `section-contour-unavailable`).
- Test: `crates/planora-app/tests/section_cache.rs`, `crates/planora-app/tests/section_measure.rs`.

**Interfaces:**
- Consumes: `section_contour_partial`, `PartialContour`, `ContourError::Cancelled`, `SectionRegion::rings`, `rings_contain`, `section_polylines_for_tests` (Task 4).
- Produces:

```rust
// planora_exchange::Progress
pub fn flag(&self) -> &AtomicBool; // dasselbe Flag wie cancel/is_cancelled

// planora_app::section_cache
pub enum BodyContour {
    Exact(Arc<SectionContour>),
    /// Kontur ohne die Flächen, die der Kern nicht schneiden kann (Freiform).
    Partial { contour: Arc<SectionContour>, missing: usize },
    Failed,
}
impl BodyContour { pub fn contour(&self) -> Option<&Arc<SectionContour>>; }
/// Arbeiter je Auftrag: verfügbare Kerne − 1, mindestens 1, höchstens 4.
pub fn section_workers() -> usize;
// neues Feld in `SectionCache`: höchste Zahl gleichzeitig rechnender Körper (für Tests)
//     pub peak: Arc<AtomicU32>,
impl SectionCache {
    pub fn edge_paths(&self, body: usize) -> &[Vec<DVec3>];          // je Kante ein Linienzug
    pub fn region_rings(&self, body: usize) -> &[Vec<Vec<DVec2>>];   // je Region ihre Ringe
    pub fn missing_faces(&self) -> usize;
}
```

- Ein `Job` je Schlüssel (statt je Körper). Im Auftrag verteilt `std::thread::scope` mit `section_workers()` Arbeitern die Körper über eine gemeinsame Warteschlange; jeder Körper ruft `section_contour_partial(.., Some(progress.flag()))`. Fällt der `Job` (neuer Schlüssel, Ziehen, Cache verworfen), endet jeder Arbeiter an der nächsten Prüfstelle im Kern.
- `started` zählt weiter Körperrechnungen (beim Start `+= key.bodies.len()`), `computed` die fertigen; `delay` wartet je Körper wie heute.
- Linienzüge (`PATH_CHORD`) und Ringe rechnet der Arbeiter; `Done` hält sie je Körper. `contour_paths()` bleibt (alle Linienzüge, zum Zeichnen).
- `hint()`: läuft → `section-contour-pending`; sonst Zeilen für `section-contour-unavailable` (n Körper `Failed`) und neu `section-contour-partial` (n = Summe `missing`), mit `\n` verbunden.
  - de: `section-contour-partial = Genaue Kontur für { $n -> [one] eine Fläche *[other] { $n } Flächen } nicht verfügbar`
  - en: `section-contour-partial = Exact contour not available for { $n -> [one] one face *[other] { $n } faces }`
- `measure_target.rs`: Kanten über `state.section_cache.edge_paths(body)`, Regionen über `rings_contain(&rings, &c.frame, p)`; `Exact` und `Partial` sind wählbar, `Failed` nicht.

- [ ] **Step 1: Tests in `section_cache.rs`.**
  - `contour_work_runs_on_a_bounded_pool`: 12 Quader 10×10×10 nebeneinander (Abstand 2), alle geschnitten, `delay = 30 ms`. Nach `settle()`: `computed == 12`, `1 <= peak <= section_workers() as u32`, `section_workers()` liegt in `1..=4`.
  - `rapid_key_changes_never_show_stale_contours_or_exceed_pool` (Review Focus 1): dieselben 12 Quader, `delay = 20 ms`; zehnmal `update` mit wechselndem Abstand im Abstand von 0 ms, dazwischen `poll`. Danach `settle()`: `result().frame` gleich dem letzten gewünschten Frame, `peak <= section_workers()`, `computed < 12 * 10` (alte Aufträge wurden abgebrochen).
  - `partial_body_keeps_other_faces_and_names_missing` ersetzt `failed_body_does_not_hide_others` (Z. 203; dessen Torus-Körper wird jetzt geschnitten): Quader plus Körper aus `partial_contour_keeps_open_edges` (Task 4), Ebene y = 10. Quader → `Exact` mit einer Region; der andere → `Partial { missing: 1, .. }` mit drei Kanten; `hint() == Some(tr!("section-contour-partial", n = 1))`. Dazu der Torus-Körper des alten Tests → `Exact`.
  - Der Abbruch im Kern ist in Task 3 und 4 geprüft; hier prüft ihn der Rapid-Test über `computed`.
- [ ] **Step 2: Tests in `section_measure.rs`.**
  - `measure_hover_does_not_rediscretize_the_section`: Rohr bei z = 10, `settle()`. `let c0 = section_polylines_for_tests();` 20 Aufrufe `measure_pick` über einer Kante und über der Ringfläche; danach `section_polylines_for_tests() == c0`, und die Treffer sind weiter `SectionEdge` bzw. `SectionRegion`.
  - `no_pick_for_failed_body` (Z. 262): Der Freiform-Zylinder ist jetzt `Partial { missing: 1 }` ohne Kanten; Erwartung „kein Treffer“ bleibt, Name → `no_pick_for_partial_body_without_edges`.
- [ ] **Step 3:** Tests rot: `cargo nextest run -p planora-app -E 'test(/^(section_cache|section_measure)::/)'`.
- [ ] **Step 4:** `Progress::flag` bauen, danach `SectionCache` und `measure_target.rs` umbauen.
- [ ] **Step 5:** Tests grün, dazu `cargo nextest run -p planora-app -E 'test(/^(section_analysis_view|section_dialog|measure_target|measure_dialog)::/)'`.
- [ ] **Step 6:** Standardprüfung für planora-exchange, planora-i18n, planora-app.
- [ ] **Step 7: Bestandsliste** (P2-8, P2-2, P2-10, P2-1 erledigt). **Commit** `TP 10 Paket 2 Task 5: Konturrechnung im Pool, Teilkontur, Linienzüge im Cache`.

### Task 6: Fangpunkte an Schnittkanten, Körperecken hinter dem Schnitt (P2-4, Z-10c-8)

**Files:**
- Modify:
  - `crates/planora-app/src/measure_target.rs`: `SnapOn` Z. 62–79, `snap_candidates` Z. 796, `snap_points` Z. 845;
  - `crates/planora-app/src/state.rs`: `body_vertices` Z. 5307.
- Test: `crates/planora-app/tests/section_measure.rs`, `crates/planora-app/tests/sketch_draw_3d.rs`.

**Interfaces:**
- Consumes: `section_contour_of(state, body) -> Option<&Arc<SectionContour>>` (Task 5: auch für `Partial`).
- Produces: `SnapOn::SectionEdge { body: usize, edge: usize }`; `SnapOn::target` gibt `MeasureTarget::SectionEdge { body, edge }`.
  - `snap_points` für `MeasureTarget::SectionEdge`: Kurve `contour.edges[edge]` wie im Zweig `SketchCurve`. Offenes Stück: zwei `End`, ein `Mid`; dazu `Center` über `center_of`.

- [ ] **Step 1: Tests in `section_measure.rs`.**
  - `section_edges_offer_end_mid_and_center_snaps`:
    - Rohr bei z = 10: Für jede Kreiskante enthält `snap_points` genau einen `Center` bei (0, 0, 10) ± 1e-9 und keinen `End`.
    - Quader 40×20×10 (`create_box`) bei z = 5: Für jede Kante zwei `End` an Ecken von `bodies[0].bounds` mit z = 5 und ein `Mid` in ihrer Mitte (± 1e-9).
  - `ctrl_click_on_section_edge_snaps_to_its_center`: Messen mit Strg, Klick auf eine Kreiskante des Rohrs → Auswahl `MeasureTarget::Point { snap: Some(SnapKind::Center), .. }` bei (0, 0, 10).
  - `section_snap_dropped_when_plane_changes` (Review Focus 3): Quader bei z = 5, im Messen der `End`-Fangpunkt einer Kante gewählt, dann Abstand auf 6. Die Auswahl ist danach leer, wie bei `target_dropped_when_plane_changes` (Z. 393); sie zeigt nie einen Punkt einer anderen Kante.
- [ ] **Step 2: Test in `sketch_draw_3d.rs`.** `body_vertices_skip_the_hidden_side_of_section`: Würfel 10, sichtbarer Querschnitt bei z = 5, der z > 5 ausblendet; 3D-Skizze starten. `session.body_vertices` hat 4 Einträge, alle mit Welt-z = 0. Ohne Querschnitt sind es 8.
- [ ] **Step 3:** Tests rot: `cargo nextest run -p planora-app -E 'test(/^(section_measure|sketch_draw_3d)::/)'`.
- [ ] **Step 4:** Bauen. In `body_vertices`: `let cuts = self.active_cuts();` und Ecken mit `cuts.cuts(vx.point)` auslassen (wirkt auch für Slice).
- [ ] **Step 5:** Tests grün. Standardprüfung für planora-app.
- [ ] **Step 6: Bestandsliste** (P2-4, Z-10c-8). **Commit** `TP 10 Paket 2 Task 6: Fangpunkte an Schnittkanten`.

### Task 7: Beide Griffe im Fenster (P2-3, nach F1)

**Files:**
- Modify:
  - `crates/planora-app/src/plane_dialog.rs:211` (`PlanePick`), Z. 869 (Literal);
  - `crates/planora-app/src/insert/pick.rs:177` (Literal);
  - `crates/planora-app/src/plane_grip.rs` (`input` Z. 229, `paint` Z. 281, `grip_point` Z. 330);
  - `crates/planora-app/src/section_analysis.rs` (`sync` Z. 435, `grip_shape` Z. 666, Doc von `SectionField` Z. 245).
- Test: `crates/planora-app/tests/section_dialog.rs`.

**Interfaces:**
- Produces:
  - `PlanePick` bekommt `pub second: Option<PlaneGrip>`. Alle anderen Literale setzen `second: None`.
  - `section_analysis.rs`: `fn grip_shapes(state: &AppState, def: &SectionDef) -> Option<(GripShape, GripShape)>` (Abstand, Winkel) ersetzt `grip_shape`.
  - `plane_grip::input`: Zieht einer, gilt nur er. Sonst ist `hot` nur der Griff, der dem Zeiger am nächsten ist (bei Gleichstand `grip`). `paint` zeichnet beide.

- [ ] **Step 1: F1 lesen.**
  - `belegt: …` beide gleichzeitig → Steps 2–6.
  - `nicht belegt` → kein Code. Status „bleibt eigene Festlegung“, Zeile in „In Fusion nachsehen“, weiter mit Step 7.
  - `belegt: …` nur einer → Status „erledigt (bestätigt)“, weiter mit Step 7.
- [ ] **Step 2: Tests in `section_dialog.rs`.**
  - `only_the_grip_of_the_active_field_is_shown` (Z. 718) → `both_grips_are_shown`: Nach dem Öffnen ist `plane_pick.grip` ein `GripShape::Distance` und `plane_pick.second` ein `GripShape::Angle`, unabhängig vom aktiven Feld.
  - `dragging_the_angle_grip_changes_only_the_angle`: Zug am Drehgriff um 30° → Winkelfeld 30, Abstandsfeld unverändert; Zug am Pfeil um 5 mm → Abstand 5, Winkel unverändert.
  - `esc_goes_to_grip_first` (Z. 742) bleibt grün, auch wenn der zweite Griff gezogen wird.
- [ ] **Step 3:** Tests rot: `cargo nextest run -p planora-app -E 'test(/^section_dialog::/)'`.
- [ ] **Step 4:** Bauen. In `sync` den gezogenen Wert aus beiden Griffen holen; das Ziel-Feld folgt der Art der Form (`Distance` → Abstand, `Angle` → Winkel).
- [ ] **Step 5:** Tests grün.
- [ ] **Step 6:** Standardprüfung für planora-app (deckt die Ebenen-Fenster und das Einfügen mit `PlanePick` ab).
- [ ] **Step 7: Bestandsliste** (P2-3). **Commit** `TP 10 Paket 2 Task 7: Griffe im Querschnitt-Fenster`.

### Task 8: Netzkörper füllen, Stencil-Test auf der Grafikkarte (P2-5 nach F2, P2-9)

**Files:**
- Modify: `crates/planora-app/src/state.rs:3276-3277` (`style.no_cap`), `crates/planora-app/src/section_analysis.rs:219` (Doc), `crates/planora-render/src/cap.rs:25-26` (Doc von `BodyRange::cap`).
- Create: `crates/planora-render/tests/section_cap_gpu.rs`
- Test: `crates/planora-app/tests/section_analysis_view.rs` (`mesh_bodies_are_hidden_not_filled` Z. 464).

**Interfaces:**
- Consumes: `planora_render::gpu::{GpuScene, ViewportCallback, DEPTH_FORMAT}`, `egui_wgpu::CallbackTrait`, `analysis_common::{gpu, gpu_lock}`.
- Produces (nur bei gebauter Füllung): `fn mesh_cap_allowed(b: &Body) -> bool` in `state.rs` = `!b.preview && b.mesh_report.as_ref().is_some_and(|r| r.closed)`; `style.no_cap = b.kind == BodyKind::Mesh && !mesh_cap_allowed(b)`.

- [ ] **Step 1: F2 lesen.**
  - `belegt: …` Netzkörper werden nicht gefüllt → Füllung bleibt aus, Status P2-5 „erledigt (bestätigt)“; nur Steps 3, 5, 7–9.
  - `belegt: …` gefüllt, oder `nicht belegt` → Spec-Standard „werden gefüllt“: alle Steps. Bei `nicht belegt` zusätzlich eine Zeile in „In Fusion nachsehen“.
  - Offene Netze (`closed == false`) und Netzkörper mit gekürzter Anzeige (`preview`) werden nie gefüllt (offene Netze füllten falsch, Spec 10c Z. 177).
- [ ] **Step 2: App-Test.** `mesh_bodies_are_hidden_not_filled` → `closed_mesh_bodies_are_filled_open_ones_not`: der geschlossene Würfel aus dem alten Test → `cap == true`; derselbe Würfel ohne die zwei letzten Dreiecke → `cap == false`.
- [ ] **Step 3: GPU-Test `section_cap_gpu.rs`** (nach dem Muster von `draft_gpu.rs`: `mod analysis_common;`, `let Some((_, device, queue)) = gpu() else { return };`, `let _g = gpu_lock();`). Hilfsfunktion im Test:

```rust
/// Zeichnet die Szene mit `GpuScene` in ein Rgba8Unorm-Ziel 64×64 mit Tiefe/Stencil
/// `DEPTH_FORMAT` (Stencil auf 0 geleert, Hintergrund schwarz) und liest die Pixel zurück.
fn render(device: &wgpu::Device, queue: &wgpu::Queue, cb: &ViewportCallback) -> Vec<[u8; 4]>;
```

  - Aufbau: `egui_wgpu::CallbackResources::default()`, darin `GpuScene::new(&device, Rgba8Unorm, false)`; `cb.prepare(..)`, dann ein Render-Durchgang und `cb.paint(info, &mut pass.forget_lifetime(), &resources)`. Kamera: `OrbitCamera` mit `look_along(Vec3::Z, Vec3::Y)`, `set_viewport(64.0, 64.0)` und `frame_bounds` über die Hüllquader aller Körper. Körperfarbe blau `[0.1, 0.1, 0.9, 1.0]`, Schnittfarbe `SectionFill::Custom([0.9, 0.1, 0.1])`, ohne Schraffur. „Rot“ heißt `r >= 150 && g <= 80 && b <= 80`.
  - `box_cut_shows_cap_color_inside_and_background_outside`: Quader 2×3×4, `section_plane((0, 0, 2), Z)`. Bildmitte rot; Pixel (1, 1) schwarz.
  - `hollow_body_leaves_the_hole_unfilled`: Quader 10×10×4 minus Quader 4×4×10 (`planora_kernel::boolean::boolean`, `BoolOp::Difference`), Schnitt z = 2. Bildmitte nicht rot; ein Pixel in der Wand (Welt x = 3.5, y = 0) rot.
  - `two_bodies_get_independent_stencil_passes`: zwei Quader 2×2×4 mit 2 mm Abstand. Beide Mitten rot, die Lücke dazwischen nicht rot (Stencil wird je Körper zurückgesetzt).
  - `no_cap_body_shows_no_fill`: Quader wie oben mit `BodyStyle { no_cap: true, .. }` → Bildmitte nicht rot.
  - `hatch_darkens_some_cap_pixels`: wie der erste Test mit `hatch: true`. Auf der Bildzeile 32 sind innerhalb des Quaders einige Pixel rot und einige um `HATCH_DARKEN` dunkler (`r` zwischen 0,6 und 0,8 des hellen Werts); beide Mengen sind nicht leer.
- [ ] **Step 4:** `python tools/bundle-tests.py`. Tests: `cargo nextest run -p planora-render -E 'test(/^section_cap_gpu::/)'` grün (der Stencil-Weg besteht schon), `cargo nextest run -p planora-app -E 'test(=section_analysis_view::closed_mesh_bodies_are_filled_open_ones_not)'` rot.
- [ ] **Step 5:** Mutationsprobe: in `cap_fill_depth_stencil` (`gpu.rs:360`) den Vergleich auf `Always` stellen → `hollow_body_leaves_the_hole_unfilled` wird rot; zurückstellen.
- [ ] **Step 6:** `mesh_cap_allowed` bauen; Docs in `state.rs`, `section_analysis.rs:219`, `cap.rs:25` anpassen.
- [ ] **Step 7:** Tests grün. Standardprüfung für planora-render, planora-app.
- [ ] **Step 8:** Ohne Grafikkarte prüfen: `PLANORA_NO_GPU=1 cargo nextest run -p planora-render -E 'test(/^section_cap_gpu::/)'` → grün (übersprungen).
- [ ] **Step 9: Bestandsliste** (P2-5, P2-9). **Commit** `TP 10 Paket 2 Task 8: Netzkörper füllen, Stencil-Test auf der Grafikkarte`.

### Task 9: Laden behält die Sichtbarkeit aller Querschnitte (P2-6)

**Files:**
- Modify: `crates/planora-project/src/convert.rs:4277-4284` (Schleife fällt weg).
- Test: `crates/planora-project/tests/format_29.rs:310`, `crates/planora-app/tests/section_analysis_view.rs`.

**Interfaces:**
- Consumes: F7 nur für die Doku (Task 12). Die Regel der App bleibt: `AppState::active_section` nimmt den ersten sichtbaren Querschnitt in Listenordnung; `Document::set_analysis_visible(id, true)` blendet die übrigen Querschnitte aus (`analyses.rs:1162`).

- [ ] **Step 1: Tests.**
  - `format_29.rs`: `only_the_first_visible_section_stays_visible_on_load` → `every_section_keeps_its_stored_visibility_on_load`: drei Querschnitte, gespeichert sichtbar, sichtbar, ausgeblendet → geladen `[true, true, false]`. Dazu: geladen und wieder geschrieben ergibt dieselben Bytes wie die Eingabe (Muster der Rundreise-Tests in derselben Datei).
  - `section_analysis_view.rs`: `two_visible_after_load_cut_with_first_and_showing_another_hides_rest` (Review Focus 5): JSON mit drei Querschnitten (sichtbar, sichtbar, aus) wie im `format_29.rs`-Test über `planora_project::convert::decode_version` laden und per `Document::from_snapshot` in den `AppState` setzen. `active_section().id == Some(<erster>)`. Dann `set_analysis_visible(<dritter>, true)` → nur der dritte ist sichtbar und schneidet; ein Rückgängig stellt `[true, true, false]` wieder her.
- [ ] **Step 2:** Tests rot: `cargo nextest run -p planora-project -E 'test(/^format_29::/)'`, `cargo nextest run -p planora-app -E 'test(/^section_analysis_view::/)'`.
- [ ] **Step 3:** Schleife in `convert.rs` entfernen; Kommentar: Die gespeicherte Sichtbarkeit bleibt, die Ansicht schneidet mit dem ersten sichtbaren.
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-app -E 'test(/^section_browser::/)'`. Standardprüfung für planora-project, planora-app.
- [ ] **Step 5: Bestandsliste** (P2-6). **Commit** `TP 10 Paket 2 Task 9: Sichtbarkeit beim Laden`.

### Task 10: Berührungen an Torus- und Freiformflächen (P2-14)

**Files:**
- Modify:
  - `crates/planora-kernel/src/boolean/surfsurf.rs` (`intersect_surfaces` Z. 64, neues Paar Torus/Torus);
  - `crates/planora-kernel/src/boolean/contact.rs` (`is_supported` Z. 65, Schleife in `contacts` Z. 101–178).
- Test: `crates/planora-kernel/tests/contact.rs` (u. a. `torus_pair_is_reported_unsupported` Z. 145), `crates/planora-app/tests/interference_job.rs`.

**Interfaces:**
- Produces:

```rust
// surfsurf.rs
/// Zwei Tori: deckungsgleich (gleiche Mitte, Achse parallel oder gegenläufig, gleiche Radien,
/// je innerhalb `tol`) → `Coincident`; sonst `Unsupported` wie bisher.
fn torus_torus(fa: &Frame, ra: f64, rra: f64, fb: &Frame, rb: f64, rrb: f64, tol: &Tolerance)
    -> SurfaceIntersection;
```

- `contacts`: Jedes Flächenpaar mit `meeting == Coincident` läuft durch die Berührprüfung, auch Torus und Freiform. `unsupported_surfaces` wird nur noch gesetzt, wenn ein Paar Torus/Torus oder ein Paar mit Freiformfläche `Unsupported` oder `UnsupportedBecause` liefert.
- Liefert `intersect_nurbs` für zwei deckungsgleiche Freiformflächen nicht `Coincident`, dann vor dem Aufruf `fn same_nurbs(a: &NurbsSurface, b: &NurbsSurface, tol: &Tolerance) -> bool` (gleiche Grade und Knoten; Kontrollpunkte und Gewichte innerhalb `tol.linear`, auch mit umgekehrter u- oder v-Richtung) → `Coincident`.

- [ ] **Step 1: Tests in `tests/contact.rs`.**
  - `torus_pair_is_reported_unsupported` → `identical_rounded_discs_are_no_contact`: dieselben zwei deckungsgleichen Scheiben. Die Torusflächen sind jetzt `Coincident`, haben aber gleich gerichtete Normalen: `outlines` leer, `!unsupported_surfaces`.
  - `torus_in_matching_groove_touches`: Quader 40×40×10 (z 0…10) minus Ring R 10, r 2 mit Mitte (20, 20, 10) (Vollring wie Task 3); daneben derselbe Ring. `outlines` nicht leer, `!unsupported_surfaces`; die Umrisspunkte liegen auf z = 10 (± 1e-6), Abstand zur Achse 8 bzw. 12.
  - `matching_freeform_faces_touch`: Profil aus `partial_contour_keeps_open_edges` (Task 4) extrudiert 10 und sein Gegenstück: Profil (20, 0) → (40, 0) → (40, 20) → (20, 20), geschlossen mit derselben NURBS-Kurve rückwärts. `outlines` nicht leer, `!unsupported_surfaces`.
  - `different_tori_are_still_unsupported_where_they_meet`: zwei Ringe mit R 10 und R 11, r 2, gleiche Achse → `unsupported_surfaces` bleibt `true`, `outlines` leer.
- [ ] **Step 2: Test in `interference_job.rs`.** `ring_in_groove_is_contact_with_option_and_clear_without`: Körper wie `torus_in_matching_groove_touches`. `run(.., true)` → `PairOutcome::Contact`, `!contact_unsupported`; `run(.., false)` → `PairOutcome::Clear`.
- [ ] **Step 3:** Tests rot: `cargo nextest run -p planora-kernel -E 'test(/^contact::/)'`.
- [ ] **Step 4:** `torus_torus` und den Umbau von `contacts` bauen; `same_nurbs` nur, wenn `matching_freeform_faces_touch` ohne ihn rot bleibt.
- [ ] **Step 5:** Tests grün. Deckungsgleiche Tori gehen jetzt auch in die Booleschen Operationen als `Coincident`: `cargo nextest run -p planora-kernel` und `cargo nextest run -p planora-feature` ohne geänderte Erwartungen.
- [ ] **Step 6:** Standardprüfung für planora-kernel, planora-app.
- [ ] **Step 7: Bestandsliste** (P2-14). **Commit** `TP 10 Paket 2 Task 10: Berührungen an Torus- und Freiformflächen`.

### Task 11: Kollision: Schwelle, Ersatzvolumen, Zurück, Netzkörper und ausgeblendete Körper (P2-16, P2-13, P2-15)

**Files:**
- Modify:
  - `crates/planora-app/src/interference_job.rs` (`MIN_OVERLAP_VOLUME` Z. 20, `check_pair` Z. 130–184);
  - `crates/planora-app/src/interference.rs` (`checkable` Z. 414, `compute` Z. 437, `ResultsEvent::Back` Z. 580, Ergebnisfenster Z. 737–890, `volume_text` Z. 206);
  - `crates/planora-i18n/languages/de.ftl`, `en.ftl`.
- Create (nur bei F4 ≠ „belegt: nur B-Rep“): `crates/planora-app/src/interference_mesh.rs`
- Test: `crates/planora-app/tests/interference_job.rs`, `interference_results.rs`, `interference_dialog.rs`, `#[cfg(test)]` in `interference_job.rs`.

**Interfaces:**
- Produces:

```rust
// interference_job.rs
/// Dicke der Rauschschicht einer Berührung (mm): 10 × Tolerance::default().linear.
pub const OVERLAP_LAYER: f64 = 1e-5;
/// Kleinstes Überlappungsvolumen eines Paars: `MIN_OVERLAP_VOLUME`, mindestens aber
/// `OVERLAP_LAYER` × Fläche der zwei größten Kanten des Schnittquaders beider Hüllquader.
pub fn overlap_threshold(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> f64;
pub fn check_pair(a: &Solid, b: &Solid, include_contacts: bool, mass_tol: f64,
                  min_volume: f64, cancel: &AtomicBool) -> Option<PairCheck>;
/// Ersatzweg, wenn der Schnitt scheitert: V(A) − V(A∖B), sonst V(A) + V(B) − V(A∪B).
/// `None`: Kein Weg rechnet.
fn fallback_volume(vol_a: f64, vol_b: f64, difference: impl FnOnce() -> Option<f64>,
                   union: impl FnOnce() -> Option<f64>) -> Option<f64>;
```

- `check_pair`: Endet die Verschneidung mit einem Fehler, der heute `Failed` gibt (`outcome_for_error`, letzter Arm), dann `fallback_volume`. Die Volumina rechnet `planora_measure::mass_properties` (abbrechbar wie heute). `A∖B` mit `EmptyResult` zählt als Volumen 0.
  - Ergebnis ≥ `min_volume` → `Overlap { volume, mesh: Mesh::default() }`.
  - Ergebnis < `min_volume` → wie `EmptyResult`.
  - `None` → `Failed(Grund)` wie heute.
- `compute` in `interference.rs` übergibt `overlap_threshold(bounds[i], bounds[j])`.

- [ ] **Step 1: Unit-Tests in `interference_job.rs`.**
  - `overlap_threshold_grows_with_the_shared_box`:
    - Würfel 0…1000 und 1000…2000 (in x): Schnittquader 0×1000×1000 → `10.0`;
    - zwei Würfel 0…1 → `1e-5`;
    - getrennte Würfel → `1e-6`;
    - Würfel 0…1000 und Würfel 500…501 → `1e-5`.
  - `fallback_takes_difference_then_union`:
    - `fallback_volume(10.0, 8.0, || Some(4.0), || unreachable!()) == Some(6.0)`;
    - `fallback_volume(10.0, 8.0, || None, || Some(15.0)) == Some(3.0)`;
    - beide `None` → `None`.
  - `min_overlap_volume_equals_default_tolerance` bleibt.
- [ ] **Step 2: Tests in `tests/interference_job.rs`** (Helfer `run` bekommt `overlap_threshold` der beiden Hüllquader).
  - `pin_in_large_block_counts_and_large_touching_faces_do_not` (Review Focus 4): Block 1000×1000×100 und Stift r = 0,5, Länge 10, der 1 mm tief im Block steckt → `Overlap`, Volumen `π·0,25·1 ± 1e-6`. Zwei Blöcke 1000×1000×100 Fläche an Fläche → mit Option `Contact`, ohne Option `Clear`.
  - `large_blocks_overlapping_by_a_hundredth_count`: Überlappung 0,01 mm → `Overlap`, Volumen `1e4 ± 1e-2`.
- [ ] **Step 3:** Tests rot: `cargo nextest run -p planora-app --lib -E 'test(/interference_job/)'` und `cargo nextest run -p planora-app -E 'test(/^interference_job::/)'`.
- [ ] **Step 4:** `overlap_threshold`, `fallback_volume` und den neuen `check_pair` bauen; Aufrufer anpassen. `failed_pair_shows_not_computable_with_reason_tooltip` (`interference_results.rs:422`) bleibt grün: Er baut das Ergebnis direkt.
- [ ] **Step 5: F3 lesen (Knopf „Zurück“).**
  - `belegt: …` kein Weg zurück → Knopf, `ResultsEvent::Back` und Schlüssel `interference-back` entfallen. Die Tests `back_returns_to_input_with_same_bodies` und `stale_results_still_offer_back` werden zu `results_window_has_no_back_button` (`scan` findet den Text `tr("interference-back")` nicht mehr) und `stale_results_offer_recompute_and_close`. Status „erledigt (wie Fusion)“.
  - `belegt: …` mit Weg zurück → bleibt, Status „erledigt (bestätigt)“.
  - `nicht belegt` → bleibt, Status „bleibt eigene Festlegung“ und eine Zeile in „In Fusion nachsehen“.
- [ ] **Step 6: F5 lesen (ausgeblendete Körper).**
  - `belegt: …` nur sichtbare → bleibt, Status „erledigt (bestätigt)“, Doku in Task 12.
  - Sonst (`nicht belegt` oder „prüft auch ausgeblendete“): `checkable` gibt ausgeblendete Körper in `ok`; `hidden` und der Hinweis `interference-hidden-note` entfallen. Test `hidden_bodies_are_checked` (`interference_dialog.rs`): zwei überlappende Quader, einer ausgeblendet → ein Ergebnis mit Volumen.
- [ ] **Step 7: F4 lesen (Netzkörper).**
  - `belegt: …` nur B-Rep-Körper → bleibt, Status „erledigt (bestätigt)“.
  - Sonst: Netzkörper werden mitgeprüft, ohne Volumen. `interference_mesh.rs`:

```rust
/// Durchdringen sich zwei Netze? Dreieckspaare aus der Hüllquader-Vorauswahl, Schnitttest nach
/// Möller (1997). Ohne Schnitt zählt Enthaltensein: ein Eckpunkt des einen Netzes im anderen
/// (Strahl entlang +x, gerade-ungerade; nur für geschlossene Netze).
pub fn mesh_pair_overlaps(a: &Mesh, b: &Mesh) -> bool;
```

    - Neue Variante `PairOutcome::MeshOverlap`. Volumen-Spalte zeigt `interference-mesh-overlap` (de „Überschneidung (Netz)“, en „Overlap (mesh)“), Tooltip `interference-mesh-no-volume` (de „Für Netzkörper lässt sich kein Volumen berechnen“, en „No volume can be computed for mesh bodies“). Sortiert nach den Volumenzeilen, vor `Failed`.
    - B-Rep gegen Netz nimmt das Anzeigenetz des B-Rep-Körpers (`state.bodies[i].mesh`).
    - Tests in `interference_mesh.rs`: zwei überlappende Würfelnetze → `true`; getrennt → `false`; kleiner Würfel im großen → `true`. In `interference_dialog.rs`: `mesh_body_overlap_is_listed_without_volume`.
- [ ] **Step 8:** Tests grün. Standardprüfung für planora-i18n, planora-app.
- [ ] **Step 9: Bestandsliste** (P2-16, P2-13, P2-15). **Commit** `TP 10 Paket 2 Task 11: Kollision: Schwelle, Ersatzvolumen, Fusion-Zweige`.

### Task 12: Doku und Handtest-Vorbereitung (P2-7, P2-11)

**Files:**
- Modify:
  - `docs/superpowers/specs/2026-12-05-querschnittanalyse-design.md:144` (P2-7);
  - `docs/superpowers/offene-punkte.md` (10c Z. 4162–4202, 10d Z. 4204–4214, neuer Abschnitt am Ende);
  - `CHANGELOG.md` (Abschnitt `## 0.0.2-dev.7`, noch unveröffentlicht);
  - `docs/funktionen.md` (Inhaltsverzeichnis Z. 7–40, zwei neue Abschnitte nach „Krümmungskammanalyse“ Z. 784);
  - `docs/superpowers/tp10-abschluss-paket2.md`.

**Interfaces:**
- Consumes: die Status aller Tasks in der Bestandsliste und `tp10-abschluss-paket2-fusion.md`.

- [ ] **Step 1: P2-7.** Spec 10c Z. 144: „und in die Statuszeile“ streichen; dahinter in Klammern „Korrektur TP 10 Abschluss: Messwerte stehen nur im Fenster ‚Messen‘“.
- [ ] **Step 2: `offene-punkte.md`.**
  - Jede Zeile der Bestandsliste bekommt am Zeilenende ihren Status kursiv: `— *TP 10 Abschluss: erledigt (Task N)*`, `— *verschoben nach TP 29*` oder `— *bleibt eigene Festlegung*`.
  - Z. 4201 (P2-11): Satz ergänzen, dass die alte Ordner-Regel bewusst geändert ist und kein Rückbau kommt.
  - Neuer Abschnitt `## Vorgemerkt für andere Teilprojekte (aus TP 10 Abschluss, Paket 2)`:
    - **TP 17:** Schnittfarbe „aus Komponente“; Komponentenwahl in „Interferenz“.
    - **TP 29:** Schraffurabstand in physischen Pixeln; Tiefenpuffer 24 Bit; Füllung an der Nahebene; Interferenz-Farben.
    - **Plug-in-Schnittstelle (nach 1.1):** `model.interference` auf `check_pair` umstellen.
    - **Zeichnungen Stufe 2:** Schnitt in Zeichnungen und Exporten.
- [ ] **Step 3: CHANGELOG** unter `## 0.0.2-dev.7`, in Laiensprache, je Zeile ein Punkt.
  - `### Neu`: Querschnitt schneidet Rundungen (Torus) genau; Fangpunkte an Schnittkanten beim Messen; beide Griffe im Querschnitt-Fenster (falls Task 7 gebaut); geschlossene Netzkörper im Schnitt gefüllt (falls Task 8 gebaut).
  - `### Geändert`: Konturrechnung bricht beim Weiterziehen ab und nutzt nur wenige Kerne; Messen über dem Schnitt ruckelt nicht mehr; Querschnitte behalten beim Laden ihre Sichtbarkeit; Ordner-Auge „Analyse“ blendet genau einen Querschnitt ein (P2-11); Kollision zeigt öfter ein Volumen und erkennt Berührungen an Rundungen und Freiformflächen; die Schwelle für winzige Überlappungen wächst mit der Größe; F3/F4/F5 je nach Ergebnis.
  - `### Behoben`: Freiformflächen lassen die übrige Kontur stehen; 3D-Skizzen fangen nicht mehr an weggeschnittenen Körperecken.
- [ ] **Step 4: `docs/funktionen.md`.** Neue Abschnitte `## Querschnittanalyse` und `## Interferenz`, mit Einträgen im Inhaltsverzeichnis. Je Abschnitt: Status, Bedienung, Grenzen. Grenzen sind die Punkte mit „bleibt eigene Festlegung“, die verschobenen Punkte und „Freiformflächen: Kontur ohne diese Flächen, mit Hinweis“. Ubuntu wird nicht ausgeschlossen.
- [ ] **Step 5: Handtest-Abschnitt** in `tp10-abschluss-paket2.md` füllen. Je Punkt „Worauf achten:“ in einem Satz:
  - Quader mit Bohrung: Ring gefüllt, Loch frei.
  - Rohr: Wandstärke messen über zwei Kreiskanten.
  - Mehrere Körper: Hinweise, Pool, Ruckeln beim Ziehen.
  - Umkehren, Farbe, Schraffur: wie Spec 10c.
  - Wandstärke: Fangpunkte (Mitte des Kreises) mit Strg.
  - Speichern und Laden: zwei sichtbare Querschnitte bleiben sichtbar, es schneidet der erste.
  - Ungültige Bezugsfläche: Hinweis, OK gesperrt.
  - Torus-Schnitt: verrundete Bohrung schräg geschnitten, geschlossene Kontur.
  - Kollision an Torus und Freiform: Ring in Nut → Berührung, Freiform-Gegenstücke → Berührung.
  - Netzkörper: geschlossene gefüllt, offene nicht (falls Task 8 gebaut).
  - Dazu die Liste „In Fusion nachsehen“ mit allen Einträgen aus Task 2, 7, 8 und 11.
- [ ] **Step 6: Prüfen.**
  - `rg -n "\| offen" docs/superpowers/tp10-abschluss-paket2.md` findet nur die Zeile 4202 (Handtest, erledigt der Controller) und Punkte, die auf eine Antwort des Controllers warten; diese melden.
  - `cargo deny check`.
  - `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 7: Commit** `TP 10 Paket 2 Task 12: Doku`.
