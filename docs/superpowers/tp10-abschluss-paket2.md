# TP 10 Abschluss, Paket 2: Bestandsliste (Querschnitt 10c, Kollision 10d)

Diese Tabelle führt jeden Eintrag aus `offene-punkte.md` (10c ab Z. 4164, 10d ab Z. 4208) und die Nicht-Ziele der Teilprojekt-Specs. Jede Zeile trägt in „Paket-Punkt“ eine Kennung (`P2-n`, `Z-10c-n`) oder einen Strich: Der Strich steht bei Entscheidungen, die kein offener Punkt sind, und bei Punkten, die in ein anderes Teilprojekt wandern. Grundlage ist die Spec `specs/2026-12-10-tp10-abschluss-design.md`, Paket 2.

**Spalten:** Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status.

**Kennungen:** `P2-1` bis `P2-16` sind die Nummern der Spec, Paket 2. `Z-10c-n` sind Zusatzpunkte: Annahmen „zum Prüfen“ und eine Grenze aus `offene-punkte.md`, die nach der Lücken-Regel zu diesem Paket gehören.

**Status-Werte:**
- `offen`
- `erledigt` (mit Zusatz in Klammern)
- `verschoben nach …`
- `bleibt eigene Festlegung`
- `Entscheidung, kein offener Punkt`

**Fertig heißt:** Das Paket ist fertig, wenn in der Tabelle kein Status `offen` mehr steht.

**Lücken-Regel:** Ein echter offener Punkt, der hier fehlt, gehört automatisch zu diesem Paket, wenn er in 10c oder 10d liegt. Er bekommt eine neue Zeile und wird nach demselben Maßstab erledigt.

## Bestand

| Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status |
|---|---|---|---|
| offene-punkte.md:4164 | Torus-Prüfkörper ist gedrehtes Profil statt Bohrung mit Rundung | P2-12 | erledigt (Task 4) |
| offene-punkte.md:4165 | Fenster zeigt nur den Griff des aktiven Feldes, Fusion beide | P2-3 | erledigt (Task 7), Fusion-Vergleich offen (F1) |
| offene-punkte.md:4166 | Test „ohne Auftrag beim Ziehen“ startet bei Wert 1 | – | Entscheidung, kein offener Punkt (Testnotiz) |
| offene-punkte.md:4169 | Drehpunkt ist die Flächenmitte statt Kernel-Ursprung | – | Entscheidung, kein offener Punkt (Handtest-Korrektur Dennis) |
| offene-punkte.md:4170 | Eigenschaftenfeld zeigt beim Querschnitt dessen eigene Werte | – | Entscheidung, kein offener Punkt (Handtest-Korrektur) |
| offene-punkte.md:4171 | Drehachse des Winkels: Welt-X, sonst Welt-Y, Rechte-Hand-Regel | Z-10c-1 | bleibt eigene Festlegung |
| offene-punkte.md:4172 | Höchstens ein Querschnitt gleichzeitig sichtbar | Z-10c-2 | bleibt eigene Festlegung |
| offene-punkte.md:4173 | Querschnitt nicht in der Zeitleiste, Ebene am Marker berechnet | Z-10c-3 | bleibt eigene Festlegung |
| offene-punkte.md:4174 | Ebene auf Fläche bei Abstand 0 zeigt nur Luft | Z-10c-4 | bleibt eigene Festlegung |
| offene-punkte.md:4175 | Ausblend-Seite für Körper, Kanten, Netzkörper; Skizzen nicht geschnitten | Z-10c-5 | bleibt eigene Festlegung |
| offene-punkte.md:4176 | Schraffur unter 45° | Z-10c-6 | bleibt eigene Festlegung |
| offene-punkte.md:4176 | Schraffurabstand regelt das Ruling (Pixelabstand) | – | verschoben nach TP 29 |
| offene-punkte.md:4177 | Querschnitt wirkt überall, auch auf Vorschau-Körper | Z-10c-7 | bleibt eigene Festlegung |
| offene-punkte.md:4178 | Netzkörper werden ausgeblendet, aber nicht gefüllt | P2-5 | erledigt (Task 8), Fusion-Vergleich offen (F2) |
| offene-punkte.md:4179 | Freiform-Kernelfehler liefert keine Kontur, nur Hinweis | P2-2 | erledigt (Task 3 Kern, Task 5 App: Teilkontur, Hinweis mit Zahl der fehlenden Flächen) |
| offene-punkte.md:4181 | Plan-Entscheidung: nur der Griff des aktiven Feldes | P2-3 | erledigt (Task 7), Fusion-Vergleich offen (F1) |
| offene-punkte.md:4182 | `CenterOfMassAnalysis` durch `Analysis` ersetzt | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4183 | Torus-Lücke: Verweis auf die Torus-Einträge | P2-1, P2-12 | erledigt (Task 3, 4, 5) |
| offene-punkte.md:4185 | Dateischlüssel `proj-feat-section-analyses` | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4186 | Beim Laden bleibt nur der erste sichtbare Querschnitt sichtbar | P2-6 | erledigt (Task 9) |
| offene-punkte.md:4187 | Messwerte im Fenster „Messen“, Spec nennt noch Statuszeile | P2-7 | erledigt (Task 12) |
| offene-punkte.md:4188 | Schnittkante gewinnt gegen Modellkante nur bei gleichem Bildabstand | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:4189 | Schnittkanten haben keine Fangpunkte | P2-4 | erledigt (Task 6) |
| offene-punkte.md:4190 | Fangen von 3D-Skizzen an Körperecken ignoriert Schnitt und Slice | Z-10c-8 | erledigt (Task 6) |
| offene-punkte.md:4191 | Ordner-Auge blendet genau einen Querschnitt ein; Doku-Vermerk fehlt | P2-11 | erledigt (Task 12: Regel ist Entscheidung, Doku-Teil ergänzt) |
| offene-punkte.md:4192 | Schraffurabstand in physischen Pixeln ohne Anzeige-Skalierung | – | verschoben nach TP 29 |
| offene-punkte.md:4193 | Nahebene der Kamera kann Füllung wegschneiden | – | verschoben nach TP 29 (Nahebene, Darstellung) |
| offene-punkte.md:4194 | Tiefenpuffer 24 Bit plus Stencil, auf flackernde Kanten achten | – | verschoben nach TP 29 |
| offene-punkte.md:4195 | Netzkörper nicht gefüllt (Wiederholung von Z. 4178) | P2-5 | erledigt (Task 8), Fusion-Vergleich offen (F2) |
| offene-punkte.md:4196 | Ebene-Torus-Schnitt nicht unterstützt, nur Hinweis | P2-1 | erledigt (Task 3 Kern, Task 5 App) |
| offene-punkte.md:4198 | Konturrechnung nicht abbrechbar, je Körper ein Thread | P2-8 | erledigt (Task 3 Kern, Task 5: ein Auftrag, gemeinsamer Pool, abbrechbar) |
| offene-punkte.md:4199 | Stencil-Füllung ohne Test auf der Grafikkarte | P2-9 | erledigt (Task 8) |
| offene-punkte.md:4200 | Messen zerlegt das Netz in jedem Bild neu | P2-10 | erledigt (Task 5: Linienzüge und Ringe im Cache) |
| offene-punkte.md:4201 | Auge-Regel am Ordner „Analyse“ geändert, nicht dokumentiert | P2-11 | erledigt (Task 12) |
| offene-punkte.md:4202 | Handtest Querschnitt steht aus | Handtest Paket 2 | offen |
| offene-punkte.md:4208 | Knopf „Zurück“ im Ergebnisfenster weicht von Fusion ab | P2-13 | bleibt eigene Festlegung (F3 nicht belegt, Task 11) |
| offene-punkte.md:4209 | Zeile „nicht berechenbar“ statt Volumen | P2-13 | erledigt (Task 11: Ersatzvolumen über Differenz oder Vereinigung) |
| offene-punkte.md:4210 | Halbdurchsichtige Darstellung der Überschneidungen, eigene Farbwahl | – | verschoben nach TP 29 (Interferenz-Farben) |
| offene-punkte.md:4211 | Berührungen an Torus- und Freiformflächen nicht erkannt | P2-14 | erledigt (Task 10) |
| offene-punkte.md:4212 | Netzkörper und ausgeblendete Körper werden nicht geprüft | P2-15 | erledigt (Task 11: beide werden mitgeprüft; F4, F5 nicht belegt) |
| offene-punkte.md:4213 | `MIN_OVERLAP_VOLUME` fest 1e-6 mm³, wächst nicht mit Größe | P2-16 | erledigt (Task 11: `overlap_threshold`) |
| offene-punkte.md:4214 | `model.interference` nutzt noch einfaches `boolean` | – | verschoben nach Plug-in-Schnittstelle (nach 1.1) |
| querschnittanalyse-design.md:28 | Mehrere Schnittebenen zu einem Schnitt (Viertelschnitt) ist Nicht-Ziel | – | Entscheidung, kein offener Punkt |
| querschnittanalyse-design.md:29 | Schnittfarbe „aus Komponente“ erst mit Komponenten | – | verschoben nach TP 17 (Schnittfarbe „aus Komponente“) |
| querschnittanalyse-design.md:31 | Kein Wahlmuster für die Schraffur, auch Fusion nicht | – | Entscheidung, kein offener Punkt |
| querschnittanalyse-design.md:32 | Schnitt nicht in Zeichnungen, Exporten oder Rendern | – | verschoben nach Zeichnungen Stufe 2 |
| querschnittanalyse-design.md:33 | Flächenanalysen (Zebra usw.) gehören zu 10e ff. | – | Entscheidung, kein offener Punkt (10e ff. gebaut) |
| querschnittanalyse-design.md:144 | Spec nennt Messwerte in der Statuszeile, gilt nicht mehr | P2-7 | erledigt (Task 12) |
| querschnittanalyse-design.md:178 | Netzkörper nur ausgeblendet, nicht gefüllt (Annahme) | P2-5 | erledigt (Task 8), Fusion-Vergleich offen (F2) |
| kollision-design.md:20 | Keine Körper aus Überschneidung, kein „Volumen entfernen“ | – | Entscheidung, kein offener Punkt (Dennis 2026-12-06) |
| kollision-design.md:21 | Nichts wird gespeichert, kein Eintrag, kein neues Format | – | Entscheidung, kein offener Punkt |
| kollision-design.md:22 | Kein Rückgängig-Schritt, da das Dokument unverändert bleibt | – | Entscheidung, kein offener Punkt |
| kollision-design.md:23 | Keine Komponenten, gewählt werden Körper | – | verschoben nach TP 17 (Komponentenwahl) |
| kollision-design.md:24 | Kein Messen auf den Überschneidungskörpern | – | Entscheidung, kein offener Punkt (Spec Z. 19) |
| kollision-design.md:116 | „Zurück“ im Ergebnisfenster: Fusion hat keinen Weg zurück | P2-13 | bleibt eigene Festlegung (F3 nicht belegt, Task 11) |
| kollision-design.md:117 | „Nicht berechenbar“ als Zeile kennt Fusion nicht | P2-13 | erledigt (Task 11: Ersatzvolumen) |
| kollision-design.md:118 | Durchscheinende Darstellung ist eigene Lösung | – | verschoben nach TP 29 |

## In Fusion nachsehen

Was die öffentliche Fusion-Hilfe nicht belegt, vergleicht Dennis im Handtest in Fusion. Bis dahin gilt die eigene Festlegung oder der Spec-Standard. Alle zwölf Fragen sind „nicht belegt“.

| ID | Was in Fusion zu klären ist |
|---|---|
| F1 | Zeigt die Querschnittanalyse Abstandspfeil und Drehgriff gleichzeitig? (Task 7 baut beide Griffe.) |
| F2 | Werden Netzkörper in der Querschnittanalyse mit einer Schnittfläche gefüllt? |
| F3 | Hat das Ergebnisfenster von „Interferenz“ einen Weg zurück zur Auswahl? |
| F4 | Prüft „Interferenz“ Netzkörper? |
| F5 | Prüft „Interferenz“ ausgeblendete Körper? |
| F6 | Um welche Achse dreht der Winkel der Querschnittanalyse? (Z-10c-1) |
| F7 | Können mehrere Querschnittanalysen gleichzeitig sichtbar sein? (Z-10c-2) |
| F8 | Steht eine Querschnittanalyse in der Zeitleiste? (Z-10c-3) |
| F9 | Was zeigt die Analyse, wenn die Ebene genau auf einer Modellfläche liegt? (Z-10c-4) |
| F10 | Welche Objekte schneidet die Querschnittanalyse (Körper, Netzkörper, Skizzen, Konstruktionsgeometrie)? (Z-10c-5) |
| F11 | Unter welchem Winkel steht die Schraffur? (Z-10c-6) |
| F12 | Wirkt eine sichtbare Querschnittanalyse auch in anderen Befehlen (Auswahl, Vorschau)? (Z-10c-7) |


## Handtest Paket 2

Auflösung 1920×1080, erst nach Dennis' Go.

- [ ] Quader mit Bohrung
  - Worauf achten: Der Ring um die Bohrung ist gefüllt, das Loch bleibt frei.
- [ ] Rohr
  - Worauf achten: Die Wandstärke lässt sich über zwei Kreiskanten des Schnitts messen und zeigt den richtigen Wert.
- [ ] Mehrere Körper
  - Worauf achten: Hinweise erscheinen nur bei Bedarf, die Rechnung nutzt wenige Kerne, und beim Ziehen von Abstand oder Winkel ruckelt es nicht.
- [ ] Umkehren
  - Worauf achten: Die andere Seite wird weggeschnitten, wie in der Spec 10c beschrieben.
- [ ] Farbe
  - Worauf achten: Füllung und Kontur nehmen die gewählte Schnittfarbe an, wie in der Spec 10c beschrieben.
- [ ] Schraffur
  - Worauf achten: Die Schraffur steht unter 45° und lässt sich ein- und ausschalten, wie in der Spec 10c beschrieben.
- [ ] Wandstärke messen
  - Worauf achten: Mit gedrückter Strg-Taste rasten Zeiger und Messung an den Fangpunkten der Schnittkanten ein, auch in der Mitte des Kreises.
- [ ] Speichern und Laden
  - Worauf achten: Zwei sichtbare Querschnitte bleiben nach dem Laden sichtbar, und es schneidet der erste.
- [ ] Ungültige Bezugsfläche
  - Worauf achten: Das Fenster zeigt einen Hinweis, und der Knopf OK ist gesperrt.
- [ ] Torus-Schnitt
  - Worauf achten: Eine verrundete Bohrung, schräg geschnitten, ergibt eine geschlossene Kontur ohne Hinweis auf fehlende Flächen.
- [ ] Kollision an Torus und Freiform
  - Worauf achten: Ein Ring in einer Nut meldet eine Berührung, ebenso Freiform-Gegenstücke.
- [ ] Netzkörper im Querschnitt
  - Worauf achten: Ein geschlossener Netzkörper ist im Schnitt gefüllt, ein offener nicht.
- [ ] Griffe im Querschnitt-Fenster
  - Worauf achten: Abstandspfeil und Drehbogen sind beide sichtbar, nur der nähere ist heiß, und der Zug wirkt nur auf das gezogene Feld.
- [ ] Liste „In Fusion nachsehen“
  - Worauf achten: Alle Einträge F1 bis F12 in Fusion nachsehen und die Antwort dazu schreiben; wo Fusion abweicht, ändert sich die Festlegung.

## Verschoben

| Punkt | Ziel |
|---|---|
| Schraffurabstand in Pixeln, Nahebene, Tiefenpuffer (offene-punkte.md:4176, 4192–4194) | TP 29 |
| Farben und Darstellung der Überschneidungen (offene-punkte.md:4210, kollision-design.md:118) | TP 29 |
| Schnittfarbe „aus Komponente“, Komponentenwahl bei Kollision (querschnittanalyse-design.md:29, kollision-design.md:23) | TP 17 |
| Schnitt in Zeichnungen, Exporten und Rendern (querschnittanalyse-design.md:32) | Zeichnungen Stufe 2 |
| `model.interference` mit `boolean_cancellable` (offene-punkte.md:4214) | Plug-in-Schnittstelle (nach 1.1) |
