# TP 13: Direkt ändern – Entwurf

Stand: 2026-12-23. Zweig `feature/tp13-direkt`, Basis `master` 756d6069 (v0.0.2-dev.9, Dateiformat 43).
Status: **zur Freigabe durch Dennis**.

## 1. Worum es geht

In PlanoraCAD lässt sich ein fertiger Körper heute nur über neue Skizzen, Rundungen und Boolesche
Operationen ändern. Es fehlen die Befehle, mit denen man in Fusion direkt an Flächen und Körpern
arbeitet. Für den 3D-Druck fehlt vor allem die Wandstärke: ein Gehäuse aushöhlen, eine Seite offen.

Verhalten, Namen und Vorgaben folgen Autodesk Fusion. Grundlage sind eine Messung in Fusion
2707.1.23 (deutsche Oberfläche) am 2026-12-23 mit rund 110 Fällen (§9) und die Fusion-Hilfe.
Stellen ohne Messung tragen die Marke **[Abgleich]** und werden vor der jeweiligen Etappe geklärt.

## 2. Ziele, Nicht-Ziele, Anti-Ziele

**Ziele**
- Schale (Wandstärke), Drücken/Ziehen (Q), Fläche versetzen, Fläche ersetzen, Flächen verschieben,
  Verjüngung (Entformschräge), Fläche teilen, Körper teilen, Silhouette teilen, Kombinieren mit
  mehreren Werkzeugkörpern und „Werkzeuge behalten“.
- Jeder Befehl ist ein Zeitleistenschritt: bearbeitbar, mit Formeln in den Maßfeldern, ein
  Rückgängig-Schritt.
- Vier Etappen, jede für sich prüfbar und mergebar.

**Nicht-Ziele**
- Rundungen Stufe 2 (TP 15). Rundungen an Schnittkanten bleiben dort.
- „Neue Komponente“ beim Kombinieren (braucht Komponenten, TP 17).
- Der Dialog „Verschieben/Kopieren“ (TP 9). Hier entsteht nur, was er für „Flächen“ braucht.
- Netzkörper: Alle Befehle gelten für Volumenkörper.

**Anti-Ziele**
- Ein falscher Körper ohne Meldung. Lieber ein Fehler am Schritt, der sagt, woran es liegt.
- Alte Dateien werden anders geschrieben als bisher.
- Boolesche Operationen, Rundungen oder Schnitte rechnen nach dem Umbau anders oder langsamer.

## 3. Etappen

| Etappe | Inhalt | Dateiformat |
|---|---|---|
| **1 Schale** | Kernel (§5), Schale mit allen Optionen aus Fusion (§6) | 46 |
| **2 Flächen** | Drücken/Ziehen (Q, Markierungsmenü), Fläche versetzen, Fläche ersetzen, Flächen verschieben | nächste freie |
| **3 Teilen und Kombinieren** | Körper, Fläche und Silhouette teilen; Kombinieren mit mehreren Werkzeugen und Behalten | nächste freie |
| **4 Verjüngung** | feste Ebene und Trennlinie, eine/zwei Seiten/symmetrisch, relativ/absolut | nächste freie |

Begründung: Etappe 1 bringt den größten Nutzen und legt den Kernel-Teil, auf dem 2 und 4 aufbauen.
Etappe 3 ist davon unabhängig und kann vorgezogen werden. Etappe 4 steht zuletzt, weil sie die meisten
Sonderfälle hat und am seltensten gebraucht wird. Je Etappe folgt ein eigener Plan mit eigener
Freigabe. Steht `master` beim Mergen schon auf 46 oder höher, gilt die nächste freie Nummer.

## 4. Ansätze für den Kernel

Was der Kernel heute nicht kann: eine Fläche versetzen und die Nachbarn nachziehen. Ob dabei Kanten,
Rundungen oder ganze Flächen verschwinden, hängt vom Maß ab. Genau das kommt in den Messungen
ständig vor: Rundung 1 mm bei Wand 2 mm, Zapfen dünner als zwei Wände, Bohrung nah an der Wand.

| Weg | Für | Gegen |
|---|---|---|
| **1. Versetzte Flächen anordnen, Stücke nach Abstand auswählen (empfohlen)** | Verschwindende Flächen und durchdrungene Wände folgen aus einer Regel; gegen die Messwerte nachgerechnet | Anordnung und Abstandsprüfung sind neuer Kernel-Code; der erste Task muss zeigen, dass sie tragen |
| 2. Nachbarn neu schneiden, Sonderfälle einzeln | einfach und schnell, solange sich nichts auflöst | jede verschwindende Kante, Fläche oder Tasche ist ein eigener Sonderfall; viele Fusion-Fälle würden abgelehnt |
| 3. Je Fläche eine Platte bauen und Boolesch abziehen | kein neuer Kernel-Teil | sehr viele Boolesche Schritte; Platten an Rundungen berühren sich tangential, und das lehnt unser Kernel ab |

Empfehlung: Weg 1. Trägt der erste Task nicht (§5.5), wird **nicht** still auf Weg 2 gewechselt,
sondern Dennis gefragt.

Geprüft und verworfen: Auswahl nach Umlaufzahl. Schlägt ein ganzer Zylinder um (Zapfen r 1,5 bei
Wand 2), bleibt seine Umlaufzahl gleich, und es entstünde ein gültiger, aber falscher Körper mit
einem Scheinhohlraum.

## 5. Kernel für die Schale (`planora-kernel/src/face_ops/`)

### 5.1 Was die Schale ist
Jede Fläche hat einen Versatz: die Wandstärke t, entfernte Flächen 0. Der **Hohlraum** (innen) ist die
Menge der Punkte im Körper, die keine dieser Bedingungen ausschließt:
- *Fläche:* Der Fußpunkt liegt im Inneren einer behaltenen Fläche und der Abstand ist kleiner als t.
- *Einspringende Kante oder Ecke, scharf:* Der Fußpunkt liegt auf ihr, und der Punkt liegt bei
  **allen** angrenzenden Trägerflächen näher als deren Versatz. Das ist die Verlängerung bis zum Schnitt.
- *Einspringende Kante oder Ecke, rund:* Der Fußpunkt liegt auf ihr und der Abstand ist kleiner als t.
- Fußpunkte auf dem Rand zu einer entfernten Fläche zählen nur nach der scharfen Regel (mit Versatz 0).

Die **Außenhaut** entsteht genauso auf der anderen Seite; dort sind die Außenkanten die, die sich
öffnen. Schale = Außenkörper (oder der Körper selbst) minus Hohlraum (oder der Körper selbst). Der Rand
liegt auf der entfernten Fläche oder ihrer Verlängerung **[Abgleich]** bei schrägen Nachbarn.

### 5.2 Ablauf
1. **Träger.** Je Fläche die versetzte Trägerfläche; Ebene, Zylinder, Kegel, Kugel und Torus behalten
   ihre Art. Radius null oder umgeschlagen: kein Träger. Dazu bei „rund“ Zylinder oder Torus an
   Kanten und Kugeln an Ecken, an glatten Kanten zu entfernten Flächen ein senkrechter Streifen.
2. **Anordnen.** Jeder Träger bekommt ein begrenztes Stück mit sauberem Rand. Alle Schnittkurven mit
   den anderen Trägern und die mitgewanderten glatten Kanten werden zuerst gegenseitig an ihren
   Schnittpunkten geteilt und doppelte entfernt. Danach zerlegt `split_face` das Stück in Zellen.
3. **Auswählen.** Eine Zelle bleibt, wenn §5.1 dicht vor und dicht hinter ihr verschieden ausfällt. Daraus
   folgt auch ihre Richtung.
4. **Vernähen** mit `sew`, danach die Differenz mit dem vorhandenen Booleschen Kern.
5. **Prüfen.** `validate`; das Volumen liegt zwischen 0 und dem des Außenkörpers; Stichproben auf den
   neuen Flächen haben mindestens den Abstand t zur Haut. Sonst Fehler, nie ein halber Körper.

### 5.3 Was neu ist
Neu sind Träger, Anordnung, Abstandsprüfung und Auswahl. Wiederverwendet werden `intersect_surfaces`,
`seg_intersections`, `split_face`, `sew`, `boolean` und `split_lumps`; sie werden nur sichtbar gemacht
oder herausgezogen, nicht umgeschrieben. Alle vorhandenen Tests und Zeitmessungen bleiben grün.

Die Etappen 2 und 4 nutzen Träger, Anordnung und Vernähen mit. Ihre Auswahlregel ist eine andere,
weil dort nur einzelne Flächen wandern (O6c, O3 +6, D8). Sie wird mit dem Plan der Etappe 2
festgelegt und dort genauso gegen die Messwerte geprüft.

### 5.4 Kennungen
Unveränderte Flächen und der Rest entfernter Flächen behalten ihre Kennung. Neue Flächen bekommen als
Herkunft die Schale und als Rolle die Quelle dazu, damit Bezüge eindeutig bleiben:
`innen/<Herkunft>/<Rolle>`, `aussen/<Herkunft>/<Rolle>`, `rand/…`, `kante/…|…`, `ecke/…`. Der Bezug
`innen/7/Wand 3` bleibt so beim Ändern der Maße an seiner Wand. `role_label` übersetzt die Vorsilben.

### 5.5 Was der erste Kernel-Meilenstein zeigen muss
Bevor Dokument und Oberfläche dazukommen, laufen als Kernel-Tests: S1, S5, S5b, S5c, S6b, S8b, S8c,
S8d, S9b, S10, S16 und S21 aus §9, dazu ein Vierkantzapfen 3×3 bei Wand 2 (bleibt massiv) und ein
geschlossener Quader mit Dicke 16 (Fehler). Volumen auf 1e-6 relativ genau, Flächenzahl gleich. Geht
einer davon nicht, wird angehalten und berichtet.

### 5.6 Grenzen in Etappe 1
- **Freiformflächen** (NURBS, etwa aus STEP) werden mit Meldung abgelehnt. Fusion
  kann das. Ein genähertes Versetzen ist eine eigene Aufgabe mit eigenen Fragen zur Genauigkeit; sie
  steht in `offene-punkte.md` und kann nach Etappe 2 folgen.
- **„Abgerundet“** nur an geraden Kanten und Kreiskanten. An anderen Kanten kommt eine Meldung mit
  dem Hinweis auf „scharfkantig“.
- Tangentiale Berührung gekrümmter Flächen, die nicht aus der Nachbarschaft stammt, lehnt der Kernel
  wie bisher ab.

## 6. Etappe 1: Schale

### 6.1 Fenster
Name „Schale“ (en „Shell“), im Menü „Bearbeiten“ nach „Fase“ (ein Menü „Ändern“ gibt es bei uns nicht), in Werkzeugleiste, Markierungsmenü-Liste und
Befehlsbox. Die Suche findet den Befehl auch unter „Wandstärke“ und „Aushöhlen“. Fusion hat keine
Vorgabetaste; belegbar ist der Befehl trotzdem.

Felder in dieser Reihenfolge, gemessen in Fusion:

| Feld | Vorgabe | Werte |
|---|---|---|
| Flächen/Körper | Vorauswahl | Flächen (werden entfernt) oder Körper (hohl ohne Öffnung) |
| Tangentenkette | an | – |
| Wandungstyp | Scharfkantige Schale | Scharfkantige Schale, Abgerundete Schale |
| Innere Dicke | 0,00 mm | > 0; sichtbar bei Innen und Beide |
| Äußere Dicke | 0,00 mm | > 0; sichtbar bei Außen und Beide |
| Richtung | Innen | Innen, Außen, Beide |

- Tooltips sinngemäß wie in Fusion, eigener Wortlaut.
- Bei 0 zeigt die Ansicht keine Vorschau, OK ist gesperrt. Fusion weist 0 und negative Werte ab.
- Je sichtbarem Maß ein Pfeilgriff an der ersten gewählten Fläche bzw. am Körper: Ziehen und Tippen
  wie bei den vorhandenen Griffen (`pull_arrow.rs`). Genaue Lage in Fusion **[Abgleich]**.
- Vorschau des fertigen Körpers, abbrechbar im Hintergrund wie bei der Extrusion.
- Klick auf eine gewählte Fläche nimmt sie heraus. Körper wählt man im Browser oder mit der
  Körperauswahl. Fläche und eigener Körper schließen sich aus: Die neue Wahl ersetzt die alte.
- Mit Tangentenkette nimmt ein Klick alle glatt anschließenden Flächen mit (S6: Es bleiben zwei
  Platten). Der Schritt speichert die geklickten Flächen und den Schalter, nicht die Kette.

### 6.2 Verhalten (gemessen)
- Innen, Außen, Beide: Die ursprüngliche Haut liegt außen, innen bzw. dazwischen (S1–S3).
- „Abgerundet“ wirkt nur, wo sich Kanten öffnen: außen an Außenkanten, innen an einspringenden Kanten
  (S2r, S4r, S10). An einem Quader mit Richtung Innen ändert es nichts.
- Entfernte Flächen bekommen keinen Versatz; der Rand schließt bündig ab (S2: Oberkante bleibt bei 20).
- Mehrere Körper in einem Schritt, auch gemischt (S11, S11b). Jeder behält seinen Platz und Namen.
- Trennt die Schale einen Körper in mehrere Stücke, werden es mehrere Körper (S6).
- Alle Flächen gewählt wirkt wie Körper gewählt (S13).
- Zu dick heißt: Für einen gewählten Körper bleibt kein Hohlraum. Dann Fehler am ganzen Schritt, alle
  Körper bleiben (S9). Fällt nur ein Teil des Hohlraums weg, ist das in Ordnung (S8c, S16). Text: „Die Wand ist zu dick für diesen Körper.
  Kleinere Dicke oder andere Flächen wählen.“
- Ein Körper mit geschlossenem Hohlraum wird abgelehnt (S18). Ein offener lässt sich nochmals
  aushöhlen (S19).

### 6.3 Dokument
`FeatureKind::Shell { targets, tangent_chain, kind, direction, inside, outside }` in eigener Datei
`planora-feature/src/shell.rs`. Je Ziel ein `ShellTarget` mit Körper (`BodyRef`) und einer Liste von
Flächenbezügen; leere Liste heißt „hohl ohne Öffnung“. Der Schritt verbraucht seine Körper wie
Verrunden. Reihenfolge der Ergebnisse: je Ziel zuerst das Stück, das den Platz behält (das größte
Volumen, bei Gleichheit das mit dem kleinsten Schwerpunkt in x, y, z), danach die weiteren.
Beide Dicken werden gespeichert, auch wenn eine gerade nicht gilt. Innere und Äußere Dicke sind
Formelfelder.

Geht eine Fläche verloren, ist das ein Fehler am Schritt (harter Bezug, wie bei Verrunden).
Dateiformat 46 wird nur geschrieben, wenn eine Schale im Dokument steht.

### 6.4 Zusammenspiel
Browser, Zeitleiste, Eigenschaften, Rückgängig-Text, Symbol, Masse, Schnittansicht, Zeichnung, STEP und STL/3MF müssen
mit der Schale gehen. Rundungen an einem Körper mit geschlossenem Hohlraum lehnt der Kernel weiter ab (TP 15);
offene Schalen lassen sich verrunden.

## 7. Etappen 2 bis 4 in Kürze

Die Einzelheiten stehen im Plan der jeweiligen Etappe. Festgelegt ist hier:

**Etappe 2**
- *Drücken/Ziehen* ist kein eigener Schritt. Es öffnet je nach Auswahl Extrudieren (Profil),
  Abrunden (Kante) oder Fläche versetzen (Fläche). Q wird Vorgabetaste, der graue Platz im
  Markierungsmenü wird belegt. Eine Rundungsfläche ändert wie in Fusion die Rundung **[Abgleich]**.
- *Fläche versetzen:* positiv = aus dem Körper heraus. Rundungen zu versetzten Nachbarn ziehen mit
  und behalten ihren Radius (O4, O5). 0 wird abgewiesen. Löst sich der Körper auf: Fehler (O1c).
- *Fläche ersetzen:* Ziel ist eine Ebene oder eine Fläche, die den Bereich ganz überdeckt; sonst Fehler
  (E2b). Eine Fläche eines anderen Volumenkörpers nimmt Fusion nur als „Fläche“, nicht über die
  API (E2) **[Abgleich]**.
- *Flächen verschieben:* Verschieben und Drehen von Flächen, die Nachbarn verlängern sich (M1–M4).
  Der Kernel-Teil nimmt eine starre Bewegung (`DMat4`), wie mit TP 9 abgesprochen; er und der Schritt
  entstehen hier. Der Eintrag im Dialog „Verschieben/Kopieren“ kommt
  dazu, sobald TP 9 in `master` ist; TP 9 hält die Objektart erweiterbar. Eine Bohrung, die ganz aus
  dem Körper geschoben wird, ist ein Fehler (M4b).

**Etappe 3**
- *Körper teilen:* mehrere Körper, mehrere Werkzeuge (Ebene, Fläche, Skizzenkurve), „Trennwerkzeuge
  verlängern“. Alle Stücke werden Körper (P3: drei). Kein Schnitt: Fehler (P1b, P4b).
- *Fläche teilen:* Flächenschnitt, entlang Vektor, nächster Punkt. Volumen und Lage bleiben.
- *Silhouette geteilt* (Name in der deutschen Fusion): Blickrichtung, Körper, Vorgang (nur Flächen,
  Schalenkörper, Volumenkörper).
- *Kombinieren:* Heute gibt es genau ein Werkzeug und kein Behalten. Extrusion und Drehung können
  seit TP 5 schon mehrere Körper verrechnen; dieser Weg (`combine.rs`) wird genutzt. Das Fenster
  bekommt Zielkörper, Werkzeugkörper (mehrere), Vorgang und „Werkzeuge behalten“. Schnittmenge gilt
  Ziel ∩ Vereinigung der Werkzeuge und kann mehrere Körper ergeben (C). Alte Schritte bleiben, wie sie sind.

**Etappe 4**
- *Verjüngung* (Name in der deutschen Fusion): Drehung um die Schnittlinie mit der festen Ebene;
  zwei Seiten und symmetrisch teilen die Fläche an der Ebene (D2, D3), einseitig nicht (D3b).
  Zylinder wird Kegel (D4). Rundungen zwischen geneigten Ebenen bleiben Zylinder mit gleichem Radius (D5).
  Relativ und absolut wie gemessen (D7, D7b). Trennlinie fest und wandernd **[Abgleich]**.

## 8. Prüfung

- Kernel: jeder Schale-Fall aus §9 als Test gegen Volumen, Oberfläche, Flächen- und Körperzahl.
  Dazu dieselben Fälle gedreht und verschoben (gleiches Volumen) und eine Punktprobe gegen §5.1.
- Dokument: Bearbeiten, Formeln, Verlust einer Fläche, Rückgängig, Datei schreiben und lesen, alte
  Dateien bytegleich.
- Oberfläche: Felder, Sperre bei 0, Auswahlregeln, Tangentenkette, Dock-Schlüssel, Befehlskatalog.
- Zeit: Schale an einem Gehäuse mit rund 60 Flächen unter 500 ms im Release.
- Am Ende der Etappe Volltest Windows, dann Linux (Ubuntu); Handtest nach eigenem Go.

## 9. Messwerte aus Fusion

Quader 40×30×20 mit Ecke im Ursprung, falls nichts anderes steht. V in mm³, F = Flächen.

**Schale** (Dicke 2, oben offen, wenn nicht anders genannt)

| Fall | Ergebnis |
|---|---|
| S1 innen | V 7152, F 11 |
| S2 / S2r außen scharf / rund | V 8912, F 11 / V 8707,9055, F 23 |
| S3 / S3r beide 2 innen, 1 außen | V 11376, F 11 / V 11326,8820, F 23 |
| S4 / S4a / S4r Körper innen / außen / außen rund | V 9024, F 12 / V 11904, F 12 / V 11564,4837, F 32 |
| S5 / S5b / S5c senkrechte Kanten r5 / r1 / r2 | V 6861,8583, F 19 / V 7134,8319, F 15 / V 7083,3274, F 15 |
| S5d senkrechte Kanten r1, außen | V 8759,2035, F 19 |
| S6 r5, eine Seite weg, Kette an | 2 Körper je V 2357,0796, F 10 |
| S6b wie S6, Kette aus | V 8078,4070, F 22 |
| S6c oben und vorn weg / S6d oben und unten weg | V 5856, F 10 / V 5280, F 10 |
| S7 Zylinder r10 h20 | V 2664,0706, F 5 |
| S7b Kugel r10 hohl | V 2044,1296, F 2 |
| S7c Kegelstumpf r10→r5 h20 | V 2047,4763, F 5 |
| S7d Kegel r10 h20 spitz, Boden weg | V 1114,2197, F 3 |
| S7e Torus R20 r6 hohl | V 7895,6835, F 2 |
| S8 Bohrung r4 bei (20,15) | V 8182,4424, F 14 |
| S8b Bohrung r4 bei (7,15) | V 8101,4144, F 14 |
| S8c Rippe 3×30×15 oben mittig, unten offen | V 8502, F 15 |
| S8d Zapfen r1,5 h10 oben mittig, unten offen | V 7222,6858, F 13 |
| S8e Tasche 10×10×5 oben mittig, unten offen | V 7632, F 21 |
| S9 Dicke 15, 16; Körper innen 10 | Fehler, Körper unverändert |
| S9d/S9e Dicke 0, −1 | abgewiesen |
| S10 L-Form (Ecke 20×15 weg), innen rund | V 6536,5487, F 16 |
| S10b / S10c L-Form außen scharf / rund | V 8312, F 15 / V 8089,5929, F 31 |
| S11 zwei Würfel 20, je oben offen | je V 3392, F 11 |
| S11b Würfel als Körper + Würfel mit Fläche | V 3904, F 12 und V 3392, F 11 |
| S13 alle Flächen | wie S4 |
| S14 / S14b rundum r5 / r1 hohl | V 7826,4304, F 52 / V 8948,0826, F 32 |
| S14c rundum r2, außen 1, hohl | V 5160,8081, F 52 |
| S15 / S15b Oberkanten r5 / r1, unten offen | V 6677,9704, F 19 / V 7122,3392, F 15 |
| S15c Oberkanten r5, oben weg mit Kette | V 2400, F 6 |
| S16 Nut 6×30×12 oben mittig, unten offen, Dicke 5 | V 16680, F 19 |
| S17 Bohrungswand weg | V 8822,9381, F 14 |
| S18 hohler Körper nochmals | Fehler |
| S19 innen 4 oben offen, danach 1 mit Seite x=40 | V 6136, F 21 |
| S20 senkrechte Kanten Fase 3 | V 6912,3532, F 19 |
| S21 Bohrung r4 bei (20,15), außen 5 | V 27005,3096, F 13 |

**Fläche versetzen, ersetzen, verschieben**

| Fall | Ergebnis |
|---|---|
| O1 oben +5 / −5 / −20 | V 30000 / 18000 / Fehler |
| O3 Bohrung r4 bei (20,15): +1, −1, +4, +6 | r3 / r5 / weg / weg |
| O4 r5, Seite +3 / −3 / −7 | V 25370,7963 / 21770,7963 / 19370,7963, alle vier r5 |
| O5 r5, eine Rundung +2 / −2 / −5 | r7 / r3 / weg; Nachbarebenen wandern mit |
| O6 Taschenboden +3 / +5 / +8 / −15 / −17 | V 23800 / 24000 / 24300 / 22000 / 22000 |
| O8 alle +2 | V 35904 |
| E1 oben durch Ebene z=28 / z=12 | V 33600 / 14400 |
| E2 oben durch Zylinderfläche r40, Scheitel z=30 | V 33917,25, F 6; zu kleine Fläche: Fehler |
| M1 oben: z+5 / x+5 / 10° um Y durch (20,15,20) | V 30000 / 24000 (unverändert) / 24000, höchster Punkt 23,527 |
| M4 Bohrung x+18 / x+40 | V 23191,2295, F 8 / Fehler |
| M3b Taschenboden z−5 | V 23000 |

**Teilen, Kombinieren, Verjüngung**

| Fall | Ergebnis |
|---|---|
| P1 Ebene z=8 / P3 U-Form, Ebene z=10 | V 9600 + 14400 / V 9000 + 3000 + 3000 |
| Q1 vier Seiten mit Ebene | F 10, V unverändert |
| R1–R3 Silhouette „Schale“ an Vollkörper | Fehler; „Volumen“ teilt in zwei Hälften |
| C Quader mit zwei Eckpfosten: verbinden / ausschneiden / Schnittmenge | V 29000 / 23000 / 2 Körper je 500 |
| D1 vier Seiten 5°, feste Ebene unten / umgekehrt | V 21631,9629 / 26531,3281 |
| D2 5°/3° an z=8 / D3 symmetrisch 5° / D3b einseitig 5° | V 22902,8378, F 10 / 22749,0258, F 10 / 23532,9242, F 6 |
| D4 Zylinder r10 h20, 5° / D5 r5 mit Kette, 5° | V 5247,8946 / V 21207,0828 |
| D7 / D7b zweimal 5° dann 3°, relativ / absolut | V 20275,5417 / 22561,8790 |
| D8 vier Seiten 60° | V 3897,1143, F 5, Höhe 8,660 |
