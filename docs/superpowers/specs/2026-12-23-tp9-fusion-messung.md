# TP 9 Verschieben, Ausrichten, Skalieren, Entfernen: Fusion-Messung

Stand 2026-12-23, Fusion 2707.1.23, deutsche Oberfläche. Quellen: **M** = gemessen über die Fusion-API oder
den ausgelesenen Dialog, **H** = Autodesk-Hilfe (nur gelesen, nicht nachgemessen).
Testkörper: A = Quader (0,0,0)–(40,20,10) mm, B = Quader (80,30,0)–(100,50,30) mm, Z = Zylinder Ø30, Höhe 20,
Mitte (−50,0,0).

## 1. Verschieben/Kopieren

| Nr. | Befund | Quelle |
|---|---|---|
| V1 | Dialogfelder in dieser Reihenfolge: „Objekt verschieben“ (Komponenten, Körper, Flächen, Objekte skizzieren), „Auswahl“, „Typ verschieben“, „Drehpunkt festlegen“, „Abstand“ (Triade), „Kopie erstellen“ (Vorgabe aus) | M |
| V2 | Typen: Freie Verschiebung (Vorgabe), Maßlich, Drehen, Punkt zu Punkt, Punkt zu Position | M |
| V3 | Triade bei über die API vorgewähltem Körper: Lage nach Bild an der unteren linken Ecke von A und B, nicht im Schwerpunkt. Bei Auswahl per Klick setzt der Klick den Drehpunkt | M (Bild), H |
| V4 | Schritt in der Zeitleiste heißt „Verschieben1“, „Verschieben2“ …; mehrere Körper ergeben einen Schritt | M |
| V5 | Maßlich hat die Parameter TranslateX/Y/Z, Drehen hat RotateAngle; sie stehen in der Parametertabelle | M |
| V6 | Freie Verschiebung hat keine Parameter in der Tabelle | H |
| V7 | Maßlich, Richtung: XYZ Komponente, XYZ Konstruktion, Richtung wählen (Kante oder Achse, dann Abstand) | H, Weg entlang Kante M |
| V8 | Entlang Kante (80,30,0)→(100,30,0) um 7 mm: A wandert um +7 in X | M |
| V9 | Drehen 90° um die senkrechte Kante (80,30): A liegt danach bei (90,−50,0)–(110,−10,10), Rechte-Hand-Regel um die Kantenrichtung | M |
| V10 | Punkt zu Punkt ist assoziativ: Wächst B von 30 auf 50 mm, wandert A mit; wächst A selbst, bleibt der Ausgangspunkt auf dem Ziel | M |
| V11 | Punkt zu Position hält den Punkt auf den eingegebenen Koordinaten: Wächst A von 10 auf 20 mm, bleibt der Punkt auf (100,20,10), der Körper wächst nach unten | M |
| V12 | Punkt zu Position hat Koordinatenraum (Komponente/Konstruktion), Position X/Y/Z und „Position zurücksetzen“ | H |
| V13 | Eine Verschiebung um 0 wird angenommen und ist fehlerfrei | M |
| V14 | Eine Skizze auf einer Fläche vor dem Schritt bleibt stehen; eine danach angelegte liegt auf der verschobenen Fläche und fällt beim Löschen des Schritts auf die alte Lage zurück, ohne Fehler | M |
| V15 | Bei Punkt zu Punkt sperrt Strg eine Fläche für den Fang | H |

## 2. Ausrichten

| Nr. | Befund | Quelle |
|---|---|---|
| A1 | „Objekt“: Komponenten, Körper. Danach nacheinander „Von“ und „Nach“; erst wenn beide gewählt sind, erscheinen „Umkehren“ und „Winkel“ (Knöpfe) | M |
| A2 | Geometrie: Punkt, Linie, Ebene, Kreis, Koordinatensystem; Fangpunkte gelten als volles Koordinatensystem | M (Befehlstext) |
| A3 | Umkehren dreht um 180°, Winkel je Klick um 90° | H |
| A4 | Ergebnis ist ein Schritt „Ausrichten“ in der Zeitleiste, per Doppelklick bearbeitbar | H |
| A5 | Die API kennt keine Ausrichten-Features; die genaue Lage je Paar lässt sich nur in der Oberfläche messen | M |

## 3. Skalieren („Maßstab“)

| Nr. | Befund | Quelle |
|---|---|---|
| S1 | Ein Schritt „Maßstab1“ für alle gewählten Körper, ein gemeinsamer Punkt. Parameter ScaleFactor oder ScaleX/Y/Z, ohne Einheit | M |
| S2 | Punkt: Körperecke, Skizzenpunkt, Konstruktionspunkt | M (API-Text) |
| S3 | Faktor 0 und −1 werden abgelehnt, 0,0001 bis 100000 angenommen; 1 ist erlaubt | M |
| S4 | Ungleichmäßig wirkt entlang der Weltachsen, negative Faktoren werden abgelehnt | M |
| S5 | Zylinder (Achse Z) mit (2,1,1): elliptischer Zylinder; mit (2,2,1) oder (1,1,3): Kreiszylinder bleibt | M |
| S6 | Kegel: entsprechend elliptischer Kegel oder Kegel | M |
| S7 | Kugel und Torus werden immer NURBS-Flächen, sogar bei (2,2,1) | M |
| S8 | Kreiskanten werden Ellipsen, Volumen genau Produkt der Faktoren (auf 5 Stellen) | M |

## 4. Entfernen

| Nr. | Befund | Quelle |
|---|---|---|
| E1 | Schritt heißt „Körper entfernen-<Name>“; der Körper fehlt danach im Baum | M |
| E2 | Marker vor dem Schritt oder Löschen des Schritts: Körper ist wieder da | M |
| E3 | Mehrere Körper: je Körper ein eigener Schritt | H |
| E4 | „Löschen“ legt keinen Schritt an und nimmt alles Abhängige mit, „Entfernen“ bleibt parametrisch | H, Befehlstext M |

## 5. Noch in der Oberfläche zu messen

Offene Dialoge lassen sich per Skript nicht sicher schließen (Fusion hing oder stürzte ab). Nötig ist Bedienung
mit Maus und Tastatur:

1. Felder je Typ (Reihenfolge, Vorgaben), Drehpunkt festlegen, Raster beim Ziehen.
2. „Kopie erstellen“: Zahl und Name der Schritte, Name des neuen Körpers, folgt die Kopie dem Original.
3. Ausrichten: Lage für Punkt/Linie/Ebene/Kreis je Paar vor und nach Umkehren und Winkel; assoziativ oder fest.
4. Maßstab: Vorgabe des Punkts und des Faktors, Feldnamen, Griffe.
5. Was beim Bearbeiten eines Schritts änderbar ist (Typ, Auswahl, Kopie).
6. Strg+C/Strg+V mit Körpern.
