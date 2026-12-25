# TP 13 „Flächen verschieben“ – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Im Fenster „Verschieben/Kopieren“ (M) lassen sich unter „Objekt verschieben“ auch Flächen wählen und wie in Fusion verschieben und drehen.

**Architecture:** Der Kernel bewegt Flächen schon (`edit_faces` mit `FaceChange::Move`), nimmt künftig aber glatte Nachbarn mit, statt abzulehnen. Ein neuer Schritt `MoveFaces` verbindet `FacePick` (Etappe 2) mit `Motion` (TP 9). Das Fenster bekommt den zweiten Eintrag; die Vorschau rechnet wie bei „Fläche versetzen“ auf einer Kopie, weil sich der Körper verformt.

**Tech Stack:** Rust, egui; keine neue Bibliothek.

**Spec:** `docs/superpowers/specs/2026-12-23-tp13-direkt-aendern-design.md` §7 und §9 (M1–M4b), Messung `docs/superpowers/specs/2026-12-25-tp13-flaechen-verschieben-messung.md`, Fenster und Bewegungsarten `docs/superpowers/specs/2026-12-23-tp9-verschieben-design.md`.

**Zweig:** `feature/tp13-flaechen-verschieben`, Arbeitsordner `D:\Testumgebung\PlanoraCAD-tp13`.

## Global Constraints

- Verhalten wie Fusion; Abweichungen nur mit Begründung hier und in `docs/superpowers/offene-punkte.md`.
- Texte nur über `tr!`, Schlüssel in `de.ftl` und `en.ftl`. Kommentare deutsch.
- Ein Befehl = ein Rückgängig-Schritt; Abbruch hinterlässt nichts.
- Alte Dateien bleiben bytegleich. Das neue Format gilt nur, wenn ein Dokument `MoveFaces` enthält.
- Formatnummer: 50. 49 gehört TP 11 Etappe 2; vor Task 3 in `master` und bei TP 11 nachsehen.
- `hole_wall.rs` und `cosmetic_thread.rs` ändert nur TP 11.
- Neue Testdatei → `python tools/bundle-tests.py`.
- Volltests, Handtest und Fusion nur nach Eintrag in der Belegung. Handtest nur mit Go von Dennis.

## Review Focus

1. Nur eine Rundung gewählt: Nachbarflächen wandern mit (W2), keine Ablehnung.
2. Flächen zweier Körper, einer unmöglich: Der ganze Schritt scheitert, kein Körper ändert sich (Z3).
3. Bewegung in der eigenen Ebene (W1b, Z10): kein Fehler, Körper unverändert.
4. Wechsel von „Körper“ zu „Flächen“ bei offenem Fenster: alte Auswahl und Vorschau sind weg, „Kopie erstellen“ wirkt nicht nach.
5. Bezug der Bewegung liegt auf der bewegten Fläche (Kante als Achse, Ecke als Punkt): Es gilt der Stand direkt vor dem Schritt.

## Abweichungen von Fusion (zur Freigabe)

- **A1 Körper und Flächen gemischt:** Ein Schritt bewegt entweder Körper oder Flächen. Fusions Schnittstelle nimmt in einem Dokument mit Zeitleiste nur den Körper und lässt die Fläche still weg.
- **A2 Beim Bearbeiten steht „Objekt verschieben“ fest.** Aus einem Körperschritt wird kein Flächenschritt, sonst verlören spätere Schritte ihre Bezüge.
- **A3 Ovale Flächen und Freiformflächen** lassen sich nicht verschieben, wie schon bei „Fläche versetzen“; es kommt eine Meldung.

## Noch ungeprüft (klärt Task 0)

- Ob das Fusion-Fenster bei „Flächen“ das Feld „Kopie erstellen“ zeigt. Annahme: nein.
- Ob eine vorgewählte Fläche das Fenster gleich auf „Flächen“ stellt. Annahme: nein, es bleibt beim Körper wie heute.

Schon gemessen am 2026-12-25: Langloch, Fase allein und Fußrundung allein verhalten sich wie „Fläche versetzen“ (glatte Ketten und Stützflächen wandern mit, eine Fase bewegt nur sich).

## Dateien

| Datei | Aufgabe |
|---|---|
| `planora-kernel/src/face_ops/edit.rs` | glatte Nachbarn mitnehmen |
| `planora-feature/src/face_move.rs` (neu) | `MoveFacesSpec`, Prüfen, Rechnen |
| `planora-feature/src/{model,compute,formulas,face_refs,body_ends,move_edit}.rs` | Schritt anschließen |
| `planora-project/src/convert.rs`, `tests/format_50_move_faces.rs` (neu) | Datei |
| `planora-app/src/move_dialog.rs`, `move_dialog/{edit.rs,faces.rs (neu)}` | Fenster |
| `planora-app/src/{commands,undo_labels,icons,browser}.rs` | Bearbeiten, Namen, Symbol |

---

### Task 0: Rest in Fusion messen

**Files:** Modify: `docs/superpowers/specs/2026-12-25-tp13-flaechen-verschieben-messung.md`

- [x] **Step 1:** Langloch, Fase und Fußrundung einzeln gemessen (Nachmessung in der Messdatei). Senkrechte Eckrundung nicht eigens gemessen: Sie folgt derselben Regel wie W2.
- [ ] **Step 2:** Die beiden Fensterfragen klärt ein Bild von Dennis: Fusion, M, „Flächen“, eine Fläche gewählt. Ohne Bild gelten die Annahmen und stehen in `offene-punkte.md`.
- [ ] **Step 3:** Werte eintragen, Annahmen oben anpassen, committen. Widerspricht ein Wert einer Annahme so, dass mehr als Task 1 betroffen ist: Dennis fragen.

### Task 1: Kernel nimmt glatte Nachbarn mit

**Files:** Modify: `crates/planora-kernel/src/face_ops/edit.rs` · Test: `crates/planora-kernel/tests/face_edit_move.rs`

**Interfaces:**
- Consumes: `Details::moved_with(&[Id<Face>]) -> Vec<Id<Face>>`
- Produces: `edit_faces` mit `FaceChange::Move` lehnt nicht mehr mit `FaceOpError::SmoothNeighbour` ab

- [ ] **Step 1: Tests schreiben.** Quader 40×30×20, Rundung r3 an der Kante x=40, z=20; Volumen auf 0,01:
  - `round_takes_its_neighbours_along`: nur Rundung z+5 → 29942,058, x+5 → 26942,058, x−5 → 20942,058, je 7 Flächen
  - `top_next_to_a_round`: z+5 → 29942,058, x+5 → 23942,058, 10° um Y durch (20,15,20) → 23961,939
  - `turning_the_top_far`: ohne Rundung 60° → 25856,406 mit 5 Flächen, 85° → 81105,246 mit 5 Flächen, 90° → Fehler, 180° → 24000, 30° um Z → 24000
  - `turning_a_side`: Seite x=40 um 30° um Z durch (40,15,10) → 24000, größtes x 48,66
  - `slot_moves_as_a_whole`: gerade Seite y−2, Halbrund x+3 und alle vier Flächen x+3 → 18429,204; das ganze Langloch liegt um den Vektor versetzt
  - `chamfer_moves_alone`: Fase 3 an x=40, z=20, nur Fase x+1 → 23940 (Fase 2×2), die Nachbarn bleiben
  - `foot_round_takes_the_shaft`: Zapfen r5, 10 hoch, Fußrundung r2, nur Rundung x+5 → 24814,775; Rundung, Mantel und Kappe liegen 5 mm weiter, der Quader bleibt
  - In `what_cannot_move` fällt der Fall `SmoothNeighbour` weg.
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^face_edit_move::/)'` → die Fälle mit nur einer Rundung und das Langloch scheitern mit `SmoothNeighbour`.
- [ ] **Step 3:** Im Zweig `FaceChange::Move` `check_borders` durch `details.moved_with(&edit.faces)` ersetzen. Ist die Liste leer (nur eine Kugelecke gewählt), kommt `FaceOpError::SmoothNeighbour`: Allein bewegt sie nichts. Wird `check_borders` nicht mehr gebraucht, entfällt es. Die Prüfung „ganz aus dem Körper geschoben“ läuft weiter über die gewählten Flächen.
- [ ] **Step 4:** Ganzen Kernel testen: `cargo nextest run -p planora-kernel` → alles grün.
- [ ] **Step 5:** Commit.

### Task 2: Schritt „Flächen verschieben“

**Files:** Create: `crates/planora-feature/src/face_move.rs`, `crates/planora-feature/tests/face_move.rs` · Modify: `model.rs`, `compute.rs`, `formulas.rs`, `face_refs.rs`, `body_ends.rs`, `move_edit.rs`, `lib.rs`

**Interfaces:**
- Consumes: `FacePick`, `check_picks`, `pick_bodies`, `pick_dependencies`, `face_edit::compute`; `Motion::matrix`, `Motion::label`
- Produces: `pub struct MoveFacesSpec { pub picks: Vec<FacePick>, pub motion: Motion }`, `MoveFacesSpec::check(&self) -> Result<(), FeatureError>`, `FeatureKind::MoveFaces(MoveFacesSpec)`

- [ ] **Step 1: Tests schreiben:**
  - `top_moves_up`: Deckel z+5 → 30000, Status Ok, Name „Verschieben“ wie bei Körpern
  - `faces_of_two_bodies`: zwei Quader, beide Deckel z+5 → je 30000; Ergebnis i gehört zu Wahl i
  - `one_impossible_body_fails_the_step`: 40×30×20 und 40×30×10, Deckel beider z−15 → Fehler, beide Körper wie davor
  - `every_motion_moves_a_face`: Free, Translate, Along (senkrechte Kante, 4 mm → 28800), Rotate (Kante x=0, z=20, 10°), PointToPoint (Ecke unten → Ecke oben, 20 mm → 48000), PointToPosition (z+6 → 31200)
  - `motion_reads_the_state_before_the_step`: Achse ist eine Kante der bewegten Fläche; zweimal neu rechnen gibt dasselbe
  - `align_is_refused`: `Motion::Align` → `check` liefert Fehler
  - `no_motion_is_refused`: Matrix gleich Einheit → Fehler (Z5)
  - `later_steps_follow`: Rundung und Skizze auf der bewegten Fläche rechnen weiter; Löschen des Schritts legt die Skizze zurück
  - `body_keeps_its_place`: Körper behält Platz, Name und Darstellung; `body_ends` führt ihn einzeln weiter (zwei Körper, Kette nur zum eigenen)
  - `formula_drives_the_distance`: Parameter ändert den Abstand
- [ ] **Step 2:** `cargo nextest run -p planora-feature -E 'test(/^face_move::/)'` → übersetzt nicht, weil `MoveFaces` fehlt.
- [ ] **Step 3:** Schritt bauen. Matrix einmal je Schritt aus `motion.matrix` mit dem Stand davor, dann je Körper `edit_faces` mit `FaceChange::Move`. Anschlussstellen: jede Stelle, an der `FeatureKind::OffsetFaces` (Flächen, Körper) oder `FeatureKind::MoveBodies` (Bewegung, Formeln, Bezüge) steht. Kein `_ =>`, damit der Übersetzer fehlende Stellen meldet.
- [ ] **Step 4:** `cargo nextest run -p planora-feature` → alles grün.
- [ ] **Step 5:** Commit.

### Task 3: Datei

**Files:** Modify: `crates/planora-project/src/convert.rs`, `lib.rs` · Create: `crates/planora-project/tests/format_50_move_faces.rs`

**Interfaces:** Produces: `needs_format_50(&Snapshot) -> bool`, `KindDto::FlaechenVerschieben { flaechen, bewegung }`, `FORMAT_VERSION = 50`

- [ ] **Step 1: Tests schreiben:** Hin und zurück für jede Bewegungsart; Dokument ohne `MoveFaces` bleibt bytegleich bei seinem alten Format; eine Datei im Format 49 meldet „zu neu“, solange TP 11 nicht in `master` ist; kaputte Eingaben (keine Fläche, NaN, `Align`) werden abgelehnt, ohne Absturz.
- [ ] **Step 2:** Rot sehen, dann bauen; Bewegung über dieselbe DTO wie „Körper verschieben“. Bestehende Tests, die 49 oder 50 als „zu neu“ annehmen, anpassen.
- [ ] **Step 3:** `cargo nextest run -p planora-project` → alles grün. Commit.

### Task 4: Fenster „Verschieben/Kopieren“ mit Flächen

**Files:** Modify: `crates/planora-app/src/move_dialog.rs`, `move_dialog/edit.rs`, `commands.rs`, `undo_labels.rs`, `icons.rs`, `browser.rs`, `de.ftl`, `en.ftl` · Create: `move_dialog/faces.rs` · Test: `crates/planora-app/tests/move_faces.rs` (neu)

**Interfaces:**
- Consumes: `FaceList` (`face_picks.rs`), `FaceStep`, `AppState::add_face_step`, `face_step_on_copy`
- Produces: `MoveObject::Faces`, `MoveObject::ALL: [MoveObject; 2]` (Körper, Flächen)

- [ ] **Step 1: Tests schreiben** (Fenster über den Test-Rahmen, wie `offset_face_dialog`):
  - `object_row_offers_bodies_and_faces`: Vorgabe „Körper“, Reihenfolge Körper, Flächen
  - `switching_the_object_clears_the_choice`: Auswahl, Vorschau und Triade weg, in beide Richtungen
  - `faces_have_no_copy_field`
  - `click_adds_and_removes_a_face`: auch an zwei Körpern; Netzkörper → Meldung
  - `first_click_places_the_triad`: Lage = Klickstelle, Z = Außennormale
  - `preview_deforms_the_body`: Deckel z+5, Vorschaukörper 30000, Dokument unverändert
  - `triad_drag_moves_the_face`: ein Zug ändert Zahl und Vorschau, Enter legt einen Schritt an, ein Rückgängig nimmt ihn zurück
  - `escape_leaves_nothing`
  - `impossible_move_locks_ok`: Deckel z−25 → Meldung, OK gesperrt
  - `edit_reopens_the_step`: Flächen, Typ und Zahlen stehen da, „Objekt verschieben“ ist gesperrt; Übernehmen ändert den Schritt an seiner Stelle
  - `lost_face_is_named`: verlorene Fläche wird gemeldet, neue Wahl behebt es
  - `unit_change_keeps_the_length`: 5 mm bleiben bei Wechsel auf Zoll 5 mm
  - `body_move_is_unchanged`: Körper verschieben samt Kopie wie vorher
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(/^move_faces::/)'` → rot, weil `MoveObject::Faces` fehlt.
- [ ] **Step 3:** Fenster bauen. Der Flächenteil kommt nach `move_dialog/faces.rs`. Bewegung, Triade, Fang und Zahlenfelder bleiben gemeinsam. Vorschau über `face_step_on_copy` im Hintergrund wie „Fläche versetzen“, nicht über `move_preview`.
- [ ] **Step 4:** Befehlsbox: „Flächen verschieben“ findet den Befehl (`search_words`), mit Test in `command_box.rs`.
- [ ] **Step 5:** `cargo nextest run -p planora-app -p planora-i18n` und `cargo clippy --workspace --all-targets -- -D warnings` → sauber. Commit.

### Task 5: Prüfung und Doku

- [ ] **Step 1:** `docs/funktionen.md` (Abschnitte „Körper verschieben …“ und „Fläche versetzen …“), `CHANGELOG.md`, `offene-punkte.md` (Eintrag „Flächen verschieben“ in Etappe 2 schließen, A1–A3 und offene Annahmen eintragen).
- [ ] **Step 2:** Unabhängige Durchsicht des ganzen Zweigs mit Blick auf „Review Focus“; wichtige Funde mit Test beheben.
- [ ] **Step 3:** `master` einmergen, falls er weiter ist. Ist TP 11 Etappe 2 dann drin: Gewindelinien nach „Flächen verschieben“ an einer Bohrung prüfen.
- [ ] **Step 4:** Volltest Windows, danach Linux (`tools\pruefung.ps1`, dann `-Linux`), beide GRUEN; WSL aufräumen.
- [ ] **Step 5:** Vault-Notiz, Roadmap. Dennis um das Go für den Handtest bitten: Deckel ziehen, Rundung allein, Bohrung verschieben und kippen, zwei Körper, Bearbeiten, Speichern und neu Öffnen.
