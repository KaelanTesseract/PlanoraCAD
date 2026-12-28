# TP 12 Muster und Spiegeln: Messung in Fusion

Fusion 2707.1.38, 2026-12-26, nur über die Schnittstelle, Parametrikmodus, eigene Dokumente ohne Speichern. Maße in mm. Quellen für Felder und Reihenfolge: Fusion-Hilfe „Pattern reference“, „Mirror reference“, „Mirrors and patterns“ und die Schrittseiten dazu. Was aus der Schnittstelle stammt, kann im Fenster anders heißen oder anders vorbelegt sein; das steht jeweils dabei.

## Namen und Befehle

Rechteckige Anordnung, Runde Anordnung, Anordnung auf Pfad, Spiegeln. Schritte heißen `R-Anordnung1`, `C-Anordnung1`, `Pfadanordnung1`, `Spiegeln1`. In der Skizze gibt es nur Rechteckige und Runde Anordnung sowie Spiegeln; **eine Anordnung auf Pfad gibt es in der Skizze nicht** (weder als Befehl noch in der Hilfe).

## Lage der Exemplare

`n` = Anzahl mit Original, `d` = Eingabe, `k` = Nummer, Original = 0.

| Fall | Schritt | Lagen |
|---|---|---|
| R Abstand | `d` | 0 … n−1 |
| R Ausdehnung | `d/(n−1)` | 0 … n−1 |
| R symmetrisch, Abstand | `d` | n=3: −1,0,1 · n=4: −1,0,1,2 (Überzähliges in Plusrichtung) |
| R symmetrisch, Ausdehnung 60 | n=3: 60 · n=4: 30 | wie oben; `d` ist die längere Seite, also `d/⌊n/2⌋` |
| C 360° | `360/n` | gegen den Uhrzeigersinn |
| C Winkel ≠ 360° | `w/(n−1)` | 0 … n−1, letztes liegt auf dem Winkel; negativ = andersherum |
| C symmetrisch 90° | n=3: 45° · n=4: 30° (`w/(n−1)`) | n=4: −2,−1,0,1 (Überzähliges in Minusrichtung) |
| C symmetrisch 360° | `360/n` | n=4: −2,−1,0,1 |
| Pfad Abstand | `d` | 0 … n−1 |
| Pfad Ausdehnung | `d/(n−1)` | auch auf geschlossenem Pfad: Das letzte Exemplar liegt auf dem Original |
| Pfad symmetrisch, Abstand | `d` | n=4: −2,−1,0,1 (Überzähliges in Minusrichtung) |
| Pfad symmetrisch, Ausdehnung 40 | n=3: 40 · n=4: 26,67 (`2d/(n−1)`) | wie oben |

- Negativer Abstand geht bei R (Gegenrichtung). Beim Pfad lehnt die Schnittstelle ihn ab („distance should be greater or equal to zero“).
- Abstand 0 legt alle Exemplare aufeinander, ohne Fehler. Überlappen ist erlaubt, die Körper bleiben einzeln.
- Kreiswinkel nur −360…360 und nicht 0, sonst Fehler. Anzahl 2,4 wird zu 2; Anzahl 1 lässt nur das Original; 0 lässt ebenfalls nur das Original.
- Ohne zweite Achse steht Richtung 2 senkrecht auf Richtung 1: Z × Richtung 1, bei Richtung 1 = +Z gilt +X, bei −Z gilt −X. Die Nachbarflächen einer Kante und die Ebene einer Skizze zählen nicht (nachgemessen an 12 Kanten, 3 Achsen und 12 Skizzenlinien). Bei Kanten läuft Richtung 1 in Fusion mit dem Umlauf der ersten Nachbarfläche; das ist innere Reihenfolge und bei uns nicht nachgebildet. Sind beide Achsen parallel, gilt für Richtung 2 ebenfalls die Senkrechte.
- Reihenfolge: erst Richtung 1, dann Richtung 2 (`(0,0),(1,0),(0,1),(1,1)…`).
- Parameter: Anzahl 1, Anzahl 2, Abstand 1, Abstand 2; Kreis: Anzahl, Gesamtwinkel. Alle nehmen Formeln.

## Pfad: Lage und Drehung

Pfad `P(s)` mit Tangente `T(s)`, Länge `L`, Start `s0 = Start·L` (Anteil 0…1).

- Verschiebung des Exemplars: `P(s) − P(s0)`. Der Körper muss nicht auf dem Pfad liegen.
- Über die Enden hinaus läuft der Pfad gerade in Tangentenrichtung weiter.
- „Identisch“: nur Verschiebung. „Pfadrichtung“: zusätzlich Drehung von `T(q)` nach `T(s)` um `q`; `q` ist der Punkt des Pfads, der der Mitte des Objekts am nächsten liegt. Nachgerechnet an Linie+Bogen bei s = 30, 60, 90, 120 und bei Start 0,8; ein um 10 mm versetzter Körper ergibt dieselben Matrizen.
- Mit Start ≠ 0 rechnet die Schnittstelle den Schritt als `d − s0` statt `d` (L=100, Start 0,5: d=20 → −30, d=10 → −40, d=30 → −20; Ausdehnung 40, n=3 → −5). Das Fenster rechnet genauso (F2, unten).

### Nachmessung für Etappe 2

- **Ein gemeinsamer Bezug für alle Objekte.** `q` gehört zur Mitte der gemeinsamen Hülle aller gewählten Körper, nicht zum Schwerpunkt und nicht zu jedem Körper einzeln (L-Körper: Hülle (56 | 16,5), Schwerpunkt (50,2 | 10,7), Drehung 77,66° passt nur zur Hülle; ein Körper am Bogen dreht allein, zusammen mit einem Körper an der Linie nicht mehr).
- **Drehung im Raum läuft am Pfad mit**, Stück für Stück, auch über Ecken. Würfelkanten x→y→z: 0°, 90° um Z, dann 120° um (1, −1, 1)/√3. Die kürzeste Drehung von x nach z wäre 90° und ist es nicht.
- **Geschlossener Pfad:** Lage und Drehung laufen über den Umfang hinaus weiter im Kreis (Kreis r=20, Abstand 40, n=5: 114,6°, 229,2°, 343,8°, 458,4°).
- **Ecke genau getroffen:** Es gilt die Richtung des Stücks davor.
- **Laufrichtung:** Der Pfad beginnt am Ende, das den Objekten am nächsten liegt. Die Schnittstelle zählt den Startpunkt dabei aber weiter vom ursprünglichen Anfang und läuft so vom Pfad weg (Körper am fernen Ende, Start 0, Abstand 10: −10, −20 in gerader Verlängerung). Das ist sichtbar ein Fehler der Schnittstelle; „umkehren“ und Startpunkt widersprechen sich dort auch sonst („start point and flip direction set cannot work“).
- **Konstruktionsachse als Pfad** nimmt Fusion nicht an, nur Kanten und Skizzenkurven.
- **Konstruktionsgeometrie:** `q` gehört zum Ursprung der Ebene, zur Mitte der gezeichneten Achsenstrecke (Ursprungsachse X: 12,125 mm) oder zum Punkt. Kopien der Ursprungsebenen heißen `Ebene1`, `Ebene2` … (fortlaufende Vorgabenamen). Aufeinanderliegende Kopien sind erlaubt.
- **Rechteckig mit Ebene oder Achse:** Eine gewählte Richtung, die in der Ebene liegt oder mit der Achse gleichläuft, ist bei Anzahl > 1 ein Fehler („Die ausgewählten Achsen sind komplanar“ / „kollinear“). Die freie zweite Richtung wird nicht geprüft. Beim Kreis gibt es keine solche Prüfung.
- **Spiegeln:** Achse in der Spiegelebene oder senkrecht dazu: Fehler. Punkt auf der Spiegelebene: Fehler. Eine Ebene, die die Spiegelebene schräg schneidet, geht. Bei der Ebene werden Normale und U gespiegelt.

## Körper

Kopien heißen wie beim Kopieren: `Klotz (1)`, `Klotz (2)`; Vorgabenamen zählen weiter (`Körper2`). Das Original bleibt unverändert. Mehrere Körper gehen in einem Schritt. Objekte müssen alle von einer Art sein. Wird die Quelle unterdrückt, ruht der Schritt mit (Zustand „unterdrückt“, ohne Meldung). Gelöschte Quelle: nicht gemessen.

Spiegeln: Vorgabe „Neuer Körper“. „Verbinden“ vereinigt jede Kopie mit ihrem Original, auch bei bloßer Flächenberührung; das Ergebnis ist das Original. Berühren sie sich nicht, bleiben zwei Körper mit Warnung „Verbinden nicht möglich, es wurden mehrere Körper erstellt“. Bei mehreren Körpern gilt das je Körper. Die eigene Seitenfläche darf Spiegelebene sein.

## Konstruktionsgeometrie

Nur **ein** Objekt je Schritt. Ebenen, Achsen, Punkte, auch die des Ursprungs. Kopien heißen `Ebene2`, `Achse2`, `Punkt2`. Spiegeln: Normale wird mitgespiegelt; eine Ebene, die auf der Spiegelebene liegt oder senkrecht zu ihr steht, ist ein Fehler.

## Features

Platte 100×40×10, Loch oder Zapfen r=4 bei x=10.

| Fall | Optimiert | Identisch | Angepasst |
|---|---|---|---|
| Löcher ganz auf der Platte | geht | gleich | gleich |
| Loch halb über die Kante | halbes Loch | gleich | gleich |
| Einzelne Löcher neben der Platte | fallen still weg | gleich | gleich |
| **Kein** Exemplar trifft | Fehler „konnten nicht mit dem ursprünglichen Körper geschnitten werden“ | gleich | gleich |
| Zapfen halb über die Kante | fällt still weg | halb überstehend verbunden | wie Identisch |
| Zapfen ganz daneben | fällt still weg | eigener neuer Körper | wie Identisch |
| Überlappende Löcher | geht | gleich | gleich |
| Zweiter Körper, den das Original nicht trifft | bleibt ganz | bleibt ganz | bleibt ganz |
| Extrusion bis zu schräger Fläche | gleiche Höhe wie Original | gleiche Höhe | Höhe je Exemplar neu |
| Neuer Körper | neue Körper | gleich | gleich |
| Neuer Körper mit späterer Rundung, die nicht gewählt ist | Fehler | Kopie ohne Rundung | Kopie ohne Rundung |
| Zapfen, durch den später ein Loch geht (nicht gewählt) | Kopie mit Loch | Kopie ohne Loch | Kopie ohne Loch |
| Zapfen + Rundung | geht | gleich | gleich |
| Rundung allein | Fehler | Fehler „Keine abgerundete Kante gefunden“ | wie Identisch |
| Quader + Schale | geht | gleich | gleich |
| Zapfen und Loch, verkehrt herum gewählt | falsches Ergebnis (nur Löcher) | richtig, Reihenfolge der Zeitleiste | wie Identisch |
| Anordnung einer Anordnung | nicht messbar (Fehler der Schnittstelle) | geht | geht |
| Quelle unterdrückt | ruht mit (Zustand „unterdrückt“, ohne Meldung) | gleich | gleich |

Vorgabe der Schnittstelle: Angepasst. Spiegeln von Features: Loch, neuer Körper gehen in allen drei Arten.

### Nachmessung für Etappe 3 (2026-12-27, Schnittstelle, Richtung 2 fest auf 1)

Platte 100×40×10, Zapfen r=4, h=5 bei (20|20), Loch r=2 durch Zapfen und Platte, Rundung r=1. Volumen in mm³.

| Fall | Identisch | Angepasst |
|---|---|---|
| Q1 Zapfen + Loch, 3 im Abstand 5 | 40068,46 | interner Fehler |
| Q2a Zapfen + Fußrundung, 2 im Abstand 30 | 40514,04, 12 Flächen | gleich |
| Q2 wie Q2a, Abstand 80 (halb über der Kante) | 40511,20, 13 Flächen | gleich |
| Q3 wie Q2a, Abstand 120 (ganz daneben) | Fehler „Keine abgerundete Kante gefunden“ | 40257,02 und eigener Körper 246,24 |
| Q3b wie Q2a, 3 im Abstand 60 (einer daneben) | Fehler wie Q3 | 40514,04 und 246,24 |
| Q4 Zapfen + Deckelrundung, ganz daneben | Fehler wie Q3 | 40246,24 und 246,24 |
| Q4b wie Q4, halb über der Kante | 40492,47, 13 Flächen | gleich |
| Q5 Schnittmenge | interner Fehler | interner Fehler |
| Q6 Zapfen landet auf einem unbeteiligten Körper | eigener Körper 251,33, der andere bleibt ganz | gleich |
| Q7 Zapfen, 3 im Abstand 5 (überlappend) | 40623,49, 11 Flächen | gleich |
| Q8 Zapfen + neuer Körper, Abstand 20 | 40502,65 und zweimal 376,99 | gleich |
| Q9 Zapfen + Loch ganz daneben | interner Fehler | 40062,83 und 188,50 |

- **Reihenfolge (Q1):** Erst alle Kopien des ersten Schritts, dann alle Kopien des zweiten. Rechnerisch: ohne Zufüllen 40058,01; gemessen sind genau einmal 10,45 mehr. Der zweite Zapfen füllt also das Originalloch zum Teil, der dritte das zweite Loch nicht.
- **Fußrundung ohne Platte (Q3):** Bei „Angepasst“ wird die untere Kante der freien Kopie gerundet, es fehlen 5,09 mm³.
- Ein interner Fehler von Fusion ist kein gewolltes Verhalten.

### Grenzfälle zu Etappe 3 (2026-12-28, Schnittstelle, Richtung 2 fest auf 1)

| Fall | Identisch | Angepasst |
|---|---|---|
| Start „Objekt“ an einer schrägen Fläche (auch mit Versatz) | Kopie nur verschoben | jede Kopie beginnt auf der Ebene der Fläche an ihrem Ort, auch neben dem Körper |
| Rundung mit einer eigenen und einer fremden Kante | nur die eigene Kante wird wiederholt | gleich |
| Körper zwischen Loch und Anordnung verschoben (0, 10, 3) | Kopien am alten Ort | gleich |
| Steg „Auf Objekt“ bis an einen Pfosten, nur der Steg angeordnet | Länge bleibt 20 | Kopie endet am Pfosten (10) |
| Steg und Pfosten zusammen, linear und rund | Länge bleibt 20, Ziel wandert mit | gleich |
| Start „Objekt“ an der schrägen Fläche eines mit angeordneten Körpers | nur verschoben | gleich |

## Flächen

Lochwand: geht, auch halb über die Kante; daneben fällt still weg. Zapfenflächen: ganz auf der Platte gehen sie, halb oder ganz daneben fallen sie still weg. Überlappende Löcher gehen. Deckfläche allein: Fehler wie „kein Exemplar trifft“. Das Verhalten ist genau das von „Optimiert“.

### Nachmessung für Etappe 4 (2026-12-28, nur Schnittstelle)

Platte 100×40×10, „Stufe z“: ab x = 50 so hoch. Loch und Zapfen r = 4 bei (20|20), Kopie 60 weiter, wenn nichts anderes steht. Volumen in mm³. Die Rechenart ändert bei Flächen nichts (e18: dreimal 33407,43).

**Regel.** Die Kopie wird an ihren offenen Rändern mit ihren eigenen Trägern verlängert, bis sie den Körper verlässt (Abzug) oder überall auf ihm steht (Zapfen). Ränder zu nicht gewählten Flächen, die das Werkzeug abschließen, schließt die Nachbarfläche.

| Fall | Ergebnis |
|---|---|
| a1 / a2 Durchgangsloch auf Stufe 18 / 6 | 54592,57 (18 tief) / 31195,75 |
| a3 / a4 Sackloch t 6 auf Stufe 18 / 6 | 54994,69 (Boden bleibt bei z = 4) / 31597,88 |
| a5 / a6 Zapfen h 12 auf Stufe 18 / 6 | 56804,25 (oben gleich) / 33407,43 |
| b1, b3, b4 Schräge 10→30: Loch, Zapfen auf, Zapfen ab | 77989,38 / 81005,31 / 81507,96 |
| c1 nur Mantel des Sacklochs, c3 nur Mantel des Zapfens | wie mit Boden: 39396,81 / 40502,66 |
| c2 nur Boden | Fehler „kein Exemplar geschnitten“ |
| d1 Randtasche 10×12×6 längs 60; d2 nach innen 20 | 38560 / 38080 (Tasche reicht bis zum Rand) |
| d3 Randtasche 5 nach außen, d5 Nut längs verschoben | Fehler „kein Exemplar“ (nichts Neues) |
| d4 Nut durch, 3 im Abstand 30 | 32800, 18 Flächen |
| e1 U-Profil, Loch nur im oberen Schenkel; e2 Schenkel am Ziel dicker | 82994,69 (unterer bleibt ganz) / 90743,36 |
| e3b Sackloch, Ziel liegt ganz darunter | Fehler „kein Exemplar“ |
| e4 / e4b Zapfen / Sackloch genau über der Stufenkante | 57005,31 / 55195,75 |
| e5 Zapfen im großen Sackloch | wächst bis zu dessen Boden, 39597,88 |
| e5b, e5c, e5d Durchgangsloch unter dem Fuß, auch klein oder nur am Rand | fällt weg |
| e6 / e6b kegeliges Sackloch / kegeliger Zapfen (20°) auf Stufe 18 / 6 | 53522,94 / 32591,77 (Kegel läuft weiter) |
| e7, e7b, e7c Zapfen h 12 mit Fußrundung r 1 auf 10, 18, 6 | 41217,76 / 56815,64 / 33418,82: Rundung sitzt am neuen Fuß |
| e7d Kopfrundung auf Stufe 6 | 33397,25 |
| e9 / e9b Loch + Zapfen, Abstand 60 / 80 | 40251,33 / 40062,83: nur der Zapfen fällt weg |
| e10 Wände zweier Körper; e10b Kopie trifft nur einen anderen Körper | jeder seinen eigenen / Fehler |
| e11 alle Flächen eines Körpers | neuer Körper |
| e15, e15b Tasche mit einer oder zwei von vier Wänden | Fehler „kein Exemplar“; e15c vier Wände ohne Boden geht (37600) |
| f1, f1b Durchgangsloch, Kopie 5 / 15 höher | beide ganz durch (38994,69) |
| f2, f2b, f3 Zapfen h 5, Kopie 3 / 20 höher, 3 tiefer | 40653,45 / 41507,96 / 40351,86; 8 tiefer fällt weg |
| f4, f4c, f4d Sackloch 3 höher, 3 tiefer, 6 tiefer | 39547,61 / 39246,02 / 39195,75; 8 höher fällt weg |
| f5 Stufenloch, nur obere Wand | Fehler „bilden kein anordnungsfähiges Objekt“; f5b nur untere: 39597,88 |
| g1 Zapfen mit späterem Loch (Flächen oder Optimiert) | 40251,33, 13 Flächen: Kopie hohl, Platte darunter nicht gebohrt |
| g1c nur Mantel davon; g2, g3 Zapfen und Loch zusammen | Fehler „kein anordnungsfähiges Objekt“ |
| g4, g4b, g4c Zapfen + Fußrundung, Optimiert (Q2a, Q2, Q3b) | 40514,04 / Fehler / 40514,04 |
| g4d Fußrundung auf Stufe 6: Optimiert | 32715,11; Identisch Fehler; Angepasst 32257,02 und 246,24 |
| g4g Fußfase auf Stufe 6 | 33162,39 (Fase läuft als Kegel weiter); g4h Kopffase 40479,62 |
| g5, g5b, g5c Loch mit gerundeter Oberkante: 60, halb über Kante, Stufe 6 | 38983,30 / 39234,53 (13 Flächen) / 31184,36 |
| g6 neuer Körper; g6b mit nicht gewählter Rundung; g7 Quader + Schale | neuer Körper / Fehler / neuer Körper |
| g8 Zapfen bündig mit der Plattenseite | Fehler; mit zweiter Richtung zerstört Fusion die Platte (nicht nachbauen) |
| g9, g11, g12 | interner Fehler der Schnittstelle |
| g10 Spiegeln, Zapfen auf Stufe 6, Optimiert | 32703,72 |

Nachmessung beim Handtest (Zapfen r 6, h 10, „Optimiert“, um 60; was später kam, ist nicht gewählt):

| Fall | Ergebnis |
|---|---|
| h1, h2 Sackloch im Zapfen (auch mit Fußrundung), auch auf Stufe 18 / 6; h6, h7 Stufenloch | Fehler „kein anordnungsfähiges Objekt“ |
| h3 / k4 Loch t 15 bis in die Platte, ohne / mit Fußrundung 2 | 41947,79 (14 Flächen) / 42017,33 (16) |
| k1, k3 Durchgangsloch r 2,5 mit Fußrundung 2, eben / auf Stufe 6 | 41742,44 (15) / 34116,29 (17) |
| k2 wie k1 auf Stufe 18 (nur noch 2 hoch) | 56994,74 (16) |
| k5 Durchgangsloch ohne Rundung auf Stufe 6 | 34046,75 (15) |
| h8 kleiner Zapfen später obendrauf | 42375,04 (12): Kopie ohne Aufsatz, Deckfläche zu |
| h9 Querloch durch den Zapfen | 42093,10 (12): Kopie mit Querloch |
| i3 Tasche, später Durchgangsloch im Boden | 38592,57 (11): Kopie mit geschlossenem Boden |
| i1, i2, k6 Zapfen oder Sackloch in der Tasche, Randrundung | interner Fehler von Fusion, nicht maßgeblich |

### Nachmessung für Etappe 5 (2026-12-28, nur Schnittstelle, je Fall ein eigenes Dokument)

Platte 100×40×10, Bohrung oder Loch bei (20|20) von oben, M6×1 6H, Loch r=2,5, Zapfen r=3 mit h=12 und M6×1 6g. Zahlen sind Volumen in mm³ und Flächen. „R“ und „L“ ist die Gangrichtung der Kopie eines Rechtsgewindes. Mehrere Bauteile in einem Dokument lassen die Schnittstelle bei Gewindebohrungen mit einem internen Fehler scheitern; das ist kein Verhalten von Fusion.

| Fall | Optimiert | Identisch | Angepasst |
|---|---|---|---|
| a1 Sackbohrung d6 t5, 3 im Abstand 30 | 39524,92 (12) | gleich | gleich |
| a2 „Alle“, Kopie beginnt im höheren Teil | 59151,77 | 59434,51 | 59434,51 (nur ab der Ebene) |
| a3 „Alle“, Kopie im dickeren Teil | 59151,77 (10) | 59434,51 (11, Sackloch) | 59151,77 (10) |
| a4 halb über der Kante | 39762,46 | gleich | gleich |
| a5 einzige Kopie ganz daneben | Fehler | Fehler | Fehler |
| a6 „Bis“ zu schräger Ebene | 98770,08 | 98770,08 | 98695,87 (Tiefe je Kopie neu) |
| a7 zweiter Körper, den das Original nicht trifft | bleibt ganz | gleich | gleich |
| a8 Senkung; a9 zwei Skizzenpunkte | 78486,33 (14); 39049,84 (18) | gleich | gleich |
| g1 M6 modelliert, 2 im Abstand 40 | 39524,31 (14) R | gleich R | gleich R |
| **g2 gespiegelt** | 39523,10 **L** | 39523,10 **R** | 39524,91 **R** |
| u7, u8 Linksgewinde | – | – | bleibt links, auch gespiegelt |
| g3 halb über der Kante | 39642,19 (54) | 39643,62 (54) | 39643,62 (54) |
| g4 kosmetisch | Linie an allen Kopien | gleich | gleich |
| g5 „Alle“, dickerer Teil | 59283,06 (Gewinde wächst mit) | 59530,03 (Tiefe 10) | 59330,56 (Bohrung 20 tief, **Gewinde nur 10**) |
| **u4, w1** „Alle“ mit vollem Gewinde (modelliert, kosmetisch), dünnerer Teil | 27666,02; 27721,25 | **Fehler „Gewindetiefe überschreitet Bohrungstiefe“** | wie Identisch |
| w2 wie u4 mit Gewindelänge 3 | 27696,49 | 27701,01 | 27701,01 |
| u1 einzige Kopie daneben | Fehler | Fehler | Fusion zerstört das Original (nicht nachbauen) |
| w3 dritte Kopie daneben | fällt weg | fällt weg | fällt weg |
| w4 zwei Punkte, einer daneben | 39287,36 (18) | gleich | gleich |
| w5 kosmetisch + Fase 0,5 | 39597,57 (10) | gleich | gleich |
| u2 Sackloch t8, Gewinde 5 ab 1 | 39630,60 (20) | 39630,24 | 39630,60 |
| u3 zwei Richtungen; u6 Anordnung einer Anordnung; u9 rund (3 auf 180°) | 38574,72; 39048,01; 39286,55 | gleich | gleich |
| x3 sich überschneidende Gewinde, 3 im Abstand 6,5 | 39285,24 (18) | gleich | gleich |
| u5 Flächen der Gewindebohrung anordnen | 39524,31 (14) R | – | – |
| y1 Gewindebohrung auf der Spiegelebene (allein 39762,45) | 39742,49 (108 Flächen, zerstört) | 39731,14 (zweites Gewinde darin) | 39762,45 (unverändert) |
| y2 Bohrungen bei 20 und auf der Ebene | 39265,59 (116) | 39254,24 (20) | 39287,36 (18) R |

Schritt „Gewinde“ (modelliert, wo nicht anders gesagt), zusammen mit der Extrusion gewählt:

| Fall | Optimiert | Identisch | Angepasst |
|---|---|---|---|
| t1 Loch + Gewinde | 39525,51 (14) R | gleich | gleich |
| t1m gespiegelt | 39526,71 L | 39526,71 R | 39526,71 R |
| w7 Teilgewinde 4 ab 1 gespiegelt | 39571,10 (18) | gleich | gleich |
| **t2, t3, x2 nur das Gewinde** (ohne oder mit Loch an der Stelle) | Fehler / Gewinde wird eingesetzt | **nichts geschieht, kein Fehler** | wie Identisch |
| t4 Zapfen + Außengewinde | 40529,23 (16) | gleich | gleich |
| t5 halb über der Kante | Fehler | 40529,56 (17) | 40529,56 (17) |
| **t6 ganz daneben** | Fehler | freier Zapfen **ohne** Gewinde 339,29 | freier Zapfen **mit** Gewinde 264,83 |
| t7 nur der Zapfen | Kopie mit Gewinde 40529,23 | glatt, 40603,48 | glatt, 40603,48 |
| t8 kosmetisch M5 auf r=3 | Kopie auf Maß r=2,45: 40452,76 | gleich | gleich |
| w8 Extrusion „Alle“, dünnerer Teil | 27666,02 | 27669,96, kein Fehler | 27669,96 |
| x1 Extrusion „Alle“, dickerer Teil | 59283,06 | 59530,03 (Tiefe 10) | 59292,20 (**Gewinde über die ganze Wand**) |
| w9 Loch + Gewinde halb über der Kante | 39645,42 (54) | 39643,99 (54) | 39643,99 (54) |

- **Gangrichtung:** „Identisch“ und „Angepasst“ schneiden das Gewinde an der Kopie neu und behalten seine Richtung. „Optimiert“ kopiert Flächen, dort wird aus rechts beim Spiegeln links.
- **Länge:** Bei der Bohrung gilt die Gewindelänge des Originals, beim Schritt „Gewinde“ mit voller Länge die Wand der Kopie.

## Im Fenster gemessen (Fusion 2707.1.38, 2026-12-27)

Pfad: Linie 40, Viertelbogen r = 20, Linie 40, Ecke, Linie 40; L = 151,416 mm; Würfel 6 mm am Anfang.

- **F1 Vorbelegung (Pfad):** Unterdrückung aus, Menge 3 (Feld erst sichtbar, wenn der Abstand nicht 0 ist), Abstand 0, Startpunkt 0, Verteilung „Größe“, eine Richtung, Ausrichtung „Identisch“. Rechteckig und rund nicht nachgemessen.
- **Pfadwahl:** Ein Klick auf eine Skizzenkurve nimmt den ganzen zusammenhängenden Pfad, auch über die Ecke. Ein Klick auf eine Körperkante nimmt nur die Tangentenkette. Ein Klick auf eine angrenzende Kante verlängert.
- **F2 Startpunkt:** Der Abstand zählt ab dem Anfang des Pfads. „Größe“: Schritt (d − s0)/(n − 1); d = 60, Start 0,2 → Versatz (14,802 | 0,657), (26,546 | 9,194). „Abstand“: Schritt d − s0; d = 40 → (9,717 | 0), (19,056 | 2,314). d < s0 oder negativ: Feld rot, OK grau, keine Vorschau.
- **Verteilung umschalten:** bei Startpunkt 0 mal oder durch (n − 1) (40 ↔ 80).
- **F3 Unterdrücken:** Kästchen an jeder Kopie, keines am Original. Sinkt die Anzahl, sind abgewählte Kopien dahinter vergessen. Häkchen aus blendet nur die Kästchen aus.
- **F4 Umkehren:** kein Knopf. Der Pfeil hinter den Startpunkt gezogen dreht die Richtung um; Startpunkt und Abstand zählen dann vom anderen Ende (Start 0,4 → 0,60, Abstand 95,708).
- Offen: „Symmetrisch“ mit Startpunkt 0 zeigte in Fusion keine Vorschau, nicht weiter gemessen.
