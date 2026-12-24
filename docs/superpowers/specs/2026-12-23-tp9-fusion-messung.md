# TP 9 Verschieben, Ausrichten, Skalieren, Entfernen: Fusion-Messung

Stand 2026-12-23, Fusion 2707.1.23, deutsche Oberfläche. Quellen: **M** = gemessen über die Fusion-API oder
den ausgelesenen Dialog, **O** = gemessen in der Oberfläche mit Maus und Tastatur (Testkörper siehe Abschnitt 5), **H** = Autodesk-Hilfe (nur gelesen, nicht nachgemessen).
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
| V6 | Freie Verschiebung hat keine Parameter in der Tabelle, der Schritt speichert eine Matrix | O |
| V7 | Maßlich, Richtung: XYZ Komponente, XYZ Konstruktion, Richtung wählen (Kante oder Achse, dann Abstand) | H, Weg entlang Kante M |
| V8 | Entlang Kante (80,30,0)→(100,30,0) um 7 mm: A wandert um +7 in X | M |
| V9 | Drehen 90° um die senkrechte Kante (80,30): A liegt danach bei (90,−50,0)–(110,−10,10), Rechte-Hand-Regel um die Kantenrichtung | M |
| V10 | Punkt zu Punkt ist assoziativ: Wächst B von 30 auf 50 mm, wandert A mit; wächst A selbst, bleibt der Ausgangspunkt auf dem Ziel | M |
| V11 | Punkt zu Position hält den Punkt auf den eingegebenen Koordinaten: Wächst A von 10 auf 20 mm, bleibt der Punkt auf (100,20,10), der Körper wächst nach unten | M |
| V12 | Punkt zu Position hat Koordinatenraum (Komponente/Konstruktion), Position X/Y/Z und „Position zurücksetzen“ | H |
| V13 | Eine Verschiebung um 0 wird über die API angenommen und ist fehlerfrei; im Dialog ist OK bei 0 gesperrt, außer mit „Kopie erstellen“ oder nach dem Einfügen | M, O |
| V14 | Eine Skizze auf einer Fläche vor dem Schritt bleibt stehen; eine danach angelegte liegt auf der verschobenen Fläche und fällt beim Löschen des Schritts auf die alte Lage zurück, ohne Fehler | M |
| V15 | Bei Punkt zu Punkt sperrt Strg eine Fläche für den Fang | H |

## 2. Ausrichten

| Nr. | Befund | Quelle |
|---|---|---|
| A1 | „Objekt“: Komponenten, Körper. Danach nacheinander „Von“ und „Nach“; erst wenn beide gewählt sind, erscheinen „Umkehren“ und „Winkel“ (Knöpfe) | M |
| A2 | Geometrie: Punkt, Linie, Ebene, Kreis, Koordinatensystem; Fangpunkte gelten als volles Koordinatensystem | M (Befehlstext) |
| A3 | Umkehren dreht um 180° um die X-Richtung der Auswahl, Winkel je Klick um 90° im Uhrzeigersinn (−90° um die Achse) | O |
| A4 | Ergebnis ist ein Schritt „Ausrichten1“ in der Zeitleiste, per Doppelklick bearbeitbar | O |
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

## 5. Messung in der Oberfläche (2026-12-23, 16:30 bis 16:44)

Testkörper: A = (0,0,0)–(40,30,20) mm, B = Würfel 30 mm ab (80,0,0), Z = Zylinder Ø20, Höhe 30, Mitte (20,80,0),
L = L-Teil (130,0,0)–(180,30,20), Z2 = Zylinder Ø20 mit Achse Y durch (140,·,60). Alle Punkte mit Quelle O.

### Verschieben/Kopieren

| Nr. | Befund |
|---|---|
| O1 | Freie Verschiebung: Abstand X/Y/Z, X-/Y-/Z-Winkel, Kopie erstellen. Erst nach der Auswahl sichtbar |
| O2 | Maßlich: Richtung (XYZ-Komponente = Vorgabe, XYZ-Konstruktion, Richtung auswählen), dann Abstand X/Y/Z oder „Kante/Achse“ und Abstand |
| O3 | Drehen: „Achse“, danach „Winkel“. Punkt zu Punkt: „Ursprungspunkt“, „Zielpunkt“. Punkt zu Position: „Punkt“, danach „Koordinatenraum“ (Vorgabe Konstruktion), Position X/Y/Z mit den heutigen Koordinaten, „Position zurücksetzen“ |
| O4 | Fusion merkt sich Typ und Richtung bis zum nächsten Aufruf; „Kopie erstellen“ ist jedes Mal aus |
| O5 | Triade: Klick auf den Körper setzt sie an die Klickstelle, Z = Flächennormale. Bei Vorauswahl oder Typwechsel liegt sie weltparallel an der kleinsten Ecke des Hüllquaders des ersten Körpers |
| O6 | Die Felder zählen entlang der Triadenachsen, nicht der Weltachsen |
| O7 | Ziehen rastete bei dieser Ansicht auf 1 mm und 5° (55°); ob die Stufe vom Zoom abhängt, ist nicht gemessen. Tippen nimmt jeden Wert |
| O8 | Der nächste Griff übernimmt die bisherige Bewegung, alle Felder beginnen wieder bei 0. OK fasst alles zu einem Schritt zusammen |
| O9 | „Kopie erstellen“ ist gesperrt, sobald in der freien Verschiebung bewegt wurde |
| O10 | „Drehpunkt festlegen“ schaltet auf Punktwahl um (auch an anderen Körpern), Knopf wird zum Haken; die Achsen richten sich nach der gewählten Geometrie, der Körper bleibt stehen |
| O11 | Bearbeiten: Objektart fest, Auswahl und Typ änderbar, kein „Kopie erstellen“. Bei freier Verschiebung stehen die Felder auf 0, Neues kommt zur alten Lage dazu |
| O12 | Kopie = zwei Schritte: „Körper kopieren/einfügen1“ und „Verschieben1“; zwei Körper ergeben auch nur einen Kopierschritt. Name „KoerperA (1)“. Die Kopie folgt dem Original (Höhe 20 → 30 mm: Kopie auch 30 mm) |
| O13 | Strg+C, Strg+V: legt „Körper kopieren/einfügen“ sofort an und öffnet Verschieben mit der Kopie. OK ohne Bewegung lässt nur den Kopierschritt; auch nach Esc bleibt die Kopie stehen |
| O23 | Name der Kopie: Name des Originals beim Kopieren plus „ (1)“, ist er vergeben, noch einmal „ (1)“ („Neu (1) (1)“). Der Name steht fest: Umbenennen des Originals oder Löschen anderer Kopien ändert ihn nicht (API) |
| O24 | Die Kopie bekommt Material, Darstellung und Darstellungen einzelner Flächen des Originals. Spätere Änderungen am Original gelten nicht für die Kopie (API) |

### Ausrichten

| Nr. | Befund |
|---|---|
| O14 | Menübefehl `AlignCmd`. Beschriftung „aus“ und „Bis“. „Winkel“ gibt es bei Punkt–Punkt und Fangpunkt–Fangpunkt, nicht bei Paaren mit Linie, Ebene; bei Kreisen nicht abgelesen |
| O15 | Assoziativ: Wird A höher, wandert der ausgerichtete Körper mit |
| O16 | Jede Auswahl ist ein Ursprung mit Achse: Ebene = Ursprung der Flächenebene und Außennormale, Linie = Kantenmitte und Kantenrichtung, Kreis = Mitte und Kreisachse, Zylinder = Achsursprung und Achse, Fangpunkt = Punkt und Flächennormale, **Ecke = Punkt und Welt-Z** |
| O17 | Schritt 1: Achse „aus“ mit kleinster Drehung gleichgerichtet auf Achse „Bis“ (nicht gegensinnig), um den Ursprung von „aus“ |
| O18 | Schritt 2: kürzeste Verschiebung, bis die Geometrie aufeinanderliegt. Punkt/Kreis/Fangpunkt: Ursprung auf Ursprung. Linie als Ziel: Ursprung auf die Gerade. Ebene als Ziel: Ursprung auf die Ebene. Linie/Ebene auf Punkt: sie geht durch den Punkt |

Belege zu O17/O18 (Lage danach in mm; B war dabei 50 mm hoch, also (80,0,0)–(110,30,50)). Ausnahme: Die Zeile
„B Vorderseite → A Oberseite“ entstand noch mit dem Würfel B = 30 mm, das zeigen ihre Boxen:

| aus → Bis | Ergebnis |
|---|---|
| B Vorderseite → A Oberseite | (80,0,−10)–(110,30,20), umgekehrt (80,−30,20)–(110,0,50) |
| L Vorderseite → A rechte Seite | (10,0,0)–(40,50,20) |
| L Ecke (180,0,20) → A Ecke (0,0,20) | reine Verschiebung; umgekehrt um X gedreht; Winkel −90° um Z |
| L Kante → A senkrechte Kante | Kante auf (40,0,·), Kantenmitte bei Z = 20 |
| L Flächenmitte → A Mitte oben | Mitten aufeinander, Normalen gleich, X bleibt X |
| Z Kreis → Z2 Kreis | Mitte auf (140,0,60), Achse +Y |
| Z Mantel → Z2 Mantel | Achse auf Achse, Y bleibt 80 |
| L Kante → A Oberseite | Kante steht **senkrecht** auf der Ebene, Mitte auf Z = 20 |
| L Oberseite → A senkrechte Kante | schon senkrecht zueinander, keine Bewegung |
| L Ecke → A senkrechte Kante | nächster Punkt (40,0,20) |
| L Ecke → A Vorderseite | gedreht: Welt-Z des Körpers zeigt danach nach −Y |
| L Ecke → Z2 Kreis | Ecke auf (140,0,60), Welt-Z zeigt danach nach +Y |
| Z Kreis → L Kante | Mitte auf (20,0,20), Achse +X |
| Z2 Kreis → A Oberseite | Mitte auf (140,0,20), Achse +Z |
| L Kante → A Ecke | Kante parallel Z durch (0,0) |
| L Oberseite → B Ecke (Z = 50) | nur +30 mm in Z |

### Maßstab

| Nr. | Befund |
|---|---|
| O19 | Felder: Objekte, Punkt, Skalierungstyp (Einheitlich = Vorgabe, Nicht einheitlich), Skalierungsfaktor 1.00 oder X-/Y-/Z-Maßstab 1.00. Typwechsel setzt auf 1 zurück |
| O20 | „Punkt“ ist von selbst mit einer Ecke des Körpers belegt (L (130,0,20), B (80,0,50), Z Nahtpunkt oben). Nach welcher Regel Fusion die Ecke wählt, ist nicht erkennbar |
| O21 | Griffe: ein Pfeil bei Einheitlich, drei Pfeile entlang der Weltachsen bei Nicht einheitlich. Ziehen rastet nicht (1.666) |
| O22 | Bearbeiten: alles änderbar |

Nicht gemessen: Umkehren und Winkel für jedes gemischte Paar, Ausrichten mit Benutzerkoordinatensystem,
Punkt zu Punkt mit gedrückter Strg-Taste (V15 bleibt H).
