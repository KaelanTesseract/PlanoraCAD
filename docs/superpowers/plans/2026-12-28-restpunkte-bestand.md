# Bestand der offenen Punkte für 0.0.2-dev.10

Stand 2026-12-28, `615c5e31`. Ergebnis eines Abgleichs von `offene-punkte.md` mit dem Code. Nummern im Plan: Kürzel des Teils plus Nummer, etwa T-A1, M-F2, O-A1. Als Vermutung Markiertes vor der Arbeit am Code prüfen.

## Teil T: TP 9, 11 und 13

Bericht: offene Punkte in `offene-punkte.md` (Zeilen 5224-5414, 5433-5453, 5455-5549, 5551-5647), geprüft gegen master 615c5e31. Es wurde nichts geändert, gebaut oder getestet.

Hinweis zum Aufbau: Ein Zeilenbereich von mehr als etwa 2000 Token kam beim Lesen nur als Zusammenfassung zurück. Alle Quellzeilen habe ich deshalb in Stücken von höchstens 33 Zeilen gelesen. Die Zeilen 5415-5432 und 5550 gehören nicht zu den genannten Bereichen und blieben ungelesen.

#### Kennzeichnung
- **[G]** = im Code gesehen, mit Datei:Zeile.
- **[V]** = Vermutung. Dort habe ich die Stelle nicht gelesen, sondern nur aus Namen, Struktur und Text der Datei geschlossen.
- Alle Pfade liegen unter `crates\`. Abkürzungen: F = `planora-feature/src`, K = `planora-kernel/src`, A = `planora-app/src`.
- „Fusion messen“ heißt: Der Wert lässt sich vermutlich über die Fusion-Schnittstelle (`fusion_mcp_execute`) holen, etwa Volumen eines Gewinde-, Entformungs- oder Versatz-Features. „Nur Fenster“ heißt: Es geht um Bedienung, Vorgaben, Hervorhebung oder Gewindelinien, und die liegen nach meiner Vermutung nicht als Geometrie in der Schnittstelle. Das habe ich nicht geprüft. Die Datei selbst nennt nur den Fall „Fusions Schnittstelle nimmt gemischt nur den Körper“ bei „Flächen verschieben“ (5584).
- Alle genannten Zeilen stehen im Code noch so da. Das heißt: Ich habe keinen Punkt gefunden, der inzwischen behoben wäre.

#### Zählung
Etwa 130 Einzelpunkte. Davon sind rund 40 entschieden (Abschnitt E). Rund 90 sind offen und stehen in den Gruppen A bis D.

---
#### A. KLEIN (eine Stelle)

| Nr | Punkt (Zeile) | Offen im Code? | Stelle der Korrektur | Fusion messen? |
|---|---|---|---|---|
| A1 | „Bis“ mit Ziel genau am Start meldet „trifft nicht“ statt „liegt in der Platzierungsebene“ (5402) | Ja [G] `F/hole_target.rs:329-331` hat beide Meldungen, die Wahl zwischen ihnen ist die Stelle | Bedingung dort anpassen | Nein, reine Meldung |
| A2 | `DrawError::for_view` nennt „Modelliert“, auch wenn ein anderer Körper der Grund ist (5373-5376) | Ja [G] `planora-drawing/src/error.rs:42-54` (`has_flank` prüft nur, ob irgendein Körper eine Gewindeflanke trägt) | Grund je Körper statt je Ansicht bestimmen | Nein |
| A3 | Fehler am Feld wird am übersetzten Text erkannt (5410) | Ja [G] `A/hole_state.rs:244-271` (Vergleich mit `tr!("hole-error-size")` usw.) | Fehlerart in `planora-feature` einführen, Fenster liest die Art | Nein |
| A4 | Vorauswahl ohne Klickpunkt setzt nur die Ebene (5406); „Aus Skizze“ zeigt nur die Zahl, gelöschter Punkt nicht abwählbar; Bezugskanten nicht dauerhaft hervorgehoben (5408) | [V] Es gibt `HolePlacementKind::FromSketch` in `A/hole_dialog.rs:47/328/411/605`, Verhalten nicht im Einzelnen gelesen | `hole_dialog.rs`, `hole_pick.rs` | Nur Fenster (Fusion-Bedienung) |
| A5 | Doppelter Code: `hole_grip.rs` und Punktwahl ähneln `extrude_grip.rs`/`profile_pick_ui.rs`; `edge_mid`/`points::center` (5412) | Ja [G] Alle vier Dateien in `A/` vorhanden; `F/hole_build.rs:372` | Zusammenlegen | Nein |
| A6 | Vormerkung: eigener Gleichungslöser in `thread_form/profile.rs` neben `solve_dense` (5327) | Ja [G] Eigene Elimination `K/thread_form/profile.rs:165-168`; `planora-math/src/nurbs/dense.rs:19` ist nur `pub(crate)` | Sichtbarkeit öffnen, Aufruf ersetzen (Prüfung nach Umbau: Zahlen gleich) | Nein |
| A7 | Vormerkung: `trimmed.rs` über 1300 Zeilen (5329) | Ja [G] 1404 Zeilen | Datei aufteilen | Nein |
| A8 | „Modelliert“ fehlt in den Eigenschaften; „Gewinde“ merkt es sich nicht, „Bohrung“ schon (5338-5340) | [V] Nicht im Code gesucht | `A/properties.rs`, `thread_dialog.rs` | Nur Fenster |
| A9 | Teilweise gescheiterte Gewinde: Warnung erst nach OK (5325) | [V] | `A/hole_dialog.rs`, Vorschau | Nein |
| A10 | Sehr viele Gewindelinien werden gröber (20 000 je Linie, 100 000 gesamt) (5231) | Ja [G] `A/thread_strokes.rs:30` und `:33` | Grenzen anheben oder anpassen; Maße und Körper bleiben gleich | Nein |
| A11 | Millionen Punkte aus einer Datei blockieren das Öffnen (5404) | [V] | Punktzahl begrenzen oder im Hintergrund rechnen | Nein |
| A12 | „Fläche ersetzen“: Zielfläche am selben Körper wird nur beim Wählen des Ziels abgewiesen (5624) | Ja [V] Meldung gefunden `planora-i18n/languages/de.ftl:3379` (`kernel-face-op-target-too-small`), Prüfreihenfolge nicht gelesen | `A/replace_face_dialog.rs`, `K/face_ops/edit.rs` | Nein |
| A13 | Q ohne Auswahl, dann Klick auf Netzkörper: kein Hinweis (5625) | [V] | `A/press_pull.rs` | Nur Fenster |
| A14 | „Drücken/Ziehen“, „Fläche versetzen“, „Fläche ersetzen“ ohne Knopf in der Werkzeugleiste und ohne Rechtsklick-Eintrag (5626) | Ja [G] Nur `Action::Shell` steht in `A/shell_panels.rs:1473/1539`; die drei anderen stehen im Menü `A/app.rs:3929-3933`; Rad: `A/marking_menu/wheel.rs:113` | `shell_panels.rs`, `A/canvas/` (Rechtsklick), `A/icons.rs` | Nur Fenster (wo Fusion die Knöpfe hat) |
| A15 | Profil unter dem Zeiger wird bei „Drücken/Ziehen“ nicht hervorgehoben (5612); „Radius an Rundung“ ohne Pfeil (5613) | [V] In `A/press_pull.rs` kommt nur ein Tooltip (Zeile 108) vor | `A/press_pull.rs`, `offset_face_dialog.rs` | Nur Fenster |
| A16 | Kein Test für schnellen Griffzug über den Taschen/Zapfen-Wechsel (5627) | [V] | Test ergänzen | Nein |
| A17 | Schalenfenster zeigt vor dem Übernehmen keine Zahl der betroffenen Schritte (5443) | Ja [G] In `A/shell_dialog.rs` kein Treffer für „affected/betroffen“ | `A/shell_dialog.rs`, Zählung wie bei „Extrudieren“ | Nur Fenster |
| A18 | Schale: Enter übernimmt zu große Dicke, Fehler erst am Schritt (5444) | [V] | `A/shell_dialog.rs` | Nein („wie bei Extrudieren“) |
| A19 | Teilen: Mehrere Körper ohne „erweitern“, Werkzeug schneidet nur einen ganz durch, anderer bleibt ohne Hinweis (5645) | Ja [V] Logik bei `F/split.rs:370-384` (`!spec.extend`), nicht im Detail gelesen | `F/split.rs` Warnung | Fusion messen (Verhalten) |
| A20 | Vorschau färbt das Werkzeug nicht rot wie Fusion (5647) | [V] | `A/split_*_dialog.rs`, Render | Nur Fenster |
| A21 | Kennungstausch bei Größenfolge der Stücke (5646) | [V] | `F/split.rs` | Nein („wie bei Extrusionen“) |
| A22 | „Bis“ an ovaler Fläche, Meldung nennt die Fläche (5547) | Ja [G] `F/hole_target.rs:285-296` lehnt ab, Meldung `hole-error-target-elliptic` (`de.ftl:5975`) | Siehe B4 | Fusion messen (Verhalten unklar) |

---
#### B. MITTEL (mehrere Dateien, keine neue Kernel-Fähigkeit)

| Nr | Punkt (Zeile) | Offen im Code? | Stelle der Korrektur | Fusion messen? |
|---|---|---|---|---|
| B1 | Kosmetisches Gewinde, Langloch: Linie nur am gewählten Ende (5226) | Ja [V] Berechnung in `F/cosmetic_thread.rs:299` (`hole_threads`) und `:380` (`face_threads`) | Dort die Enden beider Ränder nehmen | Nur Fenster (Gewindelinie) |
| B2 | Stufen, die erst ein späterer Schritt verschmilzt, behalten nur eine Marke (5229) | Ja [G] `Covered` je `FaceAt`, `F/cosmetic_thread.rs:122-138` | Überdeckung je Achse und Durchmesser statt je Fläche | Nur Fenster |
| B3 | Zwei Gewinde auf derselben Fläche: Wand aus Flächen mit verschiedenen Marken (Halbschalen), ältere Linie bleibt ganz stehen (5242-5249) | Ja [G] Dieselbe Stelle, `F/cosmetic_thread.rs:122` | wie B2 (zusammen lösen) | Nur Fenster; „Fläche teilen“ beide Hälften: Fusion messen |
| B4 | „Bis“ zu Torus (5241) und Freiform | Ja [G] `F/hole_target.rs:290-296`, `:665` | Torus: Strahl-Torus-Schnitt (mittel). Freiform: Strahl-NURBS, gehört eher zu C | Verhalten: Fusion messen |
| B5 | Teilen/Kombinieren: Gewindelinien bei schrägem Schnitt überstehen, Naht bei zwei Teilstücken (5230-5240) | [V] | `F/cosmetic_thread.rs`, `split.rs`, `combine_step.rs` | Nur Fenster; Volumen: nicht betroffen |
| B6 | Miniatur „zu aufwendig“ bei modellierten Gewinden, Grenze 3 s für alle (5314) | Ja [G] `A/thumbnail_cache.rs:44` (`MAX_BUILD`), Rechnung `:137` | Beim Speichern das fertige Netz der Ansicht nehmen | Nein |
| B7 | OK und Übernehmen rechnen im Oberflächen-Thread (5341, 5317) | Ja [G] `A/profile_pick_ui.rs:247` (`finish_run`) | Rechnung in den Hintergrund legen, in allen Fenstern über `finish_run` | Nein |
| B8 | Gewinde quer durch modelliertes Gewinde, Ablehnung erst nach 15-17 s (5323) | [V] | `K/thread_form/` Früherkennung | Nein |
| B9 | Gewinde bei Bohrung enger als der Grund: Nut endet 0,3 Steigungen hinter der Wand (5319) | Ja [V] | `K/thread_form/` | Fusion messen (Volumen) |
| B10 | Tangentiale Bohrung: „berührt nur“ wird am Scheitern des Netzes erkannt (5394) | Ja [V] `F/hole_bodies.rs:117/137` (`tangent_tools`); `F/hole_build.rs:546-593` hat eigene Berührungsbehandlung nur für „Bis“ | Prüfung im Kernel statt am Netz | Nein |
| B11 | Austritt an Freiformkanten genähert, 65 Stellen (5233) | Ja [V] `K/thread_form/direct.rs:31` (`SAMPLES = 64`), `:419` | Mehr Stellen oder Verfeinern | Fusion messen (Volumen) |
| B12 | Modelliertes Gewinde: Nase mit Hohlkehle (5298); schmaler Kopf (5299) | Ja [V] | `K/thread_form/trimmed.rs` | Fusion messen (Volumen) |
| B13 | Kernel `Surface::project` auf schmalen Flächen, daher 0,2 mm Steigung (5390) | Ja [G] `K/thread_form/profile.rs:21` (`MIN_PITCH = 0.2`) | `Surface::project` verbessern, dann Grenze senken | Nein |
| B14 | Kernel `overlaps`/`BoxIndex` prüfen nur den Quader der Abtastpunkte (5392) | [V] | Kernel-Boolean | Nein |
| B15 | Netz modellierter Gewinde: Faltenreste bis 0,88 mm² (5385) | [V] | `planora-mesh` | Nein |
| ~~B16~~ | Erledigt (2026-12-29, `helicoid.rs`): 30° in 13 s. Zeichnung: Blick längs der Flanke braucht Tausende Flicken, Abbruch nach rund 40 s (5366-5372) | Ja [G] `planora-drawing/src/limits.rs:32` (`MAX_PATCH_VISITS = 60_000_000`), `visibility.rs:333` | Eigener Schnitt Strahl–Schraubenfläche (1D-Gleichung im Drehwinkel) in `raycast.rs`, laut Text ein Umbau | Nein |
| ~~B17~~ | Erledigt (2026-12-29): 53 s. Zeichnung 200 Gänge von oben: etwa 5 min, 400 MB (5365) | Ja [V] | gleiche Stelle wie B16 | Nein |
| B18 | Zehn Freiformplatten brechen mit „zu aufwendig“ ab (5373) | Ja [G] gleiche Grenze `limits.rs:32` | Grenze nur bei Gewinden anwenden | Nein |
| B19 | Achsenkreuz eines schräg liegenden Ovals steht waagrecht/senkrecht (5509) | Ja [G] `planora-drawing/src/centerline.rs:7-9` beschreibt genau das | Kreuz mitdrehen | Fusion messen (Verhalten) |
| B20 | Umriss in die Skizze bei elliptischen Flächen nur quer/längs (5501) | Ja [V] | `F/` Umriss, `K/elliptic.rs` | Fusion messen |
| B21 | Ausrichten an Kugel/Torus/Freiform, Ellipsen- und Freiformkanten (5481) | Ja [G] `F/align.rs:149` (Fehler für `Ellipse | Nurbs`) | `F/align.rs`, Ziele ergänzen | Fusion messen |
| B22 | STEP: elliptische Flächen kommen als Freiform zurück (5508) | Ja [V] | `planora-step` Leser: elliptischen Zylinder/Kegel erkennen | Nein |
| B23 | M1: STEP mit angeschnittenem Torus abgelehnt, 4 von 150 (5537) | Ja [V] `planora-step/src/read/topo.rs` | Periodenlogik beim Abrollen | Nein |
| B24 | M3: „Kante läuft falsch herum“ bei 1 von 520 (5539); M4: „nicht messbar“ bei 1 von 520 (5540) | Ja [V] | `planora-step` bzw. `planora-measure` | Nein |
| B25 | M2: sehr dünne Spitze fehlt im Netz, Volumen 75,59 statt 75,71 (5538) | Ja [V] | `planora-mesh` | Nein |
| B26 | Q an Bezügen, die nur halb mitwandern (Kantenmitte, Punkt, Achse, BKS als eigener Schritt) (5546) | Ja [V] Erkennung `F/motion_refs.rs` | Bezugsarten dort ergänzen | Nur Fenster (Q ist Bedienung) |
| B27 | Q nach „Flächen verschieben“ mit Bezugspunkt am Deckel (5595) | Ja [V] | `A/press_pull.rs`, `F/face_edit.rs` | Nur Fenster |
| B28 | Vorschau von „Drücken/Ziehen“: Schritte hinter der Extrusion rechnen mit alten Bezügen (5614) | Ja [V] | `A/extrude_preview.rs`, `F/face_edit_step.rs` | Nein |
| B29 | Verjüngung, Lücken: nur eine Seite neigen bei rundum verrundetem Deckel; nur eine Seite auf beiden Seiten der Ebene bei Eckrundungen ohne Tangentenkette; ganz verrundeter Körper mit Teilung (5570-5573) | Ja [G] Das Ausweichen steht in `K/face_ops/taper.rs` (`Shape::Round`, `:124/204/235/270`); die Fälle selbst bleiben Meldung | Rundungen als Kegel/Torus neu aufbauen, mehrere Stellen in `taper.rs` | Fusion messen (Entformungs-Feature) |

---
#### C. GROSS (neue Kernel-Fähigkeit)

| Nr | Punkt (Zeile) | Offen im Code? | Was dem Kernel fehlt | Fusion messen? |
|---|---|---|---|---|
| C1 | Schale an Freiformflächen (5438); „Fläche versetzen/ersetzen/Flächen verschieben“ mit Freiform irgendwo am Körper (5610); gleiches an Körpern mit modellierten Gängen (5308) | Ja [G] `K/face_ops/shell.rs:63-65`, `edit.rs:161-163`, `edit.rs:213-216`, `motion.rs:214/228/248` | Versetzte Fläche (Offset) einer NURBS-Fläche als genäherte NURBS, samt Selbstüberschneidung und Rand | Fusion messen (Volumen der Schale an STEP-Körper) |
| C2 | Schale, Versatz, Ersetzen, Verschieben an ovalen Flächen (5523, 5638, 5586) | Ja [G] `shell.rs:68`, `motion.rs:97` | Versatz einer elliptischen Fläche ist keine elliptische mehr; braucht Freiformfläche als Ergebnis (wie C1) | Fusion messen |
| C3 | Schale „Abgerundet“ an anderen Kanten als gerade/Kreis (5439) | Ja [G] `shell.rs:304/307` (`RoundEdge`), `de.ftl:3357` | Rohrfläche um Ellipsen-/Freiformkante | Fusion messen |
| C4 | Rundung/Fase an ovalen Flächen (F6) (5499) | Ja [V] | Kugelbahn auf ovaler Fläche ist keine einfache Kurve; braucht Freiform-Rollkugel | Fusion messen |
| C5 | Fase/Rundung nach modelliertem Gewinde (5312); weiteres Gewinde an Körper mit Gängen, Nachbarn an der Wand (5302); Gewinde an Wand, die glatt in Nachbarn übergeht (Langloch, Oval, gerundete Quaderkante) (5321) | Ja [V] Ablehnungen im Kernel `K/thread_form/` | Beim Zuschneiden der Gänge müssen Nachbarflächen mitwandern, braucht Versatz von Freiform- und ovalen Flächen | Fusion messen (Volumen; „Nachbarn wandern beim Aufmaß mit“ ist gemessen) |
| C6 | Modelliertes Gewinde an Wand mit Aussparung: gerundete Kante Querloch/Wand, geteilte Fläche (5252-5261); mehrere gerundete Nuten mit Fase (5273-5278) | Ja [G] `K/thread_form/trimmed.rs:58` (`CLEAR_SURPLUS = 0.001`), `:76` (`MAX_ROUNDED_SURPLUS = 0.105`) | Zuschnitt bei Rundungen auf Freiformflächen ohne die Wand zu verrücken; Arbeitsgrenze für viele Freiformflächen | Fusion messen (Nutkante gemessen, Fase nicht) |
| C7 | Querloch mit gerundeter oder gefaster Mündung (5377) | Ja [V] Fehlermeldung „treffen 2 Flächen zusammen; unterstützt sind drei“ | Rundung/Fase an einer Ecke mit nur zwei Flächen (Zylinder-Zylinder-Schnittkante) | Fusion messen |
| C8 | Skizze am Körper mit Gängen: Schneiden, Silhouette, Nähte (5380) | Ja [V] | Boolean-Schnitt und Silhouette auf Freiform | Nein |
| C9 | „Aussichtslose Operation an vielen Freiformflächen“, Arbeitsgrenze wächst mit Flächenzahl (5383) | Ja [V] | Frühes Abbrechen oder bessere Schnittsuche in `K/boolean/nurbs_ssi` (`MAX_MARCH_STEPS` `nurbs_ssi/mod.rs:47`) | Nein |
| C10 | Kernel-Schnitte an Gewindeflächen scheitern in 26 von 80 Fällen am Trägerende (5387); kurze Bogenstücke (5388) | Ja [V] | Ursache ungeklärt, Robustheit des Schnitts | Nein |
| C11 | Berührung von innen: Loch berührt Wand, Kernel schneidet nicht (5236) | Ja [V] | Boolean mit Berührung in einer Fläche/Linie | Fusion messen (Verhalten) |
| C12 | M5: Randkurve am Torus ist Näherung (5541) | Ja [V] | Exakter Schnitt Torus–Ebene | Nein |
| C13 | Kegel schräg gestreckt als Freiform (5503); Überlappung ≤ 1e-4 mm (5504); Kegelspitze auf Zylindermantel (5505); extreme Faktoren (5506); sehr flach gedrückte Körper in der Zeichnung (5507) | Ja [V] | Toleranzen und Sonderfälle des Booleans | Nein |
| C14 | Kantenrundung: Tangentiale Berührung gekrümmter Flächen, die keine Nachbarn sind (5442) | Ja [V] | Boolean mit Tangentialberührung | Nein |
| C15 | Rundung oder Fase um eine gekippte Bohrung (5611) | Ja [V] | Fläche ist weder Torus noch Kegel (Freiform) | Fusion messen (ab 8,9 Grad, 5620) |
| C16 | Ovale Zylinder/Kegel als Teilungswerkzeug; „Silhouette geteilt“ an solchen Körpern (5638) | Ja [G] `K/face_ops/parting.rs:555-566`, `cutter.rs:213-214` | Schnitt und Silhouette für ovale Flächen im Kernel | Fusion messen |
| C17 | „Bis“ an Freiformfläche (5241) | Ja [G] `F/hole_target.rs:290-296` | Strahl-NURBS-Schnitt für das Ziel; Torus siehe B4 | Fusion messen |

---
#### D. Nur in Fusion nachzumessen / nur im Fenster zu sehen (kein Programmierauftrag, solange nicht anders gemessen)

| Nr | Punkt (Zeile) | Fusion messen? |
|---|---|---|
| D1 | Schale: Rand an schrägen Nachbarn (5447), Pfeilgriffe (5448), „Abgerundet“ an Kegelspitze (5449) | Rand und Kegelspitze: Schnittstelle (Geometrie). Pfeilgriffe: nur Fenster |
| D2 | Verjüngung nicht gemessen: Winkel ±89°, Rundungen an geneigten Ebenen, Eckrundungen als Kegel, Kante als Werkzeug, beide Kanten fest, Vorgaben beim Öffnen, Tangentenkette lässt Querebenen aus (5561-5567) | Meist Schnittstelle (Entformungs-Feature); die Vorgaben beim Öffnen nur Fenster |
| D3 | Flächen verschieben: „Kopie erstellen“ fehlt, Fenster öffnet immer mit „Körper“, Wechsel „Objekt verschieben“ (5589-5591) | Nur Fenster |
| D4 | Etappe 2 nachzumessen: „Automatisch“ bei Fasen und Extrusionen Symmetrisch/Zwei Seiten, an versetzter Fläche, Oberseite mit Tasche, ab 8,9 Grad, Zapfen mit negativem Abstand (5617-5621) | „Automatisch“ (Q) nur Fenster; die anderen vermutlich Schnittstelle |
| D5 | Gewinde: Quer geteilte Wand, nur eine Hälfte gewählt (5254), Gänge zweier Körper übereinander (5337), Gewinde an Wand mit gefaster Kante (5266), Fase am kosmetischen Gewinde (5267), Startwinkel des Gangs (5332) | Volumen und Startwinkel: Schnittstelle; Gewindelinie: nur Fenster |
| D6 | Fusion-Verhalten: „Schale/Versatz an ovalen Flächen“ (5523), Lotrechte/Tangentialebene an ovalen Flächen (5510), Kopieren je Dokument (5534), „Automatisch“ nach Maßstab/Bewegung (5527-5528) | Ebenen: Schnittstelle. Rest: nur Fenster |
| D7 | Eigene Festlegungen, nicht gemessen (Prüfpunkte Handtest): Drehpunkt nach Abwählen (5460), Marker steht vor dem Schritt (5470), Freie Verschiebung Drehpunkt, Nach OK nichts gewählt (5471-5472), Ausrichten: Fläche auf Linie, Richtung der Kante, Umkehren, Winkel (5478-5482), Fenster „Ausrichten“ (5486-5493), Fenster „Maßstab“ (5514-5520), Schale (5452-5453), Gewinde mit Körper skaliert (5545) | Mit Schnittstelle prüfbar: Ausrichten-Lage und Maßstab-Ergebnis. Rest nur Fenster |

---
#### E. Entschieden („Bewusst anders“ und Festlegungen, nur gezählt, nicht bearbeitet)
- TP 9 „Bewusste Abweichungen“ (5458-5467): 10 Punkte (Analysen in Vorschau ausgeblendet, eine von mehreren Kopien löschen, Drehpunkt, 6-Pixel-Stufe, Griffe bei „Drehpunkt festlegen“, `MAX_ROLE_CHARS` (bestätigt `F/dimensions.rs:36`), Netz-Körper, Menü „Bearbeiten“, „Körper ausschneiden“ bis TP 17, „Suchen“).
- TP 9 Etappe 3: „Kein Radius/Durchmesser/Mittelpunkt“ an ovaler Fläche (5500), „Drehprofil ableiten“ (5502): 2 Punkte.
- TP 13 Verjüngung A1 bis A3 (5556-5558): 3 Punkte. Kernel-Beleg: `K/face_ops/taper.rs:742`, `de.ftl:3373-3377`.
- TP 13 Flächen verschieben A1 bis A3 (5584-5586): 3 Punkte.
- TP 13 Etappe 2 „Bewusst anders“ (5603-5606): 4 Punkte.
- TP 13 Etappe 3 „Bewusst anders“ (5635-5642): 8 Punkte. Freiform und „Neue Komponente“ (bis TP 17) gehören dazu.
- Gewinde mit ausdrücklichem „Abweichung von Fusion“ plus Grund: Material vor der Wand (5280-5296), mehrere Stücke derselben Wand (5316-5320), Flächenbefehle an Körpern mit Gängen (5308-5311) wurde oben unter C1/C5 geführt, weil dort der Grund ein Kernel-Mangel ist: 2 Punkte.
- Weitere als geometrisch richtig bezeichnet: loser Splitter nach schrägem Ende (5299), Rechenzeit der 100 Bohrungen (5396), Zahlen zu Zeichnungsansichten (5349-5358): 3 Punkte.
- Schale „Sehr flache Bögen“ und „Sackbohrung mit Spitze“ stehen schon als erledigt (5440-5441), ebenso Teile der Gesamtprüfung: nicht gezählt.

#### Nicht bearbeitet
Die Zeilen 5721-5745 („Lücken gegen Fusion“ der TP 12 Etappe 5) lagen nicht in deinem Auftrag. Es sind drei offene Punkte (kosmetische Gewindebohrung mit Skizzenpunkt, Kopie am Ende eines anderen modellierten Gewindes, Schritt „Gewinde“ mit Kopie auf dem Original) und fünf davor (5723-5728). Ich habe sie nicht gegen den Code geprüft.

#### Empfehlung für „1 bis 3 abarbeiten“
Die Gruppe A lässt sich in einem Zug erledigen. B1 bis B3 (Überdeckung in `cosmetic_thread.rs`) sind zusammen eine Arbeit. B6 und B7 (Hintergrund-Thread und Miniatur) verbessern die Bedienung am meisten. Alle Punkte der Gruppe C erfordern neue Kernel-Fähigkeiten. Die drei Hauptursachen sind: Versatz von Freiformflächen (C1, C2, C5), ovale Flächen im Teilen und Runden (C4, C16) und Rundungen auf zwei Flächen (C7, C15).

## Teil M: TP 12, Achsen und älterer Bestand

Session PlanoraCAD: Bericht zu allen offenen Punkten (nur gelesen, nichts geändert, gebaut, getestet oder committet). Stand master 615c5e31. Ich habe `graphify query` nicht benutzt und direkt per Grep und Lesen gearbeitet. Komponenten (TP 17) sind weggelassen: je eine Zeile in Etappe 1, 3, 4 und 5.

Kürzel: G = im Code gesehen, V = Vermutung. Pfade sind relativ zu `crates\`.

#### Tabelle

##### Älterer Bestand (offene-punkte.md 5415-5431)

| Nr | Punkt | Heute offen? (Beleg) | Ursache und Stelle | Größe | Fusion-Messung |
|---|---|---|---|---|---|
| A1 | Klick genau auf Dreiecksfuge trifft Fläche dahinter | Ja. `planora-render/src/pick.rs:26-47` (`ray_triangle`) | G: Möller-Trumbore in f32 mit hartem Rand (`u` in 0..=1, `v>=0`, `u+v<=1`). An der Fuge können beide Nachbardreiecke knapp danebenliegen. Fix: kleine Toleranz an den Rändern. `pick_bvh.rs:182` nutzt dieselbe Funktion, daher wirkt es auf alle Fensterwahlen. | klein | nein |
| A2 | „Extrudieren“ bleibt neben „Konstruktionsgeometrie“ offen und nimmt den Klick | Vermutlich schon behoben, nicht sicher. | G: Alle Wege, die ich fand, schließen das andere Fenster: `app.rs:3067-3076` (`do_create` für Extrudieren und Drehen), `app.rs:3347-3361` (`make_room_for_construct` mit `close_view_forms`), `app.rs:4619-4624` (Browser-Anfrage), `workspace.rs:1323-1330` (Bearbeiten), `workspace.rs:1220-1260` (`exclude_pick_modes`). Drehen ist durch `CreateDialog::picks_in_view` (`create_dialog.rs:264`) mitgemeint. V: Der Eintrag ist veraltet. Ein Handtest oder ein Test in `planora-app/tests` fehlt (nur `ucs_dialog.rs`, `axis_dialog.rs` nennen `close_construct_dialog`). | klein (Test oder Streichen) | nein |
| A3 | `slots_may_move` kennt „Drehen“ nicht | Ja. `planora-feature/src/ops.rs:859-869` | G: `parts` kennt nur `Extrude` und `Hole`. `Revolve` fehlt, obwohl `model.rs:1022` (`combine_data`) es kennt. Fix: statt der eigenen Auswahl `combine_data()` nutzen. | klein | nein |
| A4 | Verlorene Vorgabe wird gespeichert | Ja. `planora-app/src/keymap/mod.rs:696-701` (`resolve_stored`), `:1135-1142` (`to_overrides`) | G: Eine ans Plug-in „geliehene“ Werkstaste steht in `plugin_lent`, und `lent_state` lässt die Aktion als Vorgabe gelten. Ändert der Nutzer die Aktion selbst, passt `lent_state_with` nicht mehr, die Leihe entfällt, und `to_overrides` schreibt die Liste ohne die verlorene Taste dauerhaft. Fix: beim Ändern oder Speichern die geliehene Taste mitzählen oder bewusst entscheiden. | klein bis mittel | nein |
| A5 | Frei gewordene Taste erreicht Plug-in erst beim nächsten Anmelden | Ja. `keymap/mod.rs:841-846` (`sync_plugin_commands`) | G: Bricht ab, wenn `plugin_seen == cmds`. `set`, `swap`, `remove`, `reset` und `reset_all` (`:285-360`) setzen `plugin_seen` nicht zurück. Der Vorschlag wird nur in `set_plugin_commands_scoped` (`:642-667`) neu geprüft. Fix: `plugin_seen` in diesen Änderern zurücksetzen. | klein | nein |
| A6 | Kernelmeldungen: Bohrungsflächen mit deutschem Namen | Ja. `planora-kernel/src/blend/topo.rs:282-322` (`role_label`) | G: Der Kernel kennt „Bohrung 3.7 Wand“ nicht. Nur die Feature-Schicht übersetzt es (`planora-feature/src/role_label.rs:31-48`). Die Meldungen aus `blend/build.rs` und `blend/error.rs` rufen die Kernel-Fassung auf (z. B. `build.rs:169,286,712`). Fix: die Bohrungsmarken (`hole_build.rs:408` baut „Bohrung {key} {zone}“) in `topo.rs` mit übersetzen und die `.ftl`-Schlüssel dorthin verlegen. | mittel (kernel, feature, i18n) | nein |
| A7 | Knöpfe springen im Querschnitt-Fenster | Ja. `planora-app/src/section_analysis.rs:571-574` | G: Die Zeile `if let Some(h) = &hint { ui.add_space(4.0); ui.weak(h); }` belegt nur Platz, solange `section_cache.hint()` etwas liefert (Zeile 535). OK und Abbrechen folgen darunter (Zeile 577ff). Fix: immer eine Zeile Höhe reservieren. | klein | nein |

##### Achsen, TP 7 (5058-5070)

| Nr | Punkt | Heute offen? (Beleg) | Ursache und Stelle | Größe | Fusion-Messung |
|---|---|---|---|---|---|
| B1 | „Projizieren“ (P) von Achsen fehlt | Ja. `planora-app/src/sketch_view.rs:3853-3873` | G: Die Art `Project` nimmt nur `picked` und `sketch_curve_under` über `project_target`. Achsen kommen nur über `include_pick` (`sketch_view.rs:3896`ff), also bei „Einbeziehen“ und den Dialogen. Fix: bei `ToolKind::Project` auch die Achstreffer von `include_pick` an `include_into_sketch` geben. V: Das gibt die gleiche Strecke. | mittel | nein, Strecke ist bekannt |
| B2 | Anzeigelänge von Ursprungs- und BKS-Achsen nicht gemessen | Ja. `planora-feature/src/axes.rs:423-436` | G: feste Spannen `ORIGIN_AXIS_SPAN_MM` und `UCS_AXIS_SPAN_MM`. Die „Bildschirmgröße“ ist eine Festlegung. | klein (Zahl ändern) | ja |
| B3 | Ebenengrößen wie Fusion (kleine Quadrate) | Ja. `planora-app/src/state.rs:5253-5262` (`origin_plane_rect`), `:5502-5509` (`plane_rect_anchored`), `planora-feature/src/plane_rect.rs:24-40` | G: Größe ist `max(0,6 mal Diagonale, 25 mm)` für alle Ebenen. | klein bis mittel | ja |
| B4 | Rechteckregel „zwei Ebenen“ ignoriert die Größe der Konstruktionsebene | Ja, ob gewollt ist offen. `planora-feature/src/include.rs:347` (`include_plane_half`), `state.rs:5463-5465` | G: Der Kommentar bei `plane_rect_sized` sagt ausdrücklich, dass die Größe nur die Anzeige ändert, nicht das Rechteck beim Einbeziehen. V: Mit „zwei Ebenen“ ist die Einbeziehen-Regel gemeint. Die Stelle ist mir nicht ganz sicher. | klein | ja |
| B5 | Drehprofil „Achse projizieren“ zieht Konstruktionsachsen nicht ein | Ja. `planora-app/src/state.rs:9640-9641` | G: `AxisRef::Construction(_) => None`, Kommentar „gewollt, TP 5c Task 10“. `IncludeRef::ConstructionAxis` gibt es (`model.rs:187`, `include.rs:372-376`). Fix: `Some(IncludeRef::ConstructionAxis(*id))`. | klein | ja (war „gewollt“, Fusion prüfen) |
| B6 | Browserbaum: Konstruktionsachsen und -punkte nicht als Quelle wählbar | Ja. `planora-app/src/browser.rs:4452-4474` | G: Der Zweig für `is_axis_feature` greift nur bei Richtungswahl, `plane_pick.filter.axes` oder `wants_own_axis`. „Einbeziehen“ und „Auf Fläche projizieren“ (Feld Kurven) sind nicht dabei. Das Ende `deliver(... ConstructionAxis)` ist erreichbar, aber nur über diese Bedingung. Punkte (`:4476-4483`) nur über `plane_pick`. | klein bis mittel | nein |
| B7 | Auf Körperfläche projizierte Achse wird Spline | Ja. `planora-feature/src/surface_project.rs:1087-1139` (Sonderfälle exakt), `:1288-1349` (`fit_piece`) | G: Exakte Linien gibt es nur, wenn das einzige Ziel eine Ebene ist. Eine Achse ist als `Curve::Line` Quelle (`:778-787`). V: Zylinder- und Kegelmantel brauchen eigene Sonderfälle. | mittel | ja (liefert Fusion eine Linie oder einen Spline?) |
| B8 | Schnittkurve nimmt keine Achsen als Quelle | Ja. `surface_project.rs:430-439` | G: Alle Achsen- und Punktquellen geben `None` und damit `ProjectError::Lost`. Die Quelle wird entlang der Skizzennormale ausgezogen. Eine Achse hat keine Skizze. | mittel | ja |
| B9 | Tempo an Freiformkörpern: Netz bei weit hinausragenden Hüllen | Ja, dokumentiert. `planora-feature/src/plane_rect.rs` (`SolidExtents`, `interval`, `include_half` um Zeile 395-420) | G: Gekrümmte Fläche mit Hülle über dem Körperrand wird vernetzt. V: Hülle auf den Flächenrand begrenzen, wie in der Doku vermerkt. | mittel | nein |
| B10 | Jede Modelländerung an der Freiformplatte hält ca. 1 s an | Ja, Ursache nicht untersucht. | V (nicht gesehen): Neuvernetzung oder Neuberechnung der 490 Flächen je Änderung, dazu der Prüfpunkt in `refs.rs:108-132` (`FaceRef::from_face_cached`, `face_probe`). `refs.rs:156-158` sagt, dass dieser Punkt bei Flächen mit hunderten Löchern über 200 ms kostet. Erst ein Profil (Messtest) klärt es. | unklar, erst messen | nein |
| B11 | Klick auf Lochrand: „Der Punkt liegt nicht auf der Fläche“ | Ja. `planora-feature/src/axes.rs:288-330` (`perp_at_point`) | G: Der Klickpunkt `at` kommt aus dem Sehnennetz, liegt also knapp im Loch. `point_in_face_at` liefert `Outside` und die Meldung. V: Sehnenabstand als Toleranz zulassen oder auf den nächsten Randpunkt ziehen. | klein bis mittel | nein |
| B12 | Verdeckte Skizzenlinie fängt den Klick auf die Fläche ab | Ja. `planora-app/src/sketch_view.rs:4149-4187` (`sketch_curve_under`), `:3896-3925` (`include_pick`) | G: Es zählt nur der Bildschirmabstand der Kurve, es gibt keine Tiefenprüfung. `AppState::body_hit_distance` (`state.rs`, um 5600) gibt es schon. Fix: Kurve nur nehmen, wenn kein Körpertreffer davor liegt. Das gilt auch für Projizieren (`:3855-3859`). | klein bis mittel | nein |

##### TP 12 Etappe 1 (5665-5668)

| Nr | Punkt | Heute offen? | Ursache und Stelle | Größe | Fusion-Messung |
|---|---|---|---|---|---|
| C1 | „Flächen, Schritte, Berechnungsart, Bohrungen und Gewinde“ | Erledigt, Eintrag veraltet. | G: Etappen 3 bis 5 haben sie gebaut: `pattern/features.rs` (Schritte, `Compute`), `pattern/faces.rs`, `pattern/threads.rs`. Die nächste Zeile 5667 ist schon durchgestrichen. | nur Doku | nein |
| C2 | Gewindelinien an Kopien (`hole_wall.rs`) | Erledigt (durchgestrichen). | – | – | – |
| C3 | Grenze 900 Exemplare je Körper, keine Gesamtgrenze | Ja. `planora-feature/src/pattern/layout.rs:10` (`MAX_INSTANCES`), `pattern/step.rs:236-241` | G: Geprüft wird nur Anzahl A mal B je Anordnung. Körper, Flächen und Schritte multiplizieren nichts. V: Eine Gesamtgrenze müsste dort ansetzen, wo die Kopien je Körper entstehen (`pattern/bodies.rs`, `features.rs`). | klein bis mittel | ja, falls die Grenze wie in Fusion sein soll |

##### TP 12 Etappe 2 (5675-5690)

| Nr | Punkt | Heute offen? | Ursache und Stelle | Größe | Fusion-Messung |
|---|---|---|---|---|---|
| D1 | Startpunkt (F2): Beschriftung und Wertebereich nur angenommen | Offen. `pattern/step.rs:226-230` (Prüfung 0..=1), `planora-i18n/languages/de.ftl:6282` | G: Annahme „0 bis 1 ab dem näheren Ende“. | klein | ja |
| D2 | Tangentenkette beim Klick auf Pfadkurve | Offen. `planora-app/src/pattern_dialog/path.rs:76-98` (`whole`), `sketch_pattern.rs:721-732` (`sketch_path_chain`) | G: Der Code nimmt die Kette mit. | klein | ja |
| D3 | Maßliste nennt den Pfadabstand „Abstand 1“ | Ja. `planora-app/src/sketch_view.rs:774` (und `sketch_input.rs:131`) | G: Der Pfad nutzt `PatternSlot::Spacing1`, `kind_msg` ordnet ihm unabhängig vom Muster „Abstand 1“ zu. Fix: nach Musterart unterscheiden. | klein | nein |
| D4 | „In Browser suchen“ öffnet bei Ebenen-, Achsen- und Punktkopie „Körper“ statt „Konstruktion“ | Ja. `planora-app/src/history_bar/model.rs:458-468` (`reveal_rows`) | G: Die Zeile ist ein `Pattern` oder `Mirror` und fällt auf `_ => Folder::Bodies`. Fix: bei Konstruktionskopien `Folder::Construction`. | klein | nein |
| D5 | „Umkehren“ von Hand geht beim Zuwählen einer weiteren Kurve verloren | Ja. `pattern_dialog/path.rs:99-102` und `sketch_pattern.rs:736-738` | G: `click` setzt `*self = PathPicks { edges, ..default }` und damit `flip` und `fixed` zurück. Im Skizzenmuster wird `flip` nach jeder Kurve neu bestimmt. | klein | nein |
| D6 | Geschlossener Pfad am Anfang gerundet oder gebrochen löst das Muster auf | Ja. `planora-sketch/src/pattern.rs:1450-1472` (`mend_pattern_paths`) | G: Ändert sich der Pfadanfang, gilt `same == false` und `dissolve`. Die Doku nennt „Annahme“ für Fusion (Kommentar um Zeile 1405). | mittel | ja |

##### TP 12 Etappe 3 (5703-5709)

| Nr | Punkt | Heute offen? | Ursache und Stelle | Größe | Fusion-Messung |
|---|---|---|---|---|---|
| E1 | Fußrundung an halb überstehendem Zapfen: Kern kann Kante nicht, die an der Körperkante endet | Ja. `planora-kernel/src/blend/build.rs:255-295` (`cap_cut`, `three_faces`, Meldung `kernel-blend-cannot-end-on-face`) | V: Die Ecke hat vier statt drei Flächen und fällt aus dem Abschluss. Gleiche Ursache wie F1. | groß (Kernel) | nein (gilt auch ohne Anordnung) |
| E2 | Grenze an Konstruktionsebene auf mitangeordnetem Körper: „Angepasst“ nimmt sie als fest | Nicht nachgemessen, offen. `pattern/features.rs:99-121` (`has_limits`) | V: Die Bewegung der Ebene wird für diesen Fall nicht berücksichtigt. | klein bis mittel | ja |
| E3 | Zwei getrennte Kopien nehmen je anderen Körper auf: Bezüge folgen dem zuletzt verbundenen | Ja, dokumentiert. `pattern/kin.rs:1-66` (`heirs`), `planora-feature/src/combine.rs:1098-1126` (`pin_body_keys_before_edit`) | V: Bezüge werden über Körperkennungen weitergereicht. Bei mehreren Erben gewinnt der letzte. | mittel | ja |
| E4 | Extrusion verbindet zwei Körper: zwei Nähte am Original, Kopie ohne | Ja, vor TP 12 schon so. | V: Zusammenführen gleicher Flächen (`merge_same_faces_at`, `features.rs:949-956`) greift beim Original nicht. | mittel (Kernel) | nein |

##### TP 12 Etappe 4 (5721-5727)

| Nr | Punkt | Heute offen? | Ursache und Stelle | Größe | Fusion-Messung |
|---|---|---|---|---|---|
| F1 | Loch mit gerundetem Rand, Kopie halb über der Körperkante (g5b) | Ja. `blend/build.rs` (`cap_cut`, `check_holes` ab Zeile 702) | V: gleiche Kernelgrenze wie E1. | groß | nein, Fusion-Wert 39234,525 mm³ liegt schon vor |
| F2 | Zapfen mit Fußrundung, nur Höhe der Rundung übrig (k2): „Das Maß ist zu groß“ | Ja. `blend/build.rs:477-501` und `:1056` (`BlendError::TooLarge`) | V: Es bleibt genau ein Stück der Breite null, das als zu groß gilt. Grenzfall mit `<` gegen `<=`. | mittel | nein, Fusion-Wert 56994,74 mm³ liegt vor |
| F3 | Kegelloch, Spitze im Material: Kopie fällt ohne Hinweis weg | Ja. `pattern/features.rs:930-934` (`Err(no_target) => Ok(None)`) und `hole_build.rs` | V: Die Regel der Zapfen (e5b-d) wird auch hier angewendet. Eine Meldung wie `hole-warning-missing` kommt dort nicht an. | klein bis mittel | ja |
| F4 | Browser: Bei unterdrücktem Grundkörper steht eine spätere ausschneidende Extrusion als eigene Zeile unter „Körper“ | Ja. `planora-app/src/browser.rs:984-1008` (`body_rows`) | G: Eine Zeile entfällt nur bei `idle && elsewhere()` oder bei `copies()` (Anordnung und Spiegelung). Eine Extrusion ohne Ziel zählt weder als `idle && elsewhere` noch als Kopie. | klein | nein |
| F5 | Gewählte Fläche wird später geteilt: nur noch ein Stück gefunden | Ja. `pattern/faces.rs:161-176` (`picked`), `refs.rs:159-177` (`find_face`) | V: Die Fläche wird über die Marke gefunden, und eine Teilung erzeugt mehrere Stücke mit derselben Marke. In den Proben war das Ergebnis trotzdem richtig. | klein bis mittel | nein |

##### TP 12 Etappe 5 (5741-5745)

| Nr | Punkt | Heute offen? | Ursache und Stelle | Größe | Fusion-Messung |
|---|---|---|---|---|---|
| G1 | Kosmetische Gewindebohrung, Skizzenpunkt neben dem Körper: Loch da, Gewindelinie fehlt | Ja. `planora-feature/src/cosmetic_thread.rs:301-318` (`hole_threads`) | G: `drills(doc, kernel, h, ...)` kennt nur die Bohrungen des Originals. Ein Exemplar, das erst die Kopie trifft, hat keinen Eintrag. | mittel | nein, modelliert stimmt es |
| G2 | Kopie endet genau am Ende eines anderen modellierten Gewindes oder deckt eines gleicher Größe nur teilweise | Ja. `pattern/threads.rs:217-258` (`is_tapped`, `is_bored`), Meldung `pattern-error-thread-meets` (`de.ftl:6219`) | V: Kernel-Boolesche Operation kann Berührung mit exakt passenden Schraubenflächen nicht. | groß (Kernel) | nein |
| G3 | Modellierter Schritt „Gewinde“, dessen Kopie genau auf dem Original liegt: nicht erkannt, kann Fehler melden | Ja, nicht gemessen. `pattern/threads.rs:410` (`thread_step`) | V: Der Fall „Kopie auf dem Original“ ist nur für Bohrungen behandelt (y1, y2). | klein bis mittel | ja |

#### Bündelung

1. Treffer und Wahl in der Ansicht: A1 (`pick.rs`), B11 (`axes.rs`), B12 (`sketch_view.rs`). Dieselbe Sorte Randtoleranz bei Klicks, klein, ohne Fusion-Messung. Gut als ein Paket zu beheben.
2. Achsen als Quelle: B1, B5, B6, B8 und B7 (`sketch_view.rs`, `state.rs:9640`, `browser.rs:4452`, `surface_project.rs`). B1, B5 und B6 sind klein und gehören zusammen. B7 und B8 zuerst in Fusion messen.
3. Anzeigegrößen: B2, B3, B4 (`axes.rs`, `plane_rect.rs`, `state.rs`, `include.rs`). Eine einzige Fusion-Messung (Ebenen- und Achsgrößen) deckt alle drei ab.
4. Tempo: B9 und B10 (`plane_rect.rs`, `refs.rs`). Erst messen (Profil), dann entscheiden.
5. Kernel-Rundung an der Körperkante: E1, F1, F2. Dazu auch E4 und G2 als weitere Kernelgrenzen, aber mit anderer Stelle. E1 und F1 haben sehr wahrscheinlich dieselbe Ursache in `blend/build.rs`, `cap_cut`. Groß und riskant, deshalb nicht in das Release-Paket.
6. Muster-Pfad und Skizzenmuster: D1, D2, D3, D5, D6 (`pattern_dialog/path.rs`, `sketch_pattern.rs`, `planora-sketch/src/pattern.rs`, `sketch_view.rs:774`). D3 und D5 sind klein. D1, D2 und D6 brauchen vorher Fusion.
7. Browser-Zeilen: D4 und F4 (`history_bar/model.rs`, `browser.rs`). Beide klein, ohne Messung.
8. Tastenbelegung: A4 und A5 (`keymap/mod.rs`). Beide klein, eine Datei.
9. Bezüge und Körperkennungen: A3 und E3 (`ops.rs`, `combine.rs`, `pattern/kin.rs`). A3 ist ein Einzeiler.
10. Gewinde und Kopien: G1, G3 (`cosmetic_thread.rs`, `pattern/threads.rs`). G1 und G3 nach G2 oder davor, weil es dieselben Dateien sind.
11. Muster-Schritte, stille Kopien: F3, F5, E2 (`pattern/features.rs`, `pattern/faces.rs`). E2 und F3 brauchen Fusion.
12. Sprache und Fenster: A6 (Kernel-Rollenmarken, mittel), A7 (Querschnitt, klein). A2 zuerst per Test prüfen, vermutlich nur noch Doku streichen.
13. Gesamtgrenze: C3 (`pattern/step.rs`), klein, braucht aber eine Fusion-Zahl, wenn sie gleich sein soll.
14. Nur Doku: C1 (veraltet), A2 (vermutlich veraltet).

Fusion-Messung vorher nötig: B2, B3, B4, B5 (nur Bestätigung), B7, B8, C3, D1, D2, D6, E2, E3, F3, G3. Ohne Messung machbar: A1, A3 bis A7, B1, B6, B9 bis B12, D3, D4, D5, F4, F5, G1.

Grobe Reihenfolge für das nächste Release (kleine, risikoarme Pakete zuerst): 1, 7, 8, A3, A7, B1/B5/B6, D3/D5. Danach die Pakete mit Messung. Kernel (5) zuletzt.

## Teil O: Ältere Abschnitte, Handtests, Entscheidungen, Release

### Offene Punkte PlanoraCAD, Stand master 615c5e31 (28.12.2026)

**Wie geprüft:** Ich habe nur gelesen: Text, Code, Git und GitHub-Läufe. Nichts gebaut, keine Tests, kein Fusion-Vergleich. Lange Abschnitte habe ich über Überschriften, Stichwortsuche und automatische Kurzfassungen durchgesehen und nur wichtige Stellen im Wortlaut gelesen. Am dünnsten geprüft ist 2023-3340 (Skizzen 1-12).
- „Code“ = am Code gesehen.
- „Text“ = steht so in der Datei, am Code nicht geprüft.
- Größen sind meine Schätzung.
- „OP“ = `docs/superpowers/offene-punkte.md`.

#### Das Wichtigste
1. **Sicherer Fehler, klein:** Die Höhe von 3D-Skizzenkurven geht an vier Stellen verloren (A1).
2. **Größte belegte Lücke gegen Fusion:** Verrunden an Schnittkanten zwischen zwei runden Flächen (A2).
3. **README.en.md kennt dev.10 noch nicht.** README.md und CHANGELOG sind weiter.
4. **Zweig `fix/plugins-kleinpunkte`:** 4 Commits vom 24.11. fehlen in master (`git cherry`: alle „+“). Entscheiden: übernehmen oder verwerfen.
5. **Linux-Start im Fenster und eine echte fremde STEP-Datei:** Für beides fand ich keinen Beleg.
6. **337 Commits nicht gepusht.** `origin/master` steht auf be90196a, `Cargo.toml` auf 0.0.2-dev.9.

#### A. Fehler und Lücken

##### A-I. Am Code bestätigt
| Nr | Punkt | Stelle | Größe |
|---|---|---|---|
| A1 | 3D-Skizzenkurven landen auf z = 0: Kreismitte bei „Punkt in der Mitte“, Ebene und Achse an einer Skizzenlinie, Kreis/Bogen/Spline als Pfad. Linien im Pfad sind schon richtig (`point_xyz`). Der Pfad-Teil sitzt jetzt in planora-sketch, nicht mehr in `planes.rs` ~1434. Dazu je ein Test mit z ≠ 0. OP 4752 | `planora-feature/src/points.rs:310`, `planes.rs:610`, `axes.rs:384`; `planora-sketch/src/path.rs:431-459` | klein |
| A2 | Verrunden r = 1 an Schnittkanten: Fusion schafft die Fälle 8, 9, 10, 11, 13, wir lehnen ab. Grund bei 8-11: Ecke mit nur zwei Flächen an der Naht. Zielwerte OP 4688-4692. Querbohrungskante (OP 4623) hängt daran | `planora-kernel/src/blend/build.rs:103` | groß |
| A3 | Formel oder Parameter treibt ein Versatzmaß: Die Vorlage wandert mit. Halten gibt es nur beim direkten Ändern (`solve_holding` fehlt in planora-feature). OP 2190, 2232 | `planora-app/src/sketch_state.rs:3302` | mittel |
| A4 | Winkelgriff der Ebene: keine 5°-Sperre, Treffer hinter der Kamera zählen, springt bei flachem Blick. OP 4811 | `planora-app/src/plane_grip.rs:149` | klein |
| A5 | „Drehen“ wählt die erste Skizzenlinie als Achse vor. Fusion lässt das Feld laut Handtest vermutlich leer (nicht gemessen). OP 4599 | `planora-app/src/revolve_dialog.rs:157,172,1113` | klein, erst messen |
| A6 | Plug-in `model.interference` rechnet mit einfachem `boolean`: passgenaue Teile melden Fehler, ein laufender Schritt ist nicht abbrechbar. OP 4216 | `planora-app/src/plugin_model.rs:796` | klein bis mittel |
| A7 | „Projizieren“ (P) nimmt keine Konstruktionspunkte und Körperecken (kein eigener Fall in `CopySource`). Braucht ein neues Dateiformat. OP 4744 | `planora-feature/src/model.rs:104` | mittel |
| A8 | „Drehpunkt festlegen/zurücksetzen“ fehlt im Markierungsmenü. „Um Punkt drehen“ ist laut Text nicht gebaut. OP 1868, 4938 | `planora-app/src/marking_menu/list.rs:8,439` | mittel |
| A9 | Zeichnung: Tasten C, M, P, T (Mittelpunktmarke, Verschieben, Projizierte Ansicht, Text) nicht belegt; dort fand ich nur D und B. Ob die Befehle dahinter fehlen: nicht geprüft. OP 1867 | `planora-app/src/keymap/defaults.rs:632-634` | mittel bis groß |
| A10 | Keine Größengrenze vor dem Lesen von Projektdateien. OP 1599 | `planora-project/src/docstore.rs:335,385,593,604,617,939` | klein |
| A11 | Leinwand ohne Mipmaps: Moiré bei großen Bildern. OP 2835 | `planora-render/src/canvas.rs:379` | klein bis mittel |
| A12 | Hinweis „Entformschräge“ nennt nur Ebenen und Achsen im Ordner „Ursprung“, Konstruktionsachsen gehen laut Handtest auch. OP 4601 | `planora-i18n/languages/de.ftl:5538` | klein |

##### A-II. Nur Text, am Code nicht geprüft
**Klein:**
- 4602: Entformungsprofil lehnt Teildrehkörper (90°) ab.
- 4434: Schnittkappen entstehen ohne Fehlerbereich; auf unbekanntem Treiber Absturz mitten in der Sitzung.
- 4273: Paniken in rayon-Fäden umgehen `expected_panics`.
- 4837: Ursprungsachsen in Auswahlsätzen still übersprungen.
- 4836: Körperecke im Auswahlsatz kann nach Neuberechnung kippen.
- 4720: „Entlang Pfad“ setzt den Wert beim Wechsel Proportional/Absolut auf 0.
- 1595: „Bearbeiten …“ bei STEP-Körpern ohne Wirkung.
- 2801: Esc beim Griffziehen schließt das Einfügen-Fenster.

**Mittel:**
- 4444: Auge wirkt nicht auf „Automatisch auswählen“ (Fusion schon).
- 1830: Export enthält ausgeblendete Körper; Körper hinter dem Marker fehlen; kein Hinweis.
- 4831: Klicken und Halten (Überlappungsmenü).
- 4832: gemischte Auswahl löschen.
- 2804: DXF mit 500 gerundeten Stücken, 11 s beim Einfügen, 17 s je Zug.
- 4505: gekrümmte tangentiale Berührungen bleiben ein Fehler.
- 5079-5116: fehlende Gewindegrößen und Senkmaße (M14, M18, M22, ab M27, Zoll über 1").

**Groß oder fester Teil eines späteren TP:**
- Flächen extrudieren (4448).
- Komponenten und ihre Filter (TP 17/18).
- Exakte Prädikate, Arena-IDs, Validator nach Spec §7, benannte Toleranzen (17-22).

**Nur in Fusion nachmessen:** 3232-3248 (15 Punkte Skizzen 11b), 3341-3376, 4700-4720, 4730-4734, 4866-4919, 4929-4950, 5011, 5058 ff. (andere).

#### B. Offene Handtests
`tools/fern-test.ps1` läuft minimiert, nimmt keine echten Eingaben an und zeigt abgedockte Fenster nicht im Bild. Abdocken, Installer und Zwischenablage nach außen gehen damit also nicht.

##### Plug-ins (OP 4140-4151)
Etappe 2, 5, 6 und 7 sowie der Katalog gegen echtes GitHub (21.11.) sind laut Vault bestanden. Offen ist nur, was die „Restpunkte“ danach geändert haben:
| Prüfschritt | Weg |
|---|---|
| Plug-in-Werkzeug starten, Esc: erst Werkzeug weg, dann Fenster. Strg+Z: erster Druck bricht nur ab, zweiter nimmt zurück | fern |
| Plug-in-Dialog schmal ziehen (Umbruch), Einheit mm/Zoll bei offenem Dialog umstellen | fern |
| F6-Leihe: Taste an Plug-in verleihen, Übersicht und Leistensymbole ansehen | fern |
| SVG-Symbole in Leiste, Baum, Zeichenfläche, Katalog | fern (Katalog braucht Netz) |
| Körper löschen, „Rückgängig“ in der Statuszeile innerhalb und nach 5 s (3799) | fern |
| Messen gegen Fusion (E2-110, 115, 122-124, 136) | fern, dazu Fusion |
| Umschalter des Arbeitsbereichs: Rechtsklick „Abdocken“ | echte Maus |
| `beispiel-flaeche`: Doppelklick, beide Flächen, 2000 Elemente, Ziehen (3706) | Bedienung fern, Abdocken echte Maus |
| Katalog: Hallo auf 0.2.0 aktualisieren | Update nach dev.6 im Vault als offen notiert, späteres Ergebnis nicht gefunden |
| Kopieren/Einfügen unter Ubuntu-Wayland (3602) | echtes Ubuntu |
| `cargo install --git` (E7-026) | erst nach Push |

##### Fenster abdocken (OP 2866-2888)
Am 14.11. bestanden: 3, 4, 5, 6, 8, 10 (Rest der Zeile 2887 nicht im Wortlaut gelesen). Offen, alle mit echter Maus:
- **1:** „Extrudieren“ abdocken, Wert ändern: Vorschau und Griffe im Hauptfenster ziehen sofort nach.
- **7:** Monitor auf 125 %: Lage und Größe bleiben nach dem Abdocken gleich. **Zweiter Monitor sinnvoll, ändert die Windows-Anzeige.**
- **9:** Alt+Tab findet das Fenster.
- **11:** Dialog aus abgedocktem Dialog öffnen und schließen.
- **13:** Tab bei der Skizzenbemaßung im Hauptfenster.
- **15:** Hell und Dunkel.
- **16:** WSLg: abdocken, ziehen, andocken.

##### Installer und Update (alle: echter Installer)
- Hell-Modus, „Für alle Benutzer“ mit Admin-Abfrage, Ordnerdialog, Rückfall, englische Fassung.
- Update aus dem echten dev.8/dev.9 über GitHub, Installation mit dem auf GitHub gebauten Installer, SmartScreen. In der dev.9-Notiz als ungeprüft notiert.
- Lokal bestanden (23.12.): Neuinstallation, Deinstallation, Update dev.8 → dev.9 über lokale Quelle.

##### Weitere
- App schließen, während die Analyse-Pipeline kalt baut, Windows und WSL (4396): Fernstart hilft, Pipeline-Cache muss leer sein.
- Programmstart unter DX12 und OpenGL (4436): fern vermutlich möglich, nicht geprüft.
- BKS in beiden Projektionen (4810): Der Handtest in 4812 (22.12.) deckt beide ab. Vermutlich erledigt.
- Skizzen 10 (2970-2978): Punkt 1 laut Handtest 15.11. weitgehend bestanden, Rest nicht geprüft. Fern möglich außer Punkt 6.
- Skizzen 12, Handtest 3 (3341-3376): kein Ergebnis gefunden; braucht Fusion daneben.

#### C. Entscheidungen für Dennis
| Thema | Stand | Vorschlag |
|---|---|---|
| SVG-Positivliste, Grenzen (4146) | laut Text umgesetzt | bestätigen, nur bei Bedarf erweitern |
| Strg+Z bricht zuerst ab (4147) | laut Text umgesetzt | bestätigen nach Handtest |
| K-004 keine Signaturprüfung | Projektregel, Prüfsumme bleibt | so lassen |
| E2-005/006 Feld ohne Kreuz, Profile nicht hell | nicht geprüft | an Fusion angleichen |
| E2-008 64 statt 256 MiB | Code: `services.rs:29` = 64 MiB | 64 lassen, Spec anpassen |
| E2-011, E2-021, E2-029, E2-054 (UTC) | nicht geprüft | so lassen, in der Plug-in-Doku nennen |
| E2-043/060/066 Griffe ohne Fang, 70 px | nicht geprüft | mit Griff-Nacharbeit angleichen |
| E2-063/065 Fase, Rundungsgriff | seit `fix/fusion-reste` gebaut (3512) | schließen |
| E2-118 Strg-Fang | in TP 10 nachgebessert | schließen |
| E3-002, E3-035, E4-027, E6-014 | nicht geprüft | E3-035 und E6-014 in Fusion ansehen, Rest lassen |
| E7-021 crates.io | `publish` kommt aus dem Workspace-Wert (nicht nachgesehen) | bis zur Beta zu lassen |
| Hallo 0.3.0 (Schnittstelle 1.1) | Katalog hat 0.2.0, lädt weiter | nach dev.10, dazu `katalog-3` |
| Markenrecherche (6) | nicht gemacht | vor der Beta |
| Moiré bei Leinwänden (2835) | siehe A11 | mit Mipmaps beheben |
| Export ausgeblendeter Körper (1830) | siehe A-II | in Fusion messen, mindestens Hinweis |
| Festlegungen Achsstrecken (5045-5056) | umgesetzt | bestätigen |

#### D. Linux und STEP
**Linux, belegt:** Volle Testläufe in WSL (zuletzt für TP 12 laut Sitzungsmeldung), CI auf Ubuntu grün für dev.9 (756d6069), Rendern über llvmpipe.
**Linux, fehlt:** Ich fand keine Notiz über einen echten Start mit Fenster. Mindestprüfung unter WSLg: Start, Quader, Speichern, Öffnen, Dateidialog, abdocken, Beenden. Auf echtem Ubuntu: Wayland-Zwischenablage und Bauanleitung im README. `fern-test.ps1` ist ein Windows-Skript.

**STEP, belegt:** Import eigener und handgeschriebener Dateien, auch grobe und nahtlose Torusflächen (Handtest 31.10.: 3/3, 4/4, 7/7). Fusion hat 11 unserer Exporte geöffnet (14.10.). Grenzen im Code: 200 MiB, 50 Körper, 20 000 Flächen, 5 Mio. Einträge (`planora-step/src/read/error.rs:8-14`).
**STEP, fehlt:** Keine Datei eines anderen Programms gelesen (OP 1587, 1655). In `tests/data` und per Suche nach FreeCAD-, Fusion- oder Open-CASCADE-Köpfen keine gefunden. Prüfschritt: Welle mit gerundeter Kante, Rohrbogen und kleine Baugruppe aus Fusion exportieren, dazu eine FreeCAD-Datei; Körperzahl und Volumen vergleichen. Import fern möglich. Dateien nicht ins Repo (Lizenz).

#### E. Was dev.10 außer Code braucht
1. **Version:** `tools\release.ps1 -NewVersion 0.0.2-dev.10` (zieht auch `sdk/`, `plugins/` und Plug-in-Pakete nach).
2. **CHANGELOG:** Abschnitt dev.10 ist da, bis Format 53, 47 ist jetzt genannt. A-Korrekturen ergänzen.
3. **README.md:** Zeile 37 nennt noch dev.9; die Funktionsliste enthält Bohrung und Gewinde schon.
4. **README.en.md:** Bohrung, Gewinde, Schale fehlen; Formathinweis (Zeile 235) endet bei 43.
5. **Volle Läufe:** `tools\pruefung.ps1`, danach `-Linux`. GPU-Tests zusätzlich mit `WGPU_BACKEND=dx12` und `WGPU_FORCE_FALLBACK_ADAPTER=1` (Merker aus dev.9).
6. **Push und CI:** `gh workflow run ci.yml --ref <Zweig>`, muss für genau den Commit grün sein. Optional Trockenlauf von `release.yml`.
7. **Handtest:** Installer dev.10, Update dev.9 → dev.10, dev.9 lehnt neue Formate mit Meldung ab. `dist/` ist vom 15.11., neu bauen.
8. **Tag** `v0.0.2-dev.10`: startet `release.yml` (Version = Tag, Changelog, `cargo deny`, Installer, Prüfsumme, PDB, Lizenzen).
9. **Wiki:** Entwurf fertig für Schale, Flächen direkt ändern, Teilen, Kombinieren. Ohne Entwurf laut Notiz: Bohrung, Gewinde, Verschieben/Kopieren, Ausrichten, Maßstab, Körper kopieren, Entfernen. Im Entwurf nicht enthalten: modellierte Gewinde, Verjüngung, Anordnen, Spiegeln. Falsch im Wiki: „Drücken/Ziehen ist grau“ (`selecting.md`, `faq.md`, de und en). Formate 44-53, `index.md`, `gen_planoracad.py`.
10. **Bilder:** Liste fehlender und veralteter Bilder in `2026-12-23 Doku fuer 0.0.2-dev.9.md`.

Bibliotheken: `deps-check` war heute rot, einzige Sicherheitsmeldung ist RUSTSEC-2026-0724 (zbus). In der lokalen `deny.toml` seit 27.12. angenommen; GitHub prüft noch den alten Stand. 101 verträgliche Updates für das Programm stehen bereit, nicht nötig für dev.10.

Dennis' Wort brauchen: Handtests, Push, CI-Start, Tag, Upload von Wiki und Website, Löschen von Zweigen.

#### F. Erledigt oder veraltet
**Zählung per Skript** (OP 1-5057 und 5071-5223): 443 Zeilen tragen schon ein Zeichen für erledigt (~~, „erledigt“, [x], „Ersetzt durch“), auch gemischte Zeilen. 209 Kästchen sind noch `[ ]`, viele davon alte Handlisten.

**Zusätzlich als erledigt markieren (15 Stellen, belegt):**
- 65 und 4267: Extrudieren-Felder, seit TP 5a gebaut (`extrude_options.rs`)
- 1865 und 1866: Kopieren/Einfügen für Körper (CHANGELOG dev.10) und D belegt; Strg+Umschalt+S im Keymap-Ordner nicht gefunden, bleibt offen
- 3399: Radiusgriff, siehe 3512
- 3441 und 3444: GitHub und Katalog, Handtest 21.11.
- 3791, 3840, 3865: Handtests der Etappen bestanden (Etappe 4 über die Läufe 27./28.11., Zuordnung nicht im Wortlaut geprüft)
- 3839: Hallo 0.2.0 läuft mit Schnittstelle 1.0
- 4633 und 4636: Nachtest 4a am 19.12. bestanden
- 4724: Esc schließt nur die Liste (CHANGELOG dev.10)
- 4160: Gesamtprüfung und Merge der Restpunkte am 2.12.
- Roadmap Zeile 78: `detach.rs` ist aufgeteilt (`detach/`, 10 Dateien)

**Wahrscheinlich veraltet, vor dem Markieren prüfen:**
- 1281: Längsschnitt durch gerundete Bohrung. `section_cone.rs:661` schneidet einen allgemeinen Torus, der genaue Fall ist nicht getestet.
- 107: Würfel kippt die Skizzenansicht.
- 1376-1409, 1467-1512, 1618-1650, 1707-1719, 1769-1783, 1837-1846: Handlisten vom Oktober. Als Block schließen oder auf eine kurze Liste kürzen, Entscheidung von Dennis.

**Roadmap (Vault):** Zeile 50 (137 Commits, Stand 24.11.) und die egui-Angabe in Zeile 52 sind veraltet.

#### Vorschlag zur Reihenfolge
1. A1, A4, A6, A10, A12 (klein, sicher).
2. README.en.md und `fix/plugins-kleinpunkte` klären.
3. Ferngesteuerte Plug-in-Tests, fremde STEP-Datei, WSLg-Start.
4. A2 und A3 als eigene Aufgaben, wenn sie noch in dev.10 sollen.
5. Release nach E.
