# Fragen, die nur das Fusion-Fenster beantwortet

Stand: 29.12.2026. Alles hier zeigt weder die Schnittstelle von Fusion noch die öffentliche Autodesk-Hilfe eindeutig. Bis zur Antwort bleibt PlanoraCAD, wie es ist. Die Nummern stehen so in `2026-12-28-restpunkte-bestand.md` und `../offene-punkte.md`.

**Ablauf:** Fusion auf Deutsch, Einheit mm, Konstruktionsverlauf an. Je Block ein leeres Dokument, nichts speichern (Ausnahme Block H: Eine Zeichnung braucht ein gespeichertes Dokument). Die Blöcke bauen auf wenigen Probekörpern auf und lassen sich der Reihe nach in einem Durchgang erledigen. Zum Ablesen reicht je Frage ein Satz oder ein Bildschirmfoto.

**Probekörper**

| Kürzel | Aufbau |
|---|---|
| P1 | Quader 100 × 60 × 20, unten auf XY |
| P2 | P1 mit durchgehender Bohrung Ø 10 in der Mitte der Deckfläche |
| P3 | Zylinder r 10, h 30, mit „Maßstab“, nicht einheitlich, X 1,6 (Oval 32 × 20) |
| P4 | Zwei Quader 20 × 20 × 20 mit 10 mm Abstand, dazu ein ausgeblendeter dritter zwischen ihnen |

## A. Bohrung und Gewinde

1. **T-A4 Vorauswahl:** P1. Deckfläche anklicken, erst dann H drücken. Ist die Fläche gewählt, und sitzt schon ein Bohrpunkt (wo)? Abbrechen, eine Kante vorwählen, H drücken: Was steht im Fenster?
2. **T-A4 „Aus Skizze“:** Skizze mit drei Punkten auf P1, H, Platzierung „Aus Skizze“, alle drei wählen. Steht im Fenster eine Zahl oder eine Liste? Lässt sich ein Punkt durch einen zweiten Klick abwählen? Dann die Skizze bearbeiten, einen Punkt löschen, die Bohrung wieder öffnen: Was steht da?
3. **T-A4 Bezugskanten:** H, Platzierung „An Punkt“, auf die Deckfläche klicken, zwei Kanten als Bezug. Bleiben die Kanten farbig, solange das Fenster offen ist?
4. **„Modelliert“ merken:** P2. „Gewinde“ auf die Bohrung, Haken „Modelliert“ setzen, OK. „Gewinde“ noch einmal öffnen: Ist der Haken gesetzt? Dasselbe nach einem Neustart von Fusion. Dasselbe bei „Bohrung“ mit Gewinde.
5. **Vorgaben:** Welche Gewindeart, Größe und Klasse schlägt „Gewinde“ an P2 (Ø 10) vor?
6. **T-B1 Langloch:** Langloch 30 × 10 durch P1, eine der beiden runden Wände mit „Gewinde“ (nicht modelliert). Sieht man die Gewindelinie an beiden Enden der Wand oder nur an einem?
7. **T-B5 schräger Schnitt:** P2 mit kosmetischem Gewinde M10. Körper mit einer um 30° gekippten Ebene durch die Bohrung teilen. Endet die Gewindelinie am Schnitt oder steht sie über? Beide Hälften ansehen. Danach beide Hälften verbinden: Ist an der Trennstelle eine Lücke oder Doppellinie zu sehen?
8. **T-D5 Linie nach einer Fase:** P2, Gewinde M10 kosmetisch, danach Fase 1 an der oberen Bohrungskante. Wird die Gewindelinie kürzer?
9. **T-D7 Linie nach „Maßstab“:** P2 mit kosmetischem Gewinde einheitlich mit Faktor 2 skalieren. Geht die Linie mit?
10. **Senkmaße Sechskant:** „Bohrung“, Bohrungstyp „Senkung zylindrisch“, Durchgangsloch, Schraube „Sechskantschraube“ (ISO). Durchmesser und Tiefe der Senkung ablesen bei M14, M18, M22, M27, M33 und M64. Fehlt eine Größe, das notieren.
11. **Senkmaße Zoll:** Genauso (ANSI, Zylinder- und Senkkopf) bei #12, 9/16, 1 1/8, 1 1/4, 1 3/8 und 1 1/2.
12. **Senkmaße metrisch, Zylinder- und Senkkopf:** alle Größen, die Fusion anbietet und PlanoraCAD mit „keine Maße“ meldet: M14, M18, M22, M27, M33 und größer.

## B. Drücken/Ziehen, Fläche versetzen, Flächen verschieben

13. **T-A14 Knöpfe:** Liegen „Drücken/Ziehen“, „Fläche versetzen“ und „Fläche ersetzen“ ab Werk als Knopf in der Leiste „Ändern“? Welche der drei stehen im Rechtsklick-Menü einer Fläche?
14. **T-A15 Hervorhebung:** Skizze mit zwei Kreisen auf P1, Q drücken, Zeiger über ein Profil halten. Wird das Profil farbig? Q auf eine Rundung r 3: Ist ein Pfeil zu sehen, und in welche Richtung zeigt er?
15. **T-D4 „Automatisch“ an Fasen:** P1, Fase 2 an einer Kante. Q auf die Fasenfläche, 1 eingeben. Ändert Fusion die Fase (Zeitleiste ohne neuen Schritt) oder kommt „Fläche versetzen“ dazu?
16. **T-D4 „Automatisch“, Symmetrisch und Zwei Seiten:** Quader als Extrusion „Symmetrisch“ 20, Q auf die obere Endfläche, 5. Welches Maß steht danach in der Extrusion? Dasselbe mit „Zwei Seiten“ 10 und 10.
17. **T-D4 „Automatisch“ an versetzter Fläche:** P1, Q auf die Deckfläche, 5. Noch einmal Q auf dieselbe Fläche, 5. Neuer Schritt oder geänderter?
18. **T-D4 Oberseite mit Tasche:** P1 mit einer Tasche 20 × 20 × 5, Q auf die Deckfläche, 5. Bleibt die Tasche 5 tief oder wird sie 10?
19. **T-D4 schräge Wände:** Extrusion mit Verjüngung 8°, 9° und 10°. Q auf eine Seitenwand, 1. Ab welchem Winkel entsteht ein neuer Schritt?
20. **T-D4 Zapfen:** P1 mit verbundenem Zapfen r 4, Höhe 5. Q auf die Zapfenoberseite, −8. Verschwindet der Zapfen, entsteht eine Tasche, oder kommt eine Meldung?
21. **T-B26 halb mitwandernde Bezüge:** P1. Mit „Ausrichten“ P1 an der **Mitte einer senkrechten Kante** auf den Ursprung setzen. Q auf die Deckfläche, 10. Ändert sich die Extrusion oder entsteht ein neuer Schritt, und bleibt die Unterseite stehen? Wiederholen mit einem Konstruktionspunkt und einer Konstruktionsachse, die als eigener Schritt an der Deckfläche hängen, und mit einem BKS.
22. **T-B27 nach „Flächen verschieben“:** P1. Deckfläche mit „Verschieben“ (Flächen) um 5 nach oben, dabei eine Ecke der Deckfläche als Bezugspunkt. Dann Q auf die Deckfläche, 5. Was steht danach in der Zeitleiste, welche Höhe hat der Körper?

## C. Teilen, Kombinieren, Ausrichten

23. **T-A20 Farbe:** P4. „Kombinieren“, Ausschneiden: Ist das Werkzeug in der Vorschau rot? Ist es bei „Körper teilen“ und „Fläche teilen“ auch eingefärbt?
24. **T-D2 Kante als Werkzeug:** P1. „Körper teilen“: Lässt sich eine Körperkante als Trennwerkzeug wählen? Wenn ja: Wo liegt der Schnitt? Was ist beim Öffnen vorbelegt?
25. **T-A19 leerer Körper:** P1 mit einem Quader „Ausschneiden“, der ihn ganz überdeckt. Steht der Körper noch leer im Browser?
26. **T-B21 Ausrichten:** Neben P1 eine Kugel r 10, einen Ring (20; 5) und P3 erzeugen. „Ausrichten“, Von: Welche dieser Flächen lassen sich anklicken? Wo sitzt dann der Fangpunkt, und wohin zeigt der Pfeil? Dasselbe für die Kante von P3 (Ellipse) und für eine mit „Erhebung“ gebaute Freiformfläche. Die Hilfe nennt nur Punkt, Linie, Ebene, Kreis und Koordinatensystem.

## D. Extrudieren und Drehen

27. **4444 Auge bei „Automatisch auswählen“:** P4. Einen Balken durch alle drei Körper extrudieren, Ausschneiden, OK. Schritt bearbeiten, „Automatisch auswählen“, OK (der dritte Körper ist ausgeblendet): Ist er geschnitten? Dann nur sein Auge einschalten, ohne den Schritt zu öffnen, und „Alles berechnen“ (Strg+B): Wird er jetzt geschnitten? Schritt wieder öffnen: Steht noch „Automatisch auswählen“ da? (Die Hilfe sagt nur: „Automatisch auswählen“ geht nach der aktuellen Sichtbarkeit.)
28. **O-A5 Drehachse:** Skizze mit Rechteck und einer einzelnen Linie daneben. „Drehen“ öffnen, Profil anklicken. Ist das Feld „Achse“ leer? Dasselbe, wenn die Linie eine Mittellinie ist.

## E. Skizze

29. **M-B8 Schnittkurve:** „Schnittkurve“ öffnen. Lässt sich im ersten oder zweiten Feld eine Konstruktionsachse oder die X-Achse des Ursprungs wählen? (Die Hilfe nennt Flächen, Flächenelemente, Arbeitsebenen und Kurven.)
30. **Projizieren einer Achse:** Skizze auf XY, P, X-Achse des Ursprungs anklicken. Entsteht eine Linie, und wie lang ist sie? Dasselbe mit einer eigenen Konstruktionsachse.
31. **M-B2 Länge der Achsen:** Leeres Dokument, dann P1. Wie lang sind Ursprungsachsen und eine „Achse durch zwei Punkte“ in der Ansicht (mit einer Skizzenlinie daneben vergleichen)?
32. **T-D6 lotrechte Ebene am Oval:** P3, „Ebene senkrecht auf Fläche“ am Mantel, Abstand 5. Wo steht sie (Winkel zur X-Achse)?
33. **E3-035 Fang:** Heißt der Schalter in der Skizzenpalette „Fangen“ oder „Auf Raster fangen“, und fängt der Zeiger ohne ihn noch an Punkten?

## F. Anordnung auf Pfad

34. **M-D1 Startpunkt:** Linie 100 lang, Quader 5 × 5 × 5 daneben. „Anordnung auf Pfad“, Anzahl 3, Abstand 20. Wie heißt das Feld für den Anfang, welche Werte nimmt es (0 bis 1, Prozent, Millimeter), und welches Ende ist 0, wenn man die Linie nahe dem linken bzw. rechten Ende anklickt?
35. **M-D2 Tangentenkette:** Pfad aus Linie, tangentialem Bogen und einer Linie im rechten Winkel. Nimmt ein Klick auf die erste Linie nur sie, die tangentialen Stücke oder alles? Gibt es einen Haken „Verkettung“?

## G. Auswahl, Menüs, Löschen

36. **O-A8 Rechtsklick-Listen:** Die ganze Liste unter dem Rad notieren bei: nichts gewählt; Körper (Browser und Ansicht); ebene Fläche einer Extrusion; Konstruktionsebene; Konstruktionsachse; Konstruktionspunkt. Gesucht sind „Drehpunkt festlegen“, „Drehpunkt zurücksetzen“, „Umbenennen“, „Profilskizze bearbeiten“ und „Element bearbeiten“. Bei „Drehpunkt festlegen“: Was muss man danach anklicken, und wie lange gilt der Punkt?
37. **4831 Klicken und Halten:** P2. Linke Taste rund eine Sekunde auf der Deckfläche halten. Welche Reiter und Einträge hat das Menü, in welcher Reihenfolge, was leuchtet beim Überfahren auf, womit schließt es? Dasselbe mit gehaltener Taste während „Extrudieren“ und mit der Taste Strg.
38. **4832 gemischte Auswahl löschen:** Einen Körper, eine Skizze und eine Ebene zusammen wählen, Entf. Verschwinden alle drei, kommt eine Rückfrage, wie viele Einträge kommen in die Zeitleiste („Entfernen“ oder gelöschte Schritte), wie viele Strg+Z holen alles zurück?
39. **E6-014 Warnzeichen:** Einen Schritt fehlerhaft machen (bezogene Kante wegschneiden). Steht das Warnzeichen auch am Körper im Browser?
40. **E2-005/006 Auswahlfelder:** Haben die Auswahlfelder im Fenster „Extrudieren“ ein Kreuz zum Leeren? Werden wählbare Profile beim Öffnen heller?
41. **E2-043/060/066 Griffe:** Fängt der Pfeil beim Ziehen an ganzen Zahlen, und wächst die Schrittweite beim Herauszoomen? Wie lang ist der Pfeil ungefähr in Pixeln?

## H. Zeichnung und Ausgabe

42. **T-B19 Achsenkreuz am Oval:** P3 um 45° um die Z-Achse drehen, speichern, Zeichnung, Draufsicht. „Mittelpunktmarkierung“ auf das Oval. Stehen die Striche waagrecht und senkrecht oder entlang der Ovalachsen? Wie weit ragen sie über den Rand? Lässt sich das Oval überhaupt anklicken?
43. **1830 ausgeblendete Körper:** P4. Datei → Exportieren, STEP. Datei wieder einfügen: Sind es zwei oder drei Körper? Dasselbe mit „Als Netz speichern“ (STL) auf dem obersten Eintrag des Browsers. Wiederholen, wenn die Körper nur durch „Isolieren“ verborgen sind, und mit der Zeitleisten-Markierung vor dem letzten Körper. (Autodesk schreibt: Es kommt nur mit, was beim Exportieren sichtbar ist. So macht es PlanoraCAD seit dem 29.12.2026.)
44. **O-A9 Mittelpunktmarke:** Zeichnung einer Platte mit Bohrung und verrundeter Ecke. Marke (C) auf die Bohrung und auf die Rundung: Wie weit ragen die Linien über den Rand (in mm auf dem Blatt), wie groß ist das Kreuz an der Rundung? Dieselbe Bohrung noch einmal anklicken, auch mit automatischem Achsenkreuz: zweite Marke, Meldung oder nichts?
45. **O-A9 Projizierte Ansicht:** Eine Ansicht wählen, dann P: Gilt sie gleich als Ausgangsansicht? Diagonal nach rechts oben ziehen, einmal im Erst- und einmal im Drittwinkel: Aus welcher Ecke blickt die Isometrie? Dasselbe von einer Draufsicht aus. Lässt sich eine Isometrie als Ausgangsansicht anklicken? Zwei Ansichten setzen, dann Esc: Bleiben sie? Ausgangsansicht ziehen und löschen: Was macht die Isometrie?
46. **O-A9 Text:** T, Feld aufziehen: Welche Höhe und Ausrichtung stehen voreingestellt? Bricht langer Text an der Feldbreite um? Was passiert mit einem leeren Text? Esc nach dem Tippen: Ist der Text weg?
47. **O-A9 Verschieben:** Ansicht wählen, dann M: Steht sie schon in der Auswahl? Fenster von links und von rechts aufziehen: Zählt nur, was ganz darin liegt? Endet der Befehl nach dem Zielpunkt? Eine projizierte Ansicht schräg verschieben: Bleibt sie auf ihrer Achse?

## Antworten (im Fenster gemessen am 2026-12-29)

Nur eigene Beobachtungen in kurzen Worten. „Offen“ heißt: nicht oder nicht ganz geprüft, PlanoraCAD bleibt dort,
wie es ist.

| Frage | Ergebnis |
|---|---|
| 1 | Fläche: übernommen, Punkt an der Klickstelle. Kante: zählt nicht. |
| 2 | Zahl und Kreuz; zweiter Klick wählt ab. Gelöschter Punkt: Bohrung bleibt, mit Warnung. |
| 3 | Maßlinie mit Feld je Kante. Farbe der Kante offen. |
| 4 | Gemerkt in der Sitzung. Nach Neustart offen. |
| 5 | Metrisch, M10x1.5, 6H, rechts, volle Länge, nicht modelliert. |
| 6 | Riefen nur auf der gewählten Wand, die andere bleibt glatt. Auf das Kernmaß gehen beide Rundungen. |
| 7, 8 | Riefen enden an der Schnittkante bzw. an der Fase. |
| 9 | Riefen bleiben, die Steigung skaliert nicht mit. |
| 10 bis 12 | Maße abgelesen, stehen in `clearance.rs`. |
| 13 | Leiste „Ändern“: Drücken/Ziehen, Abrunden, Schale, Kombinieren, Körper teilen, Verschieben/Kopieren. |
| 14 | Profil unter dem Zeiger wird heller; an der Rundung Radius und Pfeil. |
| 15 bis 20 | „Automatisch“ ändert Fase, Versatz, Tasche, Zapfen und die Skizzenlinie schräger Wände; Symmetrisch zählt ganz, bei Zwei Seiten nur Seite 1. |
| 21, 22 | Nach „Ausrichten“ ändert Q die Extrusion, nach „Flächen verschieben“ entsteht ein neuer Schritt. Auch an einer Ecke der Deckfläche: Die Ecke bleibt am Ziel, die Unterseite wandert. Liegt an der Stelle ein Konstruktionspunkt oder eine Achse, nimmt der Klick Ecke bzw. Kante des Körpers. BKS offen. |
| 23 | Werkzeug rot. Bei „Fläche teilen“ hell violett, die zu teilende Fläche blau. |
| 24 | Ein Klick auf die Kante nimmt die Fläche. |
| 25 | Fehler, kein leerer Körper. |
| 26 | Kugel, Ring, ovale Kante: Mittelpunkt; ovaler Mantel: Mitte der Achse; Freiform: keiner. Bei Kugel, Ring und ovalem Mantel steht nur das Fangzeichen, kein Pfeil. |
| 27 | Der ausgeblendete Körper bleibt ungeschnitten, auch nach „Auge an“. Beim Bearbeiten steht je getroffenem, sichtbarem Körper ein Haken; ein später eingeblendeter steht ohne Haken da. Ausdrücklich gesetztes „Automatisch auswählen“ offen. |
| 28 | Die Linie neben dem Profil wird von selbst Achse. |
| 29 | Achse in keinem Feld wählbar. |
| 30 | Es entsteht eine Skizzenlinie. |
| 31 | Überstand je Ende: „durch zwei Punkte“ (60 mm) rund 12 mm, Kante (100 mm) rund 11 mm. Ursprungsachsen X und Z rund 62 mm, nur positiv. Fehler etwa 1 mm. Leeres Dokument offen. |
| 32 | Fusion legt die Ebene in den Ursprung, auch bei Abstand 5: ein Fehler, kein Vorbild. |
| 33 | „Skizzenraster“ und „Fang“. |
| 34 | „Startpunkt“ 0 bis 1, vorbelegt nahe am Objekt, egal wo man klickt. 0 ist das nähere Pfadende. |
| 35 | Ein Klick nimmt den ganzen Linienzug samt Ecke. |
| 36 | Listen übernommen, soweit es die Befehle gibt; „Orbitmittelpunkt festlegen/zurücksetzen“ gibt es seit 2026-12-29. Was Fusion nach dem Klick auf „festlegen“ genau tut und wie lange der Punkt gilt, ist nicht gemessen (eigene Festlegung in `offene-punkte.md`). |
| 37 | Nach rund einer Sekunde „Tiefe“ und „Übergeordnete Objekte“; Esc schließt; auch im laufenden Befehl. |
| 38 | Keine Rückfrage, ein Strg+Z. |
| 39 | Nur in der Zeitleiste. |
| 40 | Profilfeld mit Kreuz; Profile leuchten erst unter dem Zeiger. |
| 41 | Pfeil rund 30 px, fängt an Körperhöhen. Schritt je nach Zoom: 10 mm bei 1,9 Bildpunkten je mm, 5 mm bei 3,9, 1 mm bei 16. |
| 42 | Offen. |
| 43 | STEP lässt ausgeblendete Körper weg. „Isolieren“ offen. |
| 44 bis 47 | Offen. |
