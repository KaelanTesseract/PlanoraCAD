# TP 12 Muster und Spiegeln im Modell: Entwurf

Stand 2026-12-26, von Dennis freigegeben (mit Anordnung auf Pfad in der Skizze). Grundlage: `2026-12-26-tp12-muster-messung.md` (unten „Messung“).

## 1. Ziel

Rechteckige Anordnung, Runde Anordnung, Anordnung auf Pfad und Spiegeln im Modell, wie in Fusion, für Körper, Features, Flächen und Konstruktionsgeometrie. Einzelne Exemplare lassen sich abwählen.

**Nicht dabei:** Komponenten (TP 17), Geometrische Anordnung (Design Extension), Flächenkörper und ihre Heft-Toleranz (gibt es noch nicht), Netzkörper.

**Darf nicht passieren:** Alte Dateien ändern sich; ein späterer Schritt springt still auf ein anderes Exemplar, wenn sich die Anzahl ändert.

## 2. Lösungswege

| Weg | Dafür | Dagegen |
|---|---|---|
| **A Ein Schritt „Anordnung“, drei echte Rechenarten (empfohlen)** | Verhalten wie gemessen, auch dort, wo die Arten sich unterscheiden | „Optimiert“ braucht neue Kernel-Arbeit |
| B Ein Schritt, intern immer „Angepasst“ | schnell gebaut | Zapfen am Rand und späteres Loch falsch, drei Knöpfe ohne Unterschied |
| C Kopien als versteckte Schritte in der Zeitleiste | kaum neue Rechnung | Zeitleiste, Rückgängig und Bezüge würden kompliziert, nicht wie Fusion |

Empfehlung A. Körper kommen zuerst, weil sie am meisten bringen und am wenigsten Risiko haben.

## 3. Fenster

Eine Fensterklasse für die drei Anordnungen mit umschaltbarem **Typ**, eine für Spiegeln. Vorauswahl wird übernommen.

```
Anordnung                         Spiegeln
 Typ            [▦][◌][↝]          Objekttyp      Körper ▾
 Objekttyp      Körper ▾           Objekte        2 gewählt
 Objekte        2 gewählt          Spiegelebene   gewählt
 Achsen         1 gewählt          Operation      Neuer Körper ▾   (nur Körper)
 Verteilung     Abstand ▾          Berechnung     Angepasst ▾      (nur Features)
 Anzahl         3
 Abstand        20 mm
 Richtung       Eine Richtung ▾
 (Achse 2: Anzahl, Abstand, Richtung)
 Berechnung     Angepasst ▾        (nur Features)
 [x] Unterdrückung
```

- Kreis: Achse, Verteilung Voll/Winkel/Symmetrisch, Winkel, Anzahl.
- Pfad: Pfad, Anzahl, Verteilung, Abstand, Startpunkt, Richtung, Ausrichtung Identisch/Pfadrichtung.
- Achsen: gerade Kante, Skizzenlinie, Ursprungs-, Konstruktions- und BKS-Achse; beim Kreis auch Zylinder-, Kegel-, Torusfläche und Kreiskante. Pfad: Kantenzug, Skizzenkurven, Achse. Ebene: ebene Fläche, Grund-, Konstruktions- und BKS-Ebene.
- Griffe in der Ansicht: Anzahl und Abstand je Achse, Winkel, Startpunkt. Mit „Unterdrückung“ steht über jedem Exemplar ein Kästchen.
- Objekte dürfen in Ansicht, Browser und Zeitleiste gewählt werden. Wechselt der Objekttyp, ist die Auswahl leer.
- Alle Zahlen nehmen Formeln. Anzahl wird gerundet, mindestens 1.
- Kürzel: Fusion belegt keines vor. Die Befehle stehen ohne Taste in den Einstellungen und sind dort belegbar.
- Namen: „Runde Anordnung“ wie Fusion. Die Skizze sagt heute „Kreisförmige Anordnung“; ich gleiche sie an.

## 4. Verhalten

Lagen nach der Tabelle der Messung; eine Funktion rechnet sie für Schritt, Vorschau und Griffe.

**Körper.** Jede Kopie ist ein neuer Körper, das Original bleibt. Name und Darstellung wie bei „Körper kopieren“. „Verbinden“ beim Spiegeln ersetzt das Original; ohne Berührung bleiben beide Körper und der Schritt warnt.

**Kennung.** Jede Kopie hat eine feste Kennung aus Schritt, Quellkörper und Exemplar `(i, j)`. Bezüge späterer Schritte bleiben beim Exemplar, auch wenn Anzahl oder Abwahl sich ändern. Fehlt das Exemplar, meldet der spätere Schritt den verlorenen Körper.

**Abwahl.** Gespeichert wird `(i, j)`. Bis F3 beantwortet ist, gilt wie in der Skizze: Das Original ist nicht abwählbar; Lagen außerhalb der neuen Anzahl werden vergessen.

**Konstruktionsgeometrie.** Ein Objekt je Schritt; die Kopien stehen als Kinder des Schritts unter „Konstruktion“ und sind als Bezug wählbar.

**Features.** Gerechnet wird in Reihenfolge der Zeitleiste, egal wie gewählt wurde. Beteiligt sind nur Körper, die das Original verändert hat.

- *Identisch:* Das fertige Werkzeug des Originals wird bewegt und noch einmal verrechnet.
- *Angepasst:* Das Werkzeug wird am neuen Ort neu gebaut; „Auf Objekt“ und „Alle“ werden dort neu bestimmt.
- *Optimiert:* Die Flächen des Features am aktuellen Körper werden kopiert und eingesetzt.
- Trifft kein Exemplar: Fehler. Treffen einzelne nicht: still weg, außer Verbinden bei Identisch/Angepasst (eigener Körper).

Unterstützt: Grundkörper, Extrusion, Drehen, Rundung, Fase, Schale, Anordnung, Spiegeln; Bohrung und Gewinde in Etappe 5. Rundung und Fase nur zusammen mit dem Feature, auf dem sie sitzen. Andere Schritte lehnt das Fenster mit Grund ab.

**Flächen.** Wie „Optimiert“. Die offenen Ränder werden mit den Nachbarflächen zu einem Werkzeug geschlossen und je nach Seite abgezogen oder verbunden. Beim Verbinden muss der Fuß ganz auf dem Körper liegen, sonst fällt das Exemplar weg.

**Quelle unterdrückt.** Der Schritt ruht mit (`FeatureStatus::Skipped`, wie bei uns üblich).

**Fehler.** Quelle gelöscht; Achse, Pfad oder Ebene fehlt; Winkel 0 oder über 360°; Spiegelebene liegt auf der Ebene oder senkrecht dazu; mehr als 900 Exemplare (Grenze wie in der Skizze).

## 4a. Anordnung auf Pfad in der Skizze (Zusatz, nicht aus Fusion)

- Dritte Art neben Rechteckig und Rund, gleiches Fenster und gleiche Bedienung wie die zwei vorhandenen Skizzenanordnungen: Abwahl, Bearbeiten, Auflösen, Maße als Formeln.
- Pfad: zusammenhängende Kurven derselben Skizze. Felder wie im Modell: Anzahl, Verteilung, Abstand, Startpunkt, Richtung, Ausrichtung. Es gelten dieselben Lagen und dieselbe Drehregel wie im Modell.
- Die Exemplare folgen, wenn der Pfad sich ändert. Eine Kurve darf nicht zugleich Pfad und Vorlage derselben Anordnung sein; eine Schleife über Exemplare wird abgelehnt wie bei den vorhandenen Arten.

## 5. Technik

- `planora-feature/src/pattern/`: `layout.rs` (reine Lagen), `step.rs` (`PatternStep`, `MirrorStep`), `bodies.rs`, `construct.rs`, `features.rs`, `faces.rs`. Neue `FeatureKind::Pattern(Box<PatternStep>)` und `FeatureKind::Mirror(Box<MirrorStep>)`.
- Wiederverwendet: `Solid::transformed` (kann schon spiegeln), `path_chain`/`chain_at` (verlängert schon gerade), `AxisRef`, `RevolveAxisRef`, `PlaneBase`, `PathRef`, `combine`, `FacePick`, Namensregel aus `body_copy.rs`.
- Kernel: neu nur `face_ops/paste.rs` in Etappe 4.
- Flächen der Kopien bekommen den Schritt als Herkunft und Exemplar + alte Rolle als Rolle; so bleiben Flächenbezüge eindeutig.
- `thread_form/`, `hole*.rs`, `thread.rs` bleiben unberührt bis Etappe 5.
- Datei: neue Nummer nur, wenn das Dokument eine Anordnung oder Spiegelung enthält. Nummer 52, mit TP 11 abgesprochen (TP 11 Etappe 3 nimmt 53).

## 6. Abweichungen und Entscheidungen

1. **Anordnung auf Pfad in der Skizze:** Fusion hat sie nicht. Dennis will sie trotzdem (2026-12-26), siehe §4a.
2. Optimiert mit verkehrter Auswahlreihenfolge rechnet bei uns richtig statt wie Fusion falsch.
3. Grenze 900 Exemplare.
4. Startpunkt ≠ 0: wie Fusion (F2, im Fenster gemessen): Der Abstand zählt ab dem Anfang des Pfads, verteilt wird `d − s0`. `d ≤ s0` wird abgelehnt. Gilt auch in der Skizze.
5. Knopf „Umkehren“ bleibt als Zusatz; Fusion hat ihn nicht (F4). Der Zug am Pfeil hinter den Startpunkt kehrt um wie in Fusion. Bei Startpunkt 0 bleibt der Pfeil am Anfang stehen (in Fusion nicht gemessen).
6. „Größe“ ↔ „Abstand“ rechnet die Strecke ab dem Startpunkt um, die Kopien bleiben liegen. Fusion lässt bei Startpunkt ≠ 0 anscheinend den Startpunkt weg (Feld 14,858) und zeigt danach keine Vorschau.
7. Verzweigte Skizzenpfade: An einer Verzweigung geht es nur glatt weiter, sonst ist Schluss (in Fusion nicht gemessen).

## 7. Prüfung

Jede Zeile der Messtabellen wird ein Test mit den gemessenen Zahlen (Volumen, Flächenzahl, Lage). Dazu: Bezug bleibt beim Exemplar nach Anzahl 3→2→3, alte Dateien bytegleich, Speichern und Laden, ein Rückgängig-Schritt, Abbruch hinterlässt nichts, Formeln, Unterdrücken der Quelle.
