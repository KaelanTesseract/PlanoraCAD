# Plug-ins Etappe 4: Bedienung wie in Fusion – Design

Stand 2026-11-26. Zweig `feature/plugins-1-0` (Worktree `D:\Testumgebung\PlanoraCAD-plugins-1-0`). Teil des Vorhabens [Schnittstelle 1.0](2026-11-26-plugin-schnittstelle-1-0-design.md); Lücken-Kennungen aus der [Bedarfsanalyse](2026-11-26-plugin-bedarfsanalyse.md). Mit **Vorschlag (Claude)** markierte Festlegungen sind Claudes Entscheidung; Dennis hat den Entwurf als Ganzes am 2026-11-26 bestätigt („passt“).

## Warum

Kleinere Plug-ins (eigene und fremde) sollen sich bedienen lassen wie eingebaute Befehle in Fusion: Befehle an der Stelle, wo man sie sucht, Kontextmenü, Tooltips, Rückmeldungen in der Statuszeile, eigene Einstellungen, Zwischenablage, und sie sollen Design-, Einheits- und Sprachwechsel mitbekommen. Danach soll für solche Plug-ins in diesem Bereich keine Programmänderung mehr nötig sein.

## Gelungen ist Etappe 4, wenn

- ein Plug-in einen Befehl unter „Erstellen“ im Menü und in der Werkzeugleiste des Modells zeigt und ein Befehl im Kontextmenü eines Körpers im Baum steht;
- ein Rechtsklick ohne laufendes Werkzeug auf der Plug-in-Fläche ein Menü des Plug-ins mit Untermenü zeigt und die Wahl den Befehl ausführt;
- über einem Element nach kurzer Zeit ein Tooltip des Plug-ins erscheint;
- eine Meldung mit Knopf in der Statuszeile steht, nach Ablaufzeit verschwindet und im Verlauf bleibt, und ein Fortschrittsbalken erscheint und verschwindet;
- „Einstellungen …“ im Fenster Zusatzmodule einen Dialog des Plug-ins öffnet, Werte einen Neustart überstehen und das Plug-in eine Änderung gemeldet bekommt;
- ein Plug-in Text in die Zwischenablage schreibt und beim Einfügen in seinem Bereich den Text bekommt – sonst nie;
- ein Wechsel von Design, Einheit oder Sprache dem laufenden Plug-in gemeldet wird;
- Symbole im dunklen Design und bei hoher DPI die passende Fassung zeigen;
- ein Befehl beim Ausführen seinen Arbeitsbereich erfährt;
- `beispiel-hallo` (0.2) und `beispiel-flaeche` (0.3) unverändert laufen.

**Fehlschlag wäre:** eingebaute Menüs oder Leisten sehen anders aus oder verhalten sich anders als vorher; ein Plug-in liest die Zwischenablage ohne Einfügen durch den Nutzer; eine Tooltip- oder Menüanfrage lässt das Bild ruckeln; Einstellungen gehen beim Speichern der Konfiguration verloren.

## Entscheidungen von Dennis

1. **Befehlsplätze wie Fusion (A):** Ein Plug-in nennt je Befehl Plätze aus einer festen Liste; das Programm prüft sie und sortiert Plug-in-Befehle am Ende der Gruppe ein. Verworfen: nur „Zusatzmodule“ plus eigene Leistengruppe (B).
2. Zwischenablage lesen nur beim Einfügen (Vorhaben-Entscheidung).
3. Der Entwurf unten als Ganzes („passt“, 2026-11-26).

## Vertrag: API 0.4

- WIT `planora:plugin@0.4.0` in `crates/planora-plugin-api/wit-0.4/`, `API_VERSION = "0.4"`, `SUPPORTED_APIS = ["0.2","0.3","0.4"]`. 0.4 fügt nur hinzu; 0.2 und 0.3 laden weiter (dritte Welt im Host, wie in Etappe 3 beschrieben).

## Befehlsplätze (Lü22)

- `command` bekommt `places: list<string>`. Feste Liste (**Vorschlag (Claude)**): `menu.create`, `menu.insert`, `menu.inspect`, `menu.addins`, `toolbar.create`, `toolbar.modify`, `toolbar.inspect`, `tree.body`. Ohne Angabe: `menu.addins` (wie heute). Unbekannte Plätze: `menu.addins` plus Protokoll-Hinweis.
- Das Hauptmenü (`app.rs` `menu_bar_measured` und Untermenüs) und die Werkzeugleiste des Modells bekommen an diesen Stellen einen Einhängepunkt; Plug-in-Befehle stehen am Ende der Gruppe, mit Trennlinie, Symbol des Plug-ins und seiner Beschriftung; bei mehreren Befehlen eines Plug-ins an einem Platz ein Untermenü mit dem Plug-in-Namen. Eingebaute Einträge bleiben unverändert (Test: Menü ohne Plug-ins gleich wie vorher).
- `tree.body`: im Kontextmenü eines Körpers im Baum; der Befehl bekommt die Kennung des Körpers (über `run-command-in`, siehe unten). Recht `model-read` nötig, sonst ausgegraut mit Hinweis.
- Grau und gesperrt, wo der Ort es verlangt (offene Skizze), wie eingebaute Befehle.

## Kontextmenü auf der Fläche (Lü16)

- Rechtsklick ohne laufendes Werkzeug: Das Programm ruft den neuen Export `context-menu(workspace, at: point, ids: list<u64>)` (Treffer unter dem Zeiger, ausgewählte zuerst). Das Plug-in antwortet mit `list<menu-item>`: Befehl (Befehls-Id), Trennlinie, Untermenü (verschachtelt bis Tiefe 3, höchstens 64 Einträge – **Vorschlag (Claude)**). Leere Liste: kein Menü.
- Die Wahl führt den Befehl über `run-command-in` mit Arbeitsbereich aus. Läuft ein Werkzeug, bleibt es wie bisher: Rechtsklick beendet es (`context`).
- Aufruf als `Ui` (200 ms), synchron; Größe roh begrenzt wie andere Listen (Etappe 3).

## Tooltips (Lü17)

- Ruht der Zeiger 500 ms (**Vorschlag (Claude)**, wie egui-Standard) über einem Element mit Kennung, ruft das Programm `tooltip(workspace, id) -> option<string>` (höchstens 1 KiB Text). Antwort je Kennung zwischengespeichert, bis das Element sich ändert (`upsert`/`remove`) oder der Bereich wechselt.
- Gilt auch für Baumknoten des Plug-ins (`tree-node.tooltip: option<string>` als Feld, kein Aufruf).

## Statuszeile (Lü20)

- `ui.message` bleibt; neu `ui.status(s: status)` mit Stufe (Info, Warnung, Fehler, Erfolg), Text-Schlüssel mit Argumenten, Ablaufzeit in Sekunden (0 = bis zur nächsten Meldung), optional ein Knopf (Beschriftung, Befehls-Id).
- Verlauf: die letzten 50 Meldungen (**Vorschlag (Claude)**) aller Plug-ins, über einen Klick auf die Statuszeile als Liste; Knöpfe im Verlauf bleiben bedienbar, solange das Plug-in läuft.
- Fortschritt: `ui.progress(key: string, label: string, fraction: option<f32>)` zeigt einen Balken mit Text (ohne Anteil: unbestimmter Balken), `ui.progress-done(key)` entfernt ihn. Mehrere Balken eines Plug-ins: der jüngste wird gezeigt, die Zahl daneben. Abbrechen kommt mit `job` in Etappe 5.
- Die bisherige Regel „nur die letzte Meldung je Bild“ fällt weg; die Statuszeile zeigt die jüngste, der Verlauf alle.

## Einstellungen (Lü24)

- `registration` bekommt `settings: option<dialog>` (die vorhandenen Dialogbausteine, ohne Vorschau und ohne „im Modell wählen“). Das Fenster Zusatzmodule zeigt beim Plug-in „Einstellungen …“, das diesen Dialog öffnet (mit `.dock_key`).
- Werte: `config.plugins[id].settings: BTreeMap<String, String>` (Feld-Id → Text, Zahlen als Text in mm/Grad). Beim Start in `host-info.settings`; `settings-get(key) -> option<string>` liest; nach OK ein Ereignis `on-settings(changed: list<string>)`. Unbekannte Felder bleiben in der Konfiguration erhalten (bytegleich beim Zurückschreiben, Konfigurationsregel).
- Grenzen: 200 Felder, je Wert 4 KiB, zusammen 64 KiB (**Vorschlag (Claude)**).

## Zwischenablage (Lü23)

- Schreiben: `clipboard.write-text(text)` jederzeit (höchstens 1 MiB).
- Lesen: nur über das Ereignis `on-paste(workspace, text)`, das kommt, wenn der Nutzer in einer Plug-in-Fläche oder einem Plug-in-Dialog Einfügen auslöst (Strg+V bzw. Befehl, über den vorhandenen Weg `keymap/clipboard_keys.rs`). Kein Lese-Aufruf. Ausschneiden und Kopieren kommen als Befehle mit fester Kennung `copy`/`cut` an das Plug-in, wenn es sie anmeldet (**Vorschlag (Claude)**: neue Ereignisse `on-copy(workspace)`, `on-cut(workspace)`).

## Umgebung (Lü12)

- `host-info` bekommt `theme: theme` (hell/dunkel), `unit: unit` (mm/Zoll), `decimal: string` (Dezimaltrenner der Sprache).
- Neuer Export `on-environment(e: environment)` mit allen drei plus Sprache; ausgelöst in `set_theme`, `set_length_unit`, `set_language` (`workspace.rs`) für jedes laufende Plug-in, höchstens einmal je Bild.

## Symbole (Lü46)

- Zu `icons/<name>.png` darf ein Paket `icons/<name>-dark.png` (dunkles Design) und `icons/<name>@2x.png` bzw. `icons/<name>-dark@2x.png` (ab `pixels_per_point` ≥ 1,5) mitliefern. Fehlt eine Fassung, gilt die nächstbeste. Grenzen je Datei wie heute (PNG, 256 KiB, 256×256; @2x bis 512×512). Kein SVG.
- Gilt für alle Stellen, an denen Plug-in-Symbole erscheinen (Baum, Leisten, Menüs, Umschalter).

## Arbeitsbereich in `run-command` (Lü15)

- Neuer Export `run-command-in(id: string, ctx: command-context)` mit `workspace: option<string>` und `target: option<u64>` (Körper-Kennung bei `tree.body`). 0.4-Plug-ins bekommen nur diesen Aufruf; 0.2/0.3 weiter `run-command(id)`.
- Alle vier Aufrufer (`canvas/window.rs`, `shell_panels.rs`, `plugins.rs` zweimal) und die neuen Plätze reichen den Kontext durch.

## Festlegungen nach der Prüfung (Vorschlag (Claude))

- **Nur 0.4:** Die neuen Exporte und Ereignisse (`context-menu`, `tooltip`, `on-environment`, `on-settings`, `on-paste`, `on-copy`, `on-cut`, `run-command-in`) gehen nur an 0.4-Plug-ins. 0.2/0.3 bekommen nichts Neues; ihre Befehle stehen wie bisher unter Zusatzmodule.
- **Keine neuen Rechte:** Menü, Tooltip, Status, Fortschritt, Einstellungen brauchen kein Recht. Schreiben in die Zwischenablage auch nicht, aber nur während eines Aufrufs, den der Nutzer ausgelöst hat (Befehl, Flächen-Ereignis, Dialog-Ereignis, `on-copy`/`on-cut`); sonst Fehler „nicht erlaubt“. `tree.body` braucht `model-read`.
- **Fehler und Zeit:** `context-menu` und `tooltip` sind `Ui`-Aufrufe (200 ms) mit den üblichen Regeln (Zeitüberschreitung oder Trap zählt als Fehler, nach drei Fehlern ist das Plug-in bis zum Neustart aus). Bei Fehler oder leerer Antwort erscheint kein Menü bzw. kein Tooltip; es wartet nichts im Bild darauf.
- **Kopieren/Ausschneiden:** als Ereignisse `on-copy(workspace)` und `on-cut(workspace)`, ausgelöst von den vorhandenen Tastenaktionen (Strg+C/X, belegbar), wenn die Plug-in-Fläche oder ein Plug-in-Dialog den Fokus hat, und von „Bearbeiten“ (siehe unten). Keine Befehle mit fester Kennung.
- **Einstellungen und Einheit:** Werte werden in mm/Grad gespeichert, der Dialog zeigt die Anzeigeeinheit; ein Einheitenwechsel ändert keine Werte und löst kein `on-settings` aus.
- **Tooltip-Zwischenspeicher:** wird auch bei `on-environment` (Sprache, Einheit, Design) geleert.
- **Plätze:** `menu.create`, `menu.insert`, `menu.inspect` sind die vorhandenen Menüs Erstellen, Einfügen, Prüfen; `toolbar.*` die vorhandenen Gruppen der Modell-Werkzeugleiste. Fehlt eine Gruppe in der Leiste, fällt der Platz auf das gleichnamige Menü zurück. Ohne Plug-in-Befehle entsteht nirgends ein neuer Eintrag oder eine Trennlinie (Test: Menü und Leiste ohne Plug-ins unverändert).
- **Platz `hidden`:** Ein Befehl mit `places = ["hidden"]` erscheint nirgends (weder Menü noch Tastenbelegung) und ist nur über Kontextmenü, Statusknopf und `run-command-in` erreichbar, wie in Fusion ein Befehl ohne Control. `hidden` zusammen mit einem anderen Platz weist die Anmeldung ab. Ältere Hosts gibt es für 0.4 nicht, 0.4 ist noch nicht ausgeliefert.
- **Plätze je Arbeitsbereich (Handtest 2026-11-27, F1/F2):** Ein Befehl mit `workspace: Some(ws)` erscheint an seinen Plätzen (Menüs, `tree.body`, Leisten) nur, solange `ws` der gezeigte Arbeitsbereich ist (Fusion: Menüs und Leisten gehören zum aktiven Arbeitsbereich). Befehle ohne `workspace` erscheinen überall; „Zusatzmodule“ und Tasten bleiben unverändert. Damit entfällt der doppelte, nicht unterscheidbare Eintrag (je einer aus Fläche A und B) und der wirkungslose Eintrag in „Konstruktion“.
- **Vorrang in der Statuszeile (Handtest F4, verfeinert T8):** Hinweise zu Wahlmodus, Skizze und Fehlern des Programms gehen vor. Ein reiner Info-Hinweis (`state.info`, etwa „Rückgängig: …“, „Wiederholen: …“) weicht einer jüngeren Plug-in-Meldung; es gewinnt die jüngste.
- **Ablauf und Zeiger (Handtest F3):** Liegt der Zeiger auf der Statuszeile und zeigt sie die Meldung, läuft die Meldung nicht ab (danach frühestens nach 1 s); ihr Knopf verschwindet nicht unter dem Zeiger.
- **Tooltip (Handtest F5):** nur, solange der Treffer unter dem Zeiger in diesem Bild genau das Element ist und der Zeiger frei auf der Fläche ruht; Klick, Verlassen, Überdeckung (Fenster, Menü, Feld), ein anderer Treffer und eine Änderung genau dieses Elements blenden aus und lassen neu warten; Änderungen anderer Elemente nicht (Fixrunde 2).
- **Bearbeiten-Menü (Handtest F6):** „Kopieren“, „Ausschneiden“, „Einfügen“ gelten auch für die gezeigte Fläche eines 0.4-Plug-ins (ohne Tastaturfokus) und führen `on-copy`/`on-cut`/`on-paste` aus; „Einfügen“ holt den Text mit `RequestPaste` (nur das erste `Event::Paste` danach, nicht beim Tippen). Strg+C/X/V gehen an die gezeigte Fläche eines 0.4-Plug-ins auch ohne ihren egui-Fokus, solange niemand tippt, kein Plug-in-Dialog und kein anderes Element den Fokus hat (Fixrunde 2); dasselbe Kriterium `plugin_canvas::clip_target` gilt für Tasten und Menü.
- **Konfiguration:** `settings` ist ein zusätzliches Feld in `config.json`, kein neues Dokumentformat. Der bekannte Punkt „`config.json` verliert unbekannte Felder“ (offene-punkte) darf die Plug-in-Einstellungen nicht treffen: Test, dass sie ein Schreiben durch eine ältere Feldliste überstehen, soweit der Code das zulässt; sonst Vermerk.

## Beispiel und Tests

- `beispiel-flaeche` wird 0.4: Kontextmenü (Löschen, Untermenü „Ebene“), Tooltip mit Maßen, Einstellung „Gitterweite“, Statusmeldung mit Knopf „Rückgängig“, Befehl „Rechteck“ zusätzlich unter `menu.create`. `beispiel-hallo` bleibt 0.2.0.
- `test-faelle` deckt Grenzen ab (Riesenmenü, Riesentooltip, zu viele Einstellungen, Einfügen ohne Fläche).

## Nicht-Ziele

Hintergrund-Aufgaben und Abbrechen (Etappe 5), Seitenleisten und Tabellen, Eingabefelder auf der Fläche, SVG-Symbole, Kontextmenü im 3D-Bild oder in der Skizze (dort bleibt Rechtsklick Abbrechen), neue Plätze außerhalb der Liste.

## Rahmen

Wie Etappe 3: Kommentare deutsch, `tr!`/`msg!` (de/en), jede Taste belegbar, neue Dialoge mit `dock_key`, ein Befehl = ein Rückgängig-Schritt, kein neues Dateiformat, Windows und Ubuntu voll prüfen, kein CI, Handtest nur nach Dennis' Go, Merge auf „bitte mergen“, kein Push.

## Dem Builder überlassen

Genaue WIT-Namen und Typen, Aufbau der Einhängepunkte im Menü, Darstellung des Verlaufs, Teststruktur, Reihenfolge der Tasks.
