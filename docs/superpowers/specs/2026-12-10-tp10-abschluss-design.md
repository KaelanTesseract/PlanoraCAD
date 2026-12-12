# TP 10 Abschluss – Entwurf

Stand: Entwurf zur Freigabe (2026-12-10), von master 89d4e908.

## Absicht

TP 10 „Prüfen und Messen“ (10a–10h) ist gemergt. In `docs/superpowers/offene-punkte.md` und den Specs der Teilprojekte stehen 141 offene Punkte. Dennis will, dass alle offenen Punkte aus TP 10 behoben werden, bevor es weitergeht. Ziel: jede Funktion aus „Prüfen“ verhält sich so genau wie möglich wie in Fusion, ist vollständig, schnell genug und sauber getestet.

## Umfang (entschieden von Dennis, 2026-12-10)

- **Drin:** alle offenen Punkte außer den unten genannten, rund 115.
- **Nicht drin, bewusst weggelassene Nicht-Ziele der Teilprojekt-Specs:**
  - mechanische Kennwerte und Simulation (10b);
  - Materialien aus Dateien laden (10b);
  - Feld „Gewicht“ im Schriftfeld (10b);
  - Viertelschnitt aus mehreren Ebenen (10c);
  - Körper aus Überschneidung erzeugen und Volumen entfernen (10d, Entscheidung Dennis 2026-12-06);
  - Messen auf Überschneidungskörpern (10d);
  - Teilungslinie und Entformen-Feature (10g).
- **Nur Verweis, gehört zu anderem TP:** Der Punkt wird in `offene-punkte.md` beim Ziel-TP eingetragen und im TP-10-Abschnitt als „verschoben nach …“ markiert.
  - **TP 17 Komponenten:** Stückliste nach Komponenten getrennt, Komponentenwahl in Messen, Standardmaterial an der Stammkomponente, Material an Komponenten mit Vererbung, Schnittfarbe „aus Komponente“, Komponentenfarben (Umschalt+N).
  - **TP 29 Optik:**
    - hellere Auswahl 2 nur im Umriss;
    - Umrisse für Punkte, Ebenen und Körper;
    - Schraffurabstand und Tiefenpuffer im Querschnitt;
    - Interferenz-Farben;
    - Entformungsfarben;
    - Isokurven-Farben.
  - **Plug-in-Schnittstelle (nächste Version nach 1.1):**
    - Zebra, Krümmung, Entformung/Zugänglichkeit und Isokurven für Plug-ins;
    - `model.interference` auf den Interferenz-Kern umstellen.
  - **Zeichnungen Stufe 2 / Export:**
    - Messen im Arbeitsbereich Zeichnung;
    - Schwerpunktwerte in der Zeichnungsansicht;
    - Schnitt in Zeichnungen und Exporten;
    - Zebra in Exporten.

## Ansätze

- **Nach Bereich, drei Pakete nacheinander – gewählt (Dennis, 2026-12-10).** Jedes Paket hat einen eigenen Zweig und Worktree, einen eigenen Plan, Tests unter Windows und WSL, einen Handtest und einen Merge (nur auf „bitte mergen“). Ein Bereich fasst fast immer dieselben Dateien an. Dadurch bleiben Reviews und Handtest abgegrenzt, und die Pakete stören sich nicht.
- Nach Art (Fusion-Abweichungen / Tempo / Aufräumen): verworfen. Jedes Paket ginge quer durch alle acht Bereiche, der Handtest wäre breit, und es gäbe Konflikte zwischen den Paketen.
- Ein einziger Plan für alles: verworfen, zu groß für einen Review- und Merge-Schritt.

Reihenfolge: **Paket 1 → Paket 2 → Paket 3.** Ein Paket startet erst, wenn das vorige gemergt ist.

## Bestandsliste je Paket (eigene Festlegung)

Der erste Task jedes Pakets legt eine Tabelle an: `docs/superpowers/tp10-abschluss-<paket>.md`.
- **Inhalt:** jeder Eintrag aus `offene-punkte.md` der zugehörigen Abschnitte, also 10a ab Z. 3614, 10b ab 3706, 10c–10h ab 4162. Dazu die Nicht-Ziele der Teilprojekt-Specs.
- **Spalten:** Quelle (Datei:Zeile), Kurztext, Paket-Punkt aus dieser Spec, Status.
- **Mögliche Status:**
  - offen;
  - erledigt;
  - verschoben nach …;
  - bleibt eigene Festlegung;
  - Entscheidung, kein offener Punkt.
- **Festgehaltene Entscheidungen:** Einträge wie Farbregeln, Formeln oder Formatnotizen sind keine offenen Punkte. Sie bekommen den letzten Status.
- **Lücken in der Spec:** Ein echter offener Punkt, der hier nicht steht, gehört automatisch zum Paket seines Bereichs. Er wird nach demselben Maßstab erledigt.
- **Fertig heißt:** Das Paket ist fertig, wenn die Tabelle keinen Status „offen“ mehr hat.

Diese Einträge hat die Prüfung schon gefunden. Sie gehören ausdrücklich dazu:
- **10a:**
  - Messen schließt sich bei einem anderen Befehl;
  - Winkelbereiche und ΔXYZ-Regeln (Handtest);
  - entartete Richtungen 0°/90° ohne Hinweis oder mit NaN; sie bekommen einen Hinweis statt NaN;
  - Schilder, die nach dem Klemmen überlappen;
  - Mindestabstand gekreuzter Zylinder; er wird genau gerechnet statt genähert;
  - Testlücken: Klemmtest-Mutationsprobe, Warm-Test-Speicher, Strg/Umschalt im Fenster.
- **10b:**
  - Das Material färbt den Körper wie in Fusion. Das wird geprüft; ist es durch das Erscheinungsbild schon erledigt, wird es nur markiert.
  - Rechtsklick „Physisches Material …“ zusätzlich zu Fusion: Regel unten.
  - Beim Ziehen wird der ganze Körper gefärbt statt nur der Umriss.
  - Die Einheiten cm und m sind erreichbar.
- **10f:**
  - Ein spitzer Kegel meldet nicht 0 mm, sondern „scharf“ wie eine Kante.
  - Radien stehen in der Dokumenteinheit; ob das wie Fusion ist, klärt die Regel unten.
- **10g:** Die Vorzeichenregeln der Richtung werden in der Doku belegt.

## Regel für „wie Fusion, aber unbestätigt“

Viele Punkte lauten „eigene Festlegung, nicht von Fusion bestätigt“. Für jeden solchen Punkt gilt:

1. Der Umsetzer prüft die Autodesk-Hilfe und die Fusion-API-Doku. Er darf und soll dafür im Web lesen. Nur lesen, kein Autodesk-Material ins Repo.
2. Ist das Verhalten dort belegt, wird es so gebaut.
3. Ist es nicht belegt, bleibt die heutige Festlegung. Der Punkt kommt dann auf die Liste „In Fusion nachsehen“ im Handtest-Abschnitt des Pakets. Dennis kann ihn dort in Fusion vergleichen.

Gilt der Punkt danach als „bestätigt“ oder „bleibt eigene Festlegung“, ist er abgeschlossen.

## Paket 1: Messen und Material (10a, 10b)

### Fusion-Verhalten
1. **Strg-Fang:** Heute wählt Strg den Fangpunkt nach Bildschirmabstand; §12.2 der Spec 10a (3D-Trefferpunkt) ist gestrichen. Der Punkt wird nur nach der Regel oben geklärt. Ist der 3D-Trefferpunkt in Fusion belegt, kommt §12.2 zurück, sonst bleibt es so.
2. **„Auswahl neu“:** bekommt ein eigenes Neustart-Symbol statt des Wiederholen-Symbols. Das Symbol muss eine eigene Zeichnung sein, kein Fusion-Symbol.
3. **Körper ganz in einem anderen:** nach der Fusion-Regel; Ergebnis entweder 0 oder Abstand Oberfläche–Oberfläche.
4. **Fläche- und Kantennummern:** Gilt nur für die **laufende** Messung, also das offene Fenster „Messen“. Gespeicherte Bezüge, wie die Bezugsfläche des Querschnitts oder die Ziele von Analysen, ändern sich nicht. Es gibt kein neues Dateiformat. (Eigene Festlegung.)
   - **Ziel:** Nach einer Neuberechnung findet die Messung ihr Element wieder.
     - Bei Flächen zuerst über `FaceTag.role`.
     - Ohne Rolle (Kanten, STEP-Körper) über die Geometrie: gleiche Art und nächster Schwerpunkt innerhalb einer Toleranz relativ zur Körpergröße.
   - **Verlust:** Gibt es keinen eindeutigen Treffer, wird die Auswahl leer, und es kommt ein Hinweis.
5. **NURBS-Kreise und -Zylinder aus STEP:** werden als Kreis oder Zylinder erkannt, wenn sie es innerhalb der Kerntoleranz sind. Dann zeigen sie Radius und Durchmesser.
6. **Netzkörper in den Eigenschaften:** Fusion zeigt für Netzkörper keine physikalischen Eigenschaften, sondern nur Netzangaben. Ist das belegt, wird es so gebaut; sonst bleibt „≈“.
7. **Genauigkeit der Eigenschaften:** Vorgabe wie Fusion „Niedrig“, aber nur für neue Einstellungen. Eine schon vorhandene `config.json` ohne eigenen Eintrag bekommt beim ersten Laden ausdrücklich „Hoch“ geschrieben. So ändert sich für bisherige Nutzer nichts still.
8. **Startliste und Dichten:** werden gegen die Fusion-Materialbibliothek geprüft (Namen der Materialklassen, Dichte in g/cm³). Abweichende Werte werden korrigiert.
9. **Stückliste:** Fusion trennt nach Komponenten. Der Punkt wird darum nach TP 17 verschoben, nicht hier gebaut.
10. **Entf bei Mehrfachauswahl:** löscht alle gewählten Körper, mit einem Rückgängig-Schritt.
11. **STEP-Schale mit verkehrter Orientierung:** wird beim Lesen gedreht und gilt dann als geschlossener Körper.
12. **Eigenschaftenfeld:** 3 Nachkommastellen, wie Fusion.
13. **Ausgeblendete Analyse:** ist beim Messen nicht als Punkt wählbar.
14. **Neues Symbol für „Schwerpunkt“:** eigene Zeichnung.
15. **Material im Dokument erneuern:** Rechtsklick auf das Material im Dokument → „Aus Bibliothek aktualisieren“ ersetzt die Kopie im Dokument durch den Bibliothekswert. Mit einem Rückgängig-Schritt.

### Tempo
16. **Erste Messung großer Körper:** kalt unter 150 ms, warm unter 50 ms. Gemessen wird an der Probe des 10a-Tempotests (490 Flächen, siehe Punkt 38).
17. **Flächeninhalt knotenreicher Freiformflächen:** unter 20 ms.
18. **Ziehen einer Auswahl:** Die Werte verschwinden nicht kurz. Ein unveränderter Punkt startet keine neue Rechnung; verglichen wird mit Toleranz statt exakt.
19. **Netzkopie und Elemente:** werden nicht mehr bei jeder Änderung im UI-Thread neu gebaut, sondern nur für die betroffenen Körper und im Hintergrund. In einer offenen Skizze startet eine Skizzenänderung nur Messungen, die die Skizze betreffen.
20. **`solid_mesh`:** vernetzt nur die betroffene Fläche. `refine` rechnet ein schon bekanntes Lot nicht neu.
21. **MassCache:** verwirft nur Ergebnisse der geänderten Körper.
22. **Kleinere Tempo-Punkte:**
    - `title_material_auto` wird zwischengespeichert;
    - dünne Freiformkörper sollen nicht mehr doppelt so lange brauchen; das Ziel ist höchstens 1,3-mal ein gleich großer dicker Körper.

### Richtigkeit und Aufräumen
23. **Rundung bei genau .5:** Es gilt die Regel oben. Ist das kaufmännische Runden (12,5 → 13) in Fusion belegt, wird `fmt_num` im ganzen Programm umgestellt, und die Testerwartungen werden angepasst. Sonst bleibt der Punkt auf der Handtest-Liste.
24. **Beschriftungen und Fehlertexte:** wechseln sofort mit der Sprache, auch in Messen, Eigenschaften und Rechen-Threads. Dafür wird ein Textschlüssel gespeichert und erst beim Zeichnen übersetzt.
25. **Nach Wechsel von Auswahl 2:** verschwindet die alte Paar-Linie sofort, und Kopieren liefert nie einen veralteten Wert.
26. **Cache über 1e4 mm:** Der Schlüssel arbeitet relativ zur Größe.
27. **Berührung:** wird ohne globales Flag erkannt. Eine streifende Berührung ergibt genau 0.
28. **Randkurven und Hüllquader:**
    - Randkurven eines Profils werden nicht mehr als eben angenommen.
    - Der Hüllquader ungenauer Flächen ist eine sichere Schranke.
29. **Integration:**
    - Stammfunktionen gelten mit Betrag (Kegel über die Spitze, Spindeltorus).
    - `rule(n)` meldet einen ungültigen Grad, statt still auf 16 zu gehen.
    - Gauß-Legendre gibt es nur noch einmal im Repo.
    - `loop_length` summiert in fester Reihenfolge.
30. **Fußpunkt:**
    - innere Minima bei Torus und Innenzylinder;
    - Kegel jenseits der Spitze;
    - Abtastung nach Größe statt fest 256.
31. **Freiform-Pole bei schrägem Rand:** Zuwächse werden nicht übersprungen.
32. **Halbkanten:**
    - werden entdoppelt;
    - die erste Kurve einer Schleife darf umgedreht werden;
    - Lücken unter `seam_tol` werden verbunden.
33. **MeasureProfiles:**
    - Einträge gelöschter Features werden entfernt;
    - ein Profil ohne Tiefe gibt einen klaren Hinweis;
    - Hover ohne Element zeigt nichts.
34. **Doppelter Code:** wird zusammengelegt (Sehnenformel, `to2`, Hüllquader-Faltung, Einheitenlisten, `value_text`).
35. **Kleine Material-Punkte:**
    - Laufende Aufträge eines abgewählten Körpers werden abgebrochen.
    - Die Strg-Liste bleibt bei einer Direktzuweisung erhalten.
    - `add_center_of_mass` an der Grenze `MAX_ANALYSES` gibt eine Meldung.
    - Doppelte Namen in `config.json` werden beim Laden aufgelöst (zweiter Name mit Zusatz) und gemeldet.
    - Ein Schreibfehler beim Schließen wird angezeigt.
    - Der Schwerpunkt bekommt eine eigene Fehlerschranke.
    - `parse_density` nimmt Exponenten an (z. B. `7.85e3`).
36. **Ältere PDFs und Zeichnungen mit „Stahl“:** Neu erzeugte Stücklisten und Schriftfelder nutzen das zugewiesene Material. Schon gespeicherte PDFs werden nicht verändert. Das ist die Klärung des Punkts, kein Code.
37. **Wackeltest `addins_window`:** Die Zeitabhängigkeit wird entfernt. Ebenso Plug-in-Tests, die unter Last manchmal fehlschlagen.

### Tests
38. **Testlücken 10a:**
    - Zoll;
    - Klammerwerte;
    - negative Winkel;
    - Bogen ohne Vollkreis;
    - Kreis mit Loch;
    - Kegelrichtung;
    - Körperfilter;
    - Tooltip;
    - Abbruch;
    - Skizze beenden;
    - nicht ebene Skizze;
    - Tempotest mit 490 Flächen.
39. **Testlücken 10b:**
    - Symbol wandert nach Geometrieänderung;
    - Messen nach Löschen;
    - Kante unter dem Symbol;
    - Stückliste nach Zuweisung und Sprachwechsel;
    - Mehrfachauswahl.
40. **Große STEP-Probe:** Der Umsetzer erzeugt sie selbst mit dem vorhandenen Proben-Generator von `planora-step`. Sie hat rund 500 Freiformflächen, ist eigene Arbeit, steht unter der Projektlizenz und enthält kein fremdes Material. Der Test misst das 1-s-Ziel der Eigenschaften.

### Handtest Paket 1
Der Handtest gegen Fusion aus 10a (8 Punkte) und alles Sichtbare aus diesem Paket, dazu die Liste „In Fusion nachsehen“.

## Paket 2: Querschnitt und Kollision (10c, 10d)

1. **Schnitt einer Ebene mit einem Torus:** genaue Kontur statt Hinweis. Die Schnittkurve wird im Kern berechnet, Toleranz wie bei Freiform-Schnitten. Der Umsetzer wählt das Verfahren: analytisch, wo es geht (Ebene durch die Achse oder senkrecht dazu ergibt Kreise), sonst mit dem vorhandenen Freiform-Schnittweg.
2. **Freiform-Kernelfehler:** Ein Teilfehler liefert die Kontur der übrigen Flächen und einen Hinweis auf die fehlende Fläche. Nicht mehr nur einen Hinweis.
3. **Beide Griffe im Fenster:** wie Fusion.
4. **Schnittkanten:** haben Fangpunkte (Endpunkte, Mittelpunkte, Kreismittelpunkte) für Messen.
5. **Netzkörper:** werden im Schnitt gefüllt. Ist das in Fusion anders belegt, gilt Fusion.
6. **Beim Laden:** Alle Querschnitte behalten ihre gespeicherte Sichtbarkeit.
7. **Spec 10c:** Die Angabe zur Statuszeile wird korrigiert (Doku).
8. **Konturrechnung:** abbrechbar und über einen Pool begrenzt statt ein Thread je Körper.
9. **Stencil-Füllung:** bekommt einen Test auf der Grafikkarte, wie bei 10e–10h.
10. **Messen:** zerlegt das Netz nicht in jedem Bild neu (`measure_target.rs`). Das betrifft auch 10a.
11. **Auge am Ordner „Analyse“:** Das alte Verhalten wird in der Doku als geändert vermerkt. Es gibt keinen Code-Rückbau.
12. **Torus-Test:** wird wie im Plan mit einer Bohrung gebaut.
13. **Kollision:**
    - Der Knopf „Zurück“ im Ergebnisfenster ist wie in Fusion vorhanden, oder er entfällt, wenn Fusion ihn nicht hat. Das wird nach der Regel oben geklärt.
    - Statt „nicht berechenbar“ wird ein Volumen angezeigt, wo der Kern es kann. Wo nicht, bleibt die Zeile mit dem Grund im Tooltip.
14. **Berührungen an Torus- und Freiformflächen:** werden erkannt (Volumen ≈ 0 mit Kontaktfläche), nicht nur als Hinweis gemeldet.
15. **Netzkörper und ausgeblendete Körper:** wie in Fusion. Fusion prüft nach der Hilfe nur sichtbare B-Rep-Körper. Ist das belegt, bleibt es so und wird dokumentiert; sonst werden sie mitgeprüft.
16. **`MIN_OVERLAP_VOLUME`:** wächst mit der Größe der Körper (relativ zum Hüllquader).

### Handtest Paket 2
Der ausstehende Querschnitt-Handtest aus 10c:
- Quader mit Bohrung;
- Rohr;
- Umkehren;
- Farbe;
- Schraffur;
- Wandstärke;
- Speichern und Laden;
- ungültige Bezugsfläche.

Dazu der Torus-Schnitt, die Kollision an Torus und Freiform und die Liste „In Fusion nachsehen“.

## Paket 3: Flächenanalysen (10e–10h)

1. **Pole und Spitzen:** Eine entartete Normale wird aus der Nachbarschaft auf der Fläche bestimmt (Grenzwert), nicht aus dem Netz.
2. **Spindeltorus:** bekommt eine eigene Prüfung auf Entartung.
3. **Grafikkarten ohne Speicherpuffer im Fragment-Shader:**
   - Zebra und Krümmung bekommen einen Rückfall über eine Textur, die nach Netzecken ausgewertet ist. So ist es genauer als die heutige Netznormale.
   - Die Krümmung zeigt dann Farben statt Grau.
   - Getestet wird mit erzwungenem Rückfall.
4. **NURBS-Grenzen:**
   - Grad bis 10.
   - Steuerpunkte: Die Grenzen werden verdoppelt, sofern der Grafikspeicher reicht. Sonst gibt es eine klare Meldung je Fläche.
5. **Analysen gleichzeitig:** Die Grenze von 32 gilt je sichtbarer Analyse. Ausgeblendete Analysen belegen keinen Platz.
6. **Zu große Analyse:**
   - Eine Analyse, die zu groß für die Grafikkarte ist, lädt die Körper hoch, die passen.
   - Für die übrigen erscheint ein Hinweis.
7. **Newton-Schritte:** Es bleiben zwei Schritte. Ein Schritt gab laut 10e einen Fehler von 5,7e-4, zwei Schritte etwa 1e-6. Nur die Spec 10e und die Doku werden berichtigt.
8. **Streifenwinkel nahe der Hochachse:** Statt sie zu überspringen, wird mit einer zweiten Bezugsachse gerechnet.
   *Vermerk (Paket 3, Task 7): Gebaut ohne zweite Bezugsachse. Der Höhenwinkel wird über `atan2(y, ρ)` statt `asin(y)` gerechnet, auf der Achse selbst gilt ein fester Wert. Die Variante mit zweiter Bezugsachse ließ den Grafiktreiber abstürzen (device lost).*
9. **Rückgängig bei offenem Fenster:**
   - Das Fenster bleibt offen.
   - Die Eingaben bleiben erhalten.
   - Die Vorschau folgt dem Modell.
10. **Ältere Zebra-Analyse bearbeiten:** Die Vorschau zeigt auch bei Überschneidung etwas.
11. **Eigene Menüsymbole:** für Zebra, Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit, Isokurven und Krümmungskamm.
12. **Kleinster Radius bei NURBS:** wird mit Intervallschranke bestimmt, sodass das Ergebnis beweisbar höchstens 1 % daneben liegt.
13. **Torus-Radius:** wird nur auf dem getrimmten Teil bestimmt.
14. **Netzkörper in der Krümmung:** Rückfallrechnung über das Netz (diskrete Krümmung) statt Grau.
15. **Scharfe Kanten:** Prüfen, ob sie asynchron gerechnet werden. Wenn nicht, wird es nachgeholt.
16. **Zugänglichkeit:**
    - Werkzeugdurchmesser, wenn Fusion ihn hat.
    - Skizzenlinien als Richtung, wenn Fusion sie erlaubt.
    - Toleranz ±3°.
    - Ursprungsachsen auch im Fenster wählbar.
    - Verdeckung durch nicht gewählte Körper.
    Alles nach der Regel oben.
17. **Tiefenkarten:**
    - Bis zu 8 Tiefenkarten gleichzeitig, wenn der Grafikspeicher reicht.
    - Rückfall auf 2048/1024 bleibt.
    - Ohne Shader-Puffer genauer zeichnen (wie Punkt 3).
18. **Neuversuch bei zu wenig Grafikspeicher:**
    - Freigabe im selben Bild.
    - Nach einem fehlgeschlagenen Neuversuch gibt es einen Knopf „Erneut versuchen“ in der Analyse, statt Grau bis zur nächsten Änderung.
19. **Isokurven:**
    - Vorgaben (5 / 20 / 1) nach der Regel oben.
    - Beschneiden nach dem Abtastrezept der Spec oder Begründung in der Doku.
    - Mindestlänge der Zähne in Pixeln, wie Fusion beim Herauszoomen.
20. **Tempo Isokurven:**
    - Die Fensterumrisse werden zwischengespeichert.
    - Ein fertiger Job baut nur seine eigene Darstellung neu.
    - `Arc<Solid>` statt einer Kopie je Auftrag (M6).
    - Abbruch je Fläche.
    - Alte Parameterergebnisse werden verworfen, sobald sich die Werte ändern.
21. **Kleinere Punkte der Isokurven:**
    - `clip` bei leerem Schnitt gibt nichts statt der Hülle.
    - `sample_span` fragt den Abbruch ab.
    - Der Pfeilhöhen-Test prüft mehrere Punkte der Sehne.
    - Eine gerade NURBS-Kante hat keine Rauschzähne; unter einer Schwelle zählt die Krümmung als 0.
    - Die Bogenlänge wird mit Gauß-Quadratur berechnet.
    - Verworfene Kennungen zählen in der Doppelprüfung.
22. **Schnittebene:** Isokurven und Kämme beachten die Schnittebene der Querschnittanalyse so, wie es Fusion tut (Regel oben). Skizzen bleiben, wie sie sind.
23. **Warnzeichen:** Eine ausgeblendete Analyse mit verlorenem Ziel zeigt ein Warnzeichen. Das gilt für alle Analysen.
24. **Strichkosten:** Gemessen wird bei 1000 Flächen und 1000 Kanten. Ziel: unter 4 ms je Bild auf Dennis' Rechner, sonst wird es verbessert.

### Handtest Paket 3
- Alle sichtbaren Punkte dieses Pakets.
- Die Liste „In Fusion nachsehen“.
- Die Festlegungen von 10e zum Gegenlesen (Streifenbild, „Hohe Qualität“).

## Tempoziele

- Ziele mit festem Wert (Paket 1 Punkt 16, 17, 40) laufen als Messtests im Release (`--ignored`), so wie die Messtests aus 10a. Verfehlt ein solcher Test sein Ziel, blockiert das den Merge.
- Die Strichkosten aus Paket 3 Punkt 24 werden nur im Handtest auf Dennis' Rechner gemessen und im Bericht genannt. Ein verfehltes Ziel blockiert den Merge nicht, es wird zu einem offenen Punkt mit Messwert.

## Einschränkungen (für alle Pakete)

- **Fusion als Vorbild:** Verhalten wie Fusion, aber kein Autodesk-Material (Symbole, Texte, Bilder) im Repo.
- **Texte:** nur über `tr!`/`msg!`, mit de und en.
- **Sprache:** Kommentare deutsch, Log- und Assert-Texte englisch.
- **Dateiformat:** nur dann eine neue Nummer (35 ff.), wenn ein Paket wirklich neue Daten speichert. Alte Dateien laden weiter.
- **Tests:** Windows und WSL voll vor jedem Merge, kein CI. fmt je Crate, clippy `-D warnings`, `cargo deny`.
- **Merge:** nur auf „bitte mergen“, mit `--no-ff`, ohne Push.
- **Handtest:** nur nach Go, bei 1920x1080.
- **Ubuntu:** bleibt unterstützt.
- **Abschluss eines Pakets:**
  - Jeder Punkt ist in `offene-punkte.md` als erledigt, verschoben oder „bleibt eigene Festlegung“ markiert.
  - Changelog, `docs/funktionen.md` und Vault-Notiz sind nachgetragen.

## Was dem Umsetzer überlassen bleibt

- Verfahren und Datenstrukturen im Einzelnen, z. B.:
  - Torus-Schnitt;
  - Intervallschranke;
  - Rückfall-Textur;
  - Topologie-Benennung für Messen.
- Reihenfolge der Punkte innerhalb eines Pakets.
- Wenn sich ein Punkt beim Umsetzen als falsch eingeschätzt herausstellt (z. B. weil Fusion es selbst nicht kann), wird er mit Begründung als „bleibt so“ abgeschlossen. Dennis erfährt das im Bericht des Pakets.
