# Zeichnungswerkzeuge: Mittelpunktmarke, Projizierte Ansicht, Text, Verschieben (O-A9)

Stand 2026-12-29. Vorbild ist der Zeichnungsbereich von Autodesk Fusion. Quelle ist Autodesks öffentliche Hilfe
(nur gelesen, Pfad `https://help.autodesk.com/cloudhelp/ENU/Fusion-Drawing/files/`). **[V]** = eigene Vorgabe, die Hilfe sagt
dazu nichts; die Frage steht in `plans/2026-12-29-fusion-fensterfragen.md`, Block H.

## Was es schon gibt

- Ansichten, Maße und Positionsnummern lassen sich einzeln mit der Maus ziehen. Ein Befehl für mehrere auf einmal fehlt.
- Achsenkreuze und Mittellinien zeichnet jede Ansicht automatisch (ein Schalter je Ansicht). Einzelne Marken fehlen.
- Abgeleitete Ansichten entstehen über „Ansicht hinzufügen“, nicht mit der Maus. Isometrisch gibt es nur aus einer Ecke.
- Freie Texte fehlen.

## Gemeinsam

- Tasten nur im Bereich Zeichnung: C, P, T, M (`DWG-REF-DRAWING-TAB.htm`, Tastenliste), in den Einstellungen änderbar.
- Ein Werkzeug schließt die anderen aus, auch „Maß“, „Position“ und „Schnitt“. Auf Stücklistenblättern
  sind alle vier gesperrt **[V]**.
- Im Werkzeugfeld hat jedes Werkzeug ein eigenes Symbol. Unter 1300 Punkten Fensterbreite stehen sie in einem Menü.
- Ein Befehl ist ein Rückgängig-Schritt. Esc hinterlässt nichts.
- Marken und Texte stehen im Blattmodell (`SheetModel`), aus dem Bildschirm, PDF, SVG und DXF zeichnen.
- Dateiformat 54, nur wenn das Dokument eine Marke, einen Text oder eine Eckansicht enthält.

## Mittelpunktmarke (C)

| Verhalten | Quelle |
|---|---|
| Rand eines runden Objekts anklicken, Marke sitzt im Mittelpunkt; Werkzeug bleibt an | `GUID-1A67B648-E351-4E59-B587-CA8C5C541BC5.htm` |
| Volle Kreise und Bohrungen bekommen Verlängerungslinien, Bögen und Verrundungen nur das kleine Kreuz | dieselbe |
| Marke wählen, Griffe an den vier Enden ziehen: jede Linie wird einzeln länger oder kürzer | dieselbe |
| Marke gehört zur Ansicht und wandert mit | `GUID-CB0FFF48-706B-478F-B46F-E1864CEFFC70.htm` |
| Überstand 3 mm wie bei den automatischen Achsenkreuzen; Kreuz am Bogen 3 mm je Arm | **[V]** Frage 44 |
| Zweite Marke am selben Mittelpunkt derselben Ansicht: Meldung, keine Doppelung. Eine eigene Marke ersetzt das automatische Kreuz an ihrer Stelle | **[V]** Frage 44 |
| Oval (schräg gesehener Kreis): Meldung | offen, Frage 42 |

Der Bezug ist derselbe wie beim Radiusmaß. Die Marke folgt also dem Modell; fehlt der Kreis, wird sie nicht gezeichnet und
bleibt gespeichert, und ein Hinweis nennt die Anzahl. An ausgeblendeten Körpern ruht sie wie ein Maß.

## Projizierte Ansicht (P)

| Verhalten | Quelle |
|---|---|
| Ausgangsansicht anklicken, Vorschau am Zeiger, Klick setzt, weitere Klicks setzen weitere, Enter beendet | `GUID-CD46E4F6-88EB-4C89-8A32-87B71F210D69.htm` |
| Acht Richtungen: gerade = Normansicht, diagonal = Isometrie | dieselbe |
| Ausgangsansicht darf Basis-, projizierte oder Schnittansicht sein; Eigenschaften werden geerbt | `DWG-PROJECTED-VIEW.htm` |
| Vorausgewählte Ansicht gilt als Ausgangsansicht; Isometrien sind keine Ausgangsansicht | **[V]** Frage 45 |
| Diagonale: Blick aus der Ecke zwischen den beiden geraden Nachbarn, gemäß Erst- oder Drittwinkel; z zeigt immer nach oben | **[V]** Frage 45 |
| Esc verwirft alle in diesem Befehl gesetzten Ansichten; bis Enter stehen sie als Rahmen da | **[V]** Frage 45 |
| Isometrie liegt frei, wandert nicht mit, wird mit der Ausgangsansicht gelöscht | **[V]** Frage 45 |
| Maßstab ändern: Kinder mit demselben Maßstab folgen, eigene Maßstäbe bleiben | „erben, bis überschrieben“, `DWG-PROJECTED-VIEW.htm` |

## Text (T)

| Verhalten | Quelle |
|---|---|
| Zwei Ecken anklicken oder aufziehen, dann tippen; Fenster „Text“ mit Höhe und Ausrichtung | `DWG-CREATE-TEXT.htm` |
| Doppelklick bearbeitet; Esc verwirft; Klick daneben oder Schließen übernimmt | dieselbe |
| Höhe 3,5 mm, links, oben beginnend, Umbruch an der Breite des Felds, Zeilenabstand 1,5 | **[V]** Frage 46 |
| Leerer Text wird nicht angelegt; ein leer gemachter Text wird gelöscht | **[V]** Frage 46 |

Nicht gebaut: Schriftwahl, Fett, Kursiv, Unterstrichen, Listen, Block- und verteilter Satz, Symbolliste (Sonderzeichen gehen
über die Tastatur). Die PDF-Ausgabe kennt bisher nur eine Schrift.

## Verschieben (M)

| Verhalten | Quelle |
|---|---|
| Fenster „Verschieben“; Objekte anklicken oder Fenster aufziehen, „Punkt zu Punkt“, Basispunkt, Zielpunkt | `GUID-83DB30C6-8BF0-4E5D-BDF8-1FC04A035945.htm` |
| Eine Ansicht nimmt Maße, Marken und Schnittlinien mit | dieselbe |
| Vorausgewähltes ist gleich in der Auswahl; Enter statt Knopf; nach dem Zielpunkt endet der Befehl | **[V]** Frage 47 |
| Fenster wählt nur, was ganz darin liegt | **[V]** Frage 47 |
| Ausgerichtete Ansichten gehen nur längs ihrer Achse | wie beim Ziehen |

Nicht gebaut: Schriftfeld und Rahmen verschieben (sie hängen bei uns am Blattformat).
