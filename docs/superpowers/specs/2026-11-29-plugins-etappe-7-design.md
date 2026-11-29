# Plug-ins Etappe 7 – Entwicklerwerkzeuge und 1.0 (Design)

Stand 2026-11-29. Zweig `feature/plugins-etappe-7` ab master `85f13ae0`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-7`. Baut auf dem [1.0-Design](2026-11-26-plugin-schnittstelle-1-0-design.md) (Etappe 7: Lü37, Lü51, Lü52, Beispiel-Plug-in, Einfrieren) und Etappe 6 (Schnittstelle 0.6) auf. Mit **Vorschlag (Claude)** markierte Festlegungen sind Claudes Entscheidung; alles andere hat Dennis entschieden.

## Warum

Die Schnittstelle ist mit 0.6 vollständig genug für typische Fusion-Add-ins. Damit **Fremde** – nicht nur Dennis – Plug-ins bauen, brauchen sie Werkzeuge, die ohne den Quellcode von PlanoraCAD auskommen: anlegen, bauen, testen, packen, in der App ausprobieren, Abstürze verstehen. Danach friert die Schnittstelle als `planora:plugin@1.0.0` ein; ab dem ersten Release mit 1.0 müssen 1.0-Plug-ins dauerhaft weiter laden.

## Entscheidungen von Dennis (2026-11-29)

1. **Zielgruppe:** vor allem Fremde, die PlanoraCAD nicht selbst bauen.
2. **Sprache:** nur Rust. Andere Sprachen (z. B. Python über `componentize-py`) sind nach 1.0 als eigenes SDK möglich, ohne Vertragsänderung; die Doku nennt das in einem Satz.
3. **Verteilung wie in Rust üblich (Weg 2):** SDK-Crate und Cargo-Befehl auf crates.io. Etappe 7 macht beides veröffentlichungsfertig; bis zum Release bindet man sie per Git-Tag ein. Das Veröffentlichen auf crates.io macht Dennis mit seinem Konto beim Release, nie Claude.
4. Aus Etappe 5: 0.x-Plug-ins müssen nach 1.0 nicht laden (0.x wurde nie ausgeliefert); ab dem Release gilt die Versionsregel verbindlich.
5. **Lizenz des Paket- und Manifest-Codes (Weg B):** Der Code bleibt GPL-3.0. Er zieht in eine eigene Crate `planora-plugin-package` (GPL-3.0), und `cargo-planora` steht damit ebenfalls unter GPL-3.0. Nur das SDK `planora-plugin`, das in jedes Plug-in gelinkt wird, steht unter einer freizügigen Lizenz. Verworfen: Umlizenzieren nach `MIT OR Apache-2.0` (gibt den Formatleser frei) und eine Kopie in `cargo-planora` (zwei Fassungen laufen auseinander).
6. **WIT-Datei und Byteformat der Zeichenfläche** stehen künftig unter `MIT OR Apache-2.0`, weil jedes Plug-in sie über das SDK enthält. Das Byteformat wird eine eigene Crate `planora-plugin-draw` in `sdk/`, die SDK und Programm benutzen; die WIT liegt einmal unter `sdk/planora-plugin/wit/`.

Verworfen: alles nur im Repo und in der App (Git-Abhängigkeit unüblich, Packen nur mit installiertem PlanoraCAD) und ein SDK-ZIP je Release (Updates von Hand).

## Gelungen ist Etappe 7, wenn

- ein Fremder mit nur Rust und `cargo install cargo-planora` ein Plug-in anlegt, baut, testet und packt – ohne PlanoraCAD-Quellcode, auf Windows und Ubuntu, auch auf einem Build-Server ohne PlanoraCAD;
- er es in der App im **Entwicklermodus** aus seinem Ordner lädt, nach dem Neubauen neu lädt und sein Protokoll sieht – wie „Skripts und Add-Ins“ in Fusion;
- ein Absturz im Entwicklermodus einen Stacktrace mit Funktionsnamen ins Protokoll schreibt;
- die Verwaltung die Lizenzen der Bibliotheken eines Plug-ins zeigt;
- **ein** Beispiel-Plug-in, gebaut mit SDK und `cargo-planora`, alles aus „Gelungen“ des 1.0-Designs zeigt;
- WIT `planora:plugin@1.0.0` gilt, die Doku „Stand 1.0“ sagt und die Versionsregel verbindlich ist.

**Fehlschlag wäre:** Ein Autor braucht doch den PlanoraCAD-Quellcode oder eine Programmänderung; der Test-Host verhält sich in einem Punkt anders als das Programm, ohne dass die Doku es sagt; 1.0 friert mit einem bekannten Mangel ein, der nur mit 2.0 zu beheben wäre.

## Umfang

### 1. SDK-Crate `planora-plugin` (neu, `sdk/planora-plugin`)

- Bringt die WIT-Datei mit und erzeugt die Anbindungen (`wit-bindgen`) – Autoren schreiben kein `wit_bindgen::generate!` mehr.
- Dünne, idiomatische Rust-Hülle über den Importen: Fehler als `Result`, Texte über einen `tr!`-artigen Helfer für die Sprachdateien des Plug-ins, Makro `planora_plugin::export!(MeinTyp)`. **Vorschlag (Claude):** Die Hülle verbirgt nichts – jeder WIT-Aufruf bleibt erreichbar (`planora_plugin::raw`), damit 1.0-Funktionen nie auf eine SDK-Version warten.
- Versionsnummer des Crates = Schnittstellen-Version (`1.0.x`); `1.1` kommt mit Schnittstelle 1.1.
- Lizenz: **Vorschlag (Claude):** `MIT OR Apache-2.0` für das SDK, damit Plug-ins jede GPL-verträgliche Lizenz wählen können (heute nur Hinweis, kein Verbot). Das SDK hängt deshalb von **keiner** GPL-Crate ab, auch nicht mit dem Feature `test-host`. `cargo-planora` und `planora-plugin-package` stehen unter GPL-3.0 (Entscheidung 5), ebenso das Programm. Ein Werkzeug unter GPL zu benutzen macht ein Plug-in nicht GPL; die Doku sagt das in einem Satz.
- Liegt im PlanoraCAD-Repo, aber **außerhalb** des Programm-Workspace (eigener Workspace `sdk/`), damit es nicht von Programm-Crates abhängt und allein auf crates.io gehen kann.

### 2. Test-Host für `cargo test` (Lü37)

**Vorschlag (Claude):** Ein **nachgebauter Host im SDK** (Feature `test-host`), kein eingebettetes PlanoraCAD. Beim Bauen für den eigenen Rechner (nicht `wasm32-wasip2`) gehen die SDK-Aufrufe an einen Host im Speicher:

- Er hält Dialoge, Statuszeile, Einstellungen, Daten- und Dateiordner (temporär), Zwischenablage, Rechte (vom Test gesetzt), Jobs (laufen sofort im selben Faden), Schritte mit Rückgängig, und Körper **als Bauanleitung** mit Besitz, Eigenschaften und Prüfungen wie im Programm (gleiche Grenzen, gleiche Fehlerkennungen).
- Geometrie rechnet er nicht: `distance`, `interference`, `bodies()`-Hüllen und Profile setzt der Test vorab (`TestHost::set_distance(…)` usw.).
- Der Test steuert wie der Nutzer: Befehl ausführen, Dialogfeld setzen, OK drücken, Körper wählen, Doppelklick auf einen Körper, Ereignisse senden – und prüft danach, was das Plug-in getan hat.

Warum nicht das echte Programm: Der Host hängt an Kern, Dokument und Rendering; alles auf crates.io zu bringen wäre riesig, und Tests würden langsam. **Ausgleich:** `cargo planora check` (unten) lädt das gebaute `.wasm` und prüft Manifest, Exporte und Importe gegen den 1.0-Vertrag; ein Gleichheitstest im PlanoraCAD-Repo hält Grenzen und Fehlerkennungen von Test-Host und Programm gleich. Was der Test-Host nicht nachbildet, steht in der Doku.

### 3. Cargo-Befehl `cargo-planora`

- `cargo planora new <name>`: legt ein Plug-in aus der Vorlage an (Cargo.toml mit `planora-plugin`, `plugin.toml`, `languages/de.ftl`+`en.ftl`, `icons/`, ein Befehl mit Dialog, ein Test mit dem Test-Host).
- `cargo planora build [--release]`: baut für `wasm32-wasip2` (Ziel bei Bedarf mit Hinweis auf `rustup target add`) und legt den **Entwicklerordner** `target/planora/<id>/` an (Manifest, `.wasm`, Sprachen, Symbole, Lizenzliste) – genau so, wie das Programm ein installiertes Plug-in ausgepackt hält.
- `cargo planora pack`: baut im Release und packt `<id>-<version>.pcplugin`; schreibt die Lizenzliste (unten) hinein.
- `cargo planora check`: prüft Manifest, Pflichtfelder, Sprachdateien (jeder benutzte Schlüssel in de und en), Symbole, Paketgrenzen, API-Version und die Komponente gegen den 1.0-Vertrag.
- Paket- und Manifestlogik ziehen aus `planora-plugin-host` in die Crate `planora-plugin-package` (GPL-3.0, Entscheidung 5) um: Manifest, Paket, Lizenzprüfung. **Vorschlag (Claude):** Sie liegt im Workspace `sdk/`, weil `cargo-planora` auf crates.io nur von Crates auf crates.io abhängen darf; sie geht beim Release mit auf crates.io. Sie benutzt kein `planora-i18n`: Fehler kommen als feste Kennungen mit Werten zurück, das Programm übersetzt sie mit `tr!`, `cargo-planora` mit seiner eigenen Texttabelle. Host und `cargo-planora` benutzen dieselbe Crate. Das interne `examples/pack.rs` und `tools/build-plugins.*` stellen auf `cargo-planora` um.

### 4. Entwicklermodus in der App (Lü37)

Wie „Skripts und Add-Ins“ in Fusion, im Fenster **Zusatzmodule**:

- Schalter **Entwicklermodus** in den Einstellungen (Abschnitt Plug-ins), aus als Vorgabe.
- Im Entwicklermodus: **„Aus Ordner laden…“** wählt einen Entwicklerordner (`target/planora/<id>/`) oder den Crate-Ordner (dann der neueste Entwicklerordner darin). Das Plug-in steht mit Kennzeichen „Entwicklung“ in der Liste und bleibt über Neustarts gemerkt (nur der Pfad, nichts wird kopiert).
- **„Neu laden“** je Plug-in, dazu **automatisch neu laden**, wenn sich das `.wasm` ändert (abschaltbar). Neu laden = Instanz beenden, neu starten, Befehle neu registrieren; offene Dialoge des Plug-ins schließen sich. Ein laufender Schritt wird wie beim Entfernen behandelt.
- **Protokoll** je Plug-in: ein Fenster mit allem, was das Plug-in über `log.write` schreibt, seinen Fehlern, Rechte-Entscheidungen, Zeitüberschreitungen und Abstürzen, mit Zeit und Stufe; filtern, leeren, kopieren. Auch ohne Entwicklermodus über die Verwaltung erreichbar (dann ohne Stacktrace).
- Ein Plug-in im Entwicklermodus darf dieselbe `id` haben wie ein installiertes; das Entwicklungs-Plug-in gewinnt, solange es geladen ist.
- Neue Tasten (Neu laden) sind in den Einstellungen belegbar.

### 5. Absturz-Diagnose (Lü52)

- Im Entwicklermodus übersetzt der Host Wasm-Traps mit Debug-Infos (DWARF, `cargo planora build` baut sie mit) zu einem **Stacktrace mit Funktionsnamen, Datei und Zeile** und schreibt ihn ins Protokoll und in die Logdatei.
- Ohne Entwicklermodus bleibt es bei der heutigen kurzen Meldung (schnell, keine Debug-Infos nötig).
- Eine Rust-Panik im Plug-in zeigt ihre Meldung (Panik-Hook im SDK schreibt sie über `log.write`, bevor die Instanz endet).

### 6. Lizenzhinweise (Lü51)

- `cargo planora pack` sammelt die Lizenzen **aller** Rust-Abhängigkeiten des Plug-ins (aus `cargo metadata`) samt Lizenztexten, soweit die Crates sie mitbringen, in `licenses.toml` im Paket.
- Die Verwaltung zeigt je Plug-in einen Abschnitt **Lizenzen**: eigene Lizenz, Liste der Bibliotheken mit SPDX-Ausdruck, aufklappbar der Text. Nicht GPL-verträgliche Ausdrücke bekommen den bestehenden Hinweis (kein Verbot).
- Ein Paket ohne `licenses.toml` (älterer Bau) zeigt „keine Angaben“.

### 7. Beispiel-Plug-in

**Vorschlag (Claude):** `beispiel-zahnrad` wird **das** Beispiel und mit SDK und `cargo-planora` gebaut. Es zeigt zusätzlich zu heute (Körper einfügen, per Doppelklick bearbeiten, Abstand/Überschneidung): Befehl im Kontextmenü eines Zahnrads („Gegenrad einfügen“), Tooltip, Einstellungsseite (Vorgabe-Modul), Statuszeile mit Fortschritt, **Hintergrund-Aufgabe mit Abbrechen**: „Zahnradsatz aus Liste“ liest eine CSV-Datei stückweise und fügt alle Räder als **einen** Rückgängig-Schritt ein. Die anderen Beispiele (`beispiel-hallo`, `beispiel-flaeche`, `test-faelle`) stellen auf das SDK um.

### 8. Einfrieren als 1.0

- WIT `planora:plugin@1.0.0`, Manifest `api = "1.0"`; das Programm lädt nur 1.0. Inhalt = 0.6 plus die Ergänzungen dieser Etappe, sonst unverändert.
- **Vor dem Einfrieren** wird jeder Punkt in `offene-punkte.md` und der Doku, der „vor 1.0“ sagt, entschieden: einbauen oder ausdrücklich auf eine Nebenversion schieben (nur was ohne Bruch nachrüstbar ist). Bekannt: feste Kennung für den Abbruch einer Modellrechnung (Ruling 19 aus Etappe 6). **Vorschlag (Claude):** einbauen (`cancelled`), weil eine nachträgliche feste Kennung das Verhalten ändert.
- Neue Funktionen dieser Etappe im Vertrag: keine, außer was die Prüfung vor dem Einfrieren ergibt.
- `docs/plugins/entwickler.md` wird „Stand 1.0“, beschreibt SDK, `cargo-planora`, Test-Host (mit seinen Grenzen), Entwicklermodus, Protokoll, Lizenzen und die verbindliche Versionsregel: 1.y lädt jedes 1.x mit x ≤ y; Bruch erst mit 2.0. `docs/plug-ins.md` und CHANGELOG nachziehen.
- Das Hallo-Plug-in (eigenes Repo, Session Plugin-Pläne) zieht nach dem Merge auf 1.0 und das SDK um.

## Festlegungen nach der Prüfung (Vorschlag (Claude))

1. **Test-Host gleich dem Programm** heißt: gleiche Grenzen und gleiche festen Fehlerkennungen (Präfixe wie `unsupported:`, `not-in-job`, `cancelled`). Weil das SDK keine GPL-Crate benutzen darf (Entscheidung 5), stehen sie im SDK als eigene Tabelle; ein Gleichheitstest im Programm-Repo vergleicht diese Tabelle mit den Werten des Programms und schlägt bei jeder Abweichung fehl. Die übersetzten Texte nach dem Präfix gleichen sich nicht (Test-Host spricht nach Festlegung 2). Prüfungen, die den Kern brauchen (ist ein Profil gültig, lässt sich ein Körper bauen), bildet der Test-Host nicht nach; sie stehen in der Liste „nicht nachgebildet“ der Doku.
2. **Sprache der Werkzeuge:** `cargo-planora` und Test-Host melden auf Deutsch oder Englisch nach der Systemsprache, mit eigener kleiner Texttabelle (keine Abhängigkeit von `planora-i18n`).
3. **Beweis vor dem Einfrieren:** eine Prüfaufgabe stellt sicher, dass jeder Import und Export des Vertrags mindestens einmal von einem Beispiel oder `test-faelle` aufgerufen und in einem Test geprüft wird; Lücken werden vor der Umbenennung auf `@1.0.0` geschlossen. Endgültig ist das Einfrieren erst mit dem ersten Release; bis dahin kann ein Fund den Vertrag noch ändern.
4. **Entwicklungs-Plug-in mit gleicher `id`:** eigener Datenordner, eigene Einstellungen und Rechte-Entscheidungen (Wurzel `dev/<id>`), damit ein kaputter Bau keine echten Daten trifft. Körper im Dokument gehören der `id`; das Entwicklungs-Plug-in darf Körper des installierten bearbeiten (so testet man Bearbeiten an echten Dateien). Die Verwaltung sagt das beim Laden.

## Nicht-Ziele

- Veröffentlichen auf crates.io, Push, Release (macht Dennis).
- Andere Sprachen als Rust, Debugger-Anbindung (Haltepunkte in VS Code), Signieren von Paketen.
- Ein Plug-in-Marktplatz oder Änderungen am Katalog.
- Geometrie im Test-Host.

## Rahmen

Deutsch, Texte über `tr!`/`msg!` (de/en), jede Taste belegbar, wie Fusion, kein neues Dateiformat (diese Etappe ändert keine Dokumente), Kommentare deutsch, `cargo deny` auch für `sdk/` (dort für das SDK selbst nur freizügige Lizenzen erlaubt), Windows und Ubuntu voll prüfen, kein CI, kein Push.

## Dem Bauenden überlassen

Aufteilung von SDK-Hülle und `raw`, Form der Lizenzliste, Fenster-Layout des Protokolls (an bestehende Dialoge angelehnt), Art der Dateiüberwachung, Namen der Test-Host-Methoden.
