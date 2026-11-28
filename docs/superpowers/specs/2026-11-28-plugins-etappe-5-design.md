# Plug-ins Etappe 5: Rechnen und Daten – Design

Stand 2026-11-28. Zweig `feature/plugins-etappe-5` (Worktree `D:\Testumgebung\PlanoraCAD-plugins-5`) ab master `517c0f48`. Teil des Vorhabens [Schnittstelle 1.0](2026-11-26-plugin-schnittstelle-1-0-design.md); Lücken-Kennungen aus der [Bedarfsanalyse](2026-11-26-plugin-bedarfsanalyse.md). Mit **Vorschlag (Claude)** markierte Festlegungen sind Claudes Entscheidung; alles andere hat Dennis entschieden.

## Warum

Kleinere Plug-ins sollen lange rechnen können, ohne das Programm anzuhalten, große Dateien lesen und schreiben, eigene Daten ablegen und ihre Änderungen sauber als Rückgängig-Schritte einbringen – auch wenn ein Ergebnis erst später ankommt. Danach soll für solche Plug-ins in diesem Bereich keine Programmänderung mehr nötig sein.

## Entscheidungen von Dennis

1. **Hintergrund-Aufgaben wie Weg A (2026-11-28):** Der Nutzer arbeitet weiter; Fortschritt und „Abbrechen“ stehen in der Statuszeile (wie Fusion beim Berechnen von Werkzeugwegen). Hat sich das Dokument inzwischen geändert, wird das Ergebnis verworfen, das Plug-in rechnet neu.
2. **Keine Abwärtskompatibilität bis 1.0 (2026-11-28):** Ältere Plug-ins müssen erst nach der Freigabe von 1.0 weiter laden. **Weg 1:** Es gibt nur noch einen Vertrag, `planora:plugin@0.5.0`; 0.2 bis 0.4 und die Umwandlungen kommen heraus.
3. Aus dem Vorhaben (2026-11-26, „Ja, alles“): Datum und Uhrzeit auf die Sekunde gerundet, ohne Recht; Speicher ein Budget je Plug-in, höchstens 4 GB; eigener Datenordner ohne Rückfrage, mit Obergrenze und Anzeige in der Verwaltung; ein Job-Ergebnis ist ein eigener Rückgängig-Schritt, ein Ergebnis zu einem alten Stand wird verworfen und neu gerechnet.
4. Die Leistungs-Probe mit 10 000 Bauteilen entfällt (sie galt dem Elektronik-Plug-in, das jetzt fest ins Programm kommt). **Vorschlag (Claude)**, Dennis hat nicht widersprochen.

## Gelungen ist Etappe 5, wenn

- ein Befehl eine Hintergrund-Aufgabe startet, der Nutzer währenddessen weiter zeichnen kann (kein Ruckeln), die Statuszeile Fortschritt und „Abbrechen“ zeigt und das Ergebnis als **ein** Rückgängig-Schritt mit Text samt Werten ankommt („Raster füllen: 400 Rechtecke“);
- „Abbrechen“ die Aufgabe beendet und nichts im Dokument hinterlässt;
- eine Aufgabe, deren Dokument sich inzwischen geändert hat, als „veraltet“ zurückkommt und nichts schreibt;
- eine abstürzende Aufgabe (Panik, Speicher voll) das Plug-in nicht stoppt und nicht als Ausfall zählt;
- ein Plug-in eine Datei über 64 MiB stückweise liest und eine große Datei stückweise schreibt, ohne dass eine halbe Datei am Ziel stehen bleibt;
- ein Plug-in Dateien in seinem Datenordner ablegt, die einen Neustart überstehen, und die Verwaltung Belegung und „Zwischenspeicher leeren“ zeigt;
- ein Schritt über mehrere Aufrufe (Beispiel: Ziehen mit Zwischenständen) **ein** Rückgängig-Schritt wird und bei Strg+Z, Tab-Wechsel oder Skizze öffnen sauber verworfen wird;
- nach „Neu starten“ eines ausgefallenen Plug-ins das Ereignis „wiederhergestellt“ ankommt und das Beispiel seinen Zustand aus dem Dokument neu aufbaut;
- das Plug-in Datum und Uhrzeit auf die Sekunde kennt;
- `beispiel-flaeche`, `beispiel-hallo` und `test-faelle` als 0.5 laufen und ein 0.4-Plug-in mit klarer Meldung abgelehnt wird.

**Fehlschlag wäre:** Das Programm ruckelt oder friert, solange eine Aufgabe rechnet; ein altes Ergebnis landet in einem geänderten Dokument; ein offener Schritt überlebt Strg+Z; ein Absturz einer Aufgabe reißt das Plug-in mit; ein Plug-in kommt aus seinem Datenordner heraus; eine abgebrochene Schreibaktion hinterlässt eine halbe Datei am Ziel; eingebaute Bedienung ändert sich.

## Vertrag: API 0.5, nur noch eine Fassung

- WIT `planora:plugin@0.5.0` liegt in `crates/planora-plugin-api/wit/` (ersetzt die 0.2-Datei dort); `wit-0.3/` und `wit-0.4/` werden gelöscht. `API_VERSION = "0.5"`, `SUPPORTED_APIS = ["0.5"]`.
- Im Host fallen weg: `compat.rs`, `compat_0_3.rs`, die Blöcke `v0_2`/`v0_3` in `bindings.rs`, `ApiVersion`/`Welt` mit ihren Zweigen in `runtime.rs`, `RawFieldKind02` in `raw.rs`; in der App die Sonderregel `has_clipboard` für 0.2/0.3.
- Aufgeräumt wird, was nur der Verträglichkeit diente: Der nie gerufene Export `run-command` entfällt, Befehle kommen nur über `run-command-in` (**Vorschlag (Claude)**). Sonst bleibt der Inhalt von 0.4 gleich; 0.5 fügt das Folgende hinzu.
- Ein Plug-in mit anderem `api` lädt nicht. Die Verwaltung zeigt: „Dieses Plug-in ist für die Schnittstelle 0.4 gebaut; PlanoraCAD braucht 0.5. Bitte eine neue Fassung des Plug-ins installieren.“ (de/en). Der Katalog zeigt solche Einträge mit derselben Meldung statt „Installieren“.
- `beispiel-hallo`, `beispiel-flaeche` und `test-faelle` werden auf 0.5 umgestellt und neu gepackt; `tests/data/beispiel-flaeche-0-3.pcplugin` und die Tests, die nur 0.2/0.3 prüfen, entfallen.
- Die Session „PlanoraCAD Plugin-Pläne“ bekommt Bescheid: Das Hallo-Plug-in im Katalog (Vertrag 0.2) muss vor der nächsten Veröffentlichung des Programms auf 0.5 neu gebaut werden.

## Hintergrund-Aufgaben (Lü01)

- **Starten** (neues Interface `job`, nur in schreibenden Aufrufen): `job.start(kind: string, input: list<u8>, label-key: string, label-args: list<tuple<string,string>>, watch: watch) -> result<job-id, string>`. `kind` wählt im Plug-in, was gerechnet wird; `input` höchstens 64 MiB; `label-key` mit Argumenten ist der Text in der Statuszeile. `watch` siehe „Dokument-Kennung und Stand“.
- **Ausführen:** Das Programm erzeugt aus dem schon übersetzten Modul eine **eigene Instanz** in einem **eigenen Faden** und ruft dort den neuen Export `run-job(kind, input) -> result<list<u8>, string>` (Ergebnis höchstens 64 MiB). Die Job-Instanz bekommt kein `init`.
- **Was eine Job-Instanz darf:** `log`, `i18n`, `job-ctx` (unten), `files` nur lesend (Griffe des Plug-ins), `data` (Datenordner, lesen und schreiben), Uhr. Alles andere (`ui`, `document`, `canvas`, `model`, `net`, `folder`, `clipboard`, `settings`, `rights`, `job.start`) liefert den Fehler `not-in-job` bzw. wird ignoriert und protokolliert, wenn die Funktion kein Ergebnis hat. Die Job-Instanz sieht das Dokument nicht; was sie braucht, steckt in `input`.
- **Im Job:** `job-ctx.progress(fraction: option<f32>)` setzt den Balken; `job-ctx.cancelled() -> bool` fragt ab, ob abgebrochen wurde.
- **Keine 5-s-Grenze** für `run-job`. Abbrechen: Das Programm setzt das Merkmal; ist der Job nach 2 s nicht zurück, beendet das Programm die Instanz hart (Epoch-Frist auf jetzt) – **Vorschlag (Claude)**.
- **Höchstens 4 Jobs gleichzeitig** je Plug-in; weitere warten in einer Schlange (höchstens 16 je Plug-in, sonst Fehler `too-many-jobs` beim Start) – **Vorschlag (Claude)** für die Schlange.
- **Ergebnis:** Im Hauptfaden ruft das Programm den neuen Export `on-job(id: job-id, outcome: job-outcome)` mit `variant job-outcome { done(list<u8>), failed(string), cancelled, crashed(string), stale }`. `on-job` ist ein schreibender Aufruf (Grenzen wie ein Befehl): Das Plug-in legt sein Ergebnis mit `document.begin`/`commit` als **eigenen Rückgängig-Schritt** ab.
- **Absturz eines Jobs** (Falle, Speicher voll, harter Abbruch) ist **kein Ausfall** des Plug-ins: Ergebnis `crashed` mit Grund, das Plug-in läuft weiter.
- **Ende des Plug-ins** (Ausfall, Neu starten, Abschalten, Entfernen, Programmende): alle Jobs werden hart beendet; ein neues `on-job` gibt es für sie nicht.
- **Statuszeile:** Jeder laufende Job zeigt einen Balken mit seinem Text (Weg wie `ui.progress` aus Etappe 4: der jüngste Balken, die Zahl daneben) und einen Knopf „Abbrechen“ (neue `StatusAction`), der den gezeigten Job abbricht. Wartende Jobs zählen in der Zahl mit. Der Balken verschwindet mit dem Ende des Jobs.

## Speicherbudget (Frage 6, offen aus Etappe 3)

- `memory-mb` im Manifest: Standard 512, **höchstens 4096**. Das Budget gilt für **Hauptinstanz und alle Job-Instanzen zusammen** (ein gemeinsamer Zähler über alle `Store`s des Plug-ins).
- Will die Hauptinstanz über das Budget, ist das wie heute ein Ausfall; will ein Job darüber, endet nur der Job (`crashed`, Grund „Speicher voll“).
- **Texte und Bildpfade auf der Fläche** zählen künftig mit: je Arbeitsbereich und Tab höchstens 64 MiB Text- und Pfad-Bytes zusammen; darüber lehnt `canvas.upsert` mit `too-much-text` ab – **Vorschlag (Claude)** für die Zahl. Das schließt die Lücke aus Etappe 3 (bisher bis etwa 4 GB möglich).

## Dateien stückweise (Lü03)

- **Lesen:** `files.size(h) -> result<u64, string>`, `files.read-at(h, offset: u64, len: u32) -> result<list<u8>, string>` (höchstens 64 MiB je Aufruf; am Dateiende kürzer, danach leer). `files.read` bleibt für ganze Dateien bis 64 MiB.
- **Schreiben in Stücken:** `files.append(h, bytes) -> result<_, string>` schreibt an eine **Zwischendatei** neben dem Ziel; `files.finish(h) -> result<_, string>` ersetzt das Ziel atomar (Umbenennen). Bis `finish` bleibt das Ziel unverändert; endet die Instanz vorher oder ruft das Plug-in `files.abort(h)`, wird die Zwischendatei gelöscht. Nur für Griffe aus „Speichern“. Größte Datei 16 GiB – **Vorschlag (Claude)**. `files.write` bleibt (ganze Datei, atomar).
- **Ordner** (`folder`, Recht `fs-folder` wie bisher) bekommt dieselben Funktionen mit relativem Pfad: `size`, `read-at`, `append`, `finish`, `abort`.

## Eigener Datenordner (Lü04)

- Neues Interface `data`, **ohne Recht und ohne Rückfrage**, mit zwei Bereichen `enum area { data, cache }`: `%list(a, rel)`, `size(a, rel)`, `read(a, rel)`, `read-at(a, rel, offset, len)`, `write(a, rel, bytes)` (atomar), `append`/`finish`/`abort` wie oben, `remove(a, rel)`, `usage() -> u64`.
- Ort: neben den Plug-ins im Profil, `…\PlanoraCAD\plugin-data\<plugin-id>\data` und `…\cache` (Windows Roaming bzw. das entsprechende Verzeichnis unter Linux, wie `places.rs` es für Plug-ins festlegt) – **Vorschlag (Claude)**. Pfade werden geprüft wie beim `folder` (kein `..`, keine Verknüpfungen, kein Ausbruch).
- **Obergrenze:** Manifest `data-mb`, Standard 1024, höchstens 16384, für beide Bereiche zusammen – **Vorschlag (Claude)**. Darüber schlägt das Schreiben mit `data-full` fehl.
- **Verwaltung:** In den Details des Plug-ins stehen „Daten: 12 MB · Zwischenspeicher: 300 MB“ (im Hintergrund gezählt, nicht je Bild) und der Knopf „Zwischenspeicher leeren“. Leeren während das Plug-in läuft ist erlaubt; das Plug-in muss mit fehlenden Cache-Dateien rechnen.
- **Entfernen** des Plug-ins löscht Daten und Zwischenspeicher mit; ein **Update** behält beides – **Vorschlag (Claude)**.
- Alle Schreibvorgänge sind atomar (Zwischendatei und Umbenennen); das ist zugleich der Teil „atomares Schreiben“ aus Lü48.

## Rückgängig über mehrere Aufrufe (Lü40)

- **Schritt-Text mit Werten:** `document.begin(label-key, args: list<tuple<string,string>>)`; der Text kommt aus den Sprachdateien des Plug-ins mit Argumenten wie bei `i18n.text`.
- **Langer Schritt:** `document.begin-long(label-key, args) -> result<_, string>` öffnet einen Schritt, der über das Ende des Aufrufs hinaus offen bleibt. In späteren schreibenden Aufrufen (Befehl, Fläche, Dialog, `on-job`) wirken `set`/`remove` auf ihn, `commit` beendet ihn als **einen** Rückgängig-Schritt, `rollback` verwirft ihn. `document.get` liefert innerhalb des Plug-ins den Stand mit den offenen Änderungen.
- **Abbruchregel** (**Vorschlag (Claude)**, angelehnt an Fusion, wo Strg+Z einen offenen Befehl abbricht): Ein offener langer Schritt wird **verworfen**, wenn der Nutzer Rückgängig oder Wiederholen auslöst, das Tab wechselt oder schließt, eine Skizze öffnet oder das Dokument neu lädt; das Plug-in bekommt dann `document-event::step-cancelled`. Endet das Plug-in (Ausfall, Neu starten, Abschalten, Update, Entfernen), wird der Schritt ebenfalls verworfen, die alte Instanz bekommt aber nichts mehr (siehe Festlegung 4).
- Speichern während eines offenen Schritts speichert den Stand ohne ihn (die offenen Änderungen liegen noch nicht im Dokument).
- Je Plug-in höchstens ein offener Schritt; `begin`/`begin-long` bei offenem Schritt schlägt mit `transaction-open` fehl.

## Dokument-Kennung und Stand (Lü41)

- `document.state() -> option<doc-state>` mit `record doc-state { doc: u64, section: u64, model: u64 }`: `doc` kennzeichnet das Dokument (das Tab) für diese Sitzung; `section` zählt jede Änderung am Abschnitt des Plug-ins (Commit, Rückgängig, Wiederholen, Laden); `model` zählt jede Änderung am Dokument überhaupt. Die Zahlen gelten nur in dieser Sitzung – **Vorschlag (Claude)**.
- `job.start(…, watch)` mit `enum watch { none, section, document }` merkt sich den Stand beim Start. Ist beim Ende das beobachtete Dokument nicht mehr aktiv oder der beobachtete Zähler weitergelaufen, bekommt das Plug-in `stale` statt `done`; das Programm schreibt nichts. Das Beispiel startet die Aufgabe dann neu (Dennis' Entscheidung „verwerfen und neu rechnen“). Bei `none` bekommt es immer `done`.

## Wiederaufnahme nach Absturz (Lü48)

- `document-event` bekommt `recovered`: Nach „Neu starten“ eines ausgefallenen Plug-ins ruft das Programm nach `init` `on-document(recovered)`, wenn ein Dokument offen ist. Das Plug-in baut Werkzeug-, Leisten- und Flächenzustand aus seinem Abschnitt (und seinem Datenordner) neu auf.
- Offene lange Schritte und Jobs der alten Instanz sind verworfen (siehe oben); das Dokument selbst ist unberührt, wie heute.
- Autosave mit Teilen (Lü02) ist nicht Teil der Etappe (Elektronik).

## Datum und Uhrzeit (Lü06)

- Die WASI-Wanduhr liefert die echte Zeit in **ganzen Sekunden** (UTC), Auflösung 1 s, in Haupt- und Job-Instanzen; kein Recht. Die Monotonuhr bleibt auf 1 ms gerundet.
- Die Zeitzone erfährt das Plug-in nicht; Zeitstempel sind UTC – **Vorschlag (Claude)**.

## Festlegungen nach der Prüfung (Vorschlag (Claude))

1. **`on-job` und offener langer Schritt:** Solange das Plug-in einen langen Schritt offen hat, wartet jedes `on-job` (gleich welches Ergebnis), bis der Schritt mit `commit` oder `rollback` endet. Ein Job-Ergebnis mischt sich nie in einen offenen Schritt.
2. **„Veraltet“ wird bei der Zustellung geprüft,** unmittelbar vor dem Aufruf von `on-job`, nicht beim Ende des Jobs. „Nicht mehr aktiv“ heißt: Das Dokument des Jobs ist in diesem Moment nicht das aktive Tab. Wechselt der Nutzer weg und kommt vor der Zustellung zurück, ist das Ergebnis nicht veraltet, solange der Zähler gleich blieb. `watch` ungleich `none` ohne offenes Dokument: `job.start` schlägt mit `no-document` fehl.
3. **Zähler:** `section` zählt jede Änderung am eigenen Abschnitt, auch die eigenen Commits des Plug-ins; `model` zählt jede Änderung am Dokument, auch die des Plug-ins. Ein Tab-Wechsel zählt nicht; „Laden“ heißt Öffnen oder Neuladen einer Datei. Das Beispiel startet bei `stale` höchstens dreimal neu und meldet dann „Ergebnis veraltet“ in der Statuszeile.
4. **Update, Abschalten, Entfernen** zählen als Ende des Plug-ins: Jobs enden hart, ein offener langer Schritt wird verworfen; die alte Instanz bekommt nichts mehr, die neue nur `init`. `recovered` gibt es nur nach „Neu starten“ eines ausgefallenen Plug-ins.
5. **Datenordner und Zwischendateien:** `data-mb` wird bei jedem `write` und jedem `append` geprüft, Zwischendateien zählen mit (auch in `usage()`). Zwischendateien tragen einen festen Namenszusatz (`.planora-part`); beim Start des Plug-ins löscht das Programm übrig gebliebene im Datenordner. Neben fremden Zielen (`files`, `folder`) kann nach einem harten Programmabsturz eine `.planora-part`-Datei liegen bleiben; das Ziel selbst bleibt heil. Das nächste `append` auf dasselbe Ziel überschreibt sie.
6. **Job-Instanz:** dasselbe Modul, eigene Instanz mit frischem Speicher (keine gemeinsamen statischen Daten); was die Instanz braucht, kommt über `input`. Dateigriffe gehören dem Plug-in und gelten auch im Job (nur lesen).
7. **Abbrechen mit mehreren Jobs:** Der Knopf bricht den gezeigten (jüngsten) Job ab; danach zeigt die Statuszeile den nächsten. Kein Knopf „Alle abbrechen“.
8. **Speicher:** `memory-mb` über 4096 ist ein Fehler im Manifest (das Plug-in lädt nicht), wie heute über 2048. Der gemeinsame Zähler belastet jeden Speicher von Anfang an, auch den Anfangsspeicher einer Instanz. Reicht das Budget schon beim Anlegen einer Job-Instanz nicht, endet der Job mit `crashed` („Speicher voll“).
9. **Ältere Plug-ins** erkennt das Programm am Feld `api` im Manifest. Schon installierte bleiben in der Verwaltung sichtbar, sind aus und zeigen die Meldung; nichts stürzt ab. Der Katalog zeigt die Meldung statt „Installieren“.

## Beispiel und Tests

- **`beispiel-flaeche`** (0.5) zeigt: Befehl „Raster füllen“ startet einen Job, der viele Rechtecke langsam berechnet (Fortschritt, Abbrechen), das Ergebnis als ein Schritt „Raster füllen: N Rechtecke“; `watch = section` mit Neustart bei `stale`; Ziehen eines Rechtecks als langer Schritt mit Zwischenständen; „Rechtecke importieren“ liest eine Textdatei stückweise; „Rechtecke exportieren“ schreibt stückweise; die zuletzt benutzte Gitterweite und eine Vorschau-Zwischenspeicherdatei liegen im Datenordner; nach `recovered` baut es seine Auswahl neu auf; Datum und Uhrzeit stehen im Export-Kopf.
- **`test-faelle`** bekommt Fälle für: Job-Absturz, Job über dem Speicherbudget, harter Abbruch, Ausbruch aus dem Datenordner, `finish` ohne `append`, Instanzende mit offener Zwischendatei, langer Schritt über Strg+Z.
- Tests in Host und App für jede Regel oben; die Messtests der Fläche dürfen sich nicht verschlechtern, solange ein Job rechnet.

## Nicht-Ziele

Leistungs-Probe mit 10 000 Bauteilen und endgültige Grenzen aus Lü07; Teile im Abschnitt und Autosave mit Teilen (Lü02); mehrere freigegebene Ordner (Lü05); Zeitzone; Kommunikation zwischen Plug-ins; Abwärtskompatibilität mit 0.2–0.4; `model-write` (Etappe 6).

## Rahmen

Deutsch, Texte über `tr!`/`msg!` (de/en), jede Taste belegbar, wie Fusion, kein neues Dateiformat (der Abschnitt bleibt, wie er ist), Kommentare deutsch, Lizenzen mit `cargo deny`, kein CI, kein Push. Vorgehen wie Etappe 4: Plan, Subagent-driven, Gesamtprüfung, Windows und Ubuntu voll prüfen, Handtest nach Dennis' Go, Merge auf „bitte mergen“. Doku: `docs/plugins/entwickler.md` (nur noch 0.5), `docs/plug-ins.md`, `CHANGELOG.md`, `offene-punkte.md`.

## Dem Builder überlassen

Wie der gemeinsame Speicherzähler über mehrere `Store`s gebaut wird; wie die Job-Fäden verwaltet werden (Faden je Job oder kleiner Pool mit 4 Plätzen); wo die Zwischendateien für `append` liegen (neben dem Ziel, damit das Umbenennen atomar bleibt); wie die Belegung des Datenordners im Hintergrund gezählt und zwischengespeichert wird; die genauen Fehlertexte und Schlüsselnamen.
