//! Prüf-Plug-in für die Laufzeit: je ein Befehl für einen Grenzfall (Endlosschleife, Speicherhunger,
//! Absturz, Fehlermeldung, Netz, Rechte, langsamer Dialog, leere Umgebung, Dauerlast in `on-result`,
//! Socket), dazu Transaktionen, Modell lesen, Datei-Dialog, ein riesiger Baum und ein
//! Dialog mit allen Bausteinen (`bausteine`), dessen Ereignisse als Meldung zurückkommen. Spricht
//! Vertrag 1.0.
//!
//! Ab Plug-ins Etappe 3 dazu Riesenwerte für die Grenzen vor dem Kopieren (`riesenliste`,
//! `riesentext`, `riesen-bytes`, `riesenfilter`, `zwei-gb-text`, `riesenbaum-an`, `riesenfehler`
//! und die Sprache `x-riesen` in `init`). Sie kosten das Plug-in kaum Speicher: viele Einträge
//! teilen sich einen Text, der nie freigegeben wird.
//!
//! Die Zeichenfläche des Arbeitsbereichs `pruef` (Befehle `fl-…`): Zeichnen, kaputte Bytes,
//! fremder Arbeitsbereich, ein Kopf mit 10 Mio. Elementen, endlose und langsame Ereignisse, ein
//! Werkzeug mit Vorschau und einem Schritt beim zweiten Klick und ein Absturz mitten in einer
//! Transaktion. Ohne Werkzeug zeichnet `pointer-down` ein Echo am Zeiger; `workspace-tree` zeigt
//! einen Knoten je gezeichnetem Element.
//!
//! Statuszeile: `status-knopf` (Erfolg mit Knopf auf `status-ziel`), `status-viele`
//! (60 Meldungen in einem Aufruf), `fortschritt`/`fortschritt-fertig` (ein Balken) und
//! `fortschritt-grenzen` (NaN, zu großer Anteil, zu lange Schlüssel), `status-riesig` (ein
//! Argument über der Grenze).
//!
//! Einstellungen: ein Einstellungsdialog `einstellungen` (Zahl `gitter`, Länge,
//! Vorgabe 5; Text `name`), `on-settings` meldet die geänderten Kennungen als
//! „einstellungen [..]“, der Befehl `einstellung-lesen` meldet `settings.get("gitter")`.

//! Zwischenablage: `ablage-schreiben` schreibt „hallo“, `ablage-riesig` 2 MiB (wird
//! abgewiesen); `on-paste` meldet „eingefuegt <art> <id> <text>“, `on-copy` schreibt „kopiert“,
//! `on-cut` meldet „ausgeschnitten“. `init`, `tooltip`, `context-menu`, `on-settings` und
//! `on-environment` versuchen zu schreiben und melden „ablage-verboten“, wenn das scheitert.
//!
//! Dateien in Stücken: `stueck-ziel` wählt eine Datei zum Speichern, ohne zu
//! schreiben; `stueck-lesen` liest den zuletzt gewählten Griff in 1-MiB-Stücken und meldet
//! „gelesen <Bytes> <FNV-1a-64>“; `stueck-rand` liest über das Ende hinaus; `stueck-schreiben-<n>`
//! schreibt n MiB in Stücken und dann `finish`; `stueck-halb` hängt zweimal an, ohne `finish`;
//! `stueck-fertig` ruft nur `finish`; `ordner-stuecke` probiert alle fünf Aufrufe im Ordner;
//! `ordner-teil-1` hängt „teil1 “ an `teil.txt` an, `ordner-teil-2` „teil2“ und schließt ab.
//!
//! Eigener Datenordner: `daten-schreiben` schreibt `sub/a.txt` (Daten) und `c.bin`
//! (Zwischenspeicher), `daten-lesen` meldet „daten-lesen <Text> | <Namen> | cache <Größe>“,
//! `daten-voll` schreibt 256-KiB-Dateien bis zum Fehler und meldet „daten-voll <Anzahl> <Fehler> |
//! append <…> | usage <Bytes>“, `daten-halb` hängt zweimal an `halb.txt` an, ohne `finish`;
//! `daten-ausbruch-1` … `-6` versuchen `write`, `append` und `read` mit Pfaden nach draußen
//! (`..`, absolut, Laufwerk, `\\?\`, Gerätename, Verweis `verweis/`).
//!
//! Umgebung: `init` meldet „start <design> <einheit> <dezimalzeichen> <sprache>“,
//! `on-environment` „umgebung <design> <einheit> <dezimalzeichen> <sprache>“ (`light`/`dark`,
//! `mm`/`inch`).
//!
//! Hintergrund-Aufgaben: Befehl `job`; das Ziel des Aufrufs (`target`) wählt den Fall
//! (Befehle haben keine Argumente, und mehr als 100 Befehle nimmt der Host nicht an): 1 `echo`
//! „abc“, 2 `zaehlen` 100, 3 `endlos`, 4 `panik`, 5 `speicher` 100 MiB, 6 `ui-verboten`, 7 `datei`
//! (der zuletzt gewählte Griff), 8 `echo` mit `watch section`, 9 `riesig` (64 MiB + 1 Byte);
//! schreibende Fälle: 10 `echo` „3“ ohne `watch`, 11 `echo` „5“ mit `watch section`, 12 `echo` „7“
//! mit `watch document` – ihr `on-job` schreibt bei `done` das Ergebnis als Abschnitt in einem
//! Schritt „Fertig: <n>“ (`begin("job-fertig", n)`; scheitert das, „job <id> schreiben <fehler>“).
//! 13 `anhaengen` (hängt „halb“ an `cache/job.bin` an und wartet ohne `finish` auf den Abbruch),
//! 14 `anhaengen-endlos` (dasselbe, fragt `cancelled` aber nie ab), 15 `echo` mit 64 MiB Eingabe.
//! Gestartet meldet „job-gestartet <id>“, ein Fehler beim Start kommt als Fehler des Befehls.
//! 16 `koerper` versucht `bodies.insert` und `bodies.own` und meldet „insert <fehler> | own <fehler>“.
//!
//! Körper (seit Vertrag 0.6, Recht `model-write`): Befehl `koerper`, das Ziel wählt den Fall (mehr als
//! 100 Befehle nimmt der Host nicht an): 1 `koerper-recht` (`rights.request(model-write)`,
//! `on-result` meldet „ergebnis: …“), 2 `koerper-ohne-schritt` (`insert` ohne `begin`), 3
//! `koerper-gross` (`insert` mit `params` 1 MiB + 1 im Schritt), 4 `koerper-einfuegen` (in einem
//! Schritt Extrusion mit Löchern, STEP und Netz einfügen, die erste durch eine Drehung ersetzen,
//! die zweite entfernen, `own`; meldet „koerper <a> <b> <c> eigene <n>“). `on-edit-body` meldet
//! „bearbeiten <body> <Länge von params>“.
//! Körper im Programm (Etappe 6, Task 6; Name, Farbe, Ordner und Bemerkung gesetzt), ebenfalls
//! im Befehl `koerper` (die 100 Befehle sind voll): Fall = Ziel % 100, Körper-Kennung = Ziel /
//! 100. 5 `koerper-einfuegen` (Quader 10 × 10 × 5 mit Löchern in einem Schritt, meldet
//! „koerper <id>“), 6 `koerper-zwei` (zwei Quader in einem Schritt, meldet „koerper <a> <b>“),
//! 7 `koerper-ersetzen` und 8 `koerper-entfernen` (`ersetzen` mit leerem `label-key`, Quader
//! „Deckel“ 8 mm dick), 9 `koerper-rollback` (`insert`, dann `rollback`), 10
//! `koerper-ungueltig` (Dicke 0), 11 `koerper-drehen-loch` (Drehung mit Löchern), 12 `koerper-step-zweimal` (zwei Körper aus
//! denselben STEP-Bytes, `quader.step`, meldet „koerper <a> <b>“), 13 `koerper-lang`
//! (`begin-long` und `insert`, ohne `commit`, meldet „koerper <id>“; beenden mit `lang-ende`),
//! 14 `koerper-eigene` (meldet „eigene <Kennungen>“); Körper lesen (Recht `model-read`):
//! 15 `koerper-liste` (meldet „liste <id> <name> <besitzer|-> <volumen|->; …“), 16 `koerper-abstand`
//! und 17 `koerper-ueberschneidung` (aus den ersten zwei Körpern der Liste, melden „abstand <mm>“
//! bzw. „ueberschneidung <mm³>“ oder „… fehler <text>“), 18 `koerper-hervor` (hebt alle Körper
//! hervor, meldet „hervor <Anzahl>“), 19 `koerper-hervor-aus` (leere Liste), 20 `koerper-hervor-fest` (hebt die Kennung aus
//! dem Ziel hervor, meldet „hervor-fest ok“ oder den Fehler von `bodies`), 24
//! `koerper-ersetzen-ordner` (wie `koerper-ersetzen`, aber grün, Ordner „Neu“ und Bemerkung
//! „neu“: Task 12 prüft, dass eine Nutzerfarbe das `replace` übersteht, ein unveränderter
//! Ordner aber den neuen Wert bekommt).
//! Verbund-Körper (Vertrag 1.1, `bodies.insert-compound`/`replace-compound`, ebenfalls im Befehl
//! `koerper`): 25 `verbund` (Block 40 × 40 × 20 mit Tasche 30 × 30 × 15 von oben, `params`
//! „verbund“, meldet „verbund-eingefuegt <id>“), 26 `verbund-doppelt` (zweiter Schritt mit dem
//! Schlüssel des ersten), 27 `verbund-verjuengung` (Quader 10 × 10 × 10 mit −45°: kollabiert),
//! 28 `verbund-keine-kante` (Verrunden zwischen Deckel und Boden des Blocks), 29
//! `verbund-zu-viele` (10 001 Schritte), 30 `verbund-volumen` (meldet „verbund-volumen
//! <Volumen>; …“ der eigenen Körper aus `bodies.own`). `on-edit-body` mit `params` „verbund“
//! ersetzt den Körper per `replace-compound` durch einen Block 50 × 50 × 20 mit Tasche
//! 40 × 40 × 15 (meldet „verbund-ersetzt <id>“).
//! `on-job` meldet „job <id> <ergebnis>“ (`done <text>`, `failed <grund>`, `cancelled`,
//! `crashed <grund>`, `stale`).
//!
//! Beweis vor dem Einfrieren (Etappe 7, Task 18): Befehl `vertrag`, das Ziel wählt den Fall (die
//! 100 Befehle sind voll; dafür fiel `vorschau-gleich`, das dasselbe tat wie `bausteine`): 1
//! `log.write` („vertrag log.write“, Warnung), 2 Dialog `vertrag` öffnen, 3 ihn mit
//! `ui.close-dialog` schließen, 4 Datenordner (`append`, `finish`, `read-at`, `abort`, `remove`;
//! meldet „vertrag-daten <Bytes 2..5> | abort <Fehler> | liste [<Namen>]“), 5 `job.cancel` (Job
//! `abbruch-melden`, sofort abgebrochen; meldet „vertrag-abbruch <id>“, der Job schreibt
//! `cache/vertrag/abgebrochen.txt`, wenn `job-ctx.cancelled` wahr wird), 6 bis 9 Fläche `pruef`
//! (`remove` der Linie 41 von 41 und 42 auf Ebene `vertrag`, `want-hover` an, `set-snap-points`
//! (1, 2) und (3, 4), `set-cursor-hint` „vertrag-hinweis“), 10 `files.abort` am gewählten Griff
//! (meldet „vertrag-griff <Fehler von finish>“), 11 `on-shutdown` schreibt danach
//! `vertrag/beendet.txt` in den Datenordner, 12 `folder.abort` an `vertrag.txt` im Ordner
//! (meldet „vertrag-ordner <Fehler von finish>“), 13 `rights.granted(fs-folder)` (meldet
//! „vertrag-recht <true|false>“), 14 bis 16 Fläche `pruef` (`set-layers` mit der Ebene
//! `vertrag`, `set-selection` der Linie 42, `fit-view`), 17 `document.remove` in einem Schritt,
//! 18 `set-grid` 2,5 mm auf `pruef`.
//! Grenzfälle der Laufzeit (Restpunkte Task 1a), ebenfalls im Befehl `vertrag`: 19 Argumente
//! (meldet „argumente <Zahl> [<a|b|…>]“), 20 eine kurze Wartezeit von 50 ms („gewartet <true|false>“),
//! 21 fünf Wartezeiten von 20 ms hintereinander („mehrfach gewartet <true|false>“), 22
//! `monotonic-clock.subscribe-instant` 50 ms nach jetzt („instant gewartet <true|false>“), 23 hält
//! 5000 Wartegriffe fest, mehr als die Ressourcentabelle des Hosts fasst (4096; ein Trap), 24 meldet
//! die Zahl der `on-result`-Aufrufe dieser Instanz („ergebnisse <Zahl>“), 25 schreibt 16 MiB in
//! einem `output-stream.write` auf stdout („stdout-gross ok“), 26 und 27 `blocking-write-and-flush`
//! mit 100 bzw. 8192 Bytes („blocking ok“; 27 ist ein Trap des Hosts). 22, 23 und 25 bis 27 gibt es nur in
//! WebAssembly (im Test-Host ein Fehler).
//! Die Fälle heißen im Quelltext `VERTRAG_*`, in den Tests ebenso.

// `ui::choose_file` hat mehr als sieben Parameter.
#![allow(clippy::too_many_arguments)]

use planora_plugin::draw::{
    Color, ColorRole, Element, Geometry, Style, Units, Writer, read_elements, write_ids,
    write_points,
};
// Die Grenzfälle mit Riesenwerten (`riesentext`, `riesen-bytes`, `riesenliste`, `riesenfilter`,
// `zwei-gb-text`) rufen die Bindung von `wit-bindgen` unmittelbar: Zeiger und Länge gehen
// unverändert an den Host.
// `raw` ist die rohe Bindung des Vertrags (`wit-bindgen`): Sie lässt sich auf jedem Ziel übersetzen,
// ihre Importe aber nur im Programm (`wasm32`) aufrufen. Im nativen Bau (`cargo test`, `cargo
// clippy`) gibt es also nur die Typen, nicht die Wirkung; die Grenzfälle laufen im Programm
// (`crates/planora-plugin-host/tests`).
use planora_plugin::raw::planora::plugin as roh;
use planora_plugin::types::*;
use planora_plugin::{
    Plugin, bodies, canvas, clipboard, data, document, files, folder, i18n, job, job_ctx, log,
    model, net, rights, settings, ui,
};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Das Plug-in; sein Zustand steht in `static`s. Öffentlich wie die Beispiele, sonst gälte es auf
/// dem Host-Ziel (ohne `export!` der Bindung) samt allen Fällen als ungenutzt.
#[derive(Default)]
pub struct Faelle;

/// Versucht in die Zwischenablage zu schreiben und meldet `ablage-verboten`, wenn das scheitert
/// (in `init`, `tooltip`, `context-menu`, `on-settings` und `on-environment` darf es das nicht).
fn ablage_versuch() {
    if clipboard::write_text("verboten").is_err() {
        ui::message(Level::Info, "ablage-verboten");
    }
}

/// „<wort> <design> <einheit> <dezimalzeichen> <sprache>“ (Design und Einheit klein), für `init`
/// („start“) und `on-environment` („umgebung“).
fn umgebung_text(
    wort: &str,
    theme: Theme,
    unit: LengthUnit,
    decimal: &str,
    language: &str,
) -> String {
    let theme = match theme {
        Theme::Light => "light",
        Theme::Dark => "dark",
    };
    let unit = match unit {
        LengthUnit::Mm => "mm",
        LengthUnit::Inch => "inch",
    };
    format!("{wort} {theme} {unit} {decimal} {language}")
}

/// Art („canvas“ oder „dialog“) und Kennung eines Ziels der Zwischenablage.
fn ziel(t: &ClipTarget) -> (&'static str, &str) {
    match t {
        ClipTarget::Canvas(id) => ("canvas", id),
        ClipTarget::Dialog(id) => ("dialog", id),
    }
}

/// Löst einen Trap aus (`unreachable`); eine eigene Funktion, damit der Stacktrace sie nennt.
#[inline(never)]
fn absturz_trap() -> ! {
    #[cfg(target_arch = "wasm32")]
    {
        core::arch::wasm32::unreachable()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        unreachable!("absturz-trap")
    }
}

/// Die angemeldeten Befehle (zusammen mit den 13 des Arbeitsbereichs `pruef` genau `max-commands`
/// = 100). Nicht angemeldet, aber über `run-command-in` der Instanz erreichbar (Tests rufen sie
/// ohne Host): `schlafen`, `riesenfehler` und `zwei-gb-text`; ihr Platz gehört den
/// `absturz-…`-Befehlen (Etappe 7).
const BEFEHLE: [&str; 87] = [
    "endlos",
    "speicher",
    "panik",
    "fehler",
    "netz",
    "recht",
    "langsam-dialog",
    "umgebung",
    "dauerlast",
    "socket",
    "transaktion",
    "leer-commit",
    "offen",
    "offen-panik",
    "ohne-begin",
    "riesenbaum",
    "modell",
    "modell-recht",
    "koerper",
    "datei",
    "fremder-griff",
    "baum-schreibt",
    "dienst-last",
    "baum-plus",
    "baum-gross",
    "baum-tooltip",
    "bausteine",
    "vorschau-zwei",
    "vertrag",
    "speichern",
    "griff-eins",
    "ordner-recht",
    "ordner-lesen",
    "ordner-schreiben",
    "ordner-ausbruch",
    "ordner-verweis",
    "riesenliste",
    "riesentext",
    "riesen-bytes",
    "riesenfilter",
    "riesenbaum-an",
    "platz-erstellen",
    "platz-erstellen-2",
    "platz-koerper",
    "platz-pruefen",
    "platz-unbekannt",
    "platz-versteckt",
    "status-knopf",
    "status-ziel",
    "status-viele",
    "fortschritt",
    "fortschritt-fertig",
    "fortschritt-grenzen",
    "status-riesig",
    "einstellung-lesen",
    "ablage-schreiben",
    "ablage-riesig",
    "stueck-ziel",
    "stueck-lesen",
    "stueck-rand",
    "stueck-schreiben-3",
    "stueck-halb",
    "stueck-fertig",
    "ordner-stuecke",
    "ordner-teil-1",
    "ordner-teil-2",
    "daten-schreiben",
    "daten-lesen",
    "daten-voll",
    "daten-halb",
    "daten-ausbruch-1",
    "daten-ausbruch-2",
    "daten-ausbruch-3",
    "daten-ausbruch-4",
    "daten-ausbruch-5",
    "daten-ausbruch-6",
    "schritt-wert",
    "lang-beginn",
    "lang-setzen-a",
    "lang-setzen-b",
    "lang-ende",
    "lang-weg",
    "stand",
    "job",
    "absturz-panik",
    "absturz-panik-gross",
    "absturz-trap",
];

/// Die Plätze der Befehle `platz-*` (`command.places`).
fn plaetze(id: &str) -> Vec<String> {
    let liste: &[&str] = match id {
        "platz-erstellen" => &["menu.create", "toolbar.create"],
        "platz-erstellen-2" => &["menu.create"],
        "platz-koerper" => &["tree.body"],
        "platz-pruefen" => &["toolbar.inspect"],
        "platz-unbekannt" => &["menu.nirgends"],
        "platz-versteckt" => &["hidden"],
        _ => &[],
    };
    liste.iter().map(|p| (*p).into()).collect()
}

/// Befehle im Arbeitsbereich `pruef`, alle auf der Werkzeugleiste.
const PRUEF_BEFEHLE: [&str; 3] = ["fl-werkzeug", "fl-zeichnen", "kontext"];
/// Weitere Befehle im Arbeitsbereich `pruef`, nicht auf der Werkzeugleiste (Grenzfälle der
/// Zeichenfläche).
const PRUEF_FAELLE: [&str; 10] = [
    "fl-kaputt",
    "fl-fremd",
    "fl-zehn-mio",
    "fl-endlos-an",
    "fl-langsam-an",
    "fl-fehler-an",
    "fl-element",
    "fl-zieh-ebene",
    "menue-endlos-an",
    "tooltip-neu",
];

/// `fl-endlos-an` lief: `on-canvas` kehrt nie zurück.
static FL_ENDLOS: AtomicBool = AtomicBool::new(false);
/// `menue-endlos-an` lief: `context-menu` kehrt nie zurück.
static MENUE_ENDLOS: AtomicBool = AtomicBool::new(false);
/// `tooltip-neu` lief: der Tooltip des Elements 1 nennt die neue Breite.
static TOOLTIP_NEU: AtomicBool = AtomicBool::new(false);
/// `baum-tooltip` lief: `tree` zeigt den Knoten `knoten-a` mit Tooltip.
static BAUM_TOOLTIP: AtomicBool = AtomicBool::new(false);
/// `fl-langsam-an` lief: `on-canvas` rechnet je Ereignis 10 ms.
static FL_LANGSAM: AtomicBool = AtomicBool::new(false);
/// `fl-fehler-an` lief: das nächste `pointer-down` oder `drag-finished` öffnet eine Transaktion
/// und stürzt ab.
static FL_FEHLER: AtomicBool = AtomicBool::new(false);
/// Klicks des laufenden Werkzeugs `fl-werkzeug` (0: kein Werkzeug, 1: läuft, 2: erster Punkt).
static FL_WERKZEUG: AtomicU32 = AtomicU32::new(0);
/// Erster Punkt des Werkzeugs (x, y als Bits).
static FL_START: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Nächste Kennung eines Elements.
static FL_ID: AtomicU64 = AtomicU64::new(1);
/// Die Kennungen der gezeichneten Elemente (ein Knoten je Element in `workspace-tree`).
static FL_ELEMENTE: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// Eine verschiebbare Linie: Kennung, Ebene, Anfang, Ende.
type Verschiebbar = (u64, &'static str, [f64; 2], [f64; 2]);
/// Verschiebbare Linien: `drag-finished` versetzt sie.
static FL_LINIEN: Mutex<Vec<Verschiebbar>> = Mutex::new(Vec::new());

/// `dauerlast` läuft: jedes `on-result` rechnet ~100 ms und fragt dann wieder ein Recht an.
static DAUERLAST: AtomicBool = AtomicBool::new(false);
/// `riesenbaum` lief: `tree` liefert 10 001 Knoten.
static RIESE: AtomicBool = AtomicBool::new(false);
/// `riesenbaum-an` lief: `tree` liefert 200 000 leere Knoten (weit über der Grenze).
static RIESE_AN: AtomicBool = AtomicBool::new(false);

/// Ein Text aus 100 MiB Nullbytes (gültiges UTF-8), angelegt beim ersten Gebrauch und nie
/// freigegeben.
fn nullen() -> &'static str {
    static NULLEN: OnceLock<&'static str> = OnceLock::new();
    NULLEN.get_or_init(|| {
        let bytes: &'static [u8] = vec![0u8; 100 << 20].leak();
        std::str::from_utf8(bytes).unwrap_or_default()
    })
}

/// Ein `String` auf den Speicher von `text`, ohne eigenen Speicher. Darf nie freigegeben werden
/// (Werte damit stehen in `ManuallyDrop`).
fn geteilt(text: &'static str) -> String {
    // SAFETY: `text` lebt ewig; der String wird nie freigegeben oder verändert.
    unsafe { String::from_raw_parts(text.as_ptr().cast_mut(), text.len(), text.len()) }
}

/// Ein Dialog mit einer Tabelle von 10 000 Zeilen × 32 Zellen zu je 1 KiB (zusammen über 300 MiB),
/// alle Zellen auf demselben Text.
fn riesenliste() -> ManuallyDrop<Dialog> {
    let zelle = &nullen()[..1 << 10];
    let columns = (0..32)
        .map(|i| Column {
            id: format!("s{i}"),
            label_key: "s".into(),
        })
        .collect();
    let rows = (0..10_000)
        .map(|i| Row {
            id: format!("z{i}"),
            cells: (0..32).map(|_| geteilt(zelle)).collect(),
        })
        .collect();
    ManuallyDrop::new(Dialog {
        id: "riesenliste".into(),
        title_key: "riesenliste".into(),
        fields: vec![feld("t", FieldKind::Table((columns, rows, None)))],
    })
}
/// `schreibrecht` oder `datei` lief: `on-result` meldet das Ergebnis.
static MELDEN: AtomicBool = AtomicBool::new(false);
/// Zahl der `on-result`-Aufrufe dieser Instanz (`vertrag` Fall 24).
static ERGEBNISSE: AtomicUsize = AtomicUsize::new(0);
/// `baum-schreibt` lief: `tree` versucht, das Dokument zu ändern.
static BAUM_SCHREIBT: AtomicBool = AtomicBool::new(false);
/// `dienst-last` lief: jedes `on-result` liest das Dokument und fragt wieder ein Recht an.
static DIENST_LAST: AtomicBool = AtomicBool::new(false);

/// `speichern` lief: `on-result` schreibt in die gewählte Datei und meldet das Ergebnis.
static SPEICHERN: AtomicBool = AtomicBool::new(false);

/// Ergebnis eines Ordner-Aufrufs als kurzer Text: `ok` oder der Fehler.
/// Eine Linie mit neuer Kennung (gemerkt für `workspace-tree`).
fn linie(a: [f64; 2], b: [f64; 2]) -> Element {
    linie_mit(FL_ID.fetch_add(1, Ordering::Relaxed), a, b)
}

/// Eine Linie mit der Kennung `id` (gemerkt für `workspace-tree`).
fn linie_mit(id: u64, a: [f64; 2], b: [f64; 2]) -> Element {
    if let Ok(mut ids) = FL_ELEMENTE.lock()
        && !ids.contains(&id)
    {
        ids.push(id);
    }
    Element {
        id,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            width: 1.0,
            width_units: Units::Screen,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Line { a, b },
    }
}

/// Elemente als Bytes.
fn bytes(elemente: &[Element]) -> Vec<u8> {
    Writer::from(elemente).finish()
}

/// Ein Kopf mit 10 Mio. Elementen und zusammen 16 MiB Bytes (sonst Nullen).
fn zehn_mio() -> Vec<u8> {
    let mut b = vec![0u8; 16 << 20];
    b[..2].copy_from_slice(b"PD");
    b[2..4].copy_from_slice(&1u16.to_le_bytes());
    b[4..8].copy_from_slice(&10_000_000u32.to_le_bytes());
    b
}

/// Ein Befehl der Zeichenfläche.
fn flaeche(id: &str) -> Result<(), String> {
    match id {
        "fl-zeichnen" => {
            let e = [
                linie([0.0, 0.0], [10.0, 0.0]),
                linie([10.0, 0.0], [10.0, 10.0]),
                linie([10.0, 10.0], [0.0, 0.0]),
            ];
            canvas::upsert("pruef", "a", &bytes(&e))
        }
        "fl-kaputt" => canvas::upsert("pruef", "a", b"kaputt"),
        "fl-fremd" => canvas::upsert("fremd", "a", &bytes(&[linie([0.0, 0.0], [1.0, 1.0])])),
        "fl-zehn-mio" => canvas::upsert("pruef", "a", &zehn_mio()),
        "fl-endlos-an" => {
            FL_ENDLOS.store(true, Ordering::Relaxed);
            Ok(())
        }
        "menue-endlos-an" => {
            MENUE_ENDLOS.store(true, Ordering::Relaxed);
            Ok(())
        }
        // Ändert Element 1 (gleiche Linie, neu geschrieben): der Tooltip nennt danach 20 × 5.
        "tooltip-neu" => {
            TOOLTIP_NEU.store(true, Ordering::Relaxed);
            verschiebbar(1, "a", [0.0, 0.0], [0.0, 5.0])
        }
        "fl-langsam-an" => {
            FL_LANGSAM.store(true, Ordering::Relaxed);
            Ok(())
        }
        "fl-fehler-an" => {
            FL_FEHLER.store(true, Ordering::Relaxed);
            Ok(())
        }
        // Linie 1 von (0, 0) nach (0, 5) in Ebene `a`, verschiebbar.
        "fl-element" => verschiebbar(1, "a", [0.0, 0.0], [0.0, 5.0]),
        // Luftlinie 7 in Ebene `luft` als Zieh-Ebene: wandert beim Ziehen mit.
        "fl-zieh-ebene" => {
            verschiebbar(7, "luft", [0.0, 0.0], [3.0, 3.0])?;
            canvas::set_drag_layer("pruef", &write_ids(&[7]))
        }
        "fl-werkzeug" => {
            canvas::begin_tool("pruef")?;
            FL_WERKZEUG.store(1, Ordering::Relaxed);
            Ok(())
        }
        _ => Err(format!("unbekannter Befehl: {id}")),
    }
}

/// Legt eine verschiebbare Linie mit fester Kennung an (oder setzt sie neu).
fn verschiebbar(id: u64, ebene: &'static str, a: [f64; 2], b: [f64; 2]) -> Result<(), String> {
    FL_ID.fetch_max(id + 1, Ordering::Relaxed);
    if let Ok(mut l) = FL_LINIEN.lock() {
        l.retain(|e| e.0 != id);
        l.push((id, ebene, a, b));
    }
    canvas::upsert("pruef", ebene, &bytes(&[linie_mit(id, a, b)]))
}

/// `drag-finished`: versetzt die gezogenen Linien und die Zieh-Ebene (`luft`) als einen Schritt.
fn gezogen(ids: &[u64], dx: f64, dy: f64) -> Result<(), String> {
    ui::message(Level::Info, &format!("flaeche gezogen {ids:?} {dx} {dy}"));
    document::begin("ziehen", &[])?;
    document::set(&abschnitt(&format!("gezogen {dx} {dy}")))?;
    if FL_FEHLER.swap(false, Ordering::Relaxed) {
        panic!("Absturz beim Ziehen");
    }
    document::commit()?;
    let linien = FL_LINIEN.lock().map(|l| l.clone()).unwrap_or_default();
    for (id, ebene, a, b) in linien {
        if ids.contains(&id) || ebene == "luft" {
            verschiebbar(id, ebene, [a[0] + dx, a[1] + dy], [b[0] + dx, b[1] + dy])?;
        }
    }
    Ok(())
}

/// Ein Klick des Werkzeugs: der erste setzt den Anfang (Vorschau), der zweite übernimmt die Linie
/// als einen Schritt und beendet das Werkzeug.
fn werkzeug_klick(ws: &str, pos: [f64; 2]) -> Result<(), String> {
    if FL_WERKZEUG.load(Ordering::Relaxed) == 1 {
        FL_START[0].store(pos[0].to_bits(), Ordering::Relaxed);
        FL_START[1].store(pos[1].to_bits(), Ordering::Relaxed);
        FL_WERKZEUG.store(2, Ordering::Relaxed);
        return canvas::upsert(ws, "vorschau", &bytes(&[linie(pos, pos)]));
    }
    document::begin("linie", &[])?;
    document::set(&abschnitt("linie"))?;
    document::commit()?;
    FL_WERKZEUG.store(0, Ordering::Relaxed);
    canvas::clear_layer(ws, "vorschau")?;
    canvas::end_tool(ws);
    Ok(())
}

/// Der Anfang des Werkzeugs.
fn werkzeug_start() -> [f64; 2] {
    [
        f64::from_bits(FL_START[0].load(Ordering::Relaxed)),
        f64::from_bits(FL_START[1].load(Ordering::Relaxed)),
    ]
}

/// Der zuletzt aus dem Datei-Dialog erhaltene Griff (für `stueck-*`).
static GRIFF: AtomicU64 = AtomicU64::new(0);
/// `stueck-ziel` lief: `on-result` merkt sich den Griff nur und meldet „ziel <Griff>“.
static STUECK_ZIEL: AtomicBool = AtomicBool::new(false);

/// Anfang von FNV-1a mit 64 Bit.
const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a mit 64 Bit, fortgesetzt ab `h` (Anfang: [`FNV_START`]).
fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Das Muster von `stueck-schreiben`: Byte i ist `i % 251`.
fn muster(start: u64, len: usize) -> Vec<u8> {
    (0..len as u64).map(|i| ((start + i) % 251) as u8).collect()
}

/// Startet den Job-Fall `fall` (siehe Modulbeschreibung).
fn job_starten(fall: u64) -> Result<(), String> {
    let griff = GRIFF.load(Ordering::Relaxed).to_string();
    let (art, eingabe, watch): (&str, Vec<u8>, Watch) = match fall {
        1 => ("echo", b"abc".to_vec(), Watch::None),
        2 => ("zaehlen", b"100".to_vec(), Watch::None),
        3 => ("endlos", Vec::new(), Watch::None),
        4 => ("panik", Vec::new(), Watch::None),
        5 => ("speicher", b"100".to_vec(), Watch::None),
        6 => ("ui-verboten", Vec::new(), Watch::None),
        7 => ("datei", griff.into_bytes(), Watch::None),
        8 => ("echo", b"abschnitt".to_vec(), Watch::Section),
        9 => ("riesig", Vec::new(), Watch::None),
        10 => ("echo", b"3".to_vec(), Watch::None),
        11 => ("echo", b"5".to_vec(), Watch::Section),
        12 => ("echo", b"7".to_vec(), Watch::Document),
        13 => ("anhaengen", Vec::new(), Watch::None),
        14 => ("anhaengen-endlos", Vec::new(), Watch::None),
        15 => ("echo", vec![0u8; 64 << 20], Watch::None),
        16 => ("koerper", Vec::new(), Watch::None),
        17 => ("ablage", Vec::new(), Watch::None),
        _ => return Err(format!("unbekannter job {fall}")),
    };
    let id = job::start(
        art,
        &eingabe,
        "job-text",
        &[("art".into(), art.into())],
        watch,
    )?;
    if (10..=12).contains(&fall)
        && let Ok(mut v) = JOB_SCHREIBT.lock()
    {
        v.push(id);
    }
    ui::message(Level::Info, &format!("job-gestartet {id}"));
    Ok(())
}

/// Die xy-Ebene im Ursprung.
fn xy_ebene() -> Placement {
    Placement {
        origin: (0.0, 0.0, 0.0),
        x_dir: (1.0, 0.0, 0.0),
        normal: (0.0, 0.0, 1.0),
    }
}

/// Keine Drehung, keine Verschiebung.
fn ohne_lage() -> Pose {
    Pose {
        r0: (1.0, 0.0, 0.0, 0.0),
        r1: (0.0, 1.0, 0.0, 0.0),
        r2: (0.0, 0.0, 1.0, 0.0),
    }
}

/// Ein Quadrat 10 × 10 (vier Linien) mit einem dreieckigen Loch (Polylinie, 4 Punkte) und einem
/// Kreis als Loch (ein Bogen).
fn profil() -> Profile {
    Profile {
        outer: vec![
            Segment::Line((0.0, 0.0, 10.0, 0.0)),
            Segment::Line((10.0, 0.0, 10.0, 10.0)),
            Segment::Line((10.0, 10.0, 0.0, 10.0)),
            Segment::Line((0.0, 10.0, 0.0, 0.0)),
        ],
        holes: vec![
            vec![Segment::Polyline(vec![
                (2.0, 2.0),
                (4.0, 2.0),
                (3.0, 4.0),
                (2.0, 2.0),
            ])],
            vec![Segment::Arc((7.0, 7.0, 1.0, 0.0, 360.0, true))],
        ],
        key: "quadrat".into(),
    }
}

/// Eine Extrusion des [`profil`] um 5 mm.
fn extrusion() -> BodyRecipe {
    BodyRecipe::Extrude(ExtrudeRecipe {
        plane: xy_ebene(),
        profile: profil(),
        depth: 5.0,
        direction: ExtrudeDirection::OneSide,
    })
}

/// Name `name`, rot, im Ordner „Teile“, ohne Bemerkung.
fn eigenschaften(name: &str) -> BodyProps {
    BodyProps {
        name: name.into(),
        color: Some(0xff00_00ff),
        folder: Some("Teile".into()),
        note: None,
    }
}

/// Name `name`, rot, im Ordner „Teile“, mit Bemerkung (die Fälle von Task 6, Ruling 9).
fn eigenschaften_voll(name: &str) -> BodyProps {
    BodyProps {
        note: Some("Prüfkörper aus Test-Fälle".into()),
        ..eigenschaften(name)
    }
}

/// Ein Quader 10 × 10 mit den Löchern aus [`profil`], `dicke` mm dick.
fn quader(dicke: f64) -> BodyRecipe {
    BodyRecipe::Extrude(ExtrudeRecipe {
        plane: xy_ebene(),
        profile: profil(),
        depth: dicke,
        direction: ExtrudeDirection::OneSide,
    })
}

/// Ein Quader 10 × 20 × 30 als STEP (dieselben Bytes bei jedem Aufruf).
fn step_quader() -> BodyRecipe {
    BodyRecipe::Step(StepRecipe {
        bytes: include_bytes!("quader.step").to_vec(),
        pose: ohne_lage(),
    })
}

/// Ein Formteil-Schritt des Verbunds: Rechteck (x0, y0)–(x1, y1) auf der Ebene `z = hoehe_z`,
/// `tiefe` mm extrudiert (`reverse`: nach unten), Verjüngung `taper` Grad.
fn verbund_formteil(
    key: &str,
    op: roh::bodies::StepOp,
    (x0, y0, x1, y1): (f64, f64, f64, f64),
    hoehe_z: f64,
    tiefe: f64,
    direction: ExtrudeDirection,
    taper: f64,
) -> roh::bodies::CompoundStep {
    use roh::bodies::{CompoundStep, Copies, Shape, ShapeStep, TaperedExtrude};
    CompoundStep::Shape(ShapeStep {
        key: key.into(),
        op,
        shape: Shape::Extrude(TaperedExtrude {
            base: ExtrudeRecipe {
                plane: Placement {
                    origin: (0.0, 0.0, hoehe_z),
                    ..xy_ebene()
                },
                profile: Profile {
                    outer: vec![
                        Segment::Line((x0, y0, x1, y0)),
                        Segment::Line((x1, y0, x1, y1)),
                        Segment::Line((x1, y1, x0, y1)),
                        Segment::Line((x0, y1, x0, y0)),
                    ],
                    holes: vec![],
                    key: String::new(),
                },
                depth: tiefe,
                direction,
            },
            taper,
        }),
        copies: Copies::Once,
    })
}

/// Block `breite` × `breite` × 20 mit einer Tasche 15 tief von oben, `rand` mm vom Rand.
fn verbund_block(breite: f64, rand: f64) -> roh::bodies::CompoundRecipe {
    use roh::bodies::StepOp;
    roh::bodies::CompoundRecipe {
        steps: vec![
            verbund_formteil(
                "block",
                StepOp::New,
                (0.0, 0.0, breite, breite),
                0.0,
                20.0,
                ExtrudeDirection::OneSide,
                0.0,
            ),
            verbund_formteil(
                "tasche",
                StepOp::Cut,
                (rand, rand, breite - rand, breite - rand),
                20.0,
                15.0,
                ExtrudeDirection::Reverse,
                0.0,
            ),
        ],
    }
}

/// Die Verbund-Fälle 25 bis 30 (siehe Modulbeschreibung).
fn verbund_befehl(id: &str) -> Result<(), String> {
    use roh::bodies::{BlendStep, CompoundStep, EdgePick, FaceKind, FacePick, StepOp};
    let einfuegen = |r: &roh::bodies::CompoundRecipe| -> Result<u64, String> {
        document::begin("verbund", &[])?;
        match roh::bodies::insert_compound(r, &eigenschaften("Verbund"), b"verbund") {
            Ok(id) => document::commit().map(|()| id),
            Err(e) => {
                document::rollback();
                Err(e)
            }
        }
    };
    match id {
        "verbund" => {
            document::begin("verbund", &[])?;
            let r = verbund_block(40.0, 5.0);
            let a = roh::bodies::insert_compound(&r, &eigenschaften("Verbund"), b"verbund")?;
            document::commit()?;
            ui::message(Level::Info, &format!("verbund-eingefuegt {a}"));
            Ok(())
        }
        "verbund-doppelt" => {
            let mut r = verbund_block(40.0, 5.0);
            if let CompoundStep::Shape(s) = &mut r.steps[1] {
                s.key = "block".into();
            }
            einfuegen(&r).map(|_| ())
        }
        "verbund-verjuengung" => {
            let r = roh::bodies::CompoundRecipe {
                steps: vec![verbund_formteil(
                    "spitze",
                    StepOp::New,
                    (0.0, 0.0, 10.0, 10.0),
                    0.0,
                    10.0,
                    ExtrudeDirection::OneSide,
                    -45.0,
                )],
            };
            einfuegen(&r).map(|_| ())
        }
        "verbund-keine-kante" => {
            let mut r = verbund_block(40.0, 5.0);
            let flaeche = |face| FacePick {
                key: "block".into(),
                instance: None,
                face,
            };
            r.steps.push(CompoundStep::Fillet(BlendStep {
                key: "rund".into(),
                edges: vec![EdgePick {
                    a: flaeche(FaceKind::Top),
                    b: flaeche(FaceKind::Bottom),
                }],
                size: 1.0,
            }));
            einfuegen(&r).map(|_| ())
        }
        "verbund-zu-viele" => {
            let schritt = verbund_block(40.0, 5.0).steps.remove(0);
            let r = roh::bodies::CompoundRecipe {
                steps: vec![schritt; 10_001],
            };
            einfuegen(&r).map(|_| ())
        }
        "verbund-volumen" => {
            let liste: Vec<String> = bodies::own()?
                .iter()
                .map(|b| b.volume.map_or("-".to_string(), |v| format!("{v:.3}")))
                .collect();
            ui::message(
                Level::Info,
                &format!("verbund-volumen {}", liste.join("; ")),
            );
            Ok(())
        }
        _ => Err(format!("unbekannter verbund-fall {id}")),
    }
}

/// Die Körper-Fälle 5 bis 14 von Task 6 (siehe Modulbeschreibung); `ziel` ist die Kennung des
/// Körpers für `ersetzen` und `entfernen`.
fn koerper_befehl(id: &str, ziel: Option<u64>) -> Result<(), String> {
    if id.starts_with("verbund") {
        return verbund_befehl(id);
    }
    match id {
        "koerper-einfuegen" => {
            document::begin("koerper", &[])?;
            let a = bodies::insert(&quader(5.0), &eigenschaften_voll("Quader"), b"q")?;
            document::commit()?;
            ui::message(Level::Info, &format!("koerper {a}"));
            Ok(())
        }
        "koerper-zwei" => {
            document::begin("koerper", &[])?;
            let a = bodies::insert(&quader(5.0), &eigenschaften_voll("Quader"), b"")?;
            let b = bodies::insert(&quader(3.0), &eigenschaften_voll("Platte"), b"")?;
            document::commit()?;
            ui::message(Level::Info, &format!("koerper {a} {b}"));
            Ok(())
        }
        "koerper-ersetzen" => {
            document::begin("", &[])?;
            bodies::replace(
                ziel.unwrap_or(0),
                &quader(8.0),
                &eigenschaften_voll("Deckel"),
                b"neu",
            )?;
            document::commit()
        }
        "koerper-ersetzen-ordner" => {
            document::begin("", &[])?;
            let props = BodyProps {
                name: "Deckel".into(),
                color: Some(0x00ff_00ff),
                folder: Some("Neu".into()),
                note: Some("neu".into()),
            };
            bodies::replace(ziel.unwrap_or(0), &quader(8.0), &props, b"neu")?;
            document::commit()
        }
        "koerper-entfernen" => {
            document::begin("koerper-weg", &[])?;
            bodies::remove(ziel.unwrap_or(0))?;
            document::commit()
        }
        "koerper-rollback" => {
            document::begin("koerper", &[])?;
            bodies::insert(&quader(5.0), &eigenschaften_voll("Quader"), b"")?;
            document::rollback();
            Ok(())
        }
        "koerper-ungueltig" => {
            document::begin("koerper", &[])?;
            bodies::insert(&quader(0.0), &eigenschaften_voll("Flach"), b"")?;
            document::commit()
        }
        "koerper-drehen-loch" => {
            document::begin("koerper", &[])?;
            let drehung = BodyRecipe::Revolve(RevolveRecipe {
                plane: xy_ebene(),
                profile: profil(),
                axis: (-1.0, 0.0, -1.0, 1.0),
                angle: 360.0,
            });
            bodies::insert(&drehung, &eigenschaften_voll("Walze"), b"")?;
            document::commit()
        }
        "koerper-step-zweimal" => {
            document::begin("koerper", &[])?;
            let a = bodies::insert(&step_quader(), &eigenschaften_voll("Teil"), b"")?;
            let b = bodies::insert(&step_quader(), &eigenschaften_voll("Teil"), b"")?;
            document::commit()?;
            ui::message(Level::Info, &format!("koerper {a} {b}"));
            Ok(())
        }
        "koerper-lang" => {
            document::begin_long("koerper", &[])?;
            let a = bodies::insert(&quader(5.0), &eigenschaften_voll("Quader"), b"")?;
            ui::message(Level::Info, &format!("koerper {a}"));
            Ok(())
        }
        "koerper-eigene" => {
            let ids: Vec<String> = bodies::own()?.iter().map(|b| b.id.to_string()).collect();
            ui::message(Level::Info, &format!("eigene {}", ids.join(" ")));
            Ok(())
        }
        "koerper-liste" => {
            let liste: Vec<String> = model::bodies()?
                .iter()
                .map(|b| {
                    format!(
                        "{} {} {} {}",
                        b.id,
                        b.name,
                        b.owner.as_deref().unwrap_or("-"),
                        b.volume.map_or("-".to_string(), |v| format!("{v:.3}"))
                    )
                })
                .collect();
            ui::message(Level::Info, &format!("liste {}", liste.join("; ")));
            Ok(())
        }
        "koerper-abstand" | "koerper-ueberschneidung" => {
            let liste = model::bodies()?;
            let (Some(a), Some(b)) = (liste.first(), liste.get(1)) else {
                return Err("weniger als zwei Körper".into());
            };
            let (wort, wert) = if id == "koerper-abstand" {
                ("abstand", model::distance(a.id, b.id))
            } else {
                ("ueberschneidung", model::interference(a.id, b.id))
            };
            let text = match wert {
                Ok(v) => format!("{wort} {v:.6}"),
                Err(e) => format!("{wort} fehler {e}"),
            };
            ui::message(Level::Info, &text);
            Ok(())
        }
        "koerper-hervor" => {
            let ids: Vec<u64> = model::bodies()?.iter().map(|b| b.id).collect();
            model::highlight(&ids);
            ui::message(Level::Info, &format!("hervor {}", ids.len()));
            Ok(())
        }
        "profil-key" => {
            // Merkt die Kennung des ersten Profils der ersten Skizze im Datenordner.
            let skizzen = model::sketches()?;
            let s = skizzen.first().ok_or("keine Skizze")?;
            let profile = model::profiles(s.id)?;
            let p = profile.first().ok_or("kein Profil")?;
            data::write(Area::Data, "profil-key.txt", p.key.as_bytes())?;
            ui::message(Level::Info, &format!("key {}", p.key));
            Ok(())
        }
        "koerper-dialog" => {
            // Ein Körper, dessen Bearbeiten (`on-edit-body`) einen Dialog öffnet.
            document::begin("koerper", &[])?;
            let a = bodies::insert(&quader(5.0), &eigenschaften_voll("Quader"), b"dialog")?;
            document::commit()?;
            ui::message(Level::Info, &format!("koerper {a}"));
            Ok(())
        }
        "profil-wieder" => {
            // Sucht das gemerkte Profil wieder (Warnung statt Fehler, wenn es fehlt).
            let key =
                String::from_utf8_lossy(&data::read(Area::Data, "profil-key.txt")?).into_owned();
            let skizzen = model::sketches()?;
            let s = skizzen.first().ok_or("keine Skizze")?;
            let text = match model::profile(s.id, &key)? {
                Some(_) => "profil da",
                None => "profil weg",
            };
            ui::message(Level::Info, text);
            Ok(())
        }
        "koerper-hervor-fest" => {
            // Eine feste Kennung (das Ziel) hervorheben, dann `bodies` fragen: ohne Recht
            // ohne Wirkung, und `bodies` nennt den Rechtefehler.
            model::highlight(&[ziel.unwrap_or(0)]);
            ui::message(
                Level::Info,
                &format!("hervor-fest {}", kurz(model::bodies())),
            );
            Ok(())
        }
        "koerper-hervor-aus" => {
            model::highlight(&[]);
            ui::message(Level::Info, "hervor 0");
            Ok(())
        }
        _ => Err(format!("unbekannter koerper-befehl {id}")),
    }
}

/// Die Körper-Fälle des Befehls `koerper` (siehe Modulbeschreibung).
fn koerper_fall(fall: u64) -> Result<(), String> {
    match fall {
        1 => {
            MELDEN.store(true, Ordering::Relaxed);
            rights::request(Right::ModelWrite);
            Ok(())
        }
        2 => bodies::insert(&extrusion(), &eigenschaften("Ohne"), b"").map(|_| ()),
        3 => {
            document::begin("koerper", &[])?;
            let params = vec![0u8; (1 << 20) + 1];
            bodies::insert(&extrusion(), &eigenschaften("Gross"), &params)?;
            document::commit()
        }
        4 => {
            document::begin("koerper", &[])?;
            let a = bodies::insert(&extrusion(), &eigenschaften("Quader"), b"abc")?;
            let step = BodyRecipe::Step(StepRecipe {
                bytes: b"ISO-10303-21;".to_vec(),
                pose: ohne_lage(),
            });
            let b = bodies::insert(&step, &eigenschaften("Teil"), b"")?;
            let netz = BodyRecipe::Mesh(MeshRecipe {
                points: vec![(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)],
                indices: vec![0, 1, 2],
                pose: ohne_lage(),
            });
            let c = bodies::insert(&netz, &eigenschaften("Netz"), b"")?;
            let drehung = BodyRecipe::Revolve(RevolveRecipe {
                plane: xy_ebene(),
                profile: profil(),
                axis: (-1.0, 0.0, -1.0, 1.0),
                angle: 360.0,
            });
            bodies::replace(a, &drehung, &eigenschaften("Walze"), b"xy")?;
            bodies::remove(b)?;
            let n = bodies::own()?.len();
            document::commit()?;
            ui::message(Level::Info, &format!("koerper {a} {b} {c} eigene {n}"));
            Ok(())
        }
        n => {
            let name = match n % 100 {
                5 => "koerper-einfuegen",
                6 => "koerper-zwei",
                7 => "koerper-ersetzen",
                8 => "koerper-entfernen",
                9 => "koerper-rollback",
                10 => "koerper-ungueltig",
                11 => "koerper-drehen-loch",
                12 => "koerper-step-zweimal",
                13 => "koerper-lang",
                14 => "koerper-eigene",
                15 => "koerper-liste",
                16 => "koerper-abstand",
                17 => "koerper-ueberschneidung",
                18 => "koerper-hervor",
                19 => "koerper-hervor-aus",
                20 => "koerper-hervor-fest",
                21 => "profil-key",
                22 => "profil-wieder",
                23 => "koerper-dialog",
                24 => "koerper-ersetzen-ordner",
                25 => "verbund",
                26 => "verbund-doppelt",
                27 => "verbund-verjuengung",
                28 => "verbund-keine-kante",
                29 => "verbund-zu-viele",
                30 => "verbund-volumen",
                _ => return Err(format!("unbekannter koerper-fall {fall}")),
            };
            koerper_befehl(name, Some(n / 100))
        }
    }
}

/// Jobs der schreibenden Fälle (10 bis 12), deren `on-job` noch aussteht.
static JOB_SCHREIBT: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// `on-job` eines schreibenden Falls: ein `done` kommt als Abschnitt in einen Schritt
/// „Fertig: <n>“; andere Ausgänge schreiben nichts.
fn job_schreiben(id: u64, outcome: &JobOutcome) {
    let schreibt = JOB_SCHREIBT
        .lock()
        .map(|mut v| {
            let i = v.iter().position(|x| *x == id);
            i.map(|i| v.remove(i)).is_some()
        })
        .unwrap_or(false);
    let JobOutcome::Done(b) = outcome else {
        return;
    };
    if !schreibt {
        return;
    }
    let n = String::from_utf8_lossy(b).into_owned();
    let r = document::begin("job-fertig", &[("n".into(), n.clone())])
        .and_then(|()| document::set(&abschnitt(&n)))
        .and_then(|()| document::commit());
    if let Err(e) = r {
        ui::message(Level::Warning, &format!("job {id} schreiben {e}"));
    }
}

/// `run-job`: die Arten der Test-Jobs.
fn job_rechnen(kind: &str, input: Vec<u8>) -> Result<Vec<u8>, String> {
    let zahl = || -> Result<u64, String> {
        String::from_utf8_lossy(&input)
            .parse()
            .map_err(|_| "keine zahl".to_string())
    };
    match kind {
        "echo" => Ok(input.clone()),
        "zaehlen" => {
            let n = zahl()?;
            for i in 0..n {
                if job_ctx::cancelled() {
                    return Err("abgebrochen".into());
                }
                job_ctx::progress(Some(i as f32 / n as f32));
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(format!("gezaehlt {n}").into_bytes())
        }
        "endlos" => {
            // Fragt `cancelled` nie ab: nur der harte Abbruch beendet ihn.
            let mut x = 0u64;
            loop {
                x = std::hint::black_box(x.wrapping_add(1));
            }
        }
        "panik" => panic!("job-panik"),
        "speicher" => {
            let n = zahl()?;
            let mut bloecke: Vec<Vec<u8>> = Vec::new();
            for _ in 0..n {
                bloecke.push(vec![1u8; 1 << 20]);
            }
            std::hint::black_box(&bloecke);
            Ok(format!("speicher-ok {n}").into_bytes())
        }
        "ui-verboten" => {
            ui::message(Level::Info, "aus dem job");
            let get = document::get().is_some();
            let begin = kurz(document::begin("x", &[]));
            let start = kurz(job::start("echo", b"", "x", &[], Watch::None));
            let ordner = kurz(folder::list(""));
            let modell = kurz(model::sketches());
            Ok(format!(
                "get {get} | begin {begin} | start {start} | ordner {ordner} | modell {modell}"
            )
            .into_bytes())
        }
        "datei" => {
            let h = zahl()?;
            let size = files::size(h)?;
            let teil = files::read_at(h, 1, 2)?;
            let alles = files::read(h)?;
            let schreiben = kurz(files::write(h, b"x"));
            Ok(format!(
                "size {size} teil {} alles {} | schreiben {schreiben}",
                String::from_utf8_lossy(&teil),
                String::from_utf8_lossy(&alles)
            )
            .into_bytes())
        }
        "riesig" => Ok(vec![7u8; (64 << 20) + 1]),
        // Ein Job darf die Zwischenablage nicht beschreiben (Antwort: die Kennung des Hosts).
        "ablage" => Ok(kurz(clipboard::write_text("job")).into_bytes()),
        "koerper" => {
            let insert = kurz(bodies::insert(&extrusion(), &eigenschaften("Job"), b""));
            let own = kurz(bodies::own());
            Ok(format!("insert {insert} | own {own}").into_bytes())
        }
        "abbruch-melden" => {
            // Wartet höchstens 30 s auf den Abbruch; sieht der Job `cancelled() == true`, hält
            // er das in einer Datei fest (Beweis, dass der Import wirkt: ohne ihn endet der Job
            // erst durch die Gnadenfrist des Hosts, und die Datei entsteht nie).
            for _ in 0..3000 {
                if job_ctx::cancelled() {
                    data::write(
                        Area::Cache,
                        "vertrag/abgebrochen.txt",
                        b"cancelled() = true",
                    )?;
                    return Err("abgebrochen".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(b"nie abgebrochen".to_vec())
        }
        "anhaengen" => {
            // Beginnt eine Datei im Zwischenspeicher und wartet auf den Abbruch, ohne `finish`.
            data::append(Area::Cache, "job.bin", b"halb")?;
            while !job_ctx::cancelled() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err("abgebrochen".into())
        }
        "anhaengen-endlos" => {
            // Wie `anhaengen`, fragt `cancelled` aber nie ab: nur der harte Abbruch beendet ihn.
            data::append(Area::Cache, "job.bin", b"halb")?;
            let mut x = 0u64;
            loop {
                x = std::hint::black_box(x.wrapping_add(1));
            }
        }
        _ => Err(format!("unbekannte art {kind}")),
    }
}

fn kurz<T>(r: Result<T, String>) -> String {
    match r {
        Ok(_) => "ok".into(),
        Err(e) => e,
    }
}

/// Nach `vertrag` Fall 11: `on-shutdown` schreibt `vertrag/beendet.txt`.
static BEENDEN: AtomicBool = AtomicBool::new(false);

/// Die Fälle des Befehls `vertrag` (Ziel des Aufrufs). Die Tests des Programms nennen sie mit
/// demselben Namen; der Beweis (`vertrag_belegt.rs`) findet so den Fall zum Test.
const VERTRAG_LOG: u64 = 1;
const VERTRAG_DIALOG_AUF: u64 = 2;
const VERTRAG_DIALOG_ZU: u64 = 3;
const VERTRAG_DATEN: u64 = 4;
const VERTRAG_JOB_ABBRUCH: u64 = 5;
const VERTRAG_FL_ENTFERNEN: u64 = 6;
const VERTRAG_FL_HOVER: u64 = 7;
const VERTRAG_FL_FANG: u64 = 8;
const VERTRAG_FL_HINWEIS: u64 = 9;
const VERTRAG_GRIFF_ABBRUCH: u64 = 10;
const VERTRAG_BEENDEN: u64 = 11;
const VERTRAG_ORDNER_ABBRUCH: u64 = 12;
const VERTRAG_RECHT: u64 = 13;
const VERTRAG_FL_EBENEN: u64 = 14;
const VERTRAG_FL_AUSWAHL: u64 = 15;
const VERTRAG_FL_EINPASSEN: u64 = 16;
const VERTRAG_ABSCHNITT_WEG: u64 = 17;
const VERTRAG_FL_RASTER: u64 = 18;
const VERTRAG_ARGUMENTE: u64 = 19;
const VERTRAG_WARTEN_KURZ: u64 = 20;
const VERTRAG_WARTEN_MEHRFACH: u64 = 21;
const VERTRAG_WARTEN_INSTANT: u64 = 22;
const VERTRAG_TABELLE_FUELLEN: u64 = 23;
const VERTRAG_ERGEBNISSE: u64 = 24;
/// Ein `output-stream.write` von 16 MiB auf stdout (Plug-ins Restpunkte, Task 2, E2-002): der
/// Host kopiert davon höchstens 64 KiB und hebt den Rest nicht in den Speicher des Programms.
const VERTRAG_STDOUT_GROSS: u64 = 25;
/// `blocking-write-and-flush` mit 100 Bytes (muss ankommen) und mit 8192 Bytes (über 4096: Fehler
/// des Hosts, ein Trap).
const VERTRAG_BLOCKING_KLEIN: u64 = 26;
const VERTRAG_BLOCKING_GROSS: u64 = 27;

/// Wartet über `monotonic-clock.subscribe-instant` bis 50 ms nach jetzt; `true`, wenn die Uhr danach
/// den Zeitpunkt erreicht hat.
#[cfg(target_arch = "wasm32")]
fn warten_instant() -> Result<bool, String> {
    use wasip2::clocks::monotonic_clock as uhr;
    let ziel = uhr::now() + 50_000_000;
    uhr::subscribe_instant(ziel).block();
    Ok(uhr::now() >= ziel)
}

#[cfg(not(target_arch = "wasm32"))]
fn warten_instant() -> Result<bool, String> {
    Err("nur in WebAssembly".into())
}

/// Schreibt 16 MiB in einem Aufruf von `output-stream.write` auf stdout (nicht in Stücken wie
/// `print!`); meldet, ob der Aufruf angenommen wurde.
#[cfg(target_arch = "wasm32")]
fn stdout_gross() -> Result<String, String> {
    let daten = vec![b'x'; 16 << 20];
    match wasip2::cli::stdout::get_stdout().write(&daten) {
        Ok(()) => Ok("ok".to_string()),
        Err(e) => Ok(format!("fehler {e:?}")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn stdout_gross() -> Result<String, String> {
    Err("nur in WebAssembly".into())
}

/// `output-stream.blocking-write-and-flush` auf stdout mit `n` Bytes.
#[cfg(target_arch = "wasm32")]
fn stdout_blocking(n: usize) -> Result<String, String> {
    let daten = vec![b'y'; n];
    match wasip2::cli::stdout::get_stdout().blocking_write_and_flush(&daten) {
        Ok(()) => Ok("ok".to_string()),
        Err(e) => Ok(format!("fehler {e:?}")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn stdout_blocking(_n: usize) -> Result<String, String> {
    Err("nur in WebAssembly".into())
}

/// Hält Wartegriffe fest, bis die Ressourcentabelle des Hosts (4096) voll ist; dort bricht das
/// Plug-in mit einem Trap ab. Kommt es doch zurück, meldet es die Zahl der Griffe.
#[cfg(target_arch = "wasm32")]
fn tabelle_fuellen() -> Result<usize, String> {
    use wasip2::clocks::monotonic_clock as uhr;
    let mut griffe = Vec::new();
    for _ in 0..5000 {
        griffe.push(uhr::subscribe_duration(1_000_000));
    }
    Ok(griffe.len())
}

#[cfg(not(target_arch = "wasm32"))]
fn tabelle_fuellen() -> Result<usize, String> {
    Err("nur in WebAssembly".into())
}

/// Die Beweisfälle vor dem Einfrieren (Etappe 7, Task 18) im Befehl `vertrag`; das Ziel wählt
/// den Fall (die 100 Befehle sind voll). Jeder ruft einen Import, den sonst kein Fall prüft.
fn vertrag_fall(fall: u64) -> Result<(), String> {
    match fall {
        // `log.write`: ein Eintrag im Protokoll des Plug-ins.
        VERTRAG_LOG => {
            log::write(Level::Warning, "vertrag log.write");
            Ok(())
        }
        // `ui.open-dialog` und `ui.close-dialog` (Fall 3) mit der Kennung `vertrag`.
        VERTRAG_DIALOG_AUF => ui::open_dialog(&Dialog {
            id: "vertrag".into(),
            title_key: "vertrag-titel".into(),
            fields: vec![],
        }),
        VERTRAG_DIALOG_ZU => {
            ui::close_dialog("vertrag");
            Ok(())
        }
        // Eigener Datenordner: `append` und `finish`, `read-at`, `abort` und `remove`.
        VERTRAG_DATEN => {
            data::append(Area::Data, "vertrag/t.bin", b"abc")?;
            data::append(Area::Data, "vertrag/t.bin", b"defg")?;
            data::finish(Area::Data, "vertrag/t.bin")?;
            let at = data::read_at(Area::Data, "vertrag/t.bin", 2, 3)?;
            data::append(Area::Data, "vertrag/weg.bin", b"halb")?;
            data::abort(Area::Data, "vertrag/weg.bin");
            let weg = kurz(data::size(Area::Data, "vertrag/weg.bin"));
            data::remove(Area::Data, "vertrag/t.bin")?;
            let namen = data::list(Area::Data, "vertrag")?.join(",");
            ui::message(
                Level::Info,
                &format!(
                    "vertrag-daten {} | abort {weg} | liste [{namen}]",
                    String::from_utf8_lossy(&at)
                ),
            );
            Ok(())
        }
        // `job.cancel`: ein Job `abbruch-melden`, sofort abgebrochen; `on-job` meldet „job <id>
        // cancelled“, der Job selbst schreibt `cache/vertrag/abgebrochen.txt`, sobald
        // `job-ctx.cancelled` wahr ist.
        VERTRAG_JOB_ABBRUCH => {
            let id = job::start("abbruch-melden", b"", "job-text", &[], Watch::None)?;
            job::cancel(id);
            ui::message(Level::Info, &format!("vertrag-abbruch {id}"));
            Ok(())
        }
        // Zeichenfläche `pruef`: `remove` (zwei Linien, eine entfernt), `want-hover`,
        // `set-snap-points` und `set-cursor-hint`.
        VERTRAG_FL_ENTFERNEN => {
            let zwei = [
                linie_mit(41, [0.0, 0.0], [1.0, 0.0]),
                linie_mit(42, [0.0, 1.0], [1.0, 1.0]),
            ];
            canvas::upsert("pruef", "vertrag", &bytes(&zwei))?;
            canvas::remove("pruef", "vertrag", &write_ids(&[41]))
        }
        VERTRAG_FL_HOVER => {
            canvas::want_hover("pruef", true);
            Ok(())
        }
        VERTRAG_FL_FANG => {
            canvas::set_snap_points("pruef", "vertrag", &write_points(&[[1.0, 2.0], [3.0, 4.0]]))
        }
        VERTRAG_FL_HINWEIS => {
            canvas::set_cursor_hint("vertrag-hinweis");
            Ok(())
        }
        // `files.abort`: an den gewählten Griff anhängen und verwerfen; `finish` danach scheitert
        // (`not-appending`), die Datei bleibt unverändert.
        VERTRAG_GRIFF_ABBRUCH => {
            let h = GRIFF.load(Ordering::Relaxed);
            files::append(h, b"halb")?;
            files::abort(h);
            ui::message(
                Level::Info,
                &format!("vertrag-griff {}", kurz(files::finish(h))),
            );
            Ok(())
        }
        // `on-shutdown`: siehe [`BEENDEN`].
        VERTRAG_BEENDEN => {
            BEENDEN.store(true, Ordering::Relaxed);
            Ok(())
        }
        // `folder.abort`: an `vertrag.txt` im freigegebenen Ordner anhängen und verwerfen;
        // `finish` danach scheitert (`not-appending`), die Datei bleibt.
        VERTRAG_ORDNER_ABBRUCH => {
            folder::append("vertrag.txt", b"halb")?;
            folder::abort("vertrag.txt");
            ui::message(
                Level::Info,
                &format!("vertrag-ordner {}", kurz(folder::finish("vertrag.txt"))),
            );
            Ok(())
        }
        // `rights.granted`: meldet, ob der Ordner freigegeben ist, ohne zu fragen.
        VERTRAG_RECHT => {
            ui::message(
                Level::Info,
                &format!("vertrag-recht {}", rights::granted(Right::FsFolder)),
            );
            Ok(())
        }
        // Zeichenfläche `pruef`: `set-layers` (eine Ebene `vertrag`), `set-selection` (Linie 42)
        // und `fit-view`.
        VERTRAG_FL_EBENEN => canvas::set_layers(
            "pruef",
            &[LayerInfo {
                id: "vertrag".into(),
                label_key: "vertrag-ebene".into(),
                order: 3,
                visible: true,
                selectable: true,
                color: LayerColor::Role(planora_plugin::types::ColorRole::Foreground),
            }],
        ),
        VERTRAG_FL_AUSWAHL => canvas::set_selection("pruef", &write_ids(&[42])),
        VERTRAG_FL_EINPASSEN => {
            canvas::fit_view("pruef");
            Ok(())
        }
        // `document.remove` in einem Schritt.
        VERTRAG_ABSCHNITT_WEG => {
            document::begin("vertrag", &[])?;
            document::remove()?;
            document::commit()
        }
        // `set-grid`: Raster 2,5 mm auf der Fläche `pruef`.
        VERTRAG_FL_RASTER => canvas::set_grid("pruef", 2.5),
        // Die Aufrufargumente der Komponente (`wasi:cli/environment.get-arguments`).
        VERTRAG_ARGUMENTE => {
            let args: Vec<String> = std::env::args().collect();
            let text = format!("argumente {} [{}]", args.len(), args.join("|"));
            ui::message(Level::Info, &text);
            Ok(())
        }
        // Eine Wartezeit innerhalb der Frist: kehrt nach etwa 50 ms zurück.
        VERTRAG_WARTEN_KURZ => {
            let t = std::time::Instant::now();
            std::thread::sleep(std::time::Duration::from_millis(50));
            let ok = t.elapsed() >= std::time::Duration::from_millis(50);
            ui::message(Level::Info, &format!("gewartet {ok}"));
            Ok(())
        }
        // Mehrere kurze Wartezeiten hintereinander: jede für sich passt in die Frist.
        VERTRAG_WARTEN_MEHRFACH => {
            let t = std::time::Instant::now();
            for _ in 0..5 {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let ok = t.elapsed() >= std::time::Duration::from_millis(100);
            ui::message(Level::Info, &format!("mehrfach gewartet {ok}"));
            Ok(())
        }
        VERTRAG_WARTEN_INSTANT => {
            let ok = warten_instant()?;
            ui::message(Level::Info, &format!("instant gewartet {ok}"));
            Ok(())
        }
        VERTRAG_TABELLE_FUELLEN => {
            let n = tabelle_fuellen()?;
            ui::message(Level::Info, &format!("griffe {n}"));
            Ok(())
        }
        VERTRAG_ERGEBNISSE => {
            let n = ERGEBNISSE.load(Ordering::Relaxed);
            ui::message(Level::Info, &format!("ergebnisse {n}"));
            Ok(())
        }
        VERTRAG_BLOCKING_KLEIN => {
            let r = stdout_blocking(100)?;
            ui::message(Level::Info, &format!("blocking {r}"));
            Ok(())
        }
        VERTRAG_BLOCKING_GROSS => {
            let r = stdout_blocking(8192)?;
            ui::message(Level::Info, &format!("blocking {r}"));
            Ok(())
        }
        VERTRAG_STDOUT_GROSS => {
            let r = stdout_gross()?;
            ui::message(Level::Info, &format!("stdout-gross {r}"));
            Ok(())
        }
        _ => Err(format!("unbekannter Fall {fall}")),
    }
}

/// Der Körper, den der Dialog „bearbeiten“ ersetzt (Etappe 6, Task 11).
static EDIT_KOERPER: AtomicU64 = AtomicU64::new(0);

/// `baum-plus` lief: `tree` zeigt den Zähler des Abschnitts (ohne Abschnitt keinen Knoten).
static ZAEHLER: AtomicBool = AtomicBool::new(false);
/// Sichtbarkeit des Knotens `z` (das Auge im Baum, `set-visible`).
static ZAEHLER_SICHTBAR: AtomicBool = AtomicBool::new(true);

/// `baum-gross` lief: `tree` liefert genau 10 000 Knoten (die Grenze) ohne Eltern.
static GROSS: AtomicBool = AtomicBool::new(false);

/// Erhöht den Zähler im Abschnitt um eins (eine Transaktion) und schaltet den Zähler-Baum ein.
fn plus() -> Result<(), String> {
    ZAEHLER.store(true, Ordering::Relaxed);
    let n = document::get()
        .and_then(|s| s.bytes.first().copied())
        .unwrap_or(0);
    document::begin("schritt", &[])?;
    document::set(&Section {
        schema: 1,
        bytes: vec![n.wrapping_add(1)],
    })?;
    document::commit()
}

/// Versucht eine Änderung (`begin`, `set`, `commit`) und beschreibt das Ergebnis.
fn schreibversuch() -> String {
    let r = document::begin("versuch", &[])
        .and_then(|()| document::set(&abschnitt("w")))
        .and_then(|()| document::commit());
    match r {
        Ok(()) => "ok".to_string(),
        Err(e) => e,
    }
}

fn abschnitt(text: &str) -> Section {
    Section {
        schema: 1,
        bytes: text.as_bytes().to_vec(),
    }
}

fn knoten(id: &str, parent: Option<&str>, commands: &[&str]) -> TreeNode {
    TreeNode {
        id: id.into(),
        parent: parent.map(Into::into),
        label: id.into(),
        icon: None,
        visible: Some(true),
        commands: commands.iter().map(|c| (*c).into()).collect(),
        tooltip: None,
    }
}

fn feld(id: &str, kind: FieldKind) -> Field {
    Field {
        id: id.into(),
        label_key: format!("b-{id}"),
        kind,
    }
}

fn eintraege(ids: &[&str]) -> Vec<OptionItem> {
    ids.iter()
        .map(|id| OptionItem {
            id: (*id).into(),
            label_key: format!("o-{id}"),
        })
        .collect()
}

/// Die Zeichenbefehle der Vorschau im Dialog `bausteine`: ein Quadrat aus vier Linien.
fn vorschau_bytes() -> Vec<u8> {
    let ecken = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let els: Vec<Element> = (0..4)
        .map(|i| Element {
            id: 0,
            style: Style {
                color: Color::Role(ColorRole::Foreground),
                width: 1.0,
                width_units: Units::Screen,
                dashed: false,
                fill: None,
            },
            geometry: Geometry::Line {
                a: ecken[i],
                b: ecken[(i + 1) % 4],
            },
        })
        .collect();
    bytes(&els)
}

/// Ein Dialog mit allen Feldarten und der Vorschau.
fn bausteine() -> Dialog {
    let zahl = |value, unit| {
        FieldKind::Number(NumberField {
            value,
            unit,
            formula: String::new(),
        })
    };
    let spalten = ["name", "wert"]
        .iter()
        .map(|id| Column {
            id: (*id).into(),
            label_key: format!("s-{id}"),
        })
        .collect();
    let zeilen = (0..20)
        .map(|i| Row {
            id: format!("r{i}"),
            cells: vec![format!("Teil {i}"), format!("{}", i * 5)],
        })
        .collect();
    Dialog {
        id: "bausteine".into(),
        title_key: "bausteine-titel".into(),
        fields: vec![
            feld("hinweis", FieldKind::Label),
            feld("name", FieldKind::Text(String::new())),
            feld("laenge", zahl(10.0, Unit::Length)),
            feld("winkel", zahl(45.0, Unit::Angle)),
            feld("anzahl", zahl(3.0, Unit::None)),
            feld("an", FieldKind::Toggle(true)),
            feld(
                "art",
                FieldKind::Choice((eintraege(&["a", "b"]), "a".into())),
            ),
            feld(
                "seite",
                FieldKind::Buttons((eintraege(&["l", "r"]), "l".into())),
            ),
            feld("vorschau", FieldKind::Preview((120, vorschau_bytes()))),
            feld("linie", FieldKind::Separator),
            feld("teile", FieldKind::Table((spalten, zeilen, None))),
            feld(
                "mehr",
                FieldKind::Group((
                    "g-mehr".into(),
                    true,
                    vec!["skizze".into(), "profil".into()],
                )),
            ),
            feld("skizze", FieldKind::Pick(PickKind::Sketch)),
            feld("profil", FieldKind::Pick(PickKind::Profile)),
        ],
    }
}

/// Kurzform eines Feldwerts für die Meldung.
fn wert(v: &FieldValue) -> String {
    match v {
        FieldValue::Text(t) => format!("text {t}"),
        FieldValue::Number((n, f)) => format!("number {n} \"{f}\""),
        FieldValue::Toggle(b) => format!("toggle {b}"),
        FieldValue::Choice(c) => format!("choice {c}"),
        FieldValue::Table(r) => format!("table {}", r.as_deref().unwrap_or("-")),
        FieldValue::Picked(Picked::None) => "picked none".into(),
        FieldValue::Picked(Picked::Sketch(s)) => format!("picked sketch {s}"),
        FieldValue::Picked(Picked::Body(b)) => format!("picked body {b}"),
        FieldValue::Picked(Picked::Profile((s, i, _key))) => {
            format!("picked profile {s} {i} ({})", profil_lesen(*s, *i))
        }
    }
}

/// Liest das gewählte Profil über `model.profiles` (Plug-ins Etappe 2, Task 9): Zahl der
/// Segmente außen und in den Löchern, oder der Fehler.
fn profil_lesen(sketch: u64, index: u32) -> String {
    match model::profiles(sketch) {
        Ok(alle) => match alle.get(index as usize) {
            Some(p) => {
                let loecher: usize = p.holes.iter().map(Vec::len).sum();
                format!("segmente {} + {loecher}", p.outer.len())
            }
            None => format!("kein Profil {index} von {}", alle.len()),
        },
        Err(e) => format!("fehler {e}"),
    }
}

/// Rechnet ungefähr `ms` Millisekunden (Monotonuhr des Plug-ins).
fn rechnen(ms: u64) {
    let start = std::time::Instant::now();
    let mut n: u64 = 0;
    while start.elapsed() < std::time::Duration::from_millis(ms) {
        n = std::hint::black_box(n.wrapping_add(1));
    }
}

impl Faelle {
    /// Die Anmeldung (`init`).
    fn anmelden(info: HostInfo) -> Result<Registration, String> {
        // Ein Absturz in `init` (Etappe 7, Stacktrace): die Sprache „x-init-absturz“ löst ihn aus.
        if info.language == "x-init-absturz" {
            absturz_trap();
        }
        if info.language == "x-riesen" {
            // 200 000 Befehle mit je 2 KiB Beschriftung (zusammen über 400 MiB) auf demselben Text.
            // Der Host muss sie vor dem Kopieren ablehnen (danach gäbe `post-return` den geteilten
            // Text mehrfach frei). Schon die Liste allein ist größer als die Grenze von `init`
            // (mit Plätzen und Einstellungsdialog rund 4 MiB).
            let text = &nullen()[..2 << 10];
            return Ok(Registration {
                commands: (0..200_000)
                    .map(|_| Command {
                        id: String::new(),
                        label_key: geteilt(text),
                        icon: None,
                        shortcut: None,
                        workspace: None,
                        places: vec![],
                    })
                    .collect(),
                workspaces: Vec::new(),
                settings: None,
            });
        }
        Ok(Registration {
            commands: BEFEHLE
                .iter()
                .map(|id| Command {
                    id: (*id).into(),
                    label_key: format!("{id}-befehl"),
                    icon: None,
                    shortcut: None,
                    workspace: None,
                    places: plaetze(id),
                })
                .chain(PRUEF_BEFEHLE.iter().chain(&PRUEF_FAELLE).map(|id| Command {
                    id: (*id).into(),
                    label_key: format!("{id}-befehl"),
                    icon: None,
                    shortcut: None,
                    workspace: Some("pruef".into()),
                    places: vec![],
                }))
                .collect(),
            workspaces: vec![Workspace {
                id: "pruef".into(),
                label_key: "pruef-arbeitsbereich".into(),
                icon: None,
                toolbar: vec![ToolbarGroup {
                    id: "pruefen".into(),
                    label_key: "pruef-gruppe".into(),
                    buttons: PRUEF_BEFEHLE.iter().map(|id| (*id).into()).collect(),
                    more: Vec::new(),
                }],
            }],
            settings: Some(einstellungsdialog()),
        })
    }
}

/// Der Einstellungsdialog: Gitterweite als Länge (Vorgabe 5 mm) und ein Name.
fn einstellungsdialog() -> Dialog {
    Dialog {
        id: "einstellungen".into(),
        title_key: "einstellungen-titel".into(),
        fields: vec![
            Field {
                id: "gitter".into(),
                label_key: "einstellung-gitter".into(),
                kind: FieldKind::Number(NumberField {
                    value: 5.0,
                    unit: Unit::Length,
                    formula: String::new(),
                }),
            },
            Field {
                id: "name".into(),
                label_key: "einstellung-name".into(),
                kind: FieldKind::Text(String::new()),
            },
        ],
    }
}

impl Faelle {
    /// Führt einen Befehl aus; `run-command` und `run-command-in` leiten beide hierher.
    fn ausfuehren(id: String) -> Result<(), String> {
        match id.as_str() {
            "platz-erstellen" | "platz-erstellen-2" | "platz-koerper" | "platz-pruefen"
            | "platz-unbekannt" | "platz-versteckt" | "status-ziel" => {
                ui::message(Level::Info, &format!("befehl {id}"));
                Ok(())
            }
            "endlos" => {
                // Absichtlich ohne Ende: die Laufzeit muss den Aufruf abbrechen.
                let mut n: u64 = 0;
                loop {
                    n = std::hint::black_box(n.wrapping_add(1));
                }
            }
            "speicher" => {
                // Wächst je 1 MB, bis die Speichergrenze zuschlägt.
                let mut blöcke: Vec<Vec<u8>> = Vec::new();
                loop {
                    blöcke.push(vec![1u8; 1 << 20]);
                    std::hint::black_box(&blöcke);
                }
            }
            "stueck-ziel" => {
                STUECK_ZIEL.store(true, Ordering::Relaxed);
                ui::choose_file(FileMode::Save, &[], "b.txt");
                Ok(())
            }
            "stueck-lesen" => {
                let h = GRIFF.load(Ordering::Relaxed);
                let groesse = files::size(h)?;
                let (mut pos, mut hash) = (0u64, FNV_START);
                loop {
                    let teil = files::read_at(h, pos, 1 << 20)?;
                    if teil.is_empty() {
                        break;
                    }
                    pos += teil.len() as u64;
                    hash = fnv(hash, &teil);
                }
                if pos != groesse {
                    return Err(format!("size {groesse} ≠ gelesen {pos}"));
                }
                ui::message(Level::Info, &format!("gelesen {pos} {hash:016x}"));
                Ok(())
            }
            "stueck-rand" => {
                let h = GRIFF.load(Ordering::Relaxed);
                let a = files::read_at(h, 8, 5)?;
                let b = files::read_at(h, 10, 5)?;
                ui::message(Level::Info, &format!("rand {} {}", a.len(), b.len()));
                Ok(())
            }
            n if n.starts_with("stueck-schreiben-") => {
                let n: usize = n["stueck-schreiben-".len()..]
                    .parse()
                    .map_err(|_| format!("ungültige Größe: {n}"))?;
                let h = GRIFF.load(Ordering::Relaxed);
                for i in 0..n {
                    let teil = muster((i as u64) << 20, 1 << 20);
                    if let Err(e) = files::append(h, &teil) {
                        files::abort(h);
                        return Err(e);
                    }
                }
                files::finish(h)?;
                ui::message(Level::Info, &format!("geschrieben {}", n << 20));
                Ok(())
            }
            "stueck-halb" => {
                let h = GRIFF.load(Ordering::Relaxed);
                files::append(h, b"teil1 ")?;
                files::append(h, b"teil2")?;
                ui::message(Level::Info, "halb ok");
                Ok(())
            }
            "stueck-fertig" => {
                files::finish(GRIFF.load(Ordering::Relaxed))?;
                ui::message(Level::Info, "fertig ok");
                Ok(())
            }
            "ordner-stuecke" => {
                let groesse = match folder::size("a.txt") {
                    Ok(n) => n.to_string(),
                    Err(e) => e,
                };
                let lesen = match folder::read_at("a.txt", 1, 3) {
                    Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                    Err(e) => e,
                };
                let anhaengen = kurz(folder::append("neu.txt", b"stueck"));
                let fertig = kurz(folder::finish("neu.txt"));
                folder::abort("neu.txt");
                ui::message(
                    Level::Info,
                    &format!(
                        "ordner-stuecke: size {groesse} | read {lesen} | append {anhaengen} | finish {fertig}"
                    ),
                );
                Ok(())
            }
            "ordner-teil-1" => {
                folder::append("teil.txt", b"teil1 ")?;
                ui::message(Level::Info, "teil ok");
                Ok(())
            }
            "ordner-teil-2" => {
                folder::append("teil.txt", b"teil2")?;
                folder::finish("teil.txt")?;
                ui::message(Level::Info, "teile fertig");
                Ok(())
            }
            "daten-schreiben" => {
                data::write(Area::Data, "sub/a.txt", b"daten bleiben")?;
                data::write(Area::Cache, "c.bin", &[7u8; 100])?;
                ui::message(Level::Info, "daten-schreiben ok");
                Ok(())
            }
            "daten-lesen" => {
                let text = match data::read(Area::Data, "sub/a.txt") {
                    Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                    Err(e) => e,
                };
                let namen = data::list(Area::Data, "").map_or_else(|e| e, |n| n.join(","));
                let cache = data::size(Area::Cache, "c.bin").map_or_else(|e| e, |n| n.to_string());
                ui::message(
                    Level::Info,
                    &format!("daten-lesen {text} | {namen} | cache {cache}"),
                );
                Ok(())
            }
            "daten-voll" => {
                // Schreibt 256-KiB-Dateien, bis der Platz (data-mb) nicht mehr reicht.
                // Puffer zur Laufzeit (ein Feld fester Größe landete im Paket).
                let block = vec![1u8; 256 << 10];
                let mut n = 0u32;
                let fehler = loop {
                    match data::write(Area::Data, &format!("voll/{n}.bin"), &block) {
                        Ok(()) => n += 1,
                        Err(e) => break e,
                    }
                    if n > 100_000 {
                        break "kein Ende".into();
                    }
                };
                let anhang = kurz(data::append(Area::Cache, "gross.bin", &vec![2u8; 1 << 20]));
                data::abort(Area::Cache, "gross.bin");
                ui::message(
                    Level::Info,
                    &format!(
                        "daten-voll {n} {fehler} | append {anhang} | usage {}",
                        data::usage()
                    ),
                );
                Ok(())
            }
            "daten-halb" => {
                data::append(Area::Data, "halb.txt", b"teil1 ")?;
                data::append(Area::Data, "halb.txt", b"teil2")?;
                ui::message(Level::Info, "daten-halb ok");
                Ok(())
            }
            n if n.starts_with("daten-ausbruch-") => {
                // Pfade, die aus dem Datenordner führen würden; `verweis` legt der Test als
                // Junction oder symbolischen Link nach draußen an.
                let pfad = match n {
                    "daten-ausbruch-1" => "../aussen.txt",
                    "daten-ausbruch-2" => "/aussen.txt",
                    "daten-ausbruch-3" => "C:/aussen.txt",
                    "daten-ausbruch-4" => r"\\?\C:\aussen.txt",
                    "daten-ausbruch-5" => "con",
                    _ => "verweis/aussen.txt",
                };
                let schreiben = kurz(data::write(Area::Data, pfad, b"raus"));
                let anhaengen = kurz(data::append(Area::Data, pfad, b"raus"));
                data::abort(Area::Data, pfad);
                let lesen = kurz(data::read(Area::Data, pfad));
                ui::message(
                    Level::Info,
                    &format!("{n}: write {schreiben} | append {anhaengen} | read {lesen}"),
                );
                Ok(())
            }
            "stand" => {
                // Meldet Kennung und Stand des aktiven Dokuments (`document.state`).
                let text = match document::state() {
                    Some(s) => format!("stand {} {} {}", s.doc, s.section, s.model),
                    None => "stand keins".to_string(),
                };
                ui::message(Level::Info, &text);
                Ok(())
            }
            "uhr" => {
                // Meldet die Wanduhr (WASI) in ganzen Sekunden seit 1970 und ob Bruchteile dabei sind.
                let d = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| e.to_string())?;
                ui::message(
                    Level::Info,
                    &format!("uhr {} {}", d.as_secs(), d.subsec_nanos()),
                );
                Ok(())
            }
            // `speicher-<mb>`: belegt so viele MiB (Befehle haben keine Argumente, darum steht die
            // Größe in der Kennung) und meldet danach `speicher-ok <mb>`.
            mb if mb.starts_with("speicher-") => {
                let n: usize = mb["speicher-".len()..]
                    .parse()
                    .map_err(|_| format!("ungültige Größe: {mb}"))?;
                let mut bloecke: Vec<Vec<u8>> = Vec::new();
                for _ in 0..n {
                    bloecke.push(vec![1u8; 1 << 20]);
                }
                std::hint::black_box(&bloecke);
                ui::message(Level::Info, &format!("speicher-ok {n}"));
                Ok(())
            }
            "schlafen" => {
                // Wartet praktisch ewig: die Wartezeit muss an der Frist scheitern, nicht den Aufruf blockieren.
                std::thread::sleep(std::time::Duration::from_secs(3600));
                Ok(())
            }
            "panik" => panic!("absichtlicher Absturz"),
            // Stacktrace und Panic-Hook (Etappe 7): eine Panik mit Meldung, eine mit 100 KiB Text
            // (zwei Bytes je Zeichen) und ein Trap ohne Panik.
            "absturz-panik" => panic!("absichtlich: Panik für den Panic-Hook"),
            "absturz-panik-gross" => panic!("{}", "ä".repeat(50 * 1024)),
            "absturz-trap" => absturz_trap(),
            "fehler" => Err("absichtlich".to_string()),
            "transaktion" => {
                document::begin("schritt", &[])?;
                document::set(&abschnitt("a"))?;
                document::set(&abschnitt("b"))?;
                document::commit()
            }
            "leer-commit" => {
                document::begin("leer", &[])?;
                document::commit()
            }
            "offen" => {
                // Ohne `commit`: das Programm rollt nach dem Aufruf zurück.
                document::begin("offen", &[])?;
                document::set(&abschnitt("x"))
            }
            "offen-panik" => {
                document::begin("panik", &[])?;
                document::set(&abschnitt("y"))?;
                panic!("Absturz mit offener Transaktion")
            }
            "ohne-begin" => document::set(&abschnitt("z")),
            // Schritt-Text mit Werten (0.5): „Rechteck 3 verschieben“.
            "schritt-wert" => {
                document::begin("schritt-zug", &[("n".into(), "3".into())])?;
                document::set(&abschnitt("w"))?;
                document::commit()
            }
            // Langer Schritt (0.5) über mehrere Aufrufe: beginnen, setzen, beenden, verwerfen.
            "lang-beginn" => document::begin_long("schritt-zug", &[("n".into(), "1".into())]),
            "lang-setzen-a" => document::set(&abschnitt("a")),
            "lang-setzen-b" => document::set(&abschnitt("b")),
            "lang-ende" => document::commit(),
            "lang-weg" => {
                document::rollback();
                Ok(())
            }
            "baum-plus" => plus(),
            "baum-gross" => {
                GROSS.store(true, Ordering::Relaxed);
                Ok(())
            }
            "baum-tooltip" => {
                BAUM_TOOLTIP.store(true, Ordering::Relaxed);
                Ok(())
            }
            "riesenbaum" => {
                RIESE.store(true, Ordering::Relaxed);
                Ok(())
            }
            "riesenbaum-an" => {
                RIESE_AN.store(true, Ordering::Relaxed);
                Ok(())
            }
            "riesenliste" => {
                let d = riesenliste();
                roh::ui::open_dialog(&d)
            }
            "riesentext" => {
                roh::log::write(Level::Info, nullen());
                roh::ui::message(Level::Info, nullen());
                Ok(())
            }
            "riesen-bytes" => {
                let bytes = nullen().as_bytes();
                // SAFETY: wie `geteilt`; der Abschnitt wird nie freigegeben.
                let s = ManuallyDrop::new(Section {
                    schema: 1,
                    bytes: unsafe {
                        Vec::from_raw_parts(bytes.as_ptr().cast_mut(), bytes.len(), bytes.len())
                    },
                });
                let a = roh::files::write(1, bytes).is_err();
                let b = roh::document::set(&s).is_err();
                let c = roh::folder::write("a.bin", bytes).is_err();
                if a && b && c {
                    Ok(())
                } else {
                    Err("angenommen".into())
                }
            }
            "riesenfilter" => {
                // Ein Filter mit 2 Mio. Endungen auf demselben Text.
                let endung = &nullen()[..16];
                let filter = ManuallyDrop::new(vec![FileFilter {
                    label_key: "text-dateien".into(),
                    extensions: (0..2_000_000).map(|_| geteilt(endung)).collect(),
                }]);
                roh::ui::choose_file(FileMode::Open, &filter, "a.txt");
                Ok(())
            }
            "zwei-gb-text" => {
                // Eine Länge von 2³¹ − 1 Bytes an einer gültigen Adresse (mehr erlaubt `str` auf
                // wasm32 nicht); der Host muss sie ablehnen, ohne zu kopieren.
                let start = nullen().as_ptr();
                // SAFETY: nur Zeiger und Länge gehen an den Host; das Plug-in liest den Text nie.
                let text = unsafe {
                    std::str::from_utf8_unchecked(std::slice::from_raw_parts(start, (1 << 31) - 1))
                };
                roh::ui::message(Level::Info, text);
                Ok(())
            }
            "riesenfehler" => Err(nullen().to_string()),
            "modell" => {
                let skizzen = model::sketches()?;
                let mut profile = 0;
                for s in &skizzen {
                    profile += model::profiles(s.id)?.len();
                }
                let namen: Vec<&str> = skizzen.iter().map(|s| s.name.as_str()).collect();
                ui::message(
                    Level::Info,
                    &format!(
                        "skizzen: {}, {}, profile: {profile}",
                        skizzen.len(),
                        namen.join(" ")
                    ),
                );
                Ok(())
            }
            "modell-recht" => {
                rights::request(Right::ModelRead);
                Ok(())
            }
            "datei" => {
                MELDEN.store(true, Ordering::Relaxed);
                ui::choose_file(
                    FileMode::Open,
                    &[FileFilter {
                        label_key: "text-dateien".into(),
                        extensions: vec!["txt".into()],
                    }],
                    "a.txt",
                );
                Ok(())
            }
            "fremder-griff" => files::read(7).map(|_| ()),
            "speichern" => {
                SPEICHERN.store(true, Ordering::Relaxed);
                ui::choose_file(
                    FileMode::Save,
                    &[FileFilter {
                        label_key: "text-dateien".into(),
                        extensions: vec!["txt".into()],
                    }],
                    "b.txt",
                );
                Ok(())
            }
            "griff-eins" => {
                let bytes = files::read(1)?;
                ui::message(Level::Info, &format!("datei 1: {} Bytes", bytes.len()));
                Ok(())
            }
            "ordner-recht" => {
                MELDEN.store(true, Ordering::Relaxed);
                rights::request(Right::FsFolder);
                Ok(())
            }
            "ordner-lesen" => {
                let namen = folder::list("")?;
                let bytes = folder::read("a.txt")?;
                ui::message(
                    Level::Info,
                    &format!("ordner: {} a.txt: {} Bytes", namen.join(","), bytes.len()),
                );
                Ok(())
            }
            "ordner-schreiben" => {
                folder::write("neu.txt", b"neu")?;
                ui::message(Level::Info, "geschrieben");
                Ok(())
            }
            "ordner-ausbruch" => folder::read("../geheim.txt").map(|_| ()),
            "ordner-verweis" => {
                let lesen = kurz(folder::read("verweis/geheim.txt"));
                let liste = kurz(folder::list("verweis"));
                let schreiben = kurz(folder::write("verweis/neu.txt", b"x"));
                ui::message(
                    Level::Info,
                    &format!("verweis: {lesen} | {liste} | {schreiben}"),
                );
                Ok(())
            }
            "baum-schreibt" => {
                BAUM_SCHREIBT.store(true, Ordering::Relaxed);
                Ok(())
            }
            "dienst-last" => {
                DIENST_LAST.store(true, Ordering::Relaxed);
                for _ in 0..3 {
                    rights::request(Right::ModelWrite);
                }
                Ok(())
            }
            "netz" => net::get("https://example.org/").map(|_| ()),
            "recht" => {
                rights::request(Right::Net);
                Ok(())
            }
            "dauerlast" => {
                // Drei Anfragen (ein nicht deklariertes Recht: sofort abgelehnt); jede Antwort
                // erzeugt in `on-result` neue Arbeit.
                DAUERLAST.store(true, Ordering::Relaxed);
                for _ in 0..3 {
                    rights::request(Right::FsFolder);
                }
                Ok(())
            }
            "socket" => {
                // Ein Socket darf es nicht geben: der Versuch muss scheitern.
                match std::net::TcpStream::connect("127.0.0.1:47613") {
                    Ok(_) => Ok(()),
                    Err(e) => Err(format!("socket: {e}")),
                }
            }
            "bausteine" => ui::open_dialog(&bausteine()),
            // Derselbe Dialog noch einmal, die Vorschau mit nur zwei Linien.
            "vorschau-zwei" => {
                let mut d = bausteine();
                for f in &mut d.fields {
                    if let FieldKind::Preview((_, b)) = &mut f.kind {
                        let mut els = read_elements(b, 100).unwrap_or_default();
                        els.truncate(2);
                        *b = bytes(&els);
                    }
                }
                ui::open_dialog(&d)
            }
            "langsam-dialog" => ui::open_dialog(&Dialog {
                id: "langsam".into(),
                title_key: "langsam-titel".into(),
                fields: vec![],
            }),
            "umgebung" => {
                let variablen = std::env::vars().count();
                let ordner = match std::fs::read_dir("/") {
                    Ok(_) => "ok",
                    Err(_) => "Fehler",
                };
                let zeit = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(u64::MAX);
                ui::message(
                    Level::Info,
                    &format!("{variablen} Variablen, Ordner: {ordner}, Zeit: {zeit}"),
                );
                Ok(())
            }
            "status-knopf" => {
                // Erfolg mit Argument, 2 s sichtbar, Knopf „Rückgängig“ → `status-ziel`.
                ui::status(&Status {
                    level: StatusLevel::Success,
                    text_key: "status-fertig".into(),
                    args: vec![("n".into(), "3".into())],
                    expires: 2,
                    button: Some(StatusButton {
                        label_key: "status-rueck".into(),
                        command: "status-ziel".into(),
                    }),
                });
                Ok(())
            }
            "status-viele" => {
                // 60 Meldungen in einem Aufruf: alle in den Verlauf, die letzte in die Zeile.
                for n in 1..=60 {
                    ui::status(&Status {
                        level: StatusLevel::Info,
                        text_key: "status-nr".into(),
                        args: vec![("n".into(), n.to_string())],
                        expires: 0,
                        button: None,
                    });
                }
                Ok(())
            }
            "fortschritt" => {
                ui::progress("a", "fortschritt-text", Some(0.5));
                Ok(())
            }
            "fortschritt-fertig" => {
                ui::progress_done("a");
                Ok(())
            }
            "fortschritt-grenzen" => {
                // NaN ist unbestimmt, 7 wird 1; ein zu langer Schlüssel kommt nicht an.
                ui::progress("nan", "fortschritt-text", Some(f32::NAN));
                ui::progress("hoch", "fortschritt-text", Some(7.0));
                let lang = "x".repeat(5000);
                ui::progress(&lang, "fortschritt-text", None);
                ui::status(&Status {
                    level: StatusLevel::Warning,
                    text_key: lang,
                    args: vec![],
                    expires: 0,
                    button: None,
                });
                Ok(())
            }
            "einstellung-lesen" => {
                ui::message(
                    Level::Info,
                    &format!("einstellung {:?}", settings::get("gitter")),
                );
                Ok(())
            }
            "ablage-schreiben" => {
                if let Err(e) = clipboard::write_text("hallo") {
                    ui::message(Level::Error, &format!("ablage-fehler {e}"));
                }
                Ok(())
            }
            "ablage-riesig" => {
                // 2 MiB: über der Grenze von `clipboard.write-text` (1 MiB), kommt nicht an.
                if let Err(e) = clipboard::write_text(&"x".repeat(2 << 20)) {
                    ui::message(Level::Error, &format!("ablage-fehler {e}"));
                }
                Ok(())
            }
            "status-riesig" => {
                // Ein Argument über der Grenze von `i18n.text` (1 MiB): kommt nicht an.
                ui::status(&Status {
                    level: StatusLevel::Info,
                    text_key: "status-nr".into(),
                    args: vec![("n".into(), "x".repeat(2 << 20))],
                    expires: 0,
                    button: None,
                });
                Ok(())
            }
            fl if fl.starts_with("fl-") || fl == "menue-endlos-an" || fl == "tooltip-neu" => {
                flaeche(fl)
            }
            _ => Err(format!("unbekannter Befehl: {id}")),
        }
    }
}

impl Plugin for Faelle {
    fn init(&mut self, info: HostInfo) -> Result<Registration, String> {
        ablage_versuch();
        ui::message(
            Level::Info,
            &umgebung_text(
                "start",
                info.theme,
                info.unit,
                &info.decimal,
                &info.language,
            ),
        );
        Faelle::anmelden(info)
    }

    fn on_document(&mut self, e: DocumentEvent) {
        let name = match e {
            DocumentEvent::Opened => "opened",
            DocumentEvent::Switched => "switched",
            DocumentEvent::ChangedByUndo => "changed-by-undo",
            DocumentEvent::Closed => "closed",
            // Ein langer Schritt wurde vom Programm verworfen.
            DocumentEvent::StepCancelled => "abbruch",
            DocumentEvent::Recovered => "recovered",
        };
        ui::message(
            Level::Info,
            &format!("dokument {name}, schreiben: {}", schreibversuch()),
        );
    }

    fn section_upgrade(&mut self, old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        if old_schema == 0 {
            return Err("Schema 0 kenne ich nicht".into());
        }
        if old_schema == 9 {
            return Ok(schreibversuch().into_bytes());
        }
        Ok([format!("v{old_schema}:").into_bytes(), bytes].concat())
    }

    fn tree(&mut self) -> Vec<TreeNode> {
        if GROSS.load(Ordering::Relaxed) {
            return (0..10_000)
                .map(|i| knoten(&format!("g{i}"), None, &[]))
                .collect();
        }
        if ZAEHLER.load(Ordering::Relaxed) {
            // Der Baum hängt vom Abschnitt ab: ohne Abschnitt kein Knoten.
            let Some(s) = document::get() else {
                return Vec::new();
            };
            let n = s.bytes.first().copied().unwrap_or(0);
            let mut z = knoten("z", None, &["baum-plus", "gibt-es-nicht"]);
            z.label = format!("Zähler {n}");
            z.visible = Some(ZAEHLER_SICHTBAR.load(Ordering::Relaxed));
            let mut kind = knoten("z-kind", Some("z"), &[]);
            kind.label = "Kind".into();
            kind.visible = None;
            return vec![z, kind];
        }
        if BAUM_SCHREIBT.load(Ordering::Relaxed) {
            let text = schreibversuch();
            let datei = files::write(7, b"x").err().unwrap_or_default();
            let mut a = knoten("schreiben", None, &[]);
            a.label = text;
            let mut b = knoten("datei", None, &[]);
            b.label = datei;
            return vec![a, b];
        }
        if RIESE_AN.load(Ordering::Relaxed) {
            return (0..200_000)
                .map(|_| TreeNode {
                    id: String::new(),
                    parent: None,
                    label: String::new(),
                    icon: None,
                    visible: None,
                    commands: Vec::new(),
                    tooltip: None,
                })
                .collect();
        }
        if RIESE.load(Ordering::Relaxed) {
            return (0..10_001)
                .map(|i| knoten(&format!("k{i}"), None, &[]))
                .collect();
        }
        if BAUM_TOOLTIP.load(Ordering::Relaxed) {
            let mut a = knoten("knoten-a", None, &[]);
            a.tooltip = Some("Knoten A".into());
            return vec![a];
        }
        vec![
            knoten("wurzel", None, &["umbenennen"]),
            knoten("kind", Some("wurzel"), &[]),
        ]
    }

    fn on_tree(&mut self, node: String, e: TreeEvent) {
        if node == "lesen" {
            // Drei Lesezugriffe; ihre Zeit im Programm zählt nicht zur Frist.
            let n = (0..3).filter(|_| document::get().is_some()).count();
            ui::message(Level::Info, &format!("gelesen: {n}"));
            return;
        }
        if node == "lesen-schleife" {
            // Teure Dienste in einer Schleife: die Gutschrift endet an der Obergrenze.
            for _ in 0..1000 {
                std::hint::black_box(document::get());
            }
            return;
        }
        if node == "offen-endlos" {
            let _ = document::begin("endlos", &[]);
            let _ = document::set(&abschnitt("e"));
            let mut n: u64 = 0;
            loop {
                n = std::hint::black_box(n.wrapping_add(1));
            }
        }
        if node == "schreiben" {
            ui::message(Level::Info, &format!("schreiben: {}", schreibversuch()));
            return;
        }
        if node == "z" {
            match &e {
                TreeEvent::SetVisible(b) => ZAEHLER_SICHTBAR.store(*b, Ordering::Relaxed),
                TreeEvent::Command(c) if c == "baum-plus" => {
                    let r = plus();
                    ui::message(Level::Info, &format!("plus: {r:?}"));
                    return;
                }
                _ => {}
            }
        }
        let was = match e {
            TreeEvent::Select => "select".to_string(),
            TreeEvent::SetVisible(b) => format!("visible {b}"),
            TreeEvent::Command(c) => format!("command {c}"),
        };
        ui::message(Level::Info, &format!("baum {node}: {was}"));
    }

    fn on_model(&mut self, changed: Vec<u64>) {
        ui::message(
            Level::Info,
            &format!("modell {changed:?}, schreiben: {}", schreibversuch()),
        );
    }

    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<(), String> {
        if id == "bearbeiten" {
            if matches!(event, DialogEvent::Ok(_)) {
                document::begin("", &[])?;
                bodies::replace(
                    EDIT_KOERPER.load(Ordering::Relaxed),
                    &quader(8.0),
                    &eigenschaften_voll("Deckel"),
                    b"dialog",
                )?;
                document::commit()?;
                ui::message(Level::Info, "bearbeitet");
            } else if matches!(event, DialogEvent::Cancel) {
                ui::message(Level::Info, "abgebrochen");
            }
            return Ok(());
        }
        if id == "bausteine" {
            let text = match &event {
                DialogEvent::Changed((f, v)) => format!("changed {f}: {}", wert(v)),
                DialogEvent::Ok(all) => {
                    let teile: Vec<String> = all
                        .iter()
                        .map(|(f, v)| format!("{f}: {}", wert(v)))
                        .collect();
                    format!("ok {}", teile.join(", "))
                }
                DialogEvent::Cancel => "cancel".into(),
            };
            ui::message(Level::Info, &text);
            return Ok(());
        }
        if id == "ablage" {
            // Ein Dialog ist ein Nutzeraufruf: `ok` darf die Zwischenablage beschreiben.
            if matches!(event, DialogEvent::Ok(_))
                && let Err(e) = clipboard::write_text("dialog")
            {
                ui::message(Level::Error, &format!("ablage-fehler {e}"));
            }
            return Ok(());
        }
        if id == "langsam" {
            // Absichtlich ohne Ende: ein Oberflächenaufruf hat nur 200 ms.
            let mut n: u64 = 0;
            loop {
                n = std::hint::black_box(n.wrapping_add(1));
            }
        }
        Ok(())
    }

    fn on_result(&mut self, _id: u64, result: RequestResult) {
        ERGEBNISSE.fetch_add(1, Ordering::Relaxed);
        if let RequestResult::File(h) = result {
            GRIFF.store(h, Ordering::Relaxed);
            if STUECK_ZIEL.swap(false, Ordering::Relaxed) {
                ui::message(Level::Info, &format!("ziel {h}"));
                return;
            }
        }
        if SPEICHERN.load(Ordering::Relaxed)
            && let RequestResult::File(h) = result
        {
            let text = match files::write(h, b"gespeichert") {
                Ok(()) => format!("gespeichert {h}: ok"),
                Err(e) => format!("gespeichert {h}: {e}"),
            };
            ui::message(Level::Info, &text);
            return;
        }
        if MELDEN.load(Ordering::Relaxed) {
            let text = match result {
                RequestResult::Granted => "ergebnis: granted".to_string(),
                RequestResult::Denied => "ergebnis: denied".to_string(),
                RequestResult::File(h) => match files::read(h) {
                    Ok(bytes) => format!("datei {h}: {} Bytes", bytes.len()),
                    Err(e) => format!("datei {h}: {e}"),
                },
                RequestResult::Cancelled => "ergebnis: cancelled".to_string(),
                RequestResult::Http(_) => "ergebnis: http".to_string(),
                RequestResult::Failed(e) => format!("ergebnis: failed {e}"),
            };
            ui::message(Level::Info, &text);
            return;
        }
        if DIENST_LAST.load(Ordering::Relaxed) {
            // Kaum Rechenzeit, aber ein langsamer Dienst: zählt nicht zum Zustell-Budget.
            std::hint::black_box(document::get());
            rights::request(Right::ModelWrite);
            return;
        }
        if DAUERLAST.load(Ordering::Relaxed) {
            rechnen(100);
            rights::request(Right::FsFolder);
        }
    }

    fn on_shutdown(&mut self) {
        // Nach `vertrag` Fall 11 hinterlässt das Ende eine Datei im Datenordner (Beweis, dass
        // das Programm `on-shutdown` ruft); sonst nichts, damit andere Tests ihren Ordner sehen.
        if BEENDEN.load(Ordering::Relaxed) {
            let _ = data::write(Area::Data, "vertrag/beendet.txt", b"beendet");
        }
    }

    fn on_canvas(&mut self, workspace: String, e: CanvasEvent) -> Result<(), String> {
        if FL_ENDLOS.load(Ordering::Relaxed) {
            // Absichtlich ohne Ende: die Frist der Oberfläche muss greifen.
            let mut n: u64 = 0;
            loop {
                n = std::hint::black_box(n.wrapping_add(1));
            }
        }
        if FL_LANGSAM.load(Ordering::Relaxed) {
            rechnen(10);
        }
        let ws = workspace.as_str();
        match e {
            // Kein Nutzeraufruf: schreiben darf es hier nicht (meldet „ablage-verboten“).
            CanvasEvent::WorkspaceActivated | CanvasEvent::WorkspaceDeactivated => {
                ablage_versuch();
                Ok(())
            }
            CanvasEvent::PointerDown(p) => {
                let pos = [p.pos.0, p.pos.1];
                if FL_FEHLER.swap(false, Ordering::Relaxed) {
                    document::begin("fehler", &[])?;
                    document::set(&abschnitt("fehler"))?;
                    panic!("Absturz mitten im Werkzeug");
                }
                if FL_WERKZEUG.load(Ordering::Relaxed) > 0 {
                    return werkzeug_klick(ws, pos);
                }
                // Ohne Werkzeug: ein Echo am Zeiger.
                canvas::upsert(
                    ws,
                    "echo",
                    &bytes(&[linie(pos, [pos[0] + 1.0, pos[1] + 1.0])]),
                )
            }
            // Eine Bewegung links vom Ursprung probiert die Zwischenablage (Bewegung ist kein
            // Nutzeraufruf: „ablage-verboten“).
            CanvasEvent::PointerMove(p) if p.pos.0 < 0.0 => {
                ablage_versuch();
                Ok(())
            }
            CanvasEvent::PointerMove(p) if FL_WERKZEUG.load(Ordering::Relaxed) == 2 => {
                // Die Vorschau ist immer genau die eine Linie zum Zeiger.
                canvas::clear_layer(ws, "vorschau")?;
                let e = linie(werkzeug_start(), [p.pos.0, p.pos.1]);
                canvas::upsert(ws, "vorschau", &bytes(&[e]))
            }
            CanvasEvent::ToolEnded(end) => {
                FL_WERKZEUG.store(0, Ordering::Relaxed);
                canvas::clear_layer(ws, "vorschau")?;
                let schreiben = if end == ToolEnd::Cancelled {
                    // Abgebrochen darf nichts übernommen werden: der Host lehnt ab.
                    schreibversuch()
                } else {
                    // Sonst darf das Plug-in sein Ergebnis schreiben; nur prüfen, nichts ändern.
                    document::begin("probe", &[]).map_or_else(
                        |e| e,
                        |()| {
                            document::rollback();
                            "ok".to_string()
                        },
                    )
                };
                let grund = match end {
                    ToolEnd::Escape => "escape",
                    ToolEnd::Context => "context",
                    ToolEnd::Switched => "switched",
                    ToolEnd::Cancelled => "cancelled",
                };
                ui::message(
                    Level::Info,
                    &format!("flaeche werkzeug-ende {grund}, schreiben: {schreiben}"),
                );
                Ok(())
            }
            // Was das Programm ohne Werkzeug meldet: als Nachricht, damit Tests es sehen.
            CanvasEvent::Escape => {
                ui::message(Level::Info, "flaeche escape");
                Ok(())
            }
            CanvasEvent::Context(_) => {
                ui::message(Level::Info, "flaeche context");
                Ok(())
            }
            CanvasEvent::DragFinished((ids, dx, dy)) => gezogen(&ids, dx, dy),
            CanvasEvent::SelectionChanged(ids) => {
                ablage_versuch();
                ui::message(Level::Info, &format!("flaeche auswahl {ids:?}"));
                Ok(())
            }
            CanvasEvent::Key(k) => {
                ui::message(Level::Info, &format!("flaeche key:{}", k.key));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn workspace_tree(&mut self, _workspace: String) -> Vec<TreeNode> {
        let ids = FL_ELEMENTE.lock().map(|v| v.clone()).unwrap_or_default();
        ids.iter()
            .map(|id| knoten(&format!("e{id}"), None, &[]))
            .collect()
    }

    fn on_workspace_tree(&mut self, _workspace: String, node: String, _e: TreeEvent) {
        ui::message(Level::Info, &format!("knoten {node}"));
    }

    // Befehle, Kontextmenü, Tooltip, Einstellungen, Umgebung, Zwischenablage.

    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<(), String> {
        if id == "job" {
            return job_starten(ctx.target.unwrap_or(0));
        }
        if id == "koerper" {
            return koerper_fall(ctx.target.unwrap_or(0));
        }
        if id == "vertrag" {
            return vertrag_fall(ctx.target.unwrap_or(0));
        }
        if id == "kontext" || id == "platz-koerper" {
            // Meldet, womit der Befehl aufgerufen wurde (Arbeitsbereich und Ziel).
            ui::message(
                Level::Info,
                &format!("kontext {:?} {:?}", ctx.workspace, ctx.target),
            );
            return Ok(());
        }
        Faelle::ausfuehren(id)
    }

    /// Kontextmenü der Fläche `pruef`: ohne Treffer (`ids` leer) keines; mit Element 99 ein riesiges
    /// (1000 Einträge, Ebenen 0 bis 5); sonst ein Befehl, eine Trennlinie und ein Untermenü mit
    /// dem Befehl `kontext`. Nach `menue-endlos-an` ohne Ende.
    fn context_menu(&mut self, workspace: String, _at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem> {
        ablage_versuch();
        if MENUE_ENDLOS.load(Ordering::Relaxed) {
            // Absichtlich ohne Ende: die Frist der Oberfläche muss greifen.
            let mut n: u64 = 0;
            loop {
                n = std::hint::black_box(n.wrapping_add(1));
            }
        }
        if workspace != "pruef" || ids.is_empty() {
            return vec![];
        }
        let item = |level: u8, kind: MenuKind| MenuItem { level, kind };
        if ids.contains(&99) {
            return (0..1000u32)
                .map(|i| {
                    let level = (i % 6) as u8;
                    item(level, MenuKind::Command("fl-zeichnen".into()))
                })
                .collect();
        }
        vec![
            item(0, MenuKind::Command("fl-zeichnen".into())),
            item(0, MenuKind::Separator),
            item(0, MenuKind::Submenu("menue-ebene".into())),
            item(1, MenuKind::Command("kontext".into())),
        ]
    }

    /// Tooltip der Fläche `pruef`: Element 1 nennt sein Maß (nach `tooltip-neu` ein anderes),
    /// Element 2 einen Text von 2 KiB, Element 4 einen Job-Start im lesenden Aufruf, Element 5
    /// die Reihenfolge der Prüfungen von `job.start`; sonst keiner.
    fn tooltip(&mut self, workspace: String, id: u64) -> Option<String> {
        ablage_versuch();
        if workspace != "pruef" {
            return None;
        }
        match id {
            1 if TOOLTIP_NEU.load(Ordering::Relaxed) => Some("Maß 20 × 5".into()),
            1 => Some("Maß 10 × 5".into()),
            2 => Some("x".repeat(2048)),
            // Ein lesender Aufruf darf keinen Job starten.
            4 => Some(format!(
                "job {}",
                kurz(job::start("echo", b"", "job-text", &[], Watch::None))
            )),
            // Reihenfolge der Prüfungen von `job.start`: Art, Eingabe und Text vor
            // „darf nur lesen“ (Final-Review M2; der Test-Host prüft gleich).
            5 => {
                let gross = vec![0u8; (64 << 20) + 1];
                let lang = "k".repeat(257);
                Some(format!(
                    "{} | {} | {}",
                    kurz(job::start(&lang, &gross, "job-text", &[], Watch::None)),
                    kurz(job::start("echo", &gross, &lang, &[], Watch::None)),
                    kurz(job::start("echo", b"", &lang, &[], Watch::None))
                ))
            }
            // Ein Dienst mit Schleife, der die Frist des Aufrufs selbst prüft (Restpunkte Task 2,
            // E2-018): `data.usage` ist im Test-Host langsam.
            6 => Some(format!("usage {}", data::usage())),
            _ => None,
        }
    }

    fn on_settings(&mut self, changed: Vec<String>) {
        // Zuerst der Schreibversuch: die Statuszeile zeigt die jüngste Meldung.
        ablage_versuch();
        ui::message(Level::Info, &format!("einstellungen {changed:?}"));
    }

    fn on_environment(&mut self, e: Environment) {
        // Zuerst der Schreibversuch und der Text in der Sprache der Umgebung (der Wechsel muss
        // `i18n.text` erreichen); die Meldung mit der Umgebung kommt zuletzt (die Statuszeile
        // zeigt die jüngste).
        ablage_versuch();
        ui::message(
            Level::Info,
            &format!("sprachtext {}", i18n::text("umgebung-befehl", &[])),
        );
        ui::message(
            Level::Info,
            &umgebung_text("umgebung", e.theme, e.unit, &e.decimal, &e.language),
        );
    }

    /// Meldet Art und Kennung des Ziels und den Text.
    fn on_paste(&mut self, target: ClipTarget, text: String) -> Result<(), String> {
        let (art, id) = ziel(&target);
        ui::message(Level::Info, &format!("eingefuegt {art} {id} {text}"));
        Ok(())
    }

    fn on_copy(&mut self, _target: ClipTarget) -> Result<(), String> {
        clipboard::write_text("kopiert")
    }

    fn on_cut(&mut self, _target: ClipTarget) -> Result<(), String> {
        ui::message(Level::Info, "ausgeschnitten");
        Ok(())
    }

    // Hintergrund-Aufgaben (0.5): läuft in einer eigenen Instanz (eigener Speicher, kein `init`).
    fn run_job(&mut self, kind: String, input: Vec<u8>) -> Result<Vec<u8>, String> {
        job_rechnen(&kind, input)
    }

    fn on_job(&mut self, id: JobId, outcome: JobOutcome) {
        job_schreiben(id, &outcome);
        let text = match outcome {
            JobOutcome::Done(b) => {
                let t = String::from_utf8_lossy(&b[..b.len().min(200)]).into_owned();
                format!("done {t}")
            }
            JobOutcome::Failed(e) => format!("failed {e}"),
            JobOutcome::Cancelled => "cancelled".into(),
            JobOutcome::Crashed(e) => format!("crashed {e}"),
            JobOutcome::Stale => "stale".into(),
        };
        ui::message(Level::Info, &format!("job {id} {text}"));
    }

    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<(), String> {
        ui::message(Level::Info, &format!("bearbeiten {body} {}", params.len()));
        if params == b"verbund" {
            // Verbund bearbeiten: größerer Block, dieselben Schlüssel (die Rollen bleiben).
            document::begin("", &[])?;
            let neu = verbund_block(50.0, 5.0);
            if let Err(e) =
                roh::bodies::replace_compound(body, &neu, &eigenschaften("Verbund"), b"verbund")
            {
                document::rollback();
                return Err(e);
            }
            document::commit()?;
            ui::message(Level::Info, &format!("verbund-ersetzt {body}"));
            return Ok(());
        }
        if params == b"dialog" {
            // Bearbeiten mit Dialog: „OK“ ersetzt den Körper (ohne Beschriftung des Schritts),
            // „Abbrechen“ hinterlässt nichts.
            EDIT_KOERPER.store(body, Ordering::Relaxed);
            return ui::open_dialog(&Dialog {
                id: "bearbeiten".into(),
                title_key: "bearbeiten-titel".into(),
                fields: vec![],
            });
        }
        Ok(())
    }
}

planora_plugin::export!(Faelle);
