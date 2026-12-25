# TP 11 Etappe 1: Bohrung an Fusion angleichen

**Ziel:** Die 12 Abweichungen aus dem Handtest vom 24.12.2026 beheben (`docs/superpowers/offene-punkte.md`,
Abschnitt „Handtest mit Fusion am 24.12.2026“). Freigabe von Dennis: „Ja, angleichen“.

**Spec:** `docs/superpowers/specs/2026-12-23-tp11-bohrung-gewinde-design.md`. Wo Messwerte hier der Spec
widersprechen, gelten die Messwerte; die Spec wird in derselben Aufgabe angepasst.

## Für alle Aufgaben

- Texte nur über `tr!`/`msg!`, Schlüssel in de und en; ungenutzte Schlüssel entfernen. Kommentare deutsch.
- Alte Dateien (Format bis 43) bleiben bytegleich. Format 45 ist nie erschienen und darf sich ändern.
- Test zuerst, dann Code. Neue Testdatei: `python tools/bundle-tests.py`.
- Prüfen: `cargo fmt -p <crate> -- --check`, `cargo clippy -p <crate> --all-targets -- -D warnings`,
  `cargo nextest run -p <crate> -E 'test(/hole|thread/)'`, am Ende einmal die ganze Suite der geänderten
  Crates. Lange Läufe im Hintergrund.
- Keine App starten, keine Maus, kein Fusion. Kein `git stash`, kein Push, kein Merge.

## Aufgabe 1: Rechnung (`planora-feature`, `planora-project`)

**Messwerte „Bis“** (Bohrung nach unten, Werte in mm, Start z = 60):

| Ziel | Bohrung | Ergebnis in Fusion |
|---|---|---|
| Ebene parallel, z 20 | Ø 8, 118° | Schulter z 20, Kegel bis 17,597 |
| Ebene schräg (z = 40 − y/2), Achse bei 25 | Ø 8, 118° und 180° | Wand bis 23,0, Boden eben von 23,0 bis 27,0, kein Kegel |
| dieselbe, zyl. Senkung 12 × 30 | Ø 6 | Senkung ganz (bis z 30), Loch bis zur Schräge 23,5 bis 26,5 |
| dieselbe, Achse bei 34, zyl. Senkung 12 × 30 | Ø 6 | nur die ganze Senkung mit ebenem Boden z 30 |
| dieselbe, kon. Senkung 12, 90° | Ø 6 | Senkung ganz, Loch bis zur Schräge |
| Zylinder r 20, Achse y, von außen, mittig (Scheitel z 10) | Ø 8, 118° | Boden ist Zylinderfläche von 9,596 bis 10,0 |
| derselbe, 10 neben der Mitte | Ø 8 | Boden 4,283 bis 9,079 |
| Zylinder r 55, Start innen, Austritt z 25 | Ø 8 | Boden 25,0 bis 25,146 |
| Zylinder r 20, Bohrung nur teilweise darüber | Ø 8 | Fehler „kein Zielkörper“ |

- [ ] Ist das Ziel eine Ebene senkrecht zur Bohrachse oder ein Punkt, bleibt es wie bisher: Schulter am
      Ziel, Spitze dazu. (Toleranz wie `SAME_SLOPE`.)
- [ ] Sonst endet das Bohrloch genau an der Zielfläche: Der Boden folgt ihr, ohne Spitze. Die Senkung wird
      nie gekürzt. Ebenen gelten unbegrenzt, auch wenn die Bohrung neben der Fläche liegt.
- [ ] Trifft nicht das ganze Loch die Zielfläche, ist das ein Fehler mit Grund (neuer Text).
- [ ] Der Boden bekommt einen festen Flächennamen nach den vorhandenen Regeln (`zone_role`).
- [ ] Gewinde bei schrägem Ziel: Die verfügbare Tiefe zählt bis zur flachsten Stelle des Bodens.
- [ ] `HoleExtent::To` verliert `offset` (Fusion hat dort keinen Versatz): Modell, Formeln, Parameter,
      Datei, Eigenschaften, Meldung `hole-error-target-offset`, Tests, Doku. „Richtung umkehren“ wirkt bei
      „Bis“ nicht. „Form anpassen“ gibt es nicht: Bei Ebenen verhält sich unsere Bohrung wie Fusion mit der
      Vorgabe „aus“.
- [ ] Tests mit allen Zeilen der Tabelle (Flächenarten und z-Bereiche auf 0,01 mm), auch auf dem Volumen,
      und auch mit gekippter Bohrachse.

**Größenvorschlag:** Neue Funktion neben `suggest` in `thread_library`: Für die Bohrung zählt der mittlere
Kerndurchmesser (Mitte des Toleranzfelds, wie in `dims`) des Regelgewindes je Größe; bei Gleichstand die
kleinere Größe. Ø 10 → M12, Ø 20 → M22, Ø 8,5 → M10. Fehlt eine Größe in unserer Bibliothek (M2,3), gilt
die nächste vorhandene. `suggest` (Nenndurchmesser) bleibt für den Befehl „Gewinde“ in Etappe 2.

## Aufgabe 2: Fenster „Bohrung“ (`planora-app`)

- [ ] „Bis“: Felder „Versatz“ und „Richtung umkehren“ ausblenden.
- [ ] „Alle“: „Bohrungspunkt“ und „Winkel der Spitze“ ausblenden statt grau.
- [ ] Ist noch keine Fläche gewählt, stellt ein Klick auf einen Skizzenpunkt auf „Aus Skizze“ und wählt
      ihn. Ist bei „Aus Skizze“ noch kein Punkt gewählt, stellt ein Klick auf eine Fläche auf „An Punkt“.
      Ist die Fläche schon gewählt, bleibt der Skizzenpunkt ein Punktbezug wie bisher.
- [ ] „Gewinde“ schlägt bei jedem Wechsel von „Einfach“ die Größe nach dem Kerndurchmesser vor. Zurück auf
      „Einfach“ übernimmt den Kerndurchmesser als Durchmesser. „Volle Länge“ ist die Vorgabe.
- [ ] „Durchgang“ beginnt mit der kleinsten Größe der Norm, ohne Vorschlag; danach bleibt die im Fenster
      gewählte Größe. Durchmesser, Senkdurchmesser, Senktiefe und Senkwinkel sind grau und zeigen die
      Normmaße. Kein Durchmessergriff.
- [ ] Die Schraubenliste richtet sich nach dem Bohrungstyp: einfach alle; zylindrische Senkung ohne
      Senkschraube, Vorgabe Zylinderschraube; konische Senkung nur Senkschraube. Passt die Schraube nach dem
      Umschalten nicht mehr, kommt die Vorgabe.
- [ ] Startmaße der Senkung bei „Einfach“ und „Gewinde“: Durchmesser 1,1 × Bohrungsdurchmesser; zylindrisch
      Tiefe 1 mm; konisch 90°.
- [ ] Abstände zu Bezugskanten und mit dem Griff gesetzte Werte werden in der Anzeigeeinheit auf mindestens
      0,001 mm genau gerundet (Nachkommastellen: mm 3, cm 4, Zoll 5, m 6), und der gespeicherte Wert ist der
      gezeigte.
- [ ] Klick auf einen neuen Punkt der Fläche: Die Abstände werden positiv neu gemessen, die Seite ist die des
      Klicks. Ein danach eingetippter positiver Wert zählt zur selben Seite.

## Aufgabe 3: Startwerte und Ansicht (`planora-app`)

- [ ] Startwerte für Tiefe und Durchmesser aus dem Ausschnitt: S ist die kleinere sichtbare Kantenlänge der
      Ansicht (mm) in der Entfernung des Blickziels, w = 0,15 · S, gerundet auf die Schrittweite
      10^⌊log10(w/2)⌋. Prüfwerte: S 121,7 → 18; S 243,4 → 40. Tiefe und Durchmesser bekommen denselben Wert.
      Die Regel ist aus zwei Messungen genähert; das steht so in `offene-punkte.md`.
- [ ] „Zuletzt benutzt“ gilt nach OK für alle Tabs bis zum Programmende, nicht je Tab, und hat Vorrang vor
      dem Ausschnitt. Abbrechen merkt nichts.
- [ ] Einzelne Skizzenpunkte (nicht Endpunkte und Mittelpunkte von Kurven) fertiger Skizzen sind in der
      Ansicht dauerhaft zu sehen, von Körpern verdeckt, und folgen den Schaltern in `SketchDisplay`. Der
      Zwischenspeicher `finished_cache.rs` bleibt gültig.
- [ ] Esc bei offener Auswahlliste schließt nur die Liste. Gilt für alle Dialoge; Lösung an einer Stelle.

## Aufgabe 4: Doku

- [ ] `offene-punkte.md`: Der Abschnitt zum Handtest führt nur noch, was offen oder genähert ist. Spec,
      `docs/funktionen.md` und Changelog stimmen mit dem neuen Verhalten.
