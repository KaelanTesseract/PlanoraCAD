# TP 10 Abschluss, Paket 3: Bestandsliste (Flächenanalysen 10e bis 10h)

Diese Tabelle führt jeden Eintrag aus `offene-punkte.md` (Zebra 10e ab Z. 4216, Krümmung 10f ab Z. 4235, Entformung 10g ab Z. 4273, Isokurven 10h ab Z. 4292; Z. 4261 bis 4271 gehören nicht dazu) und die Nicht-Ziele der Teilprojekt-Specs. Jede Zeile trägt in „Paket-Punkt“ eine Kennung (`P3-n`, `S-…`, `Z-…`) oder einen Strich: Der Strich steht bei Entscheidungen, die kein offener Punkt sind, und bei Punkten, die in ein anderes Teilprojekt wandern. Grundlage ist die Spec `specs/2026-12-10-tp10-abschluss-design.md`, Paket 3.

**Spalten:** Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status.

**Kennungen:** `P3-1` bis `P3-24` sind die Nummern der Spec, Paket 3. `S-10f-1`, `S-10f-2`, `S-10g-1` sind die Einträge aus der Spec (Z. 74 bis 77). `Z-10f-1`, `Z-10f-2`, `Z-10g-1`, `Z-10h-1` sind Zusatzpunkte, die nach der Lücken-Regel zu diesem Paket gehören.

**Status-Werte:**
- `offen`
- `erledigt` (mit Zusatz in Klammern)
- `verschoben nach …`
- `verschoben (Folgearbeit, Kennung)`
- `bleibt eigene Festlegung`
- `Entscheidung, kein offener Punkt`

**Fertig heißt:** Das Paket ist fertig, wenn in der Tabelle kein Status `offen` mehr steht.

**Lücken-Regel:** Ein echter offener Punkt, der hier fehlt, gehört automatisch zu diesem Paket, wenn er in 10e bis 10h liegt. Er bekommt eine neue Zeile und wird nach demselben Maßstab erledigt.

## Bestand

| Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status |
|---|---|---|---|
| offene-punkte.md:4220 | Analysen nicht in der Plugin-Schnittstelle 1.0 | – | verschoben nach Plug-in-Schnittstelle (nach 1.1) |
| offene-punkte.md:4221 | Pole und Spitzen: Normale aus dem Netz statt Grenzwert | P3-1 | erledigt (TP 10 Paket 3, Task 5) |
| offene-punkte.md:4222 | Spindeltorus hat keine eigene Entartungsprüfung | P3-2 | erledigt (TP 10 Paket 3, Task 3) |
| offene-punkte.md:4223 | Name „Zebra{n}“ zählt gemeinsam mit anderen Analysen | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4224 | Ohne Speicherpuffer wird die Normale nur genähert gelesen | P3-3 | erledigt (TP 10 Paket 3, Task 5) |
| offene-punkte.md:4225 | NURBS-Auswertung: Grad, Steuerpunkte und Knoten begrenzt | P3-4 | erledigt (TP 10 Paket 3, Task 6) |
| offene-punkte.md:4226 | Höchstens 32 Zebra-Analysen zugleich, die neuesten zählen | P3-5 | erledigt (TP 10 Paket 3, Task 6) |
| offene-punkte.md:4227 | Analyse zu groß für die Grafikkarte, nichts hochgeladen | P3-6 | erledigt (TP 10 Paket 3, Task 6) |
| offene-punkte.md:4228 | Zwei Newton-Schritte je Pixel statt einem; Spec berichtigen | P3-7 | erledigt (TP 10 Paket 3, Task 7) |
| offene-punkte.md:4229 | Streifenwinkel nahe der Hochachse wird übersprungen | P3-8 | erledigt (TP 10 Paket 3, Task 7): gebaut ohne zweite Bezugsachse; Höhenwinkel über `atan2(y, ρ)` statt `asin(y)`, auf der Achse ein fester Wert; die Variante mit zweiter Bezugsachse ließ den Grafiktreiber abstürzen (device lost) |
| offene-punkte.md:4230 | Rückgängig bei offenem Fenster schließt das Fenster | P3-9 | erledigt (TP 10 Paket 3, Task 8) |
| offene-punkte.md:4231 | Ältere Zebra-Analyse bearbeiten: Vorschau bei Überschneidung leer | P3-10 | erledigt (TP 10 Paket 3, Task 7) |
| offene-punkte.md:4232 | Menüeintrag Zebra nutzt das Symbol Distance | P3-11 | erledigt (TP 10 Paket 3, Task 9) |
| offene-punkte.md:4233 | Festlegungen der Spec zum Gegenlesen (Streifenbild, Qualität) | Handtest Paket 3 | Entscheidung, kein offener Punkt (Gegenlesen im Handtest) |
| offene-punkte.md:4237 | Spitzer Kegel meldet 0 mm statt „scharf“ | S-10f-1 | erledigt (TP 10 Paket 3, Task 3) |
| offene-punkte.md:4238 | Krümmungsanalysen nicht in der Plugin-Schnittstelle 1.0 | – | verschoben nach Plug-in-Schnittstelle (nach 1.1) |
| offene-punkte.md:4239 | Palette und Formeln der Krümmungskarte nicht bestätigt | Z-10f-2 | erledigt (bestätigt, Task 2) |
| offene-punkte.md:4240 | Gauß-Formel mit Skala und Raumdiagonale | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4241 | Hauptkrümmungen: Minimum und Maximum, Farbgrenzen | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4242 | Vorzeichen der Krümmung bezogen auf die Außennormale | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4243 | Minimalradius-Regel mit Rot, Gelb, Grün | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4244 | Eingabegrenzen von 1e-6 bis 1e6 | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4245 | Radien in Dokumenteinheit statt mm (Abweichung von der Spec) | S-10f-2 | bleibt eigene Festlegung (Task 10; F10 nicht belegt, Anzeige in der Dokumenteinheit wie bisher) |
| offene-punkte.md:4246 | Vorgaben der Krümmungskarte (Gauß, Glatt, Skala 50) | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4247 | Scharfe Kanten: Prüfpunkte, evtl. nicht asynchron gerechnet | P3-15 | erledigt (bestätigt im Code, Task 10) |
| offene-punkte.md:4248 | NURBS-Pol je Pixel grau, wie beim Zebra | P3-1 | erledigt (TP 10 Paket 3, Task 5) |
| offene-punkte.md:4249 | Kleinster Radius bei NURBS nur über Raster, ohne Schranke | P3-12 | erledigt (TP 10 Paket 3, Task 4) |
| offene-punkte.md:4250 | Gescheiterter Minimalradius-Auftrag zeigt Fehler bis zur Modelländerung | Z-10f-1 | erledigt (TP 10 Paket 3, Task 10) |
| offene-punkte.md:4251 | Torus-Radius zählt nur Kandidaten im Flächenbereich | P3-13 | erledigt (TP 10 Paket 3, Task 3) |
| offene-punkte.md:4252 | GL-Rückfall und Netzkörper zeigen die Krümmung grau | P3-3, P3-14 | P3-3 (GL-Rückfall) erledigt (TP 10 Paket 3, Task 5); P3-14 (Netzkörper) erledigt (TP 10 Paket 3, Task 10) |
| offene-punkte.md:4253 | Kleinster Radius auch bei ausgeblendeter Analyse sichtbar | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4254 | Höchstens 32 Flächenanalysen zugleich, gemeinsam gezählt | P3-5 | erledigt (TP 10 Paket 3, Task 6) |
| offene-punkte.md:4255 | Gemeinsame Protokollmeldungen „Surface analysis …“ | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4256 | Dateiformat 31 für Krümmung und Minimalradius | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4257 | Keine Färbung in Zeichnung, Export, Vorschaubild | – | Entscheidung, kein offener Punkt (Exporte: verschoben nach Zeichnungen Stufe 2) |
| offene-punkte.md:4258 | Menüeinträge unter „Prüfen“ ohne Standardtaste | P3-11 | erledigt (TP 10 Paket 3, Task 9) |
| offene-punkte.md:4259 | Restfälle der GPU-Ausnahmeliste: keine | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4275 | Dateiformat 32 für Entformschräge und Zugänglichkeit | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4276 | Höchstens 4 Tiefenkarten zugleich | P3-17 | erledigt (TP 10 Paket 3, Task 11): bis 8 Ebenen, bei Speichermangel die frühere Grenze 4 |
| offene-punkte.md:4277 | Grafikspeicher der Tiefenkarten, Rückfall auf kleinere Größe | P3-17, P3-18 | erledigt (TP 10 Paket 3, Task 11) |
| offene-punkte.md:4278 | Kein Werkzeugdurchmesser, nur Sichtlinie | P3-16 | bleibt eigene Festlegung (Task 11, F1 nicht belegt) |
| offene-punkte.md:4279 | Keine Skizzenlinien als Richtung | P3-16 | erledigt (bestätigt, Task 11): F2 belegt, Fusion nennt keine Skizzenlinien |
| offene-punkte.md:4280 | Entformung nicht in der Plugin-Schnittstelle 1.0 | – | verschoben nach Plug-in-Schnittstelle (nach 1.1) |
| offene-punkte.md:4281 | Toleranz-Vorgabe ±3°, von Fusion nicht bestätigt | P3-16 | erledigt (TP 10 Paket 3, Task 11): Vorgabe ±0,5° Versatz zum Winkel wie Fusion, Felder zeigen den Versatz (0 bis 5°); gespeichert weiter absolut, alte Dateien unverändert |
| tp10-abschluss-paket3-fusion.md:F3 | Entformwinkel bei der Eingabe auf ±15° begrenzt (ältere größere Werte bleiben) | P3-16 | erledigt (TP 10 Paket 3, Task 11) |
| tp10-abschluss-paket3-fusion.md:F3 | Toleranzanzeige der Entformschräge ab Werk an (nur neue Analysen) | P3-16 | erledigt (TP 10 Paket 3, Task 11) |
| offene-punkte.md:4282 | Eigene Farben und Verläufe der Entformung | – | verschoben nach TP 29 (Entformungsfarben) |
| offene-punkte.md:4283 | Ursprungsachsen nur im Ursprung-Ordner wählbar | P3-16 | bleibt eigene Festlegung (Task 11, F4 nicht belegt) |
| offene-punkte.md:4284 | Vorzeichen der Richtung in der Doku belegen | S-10g-1 | erledigt (TP 10 Paket 3, Task 15): Regel mit Beleg aus `draft.wgsl` und `draft_direction` in `docs/funktionen.md`, Abschnitt Entformschräge; die Fusion-Hilfeseite zur Entformschräge ist nicht lesbar (404), darum kein Fusion-Link |
| offene-punkte.md:4285 | Nur gewählte Körper verdecken; Querschnitt wirkt nicht auf Tiefenkarte | P3-16, Z-10g-1 | Verdeckung: erledigt (TP 10 Paket 3, Task 11), alle sichtbaren Körper verdecken wie in der Spec; Querschnitt (Z-10g-1): bleibt eigene Festlegung (Task 11, F6 nicht belegt) |
| offene-punkte.md:4286 | Netzkörper: Netznormale bei Entformschräge, verdecken bei Zugänglichkeit | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4287 | GL-Rückfall: Punkt und Normale aus dem Netz, gröber | P3-17 | erledigt (TP 10 Paket 3, Task 11): die Zugänglichkeit nimmt im Rückfall die Normale der Eckentextur (Task 5), der Punkt bleibt aus dem Netz |
| offene-punkte.md:4288 | Höchstens 32 Flächenanalysen zugleich, gemeinsam gezählt | P3-5 | erledigt (TP 10 Paket 3, Task 6) |
| offene-punkte.md:4289 | Keine Färbung in Zeichnung, Export, Vorschaubild | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4290 | Menüeinträge unter „Prüfen“ ohne Standardtaste | P3-11 | erledigt (TP 10 Paket 3, Task 9) |
| offene-punkte.md:4294 | Dateiformat 34 für Isokurven und Krümmungskamm | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4295 | Vorgaben, Farben, Zahnrichtung sind eigene Festlegungen | P3-19 | Farben: verschoben nach TP 29. Der übrige Teil ist erledigt oder bleibt Festlegung: Vorgaben erledigt (TP 10 Paket 3, Task 12), F7 belegt: Anzahl 5 (getrennt je Richtung), Dichte 50, Maßstab ab 0, Kämme aus, U und V; gilt auch für den Krümmungskamm an Kanten, nicht für den Skizzenkamm. Maßstab-Vorgabe 1: bleibt eigene Festlegung (Fusion-Vorgabe 10 belegt, aber Maßstab-Einheit nicht vergleichbar). Zahnrichtung: bleibt eigene Festlegung |
| offene-punkte.md:4296 | Beschneiden nach Skizzen-Code statt Abtastrezept der Spec | P3-19 | erledigt (TP 10 Paket 3, Task 12): gleichwertig, belegt mit `clip_matches_the_sampling_recipe`, Begründung in `docs/funktionen.md`; dabei Fehler im Nachschärfen (`refine`) behoben |
| offene-punkte.md:4297 | Keine Mindestlänge der Zähne in Pixeln | P3-19 | bleibt eigene Festlegung (Task 12, F8 nicht belegt) |
| offene-punkte.md:4298 | Isokurven nicht in der Plugin-Schnittstelle 1.0 | – | verschoben nach Plug-in-Schnittstelle (nach 1.1) |
| offene-punkte.md:4302 | Beide Richtungen laden das Netz zweimal hoch | – | erledigt (vor Paket 3) |
| offene-punkte.md:4303 | Dialogcode für Entformschräge und Zugänglichkeit doppelt | – | erledigt (vor Paket 3) |
| offene-punkte.md:4304 | Neuversuch nach zu wenig Grafikspeicher bei jedem Bild | – | erledigt (vor Paket 3) |
| offene-punkte.md:4305 | Textur bleibt bei nicht gezeichneter 3D-Ansicht | – | erledigt (vor Paket 3) |
| offene-punkte.md:4306 | Doppelklick auf Fläche nimmt nur deren Körper auf | – | erledigt (vor Paket 3) |
| offene-punkte.md:4307 | Maßstabänderung am Kamm rechnet Kantentabellen im Hauptthread | – | erledigt (vor Paket 3) |
| offene-punkte.md:4308 | Ziele werden auf dem UI-Faden mehrfach aufgelöst | – | erledigt (vor Paket 3) |
| offene-punkte.md:4309 | Doppelte beim Laden quadratisch entfernt | – | erledigt (vor Paket 3) |
| offene-punkte.md:4313 | Fensterumrisse bei 1000 Flächen oder Kanten ohne Zwischenspeicher | P3-20 | erledigt (TP 10 Paket 3, Task 12): Umrisse je Fläche und Stand der Körper im `IsoCache` gemerkt |
| offene-punkte.md:4314 | Jeder fertige Isokurven-Job baut alle Darstellungen neu | P3-20 | erledigt (TP 10 Paket 3, Task 12): Ergebnisstand je Analyse |
| offene-punkte.md:4315 | Strichkosten bei sehr großen Zielen messen | P3-24 | gemessen, Handtest offen (Task 14): 0,66 ms je Bild (Release, 1000 Flächen mit Isokurven, 1000 Kanten mit Kamm, 1920×1080; vorher 59,8 ms, Ursache 65 Punkte je gerader Linie, jetzt ausgedünnt). Zusatzmessungen: mit Querschnitt durch die Mitte 0,97 ms; `has_warning` einer ausgeblendeten Analyse mit 1000 Flächenzielen 0,03 ms (vorher 38 ms, jetzt je Stand der Körper gemerkt); `vertex_curvatures` bei 100 489 Ecken 57 ms. Die Kämme der geraden Prismenkanten haben keine Zähne, gekrümmte Kämme (Wellenrand aus 500 Bögen, Kamm auf 1000 Bogenkanten, Dichte 50, Isokurven auf allen 502 Flächen): 31,1 ms je Bild, mit Querschnitt 26,7 ms, über 8 ms; Kostenstelle: Erzeugen von 2,9 Mio. Eckpunkten in `push_stroke` je Bild (Linien 13,6, Hüllen 10,5, Zähne 6,6 ms), nur mit Umbau zu senken; als Folgepunkt vorgeschlagen: Eckpunkte je Ansicht zwischenspeichern oder auf der GPU erzeugen. Ziel 4 ms gilt auf dem Rechner des Entwicklers im Handtest |
| offene-punkte.md:4316 | Isokurven-Auftrag kopiert den ganzen Körper | P3-20 | erledigt (TP 10 Paket 3, Task 12): der Auftrag teilt das `Arc<Solid>` des Körpers |
| offene-punkte.md:4317 | clip fällt bei leerem Schnitt auf die Hülle zurück | P3-21 | erledigt (TP 10 Paket 3, Task 12): leerer Schnitt: keine Linie |
| offene-punkte.md:4318 | sample_span fragt den Abbruch nicht ab | P3-21 | erledigt (TP 10 Paket 3, Task 12): Abbruch je Verfeinerungsschritt |
| offene-punkte.md:4319 | Pfeilhöhen-Test prüft nur den Sehnenmittelpunkt | P3-21 | erledigt (TP 10 Paket 3, Task 12): Prüfung bei 1/4, 1/2, 3/4 |
| offene-punkte.md:4320 | Gerade NURBS-Kante kann Rauschzähne tragen | P3-21 | erledigt (TP 10 Paket 3, Task 12): Krümmung unter 1e-6/L zählt als 0 |
| offene-punkte.md:4321 | Bogenlänge der Isokurve ist eine Sehnensumme | P3-21 | erledigt (TP 10 Paket 3, Task 12): Gauß-Legendre mit 5 Punkten je Teilstück |
| offene-punkte.md:4322 | Verworfene Kennungen zählen nicht in der Doppelprüfung | P3-21 | erledigt (TP 10 Paket 3, Task 12): verworfene Kennungen zählen mit |
| offene-punkte.md:4323 | Abbruch gilt je Auftrag, nicht je Fläche | P3-20 | erledigt (TP 10 Paket 3, Task 12): Ergebnis je Fläche, fertige Flächen bleiben beim Abbruch |
| offene-punkte.md:4324 | Zugänglichkeit: Neuversuch dauert bis etwa 10 s | P3-18 | erledigt (TP 10 Paket 3, Task 11): Freigabe im selben Bild, nach dem zweiten Fehlschlag kein Neuzeichnen alle 5 s mehr; der eine automatische Neuversuch wartet weiter 5 bis 10 s |
| offene-punkte.md:4325 | Isokurven und Kämme ignorieren die Schnittebene | P3-22 | bleibt eigene Festlegung (TP 10 Paket 3, Task 13; F9 nicht belegt): Linien und Hüllen enden an der Ebene des sichtbaren Querschnitts, Zähne mit Fuß auf der weggeschnittenen Seite fallen weg, Skizzen bleiben ganz |
| offene-punkte.md:4326 | Alte Parameterergebnisse bleiben im Zwischenspeicher | P3-20 | erledigt (TP 10 Paket 3, Task 12): Ergebnisse ohne sichtbaren Bedarf fallen weg |
| offene-punkte.md:4327 | Ausgeblendete Analyse mit verlorenem Ziel ohne Warnzeichen | P3-23 | erledigt (TP 10 Paket 3, Task 13): `missing_targets` rechnet aus dem Dokument; Schwerpunkt hatte die Lücke nicht (rechnet auch ausgeblendet) |
| offene-punkte.md:4328 | Grau nach fehlgeschlagenem Neuversuch der Textur | P3-18 | erledigt (TP 10 Paket 3, Task 11): Knopf „Erneut versuchen“ in Fenster und Kontextmenü der Zeile |

Einträge aus der Spec (Z. 74 bis 77), die zu diesem Paket gehören:

| Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status |
|---|---|---|---|
| tp10-abschluss-design.md:75 | Spitzer Kegel meldet „scharf“ statt 0 mm | S-10f-1 | erledigt (TP 10 Paket 3, Task 3) |
| tp10-abschluss-design.md:76 | Radien in Dokumenteinheit, nach der Fusion-Regel | S-10f-2 | bleibt eigene Festlegung (Task 10) |
| tp10-abschluss-design.md:77 | Vorzeichenregeln der Richtung in der Doku belegt | S-10g-1 | erledigt (TP 10 Paket 3, Task 15): siehe offene-punkte.md:4284 |

Zusatzpunkte nach der Lücken-Regel (10h):

| Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status |
|---|---|---|---|
| Bericht Task 3, Bedenken (vorbestehend, nicht Teil von P3-2) | Ein Spindeltorus, der die Achse berührt, bekommt keine V-Isolinien, weil `pole_vs` den Torus nicht kennt; ein Eintrag `±acos(−major/minor)` wäre nötig, `pole_vs` wird aber von Boolean, Blend und STEP-Import genutzt | Z-10h-1 | verschoben (Folgearbeit, Z-10h-1): eigener Kernel-Punkt, in `offene-punkte.md` unter Isokurven (10h) ebenfalls als „verschoben (Folgearbeit, Z-10h-1)“ geführt |

## In Fusion nachsehen

Belege und Quellen: `docs/superpowers/tp10-abschluss-paket3-fusion.md` (Stand 2026-12-12). Folgende Fragen sind in der Fusion-Hilfe und API-Doku nicht belegt; die Tasks 3, 10, 11, 12 und 13 tragen den Status ihrer Punkte ein („bleibt eigene Festlegung“) und lesen nur die Spalte Ergebnis.

- F1: Werkzeugdurchmesser der Zugänglichkeit (P3-16).
- F4: Ursprungsachsen als Richtung im Fenster der Zugänglichkeit (P3-16).
- F5: Verdecken nicht gewählter Körper bei der Zugänglichkeit (P3-16). Gebaut nach der Spec (Task 11): alle sichtbaren Körper verdecken; im Handtest gegen Fusion prüfen.
- F6: Wirkung einer sichtbaren Querschnittanalyse auf die Zugänglichkeit (Z-10g-1).
- F8: Mindestlänge der Kammzähne in Pixeln beim Herauszoomen (P3-19). Task 12: bleibt eigene Festlegung (keine Mindestlänge); im Handtest gegen Fusion prüfen.
- F7, Rest: Was bedeutet Fusions Kamm-Maßstab 10 in Zahnlänge? Fusion-Vorgabe 10 belegt, aber Maßstab-Einheit nicht vergleichbar → eigene Vorgabe 1 bleibt (P3-19, Task 12: bleibt eigene Festlegung).
- F9: Schnittebene bei Isokurven und Krümmungskamm (P3-22). Task 13: bleibt eigene Festlegung (Isokurven, Hüllen und Zähne enden an der Ebene des sichtbaren Querschnitts, Skizzen nicht); im Handtest gegen Fusion prüfen.
- F13: Zahnrichtung des Krümmungskamms (P3-19): In welche Richtung zeigen die Kammzähne in Fusion, zur Krümmungsmitte hin oder von ihr weg? Keine Seite gefunden, nicht belegt; Task 12: bleibt eigene Festlegung; im Handtest gegen Fusion prüfen.
- F10: Einheit der Radien in der Minimalradius-Analyse; die API nennt nur Zentimeter (S-10f-2).
- F12: Minimalradius an einer Kegelspitze (S-10f-1).
- Z-10f-2, offener Rest: Skalenformel der Gauß-Karte, Zahl der Bänder, Verlauf zwischen Grün und Rot und Vorgabewerte der Krümmungskarte. Die Farbfolge und das Gauß-Produkt sind bestätigt (F11).
- Festlegungen von 10e zum Gegenlesen: Streifenbild und „Hohe Qualität“ der Zebra-Analyse (Spec Z. 286); nicht in Fusion belegt, Gegenlesen im Handtest.

Belegt (so gebaut): F2 (keine Skizzenlinien als Richtung), F3 (Toleranz der Entformschräge: Versatz ±0,5°, Eingabe bis 5°, Winkel bis ±15°, Anzeige an; Task 11) und F7 (Vorgaben der Isokurven 5, 50; Maßstab 10 nicht übernommen, Einheit nicht vergleichbar, eigene Vorgabe 1).

## Handtest Paket 3

- [ ] Alle sichtbaren Punkte dieses Pakets (Spec Paket 3, Handtest)
  - Worauf achten: Jedes der folgenden Kästchen einmal in der Oberfläche durchgehen (1920×1080). Was anders aussieht, als in `docs/funktionen.md` steht, mit Bildschirmfoto notieren; Abstürze, graue Flächen ohne Hinweis und Ruckeln besonders beachten.
- [ ] Liste „In Fusion nachsehen“
  - Worauf achten: Je Frage F1, F4, F5, F6, F8, F9, F10 und F12 in Fusion selbst ausprobieren und das Ergebnis in `tp10-abschluss-paket3-fusion.md` eintragen. Weicht Fusion von der Festlegung ab, wird daraus ein eigener Punkt; die Ergebnisse dürfen ohne Hilfetexte und Bilder notiert werden.
- [ ] Festlegungen von 10e zum Gegenlesen (Streifenbild, „Hohe Qualität“)
  - Worauf achten: Streifen schwarz-weiß und unbeleuchtet, Deckkraft mischt mit der Körperfarbe; „Hohe Qualität“ macht die Streifenränder glatter. Ähnlich wie in Fusion? Abweichungen notieren.
- [ ] Pol-Normale an Kugel, Kegel, Torus (P3-1, P3-2)
  - Worauf achten: Zebra und Krümmungskarte auf Kugel, Kegel, Torus und einer NURBS-Kugel: am Pol und an der Kegelspitze keine grauen Punkte und keine Knicke im Streifenbild. Spitzer Kegel im Minimalradius zeigt „scharf“ statt 0 mm; Spindeltorus (kleiner Radius mindestens so groß wie der große) ohne Absturz und ohne unendliche Werte.
- [ ] Rückfall ohne Speicherpuffer nur per Testschalter (P3-3)
  - Worauf achten: Der Rückfall ist in der Oberfläche nicht einschaltbar, er ist nur durch Tests belegt. Hier nichts zu klicken; die echte GL-Prüfung steht im eigenen Kästchen „Rgba32Float-Rückfall-Textur“ weiter unten.
- [ ] Teil-Hochladen bei zu großer Analyse mit Hinweis (P3-6)
  - Worauf achten: Eine Analyse über sehr viele oder sehr große NURBS-Flächen: Die Körper, die noch in die Grafikkarte passen, sind gefärbt, die übrigen erscheinen normal gezeichnet, nie unsichtbar; das Fenster und `planora.log` nennen den Grund. Mehr als 32 Flächenanalysen: Die neuesten werden gezeichnet, das Protokoll sagt es.
- [ ] Streifen am Pol der Hochachse (P3-8)
  - Worauf achten: Zebra auf einer Kugel, senkrechte und waagerechte Streifen, Ansicht langsam drehen: rund um die Stelle, an der die Spiegelung genau nach oben zeigt, keine Lücke, kein Flimmern, keine Zacken; die Grafik darf nicht abstürzen.
- [ ] Rückgängig bei offenem Zebra-Fenster (P3-9)
  - Worauf achten: Analyse anlegen, per Doppelklick das Fenster öffnen, im Hauptfenster Rückgängig: Das Fenster bleibt offen und weist darauf hin, dass die Analyse weg ist; OK legt eine neue an. Dasselbe für die anderen sechs Analysefenster kurz prüfen.
- [ ] Ältere Zebra-Analyse bearbeiten bei Überschneidung (P3-10)
  - Worauf achten: Zwei Zebra-Analysen auf demselben Körper, die ältere bearbeiten: Die Vorschau zeigt die Streifen der bearbeiteten Analyse auf dem Körper, nicht leer. Nach Abbrechen gilt wieder die zuletzt angelegte.
- [ ] Eigene Menüsymbole der sieben Analysen (P3-11)
  - Worauf achten: Menü „Prüfen“: Zebra, Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit, Isokurven und Krümmungskamm haben je ein eigenes Symbol, passend zum Browser, in hellem und dunklem Aussehen und in beiden Schriftgrößen scharf und ohne den Text zu berühren.
- [ ] Krümmung auf Netzkörpern statt Grau (P3-14)
  - Worauf achten: STL-Netzkörper mit der Krümmungskarte (Gauß und Hauptkrümmungen): Verlauf statt Grau; nur an offenen Rändern oder scharfen Ecken darf es grau bleiben. Ein Körper ohne Rand (zum Beispiel eine Kugel aus Dreiecken) zeigt ein glattes Bild ohne Dreiecksmuster.
- [ ] Zugänglichkeit: Richtung, Verdeckung, Tiefenkarten (P3-16, P3-17)
  - Worauf achten: Richtung wählen (Fläche, Kante, Ursprungsebene), „Umkehren“ und „Beide“; ein nicht gewählter sichtbarer Körper im Weg verdeckt (F5, mit Fusion vergleichen); neun sichtbare Analysen: die neunte ist grau mit Hinweis.
- [ ] Entformschräge: Toleranz, Winkelfelder, Vorzeichen (F3, S-10g-1)
  - Worauf achten: Toleranz ist ein Versatz zum Winkel (Vorgabe 0,5°, Felder 0 bis 5°), Toleranzanzeige bei neuen Analysen an, Winkel nur bis ±15° eingebbar; eine ältere Datei behält ihre Werte. Vorzeichen bei Zugrichtung nach oben: die Oberseite eines Quaders zeigt +90°.
- [ ] Knopf „Erneut versuchen“ nach zu wenig Grafikspeicher (P3-18)
  - Worauf achten: Wenig Grafikspeicher lässt sich kaum erzwingen. Sichtprüfung: Knopf im Fenster und Eintrag im Kontextmenü der Zeile sind da; Näheres im nächsten Kästchen. Beim Minimalradius: nach einem Fehlschlag zeigt das Fenster „Erneut versuchen“ neben dem Wert.
- [ ] Isokurven-Vorgaben und Mindestlänge der Zähne (P3-19)
  - Worauf achten: Neue Isokurven- und Krümmungskammanalyse zeigen Dichte 50 und Maßstab 1; Zahnlänge mit Fusion (Vorgabe 10) vergleichen; eine gespeicherte Analyse behält beim Laden ihre Werte; beim Herauszoomen werden die Zähne klein (keine Mindestlänge, F8).
- [ ] Isokurven am Querschnitt (P3-22)
  - Worauf achten: Isokurven (mit Kamm) und Krümmungskamm an einem Körper, dann Querschnitt durch den Körper: Linien, Hüllen und Zähne auf der weggeschnittenen Seite fehlen, die Linien enden an der Schnittfläche; Ebene verschieben und Querschnitt ausblenden zeigt sofort den neuen Stand; Skizzen bleiben ganz. Mit Fusion vergleichen (F9).
- [ ] Warnzeichen bei ausgeblendeter Analyse mit verlorenem Ziel (P3-23)
  - Worauf achten: Isokurven- und Kamm-Analyse ausblenden, dann die Zielfläche oder -kante verlieren (Körper löschen oder Marker zurücksetzen): die Zeile zeigt das Warnzeichen und „Ziel nicht gefunden“; Ziel zurück: Warnzeichen weg.
- [ ] Strichkosten-Messung bei 1000 Flächen und 1000 Kanten (P3-24)
  - Worauf achten: Gemessen sind 0,66 ms je Bild (Release, 1920×1080); im Handtest nur prüfen, ob eine Ansicht mit 1000 Flächen mit Isokurven und 1000 Kanten mit Kamm flüssig bleibt, beim Drehen und Zoomen.
- [ ] OOM-Knopf „Erneut versuchen“ bei der Zugänglichkeit (Task 11)
  - Worauf achten: Nur Sichtprüfung, denn zu wenig Grafikspeicher lässt sich kaum erzwingen: Im Fenster der Zugänglichkeit und im Kontextmenü der Zeile steht „Erneut versuchen“, sobald die Zeile den Hinweis „zu wenig Grafikspeicher“ zeigt. Nach dem zweiten Fehlschlag zeichnet das Programm nicht mehr alle 5 Sekunden neu.
- [ ] Gerade Isokurven nach Ausdünnung und am Querschnitt (Task 14)
  - Worauf achten: Isokurven auf Ebenen, Zylinder und Prismen bleiben gerade und liegen genau auf der Fläche (Zoom nah an eine Linie); ein Querschnitt durch den Körper: die Linien enden genau an der Schnittfläche, ohne Stufen und ohne Lücke.
- [ ] Rgba32Float-Rückfall-Textur auf echtem GL (Task 5)
  - Worauf achten: Auf einem Rechner oder in einer Umgebung mit OpenGL statt Vulkan oder DirectX (zum Beispiel Linux mit Mesa-GL): Zebra und Krümmungskarte zeigen an den Ecken die Normale aus der echten Fläche, auch am Pol; das Fenster nennt den Rückfall; ein sehr großes Netz zeigt den Hinweis zu groß statt eines Fehlers.
- [ ] Zeilen-Rect der Menüsymbole (Task 9)
  - Worauf achten: Die Symbole der sieben Analysen im Menü sitzen mittig in ihrer Zeile, sind gleich groß wie die anderen Menüsymbole und werden bei Mausberührung der Zeile nicht abgeschnitten.
- [ ] Strichkosten 4 ms auf dem Rechner des Entwicklers (Task 14)
  - Worauf achten: Ziel der Spec: Linien je Bild unter 4 ms. Gerade Ziele liegen bei 0,66 ms; gekrümmte Kämme (Wellenrand aus 500 Bögen, Kamm auf 1000 Bogenkanten, Isokurven auf 502 Flächen) brauchten 31 ms. Auf deinem Rechner mit so einem Modell Drehen und Zoomen prüfen; ruckelt es, ist der Folgepunkt nötig: Eckpunkte je Ansicht zwischenspeichern oder auf der GPU erzeugen.

## Verschoben

- offene-punkte.md:4220: Analysen nicht in der Plugin-Schnittstelle 1.0 (verschoben nach Plug-in-Schnittstelle (nach 1.1))
- offene-punkte.md:4238: Krümmungsanalysen nicht in der Plugin-Schnittstelle 1.0 (verschoben nach Plug-in-Schnittstelle (nach 1.1))
- offene-punkte.md:4257: Keine Färbung in Zeichnung, Export, Vorschaubild (Entscheidung, kein offener Punkt (Exporte: verschoben nach Zeichnungen Stufe 2))
- offene-punkte.md:4280: Entformung nicht in der Plugin-Schnittstelle 1.0 (verschoben nach Plug-in-Schnittstelle (nach 1.1))
- offene-punkte.md:4282: Eigene Farben und Verläufe der Entformung (verschoben nach TP 29 (Entformungsfarben))
- offene-punkte.md:4295: Vorgaben, Farben, Zahnrichtung sind eigene Festlegungen (Farben: verschoben nach TP 29; der übrige Teil erledigt in Task 12 oder bleibt eigene Festlegung)
- offene-punkte.md:4298: Isokurven nicht in der Plugin-Schnittstelle 1.0 (verschoben nach Plug-in-Schnittstelle (nach 1.1))
- Z-10h-1: Spindeltorus an der Achse ohne V-Isolinien (verschoben (Folgearbeit, Z-10h-1))
- Plug-in-Schnittstelle (nach 1.1): offene-punkte.md:4220, offene-punkte.md:4238, offene-punkte.md:4280, offene-punkte.md:4298 (Analysen gehören nicht zur Schnittstelle 1.0).
