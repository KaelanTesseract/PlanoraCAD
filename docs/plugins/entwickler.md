# Plug-ins für PlanoraCAD entwickeln

> **Lizenz zuerst:** Plug-ins müssen unter einer GPL-3.0-verträglichen Lizenz stehen (zum Beispiel `GPL-3.0-only`, `GPL-3.0-or-later`, `MIT`, `Apache-2.0`). Beim Installieren prüft das Programm die Angabe `license` in der `plugin.toml` (SPDX-Kennungen ohne Rücksicht auf Groß- und Kleinschreibung) und zeigt bei unbekannten oder unverträglichen Lizenzen einen deutlichen Hinweis (verboten wird nichts). Das SDK, das in dein Plug-in gelinkt wird, steht unter `MIT OR Apache-2.0`; die Wahl der Lizenz bleibt bei dir (siehe [Das SDK](#das-sdk-planora-plugin)).

Ein Plug-in ist ein kleines WebAssembly-Programm (eine WASM-Komponente), das PlanoraCAD in einer Sandbox ausführt, unter Windows und Ubuntu gleich. Es kann Befehle ins Menü „Datei → Zusatzmodule“ legen (mit Tastenkürzel), Dialoge mit Zahlen, Formeln, Listen und Tabellen öffnen, eigene Daten im Dokument speichern (mit Rückgängig), Knoten im Modellbrowser zeigen, Dateien über den Datei-Dialog lesen und schreiben und mit Erlaubnis des Nutzers Webseiten abrufen, einen Ordner benutzen, Skizzenprofile lesen und Körper ins Modell setzen. Es sieht nur, was die Schnittstelle ihm gibt.

> **Schnittstelle 1.1.** Der Vertrag heißt `planora:plugin@1.1.0`, im Manifest steht `api = "1.1"` (Plug-ins mit `api = "1.0"` laufen unverändert weiter). Neu in 1.1 sind zusammengesetzte Körper (`bodies.insert-compound` und `replace-compound`, siehe [Zusammengesetzte Körper (1.1)](#zusammengesetzte-körper-11)); der Abschnitt [Versionen und Nebenversionen](#versionen-und-nebenversionen) sagt, was beim Heben auf 1.1 zu tun ist. Die Versionsregel gilt verbindlich: PlanoraCAD 1.y lädt jedes Plug-in mit `api = "1.x"`, x ≤ y (genau „<Major>.<Minor>“ aus Ziffern, ohne führende Null); ein Plug-in für einen neueren Minor lädt nicht, und ein Bruch kommt nur mit 2.0. Plug-ins der Vorfassungen (`api = "0.x"`, 0.1 bis 0.6) laden nicht mehr; sie bleiben in der Liste sichtbar, aber abgeschaltet, mit einer klaren Meldung, siehe [Ältere Plug-ins](#ältere-plug-ins). Was in 1.0 steht, ändert sich in 1.x nicht; neue Funktionen kommen nur in Nebenversionen dazu. Gegenüber 0.6 sind die festen Fehlerkennungen neu (Tabelle unter [Fehlerkennungen](#fehlerkennungen), darunter `cancelled` und `service-unavailable`), und der Export `shutdown` heißt `on-shutdown`. Zum Bauen gibt es seit 1.0 das SDK und den Befehl `cargo planora`, zum Ausprobieren einen Test-Host und einen Entwicklermodus; Anfang ist [Erstes Plug-in](#erstes-plug-in-in-rust-schritt-für-schritt). Neu in 0.6 waren Körper aus Plug-ins (Recht `model-write`, Schnittstelle `bodies`, Export `on-edit-body`, siehe [Körper schreiben](#körper-schreiben-recht-model-write)), das Lesen von Körpern, Abstand und Überschneidung, das Hervorheben, stabile Profil-Schlüssel (`key`, `model.profile`) und `pick-kind::body`. Neu in 0.5 waren Hintergrund-Aufgaben (Jobs) mit Fortschritt und „Abbrechen“, Dateien in Stücken (auch über 64 MiB), ein eigener Datenordner je Plug-in, lange Rückgängig-Schritte über mehrere Aufrufe, Schritt-Texte mit Werten, Kennung und Stand des Dokuments, das Ereignis `recovered` nach einem Neustart, Datum und Uhrzeit und ein gemeinsames Speicherbudget bis 4 GiB. Befehle kommen nur noch über `run-command-in` (`run-command` gibt es nicht mehr).

## Inhalt

- [Aufbau eines Pakets (`.pcplugin`)](#aufbau-eines-pakets-pcplugin)
- [Die Datei `plugin.toml`](#die-datei-plugintoml)
- [Die Schnittstelle (WIT)](#die-schnittstelle-wit)
- [Erstes Plug-in in Rust, Schritt für Schritt](#erstes-plug-in-in-rust-schritt-für-schritt)
- [Das SDK (`planora-plugin`)](#das-sdk-planora-plugin)
- [Testen ohne PlanoraCAD (der Test-Host)](#testen-ohne-planoracad-der-test-host)
- [Im Programm ausprobieren (der Entwicklermodus)](#im-programm-ausprobieren-der-entwicklermodus)
- [Protokoll und Absturzdiagnose](#protokoll-und-absturzdiagnose)
- [Lizenzen eines Plug-ins](#lizenzen-eines-plug-ins)
- [Befehle und Tastenkürzel](#befehle-und-tastenkürzel)
- [Daten im Dokument (Abschnitte und Transaktionen)](#daten-im-dokument-abschnitte-und-transaktionen)
- [Lange Schritte](#lange-schritte)
- [Kennung und Stand des Dokuments](#kennung-und-stand-des-dokuments)
- [Hintergrund-Aufgaben (Jobs)](#hintergrund-aufgaben-jobs)
- [Knoten im Modellbrowser](#knoten-im-modellbrowser)
- [Dialogbausteine](#dialogbausteine)
- [Datei-Dialog](#datei-dialog)
- [Dateien in Stücken](#dateien-in-stücken)
- [Ordner (Recht `fs-folder`)](#ordner-recht-fs-folder)
- [Eigener Datenordner](#eigener-datenordner)
- [Datum und Uhrzeit](#datum-und-uhrzeit)
- [Modell lesen (Recht `model-read`)](#modell-lesen-recht-model-read)
- [Körper schreiben (Recht `model-write`)](#körper-schreiben-recht-model-write)
- [Rechte und Anfragen](#rechte-und-anfragen)
- [Arbeitsbereiche, Leiste und Baum](#arbeitsbereiche-leiste-und-baum)
- [Zeichenfläche und Zeichenbefehle (Bytes)](#zeichenfläche-und-zeichenbefehle-bytes)
- [Werkzeuge und Ziehen](#werkzeuge-und-ziehen)
- [Tasten je Arbeitsbereich](#tasten-je-arbeitsbereich)
- [Vorschau im Dialog](#vorschau-im-dialog)
- [Befehlsplätze](#befehlsplätze)
- [Kontextmenü und Tooltips](#kontextmenü-und-tooltips)
- [Statuszeile und Fortschritt](#statuszeile-und-fortschritt)
- [Einstellungen](#einstellungen)
- [Zwischenablage](#zwischenablage)
- [Umgebung](#umgebung)
- [Symbole (dunkel, @2x)](#symbole-dunkel-2x)
- [Zeitgrenzen und Speichergrenzen](#zeitgrenzen-und-speichergrenzen)
- [Fehlerkennungen](#fehlerkennungen)
- [Test-Host: nicht nachgebildet](#test-host-nicht-nachgebildet)
- [Ältere Plug-ins](#ältere-plug-ins)
- [Installieren, Repo-Link und Updates](#installieren-repo-link-und-updates)
- [In den Katalog](#in-den-katalog)
- [Andere Sprachen (ungetestet)](#andere-sprachen-ungetestet)
- [Leistung](#leistung)

## Aufbau eines Pakets (`.pcplugin`)

Ein Paket ist eine ZIP-Datei mit der Endung `.pcplugin`:

| Eintrag | Pflicht | Inhalt |
| --- | --- | --- |
| `plugin.toml` | ja | Beschreibung des Plug-ins (siehe unten) |
| `plugin.wasm` | ja | die WASM-Komponente |
| `languages/<sprache>.ftl` | nein | Texte je Sprache im Fluent-Format, zum Beispiel `languages/de.ftl` und `languages/en.ftl` |
| `icons/` | nein | Symbole (PNG mit höchstens 256 × 256 Pixeln oder SVG, je höchstens 256 KiB), etwa für Arbeitsbereiche (`icons/<Schlüssel>`, `icons/<Schlüssel>.png` oder `icons/<Schlüssel>.svg`); auch dunkel und `@2x`, siehe [Symbole (dunkel, @2x)](#symbole-dunkel-2x) |
| `signature` | nein | Signatur; das Programm prüft sie noch nicht und zeigt „signiert, nicht geprüft“ |

Grenzen beim Auspacken: das ganze Paket höchstens 64 MiB, `plugin.wasm` höchstens 32 MiB, höchstens 1000 Einträge. Steht ein Eintrag mehrmals im Paket (etwa zweimal `plugin.wasm` oder dieselbe Sprachdatei), lehnt das Programm das Paket mit der Kennung `duplicate-entry` ab. Namen von Symbolen und Sprachdateien bestehen nur aus `A`–`Z`, `a`–`z`, `0`–`9`, `-`, `_`, `.` und `@` und beginnen nicht mit einem Punkt; andere Namen übergeht das Programm wie unbekannte Einträge.

## Die Datei `plugin.toml`

So sieht die Datei eines Plug-ins aus (so steht sie in `beispiel-flaeche`):

```toml
id = "planora.beispiel-flaeche"
name = "Beispiel-Fläche"
version = "0.3.0"
api = "1.0"
author = "Dennis Guse"
license = "GPL-3.0-only"
description = "Beispiel-Plug-in: zwei Arbeitsbereiche mit Zeichenfläche, …"
document-schema = 2
# rights = ["model-read"]       # nur, was das Plug-in braucht
# net-hosts = ["example.org"]   # nur zusammen mit dem Recht "net"
# memory-mb = 512               # optional, für Haupt- und Job-Instanzen zusammen
# data-mb = 1024                # optional, eigener Datenordner (Daten und Zwischenspeicher)
```

| Feld | Pflicht | Regel |
| --- | --- | --- |
| `id` | ja | Kleinbuchstaben, Ziffern, Punkte und Bindestriche, mindestens ein Punkt, höchstens 64 Zeichen. Das erste Teilstück vor dem ersten Punkt hat keinen Bindestrich. Die Kennung ist dauerhaft: Wer sie ändert, ist für das Programm ein anderes Plug-in (auch die Daten im Dokument und die Tastenbelegungen hängen an ihr). |
| `name` | ja | Anzeigename, nicht leer |
| `version` | ja | genau wie bei SemVer, zum Beispiel `1.2.3` oder `1.3.0-beta.1` |
| `api` | ja | Schnittstellenversion: `"1.0"` (ältere siehe [Ältere Plug-ins](#ältere-plug-ins)) |
| `license` | ja | SPDX-Ausdruck, GPL-3.0-verträglich; die alte Schreibweise `MIT/Apache-2.0` zählt wie `MIT OR Apache-2.0` |
| `author` | nein | Name des Autors; ändert er sich bei einem Update, fragt das Programm Rechte neu ab |
| `description` | nein | Kurzbeschreibung (nur eine Sprache; steht das Plug-in im Katalog, zeigt die Verwaltung auch im Reiter „Installiert“ die Katalogbeschreibung in der Sprache der Oberfläche) |
| `rights` | nein | Liste aus `net`, `fs-folder`, `model-read`, `model-write` |
| `net-hosts` | nur mit `net` | Rechnernamen, die das Plug-in abrufen darf (nur der Name, ohne `https://`, Pfad oder Port; keine IP-Adressen, auch nicht als Zahl wie `2130706433` oder `0x7f000001`) |
| `memory-mb` | nein | Arbeitsspeicher für das ganze Plug-in, 1 bis 4096, Standard 512; gilt zusammen für die Hauptinstanz und alle Job-Instanzen. Mehr als 4096: das Manifest gilt als ungültig, das Plug-in lädt nicht |
| `data-mb` | nein | Platz im [eigenen Datenordner](#eigener-datenordner) (Daten und Zwischenspeicher zusammen), 1 bis 16384, Standard 1024 |
| `document-schema` | nein | Schema der Daten, die das Plug-in im Dokument ablegt (`document.set`). Älteres Schema im Dokument: beim Öffnen `section-upgrade` (läuft das Plug-in dann noch nicht, sobald es läuft); neueres oder gescheitertes Umstellen: Abschnitt nur lesbar. Ohne Angabe prüft das Programm das Schema nicht. Siehe [Schema und Umstellen](#schema-und-umstellen) |

`net` ohne `net-hosts` und `net-hosts` ohne `net` werden abgelehnt. Die Rechte hier beschreiben, was das Plug-in braucht; erteilt werden sie erst vom Nutzer (siehe [Rechte und Anfragen](#rechte-und-anfragen)).

## Die Schnittstelle (WIT)

Die Schnittstelle steht in `sdk/planora-plugin/wit/plugin.wit` (Paket `planora:plugin@1.1.0`, Welt `plugin`). Gegenüber 1.0 hat 1.1 nur neue Typen und zwei neue Funktionen in `bodies` (siehe [Zusammengesetzte Körper (1.1)](#zusammengesetzte-körper-11)); die Welt `plugin` und alle 1.0-Typen sind unverändert, ein 1.0-Plug-in bindet weiter. Das Plug-in bekommt vom Programm diese Schnittstellen:

| Schnittstelle | Funktionen | Recht |
| --- | --- | --- |
| `log` | `write(level, text)` schreibt ins Programmprotokoll | – |
| `i18n` | `text(key, args)` liefert einen Text aus den `.ftl`-Dateien des Plug-ins in der Sprache des Programms | – |
| `ui` | `message(level, text)`, `open-dialog(dialog)`, `close-dialog(id)`, `choose-file(mode, filters, suggested) -> request-id`, `status(status)`, `progress(key, label-key, fraction)`, `progress-done(key)` (siehe [Statuszeile und Fortschritt](#statuszeile-und-fortschritt)) | – |
| `rights` | `request(recht) -> request-id`, `granted(recht) -> bool` | – |
| `net` | `get(url) -> result<request-id, string>` | `net` |
| `document` | `get()`, `begin(label-key, args)`, `begin-long(label-key, args)`, `set(section)`, `remove()`, `commit()`, `rollback()`, `state() -> option<doc-state>` (siehe [Lange Schritte](#lange-schritte) und [Kennung und Stand](#kennung-und-stand-des-dokuments)) | – |
| `files` | `read(griff)`, `write(griff, bytes)`, `size(griff)`, `read-at(griff, offset, len)`, `append(griff, bytes)`, `finish(griff)`, `abort(griff)` für Dateien aus dem Datei-Dialog (siehe [Dateien in Stücken](#dateien-in-stücken)) | – |
| `folder` | `list(rel)`, `read(rel)`, `write(rel, bytes)`, `size`, `read-at`, `append`, `finish`, `abort` im freigegebenen Ordner | `fs-folder` |
| `data` | `list`, `size`, `read`, `read-at`, `write`, `append`, `finish`, `abort`, `remove` je mit `area` (`data` oder `cache`) und relativem Pfad, `usage() -> u64` (siehe [Eigener Datenordner](#eigener-datenordner)) | – |
| `job` | `start(kind, input, label-key, label-args, watch) -> result<job-id, string>`, `cancel(id)` (siehe [Hintergrund-Aufgaben](#hintergrund-aufgaben-jobs)) | – |
| `job-ctx` | `progress(fraction)`, `cancelled() -> bool`; nur in einem Job wirksam (sonst tut `progress` nichts und `cancelled` liefert `false`) | – |
| `model` | `sketches()`, `profiles(skizze)`, `bodies()`, `distance(a, b)`, `interference(a, b)`, `highlight(körper)`, `profile(skizze, key)` (siehe [Modell lesen](#modell-lesen-recht-model-read)) | `model-read` |
| `bodies` | `insert(rezept, eigenschaften, params)`, `replace(körper, …)`, `remove(körper)`, `own()`, seit 1.1 auch `insert-compound(anleitung, eigenschaften, params)` und `replace-compound(körper, anleitung, …)`: Körper des Plug-ins schreiben, nur in einem offenen Schritt (siehe [Körper schreiben](#körper-schreiben-recht-model-write)) | `model-write` |
| `canvas` | `upsert`, `remove`, `clear-layer`, `set-layers`, `set-snap-points`, `set-drag-layer`, `set-selection`, `set-cursor-hint`, `fit-view`, `set-grid`, `want-hover`, `begin-tool`, `end-tool` (siehe [Zeichenfläche](#zeichenfläche-und-zeichenbefehle-bytes)) | – |
| `settings` | `get(key) -> option<string>`: der gespeicherte Wert einer Einstellung (siehe [Einstellungen](#einstellungen)) | – |
| `clipboard` | `write-text(text)`: nur schreiben, nur in einem vom Nutzer ausgelösten Aufruf (siehe [Zwischenablage](#zwischenablage)) | – |

Dazu WASI ohne Dateisystem, Umgebung und Netz; nur die Uhren gehen (siehe [Datum und Uhrzeit](#datum-und-uhrzeit)).

Das Plug-in selbst muss diese Funktionen liefern (auch wenn es sie nicht braucht, dann leer):

| Export | Wann | Darf |
| --- | --- | --- |
| `init(info)` | einmal beim Start; liefert die Befehle (`registration`) oder einen Fehlertext | ohne `document`, `files`, `folder`, `model` |
| `run-command-in(id, ctx)` | der Nutzer wählt einen Befehl (Menü, Leiste, Taste, Kontextmenü); `ctx` nennt Arbeitsbereich und Ziel (siehe [Befehlsplätze](#befehlsplätze)) | alles |
| `handle-dialog(id, event)` | Eingaben im Dialog: `changed`, `ok`, `cancel` | alles |
| `on-result(id, result)` | Antwort auf eine Anfrage: `granted`, `denied`, `http(...)`, `failed(text)`, `file(griff)`, `cancelled` (in WIT heißt der Parameter `%result`) | alles |
| `on-shutdown()` | beim Beenden | ohne `document`, `files`, `folder`, `model` |
| `on-document(event)` | `opened`, `switched` (anderes Tab aktiv), `changed-by-undo`, `closed`, `step-cancelled` (ein offener [langer Schritt](#lange-schritte) wurde verworfen), `recovered` (nach „Neu starten“ eines ausgefallenen Plug-ins bei offenem Dokument, gleich nach `init`: Stand aus dem Abschnitt neu aufbauen) | nur lesen |
| `section-upgrade(old-schema, bytes)` | beim Öffnen eines Dokuments mit älterem Schema | nur lesen |
| `tree()` | das Programm braucht die Baumknoten des aktiven Dokuments | nur lesen |
| `on-tree(node, event)` | `select`, `set-visible(bool)`, `command(id)` an einem Knoten | `select` nur lesen, sonst alles |
| `on-model(changed)` | Skizzen oder Körper des aktiven Dokuments haben sich geändert (höchstens einmal je Bild) | nur lesen |
| `on-edit-body(body, params)` | der Nutzer will einen Körper des Plug-ins bearbeiten (Doppelklick, „Bearbeiten“); `params` sind die gespeicherten Werte | alles |
| `on-canvas(workspace, event)` | Ereignisse der Zeichenfläche eines Arbeitsbereichs (siehe [Werkzeuge und Ziehen](#werkzeuge-und-ziehen)) | alles; `tool-ended(cancelled)` nur lesen |
| `workspace-tree(workspace)` | die Baumknoten eines Arbeitsbereichs | nur lesen |
| `on-workspace-tree(workspace, node, event)` | wie `on-tree`, im Baum des Arbeitsbereichs | `select` nur lesen, sonst alles |
| `context-menu(workspace, at, ids)` | Rechtsklick auf der Fläche ohne Werkzeug: das Menü an dieser Stelle | nur lesen |
| `tooltip(workspace, id)` | der Zeiger ruht auf einem Element | nur lesen |
| `on-settings(changed)` | Einstellungen wurden mit „OK“ geändert | nur lesen |
| `on-environment(e)` | Design, Einheit, Dezimalzeichen oder Sprache haben gewechselt | nur lesen |
| `on-paste(target, text)`, `on-copy(target)`, `on-cut(target)` | Einfügen, Kopieren, Ausschneiden bei Fokus auf Fläche oder Dialog | alles |
| `run-job(kind, input)` | in einer **eigenen Job-Instanz** (eigener Faden, ohne `init`): rechnet und liefert Bytes oder einen Fehlertext (siehe [Hintergrund-Aufgaben](#hintergrund-aufgaben-jobs)) | nur `log`, `i18n`, `job-ctx`, `files` lesend, `data`, Uhren |
| `on-job(id, outcome)` | in der Hauptinstanz: das Ergebnis eines Jobs (`done(bytes)`, `failed(text)`, `cancelled`, `crashed(text)`, `stale`) | alles |

„Nur lesen“ heißt: `document.begin`, `document.begin-long`, `document.set`, `document.remove`, `document.commit`, `files.write`, `files.append`, `folder.write`, `folder.append`, `job.start` und die schreibenden Aufrufe von `data` geben den Fehler „In diesem Aufruf nicht erlaubt (er darf nur lesen).“; alles andere (`document.get`, `model.*`, `folder.list`/`folder.read`, `files.read`, Meldungen, Protokoll, Texte) geht. Die Dienste `document`, `files`, `folder` und `model` gibt es nur während eines Aufrufs aus dem Programm; in `init` und `on-shutdown` liefert `document.get()` nichts und die übrigen geben den Fehler `service-unavailable`.

Anfragen des Plug-ins (Rechte, Netz, Datei-Dialog) blockieren das Programm nicht: Sie werden eingereiht und später über `on-result` mit derselben Kennung beantwortet. `document`, `files`, `folder` und `model` dagegen sind direkte Aufrufe mit sofortiger Antwort.

## Erstes Plug-in in Rust, Schritt für Schritt

Du brauchst nur Rust. Den Quellcode von PlanoraCAD brauchst du nicht, weder zum Anlegen, Bauen, Testen und Packen noch zum Ausprobieren; das geht unter Windows und Ubuntu gleich und auch auf einem Build-Server ohne PlanoraCAD. Zwei Werkzeuge helfen dabei: das **SDK** (die Crate `planora-plugin`, die in dein Plug-in gelinkt wird, siehe [Das SDK](#das-sdk-planora-plugin)) und der Cargo-Befehl **`cargo planora`** (`new`, `build`, `check`, `pack`).

> **Stand der Veröffentlichung:** Die vier Crates `planora-plugin-draw`, `planora-plugin`, `planora-plugin-package` und `cargo-planora` (in dieser Reihenfolge) sind für crates.io vorbereitet, aber noch nicht dort veröffentlicht; das geschieht mit dem ersten Release 1.0. Bis dahin nimmst du alle vier aus dem Repo (`https://github.com/KaelanTesseract/PlanoraCAD`, Ordner `sdk/`), wie unten in den Schritten 2 und 3 gezeigt. Nach der Veröffentlichung entfällt jeweils die Angabe zum Repo.

1. **Rust und das Ziel installieren.** Du brauchst Rust 1.95 oder neuer (`rustc --version` zeigt die Version, `rustup update` bringt sie auf Stand) und das Ziel für WebAssembly-Komponenten:
   ```
   rustup target add wasm32-wasip2
   ```
   Fehlt das Ziel, sagt `cargo planora build` es und nennt diesen Befehl.
2. **`cargo planora` installieren.**
   ```
   cargo install --locked --git https://github.com/KaelanTesseract/PlanoraCAD cargo-planora
   ```
   Nach der Veröffentlichung auf crates.io genügt `cargo install --locked cargo-planora`. Der Befehl `cargo planora --help` zeigt alle Befehle; die Sprache folgt dem System, `PLANORA_LANG=de` oder `en` überschreibt sie.
3. **Plug-in anlegen**, außerhalb des PlanoraCAD-Repos (liegt der Ordner darin, hält Cargo ihn für einen Teil des Repo-Workspace):
   ```
   cargo planora new mein-plugin --sdk-git https://github.com/KaelanTesseract/PlanoraCAD
   ```
   Der Name besteht aus Kleinbuchstaben, Ziffern und „-“ und beginnt mit einem Buchstaben; die Kennung des Plug-ins wird `local.mein-plugin`. `--sdk-git` sagt der `Cargo.toml`, wo das SDK liegt, solange es nicht auf crates.io steht; `--sdk-git <url> --tag <tag>` nimmt später eine feste Fassung (einen Tag gibt es noch nicht); `--sdk-path <ordner>` nimmt ein SDK aus einem Ordner auf deinem Rechner. Ohne beides steht die Version von crates.io in der `Cargo.toml`, die es erst nach der Veröffentlichung gibt. Das Werkzeug legt an:
   - `Cargo.toml` (Crate-Art `cdylib` für das Plug-in und `rlib` für die Tests, `planora-plugin` als Abhängigkeit und mit dem Feature `test-host` als Entwicklungs-Abhängigkeit),
   - `plugin.toml` (das Manifest, Felder siehe [oben](#die-datei-plugintoml); `api` setzt es passend zum SDK),
   - `src/lib.rs` (ein Befehl „Grüßen“ mit einem Dialog),
   - `tests/befehl.rs` (ein Test mit dem Test-Host, siehe [Testen ohne PlanoraCAD](#testen-ohne-planoracad-der-test-host)),
   - `languages/de.ftl` und `languages/en.ftl` (die Texte), `icons/plugin.png` und eine `.gitignore`.

   Liegt dein Plug-in in einem Cargo-Arbeitsbereich mit mehreren Plug-ins, trägst du den neuen Ordner dort unter `members` ein; `target/` liegt dann über dem Plug-in, und `cargo planora` findet es über `cargo metadata`.
4. **`src/lib.rs` ansehen.** Das kleinste Plug-in braucht einen Typ, der `Plugin` umsetzt und von `export!` angemeldet wird; nur `init` ist Pflicht, alles andere hat eine Vorgabe:
   ```rust
   use planora_plugin::types::{Command, HostInfo, Registration};
   use planora_plugin::{Plugin, Result, export};

   #[derive(Default)]
   struct MeinPlugin;

   impl Plugin for MeinPlugin {
       fn init(&mut self, _info: HostInfo) -> Result<Registration> {
           Ok(Registration {
               commands: vec![Command {
                   id: "hallo".into(),               // Kennung, kommt in run_command_in zurück
                   label_key: "hallo-befehl".into(), // Schlüssel in languages/*.ftl
                   icon: None,
                   shortcut: None,                   // oder Some("Strg+Umschalt+H".into())
                   workspace: None,                  // None: gilt überall
                   places: Vec::new(),               // leer: Menü „Zusatzmodule“
               }],
               workspaces: Vec::new(),
               settings: None,
           })
       }
   }

   export!(MeinPlugin);
   ```
   Die Vorlage von `cargo planora new` nennt den Typ `MyPlugin` und fügt `run_command_in` und `handle_dialog` hinzu (Dialog öffnen, Antwort als Meldung zeigen). Den vollständigen Ablauf mit Dialogen, Dokument, Baum, Datei-Dialog und Modell zeigt `plugins/beispiel-hallo/src/lib.rs` im PlanoraCAD-Repo, ein Plug-in mit Körpern, Kontextmenü, Einstellungen, Statuszeile und Hintergrund-Aufgabe `plugins/beispiel-zahnrad/src/lib.rs` (siehe [Beispiel `beispiel-zahnrad`](#beispiel-beispiel-zahnrad)); Arbeitsbereiche mit Zeichenfläche, Zwischenablage, Dateien in Stücken und den eigenen Datenordner zeigt `plugins/beispiel-flaeche/src/lib.rs`, zusammengesetzte Körper (1.1) `plugins/beispiel-block/src/lib.rs`.
5. **Texte anlegen.** In `languages/de.ftl` und `languages/en.ftl` stehen die Schlüssel, die du in `label_key`, `title_key`, `document::begin`, `job::start` und `tr!` benutzt. Beide Dateien müssen dieselben Schlüssel haben; `cargo planora check` prüft das. Fehlt der Schlüssel eines Rückgängig-Schritts (`document::begin`), heißt der Schritt in PlanoraCAD „{Name}: {Schlüssel}“ (der Test-Host zeigt dann den Schlüssel selbst).
6. **`plugin.toml` anpassen.** Setze `id` (Kleinbuchstaben, Ziffern, Punkte und Bindestriche, mindestens ein Punkt, zum Beispiel `meinname.mein-plugin`), `author`, `description`, `license` und die `rights`, die das Plug-in braucht. Die `id` bleibt ab der ersten Veröffentlichung gleich: Mit ihr erkennt PlanoraCAD die Daten des Plug-ins in Dokumenten wieder.
7. **Bauen.**
   ```
   cargo planora build
   ```
   Das baut für `wasm32-wasip2` und legt den **Entwicklerordner** `<target>/planora/<id>/` an: `plugin.toml`, `plugin.wasm`, `languages/*.ftl`, `icons/*.png`, `icons/*.svg` und `licenses.toml` (siehe [Lizenzen](#lizenzen-eines-plug-ins)). Der Ordner wird vorher geleert. Genau so sieht ein installiertes Plug-in in PlanoraCAD aus. `--release` baut optimiert (zum Packen nicht nötig, `pack` tut das selbst); `--manifest-path <Cargo.toml>` baut eine andere Crate.
8. **Prüfen.**
   ```
   cargo planora check
   ```
   Das baut (Debug) und prüft den Entwicklerordner so, wie PlanoraCAD beim Laden prüft: `plugin.toml` und Pflichtfelder, `api`, Sprachdateien (beide lesbar, de und en mit denselben Schlüsseln), Symbole (PNG mit höchstens 256 × 256 Pixeln und 256 KiB; SVG wie unter [SVG-Symbole](#svg-symbole), sonst `icon-svg-unsafe`), Paketgrenzen, die Lizenz (nur ein Hinweis, wenn sie nicht als GPL-verträglich bekannt ist) und die Komponente gegen den Vertrag (Vertragsversion, Importe, Signaturen, Exporte). Fehler geben den Rückgabewert 1, Hinweise allein 0; so taugt der Befehl für einen Build-Server. Eine Komponente, die gegen einen neueren Vertrag gebaut ist, als ihr `api` im Manifest sagt, lehnt `check` mit `contract-newer-than-api` ab, PlanoraCAD mit `plugin-contract-newer` (siehe [Versionen und Nebenversionen](#versionen-und-nebenversionen)).
9. **Testen.**
   ```
   cargo test
   ```
   Die Tests laufen auf deinem Rechner in einem nachgebauten Host, ohne PlanoraCAD (siehe [Testen ohne PlanoraCAD](#testen-ohne-planoracad-der-test-host)).
10. **In PlanoraCAD ausprobieren.** Ohne zu installieren: Entwicklermodus einschalten und „Aus Ordner laden …“ wählen (siehe [Im Programm ausprobieren](#im-programm-ausprobieren-der-entwicklermodus)). Was das Plug-in schreibt und wenn es abstürzt, steht im [Protokoll](#protokoll-und-absturzdiagnose).
11. **Paket packen.**
    ```
    cargo planora pack
    ```
    Das baut im Release, prüft wie `check` und packt `<id>-<version>.pcplugin` nach `<target>/planora/` (mit `--out <ordner>` in einen anderen Ordner); bei einem Fehler wird keine Datei geschrieben. Ins Paket kommen `plugin.toml`, `plugin.wasm` (die gebaute `.wasm`), `languages/*.ftl`, `icons/*.png`, `icons/*.svg` und `licenses.toml`. Die `.pcplugin` ist eine ZIP-Datei; Grenzen siehe [Aufbau eines Pakets](#aufbau-eines-pakets-pcplugin). Zum Veröffentlichen hängst du sie an ein Release deines Repos, siehe [Installieren, Repo-Link und Updates](#installieren-repo-link-und-updates). Im PlanoraCAD-Repo packt `tools/build-plugins.ps1` (Windows) bzw. `tools/build-plugins.sh` (Ubuntu) die Beispiele mit `cargo planora pack` nach `crates/planora-plugin-host/tests/data/` und schreibt je Plug-in den Quell-Hash (`*.quelle-sha256`), der die SDK-Quellen und die beiden Skripte mitzählt, und den Hash der Paketbytes (`*.paket-sha256`); Verknüpfungen in den Quellen sind dabei ein Fehler.

Eine kleinere `.wasm` (und damit ein kleineres Paket) bekommst du, wenn du im `Cargo.toml` an der Wurzel deines Arbeitsbereichs `[profile.release]` mit `opt-level = "s"`, `lto = true` und `strip = true` setzt. Das nimmt aber die Namen und Zeilen aus der `.wasm`, die der [Stacktrace](#protokoll-und-absturzdiagnose) braucht; für den Entwicklermodus nimmst du darum den Bau von `cargo planora build` (Debug).

`cargo planora build` und `pack` schreiben die Pfade in der `.wasm` (Texte von Paniken, Debug-Angaben) auf feste Platzhalter um (`--remap-path-prefix`): CARGO_HOME wird zu `/cargo`, die Wurzel deines Arbeitsbereichs zu `/plugin`. So verrät ein Paket keine lokalen Pfade wie deinen Benutzernamen. Flags aus `RUSTFLAGS` oder `CARGO_ENCODED_RUSTFLAGS` bleiben erhalten, die Umschreibung kommt dahinter. Ohne solche Flags kommt sie über `--config build.rustflags=[…]` und wird mit `build.rustflags` aus deiner Cargo-Konfiguration zusammengeführt, wenn dort eine Liste steht. Zwei Grenzen: Steht `build.rustflags` dort als Text (`rustflags = "-C …"`), lässt Cargo kein Zusammenführen zu; dann baut `cargo planora` ohne Umschreibung und sagt es in einer Warnung (schreib die Flags als Liste, dann geht beides). Setzt deine Konfiguration `target.wasm32-wasip2.rustflags` oder `[target.'cfg(…)'] rustflags`, nimmt Cargo nur diese und übergeht `build.rustflags`: Dann fehlt die Umschreibung ohne Warnung; setz die Flags in dem Fall über `RUSTFLAGS`.

## Das SDK (`planora-plugin`)

Das SDK ist eine Rust-Crate für `wasm32-wasip2`. Sie bringt die WIT-Datei mit (`planora_plugin::WIT`, die Fassung des Vertrags in `CONTRACT_VERSION`, die Fassung der Schnittstelle in `API_VERSION`), erzeugt die Bindungen und legt eine dünne Hülle darüber. Du schreibst kein `wit_bindgen::generate!` und musst die WIT-Datei nicht kopieren.

- **`Plugin` und `export!`.** Dein Typ setzt `planora_plugin::Plugin` um (er muss `Default + Send + 'static` sein) und wird mit `planora_plugin::export!(MeinPlugin);` angemeldet. Das Merkmal hat je Export der WIT-Datei eine Methode mit `&mut self` und einer Vorgabe (nichts tun, leere Liste, `None`); nur `init` ist Pflicht. `run_job` und `section_upgrade` melden ohne eigene Umsetzung `unsupported`. PlanoraCAD legt den Typ einmal an (`Default`) und ruft dann `init`. Ein Job (`run_job`) läuft dagegen in einer eigenen, frischen Instanz ohne `init`. Zustand, der zwischen Aufrufen bleiben soll, gehört in Felder deines Typs, nicht in `static`-Werte: Ein `TestHost` legt je Test eine eigene Instanz an, so laufen Tests parallel (die `static`-Werte eines Prozesses teilen sich dagegen alle Tests; siehe [Test-Host: nicht nachgebildet](#test-host-nicht-nachgebildet)). Als Muster dient `plugins/beispiel-zahnrad` im PlanoraCAD-Repo.
- **`Result`.** `planora_plugin::Result<T>` ist `Result<T, String>`: Fehler sind Texte, entweder eine feste [Kennung](#fehlerkennungen) oder ein Satz für den Nutzer in seiner Sprache.
- **`tr!`.** `tr!("schluessel", name = wert, …)` ruft `i18n::text` mit den Werten als Text; der Schlüssel steht in `languages/de.ftl` und `en.ftl` deines Plug-ins.
- **Importe als Module.** Die Importe des Vertrags stehen unter den Namen der WIT-Schnittstellen bereit: `log`, `ui`, `document`, `data`, `files`, `folder`, `net`, `rights`, `settings`, `clipboard`, `canvas`, `model`, `bodies`, `job`, `job_ctx`, `i18n`. Sie geben `Result` zurück, wo der Vertrag einen Fehler kennt. Die Typen des Vertrags liegen unter `planora_plugin::types`.
- **`raw`.** Die unveränderten Bindungen von `wit-bindgen` liegen unter `planora_plugin::raw`. Jeder Aufruf des Vertrags bleibt so erreichbar, auch wenn die Hülle ihn noch nicht verpackt; neue Funktionen einer Nebenversion warten nie auf eine SDK-Version.
- **`draw`.** `planora_plugin::draw` (die Crate `planora-plugin-draw`) schreibt und liest das Byteformat der [Zeichenfläche](#zeichenfläche-und-zeichenbefehle-bytes).
- **Panik.** Eine Panik im Plug-in schreibt ihre Meldung als `panic: <Meldung> at <Datei>:<Zeile>` ins [Protokoll](#protokoll-und-absturzdiagnose) (Stufe Fehler), bevor die Instanz endet.
- **Feature `test-host`.** Schaltet den Test-Host ein (nur für `[dev-dependencies]`). Ohne das Feature endet auf deinem Rechner (nicht `wasm32`) jeder Aufruf eines Imports mit einer Panik und einem Hinweis.
- **Grenzen und Kennungen.** `planora_plugin::limits` hält alle festen Fehlerkennungen (`CODES`) und Grenzen (`LIMITS`); der Test-Host benutzt sie, und ein Test im PlanoraCAD-Repo hält sie mit dem Programm gleich.

**Lizenzen.** `planora-plugin` und `planora-plugin-draw` stehen unter `MIT OR Apache-2.0` und hängen von keiner GPL-Crate ab, auch nicht mit dem Feature `test-host`; dein Plug-in kann darum jede [GPL-verträgliche Lizenz](#die-datei-plugintoml) wählen. `cargo planora` und die Crate `planora-plugin-package` (Manifest, Paketformat, Lizenzprüfung) stehen unter `GPL-3.0-only`. Ein Werkzeug unter der GPL zu benutzen macht dein Plug-in nicht zu GPL-Code, solange du die Crate `planora-plugin-package` nicht in dein Plug-in linkst (das SDK tut das nicht).

## Testen ohne PlanoraCAD (der Test-Host)

Mit dem Feature `test-host` bekommt dein Plug-in einen nachgebauten Host im Speicher. Beim Bauen für den eigenen Rechner (nicht `wasm32-wasip2`) gehen die Aufrufe der SDK-Module an diesen Host; so läuft `cargo test` ohne PlanoraCAD, schnell und auf jedem Build-Server. In der `Cargo.toml` (die Vorlage macht das schon):

```toml
[lib]
crate-type = ["cdylib", "rlib"]   # rlib, damit die Tests das Plug-in linken können

[dev-dependencies]
planora-plugin = { version = "1.0", features = ["test-host"] }
```

Ein Test steuert wie der Nutzer und prüft danach, was das Plug-in getan hat (aus `tests/befehl.rs` der Vorlage):

```rust
use planora_plugin::test_host::TestHost;
use planora_plugin::types::{CommandContext, FieldValue};
use mein_plugin::MyPlugin;

#[test]
fn gruss_meldet_den_namen() {
    let mut host = TestHost::new()
        .with_plugin_id("local.mein-plugin")
        .with_language("de")
        .with_texts("de", include_str!("../languages/de.ftl"))
        .with_texts("en", include_str!("../languages/en.ftl"));
    host.start(MyPlugin::default()).unwrap();
    host.run_command("gruss", CommandContext { workspace: None, target: None }).unwrap();
    host.set_field("gruss", "name", FieldValue::Text("Ada".into())).unwrap();
    host.press_ok("gruss").unwrap();
    assert!(host.messages()[0].1.contains("Ada"));
}
```

Was der Test-Host kann:

- **Steuern:** Befehl ausführen (`run_command`), Dialogfeld setzen (`set_field`), OK und Abbrechen (`press_ok`, `press_cancel`), Ereignisse eines Dialogs senden (`dialog_event`), im Modell wählen (`pick`, `pick_body`), einen Körper bearbeiten (`edit_body`), Baum-, Modell-, Dokument- und Zeichenflächen-Ereignisse senden (`tree_event`, `model_changed`, `document_event`, `canvas_event`), Kontextmenü und Tooltip abfragen (`context_menu`, `tooltip`), Einstellungen und Umgebung setzen (`set_setting`, `environment`), einfügen, kopieren und ausschneiden (`paste`, `copy`, `cut`), Rechte erteilen oder ablehnen (`grant`, `deny`), Antworten auf Datei- und Netzanfragen geben (`answer_file`, `answer_net`), Rückgängig (`undo`), das Plug-in beenden (`shutdown`).
- **Das Modell anlegen:** Skizzen, Profile und Körper (`add_sketch`, `add_profile`, `add_body`), ihre Hüllen und die Ergebnisse von Abstand und Überschneidung (`set_hull`, `set_distance`, `set_interference`). Geometrie rechnet der Test-Host nicht (Ausnahme: Verbund-Körper mit dem Merkmal `kern`, siehe [Der Test-Host mit dem Merkmal `kern`](#der-test-host-mit-dem-merkmal-kern)); was du nicht setzt, ist `unsupported`.
- **Prüfen:** Dialoge (`dialogs`), Meldungen und Statuszeile (`messages`, `status`), Protokoll (`log`), Abschnitt und Verlauf (`section`, `undo_labels`; die Texte sind die Übersetzung des Schlüssels aus `document::begin`, fehlt sie, der Schlüssel selbst), Körper (`bodies`), Zeichenfläche (`canvas_layer`), Fortschritt und Ausgänge der Jobs (`job_progress`), Hervorhebung (`highlighted`), Daten- und Dateiordner (`data_dir`, `folder_dir`, `cache_dir`) und den Zustand deines Typs (`plugin::<MeinPlugin>()`).
- **Jobs** laufen sofort, nacheinander und im selben Faden nach dem Aufruf, der sie gestartet hat; `cancel_job_after` bricht einen ab.

Der Test-Host hält dieselben Grenzen ein und meldet dieselben festen Fehlerkennungen wie PlanoraCAD (`planora_plugin::limits`); die Texte hinter der Kennung sind eigene und folgen der Systemsprache. Was er nicht oder anders nachbildet, steht in [Test-Host: nicht nachgebildet](#test-host-nicht-nachgebildet) und in `planora_plugin::test_host::NOT_EMULATED`. Ein bestandener Test heißt darum nicht, dass PlanoraCAD jede Grenze gleich auslegt: Probiere das Plug-in vor einer Veröffentlichung auch im Programm aus, und lass `cargo planora check` den Vertrag prüfen.

### Der Test-Host mit dem Merkmal `kern`

Ohne weitere Angaben prüft der Test-Host eine Verbund-Anleitung nur auf ihren Aufbau (Reihenfolge, Schlüssel, Zahlen, Grenzen) und gibt dem Körper die Hülle null und kein Volumen. Mit dem Merkmal `kern` baut er den Körper wirklich, mit demselben Bau wie das Programm, und setzt `body-info.volume` und die Hülle (`min`, `max`):

```toml
[dev-dependencies]
planora-plugin = { path = "…/sdk/planora-plugin", features = ["test-host", "kern"] }
```

Das Plug-in liest das Volumen wie im Programm über `bodies::own()` in einem seiner Befehle; im Repo zeigt `plugins/beispiel-block/tests/test_host.rs`, wie ein Test dafür einen kleinen Befehl `volumen` um das Plug-in legt. Fehler des Baus (keine Kante gefunden, zerlegter Körper, Verjüngung zu groß, nicht baubare Drehung) kommen dann mit Schritt und Schlüssel aus `insert-compound`, wie im Programm.

**Lizenz.** Das SDK steht unter `MIT OR Apache-2.0` und hängt ohne `kern` von keiner GPL-Crate ab (Test `lizenz` im SDK). Das Merkmal `kern` zieht Crates des Programms ein, die unter `GPL-3.0-only` stehen: `planora-compound`, `planora-kernel`, `planora-math`, `planora-measure`, `planora-mesh` und `planora-i18n`. Als Hinweis, nicht als Rechtsberatung: Nutze `kern` nur als `[dev-dependency]` für deine Tests. Dann enthält das gebaute Plug-in (die `.wasm` im Paket) keinen Code dieser Crates, weil Entwicklungs-Abhängigkeiten nur in Tests und Beispiele gelinkt werden. Lege `kern` nicht unter `[dependencies]` und nicht in ein Merkmal, das dein Plug-in selbst einschaltet. Welche Lizenz für dein Plug-in gilt, bleibt deine Entscheidung ([Lizenz zuerst](#plug-ins-für-planoracad-entwickeln)).

**Grenzen des Test-Hosts bei Verbund-Körpern.**

- Mit `kern` fehlt die **Ausdehnungsprüfung** des Programms (`check_extent`: der Körper muss innerhalb der Koordinatengrenze des Programms bleiben). Eine Anleitung, die das Programm deswegen ablehnt, geht im Test-Host durch.
- **Ohne** `kern` entfallen alle Baufehler (keine Kante, zerlegter Körper, nicht baubare Drehung, zu große Verjüngung als Ergebnis des Baus); geprüft wird nur der Aufbau. Die Hülle ist dann null und `volume` ist `none`.
- Das **Volumen** rechnet der Test-Host exakt aus dem gebauten Körper, das Programm über das Netz des Körpers (Dreiecke, rund, siehe [Modell lesen](#modell-lesen-recht-model-read)). Kleine Abweichungen bei gekrümmten Flächen sind darum normal; vergleiche mit einer Toleranz.
- `kern` geht bis zur Veröffentlichung des Kerns auf crates.io **nur über Pfad-Abhängigkeiten im Repo** von PlanoraCAD (die Merkmalsliste des SDK verweist auf `../../crates/…`). Außerhalb des Repos ist das Merkmal darum nicht nutzbar, und ein SDK mit `kern` lässt sich nicht auf crates.io veröffentlichen. Der Eintrag steht auch in `docs/superpowers/offene-punkte.md`.

## Im Programm ausprobieren (der Entwicklermodus)

Wie „Skripte und Zusatzmodule“ in Fusion lädt der Entwicklermodus ein Plug-in aus seinem Ordner, ohne es zu installieren:

1. In den **Einstellungen** im Abschnitt Plug-ins den **Entwicklermodus** einschalten (aus ist die Vorgabe). Dann zeigt das Fenster **Datei → Zusatzmodule → Verwalten …** den Knopf **Aus Ordner laden …**.
2. Wähle den Entwicklerordner (`<target>/planora/<id>/` von `cargo planora build`) oder den Ordner deiner Crate. Bei dem Ordner der Crate liest PlanoraCAD die Kennung aus ihrer `plugin.toml` und sucht von dort aufwärts das erste `target/planora/<id>/`; so geht es auch, wenn deine Crate in einem Arbeitsbereich liegt, dessen `target` weiter oben steht. Fehlt der Bau, sagt die Meldung, dass du erst `cargo planora build` laufen lassen sollst.
3. Das Plug-in steht mit dem Kennzeichen **Entwicklung** in der Liste. PlanoraCAD merkt sich nur den Pfad (nichts wird kopiert), auch über Neustarts. **Entfernen** nimmt es nur aus dem Entwicklermodus; im Ordner wird nichts gelöscht.
4. **Neu laden** liest das Manifest neu und startet das Plug-in neu: Die Instanz endet, die Befehle werden neu angemeldet, offene Dialoge des Plug-ins schließen sich, und ein offener langer Schritt wird wie beim Entfernen des Plug-ins verworfen (es bleibt kein Verlaufsschritt zurück). Für die Taste gibt es die Aktion „Entwicklungs-Plug-ins neu laden“ (in den Einstellungen belegbar).
5. **Bei Änderung neu laden** (ein Schalter für alle Entwicklungs-Plug-ins) lädt selbst neu, wenn du neu baust: PlanoraCAD sieht höchstens einmal je Sekunde nach Größe und Zeit der `plugin.wasm`. Eine geänderte Datei lädt erst, wenn beide 500 Millisekunden unverändert bleiben; eine `.wasm`, die `cargo build` noch schreibt, lädt so genau einmal. Schlägt das Neuladen fehl (etwa bei einer kaputten `.wasm`), zeigt der Eintrag „nicht geladen: <Grund>“ und versucht es nicht noch einmal, bis sich die Datei wieder ändert.
6. **Gleiche Kennung wie ein installiertes Plug-in** ist erlaubt: Das Entwicklungs-Plug-in hat Vorrang, solange es geladen ist. Es hat eigene Daten, Einstellungen und Rechte-Entscheidungen (die Wurzel heißt `dev/<id>`), damit ein kaputter Bau keine echten Daten trifft. Körper im Dokument gehören der Kennung; das Entwicklungs-Plug-in kann also Körper des installierten bearbeiten (so testest du das Bearbeiten an echten Dateien). Das Fenster sagt das beim Laden.
7. **Verschwindet der Ordner** (`cargo clean`, verschoben), zeigt der Eintrag den Grund, der Pfad bleibt gemerkt, und das installierte Plug-in mit gleicher Kennung läuft wieder. Nach dem nächsten Bau lädt **Neu laden** den Ordner wieder.

## Protokoll und Absturzdiagnose

Jedes Plug-in hat ein **Protokoll**: im Fenster Zusatzmodule beim gewählten Plug-in der Knopf **Protokoll …** (auch ohne Entwicklermodus). Das Fenster (ein Fenster je Plug-in, abdockbar) zeigt mit Zeit und Stufe (INFO, WARNUNG, FEHLER), was das Plug-in über `log::write` schreibt, seine Fehlermeldungen, die Entscheidungen zu seinen Rechten, Zeitüberschreitungen und Abstürze. Du kannst nach einer Mindeststufe filtern, suchen, **Leeren** und **Kopieren**. Das Protokoll liegt nur im Speicher, je Plug-in höchstens 2000 Einträge (der älteste fällt weg), und ist beim Programmende weg; die Einträge des Plug-ins, Abstürze und Stacktraces gehen zusätzlich in die Protokolldatei des Programms. Ein Entwicklungs-Plug-in hat sein eigenes Protokoll (`dev/<id>`), getrennt von einem installierten gleicher Kennung.

**Stacktrace.** Stürzt ein Plug-in ab (WebAssembly-Trap), steht im Protokoll neben der kurzen Meldung ein Stacktrace mit Funktionsnamen, Datei und Zeile, eine Zeile je Rahmen:

```
  3: mein_plugin::kontur (src/lib.rs:231)
```

Das gilt nur für **Entwicklungs-Plug-ins**; ein installiertes Plug-in zeigt nur die kurze Meldung. Er braucht Debug-Angaben in der `.wasm`: Der Bau von `cargo planora build` (Debug) hat sie. Baust du mit `--release`, setze in deiner Cargo-Datei `[profile.release]` auf `debug = true` und entferne `strip`. Ohne Debug-Angaben stehen nur Funktionsnamen (oder `<unbekannt>`) da. Zur Technik: wasmtime sammelt die Angaben für die ganze Laufzeit und damit bei jedem Absturz jedes Plug-ins; gezeigt werden sie nur bei Entwicklungs-Plug-ins.

Eine **Rust-Panik** zeigt ihre Meldung auch bei installierten Plug-ins: Das SDK schreibt `panic: <Meldung> at <Datei>:<Zeile>` ins Protokoll, bevor die Instanz endet.

## Lizenzen eines Plug-ins

`cargo planora build` und `cargo planora pack` sammeln die Lizenzen **aller** Rust-Bibliotheken, von denen dein Plug-in abhängt (aus `cargo metadata`), samt den Lizenztexten, soweit die Crates sie mitbringen, in der Datei `licenses.toml` im Entwicklerordner und im Paket. Die Datei ist ein TOML-Text in UTF-8 und höchstens 4 MiB groß. Das Fenster Zusatzmodule zeigt beim gewählten Plug-in einen Abschnitt **Lizenzen**: zuerst die eigene Lizenz aus dem Manifest, dann je Bibliothek eine Zeile „Name Version – SPDX-Ausdruck“, aufklappbar mit dem Lizenztext. Eine Bibliothek ohne SPDX-Angabe zeigt „ohne Angabe“, eine ohne Text „Lizenztext fehlt“. Ein Ausdruck, der nicht als GPL-verträglich bekannt ist, bekommt nur einen Hinweis an der Zeile; verboten wird nichts.

Ein Paket ohne `licenses.toml` (ein älterer Bau) zeigt „keine Angaben“. Eine kaputte Liste (kein TOML, über 4 MiB, kein UTF-8) blockiert weder die Installation noch das Laden: Der Abschnitt zeigt ebenfalls „keine Angaben“ und darunter klein den Grund (Kennung `licenses-bad` bzw. `licenses-too-large`). Du musst die Datei nicht selbst schreiben.

## Befehle und Tastenkürzel

- Befehle meldet `init` in `registration.commands` an (höchstens 100). Die volle Kennung eines Befehls ist `<plugin-id>.<befehl-id>`, zum Beispiel `planora.beispiel-hallo.zaehlen`.
- Jeder Befehl steht unter „Datei → Zusatzmodule“ (hat ein Plug-in mehrere Befehle, in einem Untermenü mit seinem Namen) und lässt sich in den Einstellungen bei den Tastenkürzeln belegen (eine Gruppe je Plug-in). Die Belegung wird unter der vollen Kennung gespeichert und bleibt erhalten, auch wenn das Plug-in eine Zeit lang fehlt („Plug-ins, die gerade nicht laufen“).
- `shortcut` schlägt ein Kürzel vor, geschrieben wie in der Konfiguration: Umschalttasten mit deutschem Namen (`Strg`, `Umschalt`, `Alt`), dann die Taste, mit `+` getrennt, zum Beispiel `Strg+Umschalt+H`. Das Programm übernimmt den Vorschlag nur, wenn er lesbar und frei ist; ein unbrauchbarer Vorschlag wird still übergangen (nur ein Eintrag im Protokoll), bei Gleichstand behält die eingebaute Aktion die Taste. Fest vergeben sind Tab ohne Strg/Alt und die Pfeile links/rechts ohne Strg, Alt und Umschalt; Entf und Eingabe nur für Befehle ohne Arbeitsbereich (die auch in der Skizze gelten), ein Befehl mit `workspace` darf sie haben (`Entf`, `Eingabe`).
- Plug-in-Befehle ohne Arbeitsbereich gelten überall (nicht nur im Modell oder in der Skizze), Befehle mit `workspace` nur in diesem Arbeitsbereich (siehe [Tasten je Arbeitsbereich](#tasten-je-arbeitsbereich)); beides nur als Tasten, nicht als Mausgesten.

## Daten im Dokument (Abschnitte und Transaktionen)

Jedes Plug-in hat im Dokument höchstens einen eigenen **Abschnitt**: ein Schema (`u32`) und beliebige Bytes. Der Abschnitt gehört zum Dokument wie Skizzen und Körper: Er kommt mit Speichern, Versionen, Autosicherung und Rückgängig mit. Was in den Bytes steht, bestimmt das Plug-in allein.

```rust
use planora_plugin::document;
use planora_plugin::types::Section;

fn zaehlen() -> Result<(), String> {
    let n = document::get()                       // eigener Abschnitt des aktiven Dokuments
        .and_then(|s| <[u8; 4]>::try_from(s.bytes.as_slice()).ok())
        .map_or(0, u32::from_le_bytes);
    document::begin("hallo-zaehlen-schritt", &[])?; // Text des Rückgängig-Schritts (Schlüssel, Argumente)
    document::set(&Section { schema: 1, bytes: (n + 1).to_le_bytes().to_vec() })?;
    document::commit()                            // ein Rückgängig-Schritt
}
```

Regeln:

1. **`get()`** liefert den eigenen Abschnitt des **aktiven** Tabs oder `none` (kein Abschnitt, kein Dokument, beschädigt oder gesperrt, Umstellung steht aus).
2. **`begin(label-key, args)`** öffnet eine Transaktion im gerade aktiven Tab. Der Schlüssel wird beim Aufruf mit den Argumenten übersetzt (wie `i18n.text`, etwa `raster-fertig = Raster füllen: { $n } Rechtecke` mit `[("n", "400")]`) und ist der Text des Rückgängig-Schritts (im Menü „Rückgängig: …“). `begin` scheitert ohne offenes Dokument („Kein Dokument offen.“), während eine Skizze offen ist („Während eine Skizze offen ist, lässt sich das Dokument nicht ändern.“), in einer alten Version, beim Exportieren oder in einem Wahlmodus, und wenn schon eine Transaktion oder ein langer Schritt offen ist (je Plug-in höchstens einer; Fehler `transaction-open`).
3. **`set(section)`** und **`remove()`** gehen nur zwischen `begin` und `commit`. Mehrere `set` in einer Transaktion ergeben einen Schritt mit dem letzten Stand. `remove()` entfernt den eigenen Abschnitt.
4. **`commit()`** macht daraus genau einen Rückgängig-Schritt; das Dokument gilt als geändert. Ohne Änderung (oder mit denselben Bytes) entsteht kein Schritt. Wurde das Tab seit `begin` gewechselt oder geschlossen, gibt `commit` den Fehler „Das Dokument wurde seit „begin“ gewechselt oder geschlossen; nichts wurde geändert.“ Der Schritt wird gleich nach dem Aufruf angewendet; `commit` meldet vorher schon Ok (das Programm hat alles vorab geprüft).
5. **`rollback()`** verwirft die offene Transaktion. Endet ein Aufruf mit offener Transaktion (normal, mit Fehler, Absturz oder Frist), rollt das Programm sie zurück: Nichts wird geändert. Nur ein [langer Schritt](#lange-schritte) bleibt über das Ende des Aufrufs offen.
6. **Rückgängig und Wiederherstellen**, die den Abschnitt ändern, melden `on-document(changed-by-undo)`; das Plug-in liest dann mit `get()` neu. Ebenso nach `opened`, `switched` und `closed`. Diese Ereignisse dürfen nur lesen.
7. **Grenzen:** 64 MiB je Abschnitt, alle Plug-in-Abschnitte eines Dokuments zusammen 512 MiB; darüber gibt `set` einen Fehler.
8. Für Dokument, Baum und Befehle braucht ein Plug-in **kein Recht**.

### Schema und Umstellen

Mit `document-schema = n` in der `plugin.toml` sagt das Plug-in, welches Schema es schreibt. Beim Öffnen eines Dokuments gilt:

| Schema im Dokument | Was passiert |
| --- | --- |
| gleich | nichts |
| älter | `section-upgrade(old-schema, bytes)` stellt um, **bevor** der Stand in den Rückgängig-Verlauf kommt; das Ergebnis bekommt das neue Schema, das Dokument gilt als geändert |
| älter, Plug-in läuft noch nicht (lädt, aus, ausgefallen) | Die Umstellung steht aus: Abschnitt gesperrt, `get()` liefert `none`, Hinweis „werden umgestellt, sobald {Plug-in} läuft“. Sobald das Plug-in läuft, wird umgestellt: Steht der Verlauf noch auf dem Öffnungsstand, ersetzt das Ergebnis ihn, sonst wird es ein eigener Rückgängig-Schritt „Daten von {Plug-in} umgestellt“; danach kommt `on-document(changed-by-undo)` |
| älter, Umstellen scheitert (Fehler, Absturz, Ergebnis über den Grenzen) | Abschnitt nur lesbar (`get()` geht, `set`/`remove` geben Fehler), Hinweis „konnte nicht umgestellt werden“ |
| neuer | Abschnitt nur lesbar, Hinweis „mit einer neueren Version erstellt“ |

`section-upgrade` darf nur lesen und arbeitet nur mit den übergebenen Bytes; `document.get()` liefert währenddessen keinen festgelegten Stand. Ohne `document-schema` prüft das Programm das Schema nicht.

Ein Update des Plug-ins bei offenem Dokument wirkt wie das Öffnen: Nennt die neue Fassung ein höheres `document-schema`, wird jeder ältere Abschnitt in den offenen Dokumenten umgestellt (derselbe Weg wie oben, auch als eigener Rückgängig-Schritt). Dasselbe gilt bei jedem neuen Start eines Plug-ins (erster Start in der Sitzung, nach Abschalten oder Wiederinstallieren), wenn ein offenes Dokument einen älteren Abschnitt trägt (etwa weil das Plug-in erst nach dem Öffnen installiert oder vor dem Einschalten aktualisiert wurde): Der Abschnitt und alle Bilder im Verlauf mit altem Schema werden gesperrt, danach umgestellt. Lässt sich ein ausstehender Abschnitt danach nicht umstellen (die neue Fassung hat ein älteres oder kein `document-schema`), bleibt er gesperrt, und die Statuszeile nennt den Grund.

Ein nur lesbarer oder gesperrter Abschnitt bleibt beim Speichern Byte für Byte erhalten. Nimmt der Nutzer den Schritt „Daten von … umgestellt“ zurück, ist der Abschnitt bis zum erneuten Öffnen gesperrt, und `get()` liefert die alten Bytes im alten Schema; prüfe darum immer `schema`.

### Fehlende Plug-ins und beschädigte Daten

- Öffnet jemand ein Dokument mit Daten eines Plug-ins, das nicht installiert ist, bleiben die Daten unverändert erhalten und werden mitgespeichert. Der Nutzer sieht einen Hinweis und im Browser einen grauen Knoten „{id} (nicht installiert)“; dessen Rechtsklick bietet „Daten entfernen …“ (ein normaler Rückgängig-Schritt; frühere Versionen behalten die Daten).
- Fehlt die Datei eines Abschnitts oder stimmt ihre Prüfsumme nicht, öffnet sich das Dokument mit Hinweis; der Abschnitt bleibt als „beschädigt“ mit seinem Verweis erhalten, `get()` liefert `none`, `set`/`remove` geben Fehler. Auch bei installiertem Plug-in zeigt der Browser dafür einen grauen Knoten „{Name} (Daten beschädigt)“ mit „Daten entfernen …“ (gleiche Rückfrage, ein Rückgängig-Schritt); danach kann das Plug-in wieder neu schreiben. Beschädigte Abschnitte zählen nicht zur Grenze von 512 MiB.

### Ablage in der Datei (Format 24)

Ein Dokument mit Plug-in-Abschnitten wird im Dateiformat 24 gespeichert. Die Versionsdatei nennt je Plug-in Schema, Datei und Größe; die Bytes liegen in `<dokument>.pcad/plugin-daten/<sha256>.bin` (64 Kleinbuchstaben-Hex-Zeichen). Gleiche Bytes liegen nur einmal auf der Platte, auch über viele Versionen. Dateien, auf die keine Version und keine Autosicherung mehr verweist, werden beim Löschen von Versionen aufgeräumt. Ein Dokument ohne Abschnitte wird wie bisher bytegleich im alten Format geschrieben.

## Lange Schritte

Manches dauert länger als ein Aufruf, soll aber **ein** Rückgängig-Schritt werden (ein Ziehen, ein Werkzeug mit Zwischenständen, ein Ergebnis über mehrere Ereignisse):

```rust
document::begin_long("schritt-verschieben", &[])?; // bleibt nach dem Aufruf offen
// … in späteren schreibenden Aufrufen (Befehl, Fläche, Dialog, on-job):
document::set(&zwischenstand)?;                   // beliebig oft
// … am Ende:
document::commit()?;                              // ein Schritt mit dem letzten Stand
// oder document::rollback();                     // ohne Spur
```

- `begin-long(label-key, args)` öffnet einen Schritt, der über das Ende des Aufrufs hinaus offen bleibt. `set`, `remove`, `commit` und `rollback` wirken in jedem späteren **schreibenden** Aufruf auf ihn; `document.get` liefert dem Plug-in den Stand mit den offenen Änderungen.
- Je Plug-in ist höchstens ein Schritt offen (kurz oder lang); ein weiteres `begin`/`begin-long` gibt `transaction-open`.
- **Abbruchregel** (wie in Fusion, wo Strg+Z einen offenen Befehl abbricht): Das Programm **verwirft** einen offenen langen Schritt, wenn der Nutzer Rückgängig oder Wiederherstellen auslöst (eine Regel für Strg+Z und Strg+Y: Der Druck bricht zuerst alles Laufende ab, offene lange Schritte und Werkzeuge der Zeichenfläche mit `tool-ended(cancelled)`, und nimmt dabei keinen Schritt zurück; erst der nächste Druck springt im Verlauf; läuft nichts, springt er gleich), das Tab wechselt oder schließt, eine Skizze öffnet, ein Wahlmodus beginnt (das Dokument lässt sich dann für Plug-ins nicht ändern: alte Version, Export) oder das Dokument neu lädt; das geschieht gleich, nicht erst beim nächsten Aufruf. Das Plug-in bekommt dann `on-document(step-cancelled)` (nur lesend) und räumt seine Werkzeuge auf. Endet das Plug-in (Ausfall, Neu starten, Abschalten, Entfernen, Update), verwirft das Programm den Schritt ebenfalls, die alte Instanz bekommt aber nichts mehr; nach einem Neustart bekommt die neue Instanz nur `init` (und gegebenenfalls `recovered`). Im Verlauf bleibt nichts.
- Speichern während eines offenen Schritts speichert den Stand ohne ihn.
- Solange ein langer Schritt offen ist, wartet jedes `on-job` des Plug-ins, bis er mit `commit` oder `rollback` endet: Ein Job-Ergebnis mischt sich nie in einen offenen Schritt.
- Muster aus `beispiel-flaeche`, wie „Verschieben“ in Fusion: Der Befehl „Rechtecke verschieben“ ruft `begin-long`. Jedes Ziehen der Auswahl (`drag-finished`) ist danach ein Zwischenstand (`set`), den das Plug-in sofort aus `document.get` zeichnet; Eingabe (`key("Enter")` auf der Fläche) oder „Verschieben beenden“ ruft `commit` (ein Schritt „Rechtecke verschieben“), Esc auf der Fläche (`escape`) oder „Verschieben abbrechen“ `rollback`. Bei `step-cancelled` verlässt es den Befehl und zeichnet aus dem Abschnitt neu. Die Zeichenfläche zieht selbst (mit Fang) und meldet nur das Loslassen; Esc mitten im Ziehen bricht nur dieses Ziehen ab und erreicht das Plug-in nicht. Freies Ziehen ohne den Befehl bleibt ein einzelner Schritt (`begin`/`commit`).

## Kennung und Stand des Dokuments

`document.state()` liefert `none` (kein Dokument offen) oder `doc-state { doc, section, model }`:

- `doc` kennzeichnet das Dokument (das Tab) in dieser Sitzung.
- `section` zählt jede Änderung am eigenen Abschnitt (eigene Commits, Rückgängig, Wiederherstellen, Öffnen und Neuladen der Datei).
- `model` zählt jede Änderung am Dokument überhaupt, auch die des Plug-ins.
- Ein Tab-Wechsel zählt nicht. Die Zahlen gelten nur in dieser Sitzung; speichere sie nicht.

## Hintergrund-Aufgaben (Jobs)

Lange Rechnungen laufen in einem Job, damit die Oberfläche flüssig bleibt (Aufrufe der Oberfläche bleiben unter 200 ms, auch bei vier laufenden Jobs):

```rust
// In einem schreibenden Aufruf der Hauptinstanz (Befehl, Dialog, Fläche, on-job):
let id = job::start("raster", &eingabe, "raster-job", &[], Watch::Section)?;

// In der Job-Instanz:
fn run_job(kind: String, input: Vec<u8>) -> Result<Vec<u8>, String> {
    for i in 0..n {
        if job_ctx::cancelled() { return Err("abgebrochen".into()); }
        job_ctx::progress(Some(i as f32 / n as f32));
        // … rechnen …
    }
    Ok(ergebnis)
}

// Wieder in der Hauptinstanz:
fn on_job(id: JobId, outcome: JobOutcome) {
    if let JobOutcome::Done(bytes) = outcome { /* begin, set, commit: ein eigener Schritt */ }
}
```

Regeln:

1. **Starten:** `job.start(kind, input, label-key, label-args, watch)` nur in schreibenden Aufrufen der Hauptinstanz. `kind` wählt im Plug-in, was gerechnet wird; `input` höchstens 64 MiB; `label-key` mit Argumenten ist der Text des Balkens in der Statuszeile. `watch` ungleich `none` ohne offenes Dokument gibt `no-document`.
2. **Eigene Instanz:** Jeder Job läuft in einer eigenen Instanz desselben Moduls in einem eigenen Faden, mit frischem Speicher und **ohne `init`**; statische Daten der Hauptinstanz sieht er nicht. Was der Job braucht, steckt in `input` (Dateigriffe des Plug-ins gelten auch im Job, nur lesend).
3. **Was ein Job darf:** `log`, `i18n`, `job-ctx`, `files` nur lesend, `data` (lesen und schreiben) und die Uhren. Alles andere (`ui`, `document`, `canvas`, `model`, `net`, `folder`, `clipboard`, `settings`, `rights`, `job.start`) gibt den Fehler `not-in-job`; Funktionen ohne Ergebnis werden übergangen und protokolliert.
4. **Grenzen:** höchstens 4 Jobs gleichzeitig je Plug-in, weitere warten in einer Schlange (höchstens 16, sonst `too-many-jobs` beim Start). Die Eingaben aller wartenden und laufenden Jobs eines Plug-ins zusammen höchstens 256 MiB (sie liegen bis zum Ende des Jobs im Programm, außerhalb von `memory-mb`); darüber ebenfalls `too-many-jobs`. Ebenso, wenn 64 Jobs gestartet, aber noch nicht an `on-job` zugestellt sind (laufend, wartend oder fertig mit wartendem Ergebnis, auch abgebrochene): Ergebnisse warten, solange ein langer Schritt offen oder das Dokument gesperrt ist. Warten mehr als 64 Ergebnisse oder 256 MiB, wird das älteste zu `cancelled`. Je Bild gehen höchstens 16 Ergebnisse an `on-job`, der Rest in den nächsten Bildern. Ergebnis höchstens 64 MiB. Für `run-job` gibt es keine 5-s-Grenze.
5. **Abbrechen:** Der Knopf „Abbrechen“ in der Statuszeile (er gilt dem gezeigten, jüngsten Job) oder `job.cancel(id)` setzt das Merkmal, das `job-ctx.cancelled()` liefert. Ist der Job nach **2 s** nicht zurück, beendet das Programm seine Instanz hart. Ergebnis: `cancelled`.
6. **Ergebnis:** `on-job(id, outcome)` kommt in der Hauptinstanz, in der Reihenfolge, in der die Jobs enden, mit den Diensten des aktiven Tabs; es ist ein schreibender Aufruf (Grenzen wie ein Befehl). Ein `commit` darin wird ein **eigener** Rückgängig-Schritt. `done(bytes)`: das Ergebnis; `failed(text)`: `run-job` gab einen Fehler; `cancelled`; `crashed(text)`: Falle, Speicher voll („Speicher voll“) oder harter Abbruch – **kein Ausfall** des Plug-ins, es läuft weiter; `stale`: siehe 7.
7. **Veraltet:** Mit `watch = section` bzw. `document` merkt sich das Programm beim Start den [Stand](#kennung-und-stand-des-dokuments). Unmittelbar vor `on-job` (nicht beim Ende des Jobs) prüft es: Ist das Dokument des Jobs nicht das aktive Tab, oder ist der Zähler `section` bzw. `model` weitergelaufen, wird aus `done` ein `stale`, und das Programm schreibt nichts. Ein Wechsel weg und zurück vor der Zustellung macht nichts veraltet. Mit `watch = none` kommt immer `done`. Rechne bei `stale` neu, wenn es passt (`beispiel-flaeche` startet höchstens dreimal neu und meldet dann „Ergebnis veraltet“).
8. **Offener langer Schritt:** `on-job` wartet, solange das Plug-in einen [langen Schritt](#lange-schritte) offen hat.
9. **Ende des Plug-ins** (Ausfall, Neu starten, Abschalten, Entfernen, Update, Programmende): alle Jobs enden hart; für sie kommt kein `on-job` mehr.
10. **Speicher:** Job-Instanzen zählen zum selben `memory-mb` wie die Hauptinstanz. Reicht das Budget schon beim Anlegen nicht, endet der Job mit `crashed` („Speicher voll“).
    **Achtung:** Hauptinstanz und Jobs teilen sich ein Konto. Bemiss `memory-mb` mit den Jobs im Blick (bis zu 4 laufen gleichzeitig, jeder mit eigenem Speicher samt Eingabe): Belegen die Jobs das Budget, und die Hauptinstanz braucht dann mehr, als übrig ist, ist das für die Hauptinstanz ein **Ausfall** (wie jeder Speicherüberlauf dort), nicht nur ein `crashed` eines Jobs.

## Knoten im Modellbrowser

`tree()` liefert die Knoten des Plug-ins für das **aktive** Dokument als flache Liste in Anzeigereihenfolge:

```rust
fn tree() -> Vec<TreeNode> {
    if document::get().is_none() {
        return Vec::new();                         // keine Knoten, keine Wurzel
    }
    vec![TreeNode {
        id: "zaehler".into(),                      // eindeutig, kommt in on_tree zurück
        parent: None,                              // oder Some(id eines früheren Knotens)
        label: i18n::text("hallo-knoten", &[("n".into(), zaehler().to_string())]),
        icon: None,                                // oder Some("zaehler") für icons/zaehler.png
        visible: None,                             // Some(true/false) zeigt ein Auge
        commands: vec!["zaehlen".into()],          // Befehle im Rechtsklick
    }]
}
```

- Liefert `tree()` mindestens einen Knoten, steht im Browser eine Wurzel mit dem Namen des Plug-ins, darunter die Knoten. Eine leere Liste zeigt nichts.
- `parent` nennt einen **früheren** Knoten der Liste (WIT kennt keine verschachtelten Typen). Die Wurzel des Plug-ins beginnt aufgeklappt, Zweige mit Kindern darunter beginnen zugeklappt; aufgeklappt wird über das Dreieck.
- Das Programm fragt `tree()` neu ab nach jedem `commit`, nach Rückgängig/Wiederherstellen, beim Tab-Wechsel, Öffnen und Schließen, beim Start des Plug-ins und nach Auge oder Befehl am Knoten. Sonst gilt die gemerkte Liste (je Tab und Plug-in). Ändert sich der Baum aus anderem Grund, löst ein `commit` die Neuabfrage aus.
- `label` ist fertiger Text (über `i18n::text` übersetzen). `icon` ist ein Dateiname aus `icons/` im Paket, mit oder ohne `.png` bzw. `.svg`, ohne Pfadteile; PNG mit höchstens 256 × 256 Pixeln und 256 KiB oder ein SVG (siehe [SVG-Symbole](#svg-symbole)), sonst nimmt das Programm das Standardsymbol.
- Ereignisse in `on-tree(node, event)`:
  - `select`: Klick auf die Zeile (darf nur lesen).
  - `set-visible(bool)`: Klick auf das Auge. Das Plug-in merkt sich den Zustand und liefert ihn beim nächsten `tree()` in `visible`.
  - `command(id)`: Befehl aus dem Rechtsklick. Angeboten werden nur Befehle aus `commands`, die das Plug-in in `init` angemeldet hat (Beschriftung aus der Anmeldung). Das Plug-in bekommt **nicht** `run-command-in`, sondern `on-tree(node, command(id))` und weiß so, an welchem Knoten der Befehl gewählt wurde; Transaktionen gehen hier wie in `run-command-in`.
- Grenzen: höchstens 10 000 Knoten, Tiefe 32, Texte (Kennung, Beschriftung, Symbol, Befehl) je 256 Bytes, 32 Befehle je Knoten, Kennungen nicht leer und eindeutig. Ein Baum über den Grenzen wird abgelehnt (keine Knoten). Zusammen höchstens 16 MiB (Texte plus Verwaltung im Programm, etwa 128 Bytes je Knoten und 24 je Befehl); einen größeren Baum hebt das Programm gar nicht, es hält das Plug-in an (Ausfall „Der Baum ist größer als 16 MiB“).
- Ein ausgefallenes oder ausgeschaltetes Plug-in hat keine Wurzel.

## Dialogbausteine

Ein Dialog (`ui.open-dialog`) besteht aus Feldern (`field`: Kennung, Schlüssel der Beschriftung, Art). Die Arten:

| Art (`field-kind`) | Darstellung | Wert im Ereignis (`field-value`) |
| --- | --- | --- |
| `label` | nur die Beschriftung | – |
| `text(start)` | Textfeld | `text(string)` |
| `number(number-field)` | Formelfeld wie in den eingebauten Dialogen (fx, Parameter des Dokuments). `unit`: `none`, `length` (Anzeige in mm oder Zoll nach Einstellung), `angle` (Grad); `value` in mm bzw. Grad, `formula` als Starttext | `number((wert, formel))`: Wert in mm bzw. Grad, dazu der Formeltext wie eingegeben (leer bei einer bloßen Zahl). Eine ungültige Formel zeigt einen Fehler unter dem Feld und sperrt OK |
| `toggle(an)` | Haken | `toggle(bool)` |
| `choice((einträge, gewählt))` | Auswahlliste | `choice(id)` |
| `buttons((einträge, gewählt))` | Knopfgruppe (einer gewählt) | `choice(id)` |
| `table((spalten, zeilen, gewählt))` | Tabelle mit Kopfzeile; eine Zeile wählbar, ab 12 Zeilen rollbar | `table(option<zeilen-id>)` |
| `group((titel-key, zugeklappt, feld-ids))` | aufklappbare Gruppe; die genannten Felder stehen in `dialog.fields` und erscheinen nur in der Gruppe | – |
| `separator` | Trennlinie | – |
| `pick(sketch \| profile)` | Knopf „Auswählen“ / „1 ausgewählt“; startet den Wahlmodus in der Ansicht | `picked(none \| sketch(id) \| profile((skizze, index)))` |

- `option-item` hat Kennung und Schlüssel der Beschriftung; Spalten (`column`) ebenso, die Zellen einer Zeile (`row`) sind fertiger Text.
- `changed` kommt bei jeder Änderung eines Felds, `ok` mit allen Werten, `cancel` beim Schließen ohne OK.
- **„Im Modell wählen“ (`pick`)** braucht das Recht `model-read` (ohne Recht ist der Knopf gesperrt, Hinweis „Braucht das Recht „Modell lesen“.“). Skizzen wählt man über ihre Kurven oder Punkte, Profile in jeder sichtbaren fertigen Skizze; der Index ist die Stelle in `model.profiles(skizze)`. Esc, Rechtsklick oder ein zweiter Klick auf den Knopf brechen ab und behalten den alten Wert. Das Wählen endet auch, wenn ein anderer Befehl oder Wahlmodus beginnt oder das Tab wechselt; ein Plug-in-Wählen beendet umgekehrt andere Wahlmodi. Während eine Skizze offen ist, ist der Knopf gesperrt („Erst die Skizze fertig stellen.“). Es wählt immer nur ein Dialog zugleich.
- Bei Zoll stehen bloße Zahlen in einer Formel für Zoll; öffnet ein Dialog nach einem Einheitenwechsel neu, liest das Feld seinen Text in der neuen Einheit.
- Grenzen: höchstens 200 Felder, jede Zeichenkette (Kennung, Schlüssel, Textwert) höchstens 1 KiB, Feld-Kennungen nicht leer und nicht doppelt, höchstens 200 Einträge je Liste, Tabellen höchstens 10 000 Zeilen und 32 Spalten; sonst gibt `open-dialog` einen Fehler zurück.

## Datei-Dialog

```rust
let filter = FileFilter { label_key: "hallo-textdateien".into(), extensions: vec!["txt".into()] };
let anfrage = ui::choose_file(FileMode::Open, &[filter], "");   // oder FileMode::Save, "name.txt"
// später in on_result(anfrage, RequestResult::File(griff)):
let bytes = files::read(griff)?;                                 // bzw. files::write(griff, &bytes)
```

- `choose-file(mode, filters, suggested)` zeigt den Datei-Dialog des Programms (Start in „Dokumente“) und liefert eine Anfragekennung. Die Antwort kommt über `on-result`: `file(griff)`, `cancelled` oder `failed(text)` (der Dialog ließ sich nicht zeigen, etwa weil schon einer offen ist; `text` ist der Grund für den Nutzer).
- Kein Recht nötig: Der Nutzer wählt die Datei selbst. Der Griff gilt nur für diese Datei und nur für die laufende Instanz (nach einem Neustart des Plug-ins ist er ungültig); je Instanz merkt sich das Programm höchstens 1024 Griffe, der älteste fällt weg.
- `files.read` geht mit jedem Griff, `files.write` nur mit einem Griff aus „Speichern“ („Diese Datei wurde zum Öffnen gewählt, nicht zum Speichern.“). Beim Speichern fragt der Dialog vor dem Überschreiben; geschrieben wird atomar (erst eine Hilfsdatei, dann umbenannt). Fehlertexte nennen keine Pfade.
- Filter: höchstens 16, je Filter höchstens 16 Endungen. Endungen ohne Punkt, nur `a`–`z`, `0`–`9`, `_` und `-` (Großbuchstaben werden klein; anderes wie `tar.gz` fällt weg). Mehrere Filter werden zu einer Liste zusammengelegt (es gibt keine Filterwahl). Ohne Endungen zeigt der Dialog alle Dateien, und „Speichern“ hängt keine Endung an.
- Je Instanz ist höchstens ein Datei-Dialog zugleich offen („Es ist schon ein Datei-Dialog offen.“).
- Grenze: 64 MiB je `read`/`write`; größere Dateien in Stücken (nächster Abschnitt).

## Dateien in Stücken

```rust
// Lesen (jeder Griff), hier in Stücken zu 1 MiB:
let groesse = files::size(griff)?;
let mut pos = 0;
while pos < groesse {
    let stueck = files::read_at(griff, pos, 1 << 20)?; // am Ende kürzer, danach leer
    if stueck.is_empty() { break; }
    pos += stueck.len() as u64;
    // … auswerten (eine Zeile kann über einer Stückgrenze liegen) …
}
// Schreiben (nur Griff aus „Speichern“):
files::append(griff, &kopf)?;          // in eine Zwischendatei neben dem Ziel
files::append(griff, &rumpf)?;
files::finish(griff)?;                 // ersetzt das Ziel atomar
// bei einem Fehler: files::abort(griff) – das Ziel bleibt, wie es war
```

- `size(griff)` und `read-at(griff, offset, len)`: höchstens 64 MiB je Aufruf; am Dateiende kürzer, danach leer.
- `append(griff, bytes)` schreibt an eine Zwischendatei `<ziel>.<plugin-id>.planora-part` neben dem Ziel (mit der Kennung des Plug-ins, damit zwei Plug-ins auf demselben Ziel nie eine Zwischendatei teilen) (höchstens 64 MiB je Aufruf, die ganze Datei höchstens 16 GiB); `finish(griff)` benennt sie atomar in das Ziel um. Bis `finish` bleibt das Ziel unverändert. `abort(griff)` oder das Ende der Instanz (Ausfall, Neustart, Abschalten, Programmende) löscht die Zwischendatei; eine halbe Datei am Ziel gibt es nie. `finish` oder `abort` ohne vorheriges `append` gibt `not-appending`.
- Misslingt in `finish` nur das Umbenennen (unter Windows etwa, weil das Ziel in einem anderen Programm offen ist), bleiben Zwischendatei und Anhang stehen: Ein späteres `finish` versucht es erneut, weiteres `append` hängt an. Erst `abort` oder das Ende der Instanz verwirft sie.
- `append` und `finish` nur mit einem Griff aus „Speichern“ und nur in schreibenden Aufrufen; Jobs lesen nur.
- Nach einem harten Absturz des Programms kann neben dem Ziel eine `<ziel>.<plugin-id>.planora-part`-Datei liegen bleiben; das Ziel selbst bleibt heil, das nächste `append` desselben Plug-ins auf dasselbe Ziel überschreibt sie. Ebenso kann neben dem Ziel eines `files.write` oder `folder.write` eine Zwischendatei `<ziel>.<Prozess>-<Zähler>.tmp` liegen bleiben (das atomare Schreiben legt sie an und benennt sie um); das Ziel bleibt auch dann heil, die Datei darf gelöscht werden. Liegt dort statt einer Datei ein Verweis (symbolischer Link, Junction), lehnt `append` ab.
- `files.write` bleibt für ganze Dateien bis 64 MiB (atomar).

## Ordner (Recht `fs-folder`)

Für eine Bibliothek aus vielen Dateien (etwa Bauteile) gibt der Nutzer dem Plug-in einen Ordner frei:

1. Das Plug-in ruft `rights.request(fs-folder)`. Die Nachfrage enthält „Ordner wählen …“ und den Haken „auch schreiben“; „Erlauben“ und „Nur diesmal“ gehen erst mit gewähltem Ordner.
2. Danach arbeiten `folder.list(rel)`, `folder.read(rel)` und `folder.write(rel, bytes)` relativ zu diesem Ordner. `folder.write` braucht den Haken „auch schreiben“ („In diesem Ordner darf das Plug-in nicht schreiben.“).

Regeln:

- Pfade sind relativ und nutzen `/` (auch unter Windows). Abgelehnt werden `\`, `:`, `..`, `.`, leere Teile, Teile, die auf Punkt oder Leerzeichen enden, Gerätenamen (`CON`, `NUL`, `COM1` …), Steuerzeichen und Pfade über 1 KiB. Der leere Pfad `""` meint den Ordner selbst (für `list`).
- Verweise (symbolische Links, Junctions) unter dem Ordner sind verboten („Verweise … sind nicht erlaubt.“); was nach dem Auflösen außerhalb liegt, wird abgelehnt. Der gewählte Ordner selbst darf ein Verweis sein.
- `list` liefert die Namen der Einträge eines Unterordners (höchstens 10 000), Ordner mit `/` am Ende; Verweise erscheinen nicht.
- `read` und `write` höchstens 64 MiB je Aufruf; `write` schreibt atomar.
- In Stücken wie bei `files`: `size(rel)`, `read-at(rel, offset, len)`, `append(rel, bytes)`, `finish(rel)`, `abort(rel)`; `append` und `finish` brauchen den Haken „auch schreiben“.
- Nimmt der Nutzer das Recht im Fenster „Zusatzmodule“ zurück, geben alle `folder.*` den Fehler „Das Recht „…“ wurde zurückgenommen.“; es gibt keine offenen Griffe, jeder Aufruf prüft neu.
- Fehlertexte nennen keine absoluten Pfade.

## Eigener Datenordner

Jedes Plug-in hat einen eigenen Ordner für Einstellungen, Vorlagen und Zwischenergebnisse, **ohne Recht und ohne Rückfrage**:

```rust
data::write(Area::Data, "einstellungen.txt", b"gitter=1\n")?;  // bleibt
let vorschau = data::read(Area::Cache, "raster-1234.bin");      // darf fehlen
```

- Zwei Bereiche: `data` (bleibt) und `cache` (Zwischenspeicher; der Nutzer darf ihn jederzeit leeren, auch während das Plug-in läuft – rechne mit fehlenden Dateien).
- Ort: `%APPDATA%\PlanoraCAD\plugin-data\<plugin-id>\data` bzw. `…\cache` unter Windows, unter Ubuntu neben dem Plug-in-Ordner (`~/.local/share/planora-cad/plugin-data/<plugin-id>/…`). Das Plug-in sieht nur relative Pfade.
- Funktionen je mit `area` und relativem Pfad: `list`, `size`, `read`, `read-at`, `write` (atomar), `append`/`finish`/`abort` (wie bei [Dateien in Stücken](#dateien-in-stücken)), `remove`; `usage()` liefert die Belegung beider Bereiche in Bytes (Zwischendateien zählen mit).
- Pfade wie beim [Ordner](#ordner-recht-fs-folder): `/` als Trenner, kein `..`, keine absoluten Pfade, Laufwerksbuchstaben oder Gerätenamen, keine Verknüpfungen oder Junctions; ein Ausbruch gibt „Der Pfad liegt außerhalb des eigenen Datenordners.“.
- Obergrenze: `data-mb` aus der `plugin.toml` (Standard 1024, höchstens 16384) für beide Bereiche zusammen; geprüft bei jedem `write` und `append`, darüber `data-full`.
- Zwischendateien heißen `<ziel>.planora-part`; übrig gebliebene löscht das Programm beim Start des Plug-ins.
- Auch Jobs dürfen lesen und schreiben (etwa einen Zwischenspeicher füllen). Einen Anhang (`append` bis `finish`) setzt nur fort, wer ihn begonnen hat: die Hauptinstanz oder genau dieser Job; für alle anderen gibt `append` und `finish` den Fehler „An diese Datei schreibt gerade ein anderer Teil des Plug-ins …“, `abort` lässt ihn stehen. Endet ein Job (fertig, abgebrochen, abgestürzt oder hart beendet), verfallen seine nicht abgeschlossenen Anhänge samt Zwischendatei; sie zählen dann auch nicht mehr zur Belegung. Schließe einen Anhang im Job also immer mit `finish` ab.
- Ein **Update** behält Daten und Zwischenspeicher; **Entfernen** des Plug-ins löscht beides.
- In den Details des Plug-ins (Fenster „Zusatzmodule“) stehen „Daten: … · Zwischenspeicher: …“ und der Knopf „Zwischenspeicher leeren“.

## Datum und Uhrzeit

- Die Wanduhr (`std::time::SystemTime`, WASI) liefert die echte Zeit in **ganzen Sekunden**, UTC, in Haupt- und Job-Instanzen; kein Recht nötig. Die Zeitzone erfährt das Plug-in nicht; schreibe Zeitstempel als UTC (etwa `2026-11-28T15:04:05Z`). `beispiel-flaeche` rechnet das Datum ohne Bibliothek aus den Tagen seit 1970 (`utc_jetzt`).
- Die Monotonuhr (`std::time::Instant`) ist auf 1 ms gerundet.

## Modell lesen (Recht `model-read`)

```rust
for s in model::sketches()? {                       // alle Skizzen des aktiven Dokuments
    let profile = model::profiles(s.id)?;           // Fehler bei unterdrückter Skizze
    // s.name, s.plane.origin / x_dir / normal in mm
}
```

- `sketches()` liefert alle Skizzen des aktiven Dokuments: `id` (bleibt für die Skizze gleich), `name` und die Lage der Ebene (`placement`: Ursprung, x-Richtung, Normale; mm, Weltkoordinaten). 3D-Skizzen stehen mit in der Liste.
- `profiles(id)` liefert die geschlossenen Profile der Skizze in derselben Reihenfolge wie beim Wählen im Dialog (`pick(profile)` liefert den Index darin). Jedes Profil hat eine äußere Schleife und Löcher aus Segmenten in Skizzenkoordinaten (mm):
  - `line((x1, y1, x2, y2))`
  - `arc((cx, cy, r, start, end, ccw))`: Winkel in Grad in [0, 360), ein Vollkreis immer 0 bis 360; `ccw` = gegen den Uhrzeigersinn.
  - `polyline(punkte)`: Splines, Ellipsen und Kegelschnitte, angenähert mit höchstens 0,01 mm Abweichung (Anfang und Ende genau).
  - Die äußere Schleife läuft gegen den Uhrzeigersinn, Löcher im Uhrzeigersinn. Bei 3D-Skizzen gibt es nur die ebenen Profile in der Skizzenebene.
- Fehler: unbekannte Kennung („Keine Skizze mit der Kennung … im aktiven Dokument.“), unterdrückte oder fehlerhafte Skizze („… ist nicht berechnet“), mehr als 1 000 000 Punkte oder geschätzt über 64 MiB („… sind zu groß für ein Plug-in“).
- `on-model(changed)` meldet höchstens einmal je Bild die Kennungen (sortiert) der Skizzen, die neu sind, gelöscht wurden oder deren Profile, Ebene oder Name sich geändert haben, **und** die Kennungen von Körpern (siehe unten), die neu sind, verschwanden oder sich geändert haben **können**. „Können“ heißt: Der Ergebnisstand eines Körpers kann sich auch bewegen, wenn sich ein anderer Körper geändert hat (hinter Verschieben, Verrechnen oder Verrunden); das Programm meldet dann lieber einmal zu viel. Wer den Körper braucht, liest ihn mit `bodies()` neu und vergleicht selbst. Es gilt nur für das aktive Tab; ein Tab-Wechsel meldet `on-document(switched)` und kein `on-model`. `on-model` bekommt nur ein Plug-in, das `model-read` gerade hat (auch „Nur diesmal“).
- **Körper lesen:** `bodies()` liefert alle sichtbaren Körper des aktiven Dokuments als `body-info`: `id`, `name`, `owner` (die Kennung des Plug-ins, das den Körper gebaut hat; `none` bei Körpern des Nutzers), die Hülle `min`/`max` in Weltkoordinaten (mm) und das `volume` in mm³ (`none` bei Netz-Körpern). **Die Kennung ist die `FeatureId` des Features, das den Körper angelegt hat**, überall dieselbe: in `bodies()`, `bodies.insert`, `ctx.target` bei `tree.body`, `pick-kind::body` und `on-model`. Verschieben, Verrunden oder Bohren ändern sie nicht. Verrechnet der Nutzer den Körper in einen anderen, ist er kein eigener Körper mehr (seine Kennung ist dann unbekannt); der Zielkörper behält seine Kennung. Hat ein Feature mehrere Körper (eine Extrusion mehrerer Profile), steht es als **ein** Eintrag da: Hülle vereinigt, Volumen summiert. Das Volumen in `bodies()` kommt aus der Zerlegung in Dreiecke (rund, nicht genau); `interference` rechnet mit den genauen Masseneigenschaften, beide Zahlen weichen darum leicht voneinander ab.
- `distance(a, b)` liefert den kleinsten Abstand der beiden Körper in mm (0 bei Berührung oder Überschneidung), `interference(a, b)` das Volumen der Überschneidung in mm³ (0, wenn sich beide nicht durchdringen). Ein Netz-Körper hat kein Volumen: `interference` mit ihm liefert `unsupported: …`; `distance` geht, aber ein Netz-Körper **innerhalb** eines Volumenkörpers hat einen Abstand größer als 0, weil nur die Oberflächen verglichen werden. Paare, die der Kern nicht messen kann, melden ebenfalls `unsupported: …`. Beide Aufrufe laufen innerhalb des Aufrufs des Plug-ins und zählen zu dessen Frist (siehe [Zeitgrenzen](#zeitgrenzen-und-speichergrenzen)); in einem Job gehen sie nicht (`not-in-job`). **Eine einzelne Boolesche Operation lässt sich nicht unterbrechen**: Meist reißt das Plug-in darum die Frist des Aufrufs, bevor der Abbruch ankommt. Kommt er doch, beginnt der Fehler mit der festen Kennung **`cancelled: `** (danach der übersetzte Text „Die Rechnung wurde abgebrochen, …“); das Plug-in vergleicht den Anfang. Schwere Paare misst man darum nicht in `on-model` oder bei jedem Tastendruck.
- `highlight(körper)` hebt die Körper im Modell hervor (Liste der Kennungen; unbekannte fallen weg, eine leere Liste hebt auf). Die Liste **ersetzt** die letzte Liste dieses Plug-ins; angezeigt wird die Vereinigung der Listen aller Plug-ins. Das Hervorheben endet, wenn das Plug-in endet oder das Tab wechselt, nicht mit dem Aufruf: Das Plug-in hebt selbst auf (etwa beim Schließen des Dialogs).
- **Profile über `key`:** Jedes `profile` hat einen `key` (Text), der das Profil über Änderungen der Skizze hinweg wiedererkennt. `model.profile(skizze, key)` liefert das Profil mit diesem Schlüssel; `ok(none)`, wenn es nicht mehr vorkommt (für das Plug-in eine Warnung, kein Fehler). Vergleiche Profile **nicht** durch Vergleichen der Schlüsseltexte, sondern frage mit `model.profile` nach. Der Schlüssel ist begrenzt (höchstens 1 000 000 Bytes und 10 000 Teile), größere lehnt das Programm ab. `pick(profile)` liefert (Skizze, Index, `key`); `pick-kind::body` wählt einen Körper und liefert `picked::body(kennung)`.
- Ohne Recht geben `model.*` einen Fehler; das Programm pflegt die Modelldaten nur, solange ein laufendes Plug-in `model-read` im Manifest hat und nicht auf Dauer abgelehnt wurde.

## Körper schreiben (Recht `model-write`)

Mit `model-write` setzt ein Plug-in Körper ins Modell. Ein solcher Körper ist ein **Feature im Verlauf** („Plug-in-Körper“) und danach ein gewöhnlicher Körper: Der Nutzer verschiebt, verrechnet, bohrt und exportiert ihn wie jeden anderen, er steht in der Stückliste, und eine Skizze oder ein Feature des Nutzers kann sich an seine Flächen hängen. Das Plug-in liefert nur eine **Bauanleitung** (`body-recipe`) und seine eigenen Werte (`params`); das Programm baut und berechnet den Körper selbst, auch nach dem Öffnen der Datei und wenn das Plug-in fehlt. Das Recht gibt es unter Windows und Ubuntu gleich; beim ersten Gebrauch fragt PlanoraCAD wie bei den anderen Rechten.

```rust
document::begin("zahnrad-einfuegen", &[])?;           // ein Schritt = ein Rückgängig-Schritt
let id = bodies::insert(&recipe, &props, &params)?;   // recipe: BodyRecipe, props: BodyProps
document::commit()?;
```

**Schritt.** `insert`, `replace` und `remove` gelten nur in einem offenen Schritt (`document.begin` oder `begin-long`, auch im Ergebnis eines Jobs in `on-job`); sonst kommt `no-transaction`. `commit` legt alle Änderungen des Schritts als **einen** Rückgängig-Schritt an, `rollback` verwirft sie (auch die Körper). Je Schritt höchstens 1000 Änderungen (`too-many-bodies`) und zusammen höchstens 256 MiB Körperdaten (`step-too-large`): gezählt werden `params`, Netz (12 Bytes je Punkt, 4 je Index), Profilpunkte (8 Bytes je Koordinate) und STEP-Text aller `insert` und `replace` des Schritts, geprüft vor dem Kopieren; ein neuer Schritt beginnt wieder bei null. Vor allem anderen prüft der Host, ob der Aufruf schreiben darf, das Recht `model-write` und den offenen Schritt; danach `params`, das Budget und erst dann die Anleitung. In einem Aufruf, der nur liest, und in `run-job` lässt sich nicht schreiben.

| Aufruf | Wirkung |
| --- | --- |
| `insert(rezept, eigenschaften, params) -> kennung` | legt einen Körper an; die Kennung ist die des neuen Features und gilt schon vor dem `commit` |
| `replace(körper, rezept, eigenschaften, params)` | baut den Körper neu (Bearbeiten); Kennung, Verlaufsplatz und Bezüge des Nutzers bleiben |
| `remove(körper)` | entfernt den Körper |
| `own() -> list<body-info>` | die Körper dieses Plug-ins |
| `insert-compound(anleitung, eigenschaften, params) -> kennung` | seit 1.1: legt einen zusammengesetzten Körper an, siehe [Zusammengesetzte Körper (1.1)](#zusammengesetzte-körper-11) |
| `replace-compound(körper, anleitung, eigenschaften, params)` | seit 1.1: tauscht die Anleitung eines Körpers aus; Kennung, Verlaufsplatz und Bezüge des Nutzers bleiben |

**Besitz.** Ein Plug-in ersetzt und entfernt nur **seine eigenen** Körper (`not-owner` bei fremden, `unknown-body` bei unbekannten oder in einen anderen verrechneten). Ein Körper, den der Nutzer verschoben oder als Ziel mit einem anderen verrechnet hat, bleibt Eigentum des Plug-ins. `remove` eines Körpers, an dem Features des Nutzers hängen, lehnt mit `in-use: …` ab; das Plug-in kann den Nutzer nicht fragen wie das Löschen im Baum. Einen im selben Schritt eingefügten Körper darf das Plug-in dort auch wieder ersetzen oder entfernen. Löscht der **Nutzer** einen Körper des Plug-ins im Baum, erfährt das Plug-in es nur über `on-model` (der Körper fehlt dann in `bodies()`), und nur, wenn es `model-read` hat. `own()` geht auch in lesenden Aufrufen (nur das Recht `model-write` zählt, kein offener Schritt), zeigt aber den Stand beim letzten Veröffentlichen des Programms: Körper des offenen Schritts und eines `commit` im selben Aufruf fehlen bis zum nächsten Aufruf.

**`params`** sind Bytes des Plug-ins (höchstens 1 MiB, sonst `params-too-large`); das Programm liest sie nie. Es speichert sie am Feature und gibt sie bei `on-edit-body` zurück. Das Plug-in legt dort die Werte ab, mit denen es den Körper wieder bearbeiten kann (Zähne, Modul, Dicke, …), und versioniert sein Format selbst. **Prüfe `params` in `on-edit-body` wie fremde Eingaben:** Sie kommen aus dem Dokument, also aus irgendeiner Datei, von einer älteren Version deines Plug-ins oder von jemand anderem. Rechne mit kaputten, zu kurzen oder unbekannten Werten, lies sie robust (Version prüfen, Bereiche begrenzen) und lehne Unbrauchbares mit einer Meldung ab, statt abzustürzen; `beispiel-zahnrad` (`Werte::lesen`) zeigt das.

### Bauanleitung (`body-recipe`)

Alle Längen in **mm**, Winkel in **Grad**. Beim Eintragen prüft das Programm die Anleitung mit demselben Code wie beim späteren Bauen; ein Fehler kommt sofort aus `insert`/`replace` (siehe [Fehlerkennungen](#fehlerkennungen)).

| Rezept | Inhalt |
| --- | --- |
| `extrude` | `plane` (Ursprung, x-Richtung, Normale, Weltkoordinaten in mm), `profile` (äußere Schleife und Löcher, Koordinaten in der Ebene), `depth` (> 0) und `direction`: `one-side` (in Richtung der Normale), `symmetric` (je halbe Dicke zu beiden Seiten), `reverse` (gegen die Normale) |
| `revolve` | `plane`, `profile`, `axis` (x1, y1, x2, y2 in der Ebene) und `angle` (> 0 und höchstens 360). Der Winkel ist der Überstreichwinkel ab 0 Grad; Löcher im Profil, Teilwinkel und Profile ohne Kante auf der Achse gehen. Was der Kern ablehnt (etwa ein Profil auf beiden Seiten der Achse), kommt als `unsupported: …` zurück |
| `step` | `bytes` (eine STEP-Datei als Text, höchstens 64 MiB; alle STEP-Texte eines Dokuments zusammen höchstens 200 MiB) und `pose`. Die Datei muss **genau einen** Körper enthalten, sonst `invalid-recipe: …`. Gleiche Texte liegen nur einmal im Dokument |
| `mesh` | `points` (x, y, z), `indices` (Dreiecke, Dreierliste; jede Nummer muss einen Punkt haben, alle Zahlen endlich, höchstens 50 Millionen Dreiecke) und `pose`. Ein Netz-Körper hat kein Volumen (`volume` ist `none`), geht aber in Anzeige, Verschieben und Export |

**Lage.** `pose` ist eine 3×4-Matrix zeilenweise (links die Drehung, rechts die Verschiebung in mm) und muss **starr** sein: nur Drehung und Verschiebung, kein Skalieren, Scheren oder Spiegeln (sonst `invalid-recipe: …`). `extrude` und `revolve` tragen ihre Lage in `plane`.

**Profil.** Segmente und Schleifen wie bei `model.profiles` (äußere Schleife gegen den Uhrzeigersinn, Löcher im Uhrzeigersinn); die Kontur muss geschlossen sein, Lücken lehnt das Programm ab. Höchstens 1 000 000 Punkte je Profil (Linie 2, Bogen 1, Polylinie je Punkt).

### Eigenschaften (`body-props`)

`name` (nicht leer, höchstens 200 Zeichen), `color` (`none` oder RGBA als `0xRRGGBBAA`), `folder` (Ordner im Baum, höchstens 200 Zeichen) und `note` (Bemerkung für die Stückliste, höchstens 1000 Zeichen; die Stückliste zeigt sie auf 80 Zeichen gekürzt). Farbe, Ordner und Bemerkung gibt es nur bei Körpern von Plug-ins. **Änderungen des Nutzers gewinnen:** Hat der Nutzer Name, Farbe, Ordner oder Bemerkung eines Körpers selbst geändert, lässt `replace` diesen Wert stehen; das Programm merkt sich je Wert, ob der Nutzer ihn gesetzt hat. Nur „Vorgabe“ bei der Farbe gibt den Wert dem Plug-in zurück.

### Bezüge des Nutzers überleben `replace` – wenn die Segmente gleich laufen

Skizzen und Features des Nutzers hängen an den **Flächen** eines Körpers. Das Programm erkennt eine Fläche an ihrer Rolle im Rezept (zum Beispiel: die Seitenfläche des n-ten Segments der äußeren Schleife). Beim `replace` finden die Bezüge ihre Fläche nur dann wieder, **wenn das neue Profil dieselbe Segmentreihenfolge und dasselbe Startsegment hat** wie das alte: dieselben Schleifen in derselben Reihenfolge, in jeder Schleife dasselbe erste Segment, dieselbe Zahl und Art der Segmente. Das **muss das Plug-in sicherstellen**:

- Beginne die Kontur immer an derselben Stelle (etwa am ersten Zahn) und laufe immer in derselben Richtung.
- Ändern sich nur Maße (Dicke, Modul, Lage), bleiben die Rollen gleich und die Bezüge halten.
- Ändert sich die **Zahl** der Segmente oder verschiebt sich das Startsegment, kann ein Bezug seine Fläche nicht mehr finden, und das abhängige Feature meldet einen Fehler, bis der Nutzer den Bezug neu setzt. Wandert nur das Startsegment, folgen die Bezüge der Rolle (der Nummer), nicht der Geometrie: Sie landen dann an einer anderen Fläche.
- Das Programm gleicht **nicht** nach Geometrie ab (das wäre geraten); wer die Reihenfolge ändert, bricht Bezüge.

### Bearbeiten

Doppelklick auf den Körper oder „<Name> bearbeiten“ im Rechtsklick ruft `on-edit-body(body, params)` des besitzenden Plug-ins (`body` ist die Kennung des Features, `params` sind die gespeicherten Werte). Das Plug-in öffnet seinen Dialog; bei OK ruft es in **einem** Schritt `document.begin`, `bodies.replace` und `commit`: ein Rückgängig-Schritt „<Name> bearbeiten“ (den Text setzt das Programm). Bricht der Nutzer ab, ruft das Plug-in nichts auf und es bleibt nichts zurück. Umbenennen, Unterdrücken und Löschen im Baum laufen nicht über `on-edit-body`. Läuft das Plug-in nicht (nicht installiert, abgeschaltet, ausgefallen), meldet die Statuszeile, dass Bearbeiten erst wieder mit dem Plug-in geht; der Körper bleibt benutzbar, wird gespeichert und exportiert, und `params` bleiben erhalten. Am Körper im Baum steht ein Hinweis mit Tooltip (das vorhandene Warnzeichen; die endgültige Form ist noch offen). Kommt das Plug-in mit derselben Kennung zurück, lässt sich der Körper wieder bearbeiten.

### Verlauf, Symbol, Datei

**Verschieben eines Netzkörpers.** Einen Körper mit `mesh`-Anleitung kann der Nutzer verschieben und drehen wie einen Netz-Körper (Ziehen, Position und Drehung in den Eigenschaften; der Maßstab bleibt 1). Das Programm merkt sich diese Lage des Nutzers getrennt von der `pose` der Anleitung; sie gilt statt ihrer, `bodies()` und `own()` melden die Hülle in dieser Lage. Ein späteres `replace` lässt sie stehen (die `pose` des Plug-ins ändert dann nur die gespeicherte Anleitung), solange der Körper ein Netz bleibt; ein `replace` mit einer anderen Art verwirft sie. Andere Plug-in-Körper verschiebt der Nutzer über das Feature „Verschieben“.

Im Verlauf steht je Körper ein Eintrag; sein Symbol ist `icons/plugin.png` im Paket (mit den üblichen Varianten, siehe [Symbole](#symbole-dunkel-2x)); fehlt es, zeichnet das Programm ein allgemeines. Ein Dokument mit Plug-in-Körpern wird im Dateiformat **26** gespeichert, mit einem Verbund-Körper (oder einer Extrusion mit Verjüngungswinkel ≠ 0) im Format **33**; ohne Plug-in-Körper bleibt eine Datei Byte für Byte im alten Format. STEP-Texte liegen in der Formtabelle der Datei (gleiche Texte geteilt), Netze in der Netztabelle. Das Lesen der B-Rep-Flächen und Kanten eines Körpers gibt es noch nicht.

### Beispiel `beispiel-zahnrad`

`plugins/beispiel-zahnrad` ist das Muster für alles oben: Der Befehl „Zahnrad“ (Menü „Erstellen“) öffnet einen Dialog (Zähne, Modul, Dicke, Bohrung, optional ein Skizzenprofil) und setzt ein Stirnrad als Extrusion; die Bohrung ist ein Loch der Kontur, die Kontur beginnt immer am ersten Zahn mit fester Punktzahl je Zahn (damit Bezüge das Bearbeiten überleben). `on-edit-body` zeigt die gespeicherten Werte und ersetzt den Körper in einem Schritt. Ein gewähltes Profil merkt sich das Plug-in über den `key` und holt es mit `model.profile` zurück. „Abstand prüfen“ (Menü „Prüfen“) wählt zwei Körper (`pick-kind::body`), misst `distance` und `interference` und hebt beide hervor.

Die Regelprüfungen des Programms laufen gegen `plugins/test-faelle`: Die Fälle für Körper (fremden Körper ersetzen, ohne Schritt, Rollback, ungültige Rezepte, STEP zweimal, `params` über 1 MiB, Profil-Schlüssel) sind **Ziele des einen Befehls `koerper`** (Ziel = Kennung · 100 + Fall), weil ein Plug-in höchstens 100 Befehle anmelden darf; weitere Fälle kommen ebenso über das Ziel.

### Zusammengesetzte Körper (1.1)

Mit `insert-compound` und `replace-compound` beschreibt ein Plug-in einen Körper aus mehreren **Schritten**: Formteile (Extrusion oder Drehung) werden verknüpft, vervielfältigt und verrundet. Das Programm baut daraus einen Körper, der wie jeder andere Plug-in-Körper in den Verlauf kommt. `own()`, `remove`, `on-edit-body`, `params`, `body-info.volume`, das Recht `model-write` und ein Verlaufsschritt je `document.begin` gelten unverändert. `replace` mit einem einfachen Rezept auf einen Verbund-Körper ist erlaubt, ebenso umgekehrt `replace-compound` auf einen Körper aus `insert`; die Anleitung wird dabei ausgetauscht, das Feature bleibt dasselbe.

**Die Schnittstelle (WIT 1.1).** Neu im Interface `bodies` (nur neue Typen und Funktionen, die 1.0-Typen bleiben):

```wit
/// Verjüngte Extrusion: die 1.0-Extrusion plus Winkel in Grad (0 = gerade Wände).
record tapered-extrude { base: extrude-recipe, taper: f64 }

variant shape { extrude(tapered-extrude), revolve(revolve-recipe) }

enum step-op { new, join, cut, intersect }

/// Rechteckmuster in der Ebene des Formteils: Richtung 1 = x-dir, Richtung 2 = normal × x-dir.
record grid-copies { count-1: u32, count-2: u32, step-1: f64, step-2: f64 }

/// Kopien eines Formteils: einmal, als Rechteckmuster oder an einer Liste von Verschiebungen (mm, Weltachsen).
variant copies { once, grid(grid-copies), at(list<tuple<f64, f64, f64>>) }

record shape-step { key: string, op: step-op, shape: shape, copies: copies }

/// Welche Fläche eines Schritts. side(n) zählt die Segmente der Außenkontur ab 1,
/// hole-side((j, n)) das Segment n von Loch j. all-sides = alle Seitenflächen, any = jede Fläche.
variant face-kind { top, bottom, side(u32), hole-side(tuple<u32, u32>), all-sides, any }

/// instance: Nummer der Kopie ab 1 (Musterreihenfolge: erst Richtung 1, dann 2); none = alle Kopien.
record face-pick { key: string, instance: option<u32>, face: face-kind }

/// Alle Kanten, an denen eine Fläche zu `a` und die andere zu `b` passt.
record edge-pick { a: face-pick, b: face-pick }

/// size: Radius beim Verrunden, Abstand bei der Fase (mm, gleichschenklig).
record blend-step { key: string, edges: list<edge-pick>, size: f64 }

variant compound-step { shape(shape-step), fillet(blend-step), chamfer(blend-step) }

record compound-recipe { steps: list<compound-step> }

insert-compound: func(recipe: compound-recipe, props: body-props, params: list<u8>) -> result<u64, string>;
replace-compound: func(body: u64, recipe: compound-recipe, props: body-props, params: list<u8>) -> result<_, string>;
```

**Der Bauer im SDK.** `Compound::new()` sammelt Schritte; `.shape(schlüssel, op, shape)` hängt ein Formteil an, `.copies(…)` setzt die Kopien des zuletzt hinzugefügten Formteils, `.fillet(…)` und `.chamfer(…)` verrunden oder fasen, `.build()` liefert die Anleitung. `Shape::extrude(ebene, profil, tiefe)` mit `.taper(grad)` und `.direction(…)` sowie `Shape::revolve(ebene, profil, achse, winkel)` bauen die Formteile. Die Anleitung geht in einem offenen Schritt an `bodies::insert_compound(&anleitung, &eigenschaften, &params)` bzw. `bodies::replace_compound(körper, …)`:

```rust
use planora_plugin::types::{
    Copies, EdgePick, ExtrudeDirection, FaceKind, FacePick, GridCopies, Shape, StepOp,
};
use planora_plugin::{Compound, bodies, document};

let wand = |n| FacePick { key: "block".into(), instance: None, face: FaceKind::Side(n) };
let anleitung = Compound::new()
    // 1. Block 40 × 30 × 20
    .shape("block", StepOp::New, Shape::extrude(unten, rechteck(0.0, 0.0, 40.0, 30.0), 20.0))
    // 2. Tasche von oben, 15 tief (gegen die Normale der Ebene auf z = 20)
    .shape("tasche", StepOp::Cut,
        Shape::extrude(oben, rechteck(4.0, 4.0, 36.0, 26.0), 15.0).direction(ExtrudeDirection::Reverse))
    // 3. Zwei Löcher als Reihe: ein Formteil, zwei Kopien im Abstand 12 mm
    .shape("loch", StepOp::Cut, Shape::extrude(boden, kreis(14.0, 15.0, 1.5), 5.0).direction(ExtrudeDirection::Reverse))
    .copies(Copies::Grid(GridCopies { count_1: 2, count_2: 1, step_1: 12.0, step_2: 1.0 }))
    // 4. Die vier senkrechten Außenkanten verrunden (je zwei benachbarte Wände des Blocks)
    .fillet("rund", &(1..=4).map(|n| EdgePick { a: wand(n), b: wand(n % 4 + 1) }).collect::<Vec<_>>(), 2.0)
    .build();
document::begin("block-einfuegen", &[])?;
let id = bodies::insert_compound(&anleitung, &props, &params)?;
document::commit()?;
```

Das vollständige, getestete Beispiel ist `plugins/beispiel-block` (siehe unten).

**Regeln der Anleitung.**

- Der **erste** Schritt ist ein Formteil mit `step-op::new`; ein späteres `new` ist `invalid-recipe`, ebenso ein Verrunden oder Fasen als erster Schritt. Alle späteren Formteile verknüpfen mit dem bisherigen Körper (`join`, `cut`, `intersect`).
- **Schlüssel:** 1 bis 64 Zeichen aus `a-z`, `0-9`, `-` und `_`, je Körper eindeutig. Der Schlüssel ist der stabile Name des Schritts: Wer Maße, Kopienzahl oder Schritte ändert, lässt die Schlüssel der übrigen gleich, damit Bezüge des Nutzers halten (siehe Rollen).
- **Kopien** zählen als ein Schritt. `grid` ist ein Rechteckmuster in der Ebene des Formteils (Richtung 1 = `x-dir`, Richtung 2 = Normale × `x-dir`; die Kopien eines Rasters beginnen mit der Lage des Formteils selbst), `at` eine Liste von Verschiebungen in Weltachsen (mm).
- **Verrunden und Fasen** suchen ihre Kanten im Stand **nach allen vorigen Schritten**. Ein `edge-pick` benennt zwei Flächen (`a`, `b`); gewählt sind alle Kanten, an denen eine Fläche zu `a` und die andere zu `b` passt. `instance` zählt die Kopie ab 1 (Musterreihenfolge: erst Richtung 1, dann 2), `none` heißt alle Kopien. Findet ein Schritt keine Kante, ist das ein Fehler (siehe unten).
- **Verjüngung (`taper`, Grad):** Ein **positiver** Winkel macht den Querschnitt entlang der Extrusionsrichtung **größer**, Löcher werden dabei kleiner (wie in Fusion); ein negativer verengt. Bei `revolve` ist sie ohne Wirkung. `symmetric` gibt es nur für die Extrusion eines Formteils.
- **Verrunden/Fase:** `size` ist der Radius bzw. der Abstand (gleichschenklig) in mm.
- Punktgrenze und Byte-Budget wie in 1.0 ([Bauanleitung](#bauanleitung-body-recipe)); Längen in mm, Winkel in Grad.

**Grenzen.**

| Grenze | Wert |
| --- | --- |
| Schritte je Körper | 10 000 |
| Kopien je Körper, über alle Schritte zusammen | 10 000 |
| `edge-pick` je Verrunden- oder Fase-Schritt | 1 000 |
| Schlüssel | 1 bis 64 Zeichen aus `a-z 0-9 - _`, eindeutig |
| Verjüngungswinkel | Betrag kleiner als 89 Grad |
| Größe von Verrunden und Fase (`size`) | größer als 1e-6 mm |
| Profilpunkte, Körperdaten je Schritt | wie in 1.0 (siehe [Zeitgrenzen und Speichergrenzen](#zeitgrenzen-und-speichergrenzen)) |

Die Werte stehen auch in `planora_plugin::limits::LIMITS` (`compound-steps`, `compound-copies`, `compound-edge-picks`, `compound-key-chars`, `taper-deg`).

**Fehler.** Verstößt die Anleitung gegen die Regeln oder kann der Kern sie nicht bauen, kommt der Fehler sofort aus `insert-compound` bzw. `replace-compound`, in der Form `<Kennung>: Schritt <n> (<schlüssel>): <Grund>`. `n` zählt ab 1 und ist die Nummer des Schritts in der Anleitung; der Grund steht in der Sprache des Programms. Es gibt zwei feste Kennungen:

| Kennung | Wann |
| --- | --- |
| `invalid-recipe: Schritt 37 (magnete): …` | die Anleitung verletzt eine Regel: erster Schritt nicht `new`, späteres `new`, Schlüssel ungültig oder doppelt, Zahl außerhalb der Grenzen, kein Treffer für eine Kante (`keine Kante gefunden`), ein Schritt zerlegt den Körper oder lässt ihn verschwinden, zu große Verjüngung (`Verjüngung zu groß`) |
| `unsupported: Schritt 37 (magnete): …` | die Anleitung ist gültig, aber der Kern kann sie (noch) nicht bauen: eine Drehung, die der Kern ablehnt (etwa ein Profil auf beiden Seiten der Achse), ein Verrunden oder Fasen, das der Kern nicht rechnen kann, eine Verjüngung an einer Ecke, die der Kern nicht verjüngen kann |

Vergleiche wie sonst nur den Anfang bis zum ersten Doppelpunkt; die Schrittangabe dahinter ist für den Nutzer gedacht. Der Fehler kommt aus `insert-compound` selbst, nicht erst aus `commit`.

**Rollen.** Das Programm erkennt eine Fläche des Körpers an ihrer **Rolle**: `"<schlüssel>/<rolle>"`, bei Formteilen mit Kopien `"<schlüssel>#<n>/<rolle>"` (`n` ab 1, Muster: erst Richtung 1, dann 2). `<rolle>` ist die Kernrolle der Fläche; das Plug-in sieht nur `face-kind`, nicht die Texte:

| Kernrolle | Fläche | `face-kind` |
| --- | --- | --- |
| `Deckel`, `Boden` | Deckel und Boden einer Extrusion | `top`, `bottom` |
| `Wand n` | Seitenfläche des n-ten Segments der Außenkontur | `side(n)` |
| `Loch j, Wand n` | Segment n von Loch j | `hole-side((j, n))` |
| `Wand n, unten`, `Loch j, Wand n, unten` | bei `symmetric` die untere Hälfte der Wand (die obere heißt weiter `Wand n`) | – (nur als Bezug des Nutzers) |
| `Fläche n` | Fläche n einer Drehung (`revolve`; Deckel und Boden gibt es dort nicht) | `side(n)` |
| `Rundung i`, `Fase i` | Fläche des Verrundens bzw. Fasens; der Schlüssel ist der des Schritts, also `rund/Rundung 1` | – (nur als Bezug des Nutzers) |
| `Ecke i` | Eckstück, wo beim Verrunden oder Fasen mehrere Kanten zusammentreffen | – (nur als Bezug des Nutzers) |

Beispiele: `block/Wand 1`, `loch#2/Wand 1` (zweites Loch der Reihe), `rund/Rundung 3`. Weil die Rolle am **Schlüssel** hängt, verschiebt das Weglassen eines Schritts (etwa der Löcher, wenn die Lochzahl auf 0 fällt) die Rollen der anderen Schritte nicht: Bezüge des Nutzers auf `block/Wand 1` halten, auch wenn Maße, Kopienzahl oder die Zahl der Schritte wechseln. Ändere dagegen die Reihenfolge der Segmente einer Kontur nicht (siehe [Bezüge des Nutzers überleben `replace`](#bezüge-des-nutzers-überleben-replace--wenn-die-segmente-gleich-laufen)).

**Verjüngung.** `Shape::extrude(…).taper(grad)` setzt den Verjüngungswinkel eines Formteils, zum Beispiel `Shape::extrude(ebene, profil, 5.0).taper(-10.0)`. Ein positiver Winkel macht den Querschnitt entlang der Extrusionsrichtung größer, ein negativer kleiner. Hinweis: Gridfinity-Füße brauchen einen negativen Winkel.

**Beispiel `beispiel-block`.** `plugins/beispiel-block` ist das Muster für Verbund-Körper (`api = "1.1"`, Recht `model-write`): Der Befehl „Block mit Tasche“ (Menü „Erstellen“) öffnet einen Dialog mit Breite, Tiefe, Höhe, Taschentiefe, Lochzahl und Rundung und setzt die vier Schritte `block`, `tasche`, `loch` (mit der Lochzahl als Kopien) und `rund` in einem Rückgängig-Schritt. Doppelklick ruft `on-edit-body`, liest die Werte aus `params` und ersetzt die Anleitung mit `replace-compound`; ohne Löcher oder ohne Rundung entfällt der jeweilige Schritt, die übrigen Schlüssel bleiben. Sein Test (`plugins/beispiel-block/tests/test_host.rs`) prüft das Volumen gegen die Formel, ein App-Test (`crates/planora-app/tests/beispiel_block.rs`) dasselbe im Programm. Das Beispiel steht nicht im Katalog, aber im Beispielpaket des Repos.

**Lange Bauten.** Ein großer Verbund (viele Kopien, die abgezogen werden) kann derzeit mehrere Sekunden brauchen; der Kern wird noch beschleunigt. `insert-compound` und `replace-compound` laufen im Aufruf des Plug-ins und brauchen einen offenen Dokumentschritt; baut ein Aufruf darin einen Verbund, gilt für ihn darum die Frist eines Befehls (30 s Wanduhr und 5 s Rechenzeit, beide gezählt ab dem Beginn des Aufrufs), auch in einem Oberflächenaufruf wie „OK“ im Dialog, `on-result` oder einem Werkzeug-Ereignis in einem langen Schritt. Diese Grenze ist fest: Weitere Bauten im selben Aufruf schieben sie nicht hinaus. Nach `commit` oder `rollback` gelten wieder die Fristen der Aufrufart, gezählt ab dort, aber nie über diese Grenze hinaus. Kurz vor der Frist (2 s davor) bricht das Programm den Bau ab, und der Aufruf liefert sauber `cancelled` (Text beginnt mit `cancelled: `); es entsteht kein Körper und kein Rückgängig-Schritt. Behandle `cancelled` wie einen Abbruch des Nutzers (Meldung, keinen neuen Versuch in einer Schleife). Muss das Programm einen Verbund später neu bauen (Öffnen, Rückgängig, Wiederherstellen, Nutzeränderungen), tut es das im Hintergrund mit Fortschritt und Esc; bricht der Nutzer dort ab, zeigt der Körper „Berechnung abgebrochen“. Solange dieser Bau läuft, ist die Bedienung gesperrt, und `document.begin`/`begin-long` scheitern mit „Verbund-Körper werden noch berechnet.“.

### Späte Fehler

`commit = ok` heißt: Das Programm hat alles vorab geprüft, was es im Aufruf sehen kann. Selten scheitert das Anlegen des Schritts danach doch (ein Export beginnt im selben Bild, das Wiederherstellen schlägt fehl); dann legt das Programm nichts an und zeigt den Grund in der Statuszeile, ohne dass das Plug-in es erfährt. `document-changed` meldet `commit`, wenn sich das Dokument seit `begin` so geändert hat, dass die vorab vergebenen Kennungen eines Schritts mit `insert` nicht mehr stimmen (nur bei Schritten mit `insert`).

## Rechte und Anfragen

Es gibt vier Rechte:

| Recht | Wofür | Stand |
| --- | --- | --- |
| `net` | `net.get` | verfügbar |
| `fs-folder` | `folder.*` in einem gewählten Ordner | verfügbar |
| `model-read` | `model.*`, `on-model`, „Im Modell wählen“ | verfügbar |
| `model-write` | Körper ins Modell setzen, ersetzen, entfernen (`bodies.*`) | verfügbar; Nachfrage beim ersten Gebrauch (Erlauben, Nur diesmal, Ablehnen) wie bei den anderen Rechten |

Ein Recht muss in der `plugin.toml` stehen und wird dann vom Nutzer erteilt:

- Direkt nach dem Installieren hat ein Plug-in **kein** Recht.
- Beim ersten Gebrauch (`rights.request`) fragt das Programm mit „Erlauben“, „Nur diesmal“ oder „Ablehnen“. „Erlauben“ und „Ablehnen“ gelten auf Dauer. „Nur diesmal“ wird nie gespeichert:
  - bei `net` gilt es nur für die Anfrage, die gefragt hat (und für Anfragen desselben Rechts, die bis zur Antwort warten); die nächste fragt wieder;
  - bei `fs-folder`, `model-read` und `model-write` gilt es, bis die laufende Instanz endet (Neustart des Plug-ins oder des Programms), weil Ordner und Modell aus vielen kleinen Aufrufen bestehen.
- Jede Anfrage trägt eine Kennung (`request-id`), die das Plug-in von `rights.request`, `net.get` bzw. `ui.choose-file` zurückbekommt; die Antwort kommt später über `on-result` mit derselben Kennung. `rights.granted(recht)` sagt, ob das Recht gerade gilt (auf Dauer oder „Nur diesmal“).
- Der Nutzer kann ein erteiltes Recht im Fenster „Zusatzmodule“ jederzeit zurücknehmen; beim Ordner-Recht vergisst das Programm dabei auch den Ordner.
- Bei einem Update bleiben erteilte Rechte nur erhalten, wenn `author` und die Herkunft gleich bleiben (derselbe Repo-Link, oder beide aus einer Datei, oder beide mitgeliefert); ändert sich `net-hosts`, entfällt das Recht `net` und wird neu gefragt. Fehlt `author`, wird immer neu gefragt.
- Beim Programmstart gelten gespeicherte Rechte nur, wenn Autor, Herkunft und `net-hosts` zur geladenen `plugin.toml` passen. Ein gespeichertes Ordner-Recht ohne gültigen (absoluten) Ordner gilt als nicht erteilt.

`net.get` erlaubt nur `https`, Port 443, keine Zugangsdaten in der Adresse, keine IP-Adressen und nur Rechner aus `net-hosts`. Weiterleitungen werden Schritt für Schritt geprüft.

## Arbeitsbereiche, Leiste und Baum

Ein Plug-in kann in `init` eigene **Arbeitsbereiche** anmelden (`registration.workspaces`, höchstens 8). Jeder hat eine Kennung (`[a-z0-9-]`, eindeutig), einen Text-Schlüssel, optional ein Symbol und eine Werkzeugleiste aus Gruppen:

```rust
Workspace {
    id: "flaeche-a".into(),
    label_key: "flaeche-a".into(),          // Schlüssel in languages/*.ftl
    icon: Some("flaeche".into()),           // icons/flaeche oder icons/flaeche.png im Paket
    toolbar: vec![ToolbarGroup {
        id: "zeichnen".into(),
        label_key: "gruppe-zeichnen".into(),
        buttons: vec!["rechteck-a".into(), "linie-a".into()], // sichtbare Knöpfe
        more: vec!["zweitausend-a".into()],                   // unter ▾
    }],
}
```

- Der Umschalter im oberen Feld („Konstruktion“, „Zeichnung“ und die Arbeitsbereiche der laufenden Plug-ins, mit Symbol) erscheint, sobald ein Plug-in einen Arbeitsbereich anbietet. Fehlt das Plug-in, ist es abgeschaltet oder fällt es aus, verschwindet der Eintrag; ein offener Arbeitsbereich fällt auf „Konstruktion“ zurück.
- Ein Knopf nennt einen angemeldeten Befehl, der zu diesem Arbeitsbereich gehört (`command.workspace` gleich der Kennung) oder zu keinem. Höchstens 16 Gruppen je Leiste und 32 Knöpfe je Gruppe (sichtbar plus ▾); sonst startet das Plug-in nicht.
- Der Baum des Arbeitsbereichs kommt aus `workspace-tree(workspace)` (gleiche Knoten und Grenzen wie `tree`); Klicks, Augen und Befehle darin kommen als `on-workspace-tree(workspace, node, event)`.
- Beim Wechsel in einen Arbeitsbereich bekommt das Plug-in `workspace-activated`, beim Verlassen `workspace-deactivated` (über `on-canvas`). Eine abgedockte Fläche (eigenes Fenster, siehe [Plug-ins für Nutzer](../plug-ins.md#arbeitsbereiche-von-plug-ins)) bleibt aktiv, während das Hauptfenster einen anderen Bereich zeigt; beide Flächen sind dann gleichzeitig zu sehen.

## Zeichenfläche und Zeichenbefehle (Bytes)

Jeder Arbeitsbereich hat eine **Zeichenfläche** in Weltkoordinaten: mm, y nach oben, Winkel in Grad gegen den Uhrzeigersinn. Das Programm zeichnet, zoomt, verschiebt, zeigt Gitter, Lineale und Koordinaten; das Plug-in rechnet nie in Bildschirmpunkten.

- **Ebenen** legt `set-layers(workspace, layers)` fest (höchstens 64): Kennung, Text-Schlüssel, Reihenfolge (`order`, kleiner liegt unten), sichtbar, wählbar und Farbe (`role(...)` aus dem Design oder `rgba(u32)`). Elemente landen mit `upsert(workspace, layer, bytes)` in einer Ebene (gleiche Kennung ersetzt); `remove` und `clear-layer` entfernen. Eine Ebene ohne `set-layers` entsteht beim ersten `upsert` mit Vorgaben. Auf jedem Weg (`set-layers`, `upsert`, Fangpunkte) gibt es höchstens 64 Ebenen je Arbeitsbereich und Tab; eine weitere lässt den Aufruf scheitern.
- **Farbe `rgba(u32)`:** little-endian, `to_le_bytes()` ergibt `[R, G, B, A]` (R im niedrigsten Byte), nicht vormultipliziert. In Rust: `LayerColor::Rgba(u32::from_le_bytes([r, g, b, a]))`. Dieselbe Reihenfolge gilt für RGBA-Farben in den Zeichenbytes (`draw::Color::Rgba([r, g, b, a])`).
- **Kennungen** (`u64`) sind je Arbeitsbereich eindeutig über alle Ebenen; Kennung 0 heißt „nicht wählbar“ (Vorschau, Beschriftung).
- Die Ebenen sind nur Zwischenspeicher des Programms, je Tab und Arbeitsbereich; sie stehen nie im Dokument. Nach `on-document` (`opened`, `switched`, `changed-by-undo`) und `workspace-activated` zeichnet das Plug-in aus seinen Daten neu (`clear-layer`/`upsert`). Canvas-Aufrufe sind auch in Lese-Aufrufen erlaubt und gelten für das Tab des Ereignisses.
- **Fangpunkte** je Ebene: `set-snap-points(workspace, layer, punkte)` (höchstens 1 000 000 je Arbeitsbereich und Tab über alle Ebenen; eine Ebene neu belegen ersetzt ihre alten Punkte); Gitterweite in mm: `set-grid(workspace, weite)`. `fit-view` passt alles ein, `want-hover(workspace, true)` meldet Zeigerbewegungen auch ohne Werkzeug, `set-cursor-hint(schlüssel)` zeigt einen Hinweis am Zeiger (leerer Schlüssel: keiner).

Elemente, Kennungen und Punkte gehen als Bytes. In Rust schreibt sie `planora_plugin::draw` (`Writer`, `write_ids`, `write_points`; die Crate `planora-plugin-draw`, vom SDK wieder ausgegeben); PlanoraCAD liest sie mit derselben Bibliothek. Alle Zahlen sind little-endian.

| Teil | Bytes |
| --- | --- |
| Kopf (jeder Aufruf) | 2 Bytes Kennung (`PD` Elemente, `PI` Kennungen, `PP` Punkte), `u16` Formatversion (1), `u32` Anzahl |
| Kennungen (`PI`) | je `u64` |
| Punkte (`PP`) | je `f64` x, `f64` y |
| Element (`PD`) | `u64` Kennung, `u8` Art, Farbe, `f32` Strichbreite, `u8` Schalter, Füllfarbe, dann die Form |
| Farbe | `u8` Art (0 Rolle, 1 RGBA, 2 Farbe der Ebene), `u32` Wert (Rolle: 0 foreground, 1 muted, 2 selection, 3 highlight, 4 grid, 5 warning, 6 error; RGBA wie oben; Farbe der Ebene: 0) |
| Schalter | Bit 0 Breite in Bildschirmpunkten (sonst mm), Bit 1 gestrichelt, Bit 2 gefüllt; die übrigen Bits 0. Ohne Bit 2 besteht die Füllfarbe aus fünf Nullbytes |
| 1 Linie | Punkt a, Punkt b |
| 2 Linienzug | `u8` geschlossen (0/1), `u32` n, n Punkte (mindestens 2) |
| 3 Bogen | Mitte, `f64` Radius, `f64` Start, `f64` Ende (Grad; Ende minus Start ab 360 ist ein voller Kreis) |
| 4 Kreis | Mitte, `f64` Radius |
| 5 Fläche | `u32` Ringe (außen plus Löcher), je Ring `u32` n und n Punkte (mindestens 3) |
| 6 Text | Ankerpunkt, `f32` Höhe, `u8` Einheit (1 Bildschirm), `u8` Ausrichtung (0 oben links bis 8 unten rechts, 4 Mitte), `f32` Drehung, `u32` Länge und UTF-8 (höchstens 4 KiB) |
| 7 Bild | `u32` Länge und Pfad im Paket (höchstens 256 Bytes, etwa `icons/logo.png`), Punkt min, Größe (mm) |

Das Programm prüft vor dem Kopieren die Länge (höchstens 16 MiB je Aufruf) und die Anzahl gegen die vorhandenen Bytes, danach jede innere Länge; Zahlen müssen endlich sein, und hinter den Daten darf nichts folgen. Jeder Wert hat genau eine Kodierung: Ja/Nein-Bytes (geschlossen, Texteinheit) sind 0 oder 1, unbekannte Schalter-Bits, eine Füllfarbe ohne Füll-Bit und ein Wert bei der Farbe der Ebene sind Fehler. Strichbreite, Texthöhe, beide Werte der Bildgröße und Radien müssen größer als 0 sein (sonst „nicht größer als 0“, auch bei -0.0). Strichbreite 0 hat genau eine Kodierung: nur eine gefüllte Fläche ohne Umriss (Füll-Bit gesetzt, Weltbreite, nicht gestrichelt) und nur als +0.0. `Writer` prüft beim Schreiben nicht; `Writer::check(&element)` prüft ein Element nach genau diesen Regeln (in Debug-Builds schlägt `Writer::push` bei einem ungültigen Element an). Ein Arbeitsbereich hält je Tab höchstens 1 000 000 Elemente über alle Ebenen und zusammen 4 000 000 Punkte (Stützpunkte der Elemente – Linie 2, Linienzug und Fläche je Punkt, Kreis, Bogen und Text 1, Bild 2 – und Fangpunkte). Was die Prüfung nicht besteht, ändert nichts (ganz oder gar nicht) und kommt als Fehler des Aufrufs zurück.

## Werkzeuge und Ziehen

- **Auswahl macht das Programm** wie im Modell: Aufleuchten unter dem Zeiger, Klick, Umschalt/Strg, Rahmen von links (ganz drin) und von rechts (berührt), Esc leert. Das Plug-in bekommt `selection-changed(ids)` und setzt die Auswahl selbst mit `set-selection`.
- **Ziehen macht das Programm:** Ziehen auf einem gewählten Element verschiebt die Auswahl mit Fang am Gitter und an den Fangpunkten (die gezogenen Elemente selbst ausgenommen). Beim Loslassen kommt `drag-finished(ids, dx, dy)`; das Plug-in schreibt das Ergebnis als einen Rückgängig-Schritt und zeichnet neu. Scheitert der Aufruf, springen die Elemente zurück. `set-drag-layer(workspace, ids)` nennt weitere Elemente, die mitwandern (etwa Verbindungen).
- **Werkzeuge:** `begin-tool(workspace)` beginnt ein Werkzeug (meist in `run-command-in`); danach gehen Zeiger und unbelegte Tasten ans Plug-in: `pointer-down`, `pointer-up`, `pointer-move` (höchstens eine je Bild, die letzte; nur während eines Werkzeugs oder mit `want-hover`) und `key`. `pointer.pos` ist der gefangene Punkt, `raw` der ungefangene, `snap` sagt, woran gefangen wurde. Zwischenstände hält das Plug-in selbst und zeigt sie in einer eigenen Ebene (Vorschau, Kennung 0).
- **Transaktion im Aufruf, langer Schritt darüber hinaus:** Eine Transaktion aus `begin` lebt nur innerhalb eines Aufrufs; was an seinem Ende offen ist, verwirft das Programm. Soll ein Werkzeug Zwischenstände im Dokument halten, nimmt es einen [langen Schritt](#lange-schritte) (`begin-long`). Das Werkzeug schreibt jedes Ergebnis im abschließenden Aufruf in **einem** `begin`/`commit` (ein Ergebnis, ein Rückgängig-Schritt). Wie in Fusion bleibt es danach meist aktiv (die Linie in `beispiel-flaeche` setzt am Endpunkt fort), bis Esc, Rechtsklick oder ein anderer Befehl es beendet; `end-tool` ist nur nötig, wenn das Werkzeug sich selbst beenden will (etwa nach genau einem Ergebnis).
- **Ende von außen:** Beendet das Programm das Werkzeug, kommt genau ein `tool-ended(grund)`: `escape` (Esc), `context` (Rechtsklick) oder `switched` (anderer Befehl, Taste eines Befehls, anderer Arbeitsbereich); in diesen drei Fällen darf das Plug-in noch schreiben. `cancelled` (Rückgängig, Tab-Wechsel, Fehler) kommt nur lesend: ein Ergebnis darf dann nicht mehr entstehen; auch noch wartende `selection-changed` und `view-changed` dieses Arbeitsbereichs kommen danach nur lesend. Ein Strg+Z, das ein Werkzeug beendet, nimmt keinen Schritt zurück (erst das nächste, siehe [Abbruchregel](#lange-schritte)). Ohne Werkzeug kommen Esc und Rechtsklick als `escape` und `context`.

## Tasten je Arbeitsbereich

- Ein Befehl mit `workspace` ist nur in diesem Arbeitsbereich aktiv; zwei Arbeitsbereiche dürfen dieselbe Taste für verschiedene Befehle vorschlagen (in `beispiel-flaeche` haben `rechteck-a` und `rechteck-b` beide `R`). Die Konfliktprüfung zählt nur Befehle, die gleichzeitig aktiv sein können.
- Tasten, die einer Aktion oder einem Befehl gehören, lösen diese auch während eines Werkzeugs aus; ein anderer Befehl beendet das Werkzeug mit `switched` (wie in Fusion). Ausgenommen sind die Aktionen der Fläche selbst („Einpassen“ mit F6 und „Auf Raster fangen“), sie lassen das Werkzeug laufen.
- Was keiner Aktion und keinem Befehl gehört, kommt als `key(name, umschalttasten)` ans Plug-in, mit den Namen von egui (`"Q"`, `"F6"`, `"Delete"`, `"ArrowUp"`).
- Entf und Eingabe darf ein Befehl mit `workspace` vorschlagen und belegt bekommen (in einem Arbeitsbereich ist nie eine Skizze offen); `beispiel-flaeche` schlägt für „Löschen“ `Entf` vor. Befehle ohne Arbeitsbereich bekommen sie nicht. Tab ohne Strg/Alt und die Pfeile links/rechts ohne Strg, Alt und Umschalt bleiben für alle Plug-in-Befehle fest vergeben.
- `run-command-in(id, ctx)` nennt den Arbeitsbereich (siehe [Befehlsplätze](#befehlsplätze)). Gibt es einen Befehl in mehreren Arbeitsbereichen, meldet das Plug-in ihn je Bereich mit eigener Kennung an (Muster aus `beispiel-flaeche`: `rechteck-a` und `rechteck-b`, beide mit `R`); den Bereich liest es aus `ctx.workspace` oder aus der Kennung.

## Vorschau im Dialog

Das Dialogfeld `preview((höhe, bytes))` zeigt Zeichenbefehle im selben Byteformat wie die Fläche, eingepasst in die Breite des Dialogs und die Höhe in Punkten (1 bis 600, höchstens 100 000 Elemente; die Bytes zählen zu den 16 MiB des Dialogs). Ohne Wählen, Fang und Ziehen; Bilder aus dem Paket gehen. Eine neue Vorschau (etwa nach `changed` in `handle-dialog`) kommt mit einem erneuten `open-dialog` mit derselben Kennung, das den offenen Dialog ersetzt.

## Befehlsplätze

Jeder Befehl hat in `registration.commands` das Feld `places`: eine Liste fester Plätze, an denen er steht. Fehlt die Angabe (leere Liste), steht er wie bisher unter „Datei → Zusatzmodule“.

| Platz | Wo |
| --- | --- |
| `menu.create`, `menu.insert`, `menu.inspect` | am Ende der Menüs „Erstellen“, „Einfügen“, „Prüfen“, hinter einer Trennlinie; hat das Plug-in mehrere Befehle dort, in einem Untermenü mit seinem Namen |
| `menu.addins` | „Datei → Zusatzmodule“ (Vorgabe) |
| `toolbar.create`, `toolbar.modify`, `toolbar.inspect` | die Gruppen der Modell-Werkzeugleiste; es gibt keine Gruppe „Prüfen“, darum fällt `toolbar.inspect` auf das Menü „Prüfen“ zurück (ohne Doppeleintrag, wenn der Befehl schon `menu.inspect` hat) |
| `tree.body` | im Rechtsklick auf einen Körper im Baum; braucht das Recht `model-read` |
| `hidden` | nirgends: weder in einem Menü noch in der Tastenbelegung. Der Befehl ist nur über Kontextmenü, Knopf der Statuszeile und `run-command-in` erreichbar (wie in Fusion ein Befehl ohne Control). `hidden` muss allein stehen: zusammen mit einem anderen Platz weist das Programm die Anmeldung ab |

Ein unbekannter Platz steht stattdessen unter `menu.addins` (ein Hinweis im Protokoll); höchstens 8 Plätze je Befehl. Menüs und Leiste bleiben unverändert, solange kein Plug-in dort einen Befehl hat. **Ein Befehl mit `workspace` steht an seinen Plätzen (Menüs, Leiste, `tree.body`) nur, solange sein Arbeitsbereich gezeigt wird**, wie in Fusion Menüs und Leisten zum aktiven Arbeitsbereich gehören; in „Konstruktion“ fehlt er dort. Befehle ohne `workspace` stehen überall. „Datei → Zusatzmodule“ und die Tastenbelegung bleiben davon unberührt. Alle Aufrufer außer dem Rechtsklick geben `ctx.workspace` (den bei der Anmeldung genannten Arbeitsbereich des Befehls) mit, der Knopf der Statuszeile ebenso; `ctx.target` ist dort `None`. Auch ein Befehl an `tree.body`, der aus einem Menü oder von einem Statusknopf kommt, hat kein Ziel: der Körper kommt nur aus dem Rechtsklick im Baum. Bei offener Skizze oder gesperrtem Dokument sind die Einträge gesperrt.

**`run-command-in(id, ctx)`** ist der einzige Weg, auf dem Befehle ankommen. `ctx.workspace` ist der Arbeitsbereich, den der Befehl bei der Anmeldung (`command.workspace`) trägt; das Programm wechselt den Arbeitsbereich dabei nicht. Aus dem Kontextmenü der Fläche kommt zusätzlich `ctx.target` (das Element unter dem Zeiger); bei `tree.body` ist `ctx.target` die **Körperkennung**: die `FeatureId` des Features, das den Körper angelegt hat. Sie bleibt dieselbe, wenn der Nutzer den Körper verschiebt, verrundet oder bohrt, und ist dieselbe Zahl wie `body-info.id` in `model.bodies()` und `bodies.insert`. Menü, Leiste, Tastenkürzel, Zusatzmodule, Kontextmenü und der Knopf der Statuszeile rufen alle `run-command-in`; ein Befehl ist ein Rückgängig-Schritt.

## Kontextmenü und Tooltips

**Kontextmenü.** Ein Rechtsklick auf der Fläche eines Arbeitsbereichs ohne laufendes Werkzeug ruft `context-menu(workspace, at, ids)`: `at` ist der Ort in Weltkoordinaten (mm), `ids` sind die Elemente unter dem Zeiger (das erste ist das Ziel). Die Antwort ist eine flache Liste von `menu-item { level, kind }`; `kind` ist `command(id)`, `separator` oder `submenu(titel-schlüssel)`, Kinder eines Untermenüs folgen mit `level + 1`. Eine leere Antwort zeigt kein Menü. Mit laufendem Werkzeug beendet der Rechtsklick nur das Werkzeug (`tool-ended(context)`). Gewählt wird `run-command-in(befehl, { workspace, target })`.

Grenzen: höchstens 64 Einträge und Tiefe 3 (mehr wird abgeschnitten), 200 ms Rechenzeit (die Oberfläche wartet); ein Fehler oder eine gerissene Frist zählt als Ausfall (drei Ausfälle: das Plug-in bleibt bis zum Neustart aus), dann gibt es kein Menü.

**Tooltips.** Ruht der Zeiger 500 ms auf einem Element (ohne Werkzeug und ohne offenes Kontextmenü; das Element muss in diesem Bild unter dem Zeiger liegen, ein Fenster oder Menü darüber, ein Klick, ein anderer Treffer und eine Änderung genau dieses Elements blenden aus und lassen von vorn warten; Änderungen anderer Elemente stören nicht), ruft das Programm `tooltip(workspace, id) -> option<string>` und zeigt die Antwort (höchstens 1 KiB, länger wird gekürzt). Die Antwort bleibt im Zwischenspeicher, bis sich das Element ändert (`upsert`, `remove`), der Arbeitsbereich wechselt oder die Umgebung (siehe [Umgebung](#umgebung)). Ein Baumknoten bringt seinen Tooltip selbst mit (`tree-node.tooltip`, ohne Aufruf).

## Statuszeile und Fortschritt

`ui.status(status)` zeigt eine Meldung in der Statuszeile: `level` (`info`, `warning`, `error`, `success`), `text-key` mit `args` (aus den `.ftl`-Dateien des Plug-ins), `expires` in Sekunden (0: bis zur nächsten Meldung) und optional ein Knopf `{ label-key, command }`, der den Befehl des Plug-ins ausführt (wie die anderen Aufrufer über `run-command-in`; bei gesperrtem Dokument ist er gedämpft). Die jüngste Meldung gewinnt; Hinweise des Programms zu Wahlmodus, Skizze und Fehlern haben Vorrang und werden nie von einer Plug-in-Meldung gelöscht. Ein reiner Hinweis wie „Rückgängig: …“ oder „Wiederherstellen: …“ weicht dagegen einer jüngeren Plug-in-Meldung. Solange der Zeiger auf der Statuszeile liegt und sie die Meldung zeigt, läuft die Meldung nicht ab (danach frühestens nach einer Sekunde), damit ihr Knopf nicht unter dem Zeiger verschwindet. Alle Meldungen, auch die von `ui.message`, stehen im Verlauf (die letzten 50 aller Plug-ins), den die Statuszeile öffnet.

`ui.progress(key, label-key, fraction)` zeigt einen Balken (`fraction` von 0 bis 1, `none`: unbestimmt), `ui.progress-done(key)` nimmt ihn weg; höchstens 16 Balken je Plug-in. Ein Plug-in, das ausfällt, verliert seine Balken und Knöpfe. Ein Balken aus `ui.progress` hat keinen Knopf „Abbrechen“; abbrechbar ist nur ein [Job](#hintergrund-aufgaben-jobs): Jeder laufende Job zeigt einen Balken mit seinem Text, der jüngste steht vorn, die Zahl daneben zählt laufende und wartende Jobs, und „Abbrechen“ rechts daneben bricht den gezeigten Job ab (danach zeigt die Zeile den nächsten). Ein „Alle abbrechen“ gibt es nicht.

## Einstellungen

Ein Plug-in meldet in `registration.settings` einen Dialog (`dialog`, dieselben Bausteine wie bei [Dialogbausteine](#dialogbausteine)); dann steht im Fenster „Zusatzmodule“ der Knopf **Einstellungen …**. Mit „OK“ speichert das Programm die Werte in `config.json` (`plugins.<id>.settings`, Kennung → Text) und ruft `on-settings(changed)` mit den Kennungen, die sich geändert haben (nur wenn sich etwas geändert hat; „geändert“ heißt anders als der gespeicherte Wert, ohne gespeicherten Wert anders als die Vorgabe des Dialogs). Gelesen wird mit `settings.get(key)` und in `host-info.settings` (beim Start). Zahlen stehen immer in mm bzw. Grad, auch wenn der Dialog in Zoll zeigt; ein Wechsel der Einheit ändert keine Werte und löst kein `on-settings` aus. Werte zu Kennungen, die der Dialog nicht mehr kennt, bleiben gespeichert.

Grenzen: 200 Felder, 4 KiB je Wert, 64 KiB alle Einstellungen eines Plug-ins; Feldkennungen höchstens 256 Bytes. Der Einstellungsdialog hat ein eigenes, kleines Budget von rund 1,2 MiB (nicht die 16 MiB eines normalen Dialogs): Ist er größer, **fällt das Plug-in beim Start (`init`) mit „zu groß“ aus**, statt dass nur der Dialog fehlt. Wird eine Eingabe abgelehnt (zu groß), schließt der Dialog, und die Eingabe geht verloren.

## Zwischenablage

`clipboard.write-text(text)` schreibt Text in die Zwischenablage des Systems (höchstens 1 MiB). Es gibt keinen Lesezugriff. **Schreiben geht nur in einem Aufruf, den der Nutzer ausgelöst hat:** Befehl (Menü, Leiste, Taste, Knopf der Statuszeile, Kontextmenü), Dialogereignis, `on-paste`, `on-copy` und `on-cut` sowie diese Ereignisse der Zeichenfläche: `pointer-down`, `pointer-up`, `key`, `escape`, `context` und `drag-finished`. In `init`, `tooltip`, `context-menu`, `on-settings`, `on-environment`, `on-document`, `workspace-activated`, `workspace-deactivated` und in den Flächen-Ereignissen `pointer-move`, `view-changed`, `selection-changed` und `tool-ended` (dort darf das Plug-in ins Dokument schreiben, aber nicht in die Zwischenablage) und in jedem anderen Aufruf ohne Nutzerhandlung gibt es den Fehler „nicht erlaubt“.

Gelesen wird nur über Ereignisse: Strg+V ruft `on-paste(target, text)`, Strg+C `on-copy(target)`, Strg+X `on-cut(target)`, und zwar nur bei dem Plug-in, dessen Fläche oder Dialog gerade den Tastaturfokus hat (`target` ist `canvas(arbeitsbereich)` oder `dialog(id)`; eine abgedockte Fläche zählt, sobald ihr Fenster den Fokus hat). Die gezeigte Fläche bekommt die Tasten auch ohne eigenen Fokus (etwa nach Esc), solange niemand tippt, kein Plug-in-Dialog den Fokus hat und kein anderes Bedienelement ihn hat. Sonst tut es nichts. Die Tasten sind die üblichen und in den Einstellungen belegbar. Dazu stehen in „Bearbeiten“ **Kopieren**, **Ausschneiden** und **Einfügen**; sie gelten in der gezeigten Fläche ohne Tastaturfokus und führen dieselben Ereignisse aus (Einfügen holt dafür den Text der Systemzwischenablage; Ausschneiden und Einfügen sind bei gesperrtem Dokument gedämpft). Die Ereignisse dürfen wie ein Befehl das Dokument ändern (ein Rückgängig-Schritt).

## Umgebung

`host-info` enthält `theme` (`light`/`dark`), `unit` (`mm`/`inch`, der Typ heißt `length-unit`, weil `unit` schon die Einheit der Dialogzahlen ist), `decimal` (das Dezimalzeichen) und `settings`. Ändert sich eines davon oder die Sprache, ruft das Programm `on-environment(e)` (höchstens einmal je Bild, mehrere Änderungen werden eine; eine Instanz, die zu dem Zeitpunkt noch lädt, bekommt es nach, sobald sie läuft) und leert seine Zwischenspeicher für Tooltips. Das Plug-in holt dann seine Beschriftungen und Anzeigen neu; Dialogzahlen rechnet das Programm selbst um.

## Symbole (dunkel, @2x)

Symbole liegen im Ordner `icons/` des Pakets; ein Schlüssel (`icon: Some("flaeche")`) nennt sie ohne `.png`. Es gibt vier Varianten: `<name>.png`, `<name>-dark.png`, `<name>@2x.png` und `<name>-dark@2x.png`. Das Programm wählt nach Design und Auflösung (die `@2x`-Dateien ab 1,5 Pixel je Punkt) die beste vorhandene; fehlt eine Variante, gilt die nächstbeste. Jede Variante darf statt `.png` auch `.svg` sein (`<name>.svg`, `<name>-dark.svg` …); gibt es beide, gilt die Endung des Schlüssels, ohne Endung PNG vor SVG. Grenzen: PNG, 256 KiB je Datei, 256 × 256 Pixel (`@2x` bis 512 × 512); SVG siehe unten. Der Schlüssel darf kein `/`, `\`, `:` oder `.` (außer dem `.png` oder `.svg` am Ende) enthalten, nicht selbst auf `-dark` oder `@2x` enden (das wären Varianten eines anderen Symbols) und ist höchstens 256 Bytes lang. Die Symbole gelten in Menüs, Leiste, Umschalter, Baum und Kontextmenü; das Programm sucht die Dateien einmal je Plug-in und Version, nicht in jedem Bild. Das Symbol des Plug-ins selbst ist `icons/plugin.png` (mit den Varianten oben): Die Verlaufsleiste zeigt es bei den Körpern, die das Plug-in angelegt hat; ohne diese Datei zeichnet das Programm ein allgemeines Plug-in-Symbol. Symbole und Bilder (auch die Bilder der Zeichenfläche) liest das Programm nur, wenn kein Teil des Pfads ein Verweis ist (symbolischer Link, Junction). Geladene Bilder merkt es sich; erst ein neuer Stand der Plug-ins (Start, Neustart, Update) prüft die Dateien wieder, und die Texturen nicht mehr gezeichneter oder geänderter Dateien gibt es dabei frei.

### SVG-Symbole

Ein Symbol (auch ein Bild der Zeichenfläche oder ein Katalog-Symbol) darf ein SVG sein. Das Programm prüft es vor dem Zeichnen und rastert es mit `resvg` auf die doppelte eigene Größe, die längere Seite höchstens 256 Pixel (bei `@2x`-Varianten 512); ein größeres SVG wird verkleinert. Symbole sind einfache Grafiken, die Prüfung ist darum eine **Positivliste**; was nicht darauf steht, wird abgelehnt (Standardsymbol, in `cargo planora check` ein Fehler):

- Erlaubte Elemente (im SVG-Namensraum): `svg`, `g`, `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`, `defs`, `linearGradient`, `radialGradient`, `stop`, `title`, `desc`. Alles andere, ausdrücklich auch `use`, `symbol`, `marker`, `mask`, `clipPath`, `pattern`, `filter`, `image`, `text`, `foreignObject`, `style` und `script`, ergibt `icon-svg-unsafe` mit dem Fund.
- Erlaubte Attribute (ohne Namensraum; einzige Ausnahme `xlink:href` an Verläufen), an jedem Element: Darstellung `fill`, `fill-opacity`, `fill-rule`, `stroke`, `stroke-width`, `stroke-opacity`, `stroke-linecap`, `stroke-linejoin`, `stroke-miterlimit`, `transform`; Geometrie `d`, `x`, `y`, `width`, `height`, `rx`, `ry`, `cx`, `cy`, `r`, `x1`, `y1`, `x2`, `y2`, `points`; und `id`. Dazu an `svg`: `viewBox`, `preserveAspectRatio`, `version`; an Verläufen: `gradientUnits`, `gradientTransform`, `spreadMethod`, `fx`, `fy`, `fr`, `href`; an `stop`: `offset`, `stop-color`, `stop-opacity`. Namensraum-Deklarationen (`xmlns`, `xmlns:xlink`) gehen. Alles andere, ausdrücklich auch `opacity` (jede Gruppe damit rastert das Programm in eine eigene Ebene; `fill-opacity`, `stroke-opacity` und `stop-opacity` gehen), `filter` (auch Filterfunktionen wie `blur(…)`), `stroke-dasharray`, `stroke-dashoffset`, `clip-path`, `mask`, `marker-*`, `style`, `class`, `xml:id` und `svg:id`, ergibt `icon-svg-unsafe`. Der Wert `inherit` ist in keinem Attribut erlaubt (`icon-svg-unsafe`); eine Farbe erbt ein Element, indem es sie gar nicht setzt.
- `url(#…)` nur in `fill` und `stroke`, und das Ziel ist ein Verlauf derselben Datei. `href` nur an Verläufen, auf einen anderen Verlauf, ohne Kreis und höchstens vier Schritte. Jede `id` höchstens einmal. Verstöße: `icon-svg-unsafe`.
- `svg` nur als Wurzel; ein verschachteltes `<svg>` ergibt `icon-svg-unsafe`.
- Höchstens 10 000 XML-Knoten, 32 Ebenen tief, 200 zeichnende Elemente (`path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`), 200 Malschichten (je zeichnendes Element eine für die Füllung, wenn sie nicht `none` ist (klein geschrieben; `NONE` ist ungültig und füllt schwarz) – ohne Angabe ist sie schwarz –, und eine für den Strich, wenn er gesetzt und nicht `none` ist; auch geerbt), zusammen 16 KiB in `d` und `points`, 16 Verläufe mit je höchstens 8 `stop` und 32 zeichnende Elemente, deren wirksames `fill` oder `stroke` ein Verlauf ist (auch von einem `g` geerbt) (`icon-too-large`). Ein gewöhnliches Symbol (etwa 30 Formen, drei Verläufe, einige KB Pfade) liegt weit darunter; die Grenzen halten das Rastern eines Symbols mit 512 × 512 Pixeln unter etwa 0,2 s.
- Eine Datei über 256 KiB (`icon-too-large`), kein UTF-8 (auch kein SVGZ), eine DTD, kaputtes XML oder eine Wurzel, die kein `<svg>` im SVG-Namensraum ist (`icon-not-png`, „kein lesbares PNG oder SVG“).

Text zeichnet das Programm nicht; wandle Text und wiederverwendete Teile (`<use>`) vor dem Packen in Pfade um. Viele Zeichenprogramme exportieren Zusatzdaten (etwa Inkscape-Elemente in fremdem Namensraum); speichere dafür als „einfaches SVG“.

## Zeitgrenzen und Speichergrenzen

| Grenze | Wert |
| --- | --- |
| Rechenzeit von Aufrufen, die die Oberfläche bedienen (`handle-dialog`, `on-result`, `on-document`, `tree`, `on-tree`, `on-model`, `on-canvas`, `workspace-tree`, `on-workspace-tree`, `context-menu`, `tooltip`, `on-settings`, `on-environment`) | 200 ms (in einem Dokumentschritt wie ein Befehl, siehe unten) |
| Ereignisse der Zeichenfläche (`on-canvas`), Mittel der letzten 64 | Ziel unter 1 ms; über 8 ms steht einmal ein Hinweis im Protokoll („die Bedienung kann ruckeln“) |
| Rechenzeit von Befehlen (`run-command-in`, `on-paste`, `on-copy`, `on-cut`, `on-job`), `init` und `section-upgrade`; `run-job` hat keine Frist (Abbruch siehe [Jobs](#hintergrund-aufgaben-jobs)) | 5 s |
| Wanduhr je Aufruf samt Zeit in Programmdiensten (`document`, `files`, `folder`, `model`) | 2 s (Oberfläche) bzw. 30 s (Befehl, `init`, `section-upgrade`); baut ein Aufruf der Oberfläche in einem offenen Dokumentschritt einen Verbund (`insert-compound`, `replace-compound`), gelten für ihn 30 s und die Rechenzeit eines Befehls, beide gezählt ab dem Beginn des Aufrufs, damit etwa „OK“ in einem Dialog einen großen Verbund bauen kann; diese Grenze verschiebt sich nicht. Nach `commit`/`rollback` dieses Schritts gelten wieder die Fristen der Oberfläche, gezählt ab dort, höchstens bis zu dieser Grenze. `document.begin`, `begin-long`, `set`, `remove` und `commit` allein verlängern nichts, auch nicht in einem langen Schritt |
| Arbeitsspeicher je Plug-in (alle Speicher und Tabellen zusammen) | `memory-mb`, Standard 512 MB, höchstens 4096 MB; ein gemeinsames Konto für die Hauptinstanz und alle Job-Instanzen |
| Instanzen, Speicher, Tabellen je Plug-in | höchstens 32, 8, 8 |
| Ausgabe (stdout/stderr), die zwischen zwei Aufrufen gemerkt wird | 64 KiB |
| Ein einzelner Schreibaufruf auf stdout/stderr (`output-stream.write`) | 64 KiB werden gelesen, der Rest fällt weg; `blocking-write-and-flush` höchstens 4096 Bytes (darüber bricht der Aufruf mit einem Fehler ab, das ist die Regel von wasmtime-wasi) |
| Warteschlange je Plug-in | 1024 Einträge, Ereignisse (Meldungen, Dialoge, Anfragen) zusammen höchstens 8 MiB; darüber wird verworfen (mit einem Hinweis im Protokoll) |
| Meldung oder Protokolleintrag | 4 KiB, länger wird mit „…“ gekürzt |
| Text für `log.write` und Meldungen, bevor gekürzt wird | 1 MiB; ein längerer Text wird abgewiesen („Die Daten sind zu groß“), nicht gekürzt |
| Dialog (`open-dialog`) | 200 Felder, 1 KiB je Zeichenkette, 200 Einträge je Liste, Tabelle 10 000 Zeilen × 32 Spalten, zusammen 16 MiB |
| Befehle aus `init` | höchstens 100, jede Zeichenkette höchstens 256 Bytes; sonst startet das Plug-in nicht |
| Abschnitt im Dokument | 64 MiB je Plug-in, 512 MiB alle zusammen |
| `files.read/write`, `folder.read/write` | 64 MiB je Aufruf |
| `read-at`, `append` (`files`, `folder`, `data`) | 64 MiB je Aufruf |
| Datei aus `append` (bis `finish`) | 16 GiB |
| Eigener Datenordner (`data` und `cache` zusammen, samt Zwischendateien) | `data-mb`, Standard 1024 MB, höchstens 16384 MB; darüber `data-full` |
| `folder.list` | 10 000 Einträge |
| Jobs je Plug-in | 4 gleichzeitig, weitere in einer Schlange bis 16; darüber `too-many-jobs` |
| Gestartete, noch nicht zugestellte Jobs eines Plug-ins | 64 (auch fertige und abgebrochene, deren `on-job` noch aussteht); darüber `too-many-jobs` |
| Eingaben aller wartenden und laufenden Jobs eines Plug-ins | 256 MiB zusammen; darüber `too-many-jobs` |
| Eingabe (`job.start`) und Ergebnis (`run-job`) eines Jobs | je 64 MiB |
| Abbruch eines Jobs | Merkmal sofort (`job-ctx.cancelled`), harter Abbruch nach 2 s |
| Datei-Griffe | 1024 je Instanz |
| Baum (`tree`, `workspace-tree`) | 10 000 Knoten, Tiefe 32, 256 Bytes je Text, 32 Befehle je Knoten; zusammen 16 MiB, darüber Ausfall |
| Fehlertext eines Exports (`result<_, string>`) | 1 MiB, darüber Ausfall; angezeigt gekürzt auf 4 KiB |
| `model.profiles` | 1 000 000 Punkte bzw. geschätzt 64 MiB je Aufruf |
| `bodies`: Änderungen je Schritt | 1000 (`too-many-bodies`) |
| `bodies`: Körperdaten je Schritt | 256 MiB zusammen (`params`, Netz, Profilpunkte zu 8 Bytes je Koordinate, STEP-Text), geprüft vor dem Kopieren (`step-too-large`) |
| `bodies`: Netze aller Plug-in-Körper im Dokument | 1 GiB zusammen (12 Bytes je Punkt, 4 je Index), geprüft bei `insert`, `replace` und `commit` (`step-too-large`); ein Dokument, das schon darüber liegt, lädt weiter und darf nur nicht wachsen |
| `bodies`: `params` | 1 MiB je Körper (`params-too-large`) |
| `bodies`: Name, Ordner, Bemerkung | 200, 200 bzw. 1000 Zeichen |
| `bodies`: Profil im Rezept | 1 000 000 Punkte |
| `bodies`: STEP-Text, alle STEP-Texte des Dokuments | 64 MiB bzw. 200 MiB zusammen |
| `bodies`: Netz | 50 Millionen Dreiecke |
| `bodies`: Verbund-Anleitung (seit 1.1) | 10 000 Schritte, 10 000 Kopien über alle Schritte, 1 000 `edge-pick` je Schritt, Schlüssel 1 bis 64 Zeichen, Verjüngung unter 89 Grad, Größe von Verrunden und Fase über 1e-6 mm (`invalid-recipe: Schritt n (schlüssel): …`) |
| `model.profile`: Schlüssel | 1 000 000 Bytes, 10 000 Teile |
| `model.distance`, `model.interference` | die Frist des Aufrufs; eine einzelne Boolesche lässt sich nicht unterbrechen |
| Zeichenfläche: Bytes je Aufruf (`upsert`, `remove`, `set-snap-points`, `set-drag-layer`, `set-selection`) | 16 MiB, geprüft vor dem Kopieren |
| Elemente je Arbeitsbereich und Tab (alle Ebenen) | 1 000 000 |
| Ebenen je Arbeitsbereich und Tab (`set-layers`, `upsert`, `set-snap-points`) | 64 |
| Fangpunkte je Arbeitsbereich und Tab (alle Ebenen) | 1 000 000 |
| Punkte je Arbeitsbereich und Tab (Elemente und Fangpunkte) | 4 000 000 |
| Texte und Bildpfade je Arbeitsbereich und Tab (alle Ebenen) | 64 MiB zusammen; darüber lehnt `canvas.upsert` ab („Zu viel Text in der Zeichenfläche …“) |
| Arbeitsbereiche, Gruppen, Knöpfe | 8 je Plug-in, 16 Gruppen je Leiste, 32 Knöpfe je Gruppe; sonst startet das Plug-in nicht |
| Vorschau im Dialog | Höhe 1 bis 600 Punkte, 100 000 Elemente |
| Plätze je Befehl (`places`) | 8 |
| Kontextmenü (`context-menu`) | 64 Einträge, Tiefe 3 |
| Tooltip (`tooltip`, `tree-node.tooltip`) | 1 KiB, länger wird gekürzt; erscheint nach 500 ms Ruhe |
| Statuszeile | Verlauf 50 Meldungen (alle Plug-ins), 16 Balken je Plug-in |
| Einstellungen | 200 Felder, 4 KiB je Wert, 64 KiB zusammen; der Dialog selbst rund 1,2 MiB beim `init`, sonst Ausfall |
| Zwischenablage (`clipboard.write-text`) | 1 MiB je Aufruf, nur in einem vom Nutzer ausgelösten Aufruf |
| Symbole | PNG, 256 KiB, 256 × 256 Pixel (`@2x` 512 × 512); SVG 256 KiB, 10 000 Knoten, Tiefe 32, 200 zeichnende Elemente, 200 Malschichten, 16 KiB Pfaddaten, 16 Verläufe à 8 `stop`, 32 Flächen mit Verlauf, kein `inherit`, Positivliste (siehe [SVG-Symbole](#svg-symbole)), gerastert auf höchstens 256 × 256 Pixel |
| Gleichzeitige Netzanfragen (`net.get`) | 4; weitere bekommen sofort `failed` |
| Ressourcen (WASI-Streams, Wartezeiten) | höchstens 4096 gleichzeitig |
| Zustellungen (`on-result`) je Bild | höchstens 16 und zusammen 200 ms; der Rest kommt im nächsten Bild |

Die Rechenzeit zählt nur, was das Plug-in selbst rechnet; die Wanduhr deckelt den ganzen Aufruf, auch langsame Plattenzugriffe in den Diensten. Wer eine Frist reißt, abstürzt oder den Speicher sprengt, wird angehalten; eine offene Transaktion und ein offener langer Schritt werden verworfen, laufende Jobs enden hart, das Programm zeigt „Das Plug-in ist abgestürzt“ bzw. die Ursache und bietet „Neu starten“ an. Reicht das Budget für Zustellungen in drei Bildern hintereinander nicht (etwa weil `on-result` jedes Mal neue Arbeit anfordert), zählt das ebenfalls als Ausfall („zu viel Arbeit“). Nach drei Ausfällen in einer Sitzung bleibt das Plug-in bis zum Neustart des Programms aus; eine neue Version beginnt wieder bei null. Ein Job, der abstürzt oder seinen Speicher sprengt, ist dagegen kein Ausfall: er endet mit `crashed`.

WASI-Sockets (`wasi:sockets`) und Namensauflösung sind abgeschaltet: Netz gibt es nur über `net.get`. Zugriff auf Dateien gibt es nur über `files`, `folder` und `data`.

## Fehlerkennungen

Feste Kennungen (nicht übersetzt), damit das Plug-in sie vergleichen kann; die Kennungen der Körper (`bodies`, `model`) gibt es seit 0.6, die Tabelle mit `cancelled` und `service-unavailable` ist mit 1.0 festgelegt und gilt für das ganze 1.x. PlanoraCAD und der Test-Host melden dieselben Kennungen (`planora_plugin::limits::CODES`), der Text hinter dem Doppelpunkt darf sich unterscheiden. Bei Kennungen mit Doppelpunkt steht ein übersetzter Text dahinter („`invalid-recipe: …`“, „`cancelled: …`“, „`service-unavailable: …`“): Vergleiche den Anfang.

| Kennung | Wann |
| --- | --- |
| `not-in-job` | eine Job-Instanz ruft eine Schnittstelle, die ein Job nicht hat (`ui`, `document`, `canvas`, `model`, `net`, `folder`, `clipboard`, `settings`, `rights`, `job.start`) |
| `too-many-jobs` | `job.start`, wenn 4 Jobs laufen und 16 warten, die Eingaben aller wartenden und laufenden Jobs zusammen 256 MiB überschritten oder 64 Jobs gestartet und noch nicht zugestellt sind |
| `no-document` | `job.start` mit `watch` ungleich `none`, ohne offenes Dokument |
| `transaction-open` | `document.begin` oder `begin-long`, während schon ein Schritt offen ist |
| `data-full` | `data.write` oder `data.append` über `data-mb` |
| `not-appending` | `finish` ohne vorheriges `append` auf dasselbe Ziel |
| `no-transaction` | `bodies.insert`, `replace` oder `remove` ohne offenen Schritt |
| `unsupported: …` | das Rezept ist gültig, aber der Kern kann es noch nicht (etwa Drehen eines Profils auf beiden Seiten der Achse; bei Verbund-Körpern mit Schritt und Schlüssel, `unsupported: Schritt 3 (rund): …`); `interference` mit einem Netz-Körper (ohne Volumen) und Paare, die der Kern nicht messen kann |
| `invalid-recipe: …` | die Angaben taugen nicht (Ebene, Profil nicht geschlossen, Dicke, Achse, Lage nicht starr, Name leer oder zu lang, STEP ohne genau einen Körper, fehlerhaftes Netz, Zahl außerhalb des Bereichs); bei Verbund-Körpern mit Schritt und Schlüssel (`invalid-recipe: Schritt 37 (magnete): …`, siehe [Zusammengesetzte Körper (1.1)](#zusammengesetzte-körper-11)) |
| `in-use: …` | `remove` eines Körpers, an dem Features des Nutzers hängen (die Namen stehen dahinter) |
| `unknown-body` | die Kennung ist kein Plug-in-Körper, nicht (mehr) vorhanden oder in einen anderen Körper verrechnet |
| `not-owner` | der Körper gehört einem anderen Plug-in |
| `params-too-large` | `params` über 1 MiB |
| `too-many-bodies` | mehr als 1000 Änderungen in einem Schritt |
| `step-too-large` | die Körperdaten eines Schritts überschritten zusammen 256 MiB (`params`, Netz, Profilpunkte, STEP-Text), oder die Netze aller Plug-in-Körper im Dokument würden zusammen 1 GiB überschreiten |
| `document-changed` | beim `commit`: das Dokument hat sich seit `begin` so geändert, dass die vorab vergebenen Kennungen nicht mehr stimmen (nur Schritte mit `insert`) |
| `cancelled: …` | `model.distance` oder `model.interference`: die Rechnung wurde abgebrochen, weil der Aufruf zu lange dauert (Frist des Aufrufs); im Test-Host `TestHost::cancel_model_calls(true)`. `bodies.insert-compound` oder `replace-compound`: der Bau des Verbunds wurde abgebrochen (`cancelled: Schritt <n> (<schlüssel>): …`), der Körper kommt nicht in den Schritt; im Test-Host nicht nachgebildet |
| `service-unavailable: …` | ein Dienst des Programms fehlt, etwa `document`, `files`, `folder` oder `model` in `init` und `on-shutdown` (dort gibt es die Dienste nicht) |

Die übrigen Fehler sind Texte für den Nutzer in seiner Sprache (etwa „Kein Dokument offen.“). Auch eine zu volle Zeichenfläche meldet sich mit einem übersetzten Text („Zu viel Text in der Zeichenfläche …“), wie alle Fehler der Fläche.

## Test-Host: nicht nachgebildet

Mit dem Feature `test-host` von `planora-plugin` laufen die Tests eines Plug-ins mit `cargo test` auf dem eigenen Rechner, ohne PlanoraCAD. Der Test-Host prüft dieselben Grenzen und meldet dieselben festen Fehlerkennungen wie das Programm (beide stehen in `planora_plugin::limits`; ein Test im Programm hält die Tabelle gleich). Was er nicht oder anders nachbildet, steht in `planora_plugin::test_host::NOT_EMULATED` und hier:

- Manifest (plugin.toml): wird nicht gelesen; Rechte, net-hosts und die Namen der Befehlsplätze prüft der Test-Host nicht, data-mb setzt der Test (TestHost::with_data_mb, Vorgabe data-mb aus planora_plugin::limits)
- Netz: keine Verbindung; Antworten gibt der Test (TestHost::answer_net) und sie kommen nach dem Aufruf, der fragte; geprüft werden Länge, https und höchstens max-net gleichzeitige Anfragen, nicht net-hosts, Port und Zugangsdaten
- Fluent: Nachrichten, Terme, Textwerte, Variablen und Auswahl; Pluralregeln nur wie im Deutschen und Englischen (one bei genau 1), keine Funktionen (NUMBER, DATETIME)
- Dialoge: max-dialog-bytes zählt der Test-Host über die Längen der Texte, Zellen und Vorschaubytes, das Programm über die Kopie in seinen Speicher (mit Verwaltungsbytes je Eintrag); die übrigen Grenzen je Feld, Auswahl, Tabelle, Vorschau und Datei-Dialog prüft er wie das Programm
- Zahlenfelder: Formeln und Einheiten werden nicht ausgewertet
- Kürzen auf max-text: Meldungen und Protokolleinträge ja, Fehlertexte des Plug-ins und übersetzte Status- und Knopftexte nicht (der Test-Host übersetzt die Statuszeile nicht)
- Byte-Budget der Argumente von Texten (Status, Schritte, i18n.text: Schlüssel und Werte zusammen 1 MiB): das Programm zählt die Kopie aus dem Speicher des Plug-ins, nativ nicht nachzubilden
- Postfach des Programms: Größe der Warteschlange, Byte-Grenzen und Fristen der Aufrufe
- Ausfälle: Absturz, Frist, Speichergrenze und Neustart des Plug-ins
- Mehrere Dokumente (Tabs): es gibt ein Dokument; Öffnen, Wechseln und Schließen per TestHost::document_event
- Wiederherstellen (Redo) und Abschnitte anderer Plug-ins (max-sections-total-bytes)
- Daten- und freigegebener Ordner: Verweise und Junctions, Groß- und Kleinschreibung der Dateisysteme, Zwischendateien auf der Platte (Anhänge hält der Test-Host im Speicher)
- Jobs: laufen nacheinander und synchron nach dem Aufruf, der sie startete, nie gleichzeitig mit dem Plug-in; bei offenem langem Schritt läuft der Job, nur on-job wartet bis zum Ende des Schritts (wie im Programm); die Job-Instanz ist frisch (ohne init), teilt aber die statischen Variablen des Prozesses; Abbruch des Nutzers über TestHost::cancel_job_after; crashed (Absturz, Speicher, harte Frist) kommt nur bei einem zu großen Ergebnis
- Modell: Skizzen, Profile, Körper, Hüllen, Abstände und Überschneidungen setzt der Test (add_sketch, add_profile, add_body, set_hull, set_distance, set_interference); ohne gesetzten Wert sind distance und interference unsupported; on-model nur über TestHost::model_changed; model.profile findet nur die gleiche Kennung (kein Wiederfinden); Grenzen der Ausgabe (Punkte, Bytes) und Abbruch an der Frist
- Körper: was nur der Kern weiß (Selbstschnitt und Lage der Schleifen im Profil, Gültigkeit des gebauten Körpers, Ausdehnung gedrehter Körper, STEP lesen und dessen Ausdehnung) prüft der Test-Host nicht; geprüft werden wie im Programm Segmente, Lücken und geschlossene Kontur, Wertebereich, Toleranz von Tiefe und Achse, Netz und die Ecken extrudierter Körper. Nicht nachgebildet sind außerdem die Summengrenze der STEP-Texte, in-use (Features des Nutzers auf dem Körper), die Hülle eines eingefügten Körpers (Nullhülle ohne Volumen) und die Bauanleitung von Körpern aus TestHost::add_body
- Verbund-Körper (1.1): Mit dem Merkmal `kern` baut der Test-Host sie wirklich, aber ohne die Ausdehnungsprüfung `check_extent` des Programms; ohne `kern` entfallen alle Baufehler, die Hülle ist null und `volume` ist `none`. Siehe [Der Test-Host mit dem Merkmal `kern`](#der-test-host-mit-dem-merkmal-kern)
- Zeichenfläche: Punkte, Fangpunkte und Textbytes je Arbeitsbereich; Darstellung, Fangen, Treffer, Ziehen, Raster, Hover und Einpassen; Tooltips im Zwischenspeicher; Hinweis auf langsame Ereignisse
- Einfügen über max-clipboard: das Programm schickt nichts an das Plug-in, TestHost::paste gibt dem Test einen Fehler zurück

## Versionen und Nebenversionen

Die Schnittstelle hat die Form `<Major>.<Minor>`. Ein Programm 1.y lädt jedes Plug-in mit `api = "1.x"`, x ≤ y; die Ziffern stehen ohne führende Null („01.0“ und „1.00“ gelten nicht). Ein Plug-in für einen neueren Minor als den des Programms lädt nicht, ein Plug-in mit `api = "0.x"` ebenfalls nicht, und ein Bruch kommt nur mit 2.0. Die Regel steht an einer Stelle (`planora_plugin_package::api_supported`), die PlanoraCAD und `cargo planora check` gemeinsam benutzen.

Der Vertrag selbst (`planora:plugin/…@1.0.0` in den Importnamen der Komponente) braucht dafür nichts Eigenes: Der wasmtime-Linker bindet einen Import `@1.0.0` auch gegen eine Schnittstelle, die das Programm als `@1.1.0` bereitstellt (Test `import_1_0_0_laeuft_gegen_linker_1_1_0`). Er bindet nur innerhalb desselben Majors. Die Prüfung der Fassung leistet darum allein `api` im Manifest; `cargo planora check` wendet dieselbe Regel auf die Vertragsversion der Komponente an. Was eine Nebenversion ändern darf, regelt der folgende Abschnitt. Das `api` im Manifest muss zum Minor des SDK passen, mit dem du baust. Nur `cargo planora new` schreibt es; `cargo planora build` kopiert die `plugin.toml` unverändert. Setze `api` nach einer Aktualisierung des SDK also von Hand auf dessen Minor (`planora_plugin::API_VERSION`); vergisst du es, meldet `cargo planora check` `contract-newer-than-api`; eine Komponente, die gegen 1.1 gebaut ist, aber `api = "1.0"` trägt, lehnen `cargo planora check` (mit `contract-newer-than-api`) und PlanoraCAD (mit `plugin-contract-newer`) mit einer klaren Meldung ab.

### Version 1.1

1.1 fügt die zusammengesetzten Körper hinzu (`bodies.insert-compound` und `replace-compound`, [Zusammengesetzte Körper (1.1)](#zusammengesetzte-körper-11)). Die Welt `plugin`, alle 1.0-Typen und alle 1.0-Funktionen sind unverändert; ein Plug-in mit `api = "1.0"` läuft in PlanoraCAD 1.1 ohne Neubau. Die Zuordnung ist diese:

| Plug-in | Programm 1.0 | Programm 1.1 |
| --- | --- | --- |
| `api = "1.0"` | lädt | lädt |
| `api = "1.1"` | lädt **nicht** (`plugin-contract-newer`) | lädt |

Setzt du ein Plug-in auf `api = "1.1"`, **erhöhe zugleich die eigene `version`** (mindestens die Nebenversion, etwa 0.2.0 auf 0.3.0). Sonst bekäme ein Programm 1.0 über Katalog oder Repo-Link unter derselben Nummer ein Paket, das es nicht laden kann, und der Nutzer sähe keine Aktualisierung. Die Beispiele `beispiel-hallo`, `beispiel-flaeche` und `beispiel-zahnrad` stehen deshalb seit der Umstellung auf 1.1 auf höheren Versionen. Ein Plug-in mit `api = "1.0"`, das gegen das SDK 1.1 gebaut ist, meldet wie bisher `plugin-contract-newer` (und `cargo planora check` `contract-newer-than-api`).

### Was eine Nebenversion 1.x ändern darf

Das Komponentenmodell kennt keine Untertypen: Ein Import passt nur, wenn die Typen, die er benutzt, genau gleich sind. Neue Funktionen in einer bestehenden Schnittstelle sind davon nicht betroffen: Ein 1.0-Plug-in importiert sie nicht und bindet weiter. Ein neuer Fall in einem bestehenden Enum bindet gegen eine 1.0-Komponente nicht mehr (Test `neuer_enum_fall_bindet_nicht`). Darum gilt in 1.x diese Regel:

- **Dazukommen dürfen nur neue Funktionen, neue Schnittstellen und neue Typen.** Ein 1.0-Plug-in sieht sie nicht und läuft unverändert weiter.
- **Bestehende Enums, Variants, Records und Flags bekommen keine neuen Fälle oder Felder, und die Welt `plugin` bekommt keine neuen Exporte,** es sei denn, das Programm 1.y bedient 1.0-Komponenten weiter über eine eigene 1.0-Bindung. Ein wasmtime-Linker kann dieselbe Schnittstelle als `@1.0.0` und als `@1.1.0` nebeneinander mit verschiedenen Signaturen führen, und eine 1.0.0-Komponente bindet dann an die 1.0.0-Fassung (Test `linker_kennt_beide_fassungen`). Die Anpassung trägt dann das Programm, nicht das Plug-in.
- **Alles andere ist ein Bruch und kommt erst mit 2.0:** eine bestehende Funktion ändern oder entfernen, einen Fall, ein Feld oder einen Export entfernen oder umbenennen.

Für dich als Autor heißt das: Ein Plug-in für 1.0 musst du für ein Programm 1.y nie neu bauen. Willst du Neues aus 1.y nutzen, baust du gegen das SDK 1.y und setzt `api = "1.y"`.

## Ältere Plug-ins

PlanoraCAD spricht die Schnittstelle 1.1 und lädt auch Plug-ins für 1.0; eine Abwärtskompatibilität zu 0.1 bis 0.6 gibt es nicht. Das Programm erkennt ein älteres Plug-in am Feld `api` der `plugin.toml`. Ein schon installiertes bleibt in „Datei → Zusatzmodule → Verwalten …“ sichtbar, ist aus und zeigt: „Dieses Plug-in ist für die Schnittstelle 0.4 gebaut; PlanoraCAD braucht 1.0. Bitte eine neue Fassung des Plug-ins installieren.“ Nichts stürzt ab. Der Katalog zeigt dieselbe Meldung statt „Installieren“.

Ein Plug-in auf 1.0 umstellen (von 0.6 aus genügen die Schritte 1, 2 und 7):

1. `wit/plugin.wit` durch `sdk/planora-plugin/wit/plugin.wit` ersetzen (`package planora:plugin@1.0.0;`).
2. In `plugin.toml` `api = "1.0"` setzen und die Version erhöhen.
3. `run_command` streichen; Befehle kommen über `run_command_in(id, ctx)`. Der Export `shutdown` heißt `on-shutdown` (in Rust `on_shutdown`).
4. Fehlende Exporte ergänzen, notfalls leer (siehe das kleinste Plug-in in [Schritt 4 von „Erstes Plug-in“](#erstes-plug-in-in-rust-schritt-für-schritt)), auch die neuen `run_job` und `on_job`.
5. `document::begin(key)` wird `document::begin(key, &[])`; `match` über `DocumentEvent` braucht `StepCancelled` und `Recovered`.
6. Von 0.5 auf 0.6: Der Export `on_edit_body(body, params)` kommt dazu (notfalls `Ok(())`); `Profile` hat das neue Feld `key`, `Picked::Profile` einen dritten Wert (`key`), `Picked::Body(u64)` und `PickKind::Body` sind neu (`match` ergänzen). Wer Körper schreibt, trägt `model-write` in `rights` ein.
7. Neu bauen, packen und als neue Version veröffentlichen (Tag = Version, siehe unten).

Am kürzesten ist der Umstieg auf das [SDK](#das-sdk-planora-plugin): `planora-plugin` als Abhängigkeit eintragen, `wit/` und `wit_bindgen::generate!` streichen, den `Guest` durch `impl Plugin for …` mit `&mut self` und `export!` ersetzen und mit `cargo planora build` bauen; die Schritte 1, 3 und 4 entfallen dann.

Ab 1.0 friert die Schnittstelle ein: Nebenversionen fügen nur nach der Regel unter „Was eine Nebenversion 1.x ändern darf“ hinzu, ein Bruch kommt erst mit 2.0.

## Installieren, Repo-Link und Updates

- **Aus Datei…** installiert eine `.pcplugin` von der Festplatte.
- **Repo-Link** (Feld im selben Dialog, Knopf „Holen“): ein GitHub-Link der Form `github.com/<Besitzer>/<Repo>`, mit oder ohne `https://`, ohne Port oder Abfrage. Das Programm sucht in den Veröffentlichungen (Releases) des Repos:
  - Eine Veröffentlichung enthält **genau eine** `.pcplugin` und optional dazu `<Paket>.sha256` mit der Prüfsumme. Zwei Prüfsummen oder eine Prüfsumme von fremder Adresse lassen die Veröffentlichung ausfallen.
  - Der **Tag ist die Version**, zum Beispiel `v1.2.0` oder `1.2.0`. Entwürfe und Tags ohne Versionsangabe werden übersprungen.
  - Kanal nach dem Zusatz: ohne Zusatz stabil, `beta…` oder `rc…` Beta, alles andere Entwicklerkanal. Angeboten werden nur Versionen, die nach SemVer-Vorrang höher sind als die installierte (Build-Metadaten wie `+abc` zählen nicht); das gilt auch noch beim Einspielen. Gelesen wird die erste Seite der Release-Liste (bis zu 100 Veröffentlichungen).
- Das Programm sucht beim Start (höchstens einmal am Tag) nach Updates für Plug-ins, die über einen Repo-Link installiert wurden, und holt dabei nur die Release-Liste (30 Sekunden). Gibt es neuere Versionen, erscheint ein Hinweis; das Paket selbst wird erst beim Öffnen von „Aktualisieren“ geladen (höchstens 64 MiB, 5 Minuten insgesamt); bis dahin zeigt der Dialog „Wird geholt…“.
- Beim Ersetzen durch eine neue Version bleiben Rechte nur bei gleichem Autor, gleicher Herkunft und gleichen Rechnern erhalten (siehe oben). Daten im Dokument und Tastenbelegungen hängen an der Kennung und bleiben erhalten; ändert die neue Version `document-schema`, stellt sie ältere Daten beim nächsten Öffnen mit `section-upgrade` um.

## In den Katalog

Der Katalog (Reiter **Katalog** im Fenster **Zusatzmodule**) wird kuratiert. Plug-ins kommen nur über Dennis Guse in den Katalog; gepflegt wird er von der Session „PlanoraCAD Plugin-Pläne“, die auch die Plug-in-Repos anlegt. Aufgenommen werden nur Plug-ins von Dennis selbst. Wer ein Plug-in anderer Herkunft anbieten will, nutzt Datei oder Repo-Link (siehe oben).

Regeln für ein Plug-in im Katalog:

- Jedes Plug-in hat ein eigenes GitHub-Repo mit Veröffentlichungen (Releases), die dem Abschnitt „Installieren, Repo-Link und Updates“ genügen (eine `.pcplugin`, Tag = Version, optional `.sha256`). Der Installer von PlanoraCAD liefert keine Plug-ins mit.
- Das Katalog-Repo `KaelanTesseract/PlanoraCAD-Plugins` enthält nur die Liste. Das Programm liest das neueste Release, das weder Entwurf noch Vorabversion ist (GitHub-API `/releases/latest` überspringt beides); das Katalog-Release darf darum nicht als Vorabversion markiert sein. `katalog.json` und die Symbole hängen als Dateien an diesem Release, nicht am Hauptzweig. Der Katalog ist im Programm fest eingetragen und nicht einstellbar.
- `katalog.json` (höchstens 1 MiB), Format 1:

```json
{
  "format": 1,
  "eintraege": [
    {
      "id": "planora.beispiel-hallo",
      "name": { "de": "Beispiel-Hallo", "en": "Example Hello" },
      "beschreibung": { "de": "…", "en": "…" },
      "kategorie": "beispiele",
      "repo": "https://github.com/KaelanTesseract/PlanoraCAD-Plugin-Hallo",
      "symbol": "symbol.png"
    }
  ]
}
```

- `id` ist die Plug-in-Id aus der `plugin.toml`; beim Installieren wird geprüft, dass das Paket genau diese Id trägt, sonst wird nichts installiert; `repo` ist der Repo-Link ohne Port und Abfrage. `kategorie` ist `elektronik`, `import-export`, `werkzeuge` oder `beispiele`; alles andere erscheint als „Sonstiges“.
- `symbol` ist optional und nennt eine weitere Datei im selben Release: PNG (Endung `.png`, höchstens 256 × 256 Pixel) oder SVG (Endung `.svg`, Regeln wie unter [SVG-Symbole](#svg-symbole)), je höchstens 256 KiB. Fehlt es oder ist es ungültig, nimmt das Programm das Standardsymbol. Andere Formate nimmt das Programm nicht an und lädt sie nicht.
- Unbekannte Felder werden ignoriert. Eine unbekannt höhere `format`-Nummer zeigt „Katalog braucht eine neuere PlanoraCAD-Version“ und sonst nichts.
- Version, verlangte Rechte und Autor stammen immer aus dem Plug-in-Repo, nicht aus der Liste. Die Details im Katalog holen die neueste Version und die verlangten Rechte beim Öffnen aus dem Repo des Eintrags (das Paket des neuesten Releases im Kanal, einmal je Sitzung, im Hintergrund); bis zur Antwort steht „wird geladen“, ohne Antwort (offline) bleibt „Neueste Version: –“. Die Installation läuft wie über den Repo-Link; als Herkunft wird zusätzlich „aus dem Katalog“ vermerkt.

## Andere Sprachen (ungetestet)

Jede Sprache, die WASM-Komponenten für `wasm32-wasip2` erzeugen kann, ist grundsätzlich möglich. Die folgenden Wegweiser sind **nicht getestet**; sie sind nur der erste Anlaufpunkt.

- **C und C++:** Bindungen mit `wit-bindgen c` aus der WIT-Datei erzeugen, mit einer WASI-SDK-Version bauen, die Komponenten unterstützt.
- **Go:** mit TinyGo (`-target=wasip2`) bauen; die Bindungen erzeugt `wit-bindgen-go`.
- **Python:** mit `componentize-py` aus der WIT-Datei eine Komponente erzeugen.

Ein eigenes SDK für Python (über `componentize-py`) ist nach 1.0 möglich und braucht keine Änderung am Vertrag.

Wichtig bleibt: Die Komponente muss die Welt `plugin` aus `plugin.wit` umsetzen und darf nur die dort genannten Schnittstellen importieren.

## Leistung

Die Messungen unten sind der Verlauf je Schnittstellen-Fassung, alle unter Windows; für 1.0 kam keine eigene Messung hinzu. Die Messtests der Fläche laufen im Release-Profil vor jedem Release unter Windows und Ubuntu.

Stand 0.1 (Schnittstelle 0.1): Gemessen am 2026-11-20 unter Windows im Release-Profil mit den beiden Beispiel-Plug-ins (`beispiel-hallo`, `test-faelle`, damals Schnittstelle 0.1). Gemessen wird die Zeit von `PluginHost::start_all` bis beide Plug-ins „Running“ sind, ohne die Oberfläche zu starten (ignorierter Test `messung_start` in `crates/planora-plugin-host/tests/host.rs`; Aufruf: `cargo test --release -p planora-plugin-host --test host messung_start -- --ignored --nocapture`).

| Start | Zeit (zwei Läufe) |
| --- | --- |
| ohne Plug-ins | 0,2 bis 0,3 ms |
| mit beiden Plug-ins, erster Start (Übersetzen mit Cranelift) | 32 bis 34 ms |
| mit beiden Plug-ins, zweiter Start (aus dem Zwischenspeicher) | 11 ms |

Der zweite Start liegt rund 11 ms über dem Start ohne Plug-ins; das Ziel waren höchstens 50 ms. Die Plug-ins starten im Hintergrund, die Oberfläche wartet nicht darauf.

`planora-app.exe` (Release) ist mit der Plug-in-Laufzeit (wasmtime) 61,4 MB groß; ein Release-Bau von `master` zum Vergleich lag nicht vor, ein älterer Release-Bau im Hauptordner (Zweig nicht bekannt) hatte 42,7 MB. Der Release-Bau dieses Zweigs dauerte 207 s (ein Vergleichswert von master fehlt).

Stand 0.2 (Schnittstelle 0.2): `planora-app.exe` (Release) ist 63,9 MB groß.

Stand 0.3 (Schnittstelle 0.3, 2026-11-26, Windows, Release): Die Messtests der Zeichenfläche (`cargo test -p planora-app --release --test canvas_perf -- --ignored`) halten ihre Grenzen: `upsert` von 2000 Elementen samt Prüfung und Zwischenspeicher höchstens 5 ms, ein Zoomschritt mit Neubau bei 2000 Elementen höchstens 5 ms, Ziehen von 200 aus 2000 Elementen höchstens 1 ms je Bild (Programmseite).

Stand 0.4 (Schnittstelle 0.4, 2026-11-27, Windows, Release): Die Messtests halten ihre Grenzen: `canvas_perf` (`upsert_2000_under_5ms`, `zoom_step_with_rebuild_under_5ms`, `drag_200_of_2000_under_1ms_per_frame`) und `app_perf_timing` laufen grün (`cargo test -p planora-app --release --test canvas_perf --test app_perf_timing -- --ignored`).

Stand 0.5 (Schnittstelle 0.5, 2026-11-28, Windows): Rechnen Jobs, bleibt die Oberfläche flüssig: Der Test `ui_calls_stay_fast_while_jobs_run` (Host) prüft, dass Aufrufe der Oberfläche auch bei vier laufenden Jobs unter 200 ms bleiben. Die Messtests der Fläche im Release-Profil laufen vor dem Release unter Windows und Ubuntu.
