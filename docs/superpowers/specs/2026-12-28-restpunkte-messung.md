# Restpunkte vor dev.10: Messung in Fusion (Etappe 2, Liste „Schnittstelle“)

Fusion 2707.1.38, 2026-12-28, nur über die Schnittstelle (Python), je Fall ein eigenes Dokument, nichts gespeichert. Parametrikmodus, wenn nichts anderes steht. Maße in mm, Volumen in mm³ (Genauigkeit „sehr hoch“). `F` Flächen, `K` Kanten. Nummern wie in `../plans/2026-12-28-restpunkte-bestand.md` (Teil und Nummer). „Nur im Fenster“ heißt: Die Schnittstelle zeigt es nicht, es ist also nicht gemessen.

## Teil M

### M-B2 Länge der Ursprungsachsen
Ursprungsachse X und Z in eine Skizze einbezogen, leeres Dokument und mit Quader 100×60×20: beide Male 1,75…22,5 (20,75 lang). Die Körpergröße ändert nichts. Die Länge der **Anzeige** selbst gibt die Schnittstelle nicht her (`ConstructionAxis.geometry` ist unendlich): nur im Fenster. Ein Hinweis: Eine Ebene „im Winkel“ um die X-Achse bekommt ihre Größe aus 20,75 · 1,2 und ihren Ursprung bei 12,125, Fusion führt die Achse also auch intern als diese Strecke.
**Folge:** Einbeziehen bleibt. Für die Anzeige ist 1,75…22,5 die naheliegende Zahl, aber nicht belegt.

### M-B3 Größe der Ebenen (`ConstructionPlane.displayBounds`, Rechteck in U/V der Ebene)
Quader 100×60×20 mit Ecke im Ursprung, Zylinder r 10 h 40.

| Ebene | Rechteck | Regel |
|---|---|---|
| Ursprungsebenen | 2,5…20 in U und V | fest, auch mit Körper im Dokument; kleines Quadrat im positiven Viertel |
| Versatz von Ursprungsebene | 0,75…21,75 | Rechteck der Vorlage, je Seite 10 % der Länge dazu |
| Versatz von Fläche 100×60 | ±60 × ±36 um die Flächenmitte | Fläche + 10 % je Seite |
| Versatz von Fläche 60×20; Versatz davon noch einmal | ±36 × ±12; ±43,2 × ±14,4 | wächst bei jedem Versatz wieder um 10 % je Seite |
| Versatz von Kreisfläche r 10 | ±12 × ±12 | Hüllrechteck + 10 % |
| Mittelebene zweier Flächen 60×20 / 100×60 | ±36 × ±12 / ±60 × ±36 | wie Fläche |
| Tangential am Zylinder r 10 h 40 | ±12 × ±24 | Durchmesser × Höhe, + 10 % |
| Tangential am Punkt (Punkt auf dem oberen Rand) | ±12 × −44…4 | gleiches Rechteck, Ursprung im Punkt |
| Drei Punkte, zwei Kanten (100 lang, 20 Abstand) | 120 × 24 | Hülle der Punkte + 10 % |
| Winkel um Kante 100 / Kante 20 | ±60 / ±12 im Quadrat | Kantenlänge + 10 %, quadratisch, Ursprung in der Kantenmitte |
| Winkel um Ursprungsachse X | ±12,45 im Quadrat | 20,75 + 10 %, Ursprung bei 12,125 |
| Entlang Pfad (Kante 100) | ±20 im Quadrat | ein Maß; Regel damit nicht belegt |

**Folge:** `max(0,6 · Diagonale, 25)` stimmt für keine Ebene. Regel: Bezugsrechteck + 10 % je Seite, Ursprungsebenen fest 2,5…20.

### M-B4 „Achse durch zwei Ebenen“ und die Größe der Ebenen
XY+10 und XZ+10, `displayBounds` von Hand gesetzt, Achse in eine Skizze einbezogen. Achse läuft in X.

| X-Bereich Ebene 1 | X-Bereich Ebene 2 | Achse |
|---|---|---|
| 0,75…21,75 (Vorgabe) | gleich | −3,45…25,95 |
| −30…30 | −30…30 | −42…42 |
| −80…80 | −40…40 | −84…84 |
| 0…60 | 0…20 | −8…48 |
| 0…60 | 0…40 | −10…60 |
| 0…60 | −40…0 | −30…40 |

Regel, auf alle Zeilen genau: Anfang = Mittelwert der beiden Anfänge, Ende = Mittelwert der beiden Enden, dann 20 % der Länge je Seite dazu. Also weder Überlappung noch Hülle. Die ältere Messung „Deckfläche ∩ XZ → −4,5…35,75“ passt auch (Mittel aus 0…40 und 2,5…20).
Einbezogene Ebene (YZ+10): Fusion legt die **Diagonale** des Rechtecks als Linie an ((10; 0,75; 0,75) bis (10; 21,75; 21,75)), bei Rechteck ±30 entsprechend ±30. Projiziert (P) wird daraus die Spur in der Skizzenebene, −30…30 lang.
**Folge:** Die eigene Größe der Konstruktionsebene zählt. Festlegung 2 und 10 der Achsstrecken-Spec (Überlappung, sonst Hülle) sind falsch.

### M-B5 Drehprofil „Achse projizieren“ (`Sketch.createSpunProfile`, `isAxisProjected`, Vorgabe an)
Zylinder r 10 h 30 um (30|0), Skizze auf XZ. Achse Z sowie eine Konstruktionsachse parallel zu Z durch (5|4).

| Achse | projiziert | X-Bereich des Profils |
|---|---|---|
| Z | ja / nein | 20…39,993, 4 Linien |
| Konstruktionsachse (5\|4) | ja | 20…39,993 (Achse rechnet bei y = 0) |
| Konstruktionsachse (5\|4) | nein | 20,321…40,316 (Achse 4 neben der Skizzenebene) |

Es entstehen nur die Profillinien (verknüpft, keine Hilfslinien). **Weder die Ursprungsachse noch die Konstruktionsachse erscheint als Linie in der Skizze.** Der Schalter ändert nur, um welche Achse gerechnet wird. Zylinder genau um die Achse: Das Profil endet bei x = 0,005, „Mittellinie“ (`isCenterlineAdded`) schließt es mit einer verknüpften Linie bei x = 0,005.
**Folge:** Konstruktionsachsen brauchen keine Sonderregel; sie wirken wie die Ursprungsachse. Dass wir andere Achsen als Linie einziehen, tut Fusion über die Schnittstelle nicht; ob das Fenster zusätzlich eine Linie anlegt, ist nur dort zu sehen.

### M-B7 Achse auf eine Körperfläche projiziert (`projectToSurface`)
Zylinder r 20 h 60 um Z; Kegelstumpf um x = 100 (r 20 unten, r 5 bei z = 60). Achsen durch zwei Punkte bei y = −40, darum je Seite 20 % länger. „Vektor“ in Y-Richtung.

| Achse | Entlang Vektor | Nächster Punkt |
|---|---|---|
| quer am Zylinder (x −42…42, z 30) | exakter **Kreis** r 20, trifft vorn und hinten | Spline Grad 3, 16 Punkte |
| längs am Zylinder (x 5, z 4…46) | zwei exakte **Linien** x 5, y ±19,365 | eine exakte Linie (2,481; −19,846) |
| schräg am Zylinder | exakte **Ellipse** | Spline Grad 3, 13 Punkte |
| quer am Kegel (z 30) | exakter Kreis r 12,5 | Spline Grad 3, 19 Punkte |
| längs am Kegel | zwei exakte Linien | eine exakte Linie (100; −20; 0) bis (100; −10,353; 38,588) |
| auf Ebene | exakte Linie | exakte Linie |

Alle Kurven sind verknüpft. „Entlang Vektor“ trifft auch die Rückseite der Fläche.
**Folge:** Fusion liefert exakte Linien, Kreise und Ellipsen, wo die Kurve eine ist, sonst einen Spline Grad 3. Unsere Näherung ist eine Lücke für „Vektor“ an Zylinder und Kegel und für Achsen in Mantelrichtung bei „Nächster Punkt“.

### M-B8 Schnittkurve mit Achse als Quelle
Nicht messbar: Die Schnittstelle hat keinen Befehl „Schnittkurve“ (nur `intersectWithSketchPlane` und `projectCutEdges`). Nur im Fenster.

### M-C3 Grenze der Exemplare
Würfel 1 mm, rechteckig 31 × 31 (961 Körper, 1,2 s) und 40 × 40 (1600 Körper, 1,9 s): beide ohne Fehler und Warnung. 32 × 32 = 1024 Durchgangslöcher als Arbeitsschritt, „Optimiert“: ohne Fehler (1030 Flächen, 0,1 s).
**Folge:** 900 ist keine Grenze von Fusion. Nach oben nicht weiter getestet (Absturzgefahr bei offenen fremden Dokumenten).

### M-D6 Geschlossener Pfad, am Anfang gerundet oder gebrochen
Eine Anordnung auf Pfad gibt es in der Fusion-Skizze nicht; gemessen ist die Körperanordnung auf einem Skizzenpfad. Rechteck 40×30, Ecke (0|0), Pfad = ganze Kette ab Linie (0|0)–(40|0), Zylinder r 1 um (0|0), 9 Stück im Abstand 12. Danach die Skizze geändert und neu berechnet. Lagen sind Verschiebungen gegen das Original.

| Änderung | Lagen danach |
|---|---|
| vorher | (0\|0) (12\|0) (24\|0) (36\|0) (40\|8) (40\|20) (38\|30) (26\|30) (14\|30) |
| Rundung r 5 an der Ecke (0\|0) | (0\|0) (12\|0) (24\|0) (−5\|6) (−5\|18) (−5\|30) (7\|30) (19\|30) (31\|30) |
| Fase 5×5 an derselben Ecke | genau gleich |
| Rundung r 5 an der Ecke (40\|0) | (0\|0) (−12\|0) (−24\|0) (−35\|1) (−35\|13) (−35\|25) (−28\|30) (−16\|30) (−4\|30) |

- Der Schritt bleibt **heil, ohne Warnung**. Der Pfad behält seine vier Linien und ist jetzt offen; der neue Bogen oder die Fase kommt **nicht** in den Pfad.
- Er beginnt am freien Ende der ersten Linie: (5|0) bei Ecke (0|0), (35|0) bei Ecke (40|0), dort also umgekehrt laufend.
- Bei Ecke (0|0) springt Fusion nach 35 mm vom Ende (40|0) zum anderen freien Ende (0|5) und läuft von dort zurück. Das ist sichtbar ein Fehler und kein Vorbild.

**Folge:** Nicht auflösen. Verbleibende Kurven behalten, Anfang = freies Ende an der geänderten Ecke. Den neuen Bogen mitzunehmen wäre schöner, aber nicht Fusion.

### M-E2 Grenze an einer Konstruktionsebene auf einem mitangeordneten Körper
Platte 100×40×10; Keil als eigener Körper x 5…25, y 25…35, Oberkante z 15 → 25; Ebene mit Versatz 0 auf der Keilschräge; Zapfen r 3 bei (15|10) von z 10 bis zur Ebene, mit der Platte verbunden. Keil und Zapfen angeordnet, 3 im Abstand 30.

| Art | Platte danach | Keile |
|---|---|---|
| Optimiert | 40848,23 (alle Zapfen 10 hoch) | nur das Original, ohne Meldung |
| Identisch | 40848,23 | 3 |
| Angepasst | **42120,575** (Zapfen 10, 25 und 40 hoch) | 3 |

**Folge:** „Angepasst“ nimmt die Ebene als fest und unendlich. Unsere Annahme stimmt, nichts zu ändern.

### M-F3 Kegelloch
Platte 50×40×10, daneben x 50…100 um dz höher oder niedriger. Kopie um x + 55.

Senkung von oben, Rand r 4 bei z 10, Spitze bei z 4 im Material (Original nimmt 100,531 weg):

| dz | Optimiert | Identisch, Angepasst |
|---|---|---|
| 0 | wie Original | gleich |
| +5 | 49899,469 → 49279,994: Kegel wächst bis zur neuen Oberseite (r 7,333, h 11) | 49798,938: Kegel gleich groß, **geschlossener Hohlraum** z 4…10 |
| −3 | 33899,469 → 33886,903: flacherer Kegel | gleich |
| −7 (trifft nichts) | Fehler | Fehler |

Fehlertext: „Es konnten keine Anordnungsexemplare mit dem ursprünglichen Körper geschnitten werden. Passen Sie die Anordnungseinstellungen an, oder ändern Sie die Auswahl.“

Durchgangsloch als Kegel, r 4 bei z 0, r 1 bei z 10 (Spitze gedacht bei z 13,333):

| dz | Optimiert | Identisch, Angepasst |
|---|---|---|
| +2 | 43780,089 → 43556,910: durch bis z 12 | 43560,177: Sackloch bis z 10 |
| +5 | 49780,089 → 49556,686: **läuft in der Spitze bei z 13,333 aus** (10 Flächen) | 49560,177: Sackloch bis z 10, ebener Grund |

**Folge:** Die Kopie fällt in Fusion nie weg. Liegt die Spitze im Material, endet der Kegel dort als Sackloch. Unsere Regel (stilles Wegfallen) ist falsch.

### M-E3 Kopien, die je andere Körper verbinden
Blöcke 20×10×10, alles in den Teilnehmern: B0, B1, B2 bei x 0/40/80, y 20…30; A0, A1, A2 bei x 0/40/80, y 0…10 (nach B angelegt). Steg x 10…16, y 5…25, z 2…6, „Verbinden“: verbindet A0 und B0, der Körper heißt danach B0. Steg angeordnet, 3 im Abstand 40.

| Art | Ergebnis |
|---|---|
| Angepasst | drei Körper B0, B1, B2, je 4240 (16 F). Jede Kopie verbindet **ihr eigenes** Paar; der Name bleibt der des zuerst angelegten Körpers des Paars |
| Identisch | von Fusion zerstört: A1, A2, B1, B2 je 2360 mit dem Steg darin, dazu freie Stege, 11 Körper. Nicht nachbauen |
| Optimiert | Fehler „Es konnten keine Anordnungsexemplare … geschnitten werden“ |

Mit einer durchgehenden Leiste x 0…100, y 0…10 statt der A-Blöcke (B1 bei 40, B2 bei 75, Abstand 35): „Angepasst“ gibt einen Körper, 16720 (36 F); „Identisch“ ist wieder zerstört, „Optimiert“ Fehler.
**Folge:** Bezüge auf B1 müssen bei B1 bleiben und dürfen nicht zu B2 springen: je Kopie ein eigener Erbe. Wie Fusion einen späteren Bezug auf den aufgegangenen Körper A1 behandelt, zeigt die Schnittstelle nicht (A1 gibt es dann nicht mehr).

### M-G3 Schritt „Gewinde“ (modelliert), Kopie genau auf dem Original
Platte 100×40×10, Loch r 2,5 bzw. Zapfen r 3 h 12 bei (20|20), M6x1 modelliert; Extrusion und Gewinde an der Ebene x = 20 gespiegelt.

| Fall | vorher | Optimiert | Identisch, Angepasst |
|---|---|---|---|
| Loch + M6 6H | 39762,893 (10 F) | 39742,93 (108 F, zerstört) | **Fehler** „Es konnten keine Anordnungsexemplare mit dem ursprünglichen Körper geschnitten werden …“, Körper bleibt |
| Zapfen + M6 6g | 40264,779 (11 F) | Fehler, gleicher Text | geht, 40264,839 (11 F), praktisch unverändert |

**Folge:** Loch auf dem Original: verständlicher Fehler ist richtig. Zapfen auf dem Original: ohne Fehler unverändert lassen. „Optimiert“ am Loch: Fehler statt Fusions Trümmern.

## Teil T-B (mit T-A22 und T-C17, weil gleicher Aufbau)

### T-B4, T-A22, T-C17 Bohrung „Bis“ an Torus, ovaler Fläche, Freiform
Quader 60×60×30, Bohrung Ø 4 (Spitzenwinkel 118°) von oben bei (x|30), Ziel ist die Fläche eines zweiten Körpers im Quader. Weggenommenes Volumen.

| Ziel | x | Volumen | Grund der Bohrung |
|---|---|---|---|
| Zylinder längs Y, r 8 um z 10 | 33 | 159,176 | Stück Zylinder r 8, z 16,245…17,937 |
| Kugel r 10 um (30; 30; 10) | 33 | 132,874 | Kugelstück z 18,660…19,950 |
| Torus R 15, r 5 um (30; 30; 10), Achse Z | 47 | 195,635 | Torusstück z 13…15 |
| Freiform: Kugel r 10, Maßstab (1,5; 1; 0,8) um die Mitte | 33 | 153,595 | Freiformstück z 17,542…17,982 |
| Oval: Zylinder längs Y r 8, Maßstab (1,5; 1; 1) | 33 | 154,545 | ovales Stück z 17,272…17,972 |

- Der Grund ist immer ein Abdruck der Zielfläche, **ohne Bohrspitze**, auch an Zylinder und Kugel. „Form anpassen“ (`matchShape`) aus oder an: gleiches Ergebnis.
- Trifft die Bohrung die Fläche gar nicht (Torusmitte x 30) oder nur **teilweise** (Zylinder x 37, Torus x 49 und 51, Oval x 41, Freiform x 44), kommt „Kein Zielkörper. Fehler beim Modellieren: Bohrungs-Werkzeugkörper kann nicht erstellt werden; prüfen Sie die Eingaben“ (`NO_TARGET_BODY`), nichts ändert sich.

**Folge:** Alle Flächenarten sind als Ziel erlaubt. Die Zielfläche muss den ganzen Bohrquerschnitt abdecken, sonst Fehler.

### T-B9 Gewindeloch quer in eine Bohrung, die enger ist als der Grund des Gewindes
Quader 40×40×30, Bohrung Ø d längs Y durch (20; z 15), Loch r 2,5 von oben bei (20|20) bis in sie hinein, M6x1 6H modelliert, volle Länge.

| d | mit Loch | mit Gewinde | Gang nimmt | tiefste Stelle des Gangs |
|---|---|---|---|---|
| 6 | 46628,703 | 46575,228 (22 F) | 53,475 | z 16,632 |
| 7 | 46230,098 | 46180,360 (20 F) | 49,737 | z 17,432 |
| 10 | 44658,885 | 44616,219 (17 F) | 42,667 | z 19,320 |

Der Gang endet in einer waagrechten Ebene genau an der tiefsten Stelle der fertigen Wand (r 2,517 am Gewinde): z = 15 + √((d/2)² − 2,517²). Dort stehen zwei kleine ebene Endflächen je 0,294 mm². Er läuft also nicht 0,3 Steigungen weiter.
**Folge:** Ende des Gangs auf das Ende der Wand legen.

### T-B11 Gewindeloch, das an einer Freiformfläche austritt
Kugel r 20 um den Ursprung, Maßstab (1,5; 1; 0,8) um den Ursprung (Freiform), Durchgangsloch r 4,25 längs Z bei (x|0), M10x1,5 6H modelliert, volle Länge.

| x | vor | nach | weg | Gänge z |
|---|---|---|---|---|
| 0 | 38411,512 | 38095,080 (5 F) | 316,432 | −15,818…15,838 (Wand ±15,839) |
| 8 (schräger Austritt) | 38478,629 | 38174,824 (11 F) | 303,806 | −15,875…15,875 (Wand ebenso) |

**Folge:** Der Gang reicht bis zur äußersten Stelle der Wand, also Austritt genau suchen statt an 65 Stellen.

### T-B12 Modelliertes Gewinde neben Nase, Hohlkehle, schmalem Kopf
Bolzen h 30, Nase 3 breit (y ±1,5) bis x = 8, z 20…24, an allen vier Kanten zur Wand mit r 0,5 gerundet (Kette aus). M10x1,5 6g modelliert. Länge 15 ab Unterkante oder ganz.

| Bolzen r | Rundung | Länge | vor | nach |
|---|---|---|---|---|
| 4,984 | – | 15 | 2378,247 | 2129,553 (12 F) |
| 5,2 | – | 15 | 2582,936 | **2129,553** |
| 4,984 | 0,5 | 15 | 2378,775 | 2130,079 (16 F) |
| 5,2 | 0,5 | 15 | 2583,472 | **2130,079** |
| 4,984 / 5,2 | – | ganz | wie oben | 1935,225 (18 F) / 1935,225 |
| 4,984 / 5,2 | 0,5 | ganz | wie oben | 1935,751 (22 F) / 1935,751 |

Es geht immer ohne Warnung. Die Hohlkehle wandert mit der Wand mit: Ob der Bolzen auf Maß war oder 0,216 zu dick, das Ergebnis ist gleich. Bei voller Länge schneidet Fusion die Gänge unsichtbar unter der Nase durch (Zylinderstücke r 4,925 bei z 20…24).

Schmaler Kopf: Bolzen h 20, darauf Vierkant a × a × 6 (schmaler als der Schaft), ganz mit Gewinde.

| a | Bolzen r | vor | nach |
|---|---|---|---|
| 8 | 4,984 / 5,2 | 1944,759 / 2082,973 | 1648,957 (18 F) / 1648,957 |
| 7 | 4,984 / 5,2 | 1854,759 / 1992,973 | 1558,964 / 1558,964 |

**Folge:** Beides geht in Fusion, unsere Meldungen sind Lücken. Zielwerte wie oben.

### T-B19 Achsenkreuz eines schräg liegenden Ovals in der Zeichnung
Nicht messbar: Eine Zeichnung braucht ein gespeichertes Dokument, und Achsenkreuze kennt die Schnittstelle nicht. Nur im Fenster.

### T-B21 „Ausrichten“ an Kugel, Torus, Freiform, Ellipsen- und Freiformkanten
Nicht messbar: Die Schnittstelle hat keinen Befehl „Ausrichten“ (kein `alignFeatures`; `AlignAssemblyConstraintDefinition` gehört zu Baugruppen). Gilt auch für den Ausrichten-Teil von T-D7. Nur im Fenster.

### T-B20 Umriss ovaler Körper in eine Skizze (`project2`)
Zylinder r 10 h 30 um Z, Maßstab (1,6; 1; 1) um den Ursprung (V 15079,645). Kegelstumpf r 10 → 5, h 30, gleicher Maßstab (V 8796,459). Der Körper wird auf Ebenen durch den Ursprung projiziert.

| Ebene | Zylinder | Kegelstumpf |
|---|---|---|
| XY (quer) | Ellipse 16 × 10 | Ellipse 16 × 10 |
| XZ (längs) | 4 Linien, 32 × 30 | 4 Linien, Seiten 31,048 |
| 30° um Z | 4 Linien, Breite 29,462 | Trapez, Seiten 30,891, Breiten 29,462 und 14,731; Deckel und Boden sind je in zwei Linien geteilt (0,437 + 14,294; 28,587 + 0,875) |
| 30° um X | 2 Ellipsenbögen (16 × 8,66), 2 Linien je 15 | Ellipsenbögen 16 × 8,66 (2,620 und 42,219) und 8 × 4,33 (17,180), 2 Linien je 15,739 |
| 30° um Y | Ellipsenbögen 13,856 × 10 (Deckelbogen in 2 Stücken je 18,859, Boden 37,719), 2 Linien je 15 | 13,856 × 10 (2 × 25,393) und 6,928 × 5 (12,326), 2 Linien je 12,606 |

Alles exakte Linien, Ellipsen und Ellipsenbögen, kein Spline, in jeder Lage ohne Fehler. Projiziert man nur den Mantel, kommen in jeder Lage 2 Kurven: die beiden Randkanten, **ohne** Umrisslinien.
**Folge:** Schräge Lagen sind erlaubt und exakt rechenbar. Die Teilung an der Naht muss nicht nachgebaut werden.

### T-B29 Verjüngung mit Rundungen
Quader 40×30×20 mit Ecke im Ursprung, „rechts“ = Fläche x = 40, Winkel 5°. Alles ohne Warnung.

| Fall | vorher | nachher |
|---|---|---|
| Deckel rundum r 3; rechts, Ebene XY, Kette aus | 23739,956 | 23231,623 (10 F) |
| wie oben, Kette an | 23739,956 | 21440,960 (10 F): **alle vier Seiten** geneigt, die Kette läuft über Rundung und Deckel; der Deckel bleibt ohne Meldung |
| senkrechte Ecken r 5; rechts, Ebene z = 8 symmetrisch, Kette aus | 23570,796 | 23297,012 (13 F) |
| senkrechte Ecken r 5; rechts, Ebene XY, Kette aus | 23570,796 | 23045,045 (10 F) |
| senkrechte Ecken r 5; Ebene z = 8, 5°/3°, Kette an | 23570,796 | 22476,851 (18 F) |
| alle 12 Kanten r 3; rechts, Ebene z = 8 symmetrisch, Kette aus | 23340,849 | 23094,113 (29 F) |
| wie oben, Kette an | 23340,849 | 22207,087 (34 F) |
| alle 12 Kanten r 3; Ebene XY, Kette an | 23340,849 | 20987,732 (26 F) |

**Regel, an allen Fällen gleich:** Fusion rechnet, als wären die Rundungen weg, neigt die scharfen Ebenen und rundet die neuen Kanten mit dem **alten Radius** neu.
- Eckrundungen längs der Zugrichtung bleiben **Zylinder** mit gleichem Radius, ihre Achse kippt mit der Kante: rechts allein (−0,087; 0; 0,996), Ecke zweier geneigter Seiten (−0,087; −0,087; 0,992). Keine Kegel.
- Auch wenn nur eine der beiden Nachbarseiten geneigt wird, kippt die Eckrundung mit.
- Deckelrundung: Zylinder r 3 bis zur neuen Kante, z 17,261 statt 17. Eckkugeln bleiben Kugeln r 3.
- Bei Ebene z = 8 ist jede Eckrundung in zwei Zylinder geteilt, oben und unten verschieden gekippt; bei 5°/3° treffen sie sich leicht über der Ebene (bis z 8,036).
- Liegt die Rundung an der festen Ebene (alle Kanten r 3, XY), bleibt die **scharfe** Kante fest: Die Körperhülle wird unten 0,274…39,726.

**Folge:** Alle drei Lücken aus 5570–5573 gehen in Fusion. Die Kegel an der Trennfuge (T-D2, 5561–5567) sind eine Abweichung: Fusion nimmt gekippte Zylinder.

## Teil T-C

### T-C1 Schale und Versatz an Freiform
Ellipsoid = Kugel r 20 um den Ursprung mit Maßstab (1,5; 1; 0,8), V 40212,386. „Halb“ = vorher unterhalb z = 0 abgeschnitten, V 20106,193. Fusion führt die Fläche als NURBS.

| Fall | Ergebnis |
|---|---|
| ganz, innen 1 / außen 1 | 5694,315 / 6258,748, je Hohlkörper (2 F, Hülle außen ±31 × ±21 × ±17) |
| halb, Boden offen, innen 1 / 3 / außen 1 | 2847,120 / 7744,991 / 3129,425 (je 3 F) |
| halb, geschlossen, innen 1 | 4574,011 (4 F, Hohlkörper) |
| halb, Boden offen, innen 10 | Fehler „Der Vorgang würde eine große Änderung der Topologie bewirken. Passen Sie die Werte an, oder ändern Sie die Eingabegeometrie.“ |
| halb, Boden versetzt +2 / −2 | 23856,353 (Freiform setzt sich fort) / 16355,890 |
| halb, Freiform versetzt +2 / −2 | 26659,710 / 14681,519 |

**Folge:** Alles geht. Boden +2 ist genau die Fortsetzung des Ellipsoids (gerechnet 23856,5).

### T-C2 Schale und Versatz an ovalen Flächen
Zylinder r 10 h 30 bzw. Kegelstumpf r 10 → 5 h 30, Maßstab (1,6; 1; 1).

| Fall | Zylinder (15079,645) | Kegelstumpf (8796,459) |
|---|---|---|
| Schale innen 1, oben offen | 2811,933 | 2216,061 |
| Schale außen 1, oben offen | 3165,981 | 2599,573 |
| Schale geschlossen, innen 1 | 3235,020 | 2306,309 |
| Mantel +2 / −2 | 20422,989 / 10490,283 | 12994,395 / 5389,684 |
| Deckel +2 | 16084,954 | 9031,404 |

Die versetzte ovale Fläche wird eine Freiformfläche, die ursprüngliche bleibt oval. Keine Warnungen. „Fläche ersetzen“ und „Flächen verschieben“: siehe T-D4.
**Folge:** Lücke, Weg wie geplant (Versatz als Freiform).

### T-C3 Schale „Abgerundet“ an ovalen und Freiformkanten
Körper wie T-C1 und T-C2. Splinequader: Profil in XY aus Spline durch (0|0), (10|6), (20|2), (30|8), (40|0) (Fusion-Spline durch Punkte) und den Linien über (40|−20), (0|−20), h 15, V 14900,945.

| Fall | Ergebnis |
|---|---|
| ovaler Zylinder, oben offen, außen 1 | 3147,183 (6 F), scharf 3165,981 |
| ovaler Zylinder, geschlossen, außen 1 | 3716,942 (8 F, Hohlkörper) |
| ovaler Zylinder, oben offen, innen 1 | 2811,947, wie scharf: nach innen rundet nichts |
| ovaler Kegel, geschlossen, außen 1 | 2729,979 (8 F), Hülle genau ±17 × ±11 × −1…31 |
| Halbellipsoid, geschlossen, außen 1 | 5141,088 (6 F) |
| Splinequader, geschlossen, außen 1 | 4192,382 (32 F: 8 Kugeln, 10 Zylinder, 4 Freiform, 10 Ebenen) |
| Splinequader, oben offen, innen 1, scharf | 2763,342 (11 F) |

**Folge:** Geht an allen Kantenarten: Rohrfläche um die Kante als Freiform.

### T-C4 Rundung und Fase an ovalen Kanten
Oval 32 × 20, kleinster Krümmungsradius 6,25. „Oben“ = Kante bei z 30.

| Fall | ovaler Zylinder (15079,645) | ovaler Kegelstumpf (8796,459) |
|---|---|---|
| Rundung 2 oben | 15011,000 (4 F) | 8775,328 (4 F) |
| Fase 2 oben | 14922,477 | 8721,777 |
| Rundung 2 oben und unten | 14942,357 (5 F) | 8669,439 (5 F) |
| Rundung 6 oben | 14505,229 | Fehler |
| Rundung 7 oben | 14309,721 (7 F, Freiform in mehreren Stücken) | Fehler |

Ovales Loch (r 10, Maßstab 1,6 in X) in Platte 60×60×10, V 30973,452: Rundung 2 oben 30899,991, Fase 2 oben 30799,529 (je 8 F). Ovaler Zapfen h 20 auf derselben Platte, V 46053,096: Fußrundung 2 gibt 46126,560 (9 F).
Fehlertext: „Die Abrundung/Fase konnte in der angeforderten Größe nicht erstellt werden. Passen Sie die Größe an, heben Sie die Auswahl einiger Kanten auf (deaktivieren Sie Tangentenkette), oder verwenden Sie mehrere separate Vorgänge.“
**Folge:** F6 ist eine Lücke. Ergebnisfläche ist Freiform.

### T-C7 Querloch mit gerundeter oder gefaster Mündung
Bolzen r 5 h 30, Querloch r q durch die Mitte bei z 15, beide Mündungen.

| q | vorher | Rundung 0,3 / 0,5 / 1 | Fase 0,3 / 0,5 / 1 |
|---|---|---|---|
| 1,5 | 2286,307 | 2285,712 / 2284,484 / 2276,856 | 2285,406 / 2283,729 / 2274,872 |
| 3 | 2086,723 | 2084,846 / 2080,617 / Fehler (Text wie T-C4) | 2085,018 / 2081,943 / 2067,175 |

Je 6 F, 8 K, zwei Freiformflächen. Nur eine Mündung, q 1,5, Rundung 0,5: 2285,396 (5 F). Danach geht auch das modellierte Gewinde M10x1,5 über den ganzen Bolzen: q 1,5 mit Rundung 0,5 → 1834,544 (31 F).
**Folge:** Lücke; Zielwerte wie oben.

### T-C15 Rundung und Fase um eine gekippte Bohrung
Platte 60×60×20, Bohrung r 5 durch die Mitte (0|0|10), Achse in der XZ-Ebene um α aus der Senkrechten gekippt, Kante oben.

| α | vorher | Rundung 2 | Fase 2 |
|---|---|---|---|
| 0° | 70429,204 | 70399,827 (Torus) | 70357,994 (Kegel) |
| 5° | 70423,203 | 70393,514 | 70352,032 |
| 15° | 70373,792 | 70341,543 | 70302,893 |
| 30° | 70186,201 | 70144,375 | 70115,782 |
| 45° | 69778,559 | Rundung 4: 69513,420 | – |

Ab α > 0 ist die neue Fläche Freiform, je 8 F, 16 K. Keine Grenze bei 8,9°.
**Folge:** Geht in Fusion bei jedem Winkel.

### T-C16 Ovale Flächen als Teilungswerkzeug, „Silhouette geteilt“
Werkzeug = Mantel des ovalen Zylinders oder Kegelstumpfs aus T-C2. Ziel: Quader x −30…30, y −5…25, z 5…20 (27000).

| Fall | Zylinder | Kegelstumpf |
|---|---|---|
| Körper mit dem Mantel teilen | 6065,779 + 20934,221 | 4145,460 + 22854,540 |
| Oberseite des Quaders mit dem Mantel teilen | 27000, 7 F | 27000, 7 F |
| Mantel selbst mit Ebene z = 12 teilen | 4 F | 4 F |
| Silhouette X oder Y, Volumen | 2 × 7539,822 (Schnitt x = 0 bzw. y = 0) | 2 × 4398,230 |
| Silhouette X oder Y, nur Flächen | 6 F, Deckel und Boden mitgeteilt | 6 F, ebenso |
| Silhouette Z, Volumen | 2 × 7539,822, Schnitt bei z = 15 | Fehler „Teilen des Körpers fehlgeschlagen“ |
| Silhouette Z, nur Flächen | Mantel bei halber Höhe geteilt (4 F) | nichts geteilt, kein Fehler |

- Quader z 5…45 höher als das Werkzeug: ohne „erweitern“ Fehler „Kein Schnittpunkt zwischen Ziel(en) und Trennwerkzeug.“, mit „erweitern“ 16175,410 + 55824,590.
- Freiform: Halbellipsoid, Silhouette X nur Flächen: 5 F. Ellipsoid, Silhouette Z, Volumen: 20105,993 + 20105,848 (Schnitt z = 0).

**Folge:** Alles erlaubt; die Schnitte bleiben ovale Flächen.

### T-C5 Modelliertes Gewinde und Nachbarn
Bolzen r 5 h 20, M10x1,5 6g modelliert, volle Länge: 1264,931 (6 F, Wand r 4,925).

| Fall | Ergebnis |
|---|---|
| danach Fase 0,2 / 0,5 / 0,8 oben (alle Kanten der Deckfläche) | 1264,572 / 1262,647 / 1259,200 (10 F) |
| danach Fase 1 / 1,5 | 348,533 / 844,806: **von Fusion zerstört**, ohne Meldung. Nicht nachbauen |
| danach Rundung 0,5 | 1259,313 (9 F) |
| danach Rundung 1 | Fehler „… Größe nicht erstellt werden. Dies kann an den Enden der ausgewählten Kanten vorkommen. Passen Sie die Größe an, oder verwenden Sie mehrere separate Vorgänge. …“ |
| zuerst Fase 1 (1556,136), dann Gewinde | 1263,469 (8 F) |
| Gewinde nur 12 ab unten (1368,575), dann Fase 1 am freien Ende | 1354,150 |
| Gewinde 8 ab unten (1420,398), zweites M10x1,5 8 ab oben am glatten Rest | 1316,763 (11 F) |
| zweites als M10x1 | 1356,191; der Rest kommt dabei auf r 4,942, der erste Teil behält seine Gänge |
| Langloch r 4,25, Mitten 10 auseinander, Platte 50×30×10 (13582,550), Halbrund innen M10x1,5 6H | eines 13518,080 (39 F), beide 13459,686 (68 F) |
| Langbolzen r 5 gleicher Form h 10 (1785,398), ein Halbrund | 1617,490 (24 F); **der ganze Umriss** steht danach auf 4,925 (x −4,925…14,925) |
| Quader 20³, eine senkrechte Kante r 5 (7892,699), M10 auf die Rundung | 7576,747 (37 F); die beiden angrenzenden Seiten rücken um 0,075 nach innen |

**Folge:** Nachbarn wandern beim Aufmaß mit, wie schon gemessen. Fase und Rundung nach dem Gewinde gehen in kleiner Größe; ab etwa der Gangtiefe ist Fusion kein Vorbild, dort Fehler.

### T-C6 Modelliertes Gewinde an Nuten, gefasten und geteilten Kanten
Bolzen r 5 h 30, n Nuten gleichmäßig verteilt (3 breit, Grund bei Abstand 3 von der Achse, ganze Länge; erste bei 0°), Fase oben vor den Nuten, senkrechte Nutkanten an der Wand mit r 0,3 gerundet. M10x1,5 6g, volle Länge, **alle** Wandstücke gewählt.

| Nuten | Rundung | Fase | vorher | nachher |
|---|---|---|---|---|
| 1 | 0,3 | – | 2180,433 | 1771,737 (131 F) |
| 1 | 0,3 | 1 | 2167,384 | 1770,956 (131 F) |
| 1 | – | 1 | 2169,905 | 1771,516 (90 F) |
| 3 | 0,3 | – | 1828,910 | 1520,430 (379 F) |
| 3 | 0,3 | 1 | 1819,067 | 1519,462 (376 F) |
| 6 | 0,3 | 1 | 1296,608 | 1142,988 (745 F) |

Bolzen r 5,4 (0,4 zu dick) h 30, M10x1,5:

| Fall | vorher | nachher |
|---|---|---|
| Fase 0,6, eine Nut, modelliert | 2533,256 | 1775,073 (91 F) |
| Fase 0,6, ohne Nut, modelliert | 2742,384 | 1899,824 (8 F, Kegel noch da) |
| Fase 0,3 / 0,6, ohne Nut, kosmetisch | 2746,767 / 2742,384 | 2284,675 / 2280,695 (4 F, Kegel noch da) |

Die Fase wandert also mit der Wand mit und behält ihre Größe. Nachgerechnet: r 4,925 h 30 mit Fase 0,3 ergibt 2284,675, mit 0,6 ergibt 2280,69.
Geteilte Deckfläche (Linie durch die Mitte bis an die Wand), Bolzen r 5 h 20: 1570,796 → 1264,964 (7 F, Teilung bleibt).
**Folge:** Alles geht in Fusion. An einem zu dicken Bolzen muss die Fase in voller Größe erhalten bleiben, auch kosmetisch (unser 1448,388 „wie scharf“ ist falsch).

### T-C11 Loch berührt eine Wand von innen
| Fall | vorher | nachher |
|---|---|---|
| Quader 40×40×10, Loch r 5 um (5\|20), berührt x = 0 | 16000 | 15214,602 (8 F: die Seite x = 0 ist an der Berührlinie in zwei Flächen geteilt) |
| gleich als „Kombinieren › Ausschneiden“ mit Zylinder | 16000 | 15214,602 (8 F) |
| Loch um (4,999\|20) | 16000 | 15214,603 (8 F) |
| Zylinder r 10, Loch r 5 um (5\|0) | 3141,593 | 2356,194 (4 F) |
| Loch r 5 berührt anderes Loch r 5 (Mitten 15 und 25) | 15214,602 | 14429,204 (8 F) |
| Rohr r 10 / r 6, Zapfen r 2 um (4\|0) verbunden | 2010,619 | 2136,283 (7 F) |

Kein Fehler, keine Warnung.
**Folge:** Berührung ist erlaubt; das Volumen ist das der einfachen Rechnung.

## Teil T-D

### T-D1 Schale: Rand an schrägen Nachbarn, „Abgerundet“ an der Kegelspitze
Trapez im XZ-Schnitt, y 0…30, z 0…20, V 21000. „enger“: unten 40, oben 30 breit. „weiter“: unten 30, oben 40.

| Offen | Fall | innen 2 | außen 2 scharf | außen 2 rund |
|---|---|---|---|---|
| Deckel | enger | 6836,480 | 8722,579 | 8462,004 (23 F) |
| Deckel | weiter | 6368,480 | 7974,579 | 7801,547 (26 F) |
| Schräge | beide | 7272,000 | 9192,000 | 8968,362 (26 F) |

Der Rand liegt immer auf der entfernten Fläche oder ihrer Verlängerung: Deckel offen → Hülle oben genau z 20; Schräge offen → die Hülle endet auf der verlängerten Schräge (x bis 41,0 bei z −2). Unsere Regel stimmt.

Kegel r 10 h 20 (2094,395), Dicke 2:

| Fall | Ergebnis |
|---|---|
| geschlossen, außen, rund | 2573,775 (6 F), Hülle bis z 22: **Kugelkuppe r 2** an der Spitze, Torus am Fuß |
| geschlossen, außen, scharf | 2762,241 (4 F), Spitze bei z 24,472 |
| Boden offen, außen, rund | 1731,309 (5 F, Kuppe und Torusstück) |
| Boden offen, innen, rund | 1114,220 (3 F, Spitze innen scharf) |

**Folge:** Kugelkuppe stimmt.

### T-D4 Flächen versetzen und ersetzen, Nachmessung
**Oberseite mit Tasche ersetzen** (Quader 40×30×20, Tasche 10×10 mit Boden bei z 15, V 23500), Ziel waagrechte Ebene:

| Ziel z | Ergebnis |
|---|---|
| 17 | 20200 (11 F, Tasche 2 tief) |
| 15 | 18000 (6 F, Quader) |
| 12 | **14700** (11 F): Der Taschenboden bleibt bei z 15 und steht als **Zapfen** 3 hoch heraus |

**Gekippte Bohrung** (Platte und Bohrung wie T-C15, ohne Rundung). „Schräge“ = Ebene mit 10° um die Linie x = 0, z = 20. Bohrung −1 macht sie weiter (r 6).

| α | vorher | Oberseite +3 | Oberseite −3 | durch Schräge ersetzt | Bohrung −1 |
|---|---|---|---|---|---|
| 5° | 70423,203 | 80986,684 | 59859,723 | 70410,851 | 69729,413 |
| 8° | 70413,767 | 80975,832 | 59851,702 | – | 69715,824 |
| 10° | 70404,972 | 80965,717 | 59844,226 | 70379,380 | 69703,159 |
| 15° | 70373,792 | 80929,861 | 59817,723 | 70333,470 | 69658,260 |
| 30° | 70186,201 | 80714,131 | 59658,271 | – | 69388,129 |

Alle 7 F, keine Grenze bei 8,9°, auch nicht an der schrägen Fläche.

**Verbundener Zapfen, Abstand nachträglich geändert** (r 4 auf der Oberseite, 5 hoch, V 24251,327):

| Abstand | Ergebnis |
|---|---|
| −3 | 24000 (6 F): Der Zapfen verschwindet ohne Meldung, **keine** Tasche, **keine** Teilflächen an der Oberseite |
| −25 | 24251,327 (8 F): ragt unten 5 heraus |
| 0,001 | 24000,050 |
| (Deckel stattdessen mit „Fläche versetzen“ um −8) | 23849,204 (8 F): Tasche 3 tief |

**Folge:** Zapfen mit negativem Abstand wie bei uns, aber die zusätzlichen Teilflächen dürfen nicht bleiben. „Automatisch“ (Q) selbst gibt es in der Schnittstelle nicht: nur im Fenster.

### T-C2, Nachtrag „Fläche ersetzen“ und „Flächen verschieben“
Ersetzen des Deckels z 30 durch eine Ebene mit 10° um x = 0, z = 30: ovaler Zylinder 15079,645 (Hülle bis z 32,821), ovaler Kegelstumpf 8792,280 (bis 31,347). Verschieben im Dokument ohne Zeitleiste: Mantel des Zylinders x+5 → ganzer Mantel wandert, 15079,645; Deckel z+5 → 17592,919, Kegelstumpf 9325,876; ovaler Zapfen auf Platte (46053,096) x+5 → unverändert groß; Plattenseite x+5 → 49053,096. Die Meldung „unsupported entity type“ kommt dort auch bei Erfolg (bekannt). Die Flächen bleiben oval.
**Folge:** Ersetzen und Verschieben brauchen keine Freiform, nur Versetzen des Mantels.

### T-D5 Gewinde: geteilte Wand, zwei Körper, Startwinkel, Fase
Bolzen r 5 h 20 (1570,796), M10x1,5 6g.

| Fall | Ergebnis |
|---|---|
| Wand bei z 8 quer geteilt, nur untere Hälfte gewählt, modelliert | 1448,481: **nur die gewählte Hälfte** kommt auf 4,925 und bekommt Gänge, die obere bleibt r 5 |
| wie oben, beide Hälften | 1180,489 (10 F): beide Stücke bekommen eigene Gänge, der Gang der unteren läuft über z 8 hinaus in die obere (Wand r 4,071 bei z 0…20 und 8…20). Von Fusion doppelt geschnitten, nicht nachbauen |
| untere Hälfte, kosmetisch | 1552,088: nur unten r 4,925 |
| zwei Körper übereinander (h 8 und h 12), ein Schritt | 505,972 und 758,958: jeder Körper beginnt neu, die Gänge laufen an der Fuge nicht durch |
| kosmetisch, danach Fase 1 | 1509,601, Kegel und Wand r 4,925, ohne Meldung. Ob die Linie kürzer wird: nur im Fenster |

**Startwinkel.** Die Nutmitte liegt am **unteren Ende der Wand** (Anfang der Zylinderachse) immer in derselben Richtung: Bezugsrichtung × Achse. Bezugsrichtung ist die X-Richtung der Skizze des Kreises, beim Drehkörper die radiale Richtung des Profils.

| Aufbau | Achse | Bezug | Nutmitte am Anfang |
|---|---|---|---|
| Kreis in XY, nach oben / unten | +Z / −Z | +X | −Y / +Y |
| Kreis in XZ | +Y | +X | +Z |
| Kreis in YZ | +X | −Z | −Y |
| Ebene 30° um X | (0; −0,5; 0,866) | +X | (0; −0,866; −0,5) |
| Drehkörper um Z, Profil in XZ | +Z | +X | −Y |
| Körper danach um 37° um Z gedreht | +Z | mitgedreht | (0,602; −0,799; 0) |

- Der Winkel hängt an der Wand, nicht am Gewinde: Bei „12 lang ab oben“ (z 8…20) liegt die Nutmitte bei z 8 auf 30° (−90° + 8/1,5 Umdrehungen) und bei z 20 auf 30°, wie beim ganzen Gewinde.
- Innengewinde (r 4,25, h 20) ebenso: −90° bei z 0, 30° bei z 20.
- Volumen: ganz h 10/12/20: 632,440 / 758,958 / 1264,931; 12 von 20 ab unten 1368,575, ab oben 1368,567.

**Folge:** Quer geteilte Wand: nur die gewählte Hälfte bearbeiten. Zwei Körper: wie bei uns. Startwinkel auf die Regel oben setzen.

### T-D7 Maßstab (Ausrichten: siehe T-B21, nur im Fenster)
| Fall | Ergebnis |
|---|---|
| Quader (10; 5; 0)–(30; 15; 10), Faktoren (2; 1; 1) um den Ursprung | 4000, (20; 5; 0)–(60; 15; 10) |
| wie oben, (2; 3; 0,5) um seine Ecke (10; 5; 0) | 6000, (10; 5; 0)–(50; 35; 5) |
| zwei Würfel 10³ (zweiter ab x 20), gemeinsam × 2 um den Ursprung | je 8000, der zweite ab x 40 |
| Zylinder r 5 h 10, × 2 | 6283,185, bleibt Zylinder |
| Kugel r 10, (2; 2; 1) | 16755,161, eine **Freiformfläche** |
| Kegelstumpf r 10 → 5 h 30, (1,5; 1,5; 1) | 12370,021, bleibt **Kegel** |
| Faktor 0 oder −1 | Fehler „Ein Eingabeargument ist ungültig.“ |
| Faktor 0,0001 | geht, ohne Meldung |
| Bolzen r 5 h 20, M10x1,5 modelliert (1264,931), × 2 | 10119,524: Gänge wachsen mit |
| M10x1,5 kosmetisch (1524,026), × 2 | 12192,207, r 9,85; der Schritt „Gewinde“ heißt weiter M10x1.5 |

**Folge:** Rechnung und Bezugspunkt wie bei uns. Die Linie des kosmetischen Gewindes ist nur im Fenster zu sehen.

### T-D2 Verjüngung, Rest (feste Ebene)
Quader 40×30×20, „rechts“ = Fläche x = 40, V 24000. Rundungsregel: siehe T-B29.

| Fall | Ergebnis |
|---|---|
| rechts 89° / 85°, Ebene XY | 418,922 (5 F, Hülle nur noch z 0…0,698) / 2099,728 (5 F, bis z 3,5) |
| rechts −89° / −60° | 367739,770 (bis x 1185,799) / 34392,305 (bis x 74,641) |
| rechts, Ebene z = 8 symmetrisch, 60° / 89° | 18596,001 (7 F) / 837,843 (5 F, z 7,302…8,698) |
| alle vier Seiten 30° / 40° | 11389,748 (6 F) / 8044,337 (5 F, First bei z 17,876, Deckel verschwindet) |
| nur Kante oben rechts r 3 (23942,058), rechts 5° | 23427,935: Zylinder r 3 an der neuen Kante |
| nur Kante unten rechts r 3 (23942,058), rechts 5° | 23404,253: Die scharfe Kante bei z 0 bleibt fest, Hülle bis x 39,726 |
| eine senkrechte Ecke r 5 (23892,699), rechts 5° mit Kette | 22689,350: beide Nachbarseiten geneigt, Ecke gekippter Zylinder r 5 |
| Fase 3 oben rechts (23865), rechts 5° | 23340,582: Fase wird an der neuen Kante mit 3 mm neu gesetzt |

Kein Fall gibt eine Warnung. Querebenen lässt die Kette still aus (T-B29, Fall 2).
**Nicht gemessen:** Kante als Trennwerkzeug und beide Außenkanten fest. Beides braucht die Trennfuge, an der Fusion bei der Messung vom 26.12. abgestürzt ist; in Fusion waren fremde ungespeicherte Dokumente offen. Vorgaben beim Öffnen: nur im Fenster.
**Folge:** ±89° geht. Rundungen nach der Regel aus T-B29, Fasen genauso.

### T-D6 Ebenen und Achsen an ovalen Flächen
Zylinder r 10 h 30 und Kegelstumpf r 10 → 5 h 30, Maßstab (1,6; 1; 1). Punkt bei Parameter t auf der Ellipse.

| Befehl | ovaler Zylinder, z 15 | ovaler Kegelstumpf, z 12 |
|---|---|---|
| Tangential an Punkt, t 40° | (12,257; 6,428; 15), Normale (0,597; 0,802; 0) | (9,805; 5,142; 12), Normale (0,585; 0,785; 0,204) |
| t 120° | (−8; 8,660; 15), Normale (−0,339; 0,941; 0) | (−6,4; 6,928; 12), Normale (−0,334; 0,926; 0,178) |
| Achse lotrecht an Punkt | Normale wie oben | Normale wie oben |
| Achse durch Fläche | Z durch (0; 0; 0) | Z durch (0; 0; 15) |
| Tangentialebene mit Winkel (0, 30, 45, 90) | Fehler „input face is not cylindrical“ | gleicher Fehler |
| Ebene im Winkel durch die Achse der Fläche | Fehler „curvedFace must be a cylindrical or conical face“ | gleicher Fehler |

Normale = echte Flächennormale, U quer zur Achse.
**Lotrechte Ebene** (`setByPerpendicularToPlane`): Am ovalen Zylinder kommt ohne Fehler immer die Ebene durch den Ursprung mit Normale Z heraus, egal welcher Abstand, welche Richtung oder welcher Punkt. Das ist ein leerer Vorgabewert, kein Ergebnis: nur im Fenster. Zum Vergleich runder Zylinder r 10: Abstand 5 läuft als **Bogenlänge** (5/10 rad, Normale (−0,878; −0,479; 0)).
**Folge:** Tangential an Punkt und lotrechte Achse stimmen mit der Flächennormalen. Tangentialebene mit Winkel lehnt die Schnittstelle an ovalen Flächen ab.

## Teil T-A

### T-A19 Mehrere Körper teilen, Werkzeug schneidet nur einen ganz durch
Zwei Würfel 20³ bei x 0 und x 30. Werkzeug bei z 10, reicht von x −5 bis 40, geht also durch den ersten ganz und durch den zweiten halb.

| Fall | Ergebnis |
|---|---|
| Linie, ohne „erweitern“ | Würfel 1: 4000 + 4000. Würfel 2 hat danach **0 Flächen und Volumen 0**, Schritt heil, keine Warnung |
| Körper in anderer Reihenfolge angelegt | gleich; auch nach „alles neu berechnen“ |
| Werkzeug als Flächenkörper | gleich |
| Linie, mit „erweitern“ | vier Körper je 4000 |
| nur Würfel 2 gewählt, ohne „erweitern“ | Fehler „Kein Schnittpunkt zwischen Ziel(en) und Trennwerkzeug.“ |

Der leere Körper ist ein Fehler von Fusion (Körper verloren oder nur in der Schnittstelle leer: nur im Fenster zu sehen).
**Folge:** Nicht nachbauen. Der zweite Körper bleibt ganz; ein Hinweis ist sinnvoll, weil der Einzelfall in Fusion ein Fehler ist.

### T-A22
Siehe T-B4: „Bis“ an ovaler Fläche geht.

## Teil O

### O-A2 Rundung an Schnittkanten, Fälle 8 bis 13 gegengeprüft
Aufbau wie in `2026-12-17-tp6-raumkurven-design.md`, „Messwerte Etappe 2“. Alle Schnittkanten zwischen den beiden runden Flächen, jetzt mit sehr hoher Genauigkeit.

| Fall | ohne Rundung | r = 1 | r = 0,5 | alter Wert r = 1 (geringe Genauigkeit) |
|---|---|---|---|---|
| 8 | 12100,653 | 12092,954 (5 F) | 12098,840 | 12092,939 |
| 9 | 12908,377 | 12910,981 (5 F) | 12909,145 | 12910,904 |
| 10 | 6602,552 | 6570,458 (6 F) | 6595,948 | 6570,466 |
| 11 | 7137,891 | 7130,890 (5 F) | 7136,143 | 7130,890 |
| 12 | 6147,971 | Fehler | Fehler | Fehler |
| 13 | 11982,445 | **11970,952** (6 F, eine Freiformfläche über beide Kanten) | 11979,337 | 11972,167 |

Fehler Fall 12: „Kanten mit mehr als zwei angrenzenden Flächen können nicht abgerundet werden.“
Die Fusion-Werte ohne Rundung weichen bis 1,7e-5 vom exakten Integral ab. Die Rundung ändert teils nur wenige mm³, darum besser die **Differenz** zum Körper ohne Rundung vergleichen.
**Folge:** Zielwerte dieser Tabelle nehmen, besonders bei Fall 13.

### O-A-II 1830 Export mit ausgeblendeten Körpern
Nicht gemessen: Dafür müsste exportiert werden, das war für diese Messung ausgeschlossen.
