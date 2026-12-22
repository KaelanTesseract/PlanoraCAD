# TP 8 Etappe 3: Bedienung wie Fusion – Entwurf

Stand: 2026-12-21. Zweig `feature/tp8-bedienung`. Baut auf Etappe 1 (Auswahl) und Etappe 2
(Ansicht) auf, beide in master.

## 1. Worum es geht

Wer Fusion kennt, holt sich Befehle am Mauszeiger: Rechtsklick öffnet das Markierungsmenü, S die
Befehlsbox. In PlanoraCAD zeigt der Rechtsklick in der 3D-Ansicht nur auf einem Objekt ein kurzes
Menü und bricht sonst ab, S zeigt eine Tastenliste. Dazu fehlen fünf Auswahlbefehle, das Isolieren und die Auswahlsperre.

Entschieden mit Dennis am 2026-12-21:
- **Umfang A:** alles außer der Deckkraft. Durchsichtige Körper brauchen einen Umbau des Renderers
  und werden eine eigene Etappe.
- **Weg 1:** ein gemeinsamer Befehlskatalog (§4).

Grundlage ist eine Messung in der deutschen Fusion-Oberfläche vom selben Tag (Vault-Notiz „TP8
Etappe 3 Fusion-Messung“). Stellen, die dort nicht gemessen wurden, sind mit **[Abgleich]**
markiert und werden im Handtest geprüft.

## 2. Ziele, Nicht-Ziele, Anti-Ziele

**Ziele**
- Markierungsmenü im Modell und in der offenen Skizze, mit Rad, Skizzenrad, Liste und Rechtsziehen.
- Befehlsbox (S) mit Suche und angehefteten Befehlen, getrennt für Modell und Skizze.
- „Nach Name wählen“, „Nach Begrenzung auswählen“, „Auswahl nach Größe“, „Auswahl invertieren“,
  „Anfangsknoten und Umgrenzung“.
- „Isolieren“, „Isolierung aufheben“ und „Auswählbar/Nicht auswählbar“.
- „In Browser suchen“, „In Fenster suchen“ und „In Zeitachse suchen“ aus Ansicht, Browser und
  Zeitleiste, wo sie heute fehlen.

**Nicht-Ziele**
- Deckkraft und visuelle Effekte (eigene Etappe).
- „Alle inaktiven Elemente ausblenden“: betrifft vermutlich Schritte nicht aktiver Komponenten,
  kommt also frühestens mit TP 17.
- Suchfeld im Browser: In Fusion war keines zu finden.
- Neue Modellierbefehle. Drücken/Ziehen, Bohrung und Verschieben/Kopieren (TP 9, TP 11) stehen grau
  an ihrem Platz.
- Umbau der vorhandenen Menüs auf den Katalog.
- Rad und Box in Zeichnungen und auf Plug-in-Flächen. Der Rechtsklick dort bleibt, wie er ist.
- Eigene Belegung der acht Plätze im Rad.
- Einzelne Profile als eigene Auswahlart: fehlt seit Etappe 1 (dort „Objektart fehlt“). Klickbar
  bleiben sie in der Profilwahl der Fenster; sonst steht für sie die Skizze.
- „Klicken und Halten“ und „Kettenauswahl“.

**Anti-Ziele**
- Ein Befehl verhält sich aus Rad oder Box anders als aus dem Menü.
- Ein graues Feld ohne erkennbaren Grund.
- Ein Rechtsklick lässt eine halbe Eingabe stehen oder löscht etwas ohne Zutun.
- Alte Dateien werden anders geschrieben als bisher.

## 3. Ansätze

| Weg | Für | Gegen |
|---|---|---|
| **1. Gemeinsamer Katalog (gewählt)** | Name, Symbol und Verfügbarkeit an einer Stelle; neue Befehle erscheinen in Suche und Box von selbst | einmalige Arbeit für die Tabelle |
| 2. Eigene Listen für Rad und Box | schneller Anfang | jeder neue Befehl an mehreren Stellen; Verfügbarkeit läuft auseinander |
| 3. Katalog und alle Menüs umstellen | am saubersten | fasst die ganze Oberfläche an; später stückweise möglich |

## 4. Befehlskatalog

Neue Datei `planora-app/src/command_catalog.rs`.

- Grundlage bleibt `keymap::Action`. Befehle, die es heute nur im Menü oder in der Werkzeugleiste
  gibt (Grundkörper, Verrunden/Fase, Vereinigen/Abziehen/Schneiden, Parameter, Einfügen, die
  übrigen Fenster aus „Prüfen“ und „Ansicht“), bekommen eine Aktion. Damit sind sie auch in den
  Einstellungen belegbar. Vorgabetasten bekommen sie nur, wo Fusion eine hat und sie frei ist.
- Je Aktion ein Eintrag: Symbol, Bereiche (Modell, Skizze), „in der Suche zeigen“.
  Der Name kommt wie bisher aus `Action::label`.
- `availability(ws, action) -> Result<(), String>`: `Err` trägt den Grund in der Sprache der
  Oberfläche. Rad, Liste und Box zeigen ihn als Tooltip am grauen Eintrag. Die Menüs rufen
  dieselbe Prüfung auf, wo sie heute eine eigene für denselben Befehl haben.
- Es gilt die Regel der Menüs, nicht die strengere der Taste: Extrusion ist also verfügbar, sobald
  es eine passende Skizze gibt, und nimmt die gewählte, sonst die offene oder letzte. Das Verhalten
  der Taste E bleibt, wie es ist.
- Ausgeführt wird immer über `commands::run_action`; wo Taste und Menü sich unterscheiden, bekommt
  der Aufruf die Herkunft „Menü“ mit. So gelten Wiederholen, Protokoll und das Ende
  von Werkzeugen ohne Sonderweg.
- Plug-in-Befehle stehen über ihre vorhandene Befehlsliste in der Suche, mit dem Symbol des
  Plug-ins oder einem allgemeinen.
- Ein Test prüft: Jede Aktion hat einen Eintrag oder steht mit Grund in der Ausnahmeliste
  (Mausgesten, Tasten, die nur in einem Fenster gelten).

## 5. Markierungsmenü

### 5.1 Öffnen und Schließen
- Rechtsklick (drücken und loslassen ohne Zug) in der 3D-Ansicht (jedes Ansichtsfenster) oder in der offenen Skizze öffnet Rad und
  Liste am Zeiger.
- Liegt unter dem Zeiger etwas Wählbares, das nicht gewählt ist, wird es vorher gewählt. Liegt es
  schon in der Auswahl, bleibt die ganze Auswahl. **[Abgleich]** Auf leerer Fläche bleibt die
  Auswahl stehen, und die Liste richtet sich weiter nach ihr; so war es in der Messung.
- Läuft ein Befehl, ändert der Rechtsklick weder die Auswahl noch ein Wahlfeld des Fensters.
- Schließen: Esc, Klick daneben, Klick in die Mitte. Das Schließen ändert nichts.
- Am Rand der Ansicht rückt das Menü so weit herein, dass Rad und Liste ganz zu sehen sind.

### 5.2 Das Rad
Acht feste Plätze. Nicht Verfügbares ist grau und bleibt stehen.

| Richtung | Ohne laufenden Befehl | Bei laufendem Befehl |
|---|---|---|
| oben | Wiederholen <Befehl> | Wiederholen <Befehl> |
| oben rechts | Drücken/Ziehen | gleich |
| rechts | Wiederherstellen | **OK** |
| unten rechts | Bohrung | gleich |
| unten | Skizze ▾ | gleich |
| unten links | Verschieben/Kopieren | gleich |
| links | Rückgängig | **Abbrechen** |
| oben links | Löschen | gleich |

- „Wiederholen“ ist der gemerkte Befehl der Leertaste (`LastCommand`), im Modell und in der Skizze
  je das eigene Gedächtnis. Ohne gemerkten Befehl grau, ohne Namen.
- „Laufender Befehl“ heißt: ein Fenster, das etwas anlegt oder bearbeitet (Features, Konstruktion,
  Einfügen), ein Auswahlbefehl aus §7, Messen, Schnittanalyse, ein Wahlmodus, ein Zeichenwerkzeug
  oder ein Navigationswerkzeug ist offen. Keine Befehle sind Material und Darstellung, Parameter,
  Eigenschaften, Einstellungen, Projekte und Ergebnislisten.
- Sind mehrere offen, gelten OK und Abbrechen für das zuletzt begonnene.
- **OK** wirkt wie Enter, **Abbrechen** wie Esc an derselben Stelle. Beide gehen über den Weg des
  jeweiligen Fensters oder Werkzeugs, nicht über nachgeahmte Tasten. Ist OK dort gesperrt, ist es
  auch im Rad grau.
- Ein anderer Befehl bei offenem Fenster verhält sich wie sein Menüeintrag heute.
- Verschieben/Kopieren ist in der Skizze das vorhandene Skizzenwerkzeug und dort verfügbar.

### 5.3 Das Skizzenrad
Berührt der Zeiger „Skizze“, ersetzt das zweite Rad das erste, mit einem Pfeil zurück in der Mitte.

| Richtung | Befehl |
|---|---|
| oben | Skizze fertig stellen |
| oben rechts | Rechteck mit zwei Punkten |
| rechts | Anpassungspunkt-Spline |
| unten rechts | Projizieren |
| unten | Linie |
| unten links | Versatz |
| links | Skizzenbemaßung |
| oben links | Kreis (Mittelpunkt, Durchmesser) |

Ohne offene Skizze beginnen Zeichenbefehle wie in Fusion mit der Wahl der Ebene
(`start_create_sketch`) und schalten danach das Werkzeug ein. „Skizze fertig stellen“,
„Skizzenbemaßung“ und „Versatz“ sind dann grau.

### 5.4 Rechtsziehen
- Rechte Taste drücken, ziehen, loslassen wählt den Befehl der Richtung, ohne zweiten Klick.
- Schneller Zug: Das Rad erscheint nicht. Wer länger als 250 ms hält, sieht es.
- Richtung ist der nächste der acht Winkel ab 24 px Abstand; darunter gilt es als Klick.
- Unten öffnet beim Weiterziehen das Skizzenrad. Dessen Richtung zählt ab dem Punkt, an dem es
  aufging. Beispiele aus der Fusion-Hilfe: gerade nach unten = Linie, nach unten und dann links =
  Versatz, nach unten und zurück nach oben = Skizze fertig stellen.
- Ein Zug ändert die Auswahl nicht: Er wirkt auf das, was schon gewählt ist, nie auf das Objekt
  unter dem Zeiger. „Löschen“ ohne Auswahl ist grau. So kann ein verrutschter Klick nichts löschen,
  was nicht sichtbar gewählt war.
- Ein grauer Platz tut nichts und meldet den Grund in der Statuszeile.
- Esc oder die linke Taste bricht den Zug ab.

### 5.5 Die Liste darunter
Trennstriche stehen als „|“. Was es bei uns nicht gibt (Textur-Map, Arbeitsbereich, Komponenten),
fehlt; graue Lücken wären hier nur Ballast.

| Ziel | Einträge |
|---|---|
| nichts gewählt, Modell | OK, Abbrechen, Schwenken, Zoom, Eingeschränkter Orbit, Drehpunkt festlegen, Drehpunkt zurücksetzen \| Alle anzeigen \| Isolierung aufheben \| angeheftete Befehle |
| Körper | OK, Abbrechen, Auswahlsatz erstellen \| Material, Darstellung, Eigenschaften \| Löschen, Umbenennen \| Ein-/Ausblenden, Auswählbar/Nicht auswählbar, Isolieren \| In Browser, Fenster, Zeitachse suchen |
| Fläche | OK, Abbrechen, Auswahlsatz erstellen, Skizze erstellen, Extrusion, Ebene versetzen \| Element bearbeiten, Profilskizze bearbeiten \| Darstellung, Eigenschaften \| Ein-/Ausblenden, Auswählbar \| In Browser, In Fenster suchen |
| Kante | OK, Abbrechen, Auswahlsatz erstellen, Abrunden, Fase \| Ein-/Ausblenden, Auswählbar \| In Browser, In Fenster suchen |
| fertige Skizze (Kurve oder Punkt) | OK, Abbrechen, Auswahlsatz erstellen \| Extrusion, Drehen, Ebene versetzen \| Skizze bearbeiten, Maße anzeigen \| Ein-/Ausblenden, Auswählbar \| In Browser, Fenster, Zeitachse suchen |
| Körperecke | wie Körper |
| Leinwand | das vorhandene Menü der Leinwand, ergänzt um OK, Abbrechen, Auswählbar und Suchen |
| Konstruktionsebene, -achse, -punkt | OK, Abbrechen, Auswahlsatz erstellen \| bei Ebenen: Skizze erstellen, Ebene versetzen \| Element bearbeiten \| Ein-/Ausblenden, Auswählbar \| In Browser, Fenster, Zeitachse suchen |
| nichts gewählt, Skizze | wie im Modell, mit den angehefteten Skizzenbefehlen |
| Skizzenkurve oder -punkt | das vorhandene Rechtsklickmenü der Skizze, ergänzt um OK, Abbrechen und In Browser suchen |
| laufender Befehl | nur OK, Abbrechen |

- Was die drei heutigen Rechtsklickmenüs der Ansicht (`viewport.rs`) darüber hinaus bieten, etwa
  Material oder Darstellung entfernen, bleibt an der passenden Stelle erhalten. Kein Eintrag fällt
  weg.
- Grundebenen haben die Zeile der Konstruktionsebene ohne „Element bearbeiten“, „Auswählbar“ und „In
  Zeitachse suchen“.
- Die Einträge richten sich nach dem zuletzt gewählten Element. Sind mehrere Arten gewählt, bleiben
  nur Einträge, die für alle gelten.
- „Ein-/Ausblenden“ und „Auswählbar“ an Fläche oder Kante wirken auf den Körper.
- „Element bearbeiten“ öffnet das Feature, das die Fläche erzeugt hat; ist es nicht eindeutig,
  bleibt der Eintrag grau.
- Kürzel stehen rechts, wie in den Menüs.

### 5.6 Folgen für den Rechtsklick
- Ein Rechtsklick bricht Skizzenwerkzeuge, Wahlmodi und Navigationswerkzeuge nicht mehr direkt ab.
  Er öffnet das Rad; „Abbrechen“ liegt links, also genügt ein kurzer Zug nach links. Esc bleibt.
- Während mit der linken Taste gezogen wird (Auswahlfenster, Griffe, Punkte), bricht der Rechtsklick
  den Zug ab wie heute und öffnet kein Menü.
- Umgestellt werden die Stellen in `viewport.rs`, `sketch_view.rs`, `sketch_triad.rs`, `nav_tool.rs` und
  `insert/calibrate.rs`.
- Liegt „Schwenken“ oder „Drehen“ durch eigene Belegung auf der rechten Taste, gilt das Ziehen der
  Ansicht. Das Rad gibt es dann nur per Klick.

## 6. Befehlsbox (S)

- S öffnet die Box am Zeiger, das Suchfeld hat den Fokus. Titel „Konstruktion-Verknüpfungen“ im
  Modell, „Skizze-Verknüpfungen“ in der Skizze.
- Über dem Feld stehen die angehefteten Befehle als Symbole mit Tooltip. Ein Klick führt aus und
  schließt.
- Suche: Teilwort im Namen, ohne Groß-/Kleinschreibung; mehrere Wörter müssen alle vorkommen.
  Reihenfolge: Name beginnt so, ein Wort beginnt so, Teilwort; darin nach Name. Höchstens 12
  Treffer mit Symbol und Kürzel.
- Der oberste Treffer ist gewählt, Pfeiltasten wechseln, Enter oder Klick führt aus. Nicht
  Verfügbares steht grau mit Grund am Ende und lässt sich nicht ausführen.
- Ein Pfeil rechts am Treffer (beim Darüberfahren) und der Rechtsklick auf ein Symbol öffnen „An
  Verknüpfungen anheften“ bzw. „Von Verknüpfungen lösen“. **[Abgleich]**
- Vorgaben: im Modell Extrusion und Abrunden (Fusions übrige drei sind Komponentenbefehle), in der
  Skizze Linie, Rechteck mit zwei Punkten und Kreis.
- Die Listen stehen in der Programmkonfiguration, mit den festen Namen der Aktionen und nur, wenn
  sie von der Vorgabe abweichen. Unbekannte Namen (Plug-in entfernt) werden übersprungen, aber
  behalten.
- Esc, Klick daneben oder S bei leerem Feld schließt.
- Die Box öffnet nicht, solange ein Befehl läuft oder ein Eingabefeld die Tastatur hat; in einem
  Zeichenwerkzeug ohne begonnene Form öffnet sie.
- Die Tastenübersicht verliert S. Sie bleibt unter „Ansicht → Tastenkürzel“ und ist belegbar.
  Eine eigene Belegung von S bleibt unangetastet.

## 7. Auswahlbefehle

Untermenü „Auswahlwerkzeuge“ im Menü „Auswählen“, in dieser Reihenfolge. Sie ergeben eine
normale Auswahl ohne Rückgängig-Schritt; einzige Ausnahme ist der letzte. Kandidaten sind sichtbare und auswählbare Objekte. Abbrechen
stellt die vorige Auswahl wieder her.

- **Nach Name wählen:** Feld „Name“, Haken „Körper“, Knopf „Suchen“ (erst mit Text), Feld
  „Ausgewählte Elemente“ mit der Anzahl, OK, Abbrechen. Teilwort, ohne Groß-/Kleinschreibung. Enter
  sucht und bestätigt. Der Browser klappt zu den Treffern auf. Abweichung: Den Haken „Komponenten“
  gibt es noch nicht, darum ist „Körper“ von Anfang an gesetzt.
- **Nach Begrenzung auswählen:** „Schwerpunkt“ (Körper wählen), „Begrenzungsform“ Quader, Zylinder
  oder Kugel, „Auswahltyp“ Innere oder Äußere Begrenzung, Haken „Geschnitten“ (aus), Maße: Quader
  X/Y/Z, Zylinder X-Achse und Radius, Kugel Radius. Vorgabe: Maße des Hüllquaders des Körpers. Die
  Form steht in der Ansicht, Griffe ändern die Maße, Treffer leuchten sofort. Gewählt werden Körper,
  der Schwerpunktkörper zählt mit. Geprüft wird die Form gegen die Dreiecke des Körpers, nicht nur
  gegen seinen Hüllquader. Lage des Zylinders: Achse X. **[Abgleich]**
- **Auswahl nach Größe:** Felder „Min“ und „Max“ mit zwei Schiebern. Größe ist die Diagonale des
  achsparallelen Hüllquaders; die Grenzen zählen mit. Bereich 0 bis zum größten Körper, Vorgabe 0
  bis zur Hälfte davon. Treffer leuchten sofort.
- **Auswahl invertieren:** ohne Fenster. Bleibt bei der Art des zuletzt gewählten Elements: Fläche
  → alle anderen Flächen, Kante → alle anderen Kanten, Körper → alle anderen Körper; ebenso Skizzen
  und Konstruktionsgeometrie. Elemente anderer Art fallen aus der Auswahl. Leere Auswahl → alles
  Sichtbare. Filter und Priorität gelten.
  Gemessen (Fusion-Messung 2026-12-21): „alles Sichtbare“ heißt Körper und Skizzen mit Inhalt,
  ohne Konstruktionsgeometrie und Leinwände; „Auswahl nach Größe“ wählt nur Körper (eigene Art
  Körper/Komponente im Fenster).
- **Anfangsknoten und Umgrenzung:** Feld „Umgrenzung“ (Flächen und Kanten), Feld „Ausgangsfläche“
  (eine Fläche desselben Körpers), Knopf „Aktualisieren“, OK, Abbrechen. Ergebnis sind alle Flächen,
  die von der Ausgangsfläche über gemeinsame Kanten erreichbar sind, ohne eine Umgrenzungskante zu
  überschreiten oder eine Umgrenzungsfläche zu betreten. Mit OK entsteht ein Auswahlsatz, wie in
  Fusion; das ist ein Rückgängig-Schritt. Feldnamen **[Abgleich]**.

## 8. Isolieren, Auswahlsperre, Suchen

- **Isolieren** (Körper, auch mehrere) blendet alle anderen Körper, Skizzen samt Skizzengruppen,
  Konstruktionsobjekte, Leinwände und Grundebenen aus und zeigt die gewählten, auch wenn deren
  eigenes Auge oder der Ordner „Körper“ aus war. Neue Objekte sind danach sichtbar.
- Isolieren ist eine **eigene Schicht über den Augen**: Der Browser zeigt den wirksamen Stand wie in
  Fusion, die Augen selbst bleiben gespeichert, wie sie waren. Grund: Stückliste und Blätter folgen
  den Augen (`set_visibility` gleicht die Blätter ab). Würde Isolieren die Augen umschalten, gingen
  Folgeblätter samt Bearbeitung verloren. Zeichnungen, Stückliste, Export und Vorschaubilder
  beachten die Isolierung darum nicht.
- Klickt man währenddessen das Auge eines ausgeblendeten Objekts an, verlässt es die Schicht und ist
  sichtbar. Ein Auge am isolierten Körper blendet ihn aus.
- Beim isolierten Körper heißt der Eintrag „Isolierung aufheben“, bei anderen bleibt „Isolieren“ und
  wechselt die Isolierung.
- **Isolierung aufheben** entfernt die Schicht: Was vorher aus war, ist wieder aus.
- **Alle anzeigen** beendet eine Isolierung und schaltet alle Körper-Augen und den Ordner „Körper“
  an. Skizzen und Konstruktionsobjekte kehren zu ihrem eigenen Auge zurück.
- **Auswählbar/Nicht auswählbar** für Körper, Skizzen und Konstruktionsobjekte: In der Ansicht nicht
  mehr anklickbar, nicht hervorgehoben, nicht von Fenster, Freihand, Malen und Auswahlwerkzeugen
  erfasst, auch nicht in Wahlfeldern von Dialogen. Klicks gehen hindurch auf das Nächste dahinter.
  Im Browser und über Auswahlsätze bleibt das Objekt wählbar. Das Symbol im Browser trägt ein
  kleines Sperrzeichen. Verdeckte Kanten und Tiefenprüfung bleiben unverändert.
- Leinwände haben den Schalter schon (`selectable`); der Eintrag benutzt ihn, es gibt keinen
  zweiten. Grundebenen lassen sich nicht sperren.
- Alle vier sind je ein Rückgängig-Schritt und ändern das Modell nicht (keine Neuberechnung).
- Einträge: Liste des Markierungsmenüs und Kontextmenüs im Browser.
- **In Browser suchen** klappt auf und rollt hin (vorhanden), **In Zeitachse suchen** ebenso
  (vorhanden), **In Fenster suchen** passt die Ansicht auf das Objekt ein und wählt es, neu.
- **Benutzerkoordinatensystem (BKS, TP 7 Etappe 3, nach dieser Spec auf master):** zählt überall
  als Konstruktionsobjekt. Isolieren blendet es aus (seine Kinder mit ihm); es lässt sich sperren
  (Ursprung, Achsen und Ebenen des BKS folgen ihm und haben keine eigene Sperre, wie Grundebenen);
  „Auswahl invertieren“ mit einem BKS oder Kind als letztem Element wählt die übrige
  Konstruktionsgeometrie samt BKS und eingeblendeten Kindern, „alles Sichtbare“ (leere Auswahl)
  enthält es wie gemessen nicht; „In Fenster suchen“ passt auf den Ursprung bzw. das Kind ein, die
  Zeitachse findet das BKS. Liste: BKS wie Achse und Punkt, Kinder mit Ein-/Ausblenden, Suchen und
  bei Ebenen „Skizze erstellen“. Nicht gegen Fusion gemessen (offene-punkte.md, Prüfpunkt Handtest).

## 9. Datei

- `Visibility` bekommt `locked` (Körper, Features) und `isolation` (isolierte Körper,
  dadurch ausgeblendete Körper, Features, Skizzengruppen und Grundebenen). Beides gehört damit zu Snapshot, Rückgängig und Datei.
- Neues Dateiformat **43**, geschrieben nur, wenn eines der beiden Felder nicht leer ist (eine
  Isolierung ohne isolierten Körper gilt als leer und wird nie geschrieben). Alle anderen Dateien
  bleiben bytegleich. TP 7 Etappe 3 kam mit Format 41 (Benutzerkoordinatensystem) zuerst nach
  master, danach der TP 7 Nachtrag Achsstrecken mit Format 42 (Achsen als Quelle); diese Nummer
  ist darum zweimal nachgerückt (`needs_format_43` vor `needs_format_42` vor `needs_format_41`).
  Eine Datei nur mit BKS bleibt bei 41, eine mit Achsen als Quelle bei 42.
- Bezüge auf gelöschte Objekte fallen weg wie bei den Augen (`pruned_visibility`).
- Alte Versionen eines Dokuments (Nur-Lesen): Rad und Box öffnen; Befehle, die ändern, sind grau.

## 10. Fehler und Randfälle

- Verschwindet das Ziel, während das Menü offen ist (Rückgängig per Taste), schließt es.
- Ein Tabwechsel oder ein Fenster, das davor aufgeht, schließt Rad und Box.
- Nichts gefunden (Name, Größe, Begrenzung): „0“ im Feld, OK ist gesperrt.
- Ein leerer oder winziger Bereich (Min größer als Max) sperrt OK mit Meldung.
- Ein isolierter Körper wird gelöscht: Er fällt aus der Schicht. War es der letzte, endet die
  Isolierung.

## 11. Tests und Messung

- Katalog: Vollständigkeit; Grund je grauem Befehl in de und en.
- Rad: Richtung aus Winkel für alle acht Plätze und beide Räder, 24-px-Grenze, 250 ms, Zug über das
  Skizzenrad, Randlage, laufender Befehl, grauer Platz.
- Rechtsklick: je umgestellter Stelle „öffnet Rad“, „Zug nach links bricht ab“, „Linkszug + rechts
  bricht nur den Zug ab“; Zug nach oben links ohne Auswahl löscht nichts.
- Liste: je Zeile der Tabelle in §5.5.
- Box: Suche, Reihenfolge, Pfeiltasten, Anheften samt Neustart, S mit eigener Belegung.
- Auswahl: jeder Befehl mit Körpern bekannter Maße, gesperrten und ausgeblendeten Körpern;
  Umkehren je Art, gemischt und leer.
- Isolieren: Blätter und Stückliste bleiben gleich, Augen vorher/nachher, neuer Körper, eigenes Auge dazwischen, Löschen, Rückgängig.
- Datei: Format 43 nur bei Bedarf, alte Dateien (auch Format 41 mit BKS und 42 mit Achsen als Quelle) bytegleich, Laden und Speichern.
- Messung (Release): Rad und Box öffnen unter 16 ms bei 1000 Features; Suche über alle Befehle unter
  1 ms; „Nach Begrenzung“ bei 200 Körpern mit zusammen 1 Mio. Dreiecken unter 100 ms je Änderung.

## 12. Was dem Bau überlassen ist

Farben, Abstände und Schrift des Rads im Stil von PlanoraCAD (hell und dunkel), Aussehen des
Sperrzeichens, Aufteilung in Dateien, Reihenfolge der neuen Aktionen in den Einstellungen.

Im Bau entschieden (Task 9, Gründe in `offene-punkte.md`): OK aus dem Rad ohne getippten Wert
setzt in der Linie keinen Punkt am Zeiger; „Skizze ▾“ öffnet das Skizzenrad im offenen Rad per
Klick und (seit dem Handtest, wie in Fusion gemessen) schon, wenn der Zeiger 0,25 s auf dem Platz
steht (Wartezeit nicht gemessen, Prüfpunkt Handtest); Triade, Würfel und Home-Knopf behalten ihr eigenes Rechtsklickmenü; „Kalibrieren“ und „Im
Modell wählen“ zählen als Wahlmodus.

Im Bau entschieden (Task 10, nicht gegen Fusion gemessen, Prüfpunkte im Handtest, Gründe in
`offene-punkte.md`): Invertieren läuft über alle sichtbaren Körper; ist die Art des zuletzt
gewählten Elements im Filter aus, wird die Auswahl leer; bei leerer Auswahl wirkt der Filter auf
die gemessene Menge (ohne „Körper“ Flächen, sonst Kanten; ohne Kurven Punkte), eine Skizze ohne
Kurven trägt ihre Punkte bei; „Auswahl nach Größe“ beachtet den Auswahlfilter nicht.

Im Bau entschieden (Task 11, nicht gegen Fusion gemessen, Prüfpunkte im Handtest, Gründe in
`offene-punkte.md`): „Nach Name wählen“ sucht nur Körper (keine Skizzen, keine Konstruktionsgeometrie),
ohne Auswahlfilter, mit abgeschnittenem Rand des Textes und ohne Platzhalter; nach einer Änderung des
Textes bleibt die Auswahl der letzten Suche, bis neu gesucht wird. Der Haken „Körper“ ist gesetzt und
ohne ihn findet der Befehl nichts.

Im Bau entschieden (Task 12, Kennzeichnung je Punkt, Gründe in `offene-punkte.md`): „Nach Begrenzung
auswählen“ setzt die Form in den Mittelpunkt des Hüllquaders des Schwerpunktkörpers, achsparallel
(nicht gemessen, Prüfpunkt Handtest); Vorgaben Quader = Kanten, Zylinder X-Achse = Kante X und Radius
= halbe größere Kante Y/Z, Kugel Radius = halbe größte Kante, ein neuer Schwerpunkt setzt sie zurück
(nicht gemessen, Prüfpunkt Handtest); ein Körper, der die Form umschließt, ohne sie zu berühren,
liegt außen, der Rand zählt als innen (nicht gemessen, Prüfpunkt Handtest); der Schwerpunktkörper
zählt mit (gemessen, Quelle: Fusion-Messung 2026-12-21), auch bei „Äußere Begrenzung“ (nicht
gemessen, Prüfpunkt Handtest); Kandidaten sind wählbare Körper ohne Auswahlfilter, Netzkörper mit
ihrem Anzeigenetz, Körper ohne Dreiecke nie (nicht gemessen, Prüfpunkt Handtest); ein Klick auf
denselben Körper leert den Schwerpunkt, Griffe je Maß in +X/+Y/+Z, 0,1-mm-Raster (nicht gemessen,
Prüfpunkt Handtest).

Im Bau entschieden (Task 13, Kennzeichnung je Punkt, Gründe in `offene-punkte.md`): „Anfangsknoten
und Umgrenzung“ steht zuletzt im Untermenü (gemessen, Quelle: Fusion-Messung 2026-12-21); die
Feldnamen „Umgrenzung“, „Ausgangsfläche“, „Aktualisieren“ und englisch „Boundary Faces“, „Seed Face“,
„Update“ (nicht gemessen, Prüfpunkt Handtest); benachbart heißt eine gemeinsame Kante, eine Kante mit
mehr als zwei Flächen verbindet alle, die Ausgangsfläche zählt immer, Umgrenzung aus einem anderen
Körper zählt nicht (nicht gemessen, Prüfpunkt Handtest); Vorauswahl von Flächen und Kanten wird
Umgrenzung, „Umgrenzung“ ist zuerst aktiv, ein Klick in „Ausgangsfläche“ ersetzt, derselbe leert
(nicht gemessen, Prüfpunkt Handtest); eine Feldänderung rechnet nicht neu, erst „Aktualisieren“, OK
rechnet selbst (nicht gemessen, Prüfpunkt Handtest); OK legt den Satz über „Auswahlsatz erstellen“ an
(Vorgabename, ein Schritt; Benennung nicht gemessen, Prüfpunkt Handtest); in alten Versionen gesperrt
wie „Auswahlsatz erstellen“.

Im Bau entschieden (Task 14, Kennzeichnung je Punkt, Gründe in `offene-punkte.md`): Namen „In
Fenster suchen“, „In Browser suchen“, „In Zeitachse suchen“ und die Einträge der Liste (gemessen,
Quelle: Fusion-Messung 2026-12-21); „In Fenster suchen“ passt mit der Rechnung von „Einpassen“ auf
die Hülle der Ziele ein, ohne Animation, Ebenen mit ihrem Rechteck in Standardgröße, mindestens 10
mm je Richtung (nicht gemessen, Prüfpunkt Handtest); ausgeblendete Ziele bleiben aus, wegisolierte
ebenso ohne Aufheben der Isolierung, nicht auswählbare werden gewählt wie im Browser (nicht
gemessen, Prüfpunkt Handtest); Browserzeilen bieten „In Fenster suchen“ und „In Zeitachse suchen“
(Grundebenen ohne Zeitachse), Zeitleistenschritte „In Fenster suchen“ nach „In Browser suchen“, das
Menü „Auswählen“ keine (nicht gemessen, Prüfpunkt Handtest); „In Browser suchen“ aus der Ansicht
lässt die Auswahl stehen, „In Zeitachse suchen“ wählt bei Körpern die Kette, sonst den Schritt
(nicht gemessen, Prüfpunkt Handtest); „In Fenster suchen“ bei offener Skizze gesperrt, alle drei
in alten Versionen frei, kein Rückgängig-Schritt.

## 13. Abnahme

Volle Prüfung auf Windows und Linux, Handtest nach eigenem Go, Abgleich der **[Abgleich]**-Stellen
in Fusion. Doku: `funktionen.md`, `offene-punkte.md`, Gegenüberstellung, Roadmap.
