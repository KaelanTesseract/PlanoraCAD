# TP 13 Etappe 4 „Verjüngung“ – Messung in Fusion

Stand 2026-12-26, Fusion 2707.1.38, nur über die Schnittstelle, eigenes ungespeichertes Dokument. Feldnamen aus der deutschen Fusion-Hilfe (Referenz „Verjüngung“). Quader 40×30×20 mit Ecke im Ursprung (V 24000), wenn nichts anderes steht; „rechts“ ist die Fläche x = 40. Ältere Fälle D1–D8: Entwurf §9.

## Fenster (Hilfe)

| Feld | Inhalt | Wann |
|---|---|---|
| Typ | Feste Ebene, Trennfuge | immer |
| Zugrichtung | Ebene oder ebene Fläche; umkehren per Knopf oder Griff | immer |
| Winkelmodus | Relativ (Vorgabe), Absolut | Feste Ebene |
| Trennwerkzeug | Ebene, Fläche, Kante, Skizzenkurve | Trennfuge |
| Flächen, Tangentenkette | Vorgabe an (Schnittstelle) | immer |
| Verjüngungsseiten | Eine Seite, Zwei Seiten, Symmetrisch | Feste Ebene; Trennfuge fixieren |
| Trennfugentyp | Trennfuge fixieren, Trennfuge verschieben | Trennfuge |
| Richtung | Winkel oberhalb, Winkel unterhalb, Beide | Trennfuge verschieben |
| Feste Kanten | Kanten, die sich nicht verformen | Trennfuge verschieben |
| Winkel / Winkel 1, Winkel 2 | | immer |

## Feste Ebene

| Fall | Ergebnis |
|---|---|
| A1 rechts, XY, 5° | V 23475,0680: oben x = 38,2502 (Körper wird in Zugrichtung schmaler) |
| A2 umgekehrt / A3 −5° | V 24524,9320, beide gleich |
| A4 Bodenfläche als Ebene, 5° | V 24524,9320: Zugrichtung ist die äußere Normale (−Z) |
| A5 Deckel als Ebene, 5° | V 24524,9320: Deckelkante bleibt, unten x = 41,7498 |
| A6 Deckel gegen XZ, 5° | V 22425,2041 |
| A7 Deckel gegen XY (quer zur Zugrichtung) | Fehler |
| A8 0° | V 24000, kein Fehler |
| A9 89° | V 418,9216, F 5 |
| B6 Ebene z = 8, 5°/3° | V 23760,7130, F 7: Winkel 1 liegt auf der Seite der Ebenennormalen |
| B7 wie B6, umgekehrt | V 24239,2870: die Seiten tauschen nicht, nur die Neigung |
| B8 symmetrisch 5°, umgekehrt | V 24272,9646 |
| G1 Durchgangsbohrung r 5 in der Mitte, 5° | V 21815,3720: Bohrung wird in Zugrichtung weiter (r 6,7498) |
| G2 Bohrung, z = 8, symmetrisch | V 22125,4010, F 8 |
| G3 Bohrung und rechts zusammen | V 21290,4400 |
| G4 Bohrung 30°, umgekehrt | V 23773,2751: Kegelspitze bei z = 8,6603, die Bohrung geht nicht mehr durch |
| J4 rechts 10°, danach relativ 3° symmetrisch an z = 8 | V 22772,8284 |

## Trennfuge

| Fall | Ergebnis |
|---|---|
| B1 Linie z = 8, fixiert, eine Seite 5° | V 23811,0245, F 7: nur oberhalb geneigt |
| B4 wie B1, umgekehrt | V 24188,9755: weiter oberhalb |
| B2 symmetrisch 5° / B3 5°/3° | V 23727,0354 / 23760,7130 (wie Ebene z = 8) |
| C1 schräge Linie z = 6→12, eine Seite | V 23837,2711: ebene Fläche durch die Linie, in jedem Schnitt y = fest genau 5° |
| C2 schräg, symmetrisch | V 23727,0354 |
| C6 Linie ragt über die Fläche hinaus | wie B2 |
| F1 Linie liegt in XZ statt auf der Fläche | wie B2: Eine Skizzenkurve schneidet senkrecht zu ihrer Skizzenebene |
| H1–H3 Ring in der Ebene z = 8 | Fehler: Senkrecht zur Skizze schneidet er die Seiten nicht |
| E1 verschieben, Winkel oberhalb | V 24314,9592: Oberkante bleibt, Fuge bei x = 41,0499, untere Fläche folgt bis zur alten Unterkante |
| E2 verschieben, unterhalb | V 24209,9728: Fuge bei x = 40,6999 |
| E3 verschieben, beide | V 24356,9537: Fuge bei 41,0499 (die weitere), unten x = 40,3500 |
| E4 / E5 / E6 oberhalb umgekehrt / unterhalb umgekehrt / oberhalb −5° | V 23685,0408 / 23790,0272 / 23685,0408 |
| E7 beide, Unterkante fest | V 24314,9592: untere Fläche folgt nur |
| E8 oberhalb, Unterkante fest | wie E1 |
| C2b schräge Linie, verschieben oberhalb | V 24288,6831: untere Fläche wird windschief |
| C5 Linie kürzer als die Fläche | Fusion hängt und stürzt ab |

Nicht gemessen (Messung nach dem Absturz beendet, wie mit Dennis abgesprochen): Trennlinien mit Knick, Stufe oder Bogen; Kanten als Trennwerkzeug; Kugel und Torus; Grenzen des Winkels; waagerechte Rundung am Deckel; beide Kanten fest.
