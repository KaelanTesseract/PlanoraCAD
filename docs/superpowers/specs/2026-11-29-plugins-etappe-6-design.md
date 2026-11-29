# Plug-ins Etappe 6: Modell schreiben (Schnittstelle 0.6)

Zweig `feature/plugins-etappe-6`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-6`, ab master 9eb45754. Baut auf Etappe 5 (Schnittstelle 0.5) auf. Rahmen: [1.0-Design](2026-11-26-plugin-schnittstelle-1-0-design.md), Lücken aus der [Bedarfsanalyse](2026-11-26-plugin-bedarfsanalyse.md).

## Warum

Ein Plug-in soll Körper ins 3D-Modell setzen können, so wie Zahnrad-, Normteil- oder Bauteil-Add-ins in Fusion. Das ist der letzte große Baustein vor den Entwicklerwerkzeugen und dem Einfrieren als 1.0 (Etappe 7). Ohne ihn bräuchte jedes solche Add-in eine Änderung am Programm – genau das soll die Schnittstelle verhindern.

## Entscheidungen von Dennis (2026-11-29)

- **Bearbeiten wie die „Custom Features“ in Fusion (A):** Ein Doppelklick auf den Körper im Verlauf oder im Baum öffnet wieder den Dialog des Plug-ins mit den gespeicherten Werten; das Plug-in baut den Körper neu, Bezüge des Nutzers bleiben erhalten.
- **Bauanleitung im Dokument (Weg 1):** Ein neues Feature „Plug-in-Körper“ speichert Bauanleitung, Lage und die Werte des Plug-ins. PlanoraCAD baut den Körper bei jeder Neuberechnung selbst; das Plug-in wird dafür nicht gebraucht. Verworfen: fertige Geometrie speichern (große Dateien, Kernverbesserungen wirken nie) und normale Skizzen/Extrusionen anlegen wie die Fusion-API (viel größere Schnittstelle, verträgt sich nicht mit A).
- Weiter gilt aus Etappe 5: Bis 1.0 gibt es nur einen Vertrag; ältere Plug-ins laden nicht.

## Gelungen ist Etappe 6, wenn

1. Ein Plug-in mit Recht `model-write` in **einem** Befehl einen oder mehrere Körper einfügt (Profil mit Löchern und Dicke, Drehen, STEP-Teil oder Netz mit Lage), und das ist **ein** Rückgängig-Schritt.
2. Ein Doppelklick auf so einen Körper den Dialog des Plug-ins öffnet; nach „OK“ ersetzt das Plug-in den Körper, und eine Bohrung, die der Nutzer vorher in eine Seitenfläche gesetzt hat, sitzt danach noch (gleiche Topologie).
3. Ein Dokument mit Plug-in-Körpern sich ohne das Plug-in öffnen, neu berechnen, speichern und weiter bearbeiten lässt (verschieben, verrechnen, bohren); nur „Bearbeiten über das Plug-in“ fehlt, mit Hinweis.
4. Ein Plug-in nur seine eigenen Körper ersetzen oder entfernen kann.
5. Ein Plug-in Körper lesen und prüfen lassen kann: Liste mit Hülle (Begrenzungsquader) und Volumen, Abstand zweier Körper, Überschneidung, Hervorheben im 3D.
6. Profile einer Skizze eine stabile Kennung haben, die Skizzenänderungen übersteht (verloren = Warnung).
7. Alte Dokumente bytegleich gespeichert werden; nur Dokumente mit Plug-in-Körpern bekommen Dateiformat 26.

## Vertrag: API 0.6

- `planora:plugin@0.6.0` ersetzt 0.5 (Weg 1 bis 1.0). Plug-ins für 0.5 zeigen „braucht eine andere Schnittstelle“ wie bisher ältere.
- Das Recht `model-write` steht schon im Vertrag und im Manifest; es wird jetzt angeboten. Erster Gebrauch fragt wie bei den anderen Rechten (Erlauben / Einmal / Ablehnen).
- `bundled`-Beispiele und `test-faelle` werden auf 0.6 umgestellt.

## Plug-in-Körper (Lü28, Lü29)

### Bauanleitung (`body-recipe`)

Eine Variante, alles in mm und Weltkoordinaten der Lage:

- **`extrude`**: Ebene (`placement` wie beim Lesen), Profil (`profile`: Außenkontur + Löcher aus Linien, Bögen, Polylinien – dieselben Typen wie `model.profiles`), Dicke > 0, Richtung `one-side | symmetric | reverse`.
- **`revolve`**: Ebene, geschlossenes Profil mit Löchern, Achse als Linie in der Ebene, Winkel (0 < w ≤ 360°). Der Kern kann heute Drehen nur ohne Löcher: Löcher werden als Abzug gebaut (Builder-Freiheit, Hauptsache ein gültiger Körper).
- **`step`**: STEP-Text als Bytes und Lage (3×4-Matrix, nur Drehung + Verschiebung). Gleiche Bytes (Hash) landen einmal in der vorhandenen Formtabelle; mehrere Körper teilen die Geometrie (Lü29 „Instanzen teilen Geometrie“), jeder hat seine eigene Lage.
- **`mesh`**: Dreiecksnetz (Punkte, Indizes) und Lage. Wie heutige Netz-Körper: nur Anzeige, nicht verrechenbar.

### Aussehen und Angaben (`body-props`)

Name (Pflicht, ≤ 200 Zeichen), Farbe (optional RGBA), Ordner im Baum (optional, ein Name; gleichnamige Körper eines Plug-ins landen im selben Ordner), Bemerkung für die Stückliste (optional). Werkstoff wählt der Nutzer wie bei jedem Körper.

### Schnittstelle `bodies` (Recht `model-write`)

Nur innerhalb eines offenen Schritts (`document.begin` … `commit`, auch langer Schritt und `on-job`), sonst Fehler `no-transaction`:

- `insert(recipe, props, params: list<u8>) -> result<u64, string>` – legt einen Plug-in-Körper an; die Kennung ist die Feature-Kennung (dieselbe wie `command-context.target` bei `tree.body`).
- `replace(body, recipe, props, params) -> result<_, string>` – nur eigene Körper (`not-owner`); Feature und Kennung bleiben, die Bauanleitung wechselt.
- `remove(body) -> result<_, string>` – nur eigene.
- `own() -> result<list<body-info>, string>` – eigene Körper (auch ohne offenen Schritt).

`params` sind die Werte des Plug-ins für „Bearbeiten“ (höchstens 1 MiB; der Host liest sie nie). Fehler der Bauanleitung (Profil offen, Dicke 0, STEP unlesbar, Netz zu groß) liefert `insert`/`replace` sofort; die Prüfungen sind dieselben wie beim Bauen. `rollback` verwirft alle Körper-Änderungen des Schritts.

### Feature und Neuberechnung

- Neuer `FeatureKind::PluginBody` mit Besitzer (Plug-in-Id), Bauanleitung, Aussehen, `params`. Die Neuberechnung baut den Körper aus der Bauanleitung über dieselben Kernaufrufe wie Extrudieren/Drehen bzw. aus der STEP-Form/dem Netz, und schickt ihn durch die gewöhnliche Fertigstellung (Flächenmarken mit der Feature-Kennung als Herkunft).
- **Bezüge überleben `replace`:** Die Flächenmarken folgen derselben Rolle wie beim Extrudieren (Deckel, Boden, Seite n nach Lage im Profil). Bleibt die Topologie gleich, finden Nutzer-Features (Skizze auf Fläche, Bohrung) ihre Fläche wieder; sonst gilt die vorhandene Regel (Fehler am abhängigen Feature, Folgende übersprungen) – genau wie wenn der Nutzer eine Extrusion ändert.
- Ein Plug-in-Körper ist ein gewöhnlicher Körper: verschieben, verrechnen, verrunden, als Skizzenebene, in Stückliste, Zeichnung und Export. Der Nutzer darf ihn löschen; das Plug-in erfährt es über `on-model`.
- **Verlauf:** ein Eintrag je Körper, Symbol des Plug-ins (Rückfall: allgemeines Plug-in-Symbol), Name aus `props`. Mehrere Körper eines Befehls stehen hintereinander, ein Rückgängig-Schritt.

### Bearbeiten (Entscheidung A)

- Doppelklick (Baum oder Verlauf) und Kontextmenü „Bearbeiten“ auf einem Plug-in-Körper rufen beim laufenden Besitzer `on-edit-body(body: u64, params: list<u8>)` auf. Das Plug-in zeigt seinen Dialog und ersetzt den Körper in einem eigenen Schritt (ein Rückgängig-Schritt „<Name> bearbeiten“). Abbruch im Dialog hinterlässt nichts.
- Ist der Besitzer nicht installiert, abgeschaltet oder ausgefallen: Meldung in der Statuszeile „Der Körper stammt vom Plug-in „X“, das nicht läuft – Bearbeiten geht erst wieder mit dem Plug-in.“; nichts ändert sich.

### Ohne installiertes Plug-in

- Der Körper wird weiter aus der Bauanleitung gebaut, gespeichert und lässt sich wie jeder Körper benutzen; `params` bleiben unverändert erhalten.
- Im Baum ein Hinweis-Symbol mit Tooltip (Plug-in-Name aus dem Dokument).
- Kommt das Plug-in (gleiche Id) wieder, gehören ihm die Körper wieder.

## Körper lesen und prüfen (Lü30, soweit allgemein)

Neue Funktionen in `model` (Recht `model-read`):

- `bodies() -> list<body-info>`: alle sichtbaren Körper mit Kennung, Name, Besitzer (Plug-in-Id oder keiner), Begrenzungsquader, Volumen (Netz-Körper: nur Quader).
- `distance(a, b) -> result<f64, string>`: kleinster Abstand (0 bei Berührung oder Überschneidung).
- `interference(a, b) -> result<f64, string>`: Volumen der Überschneidung (0 = keine).
- `highlight(bodies: list<u64>)`: hebt Körper im 3D hervor, bis zum nächsten Aufruf (leere Liste löscht) oder bis das Plug-in endet.

Rechnen kann dauern: Plug-ins rufen das in Jobs nicht (Jobs haben kein Modell); im Hauptaufruf gilt die bestehende Zeitgrenze. Nicht dabei: Lesen von Flächen und Kanten (B-Rep) – Nicht-Ziel bis 1.0.

## Stabile Profil-Kennungen (Lü42)

- `profile` bekommt ein Feld `key: string`, gebildet aus den Kurvenkennungen der Skizze (vorhandene `ProfileRef`), unabhängig von der Reihenfolge der Profile.
- `model.profile(sketch, key) -> result<option<profile>, string>`: `none`, wenn das Profil nicht mehr existiert (verloren = Warnung für das Plug-in, kein Fehler).

## Dateiformat

- Format 26 nur, wenn das Dokument einen Plug-in-Körper enthält (`required_format`-Leiter). Ohne Plug-in-Körper bleibt alles bytegleich.
- STEP-Bytes in der vorhandenen Formtabelle (Summengrenze gilt), Netze in der Netztabelle, `params` als Bytes am Feature.

## Festlegungen nach der Prüfung (Vorschlag (Claude))

1. **Drehen mit denselben Grenzen wie das eigene „Drehen“:** Der Kern dreht heute nur eine Kette, die auf der Achse beginnt und endet, um volle 360° (`revolve.rs`). Die Bauanleitung behält trotzdem die volle Form (beliebiges geschlossenes Profil mit Löchern, Winkel); was der Kern noch nicht kann (Profil abseits der Achse, Winkel unter 360°, Löcher), lehnt `insert`/`replace` mit `unsupported` und klarer Meldung ab. Wird der Kern später erweitert, fällt die Ablehnung weg, ohne dass sich der Vertrag ändert. Die Kern-Erweiterung gehört nicht zu Etappe 6. Die Zeile zur Bauanleitung `revolve` oben gilt mit dieser Einschränkung.
2. **Die Kennung eines Körpers ist überall die Kennung des Features, das ihn angelegt hat.** Das gilt für `insert`, `replace`, `remove`, `own`, `bodies`, `distance`, `interference`, `highlight`, `on-edit-body` und neu auch für `command-context.target` bei `tree.body` (bisher der letzte Schritt am Körper; bis 1.0 ohne Rücksicht auf 0.5). Verschiebt, verrundet oder bohrt der Nutzer den Körper, bleibt Kennung und Besitz gleich; `bodies()` meldet die aktuelle Form. Wird er in einen anderen Körper hinein verrechnet, gibt es ihn als eigenen Körper nicht mehr (wie Löschen, `on-model`); das Ergebnis gehört dem Zielkörper.
3. **Gleiche Topologie heißt gleiche Reihenfolge der Segmente.** Die Flächenmarken folgen wie beim Extrudieren der Reihenfolge der Segmente in Außenkontur und Löchern. Ein Plug-in, dessen Bezüge `replace` überstehen sollen, muss die Kontur in gleicher Reihenfolge und mit gleichem Startsegment liefern; das steht in der Entwickler-Doku. Ein Abgleich nach Geometrie ist Nicht-Ziel.
4. **Änderungen des Nutzers gewinnen:** Name, Farbe und Ordner aus `props` gelten beim `insert`. Hat der Nutzer danach Name, Farbe oder Ordner geändert, lässt `replace` diesen Wert stehen; nur unveränderte Werte übernimmt es neu. Das Feature merkt sich dafür je Wert, ob der Nutzer ihn gesetzt hat.
5. **Auswahl im Dialog:** `pick-kind` bekommt `body`; `picked` liefert dann die Körper-Kennung. Gewählte Profile liefern zusätzlich ihren stabilen `key`. Das Beispiel „Abstand prüfen“ nutzt zwei Körper-Wahlfelder.
6. **Netzkörper verschieben (Ruling 20, Gesamtprüfung):** Einen Plug-in-Körper mit `mesh`-Anleitung verschiebt und dreht der Nutzer wie einen Netz-Körper (Ziehen, Position und Drehung in den Eigenschaften; der Maßstab bleibt 1, das Feld fehlt). Das Feature hält dafür eine **Lage des Nutzers** (`user_pose`, Darstellung wie beim Netz-Körper), die statt der `pose` der Anleitung gilt; `bodies()`/`own()` melden die wirksame Lage. `replace` lässt sie stehen, solange es ein Netz bleibt („Änderungen des Nutzers gewinnen“); ein `replace` mit einer anderen Art verwirft sie. Jede Änderung ist ein Rückgängig-Schritt. In der Datei steht sie als `nutzer_lage` (Format 26, nur wenn gesetzt). Andere Plug-in-Körper verschiebt der Nutzer über das Feature „Verschieben“. Wünscht Dennis stattdessen, dass `replace` die Lage zurücksetzt, entfällt nur das Übernehmen in `replace`.
7. **Byte-Budget je Schritt (Ruling 21):** Je offenem Schritt höchstens 256 MiB Körperdaten (`params`, Netz mit 12 Bytes je Punkt und 4 je Index, Profilpunkte zu 8 Bytes je Koordinate, STEP-Text) über alle `insert` und `replace`; der Host prüft es aus den rohen Längen vor dem Kopieren und meldet sonst `step-too-large`. Vorher prüft er Modus, Recht und offenen Schritt, dann `params` (Fehlerreihenfolge wie in der Doku). Die Grenze steht als `MAX_STEP_BODY_BYTES` im Programm und im Host (Gleichheitstest).

## Beispiel und Tests

- **Neues Beispiel `beispiel-zahnrad`** (0.6, mitgeliefert wie die anderen): Befehl „Zahnrad“ im Menü „Erstellen“ mit Dialog (Zähne, Modul, Dicke, Bohrung); fügt ein Stirnrad als `extrude` mit Bohrung als Loch ein; Doppelklick öffnet den Dialog mit den gespeicherten Werten und ersetzt; zweiter Befehl „Abstand prüfen“ zeigt Abstand/Überschneidung zweier gewählter Körper und hebt sie hervor; liest ein Skizzenprofil über seine stabile Kennung.
- **`test-faelle`** bekommt Fälle für: fremden Körper ersetzen (abgelehnt), Körper ohne Schritt einfügen (abgelehnt), Rollback verwirft Körper, ungültige Bauanleitung, STEP zweimal (eine Form), `params` über 1 MiB.
- Tests im Host/App: Bohrung überlebt `replace` mit gleicher Topologie; Dokument ohne Plug-in öffnen, rechnen, speichern; Format 26 nur mit Plug-in-Körper; Doppelklick ruft `on-edit-body`, ohne Plug-in Meldung.

## Nicht-Ziele

- Lesen von Flächen, Kanten, Topologie (B-Rep) durch Plug-ins.
- Normale Skizzen und Features durch Plug-ins anlegen (Fusion-API-Weg).
- Plug-in-Körper in Jobs bauen oder schreiben (Jobs haben kein Modell).
- Zusammenfassen mehrerer Körper zu einem Verlaufseintrag (Gruppe) – kann später kommen.

## Rahmen

Wie in den Projektregeln: Texte über `tr!`/`msg!` in de und en, ein Befehl = ein Rückgängig-Schritt, Abbruch hinterlässt nichts, Kommentare deutsch, Dateiformat bytegleich für alte Dokumente, Verhalten wie Fusion.

## Dem Builder überlassen

- Genaue Rollen der Flächenmarken für `revolve`, `step`, `mesh`.
- Wie Löcher beim Drehen gebaut werden (Abzug oder Kern-Erweiterung).
- Speicherform der Bauanleitung im Dateiformat (DTO), solange alte Dateien bytegleich bleiben.
- Gestalt des Hinweis-Symbols und des Plug-in-Symbols im Verlauf (nach den vorhandenen Symbolen).
