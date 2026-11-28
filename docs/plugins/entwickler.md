# Plug-ins für PlanoraCAD entwickeln

> **Lizenz zuerst:** Plug-ins müssen unter einer GPL-3.0-verträglichen Lizenz stehen (zum Beispiel `GPL-3.0-only`, `GPL-3.0-or-later`, `MIT`, `Apache-2.0`). Beim Installieren prüft das Programm die Angabe `license` in der `plugin.toml` (SPDX-Kennungen ohne Rücksicht auf Groß- und Kleinschreibung) und zeigt bei unbekannten oder unverträglichen Lizenzen einen deutlichen Hinweis.

Ein Plug-in ist ein kleines WebAssembly-Programm (eine WASM-Komponente), das PlanoraCAD in einer Sandbox ausführt, unter Windows und Ubuntu gleich. Es kann Befehle ins Menü „Datei → Zusatzmodule“ legen (mit Tastenkürzel), Dialoge mit Zahlen, Formeln, Listen und Tabellen öffnen, eigene Daten im Dokument speichern (mit Rückgängig), Knoten im Modellbrowser zeigen, Dateien über den Datei-Dialog lesen und schreiben und mit Erlaubnis des Nutzers Webseiten abrufen, einen Ordner benutzen und Skizzenprofile lesen. Es sieht nur, was die Schnittstelle ihm gibt.

> **Stand der Schnittstelle: 0.4.** Das Programm lädt Plug-ins für 0.2, 0.3 und 0.4 (siehe [Versionsregel (0.2, 0.3 und 0.4)](#versionsregel-02-03-und-04)). Ein Plug-in für eine andere Schnittstellenversion wird nicht geladen; das Programm zeigt dann an, welche Version es braucht und welche es spricht. Plug-ins für 0.1 müssen neu gebaut werden, siehe [0.1-Plug-ins neu bauen](#01-plug-ins-neu-bauen). Neu in 0.3 sind eigene Arbeitsbereiche mit Zeichenfläche, Werkzeugleiste und Baum. Neu in 0.4 sind Befehlsplätze (Menüs, Leiste, Körper im Baum), Kontextmenü und Tooltips auf der Fläche, Statuszeile mit Fortschritt, Einstellungen, Zwischenablage, Umgebung (Design, Einheit) und Symbole für dunkles Design und hohe Auflösung.

## Inhalt

- [Aufbau eines Pakets (`.pcplugin`)](#aufbau-eines-pakets-pcplugin)
- [Die Datei `plugin.toml`](#die-datei-plugintoml)
- [Die Schnittstelle (WIT)](#die-schnittstelle-wit)
- [Erstes Plug-in in Rust, Schritt für Schritt](#erstes-plug-in-in-rust-schritt-für-schritt)
- [Befehle und Tastenkürzel](#befehle-und-tastenkürzel)
- [Daten im Dokument (Abschnitte und Transaktionen)](#daten-im-dokument-abschnitte-und-transaktionen)
- [Knoten im Modellbrowser](#knoten-im-modellbrowser)
- [Dialogbausteine](#dialogbausteine)
- [Datei-Dialog](#datei-dialog)
- [Ordner (Recht `fs-folder`)](#ordner-recht-fs-folder)
- [Modell lesen (Recht `model-read`)](#modell-lesen-recht-model-read)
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
- [Versionsregel (0.2, 0.3 und 0.4)](#versionsregel-02-03-und-04)
- [0.1-Plug-ins neu bauen](#01-plug-ins-neu-bauen)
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
| `icons/` | nein | Symbole (PNG, höchstens 256 × 256 Pixel und 256 KiB), etwa für Arbeitsbereiche (`icons/<Schlüssel>` oder `icons/<Schlüssel>.png`); ab 0.4 auch dunkel und `@2x`, siehe [Symbole (dunkel, @2x)](#symbole-dunkel-2x) |
| `signature` | nein | Signatur; das Programm prüft sie noch nicht und zeigt „signiert, nicht geprüft“ |

Grenzen beim Auspacken: das ganze Paket höchstens 64 MiB, `plugin.wasm` höchstens 32 MiB, höchstens 1000 Einträge.

## Die Datei `plugin.toml`

So sieht die Datei eines Plug-ins für die Schnittstelle 0.4 aus (so steht sie in `beispiel-flaeche`; das Beispiel-Plug-in `beispiel-hallo` ist bei 0.2 geblieben):

```toml
id = "planora.beispiel-flaeche"
name = "Beispiel-Fläche"
version = "0.2.0"
api = "0.4"
author = "Dennis Guse"
license = "GPL-3.0-only"
description = "Beispiel-Plug-in: zwei Arbeitsbereiche mit Zeichenfläche, Rechtecke und Linien zeichnen, wählen, verschieben, löschen und bearbeiten; Kontextmenü, Tooltips, Einstellung, Statuszeile und Zwischenablage."
document-schema = 2
# rights = ["model-read"]       # nur, was das Plug-in braucht
# net-hosts = ["example.org"]   # nur zusammen mit dem Recht "net"
# memory-mb = 256               # optional
```

Ein Plug-in mit `api = "0.2"` lädt weiter unverändert (das mitgelieferte `beispiel-hallo` ist noch so gebaut); es bekommt dann nur die Aufrufe von 0.2, siehe [Versionsregel](#versionsregel-02-03-und-04).

| Feld | Pflicht | Regel |
| --- | --- | --- |
| `id` | ja | Kleinbuchstaben, Ziffern, Punkte und Bindestriche, mindestens ein Punkt, höchstens 64 Zeichen. Das erste Teilstück vor dem ersten Punkt hat keinen Bindestrich. Die Kennung ist dauerhaft: Wer sie ändert, ist für das Programm ein anderes Plug-in (auch die Daten im Dokument und die Tastenbelegungen hängen an ihr). |
| `name` | ja | Anzeigename, nicht leer |
| `version` | ja | genau wie bei SemVer, zum Beispiel `1.2.3` oder `1.3.0-beta.1` |
| `api` | ja | Schnittstellenversion: `"0.4"` (aktuell), `"0.3"` oder `"0.2"` |
| `license` | ja | SPDX-Kennung, GPL-3.0-verträglich |
| `author` | nein | Name des Autors; ändert er sich bei einem Update, fragt das Programm Rechte neu ab |
| `description` | nein | Kurzbeschreibung |
| `rights` | nein | Liste aus `net`, `fs-folder`, `model-read`, `model-write` |
| `net-hosts` | nur mit `net` | Rechnernamen, die das Plug-in abrufen darf (nur der Name, ohne `https://`, Pfad oder Port; keine IP-Adressen, auch nicht als Zahl wie `2130706433` oder `0x7f000001`) |
| `memory-mb` | nein | Arbeitsspeicher für das ganze Plug-in, 1 bis 4096, Standard 512; gilt zusammen für die Hauptinstanz und alle Job-Instanzen |
| `document-schema` | nein | Schema der Daten, die das Plug-in im Dokument ablegt (`document.set`). Älteres Schema im Dokument: beim Öffnen `section-upgrade` (läuft das Plug-in dann noch nicht, sobald es läuft); neueres oder gescheitertes Umstellen: Abschnitt nur lesbar. Ohne Angabe prüft das Programm das Schema nicht. Siehe [Schema und Umstellen](#schema-und-umstellen) |

`net` ohne `net-hosts` und `net-hosts` ohne `net` werden abgelehnt. Die Rechte hier beschreiben, was das Plug-in braucht; erteilt werden sie erst vom Nutzer (siehe [Rechte und Anfragen](#rechte-und-anfragen)).

## Die Schnittstelle (WIT)

Die Schnittstelle steht in `crates/planora-plugin-api/wit-0.4/plugin.wit` (Paket `planora:plugin@0.4.0`, Welt `plugin`); die Fassungen 0.3 (`wit-0.3/`) und 0.2 (`wit/`) liegen unverändert daneben. Das Plug-in bekommt vom Programm diese Schnittstellen:

| Schnittstelle | Funktionen | Recht |
| --- | --- | --- |
| `log` | `write(level, text)` schreibt ins Programmprotokoll | – |
| `i18n` | `text(key, args)` liefert einen Text aus den `.ftl`-Dateien des Plug-ins in der Sprache des Programms | – |
| `ui` | `message(level, text)`, `open-dialog(dialog)`, `close-dialog(id)`, `choose-file(mode, filters, suggested) -> request-id` | – |
| `rights` | `request(recht) -> request-id`, `granted(recht) -> bool` | – |
| `net` | `get(url) -> result<request-id, string>` | `net` |
| `document` | `get()`, `begin(label-key)`, `set(section)`, `remove()`, `commit()`, `rollback()` | – |
| `files` | `read(griff)`, `write(griff, bytes)` für Dateien aus dem Datei-Dialog | – |
| `folder` | `list(rel)`, `read(rel)`, `write(rel, bytes)` im freigegebenen Ordner | `fs-folder` |
| `model` | `sketches()`, `profiles(skizze)` | `model-read` |
| `canvas` (0.3) | `upsert`, `remove`, `clear-layer`, `set-layers`, `set-snap-points`, `set-drag-layer`, `set-selection`, `set-cursor-hint`, `fit-view`, `set-grid`, `want-hover`, `begin-tool`, `end-tool` (siehe [Zeichenfläche](#zeichenfläche-und-zeichenbefehle-bytes)) | – |
| `ui` (0.4, zusätzlich) | `status(status)`, `progress(key, label-key, fraction)`, `progress-done(key)` (siehe [Statuszeile und Fortschritt](#statuszeile-und-fortschritt)) | – |
| `settings` (0.4) | `get(key) -> option<string>`: der gespeicherte Wert einer Einstellung (siehe [Einstellungen](#einstellungen)) | – |
| `clipboard` (0.4) | `write-text(text)`: nur schreiben, nur in einem vom Nutzer ausgelösten Aufruf (siehe [Zwischenablage](#zwischenablage)) | – |

Das Plug-in selbst muss diese Funktionen liefern (auch wenn es sie nicht braucht, dann leer):

| Export | Wann | Darf |
| --- | --- | --- |
| `init(info)` | einmal beim Start; liefert die Befehle (`registration`) oder einen Fehlertext | ohne `document`, `files`, `folder`, `model` |
| `run-command(id)` | der Nutzer wählt einen Befehl (Menü oder Taste) | alles |
| `handle-dialog(id, event)` | Eingaben im Dialog: `changed`, `ok`, `cancel` | alles |
| `on-result(id, result)` | Antwort auf eine Anfrage: `granted`, `denied`, `http(...)`, `failed(text)`, `file(griff)`, `cancelled` (in WIT heißt der Parameter `%result`) | alles |
| `shutdown()` | beim Beenden | ohne `document`, `files`, `folder`, `model` |
| `on-document(event)` | `opened`, `switched` (anderes Tab aktiv), `changed-by-undo`, `closed` | nur lesen |
| `section-upgrade(old-schema, bytes)` | beim Öffnen eines Dokuments mit älterem Schema | nur lesen |
| `tree()` | das Programm braucht die Baumknoten des aktiven Dokuments | nur lesen |
| `on-tree(node, event)` | `select`, `set-visible(bool)`, `command(id)` an einem Knoten | `select` nur lesen, sonst alles |
| `on-model(changed)` | Skizzen des aktiven Dokuments haben sich geändert (höchstens einmal je Bild) | nur lesen |
| `on-canvas(workspace, event)` (0.3) | Ereignisse der Zeichenfläche eines Arbeitsbereichs (siehe [Werkzeuge und Ziehen](#werkzeuge-und-ziehen)) | alles; `tool-ended(cancelled)` nur lesen |
| `workspace-tree(workspace)` (0.3) | die Baumknoten eines Arbeitsbereichs | nur lesen |
| `on-workspace-tree(workspace, node, event)` (0.3) | wie `on-tree`, im Baum des Arbeitsbereichs | `select` nur lesen, sonst alles |
| `run-command-in(id, ctx)` (0.4) | der Nutzer wählt einen Befehl; `ctx` nennt Arbeitsbereich und Ziel (siehe [Befehlsplätze](#befehlsplätze)). Bei 0.4 wird `run-command` nie gerufen | alles |
| `context-menu(workspace, at, ids)` (0.4) | Rechtsklick auf der Fläche ohne Werkzeug: das Menü an dieser Stelle | nur lesen |
| `tooltip(workspace, id)` (0.4) | der Zeiger ruht auf einem Element | nur lesen |
| `on-settings(changed)` (0.4) | Einstellungen wurden mit „OK“ geändert | nur lesen |
| `on-environment(e)` (0.4) | Design, Einheit, Dezimalzeichen oder Sprache haben gewechselt | nur lesen |
| `on-paste(target, text)`, `on-copy(target)`, `on-cut(target)` (0.4) | Einfügen, Kopieren, Ausschneiden bei Fokus auf Fläche oder Dialog | alles |

„Nur lesen“ heißt: `document.begin`, `document.set`, `document.remove`, `document.commit`, `files.write` und `folder.write` geben den Fehler „In diesem Aufruf nicht erlaubt (er darf nur lesen).“; alles andere (`document.get`, `model.*`, `folder.list`/`folder.read`, `files.read`, Meldungen, Protokoll, Texte) geht. Die Dienste `document`, `files`, `folder` und `model` gibt es nur während eines Aufrufs aus dem Programm; in `init` und `shutdown` liefert `document.get()` nichts und die übrigen geben einen Fehler.

Anfragen des Plug-ins (Rechte, Netz, Datei-Dialog) blockieren das Programm nicht: Sie werden eingereiht und später über `on-result` mit derselben Kennung beantwortet. `document`, `files`, `folder` und `model` dagegen sind direkte Aufrufe mit sofortiger Antwort.

## Erstes Plug-in in Rust, Schritt für Schritt

Als Vorlage dient `plugins/beispiel-hallo`. Es zeigt alle Bausteine an vier Befehlen:

- **Hallo sagen:** ein Dialog mit Name und „Laut“, der Gruß kommt als Meldung.
- **Hallo zählen:** ein Zähler im Dokument (ein Rückgängig-Schritt „Hallo zählen“); der Baumknoten „Hallo ({n})“ zeigt ihn, sein Rechtsklick bietet den Befehl noch einmal an.
- **Text importieren:** der Datei-Dialog des Programms; die Meldung nennt die Zahl der Zeilen.
- **Profil lesen:** ein Dialog mit „Im Modell wählen“ (Recht `model-read`); die Meldung nennt die Zahl der Segmente.

1. **Rust und das Ziel installieren.** Du brauchst Rust 1.85 oder neuer (das Beispiel nutzt Edition 2024; `rustc --version` zeigt die Version, `rustup update` bringt sie auf Stand).
   ```
   rustup target add wasm32-wasip2
   ```
2. **Projekt anlegen**, und zwar außerhalb des PlanoraCAD-Repos: Liegt der Ordner darin, hält Cargo ihn für einen Teil des Repo-Workspace und baut ihn nicht für sich (die Beispiele unter `plugins/` haben dafür ihren eigenen Workspace).
   ```
   cargo new --lib mein-plugin
   ```
3. **`Cargo.toml` anpassen.** Der Crate wird als `cdylib` gebaut und braucht `wit-bindgen`:
   ```toml
   [package]
   name = "mein-plugin"
   version = "0.1.0"
   edition = "2024"
   license = "GPL-3.0-only"
   publish = false

   [lib]
   crate-type = ["cdylib"]

   [dependencies]
   wit-bindgen = { version = "0.63", default-features = false, features = ["macros", "realloc"] }
   ```
4. **WIT-Datei bereitstellen.** Kopiere die WIT-Datei der Version, für die du baust, nach `wit/plugin.wit` in dein Projekt: für 0.3 `crates/planora-plugin-api/wit-0.3/plugin.wit` (beginnt mit `package planora:plugin@0.3.0;`), für 0.2 `crates/planora-plugin-api/wit/plugin.wit`. Wer die Zeichenfläche nutzt, bindet zusätzlich den Crate `planora-plugin-api` ein (Pfad oder Git; er hat keine Abhängigkeiten) und schreibt die Zeichenbefehle mit `planora_plugin_api::draw::Writer`.
5. **`src/lib.rs` schreiben.** `wit_bindgen::generate!` erzeugt die Bindungen aus der WIT-Datei, dann setzt ein Typ `Guest` um. `generate_all` lässt wit-bindgen auch Bindungen für Schnittstellen aus anderen WIT-Paketen erzeugen, die eine Welt einbindet (ohne die Angabe müsste jede davon unter `with` stehen, sonst bricht der Bau ab). `plugin.wit` braucht heute keine fremden Pakete; die Angabe schadet nicht. Die Typen der Schnittstelle liegen unter `planora::plugin::…`. Das kleinste Plug-in für 0.2:
   ```rust
   // Der erzeugte Code für `ui.choose-file` hat mehr als sieben Parameter.
   #![allow(clippy::too_many_arguments)]

   wit_bindgen::generate!({ path: "wit", world: "plugin", generate_all });

   use planora::plugin::types::Command;

   struct Mein;

   impl Guest for Mein {
       fn init(_info: HostInfo) -> Result<Registration, String> {
           Ok(Registration {
               commands: vec![Command {
                   id: "hallo".into(),               // Kennung, kommt in run_command zurück
                   label_key: "hallo-befehl".into(), // Schlüssel in languages/*.ftl
                   icon: None,
                   shortcut: None,                   // oder Some("Strg+Umschalt+H".into())
               }],
           })
       }
       fn run_command(_id: String) -> Result<(), String> { Ok(()) }
       fn handle_dialog(_id: String, _event: DialogEvent) -> Result<(), String> { Ok(()) }
       fn on_result(_id: u64, _result: RequestResult) {}
       fn shutdown() {}
       // Neu in 0.2; leer, wenn das Plug-in Dokument, Baum und Modell nicht nutzt.
       fn on_document(_e: DocumentEvent) {}
       fn section_upgrade(_old: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> { Ok(bytes) }
       fn tree() -> Vec<TreeNode> { Vec::new() }
       fn on_tree(_node: String, _e: TreeEvent) {}
       fn on_model(_changed: Vec<u64>) {}
   }

   export!(Mein);
   ```
   Den vollständigen Ablauf mit Dialogen, Dokument, Baum, Datei-Dialog und Modell zeigt `plugins/beispiel-hallo/src/lib.rs` (Vertrag 0.2). Ein Plug-in für 0.3 liefert zusätzlich `on_canvas`, `workspace_tree` und `on_workspace_tree` (leer, wenn es keinen Arbeitsbereich anmeldet), und `Command` hat das Feld `workspace` (`None`: wie bisher), `Registration` das Feld `workspaces`. Arbeitsbereiche mit Zeichenfläche zeigt `plugins/beispiel-flaeche/src/lib.rs`.
6. **Texte anlegen.** In `languages/de.ftl` und `languages/en.ftl` stehen die Schlüssel, die du in `label-key`, `title-key`, `document.begin` und `i18n::text` benutzt (siehe `plugins/beispiel-hallo/languages/`). Fehlt der Schlüssel eines Rückgängig-Schritts (`document.begin`), heißt der Schritt „{Name}: {Schlüssel}“.
7. **`plugin.toml` schreiben** (Felder siehe oben).
8. **Bauen.**
   ```
   cargo build --release --target wasm32-wasip2
   ```
   Heraus kommt `target/wasm32-wasip2/release/mein_plugin.wasm`.
9. **Paket packen.** Im Repo erledigt das `tools/build-plugins.ps1` (Windows) bzw. `tools/build-plugins.sh` (Ubuntu): Es baut die Beispiele in `plugins/` und packt sie mit `crates/planora-plugin-host/examples/pack.rs` nach `crates/planora-plugin-host/tests/data/`. Für ein eigenes Plug-in packst du `plugin.toml`, die gebaute `.wasm` (als `plugin.wasm`), den Ordner `languages/` und gegebenenfalls `icons/` in ein ZIP und nennst es `mein-plugin.pcplugin`.
10. **Ausprobieren.** In PlanoraCAD „Datei → Zusatzmodule → Verwalten …“ öffnen, dann „Aus Datei…“ und die `.pcplugin` wählen. Rechte und Lizenz werden angezeigt, nach dem Bestätigen erscheinen die Befehle unter „Datei → Zusatzmodule“.

## Befehle und Tastenkürzel

- Befehle meldet `init` in `registration.commands` an (höchstens 100). Die volle Kennung eines Befehls ist `<plugin-id>.<befehl-id>`, zum Beispiel `planora.beispiel-hallo.zaehlen`.
- Jeder Befehl steht unter „Datei → Zusatzmodule“ (hat ein Plug-in mehrere Befehle, in einem Untermenü mit seinem Namen) und lässt sich in den Einstellungen bei den Tastenkürzeln belegen (eine Gruppe je Plug-in). Die Belegung wird unter der vollen Kennung gespeichert und bleibt erhalten, auch wenn das Plug-in eine Zeit lang fehlt („Plug-ins, die gerade nicht laufen“).
- `shortcut` schlägt ein Kürzel vor, geschrieben wie in der Konfiguration: Umschalttasten mit deutschem Namen (`Strg`, `Umschalt`, `Alt`), dann die Taste, mit `+` getrennt, zum Beispiel `Strg+Umschalt+H`. Das Programm übernimmt den Vorschlag nur, wenn er lesbar und frei ist; ein unbrauchbarer Vorschlag wird still übergangen (nur ein Eintrag im Protokoll), bei Gleichstand behält die eingebaute Aktion die Taste. Fest vergeben sind Tab ohne Strg/Alt und die Pfeile links/rechts ohne Strg, Alt und Umschalt; Entf und Eingabe nur für Befehle ohne Arbeitsbereich (die auch in der Skizze gelten), ein Befehl mit `workspace` darf sie haben (`Entf`, `Eingabe`).
- Plug-in-Befehle ohne Arbeitsbereich gelten überall (nicht nur im Modell oder in der Skizze), Befehle mit `workspace` nur in diesem Arbeitsbereich (siehe [Tasten je Arbeitsbereich](#tasten-je-arbeitsbereich)); beides nur als Tasten, nicht als Mausgesten.

## Daten im Dokument (Abschnitte und Transaktionen)

Jedes Plug-in hat im Dokument höchstens einen eigenen **Abschnitt**: ein Schema (`u32`) und beliebige Bytes. Der Abschnitt gehört zum Dokument wie Skizzen und Körper: Er kommt mit Speichern, Versionen, Autosicherung und Rückgängig mit. Was in den Bytes steht, bestimmt das Plug-in allein.

```rust
use planora::plugin::document;
use planora::plugin::types::Section;

fn zaehlen() -> Result<(), String> {
    let n = document::get()                       // eigener Abschnitt des aktiven Dokuments
        .and_then(|s| <[u8; 4]>::try_from(s.bytes.as_slice()).ok())
        .map_or(0, u32::from_le_bytes);
    document::begin("hallo-zaehlen-schritt")?;   // Text des Rückgängig-Schritts (Schlüssel)
    document::set(&Section { schema: 1, bytes: (n + 1).to_le_bytes().to_vec() })?;
    document::commit()                            // ein Rückgängig-Schritt
}
```

Regeln:

1. **`get()`** liefert den eigenen Abschnitt des **aktiven** Tabs oder `none` (kein Abschnitt, kein Dokument, beschädigt oder gesperrt, Umstellung steht aus).
2. **`begin(label-key)`** öffnet eine Transaktion im gerade aktiven Tab. Der Schlüssel wird beim Aufruf übersetzt und ist der Text des Rückgängig-Schritts (im Menü „Rückgängig: …“). `begin` scheitert ohne offenes Dokument („Kein Dokument offen.“), während eine Skizze offen ist („Während eine Skizze offen ist, lässt sich das Dokument nicht ändern.“), in einer alten Version, beim Exportieren oder in einem Wahlmodus, und wenn schon eine Transaktion offen ist (je Plug-in höchstens eine).
3. **`set(section)`** und **`remove()`** gehen nur zwischen `begin` und `commit`. Mehrere `set` in einer Transaktion ergeben einen Schritt mit dem letzten Stand. `remove()` entfernt den eigenen Abschnitt.
4. **`commit()`** macht daraus genau einen Rückgängig-Schritt; das Dokument gilt als geändert. Ohne Änderung (oder mit denselben Bytes) entsteht kein Schritt. Wurde das Tab seit `begin` gewechselt oder geschlossen, gibt `commit` den Fehler „Das Dokument wurde seit „begin“ gewechselt oder geschlossen; nichts wurde geändert.“ Der Schritt wird gleich nach dem Aufruf angewendet; `commit` meldet vorher schon Ok (das Programm hat alles vorab geprüft).
5. **`rollback()`** verwirft die offene Transaktion. Endet ein Aufruf mit offener Transaktion (normal, mit Fehler, Absturz oder Frist), rollt das Programm sie zurück: Nichts wird geändert.
6. **Rückgängig und Wiederholen**, die den Abschnitt ändern, melden `on-document(changed-by-undo)`; das Plug-in liest dann mit `get()` neu. Ebenso nach `opened`, `switched` und `closed`. Diese Ereignisse dürfen nur lesen.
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

Ein nur lesbarer oder gesperrter Abschnitt bleibt beim Speichern Byte für Byte erhalten. Nimmt der Nutzer den Schritt „Daten von … umgestellt“ zurück, ist der Abschnitt bis zum erneuten Öffnen gesperrt, und `get()` liefert die alten Bytes im alten Schema; prüfe darum immer `schema`.

### Fehlende Plug-ins und beschädigte Daten

- Öffnet jemand ein Dokument mit Daten eines Plug-ins, das nicht installiert ist, bleiben die Daten unverändert erhalten und werden mitgespeichert. Der Nutzer sieht einen Hinweis und im Browser einen grauen Knoten „{id} (nicht installiert)“; dessen Rechtsklick bietet „Daten entfernen …“ (ein normaler Rückgängig-Schritt; frühere Versionen behalten die Daten).
- Fehlt die Datei eines Abschnitts oder stimmt ihre Prüfsumme nicht, öffnet sich das Dokument mit Hinweis; der Abschnitt bleibt als „beschädigt“ mit seinem Verweis erhalten, `get()` liefert `none`, `set`/`remove` geben Fehler. Auch bei installiertem Plug-in zeigt der Browser dafür einen grauen Knoten „{Name} (Daten beschädigt)“ mit „Daten entfernen …“ (gleiche Rückfrage, ein Rückgängig-Schritt); danach kann das Plug-in wieder neu schreiben. Beschädigte Abschnitte zählen nicht zur Grenze von 512 MiB.

### Ablage in der Datei (Format 24)

Ein Dokument mit Plug-in-Abschnitten wird im Dateiformat 24 gespeichert. Die Versionsdatei nennt je Plug-in Schema, Datei und Größe; die Bytes liegen in `<dokument>.pcad/plugin-daten/<sha256>.bin` (64 Kleinbuchstaben-Hex-Zeichen). Gleiche Bytes liegen nur einmal auf der Platte, auch über viele Versionen. Dateien, auf die keine Version und keine Autosicherung mehr verweist, werden beim Löschen von Versionen aufgeräumt. Ein Dokument ohne Abschnitte wird wie bisher bytegleich im alten Format geschrieben.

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
- Das Programm fragt `tree()` neu ab nach jedem `commit`, nach Rückgängig/Wiederholen, beim Tab-Wechsel, Öffnen und Schließen, beim Start des Plug-ins und nach Auge oder Befehl am Knoten. Sonst gilt die gemerkte Liste (je Tab und Plug-in). Ändert sich der Baum aus anderem Grund, löst ein `commit` die Neuabfrage aus.
- `label` ist fertiger Text (über `i18n::text` übersetzen). `icon` ist ein Dateiname aus `icons/` im Paket, mit oder ohne `.png`, ohne Pfadteile; PNG mit höchstens 256 × 256 Pixeln und 256 KiB, sonst nimmt das Programm das Standardsymbol.
- Ereignisse in `on-tree(node, event)`:
  - `select`: Klick auf die Zeile (darf nur lesen).
  - `set-visible(bool)`: Klick auf das Auge. Das Plug-in merkt sich den Zustand und liefert ihn beim nächsten `tree()` in `visible`.
  - `command(id)`: Befehl aus dem Rechtsklick. Angeboten werden nur Befehle aus `commands`, die das Plug-in in `init` angemeldet hat (Beschriftung aus der Anmeldung). Das Plug-in bekommt **nicht** `run-command`, sondern `on-tree(node, command(id))` und weiß so, an welchem Knoten der Befehl gewählt wurde; Transaktionen gehen hier wie in `run-command`.
- Grenzen: höchstens 10 000 Knoten, Tiefe 32, Texte (Kennung, Beschriftung, Symbol, Befehl) je 256 Bytes, 32 Befehle je Knoten, Kennungen nicht leer und eindeutig. Ein Baum über den Grenzen wird abgelehnt (keine Knoten). Zusammen höchstens 16 MiB (Texte plus Verwaltung im Programm, etwa 128 Bytes je Knoten und 24 je Befehl); einen größeren Baum hebt das Programm gar nicht, es hält das Plug-in an (Ausfall „Der Baum ist größer als 16 MiB“).
- Ein ausgefallenes oder ausgeschaltetes Plug-in hat keine Wurzel.

## Dialogbausteine

Ein Dialog (`ui.open-dialog`) besteht aus Feldern (`field`: Kennung, Schlüssel der Beschriftung, Art). Die Arten in 0.2:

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
- **„Im Modell wählen“ (`pick`)** braucht das Recht `model-read` (ohne Recht ist der Knopf gesperrt, Hinweis „Braucht das Recht „Modell lesen“.“). Skizzen wählt man über ihre Kurven oder Punkte, Profile in jeder sichtbaren fertigen Skizze; der Index ist die Stelle in `model.profiles(skizze)`. Esc, Rechtsklick oder ein zweiter Klick auf den Knopf brechen ab und behalten den alten Wert. Das Wählen endet auch, wenn ein anderer Befehl oder Wahlmodus beginnt oder das Tab wechselt; ein Plug-in-Wählen beendet umgekehrt andere Wahlmodi. Während eine Skizze offen ist, ist der Knopf gesperrt („Erst die Skizze beenden.“). Es wählt immer nur ein Dialog zugleich.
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
- Grenze: 64 MiB je `read`/`write`.

## Ordner (Recht `fs-folder`)

Für eine Bibliothek aus vielen Dateien (etwa Bauteile) gibt der Nutzer dem Plug-in einen Ordner frei:

1. Das Plug-in ruft `rights.request(fs-folder)`. Die Nachfrage enthält „Ordner wählen …“ und den Haken „auch schreiben“; „Erlauben“ und „Nur diesmal“ gehen erst mit gewähltem Ordner.
2. Danach arbeiten `folder.list(rel)`, `folder.read(rel)` und `folder.write(rel, bytes)` relativ zu diesem Ordner. `folder.write` braucht den Haken „auch schreiben“ („In diesem Ordner darf das Plug-in nicht schreiben.“).

Regeln:

- Pfade sind relativ und nutzen `/` (auch unter Windows). Abgelehnt werden `\`, `:`, `..`, `.`, leere Teile, Teile, die auf Punkt oder Leerzeichen enden, Gerätenamen (`CON`, `NUL`, `COM1` …), Steuerzeichen und Pfade über 1 KiB. Der leere Pfad `""` meint den Ordner selbst (für `list`).
- Verweise (symbolische Links, Junctions) unter dem Ordner sind verboten („Verweise … sind nicht erlaubt.“); was nach dem Auflösen außerhalb liegt, wird abgelehnt. Der gewählte Ordner selbst darf ein Verweis sein.
- `list` liefert die Namen der Einträge eines Unterordners (höchstens 10 000), Ordner mit `/` am Ende; Verweise erscheinen nicht.
- `read` und `write` höchstens 64 MiB je Aufruf; `write` schreibt atomar.
- Nimmt der Nutzer das Recht im Fenster „Zusatzmodule“ zurück, geben alle `folder.*` den Fehler „Das Recht „…“ wurde zurückgenommen.“; es gibt keine offenen Griffe, jeder Aufruf prüft neu.
- Fehlertexte nennen keine absoluten Pfade.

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
- `on-model(changed)` meldet höchstens einmal je Bild die Kennungen (sortiert) der Skizzen, die neu sind, gelöscht wurden oder deren Profile, Ebene oder Name sich geändert haben. Es gilt nur für das aktive Tab; ein Tab-Wechsel meldet `on-document(switched)` und kein `on-model`. `on-model` bekommt nur ein Plug-in, das `model-read` gerade hat (auch „Nur diesmal“).
- Ohne Recht geben `model.*` einen Fehler; das Programm pflegt die Modelldaten nur, solange ein laufendes Plug-in `model-read` im Manifest hat und nicht auf Dauer abgelehnt wurde.

## Rechte und Anfragen

Es gibt vier Rechte:

| Recht | Wofür | Stand in 0.2 |
| --- | --- | --- |
| `net` | `net.get` | verfügbar |
| `fs-folder` | `folder.*` in einem gewählten Ordner | verfügbar |
| `model-read` | `model.*`, `on-model`, „Im Modell wählen“ | verfügbar |
| `model-write` | Modell ändern | noch nicht: `rights.request` antwortet ohne Nachfrage mit `denied`, der Installationsdialog zeigt „in dieser Version noch nicht verfügbar“ |

Ein Recht muss in der `plugin.toml` stehen und wird dann vom Nutzer erteilt:

- Direkt nach dem Installieren hat ein Plug-in **kein** Recht.
- Beim ersten Gebrauch (`rights.request`) fragt das Programm mit „Erlauben“, „Nur diesmal“ oder „Ablehnen“. „Erlauben“ und „Ablehnen“ gelten auf Dauer. „Nur diesmal“ wird nie gespeichert:
  - bei `net` gilt es nur für die Anfrage, die gefragt hat (und für Anfragen desselben Rechts, die bis zur Antwort warten); die nächste fragt wieder;
  - bei `fs-folder` und `model-read` gilt es, bis die laufende Instanz endet (Neustart des Plug-ins oder des Programms), weil Ordner und Modell aus vielen kleinen Aufrufen bestehen.
- Jede Anfrage trägt eine Kennung (`request-id`), die das Plug-in von `rights.request`, `net.get` bzw. `ui.choose-file` zurückbekommt; die Antwort kommt später über `on-result` mit derselben Kennung. `rights.granted(recht)` sagt, ob das Recht gerade gilt (auf Dauer oder „Nur diesmal“).
- Der Nutzer kann ein erteiltes Recht im Fenster „Zusatzmodule“ jederzeit zurücknehmen; beim Ordner-Recht vergisst das Programm dabei auch den Ordner.
- Bei einem Update bleiben erteilte Rechte nur erhalten, wenn `author` und die Herkunft gleich bleiben (derselbe Repo-Link, oder beide aus einer Datei, oder beide mitgeliefert); ändert sich `net-hosts`, entfällt das Recht `net` und wird neu gefragt. Fehlt `author`, wird immer neu gefragt.
- Beim Programmstart gelten gespeicherte Rechte nur, wenn Autor, Herkunft und `net-hosts` zur geladenen `plugin.toml` passen. Ein gespeichertes Ordner-Recht ohne gültigen (absoluten) Ordner gilt als nicht erteilt.

`net.get` erlaubt nur `https`, Port 443, keine Zugangsdaten in der Adresse, keine IP-Adressen und nur Rechner aus `net-hosts`. Weiterleitungen werden Schritt für Schritt geprüft.

## Arbeitsbereiche, Leiste und Baum

Ab 0.3 kann ein Plug-in in `init` eigene **Arbeitsbereiche** anmelden (`registration.workspaces`, höchstens 8). Jeder hat eine Kennung (`[a-z0-9-]`, eindeutig), einen Text-Schlüssel, optional ein Symbol und eine Werkzeugleiste aus Gruppen:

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

Elemente, Kennungen und Punkte gehen als Bytes. In Rust schreibt sie `planora_plugin_api::draw` (`Writer`, `write_ids`, `write_points`); das Programm liest sie mit derselben Bibliothek. Alle Zahlen sind little-endian.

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
- **Werkzeuge:** `begin-tool(workspace)` beginnt ein Werkzeug (meist in `run-command`); danach gehen Zeiger und unbelegte Tasten ans Plug-in: `pointer-down`, `pointer-up`, `pointer-move` (höchstens eine je Bild, die letzte; nur während eines Werkzeugs oder mit `want-hover`) und `key`. `pointer.pos` ist der gefangene Punkt, `raw` der ungefangene, `snap` sagt, woran gefangen wurde. Zwischenstände hält das Plug-in selbst und zeigt sie in einer eigenen Ebene (Vorschau, Kennung 0).
- **Transaktion nur im Aufruf:** Eine Transaktion lebt nur innerhalb eines Aufrufs; was an seinem Ende offen ist, verwirft das Programm. Das Werkzeug schreibt jedes Ergebnis im abschließenden Aufruf in **einem** `begin`/`commit` (ein Ergebnis, ein Rückgängig-Schritt). Wie in Fusion bleibt es danach meist aktiv (die Linie in `beispiel-flaeche` setzt am Endpunkt fort), bis Esc, Rechtsklick oder ein anderer Befehl es beendet; `end-tool` ist nur nötig, wenn das Werkzeug sich selbst beenden will (etwa nach genau einem Ergebnis).
- **Ende von außen:** Beendet das Programm das Werkzeug, kommt genau ein `tool-ended(grund)`: `escape` (Esc), `context` (Rechtsklick) oder `switched` (anderer Befehl, Taste eines Befehls, anderer Arbeitsbereich); in diesen drei Fällen darf das Plug-in noch schreiben. `cancelled` (Rückgängig, Tab-Wechsel, Fehler) kommt nur lesend: ein Ergebnis darf dann nicht mehr entstehen. Ohne Werkzeug kommen Esc und Rechtsklick als `escape` und `context`.

## Tasten je Arbeitsbereich

- Ein Befehl mit `workspace` ist nur in diesem Arbeitsbereich aktiv; zwei Arbeitsbereiche dürfen dieselbe Taste für verschiedene Befehle vorschlagen (in `beispiel-flaeche` haben `rechteck-a` und `rechteck-b` beide `R`). Die Konfliktprüfung zählt nur Befehle, die gleichzeitig aktiv sein können.
- Tasten, die einer Aktion oder einem Befehl gehören, lösen diese auch während eines Werkzeugs aus; ein anderer Befehl beendet das Werkzeug mit `switched` (wie in Fusion). Ausgenommen sind die Aktionen der Fläche selbst („Einpassen“ mit F6 und „Auf Raster fangen“), sie lassen das Werkzeug laufen.
- Was keiner Aktion und keinem Befehl gehört, kommt als `key(name, umschalttasten)` ans Plug-in, mit den Namen von egui (`"Q"`, `"F6"`, `"Delete"`, `"ArrowUp"`).
- Entf und Eingabe darf ein Befehl mit `workspace` vorschlagen und belegt bekommen (in einem Arbeitsbereich ist nie eine Skizze offen); `beispiel-flaeche` schlägt für „Löschen“ `Entf` vor. Befehle ohne Arbeitsbereich bekommen sie nicht. Tab ohne Strg/Alt und die Pfeile links/rechts ohne Strg, Alt und Umschalt bleiben für alle Plug-in-Befehle fest vergeben.
- `run-command(id)` (0.2 und 0.3) nennt den Arbeitsbereich nicht; ab 0.4 gibt `run-command-in(id, ctx)` ihn mit (siehe [Befehlsplätze](#befehlsplätze)). Gibt es einen Befehl in mehreren Arbeitsbereichen, meldet das Plug-in ihn je Bereich mit eigener Kennung an (Muster aus `beispiel-flaeche`: `rechteck-a` und `rechteck-b`, beide mit `R`) und liest den Bereich aus der Kennung. Die Kennung je Bereich bleibt auch bei 0.4 möglich (so macht es `beispiel-flaeche`).

## Vorschau im Dialog

Das Dialogfeld `preview((höhe, bytes))` zeigt Zeichenbefehle im selben Byteformat wie die Fläche, eingepasst in die Breite des Dialogs und die Höhe in Punkten (1 bis 600, höchstens 100 000 Elemente; die Bytes zählen zu den 16 MiB des Dialogs). Ohne Wählen, Fang und Ziehen; Bilder aus dem Paket gehen. Eine neue Vorschau (etwa nach `changed` in `handle-dialog`) kommt mit einem erneuten `open-dialog` mit derselben Kennung, das den offenen Dialog ersetzt.

## Befehlsplätze

Ab 0.4 hat jeder Befehl in `registration.commands` das Feld `places`: eine Liste fester Plätze, an denen er steht. Fehlt die Angabe (leere Liste), steht er wie bisher unter „Datei → Zusatzmodule“.

| Platz | Wo |
| --- | --- |
| `menu.create`, `menu.insert`, `menu.inspect` | am Ende der Menüs „Erstellen“, „Einfügen“, „Prüfen“, hinter einer Trennlinie; hat das Plug-in mehrere Befehle dort, in einem Untermenü mit seinem Namen |
| `menu.addins` | „Datei → Zusatzmodule“ (Vorgabe) |
| `toolbar.create`, `toolbar.modify`, `toolbar.inspect` | die Gruppen der Modell-Werkzeugleiste; es gibt keine Gruppe „Prüfen“, darum fällt `toolbar.inspect` auf das Menü „Prüfen“ zurück (ohne Doppeleintrag, wenn der Befehl schon `menu.inspect` hat) |
| `tree.body` | im Rechtsklick auf einen Körper im Baum; braucht das Recht `model-read` |
| `hidden` | nirgends: weder in einem Menü noch in der Tastenbelegung. Der Befehl ist nur über Kontextmenü, Knopf der Statuszeile und `run-command-in` erreichbar (wie in Fusion ein Befehl ohne Control). `hidden` muss allein stehen: zusammen mit einem anderen Platz weist das Programm die Anmeldung ab |

Ein unbekannter Platz steht stattdessen unter `menu.addins` (ein Hinweis im Protokoll); höchstens 8 Plätze je Befehl. Menüs und Leiste bleiben unverändert, solange kein Plug-in dort einen Befehl hat. **Ein Befehl mit `workspace` steht an seinen Plätzen (Menüs, Leiste, `tree.body`) nur, solange sein Arbeitsbereich gezeigt wird**, wie in Fusion Menüs und Leisten zum aktiven Arbeitsbereich gehören; in „Konstruktion“ fehlt er dort. Befehle ohne `workspace` stehen überall. „Datei → Zusatzmodule“ und die Tastenbelegung bleiben davon unberührt. Alle Aufrufer außer dem Rechtsklick geben `ctx.workspace` (den bei der Anmeldung genannten Arbeitsbereich des Befehls) mit, der Knopf der Statuszeile ebenso; `ctx.target` ist dort `None`. Auch ein Befehl an `tree.body`, der aus einem Menü oder von einem Statusknopf kommt, hat kein Ziel: der Körper kommt nur aus dem Rechtsklick im Baum. Bei offener Skizze oder gesperrtem Dokument sind die Einträge gesperrt.

**`run-command-in(id, ctx)`** ersetzt bei 0.4 `run-command(id)` (der Export bleibt im Vertrag, wird aber nie gerufen; ein 0.2- oder 0.3-Plug-in bekommt weiter `run-command`). `ctx.workspace` ist der Arbeitsbereich, den der Befehl bei der Anmeldung (`command.workspace`) trägt; das Programm wechselt den Arbeitsbereich dabei nicht. Aus dem Kontextmenü der Fläche kommt zusätzlich `ctx.target` (das Element unter dem Zeiger); bei `tree.body` ist `ctx.target` die **Körperkennung**, und das ist die `FeatureId` der Spitze des Körpers (es gibt keine eigene Plug-in-Kennung für Körper; sie wechselt, wenn der Körper ein neues Feature bekommt). Menü, Leiste, Tastenkürzel, Zusatzmodule, Kontextmenü und der Knopf der Statuszeile rufen alle `run-command-in`; ein Befehl ist ein Rückgängig-Schritt.

## Kontextmenü und Tooltips

**Kontextmenü.** Ein Rechtsklick auf der Fläche eines Arbeitsbereichs ohne laufendes Werkzeug ruft `context-menu(workspace, at, ids)`: `at` ist der Ort in Weltkoordinaten (mm), `ids` sind die Elemente unter dem Zeiger (das erste ist das Ziel). Die Antwort ist eine flache Liste von `menu-item { level, kind }`; `kind` ist `command(id)`, `separator` oder `submenu(titel-schlüssel)`, Kinder eines Untermenüs folgen mit `level + 1`. Eine leere Antwort zeigt kein Menü. Mit laufendem Werkzeug beendet der Rechtsklick nur das Werkzeug (`tool-ended(context)`), und ein Plug-in vor 0.4 bekommt gar kein Menü. Gewählt wird `run-command-in(befehl, { workspace, target })`.

Grenzen: höchstens 64 Einträge und Tiefe 3 (mehr wird abgeschnitten), 200 ms Rechenzeit (die Oberfläche wartet); ein Fehler oder eine gerissene Frist zählt als Ausfall (drei Ausfälle: das Plug-in bleibt bis zum Neustart aus), dann gibt es kein Menü.

**Tooltips.** Ruht der Zeiger 500 ms auf einem Element (ohne Werkzeug und ohne offenes Kontextmenü; das Element muss in diesem Bild unter dem Zeiger liegen, ein Fenster oder Menü darüber, ein Klick, ein anderer Treffer und eine Änderung genau dieses Elements blenden aus und lassen von vorn warten; Änderungen anderer Elemente stören nicht), ruft das Programm `tooltip(workspace, id) -> option<string>` und zeigt die Antwort (höchstens 1 KiB, länger wird gekürzt). Die Antwort bleibt im Zwischenspeicher, bis sich das Element ändert (`upsert`, `remove`), der Arbeitsbereich wechselt oder die Umgebung (siehe [Umgebung](#umgebung)). Ein Baumknoten bringt seinen Tooltip selbst mit (`tree-node.tooltip`, ohne Aufruf).

## Statuszeile und Fortschritt

`ui.status(status)` zeigt eine Meldung in der Statuszeile: `level` (`info`, `warning`, `error`, `success`), `text-key` mit `args` (aus den `.ftl`-Dateien des Plug-ins), `expires` in Sekunden (0: bis zur nächsten Meldung) und optional ein Knopf `{ label-key, command }`, der den Befehl des Plug-ins ausführt (wie die anderen Aufrufer über `run-command-in`; bei gesperrtem Dokument ist er gedämpft). Die jüngste Meldung gewinnt; Hinweise des Programms zu Wahlmodus, Skizze und Fehlern haben Vorrang und werden nie von einer Plug-in-Meldung gelöscht. Ein reiner Hinweis wie „Rückgängig: …“ oder „Wiederholen: …“ weicht dagegen einer jüngeren Plug-in-Meldung. Solange der Zeiger auf der Statuszeile liegt und sie die Meldung zeigt, läuft die Meldung nicht ab (danach frühestens nach einer Sekunde), damit ihr Knopf nicht unter dem Zeiger verschwindet. Alle Meldungen, auch die von `ui.message`, stehen im Verlauf (die letzten 50 aller Plug-ins), den die Statuszeile öffnet.

`ui.progress(key, label-key, fraction)` zeigt einen Balken (`fraction` von 0 bis 1, `none`: unbestimmt), `ui.progress-done(key)` nimmt ihn weg; höchstens 16 Balken je Plug-in. Ein Plug-in, das ausfällt, verliert seine Balken und Knöpfe. Abbrechen laufender Arbeit gibt es nicht.

## Einstellungen

Ein Plug-in meldet in `registration.settings` einen Dialog (`dialog`, dieselben Bausteine wie bei [Dialogbausteine](#dialogbausteine)); dann steht im Fenster „Zusatzmodule“ der Knopf **Einstellungen …**. Mit „OK“ speichert das Programm die Werte in `config.json` (`plugins.<id>.settings`, Kennung → Text) und ruft `on-settings(changed)` mit den Kennungen, die sich geändert haben (nur wenn sich etwas geändert hat; „geändert“ heißt anders als der gespeicherte Wert, ohne gespeicherten Wert anders als die Vorgabe des Dialogs). Gelesen wird mit `settings.get(key)` und in `host-info.settings` (beim Start). Zahlen stehen immer in mm bzw. Grad, auch wenn der Dialog in Zoll zeigt; ein Wechsel der Einheit ändert keine Werte und löst kein `on-settings` aus. Werte zu Kennungen, die der Dialog nicht mehr kennt, bleiben gespeichert.

Grenzen: 200 Felder, 4 KiB je Wert, 64 KiB alle Einstellungen eines Plug-ins; Feldkennungen höchstens 256 Bytes. Der Einstellungsdialog hat ein eigenes, kleines Budget von rund 1,2 MiB (nicht die 16 MiB eines normalen Dialogs): Ist er größer, **fällt das Plug-in beim Start (`init`) mit „zu groß“ aus**, statt dass nur der Dialog fehlt. Wird eine Eingabe abgelehnt (zu groß), schließt der Dialog, und die Eingabe geht verloren.

## Zwischenablage

`clipboard.write-text(text)` schreibt Text in die Zwischenablage des Systems (höchstens 1 MiB). Es gibt keinen Lesezugriff. **Schreiben geht nur in einem Aufruf, den der Nutzer ausgelöst hat:** Befehl (Menü, Leiste, Taste, Knopf der Statuszeile, Kontextmenü), Dialogereignis, `on-paste`, `on-copy` und `on-cut` sowie diese Ereignisse der Zeichenfläche: `pointer-down`, `pointer-up`, `key`, `escape`, `context` und `drag-finished`. In `init`, `tooltip`, `context-menu`, `on-settings`, `on-environment`, `on-document`, `workspace-activated`, `workspace-deactivated` und in den Flächen-Ereignissen `pointer-move`, `view-changed`, `selection-changed` und `tool-ended` (dort darf das Plug-in ins Dokument schreiben, aber nicht in die Zwischenablage) und in jedem anderen Aufruf ohne Nutzerhandlung gibt es den Fehler „nicht erlaubt“.

Gelesen wird nur über Ereignisse: Strg+V ruft `on-paste(target, text)`, Strg+C `on-copy(target)`, Strg+X `on-cut(target)`, und zwar nur bei dem Plug-in, dessen Fläche oder Dialog gerade den Tastaturfokus hat (`target` ist `canvas(arbeitsbereich)` oder `dialog(id)`; eine abgedockte Fläche zählt, sobald ihr Fenster den Fokus hat). Die gezeigte Fläche eines 0.4-Plug-ins bekommt die Tasten auch ohne eigenen Fokus (etwa nach Esc), solange niemand tippt, kein Plug-in-Dialog den Fokus hat und kein anderes Bedienelement ihn hat. Sonst tut es nichts. Die Tasten sind die üblichen und in den Einstellungen belegbar. Dazu stehen in „Bearbeiten“ **Kopieren**, **Ausschneiden** und **Einfügen**; sie gelten in der gezeigten Fläche eines 0.4-Plug-ins ohne Tastaturfokus und führen dieselben Ereignisse aus (Einfügen holt dafür den Text der Systemzwischenablage; Ausschneiden und Einfügen sind bei gesperrtem Dokument gedämpft). Die Ereignisse dürfen wie ein Befehl das Dokument ändern (ein Rückgängig-Schritt).

## Umgebung

`host-info` enthält ab 0.4 zusätzlich `theme` (`light`/`dark`), `unit` (`mm`/`inch`, der Typ heißt `length-unit`, weil `unit` schon die Einheit der Dialogzahlen ist), `decimal` (das Dezimalzeichen) und `settings`. Ändert sich eines davon oder die Sprache, ruft das Programm `on-environment(e)` (höchstens einmal je Bild, mehrere Änderungen werden eine; eine Instanz, die zu dem Zeitpunkt noch lädt, bekommt es nach, sobald sie läuft) und leert seine Zwischenspeicher für Tooltips. Das Plug-in holt dann seine Beschriftungen und Anzeigen neu; Dialogzahlen rechnet das Programm selbst um.

## Symbole (dunkel, @2x)

Symbole liegen im Ordner `icons/` des Pakets; ein Schlüssel (`icon: Some("flaeche")`) nennt sie ohne `.png`. Es gibt vier Varianten: `<name>.png`, `<name>-dark.png`, `<name>@2x.png` und `<name>-dark@2x.png`. Das Programm wählt nach Design und Auflösung (die `@2x`-Dateien ab 1,5 Pixel je Punkt) die beste vorhandene; fehlt eine Variante, gilt die nächstbeste, und mit nur `<name>.png` ändert sich nichts gegenüber 0.3. Grenzen: PNG, 256 KiB je Datei, 256 × 256 Pixel (`@2x` bis 512 × 512), kein SVG; der Schlüssel darf kein `/`, `\`, `:` oder `.` (außer dem `.png` am Ende) enthalten, nicht selbst auf `-dark` oder `@2x` enden (das wären Varianten eines anderen Symbols) und ist höchstens 256 Bytes lang. Gegenüber 0.2 und 0.3 ist die Ablehnung solcher Schlüssel (mit Punkt, Pfadteilen oder Variantenendung) eine Verhaltensänderung: sie wurden dort früher ungeprüft durchgereicht. Die Symbole gelten in Menüs, Leiste, Umschalter, Baum und Kontextmenü; das Programm sucht die Dateien einmal je Plug-in und Version, nicht in jedem Bild.

## Zeitgrenzen und Speichergrenzen

| Grenze | Wert |
| --- | --- |
| Rechenzeit von Aufrufen, die die Oberfläche bedienen (`handle-dialog`, `on-result`, `on-document`, `tree`, `on-tree`, `on-model`, `on-canvas`, `workspace-tree`, `on-workspace-tree`, 0.4: `context-menu`, `tooltip`, `on-settings`, `on-environment`) | 200 ms |
| Ereignisse der Zeichenfläche (`on-canvas`), Mittel der letzten 64 | Ziel unter 1 ms; über 8 ms steht einmal ein Hinweis im Protokoll („die Bedienung kann ruckeln“) |
| Rechenzeit von Befehlen (`run-command`, `run-command-in`, `on-paste`, `on-copy`, `on-cut`), `init` und `section-upgrade` | 5 s |
| Wanduhr je Aufruf samt Zeit in Programmdiensten (`document`, `files`, `folder`, `model`) | 2 s (Oberfläche) bzw. 30 s (Befehl, `init`, `section-upgrade`) |
| Arbeitsspeicher je Plug-in (alle Speicher und Tabellen zusammen) | `memory-mb`, Standard 512 MB, höchstens 4096 MB; ein gemeinsames Konto für die Hauptinstanz und alle Job-Instanzen |
| Instanzen, Speicher, Tabellen je Plug-in | höchstens 32, 8, 8 |
| Ausgabe (stdout/stderr), die zwischen zwei Aufrufen gemerkt wird | 64 KiB |
| Warteschlange je Plug-in | 1024 Einträge, Ereignisse (Meldungen, Dialoge, Anfragen) zusammen höchstens 8 MiB; darüber wird verworfen (mit einem Hinweis im Protokoll) |
| Meldung oder Protokolleintrag | 4 KiB, länger wird mit „…“ gekürzt |
| Dialog (`open-dialog`) | 200 Felder, 1 KiB je Zeichenkette, 200 Einträge je Liste, Tabelle 10 000 Zeilen × 32 Spalten, zusammen 16 MiB |
| Befehle aus `init` | höchstens 100, jede Zeichenkette höchstens 256 Bytes; sonst startet das Plug-in nicht |
| Abschnitt im Dokument | 64 MiB je Plug-in, 512 MiB alle zusammen |
| `files.read/write`, `folder.read/write` | 64 MiB je Aufruf |
| `folder.list` | 10 000 Einträge |
| Datei-Griffe | 1024 je Instanz |
| Baum (`tree`, `workspace-tree`) | 10 000 Knoten, Tiefe 32, 256 Bytes je Text, 32 Befehle je Knoten; zusammen 16 MiB, darüber Ausfall |
| Fehlertext eines Exports (`result<_, string>`) | 1 MiB, darüber Ausfall; angezeigt gekürzt auf 4 KiB |
| `model.profiles` | 1 000 000 Punkte bzw. geschätzt 64 MiB je Aufruf |
| Zeichenfläche: Bytes je Aufruf (`upsert`, `remove`, `set-snap-points`, `set-drag-layer`, `set-selection`) | 16 MiB, geprüft vor dem Kopieren |
| Elemente je Arbeitsbereich und Tab (alle Ebenen) | 1 000 000 |
| Ebenen je Arbeitsbereich und Tab (`set-layers`, `upsert`, `set-snap-points`) | 64 |
| Fangpunkte je Arbeitsbereich und Tab (alle Ebenen) | 1 000 000 |
| Punkte je Arbeitsbereich und Tab (Elemente und Fangpunkte) | 4 000 000 |
| Arbeitsbereiche, Gruppen, Knöpfe | 8 je Plug-in, 16 Gruppen je Leiste, 32 Knöpfe je Gruppe; sonst startet das Plug-in nicht |
| Vorschau im Dialog | Höhe 1 bis 600 Punkte, 100 000 Elemente |
| Plätze je Befehl (`places`) | 8 |
| Kontextmenü (`context-menu`) | 64 Einträge, Tiefe 3 |
| Tooltip (`tooltip`, `tree-node.tooltip`) | 1 KiB, länger wird gekürzt; erscheint nach 500 ms Ruhe |
| Statuszeile | Verlauf 50 Meldungen (alle Plug-ins), 16 Balken je Plug-in |
| Einstellungen | 200 Felder, 4 KiB je Wert, 64 KiB zusammen; der Dialog selbst rund 1,2 MiB beim `init`, sonst Ausfall |
| Zwischenablage (`clipboard.write-text`) | 1 MiB je Aufruf, nur in einem vom Nutzer ausgelösten Aufruf |
| Symbole | PNG, 256 KiB, 256 × 256 Pixel (`@2x` 512 × 512) |
| Gleichzeitige Netzanfragen (`net.get`) | 4; weitere bekommen sofort `failed` |
| Ressourcen (WASI-Streams, Wartezeiten) | höchstens 4096 gleichzeitig |
| Zustellungen (`on-result`) je Bild | höchstens 16 und zusammen 200 ms; der Rest kommt im nächsten Bild |

Die Rechenzeit zählt nur, was das Plug-in selbst rechnet; die Wanduhr deckelt den ganzen Aufruf, auch langsame Plattenzugriffe in den Diensten. Wer eine Frist reißt, abstürzt oder den Speicher sprengt, wird angehalten; eine offene Transaktion wird zurückgerollt, das Programm zeigt „Das Plug-in ist abgestürzt“ bzw. die Ursache und bietet „Neu starten“ an. Reicht das Budget für Zustellungen in drei Bildern hintereinander nicht (etwa weil `on-result` jedes Mal neue Arbeit anfordert), zählt das ebenfalls als Ausfall („zu viel Arbeit“). Nach drei Ausfällen in einer Sitzung bleibt das Plug-in bis zum Neustart des Programms aus; eine neue Version beginnt wieder bei null.

WASI-Sockets (`wasi:sockets`) und Namensauflösung sind abgeschaltet: Netz gibt es nur über `net.get`. Zugriff auf Dateien gibt es nur über `files` und `folder`.

## Versionsregel (0.2, 0.3 und 0.4)

- **Eine Nebenversion fügt nur hinzu:** 0.3 bringt eine neue Schnittstelle (`canvas`), neue Exporte (`on-canvas`, `workspace-tree`, `on-workspace-tree`) und neue Felder (`command.workspace`, `registration.workspaces`, Dialogfeld `preview`). 0.4 bringt die Schnittstellen `settings` und `clipboard`, neue Aufrufe in `ui` (`status`, `progress`, `progress-done`), neue Exporte (`run-command-in`, `context-menu`, `tooltip`, `on-settings`, `on-environment`, `on-paste`, `on-copy`, `on-cut`) und neue Felder (`command.places`, `tree-node.tooltip`, `registration.settings`, `host-info.theme/unit/decimal/settings`); was in 0.2 oder 0.3 ging, geht in 0.4 gleich.
- **Ein Programm lädt jede ältere Nebenversion seiner Reihe:** PlanoraCAD mit Schnittstelle 0.4 lädt Plug-ins für 0.2, 0.3 und 0.4 (`planora_plugin_api::SUPPORTED_APIS`). 0.1 stammt aus der Zeit vor dieser Regel und bleibt ausgesperrt.
- **Neue Exporte und Ereignisse gehen nur an 0.4-Plug-ins:** Ein 0.2- oder 0.3-Plug-in bekommt weiter `run-command`, kein Kontextmenü, keinen Tooltip, keine Umgebung, keine Zwischenablage und keine Plätze (es steht unter „Zusatzmodule“). Der Nachweis ist das eingefrorene 0.3-Paket `beispiel-flaeche-0-3.pcplugin` in den Testdaten (`crates/planora-plugin-host/tests/data/`).
- `crates/planora-plugin-api/wit/` ist die Fassung 0.2 und `wit-0.3/` die Fassung 0.3, beide eingefroren (sie werden nicht mehr geändert); `wit-0.4/` ist die aktuelle.
- **1.0 friert ein:** Ab 1.0 fügen Nebenversionen nur noch hinzu; ein Bruch kommt erst mit 2.0.
- Ein 0.2-Plug-in muss nichts tun. Wer Arbeitsbereiche will, steigt so auf 0.3 um: WIT-Datei aus `wit-0.3/` nehmen, `api = "0.3"` setzen, die drei neuen Exporte ergänzen (notfalls leer), `workspace: None` an jeden `Command` und `workspaces: Vec::new()` an die `Registration`.
- Auf 0.4 steigt ein 0.3-Plug-in so um: WIT-Datei aus `wit-0.4/` nehmen, `api = "0.4"` setzen, `places: Vec::new()` an jeden `Command`, `settings: None` an die `Registration`, `tooltip: None` an jeden `TreeNode` und die acht neuen Exporte ergänzen (`run-command-in` ruft einfach den bisherigen Befehlscode mit `ctx.workspace`, die anderen dürfen leer sein: `context-menu` liefert eine leere Liste, `tooltip` `None`). Das Beispiel ist `plugins/beispiel-flaeche` (0.4); `beispiel-hallo` bleibt bei 0.2.

## 0.1-Plug-ins neu bauen

PlanoraCAD lädt Plug-ins für 0.2, 0.3 und 0.4, aber nicht für 0.1. Ein installiertes 0.1-Plug-in bleibt in der Liste, startet aber nicht („braucht PlanoraCAD-Schnittstelle 0.1“); einen Übergang gibt es nicht. Was in 0.1 ging, geht in 0.2 gleich; neu bauen reicht meist in fünf Schritten (danach auf Wunsch weiter auf 0.3, siehe [Versionsregel](#versionsregel-02-03-und-04)):

1. `wit/plugin.wit` durch die Fassung 0.2 ersetzen (`package planora:plugin@0.2.0;`).
2. In `plugin.toml` `api = "0.2"` setzen und die Version erhöhen.
3. Die fünf neuen Exporte ergänzen, notfalls leer: `on_document`, `section_upgrade`, `tree`, `on_tree`, `on_model` (siehe Schritt 5 oben).
4. Geänderte Typen anpassen:
   - `FieldKind::Number(f64)` heißt jetzt `FieldKind::Number(NumberField { value, unit: Unit::None, formula: String::new() })`.
   - `FieldValue::Number(f64)` heißt jetzt `FieldValue::Number((wert, formel))`.
   - `RequestResult` hat zusätzlich `File(griff)` und `Cancelled`; ein `match` ohne Platzhalter braucht die beiden Fälle.
   - Wegen `ui.choose-file` meldet clippy `too_many_arguments` im erzeugten Code: `#![allow(clippy::too_many_arguments)]` an den Anfang der `lib.rs`.
5. Neu bauen, packen und als neue Version veröffentlichen (Tag = Version, siehe unten).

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
- `symbol` ist optional und nennt eine weitere Datei im selben Release: **nur PNG** (Endung `.png`), höchstens 256 × 256 Pixel und 256 KiB. Fehlt es oder ist es ungültig, nimmt das Programm das Standardsymbol. Andere Formate wie SVG nimmt das Programm nicht an und lädt sie nicht (es hat keinen Rasterer dafür).
- Unbekannte Felder werden ignoriert. Eine unbekannt höhere `format`-Nummer zeigt „Katalog braucht eine neuere PlanoraCAD-Version“ und sonst nichts.
- Version, verlangte Rechte und Autor stammen immer aus dem Plug-in-Repo, nicht aus der Liste. Die Installation läuft wie über den Repo-Link; als Herkunft wird zusätzlich „aus dem Katalog“ vermerkt.

## Andere Sprachen (ungetestet)

Jede Sprache, die WASM-Komponenten für `wasm32-wasip2` erzeugen kann, ist grundsätzlich möglich. Die folgenden Wegweiser sind **nicht getestet**; sie sind nur der erste Anlaufpunkt.

- **C und C++:** Bindungen mit `wit-bindgen c` aus der WIT-Datei erzeugen, mit einer WASI-SDK-Version bauen, die Komponenten unterstützt.
- **Go:** mit TinyGo (`-target=wasip2`) bauen; die Bindungen erzeugt `wit-bindgen-go`.
- **Python:** mit `componentize-py` aus der WIT-Datei eine Komponente erzeugen.

Wichtig bleibt: Die Komponente muss die Welt `plugin` aus `plugin.wit` umsetzen und darf nur die dort genannten Schnittstellen importieren.

## Leistung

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
