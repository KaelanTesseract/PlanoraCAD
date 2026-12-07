# 10d Kollision (Interferenz) – Entwurf

Stand: 2026-12-06. Teilprojekt 10d aus „Teilprojekte Prüfen und Messen“ (Vault).

## Absicht

Dennis will prüfen können, ob sich Körper überschneiden, bevor er Teile fertigt oder zusammensetzt. Der Befehl soll sich **genau wie „Interferenz“ in Autodesk Fusion im parametrischen Modus** (mit Zeitleiste) verhalten: Er zeigt die Überschneidungen und ihr Volumen an und ändert nichts am Modell.

## Ziele

- Prüfen → Interferenz … öffnet das Fenster „Interferenz“. Name in der englischen Oberfläche: „Interference“.
- Die Körper werden gewählt, wahlweise mit „Berührende Flächen einbeziehen“. Nach „Berechnen“ werden alle Paare der gewählten Körper geprüft.
- Das Ergebnisfenster listet Gruppen, also Paare, mit dem Volumen der Überschneidung. Die Liste lässt sich nach jeder Spalte sortieren.
- Die Überschneidungen erscheinen farbig in der Ansicht. Jede Gruppe bekommt eine Farbe aus einer festen, umlaufenden Reihe.
- „Alle Interferenzen zeigen“ ist anfangs an. Schaltet man es aus, ist nur die angeklickte Zeile hervorgehoben.
- Exakte Werte: Der Kernel schneidet jedes Paar mit `boolean(…, BoolOp::Intersection, …)`. Das Volumen kommt über `planora_measure::mass_properties`, also genau wie bei den Eigenschaften aus 10b.

## Nicht-Ziele

- Keine Körper aus der Überschneidung erzeugen und kein „Volumen entfernen“. Fusion bietet beides nur im direkten Modellieren an; Dennis hat sich am 2026-12-06 für „nur anzeigen wie in Fusion“ entschieden.
- Nichts wird gespeichert. Es gibt keinen Eintrag im Ordner „Analyse“, keinen in der Zeitleiste und kein neues Dateiformat.
- Kein Rückgängig-Schritt, weil sich nichts am Dokument ändert.
- Keine Komponenten, denn PlanoraCAD hat noch keine (TP 17). Gewählt werden Körper.
- Kein Messen auf den Überschneidungskörpern.

## Anti-Ziele

Diese Fälle würden das Teilprojekt verfehlen, auch wenn es technisch läuft:

- Volumenwerte, die von den Eigenschaften oder von „Schneiden“ abweichen.
- Eine Oberfläche, die während der Rechnung einfriert.
- Ein Befehl, der das Dokument verändert oder es als ungespeichert markiert.

## Ablauf wie Fusion

1. **Fenster „Interferenz“** (Eingabe):
   - Körperliste. Ausgewählte Körper werden beim Öffnen übernommen. Weitere kommen per Klick in der Ansicht oder im Browser dazu, ein zweiter Klick nimmt sie wieder heraus. Jede Zeile hat „Entfernen“.
   - Die Wahl funktioniert wie beim Schwerpunkt: `center_of_mass::open`, `pick_input`, `pick_outlines`.
   - Ankreuzfeld „Berührende Flächen einbeziehen“, anfangs aus.
   - Knöpfe „Berechnen“ (erst ab zwei Körpern aktiv) und „Abbrechen“.
2. **Rechnen:**
   - Die Rechnung läuft im Hintergrund als `Job`, mit Fortschrittsbalken (Anteil fertiger Paare) und „Abbrechen“.
   - Die Oberfläche bleibt bedienbar.
3. **Ohne Treffer:** Gibt es keine Überschneidung (und keine berührenden Flächen, falls angekreuzt), erscheint die Meldung „Keine Interferenzen gefunden“. Das Eingabefenster bleibt offen.
4. **Fenster „Interferenzergebnisse“** ersetzt das Eingabefenster:
   - **Spalten:** Gruppe (1, 2, …), Körper 1, Körper 2, Volumen.
   - **Volumen:** in der Längeneinheit des Dokuments hoch drei, mit derselben Genauigkeit und Zahlenschreibweise wie im Fenster „Eigenschaften“.
   - **Berührende Flächen:** Gruppen mit 0 Volumen erscheinen grau. Es gibt sie nur, wenn „Berührende Flächen einbeziehen“ an war.
   - **Sortieren:** Ein Klick auf eine Spaltenüberschrift sortiert, ein zweiter Klick kehrt die Reihenfolge um. Die Gruppennummer bleibt am Paar.
   - **Zeile anklicken:** hebt diese Gruppe hervor. Die anderen Gruppen werden dann blass gezeigt, wenn „Alle Interferenzen zeigen“ an ist, sonst gar nicht.
   - **Ankreuzfeld** „Alle Interferenzen zeigen“, anfangs an.
   - **Knopf „Schließen“.** Er beendet den Befehl, ebenso Esc und das Kreuz. Danach verschwinden alle Markierungen.
   - **„Zurück“** führt zum Eingabefenster mit der bisherigen Körperwahl. Das ist eine Erweiterung für die Bedienbarkeit (siehe Abweichungen).
5. **Modell ändert sich, während Ergebnisse offen sind** (Rückgängig, Neuberechnung): Die Ergebnisse gelten nicht mehr, weil der Schlüssel `bodies_revision` oder `marker` sich geändert hat. Das Fenster zeigt dann „Das Modell hat sich geändert“ und den Knopf „Neu berechnen“.
6. **Tab-Wechsel** (Entscheidung Claude): Eingabe, laufender Job und Ergebnisse gehören zum Tab, wie `com_dialog`. Der Job im verlassenen Tab läuft weiter. Beim Zurückwechseln erscheinen Fenster und Markierungen wieder. Der Tab-Wechsel allein macht nichts ungültig.
7. **Nach „Abbrechen“ während der Rechnung** (Entscheidung Claude): Das Fenster geht zurück zur Eingabe, ohne Teilergebnis. Fusion zeigt auch nur fertige Ergebnisse.

## Anzeige

- **Problem:** Eine Überschneidung liegt immer innen, also verdeckt von beiden Körpern.
- **Lösung:** Die Überschneidungskörper werden durchscheinend über dem Modell gezeichnet, ohne Verdeckung durch die Körper.
  - Deckkraft etwa 0,55. Untereinander werden sie nach Tiefe sortiert.
  - Dazu kommen ihre Kanten als Linien in voller Farbe.
  - Dafür bekommt `planora-render` einen neuen Durchgang mit Farbblending, ohne Tiefenprüfung gegen die Szene.
  - Er wird als neues Feld in `ViewportCallback` übergeben, mit Netz und Farbe je Gruppe.
- **Farben:** feste Reihe von 8 gut unterscheidbaren Farben, beginnend mit Rot. Sie hängen an der Gruppennummer, nicht an der Sortierung. Die Farben gehören in `theme.rs`.
- **Berührende Flächen:** Die Grenze der Berührfläche wird nur als Umriss gezeigt, in Grau bzw. hervorgehoben in der Gruppenfarbe.
- **Beteiligte Körper:** Die Körper der hervorgehobenen Zeile bekommen die normale Auswahlumrandung.

## Rechnung

- **Paare:** alle Paare der gewählten sichtbaren Körper, aussortiert über `Body.bounds`. Berühren oder überlappen sich die Rahmen nicht, kommt das Paar nicht in die Rechnung. Die Rahmen werden um die Toleranz vergrößert.
- **Je Paar:** `boolean(a, b, BoolOp::Intersection, tol)` in einem `Job`. Paare laufen nacheinander in einem Job, und der Fortschritt zählt in Paaren.
- **Abbruch im Kernel** (Entscheidung Claude): Ein einzelnes Freiform-Paar kann bis etwa 16 s rechnen (`MAX_FREEFORM_EVALUATIONS`). Damit „Abbrechen“ in unter etwa 0,5 s greift, bekommt der Kernel einen Abbruch.
  - Ein Abbruchflag wird neben der Arbeitsgrenze in `boolean/budget.rs` mitgeführt und bei jedem `budget::check()` abgefragt.
  - Es gibt eine neue öffentliche Variante von `boolean_limited` mit Abbruchflag und dem neuen Fehler `BooleanError::Cancelled`.
  - Analytische Operationen fragen das Flag ebenfalls an den vorhandenen Prüfstellen ab.
  - Bestehende Aufrufer bleiben unverändert.
  - `Ok(solid)`: `mass_properties` liefert das Volumen. Liegt es unter einer Volumentoleranz, die der Bauer aus `tol.linear` ableitet und begründet, gilt es als Berührung, nicht als Überschneidung.
  - `EmptyResult`: keine Überschneidung.
  - `AmbiguousContact` oder `ResultInvalid` (Entscheidung Claude): Das kommt typisch bei Passungen vor, etwa einer Welle in einer Bohrung mit gleichem Radius.
    - Dann läuft die Berührprüfung (unten), auch wenn das Ankreuzfeld aus ist.
    - Findet sie aufeinanderliegende Flächen, gilt das Paar als Berührung. Es erscheint nur mit Ankreuzfeld, sonst gar nicht.
    - Findet sie nichts, gilt der nächste Punkt.
  - Andere Fehler (`Unsupported`, `FreeformLimit`, `TooExpensive` …): Die Gruppe steht in der Liste mit dem Hinweis „nicht berechenbar“ statt eines Volumens. Ein Tooltip zeigt den Grund. So geht kein Paar verloren, das sich vielleicht überschneidet.
  - Pflichttests im Plan:
    - Zwei Quader Fläche an Fläche.
    - Welle in Bohrung mit gleichem Radius.
    - Kugel in Kugelpfanne.
    - Jeweils mit Ankreuzfeld an und aus.
- **Berührende Flächen** (nur wenn angekreuzt): Eine neue öffentliche Kernel-Funktion findet Flächenstücke von A und B, die aufeinanderliegen, mit entgegengesetzter Normale und einem Überlapp mit Fläche größer null.
  - Erkannte Flächenarten (Entscheidung Claude):
    - Ebene auf Ebene.
    - Zylinder auf Zylinder: gleiche Achse, gleicher Radius.
    - Kegel auf Kegel: gleiche Achse, gleiche Spitze, gleicher Winkel.
    - Kugel auf Kugel: gleicher Mittelpunkt, gleicher Radius.
  - Berührungen von Torus- und Freiformflächen erkennt die erste Fassung nicht. Das steht als Grenze in `offene-punkte.md`, und das Ergebnisfenster zeigt dann den Hinweis „Berührungen an Torus- und Freiformflächen werden nicht erkannt“. Überschneidungen mit Volumen werden auch dort erkannt, über `boolean`.
  - Die internen Helfer `coincident_sections` (boolean/imprint.rs) und `coincident_overlap` (blend/overlap.rs) sollen dafür wiederverwendet werden.
  - Ergebnis je Paar sind die Randkurven der Berührflächen, für den Umriss.
  - Ein Paar, das sich überschneidet und zugleich berührt, erscheint einmal, mit Volumen.
- **Netzkörper** (`BodyKind::Mesh`) kann der Kernel nicht schneiden. Sie lassen sich wählen. Unter der Liste steht ein Hinweis, welche Netzkörper nicht geprüft wurden. Sind dadurch weniger als zwei prüfbare Körper übrig, bleibt „Berechnen“ gesperrt und der Hinweis steht schon im Eingabefenster.
- **Zwischenspeicher:** nur im Speicher der App, mit dem Schlüssel aus Körperliste, Option, `bodies_revision` und `document.marker()`. Das Muster ist `section_cache.rs` bzw. `mass_cache.rs`. Nichts geht ins Dokument.

## Bedienung und Konventionen

- **Befehl:** neue `Action::Interference` mit dem Schlüssel `pruefen.interferenz`. Ohne Standardtaste (Fusion hat keine), in den Einstellungen belegbar.
- **Menü:** Eintrag im Prüfen-Menü nach „Querschnittanalyse …“. Gesperrt im Zeichnungsbereich und in alten Versionen (nur ansehen), wie die anderen Prüfen-Befehle.
- **Texte:** alle über `tr!`, Schlüssel in `de.ftl` und `en.ftl`. Namen wie in der deutschen und englischen Fusion: „Interferenz“ / „Interference“, „Berechnen“ / „Compute“, „Berührende Flächen einbeziehen“ / „Include Coincident Faces“, „Alle Interferenzen zeigen“ / „Show All Interferences“.
- **Dialoge:** Beide bekommen `.dock_key(…)` aus `detach::DIALOG_KEYS`. Die Zustände liegen am Tab, wie `com_dialog`.
- **Andere Befehle:** Öffnen schließt andere Prüf-Dialoge und Wahlmodi, wie beim Schwerpunkt.

## Abweichungen von Fusion

Die Abweichungen kommen auch in `docs/superpowers/offene-punkte.md`.

- **„Zurück“ im Ergebnisfenster:** Fusion hat dort keinen Weg zurück, man startet den Befehl neu.
- **„Nicht berechenbar“ als Zeile:** Fusion kennt keine Paare, die der Kernel nicht rechnen kann.
- **Durchscheinende Darstellung:** Die Fusion-Hilfe beschreibt nicht, wie die Überschneidung sichtbar gemacht wird. Die Darstellung hier ist eine eigene Lösung.

## Wege (gewählt: A)

- **A – exakt mit dem Kernel (gewählt):** Rahmen-Vorauswahl, dann `boolean` Intersection je Paar im Hintergrund. Das Volumen stimmt mit Eigenschaften und „Schneiden“ überein. Bei Freiform ist es langsamer, dafür gibt es Fortschritt und Abbruch.
- **B – über das Anzeigenetz:** schnell, aber das Volumen ist nur ungefähr und berührende Flächen sind kaum erkennbar. Verworfen wegen Anti-Ziel 1.
- **C – Netz zur Suche, Kernel fürs Ergebnis:** kaum Gewinn gegenüber der Rahmen-Vorauswahl, aber mehr Code. Verworfen.

## Dem Bauer überlassen

- Genaue Volumentoleranz und Deckkraft.
- Aufteilung der Arbeit auf Dateien. Vorschlag:
  - `interference.rs` für Dialog und Wahl,
  - `interference_job.rs` für Rechnung und Cache,
  - neuer Render-Durchgang in `planora-render`,
  - Berührfunktion im Kernel unter `boolean/`.
- Ob die Gruppen nach Volumen vorsortiert erscheinen. Vorschlag: absteigend nach Volumen, Berührungen zuletzt.
