//! Texte des Test-Hosts und die Sprachdateien des Plug-ins.
//!
//! **Eigene Texte** (Meldungen des Test-Hosts, Text nach einer festen Kennung): eine kleine
//! Tabelle Deutsch/Englisch nach der Systemsprache (`PLANORA_LANG`, sonst die Sprache des
//! Systems, sonst Englisch). Tests vergleichen nur die Kennungen vor „: “, nie diese Texte.
//!
//! **Texte des Plug-ins** (`i18n.text`): Fluent-Dateien je Sprache, die der Test mit
//! `TestHost::with_texts` setzt. Gesucht wird wie im Programm erst in der Sprache, dann nur mit
//! dem Sprachteil (`de-AT` → `de`), dann in `en`, zuletzt gibt es den Schlüssel selbst zurück;
//! eingesetzte Werte stehen ohne Isolationszeichen. Der Test-Host versteht die Teile von Fluent,
//! die Plug-ins brauchen (siehe `NOT_EMULATED`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Die eigenen Texte: Schlüssel, Deutsch, Englisch. Platzhalter `{name}`.
const TABELLE: &[(&str, &str, &str)] = &[
    (
        "ausserhalb",
        "planora_plugin::{name}: kein Aufruf des TestHost läuft (Importe gehen nur während TestHost::start, run_command, dialog_event, …)",
        "planora_plugin::{name}: no TestHost call is running (imports work only during TestHost::start, run_command, dialog_event, …)",
    ),
    (
        "verschachtelt",
        "TestHost: in diesem Faden läuft schon ein Aufruf eines TestHost",
        "TestHost: a TestHost call is already running on this thread",
    ),
    (
        "nicht-gestartet",
        "TestHost: das Plug-in ist nicht gestartet (erst TestHost::start)",
        "TestHost: the plug-in is not started (call TestHost::start first)",
    ),
    (
        "schon-gestartet",
        "TestHost: das Plug-in ist schon gestartet",
        "TestHost: the plug-in is already started",
    ),
    (
        "endlos",
        "TestHost: mehr als {max} Ergebnisse nacheinander zugestellt – fragt das Plug-in endlos?",
        "TestHost: more than {max} results delivered in a row – does the plug-in ask forever?",
    ),
    (
        "dialog-fehlt",
        "TestHost: kein offener Dialog „{id}“",
        "TestHost: no open dialog “{id}”",
    ),
    (
        "feld-fehlt",
        "TestHost: der Dialog „{dialog}“ hat kein Feld „{field}“",
        "TestHost: dialog “{dialog}” has no field “{field}”",
    ),
    (
        "feld-art",
        "TestHost: der Wert passt nicht zur Art des Felds „{field}“",
        "TestHost: the value does not fit the kind of field “{field}”",
    ),
    (
        "wahl-recht",
        "TestHost: im Modell wählen geht nur mit dem Recht model-read (TestHost::grant)",
        "TestHost: picking in the model needs the right model-read (TestHost::grant)",
    ),
    (
        "befehl-fehlt",
        "TestHost: das Plug-in hat keinen Befehl „{id}“ angemeldet",
        "TestHost: the plug-in registered no command “{id}”",
    ),
    (
        "arbeitsbereich-fehlt",
        "TestHost: das Plug-in hat keinen Arbeitsbereich „{id}“ angemeldet",
        "TestHost: the plug-in registered no workspace “{id}”",
    ),
    (
        "baum-grenze",
        "Der Baum des Plug-ins überschreitet eine Grenze (Knoten, Befehle oder Textlänge)",
        "The plug-in tree exceeds a limit (nodes, commands or text length)",
    ),
    (
        "knoten-fehlt",
        "TestHost: der Baum hat keinen Knoten „{id}“",
        "TestHost: the tree has no node “{id}”",
    ),
    (
        "knoten-befehl",
        "TestHost: der Knoten „{id}“ hat keinen Befehl „{command}“",
        "TestHost: node “{id}” has no command “{command}”",
    ),
    (
        "recht-fehlt",
        "Das Recht „{right}“ ist nicht erteilt",
        "The right “{right}” is not granted",
    ),
    (
        // Wie `plugin-service-unavailable` des Programms.
        "dienst-fehlt",
        "In dieser Programmversion nicht verfügbar.",
        "Not available in this version of the program.",
    ),
    (
        "nur-lesen",
        "Dieser Aufruf darf nur lesen",
        "This call may only read",
    ),
    (
        "kein-dokument",
        "Kein Dokument offen",
        "No document is open",
    ),
    ("kein-schritt", "Kein Schritt offen", "No step is open"),
    (
        "dokument-gewechselt",
        "Das Dokument wurde gewechselt oder geschlossen; nichts wurde geändert",
        "The document was switched or closed; nothing was changed",
    ),
    ("zu-gross", "Mehr als {max} Bytes", "More than {max} bytes"),
    ("pfad", "Ungültiger Pfad „{path}“", "Invalid path “{path}”"),
    ("datei", "Dateifehler: {error}", "File error: {error}"),
    (
        "griff",
        "Unbekannte Datei (der Griff stammt aus keinem Datei-Dialog)",
        "Unknown file (the handle does not come from a file dialog)",
    ),
    (
        "datei-dialog-offen",
        "Ein Datei-Dialog ist schon offen",
        "A file dialog is already open",
    ),
    (
        "lese-bereich",
        "Der Bereich liegt hinter dem Ende der Datei",
        "The range lies past the end of the file",
    ),
    (
        "zwischenablage-nein",
        "Die Zwischenablage geht nur in Aufrufen, die der Nutzer auslöst",
        "The clipboard works only in calls the user triggers",
    ),
    (
        "dialog-gross",
        "Der Dialog ist größer als {max} Bytes",
        "The dialog is larger than {max} bytes",
    ),
    (
        "url-lang",
        "Die Adresse ist länger als {max} Bytes",
        "The address is longer than {max} bytes",
    ),
    ("url-https", "Nur https-Adressen", "Only https addresses"),
    (
        "einstellung-lang",
        "TestHost: der Wert der Einstellung „{key}“ ist länger als {max} Bytes",
        "TestHost: the value of setting “{key}” is longer than {max} bytes",
    ),
    (
        "zu-viele-eintraege",
        "Der Ordner hat zu viele Einträge (höchstens {max})",
        "The folder has too many entries (at most {max})",
    ),
    (
        "befehlstext-lang",
        "Ein Text eines Befehls ist zu lang (höchstens {max} Bytes)",
        "A text of a command is too long (at most {max} bytes)",
    ),
    (
        "einstellungen-gross",
        "TestHost: die Einstellungen sind zu groß (höchstens {count} Werte, zusammen {total} Bytes)",
        "TestHost: the settings are too large (at most {count} values, {total} bytes in total)",
    ),
    (
        "job-ignoriert",
        "{call} im Job {job}: {code}",
        "{call} in job {job}: {code}",
    ),
    (
        "ergebnis-gross",
        "Das Ergebnis des Plug-ins ist größer als {max} MiB",
        "The result of the plug-in is larger than {max} MiB",
    ),
    (
        "daten-gross",
        "Die Daten sind zu groß (höchstens {max} MiB)",
        "The data is too large (at most {max} MiB)",
    ),
    (
        "keine-skizze",
        "Keine Skizze mit der Kennung {id} im aktiven Dokument",
        "No sketch with id {id} in the active document",
    ),
    (
        // Wie `plugin-model-cancelled` des Programms.
        "abgebrochen",
        "Die Rechnung wurde abgebrochen, weil der Aufruf zu lange dauert.",
        "The calculation was cancelled because the call took too long.",
    ),
    (
        "abstand-fehlt",
        "den Abstand von {a} und {b} bildet der Test-Host nicht nach (TestHost::set_distance)",
        "the test host does not emulate the distance of {a} and {b} (TestHost::set_distance)",
    ),
    (
        "ueberschneidung-fehlt",
        "die Überschneidung von {a} und {b} bildet der Test-Host nicht nach (TestHost::set_interference)",
        "the test host does not emulate the interference of {a} and {b} (TestHost::set_interference)",
    ),
    (
        "netz-kein-volumen",
        "Ein Netz-Körper hat kein Volumen; die Überschneidung lässt sich nicht berechnen",
        "A mesh body has no volume; the interference cannot be computed",
    ),
    (
        "koerper-zu-lang",
        "{what} ist zu lang (höchstens {max} Zeichen)",
        "{what} is too long (at most {max} characters)",
    ),
    ("koerper-name", "Der Name", "The name"),
    ("koerper-ordner", "Der Ordner", "The folder"),
    ("koerper-bemerkung", "Die Bemerkung", "The note"),
    (
        "koerper-name-leer",
        "Der Name des Körpers ist leer",
        "The name of the body is empty",
    ),
    (
        "koerper-punkte",
        "Das Profil hat zu viele Punkte (höchstens {max})",
        "The profile has too many points (at most {max})",
    ),
    (
        "koerper-ebene",
        "Die Ebene ist ungültig: x-Richtung und Normale müssen senkrecht zueinander stehen und dürfen nicht die Länge 0 haben",
        "The plane is invalid: x direction and normal must be perpendicular and must not have length 0",
    ),
    (
        "koerper-tiefe",
        "Die Dicke {depth} ist ungültig, sie muss endlich und größer als null sein",
        "The thickness {depth} is invalid, it must be finite and greater than zero",
    ),
    (
        "koerper-winkel",
        "Der Drehwinkel {angle} ist ungültig, er muss größer als 0 und höchstens 360 Grad sein",
        "The revolve angle {angle} is invalid, it must be greater than 0 and at most 360 degrees",
    ),
    (
        "koerper-achse",
        "Die Drehachse ist zu kurz oder ungültig",
        "The revolve axis is too short or invalid",
    ),
    (
        "koerper-loch",
        "Drehen eines Profils mit Löchern kann PlanoraCAD noch nicht",
        "PlanoraCAD cannot revolve a profile with holes yet",
    ),
    (
        "koerper-teilweise",
        "Drehen um weniger als 360 Grad kann PlanoraCAD noch nicht",
        "PlanoraCAD cannot revolve by less than 360 degrees yet",
    ),
    (
        "lage-nan",
        "Die Lage des Körpers enthält Zahlen, die nicht endlich sind oder keine Drehung ergeben",
        "The placement of the body contains numbers that are not finite or give no rotation",
    ),
    (
        "lage-skala",
        "Die Lage des Körpers darf nicht skalieren (nur Drehung und Verschiebung)",
        "The placement of the body must not scale (only rotation and translation)",
    ),
    (
        "lage-scherung",
        "Die Lage des Körpers darf nicht scheren (nur Drehung und Verschiebung)",
        "The placement of the body must not shear (only rotation and translation)",
    ),
    (
        "lage-spiegel",
        "Die Lage des Körpers darf nicht spiegeln (nur Drehung und Verschiebung)",
        "The placement of the body must not mirror (only rotation and translation)",
    ),
    (
        "test-kein-dokument",
        "TestHost: kein Dokument offen (TestHost::document_event)",
        "TestHost: no document is open (TestHost::document_event)",
    ),
    (
        "koerper-fehlt",
        "TestHost: kein Körper {id} im Dokument",
        "TestHost: no body {id} in the document",
    ),
    (
        "koerper-fremd",
        "TestHost: der Körper {id} gehört nicht dem Plug-in",
        "TestHost: body {id} does not belong to the plug-in",
    ),
    (
        "skizze-fehlt",
        "TestHost: keine Skizze {id} im Dokument",
        "TestHost: no sketch {id} in the document",
    ),
    (
        "tabelle-gross",
        "Die Tabelle im Dialog ist zu groß (höchstens {rows} Zeilen und {columns} Spalten)",
        "The table in the dialog is too large (at most {rows} rows and {columns} columns)",
    ),
    (
        "auswahl-viele",
        "Eine Auswahl im Dialog hat zu viele Einträge (höchstens {max})",
        "A choice in the dialog has too many entries (at most {max})",
    ),
    (
        "vorschau-falsch",
        "Die Vorschau „{id}“ braucht eine Höhe von 1 bis {max} und gültige Zeichenbefehle",
        "The preview “{id}” needs a height from 1 to {max} and valid draw commands",
    ),
    (
        "gruppe-falsch",
        "Die Gruppe nennt das Feld „{id}“, das es nicht gibt, das eine Gruppe ist oder schon in einer Gruppe steht",
        "The group names the field “{id}”, which does not exist, is a group or is already in a group",
    ),
    (
        "felder-viele",
        "Der Dialog hat zu viele Felder (höchstens {max})",
        "The dialog has too many fields (at most {max})",
    ),
    (
        "dialogtext-lang",
        "Ein Text im Dialog ist zu lang (höchstens {max} Bytes)",
        "A text in the dialog is too long (at most {max} bytes)",
    ),
    (
        "feld-ohne-kennung",
        "Ein Feld des Dialogs hat keine Kennung",
        "A field of the dialog has no ID",
    ),
    (
        "feld-doppelt",
        "Die Feld-Kennung „{id}“ kommt im Dialog doppelt vor",
        "The field ID “{id}” appears twice in the dialog",
    ),
    (
        "datei-dialog-falsch",
        "Der Datei-Dialog hat zu viele oder zu lange Filter (höchstens {max})",
        "The file dialog has too many or too long filters (at most {max})",
    ),
    (
        "befehle-viele",
        "Das Plug-in meldet zu viele Befehle an (höchstens {max})",
        "The plug-in registers too many commands (at most {max})",
    ),
    (
        "arbeitsbereiche-viele",
        "Das Plug-in meldet zu viele Arbeitsbereiche an (höchstens {max})",
        "The plug-in registers too many workspaces (at most {max})",
    ),
    (
        "plaetze-viele",
        "Ein Befehl nennt zu viele Plätze oder einen zu langen Platz (höchstens {max} Plätze)",
        "A command names too many places or a place that is too long (at most {max} places)",
    ),
    (
        "hidden-gemischt",
        "Ein Befehl nennt den Platz „hidden“ zusammen mit einem anderen Platz; „hidden“ muss allein stehen",
        "A command names the place \"hidden\" together with another place; \"hidden\" must stand alone",
    ),
    (
        "arbeitsbereich-falsch",
        "Arbeitsbereich „{id}“ ist ungültig: {reason}",
        "Workspace \"{id}\" is invalid: {reason}",
    ),
    (
        "arbeitsbereich-kennung",
        "Die Kennung muss aus Kleinbuchstaben, Ziffern und Bindestrichen bestehen und darf nicht leer sein",
        "The id must consist of lowercase letters, digits and hyphens and must not be empty",
    ),
    (
        "arbeitsbereich-doppelt",
        "Die Kennung kommt mehrfach vor",
        "The id appears more than once",
    ),
    (
        "arbeitsbereich-gruppen",
        "Zu viele Gruppen in der Werkzeugleiste (höchstens {max})",
        "Too many toolbar groups (at most {max})",
    ),
    (
        "arbeitsbereich-knoepfe",
        "Zu viele Knöpfe in einer Gruppe (höchstens {max})",
        "Too many buttons in a group (at most {max})",
    ),
    (
        "knopf-unbekannt",
        "Der Knopf „{command}“ nennt keinen angemeldeten Befehl",
        "The button \"{command}\" names no registered command",
    ),
    (
        "knopf-fremd",
        "Der Befehl „{command}“ gehört zu einem anderen Arbeitsbereich",
        "The command \"{command}\" belongs to another workspace",
    ),
    (
        "befehl-bereich-unbekannt",
        "Der Befehl „{command}“ nennt einen Arbeitsbereich, den das Plug-in nicht anmeldet",
        "The command \"{command}\" names a workspace the plug-in does not register",
    ),
    (
        "einstellungsdialog-falsch",
        "Der Einstellungsdialog des Plug-ins ist ungültig: höchstens {max} Felder, Kennungen höchstens {len} Bytes, keine Vorschau und kein „Im Modell wählen“",
        "The plug-in's settings dialog is invalid: at most {max} fields, IDs at most {len} bytes, no preview and no “select in model”",
    ),
    (
        "netz-viele",
        "Zu viele gleichzeitige Anfragen (höchstens {max})",
        "Too many simultaneous requests (at most {max})",
    ),
    (
        "anhang-belegt",
        "An diese Datei schreibt gerade ein anderer Teil des Plug-ins (Hauptinstanz oder ein anderer Job)",
        "Another part of the plug-in (the main instance or another job) is currently writing to this file",
    ),
    (
        "einfuegen-gross",
        "TestHost: der Text ist länger als {max} Bytes; das Programm schickt ihn nicht",
        "TestHost: the text is longer than {max} bytes; the program does not send it",
    ),
    (
        "zeichendaten",
        "Ungültige Zeichenbefehle: {error}",
        "Invalid drawing commands: {error}",
    ),
    (
        "arbeitsbereich-unbekannt",
        "Der Arbeitsbereich „{workspace}“ ist nicht angemeldet",
        "The workspace “{workspace}” is not registered",
    ),
    (
        "zu-viele-ebenen",
        "Zu viele Ebenen (höchstens {max})",
        "Too many layers (at most {max})",
    ),
    (
        "raster",
        "Die Rasterweite muss eine Zahl größer als 0 sein",
        "The grid spacing must be a number greater than 0",
    ),
    (
        "kennung-doppelt",
        "Die Kennung {id} gehört schon einem Element in einer anderen Ebene",
        "The id {id} already belongs to an element in another layer",
    ),
    (
        "zu-viele-elemente",
        "Zu viele Elemente in der Zeichenfläche (höchstens {max})",
        "Too many elements on the canvas (at most {max})",
    ),
    (
        "menue-gekuerzt",
        "Das Kontextmenü wurde gekürzt (höchstens {max} Einträge, Tiefe {depth})",
        "The context menu was cut (at most {max} items, depth {depth})",
    ),
    (
        "koerper-segment",
        "Ein Segment des Profils ist ungültig (Radius, Punkte oder leere Schleife)",
        "A segment of the profile is invalid (radius, points or empty loop)",
    ),
    (
        "koerper-luecke",
        "Zwischen zwei Segmenten des Profils ist eine Lücke",
        "There is a gap between two segments of the profile",
    ),
    (
        "koerper-offen",
        "Die Kontur des Profils ist nicht geschlossen",
        "The contour of the profile is not closed",
    ),
    (
        "koerper-bereich",
        "Eine Zahl der Bauanleitung liegt außerhalb des erlaubten Bereichs",
        "A number of the build recipe is outside the allowed range",
    ),
    (
        "netz-leer",
        "Das Netz enthält keine Dreiecke",
        "The mesh contains no triangles",
    ),
    (
        "netz-drei",
        "Die Zahl der Punktnummern ist kein Vielfaches von drei",
        "The number of point indices is not a multiple of three",
    ),
    (
        "netz-punkt-fehlt",
        "Ein Dreieck verweist auf einen Punkt, den es nicht gibt",
        "A triangle refers to a point that does not exist",
    ),
    (
        "netz-nicht-endlich",
        "Das Netz enthält eine Zahl, die zu groß oder keine gültige Zahl ist",
        "The mesh contains a number that is too large or not a valid number",
    ),
    (
        "netz-ausserhalb",
        "Der Netz-Körper liegt außerhalb des darstellbaren Bereichs",
        "The mesh body lies outside the representable range",
    ),
    (
        "koerper-ausserhalb",
        "Der Körper liegt außerhalb des darstellbaren Bereichs",
        "The body lies outside the representable range",
    ),
    (
        "zwischenablage-gross",
        "Der Text für die Zwischenablage ist zu groß (höchstens 1 MiB)",
        "The text for the clipboard is too large (1 MiB at most)",
    ),
    (
        "verbund-schritt",
        "Schritt {step} ({key}): {reason}",
        "Step {step} ({key}): {reason}",
    ),
    (
        "verbund-erst-nicht-neu",
        "Der erste Schritt muss ein Formteil mit „new“ sein",
        "The first step must be a shape with \"new\"",
    ),
    (
        "verbund-spaeter-neu",
        "Nur der erste Schritt darf „new“ sein",
        "Only the first step may be \"new\"",
    ),
    (
        "verbund-erst-verrunden",
        "Verrunden oder Fase darf nicht der erste Schritt sein",
        "A fillet or chamfer cannot be the first step",
    ),
    (
        "verbund-schluessel",
        "Der Schlüssel muss 1 bis {max} Zeichen aus a–z, 0–9, „-“ und „_“ haben",
        "The key must have 1 to {max} characters from a-z, 0-9, \"-\" and \"_\"",
    ),
    (
        "verbund-doppelt",
        "Der Schlüssel kommt im Körper schon vor",
        "The key is already used in this body",
    ),
    (
        "verbund-zu-viele-schritte",
        "Die Anleitung hat mehr als {max} Schritte",
        "The recipe has more than {max} steps",
    ),
    (
        "verbund-zu-viele-kopien",
        "Die Anleitung hat mehr als {max} Kopien",
        "The recipe has more than {max} copies",
    ),
    (
        "verbund-zu-viele-kanten",
        "Der Schritt wählt mehr als {max} Kanten",
        "The step picks more than {max} edges",
    ),
    (
        "verbund-verjuengung",
        "Der Verjüngungswinkel {angle} ist ungültig, er muss betragsmäßig kleiner als {max} Grad sein",
        "The taper angle {angle} is invalid, its magnitude must be less than {max} degrees",
    ),
    (
        "verbund-groesse",
        "Die Größe {size} ist ungültig, sie muss endlich und größer als 1e-6 mm sein",
        "The size {size} is invalid, it must be finite and greater than 1e-6 mm",
    ),
    (
        "verbund-dicke",
        "Die Dicke {depth} ist ungültig, sie muss endlich und größer als 1e-6 mm sein",
        "The depth {depth} is invalid, it must be finite and greater than 1e-6 mm",
    ),
    (
        "verbund-kopien",
        "Die Kopien sind ungültig (Anzahl mindestens 1, Abstände endlich und größer als null, Lagen endlich)",
        "The copies are invalid (count at least 1, spacings finite and greater than zero, positions finite)",
    ),
    (
        "verbund-achse",
        "Die Drehachse ist zu kurz oder ungültig",
        "The axis of revolution is too short or invalid",
    ),
    (
        "verbund-leer",
        "Die Anleitung hat keine Schritte",
        "The recipe has no steps",
    ),
    (
        "verbund-keine-kante",
        "keine Kante gefunden",
        "no edge found",
    ),
    (
        "verbund-zerfaellt",
        "Der Körper zerfällt nach diesem Schritt in mehrere Teile",
        "The body falls apart into several pieces after this step",
    ),
    (
        "verbund-verschwindet",
        "Nach diesem Schritt bleibt kein Körper übrig",
        "No body is left after this step",
    ),
    (
        "verbund-boolesch",
        "Die Boolesche Verknüpfung ist gescheitert: {reason}",
        "The Boolean operation failed: {reason}",
    ),
    (
        "verbund-verjuengung-gross",
        "Verjüngung zu groß",
        "Taper too large",
    ),
    (
        "verbund-abgebrochen",
        "Der Bau wurde abgebrochen",
        "The build was cancelled",
    ),
];

/// Spricht der Test-Host Deutsch? `PLANORA_LANG`, sonst die Systemsprache; einmal je Lauf.
fn deutsch() -> bool {
    static DEUTSCH: OnceLock<bool> = OnceLock::new();
    *DEUTSCH.get_or_init(|| {
        let lang = std::env::var("PLANORA_LANG")
            .ok()
            .filter(|l| !l.is_empty())
            .or_else(sys_locale::get_locale)
            .unwrap_or_default();
        lang.get(..2).is_some_and(|l| l.eq_ignore_ascii_case("de"))
    })
}

/// Der Fehler eines fehlenden Programmdienstes: `service-unavailable` mit dem Text des Programms.
pub(crate) fn dienst_fehlt() -> String {
    crate::text::with_text(
        super::kennung("service-unavailable"),
        &t("dienst-fehlt", &[]),
    )
}

/// Der eigene Text zu `key` in der Systemsprache, Platzhalter `{name}` aus `args`.
pub(crate) fn t(key: &str, args: &[(&str, &str)]) -> String {
    let Some((_, de, en)) = TABELLE.iter().find(|(k, _, _)| *k == key) else {
        return key.to_string();
    };
    let mut text = if deutsch() { de } else { en }.to_string();
    for (name, wert) in args {
        text = text.replace(&format!("{{{name}}}"), wert);
    }
    text
}

/// Die Sprachdateien des Plug-ins: je Sprache die Nachrichten (und Terme, mit `-`).
#[derive(Default)]
pub(crate) struct PluginTexte {
    sprachen: BTreeMap<String, BTreeMap<String, String>>,
}

impl PluginTexte {
    /// Liest eine Fluent-Datei für `lang`; spätere Dateien derselben Sprache ergänzen sie, ein
    /// doppelter Schlüssel behält den ersten Wert (wie im Programm).
    pub(crate) fn add(&mut self, lang: &str, ftl: &str) {
        let ziel = self.sprachen.entry(lang.to_string()).or_default();
        for (k, v) in parse(ftl) {
            ziel.entry(k).or_insert(v);
        }
    }

    /// Der Text zu `key` (Sprache → Sprachteil → `en` → Schlüssel).
    pub(crate) fn text(&self, lang: &str, key: &str, args: &[(String, String)]) -> String {
        self.lookup(lang, key, args)
            .unwrap_or_else(|| key.to_string())
    }

    /// Wie [`Self::text`], aber `None`, wenn keine Sprache den Schlüssel kennt.
    pub(crate) fn lookup(
        &self,
        lang: &str,
        key: &str,
        args: &[(String, String)],
    ) -> Option<String> {
        let teil = lang.split(['-', '_']).next().unwrap_or(lang);
        [lang, teil, "en"].into_iter().find_map(|l| {
            let msgs = self.sprachen.get(l)?;
            let muster = msgs.get(key)?;
            Some(format(muster, msgs, args, 0))
        })
    }
}

/// Zerlegt eine Fluent-Datei in Schlüssel und rohes Muster. Kommentare, leere Zeilen und
/// Attribute (`.name = …`) fallen weg; Folgezeilen (eingerückt) gehören zum Muster.
fn parse(ftl: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut in_attribut = false;
    for zeile in ftl.lines() {
        let zeile = zeile.strip_suffix('\r').unwrap_or(zeile);
        if zeile.starts_with('#') {
            in_attribut = false;
            continue;
        }
        // Eine Zeile, die mit `}` beginnt, gehört auch ohne Einzug zum Muster (Ende einer Auswahl).
        let eingerueckt = zeile.starts_with([' ', '\t', '}']);
        if !eingerueckt && !zeile.is_empty() {
            in_attribut = false;
            if let Some((k, v)) = zeile.split_once('=') {
                let k = k.trim();
                let gueltig = !k.is_empty()
                    && k.trim_start_matches('-')
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if gueltig {
                    out.push((k.to_string(), vec![v.trim_start().to_string()]));
                    continue;
                }
            }
            // Unbrauchbare Zeile: beendet den laufenden Eintrag.
            out.push((String::new(), Vec::new()));
            continue;
        }
        let Some((_, zeilen)) = out.last_mut() else {
            continue;
        };
        if eingerueckt && zeile.trim_start().starts_with('.') {
            in_attribut = true;
            continue;
        }
        if !in_attribut {
            zeilen.push(zeile.to_string());
        }
    }
    out.into_iter()
        .filter(|(k, _)| !k.is_empty())
        .map(|(k, zeilen)| (k, muster(&zeilen)))
        .collect()
}

/// Fügt die Zeilen eines Musters zusammen: gemeinsame Einrückung der Folgezeilen weg, leere
/// Zeilen am Ende weg.
fn muster(zeilen: &[String]) -> String {
    let (erste, rest) = zeilen
        .split_first()
        .map_or(("", &[][..]), |(e, r)| (e.as_str(), r));
    let mut rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    while rest.last().is_some_and(|z| z.trim().is_empty()) {
        rest.pop();
    }
    let einzug = rest
        .iter()
        .filter(|z| !z.trim().is_empty() && !z.starts_with('}'))
        .map(|z| z.len() - z.trim_start().len())
        .min()
        .unwrap_or(0);
    let mut teile: Vec<String> = Vec::new();
    if !erste.trim().is_empty() {
        teile.push(erste.trim_end().to_string());
    }
    for z in rest {
        let z = if z.starts_with('}') {
            z
        } else {
            z.get(einzug..).unwrap_or("")
        };
        teile.push(z.trim_end().to_string());
    }
    teile.join("\n")
}

/// Setzt die Platzhalter eines Musters ein: `{ $wert }`, `{ "Text" }`, `{ nachricht }`,
/// `{ -term }` und die Auswahl `{ $n -> [a] … *[b] … }`.
fn format(
    muster: &str,
    msgs: &BTreeMap<String, String>,
    args: &[(String, String)],
    tiefe: u8,
) -> String {
    if tiefe > 8 {
        return String::new();
    }
    let mut out = String::new();
    let mut rest = muster;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(ende) = schliessend(&rest[start..]) else {
            out.push_str(&rest[start..]);
            return out;
        };
        let innen = &rest[start + 1..start + ende];
        out.push_str(&platzhalter(innen, msgs, args, tiefe));
        rest = &rest[start + ende + 1..];
    }
    out.push_str(rest);
    out
}

/// Die Stelle der schließenden Klammer zu `{` am Anfang von `s` (Klammern in Texten zählen mit).
fn schliessend(s: &str) -> Option<usize> {
    let mut tiefe = 0usize;
    let mut im_text = false;
    for (i, c) in s.char_indices() {
        match c {
            '"' => im_text = !im_text,
            '{' if !im_text => tiefe += 1,
            '}' if !im_text => {
                tiefe -= 1;
                if tiefe == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Der Wert eines einfachen Ausdrucks.
fn ausdruck(
    a: &str,
    msgs: &BTreeMap<String, String>,
    args: &[(String, String)],
    tiefe: u8,
) -> String {
    let a = a.trim();
    if let Some(name) = a.strip_prefix('$') {
        return args
            .iter()
            .find(|(n, _)| n == name)
            .map_or_else(|| format!("{{${name}}}"), |(_, v)| v.clone());
    }
    if let Some(text) = a.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return text.to_string();
    }
    match msgs.get(a) {
        Some(m) => format(m, msgs, args, tiefe + 1),
        None => format!("{{{a}}}"),
    }
}

/// Ein Platzhalter (der Text zwischen den Klammern).
fn platzhalter(
    innen: &str,
    msgs: &BTreeMap<String, String>,
    args: &[(String, String)],
    tiefe: u8,
) -> String {
    let Some((wahl, varianten)) = innen.split_once("->") else {
        return ausdruck(innen, msgs, args, tiefe);
    };
    let wert = ausdruck(wahl, msgs, args, tiefe);
    let varianten = varianten_lesen(varianten);
    let passt = varianten
        .iter()
        .find(|(k, _, _)| *k == wert)
        .or_else(|| varianten.iter().find(|(k, _, _)| *k == plural(&wert)))
        .or_else(|| varianten.iter().find(|(_, _, vorgabe)| *vorgabe));
    passt.map_or_else(String::new, |(_, m, _)| format(m, msgs, args, tiefe + 1))
}

/// Die Pluralform einer Zahl wie im Deutschen und Englischen (`one` nur bei genau 1).
fn plural(wert: &str) -> &'static str {
    if wert.trim() == "1" { "one" } else { "other" }
}

/// Die Varianten einer Auswahl: Schlüssel, Muster, Vorgabe (`*`).
fn varianten_lesen(s: &str) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    let mut rest = s;
    loop {
        let t = rest.trim_start();
        let vorgabe = t.starts_with('*');
        let t = t.trim_start_matches('*');
        let Some(t) = t.strip_prefix('[') else {
            break;
        };
        let Some(zu) = t.find(']') else {
            break;
        };
        let key = t[..zu].trim().to_string();
        let nach = &t[zu + 1..];
        // Das Muster endet vor der nächsten Variante (Zeilenanfang mit `[` oder `*[`), außerhalb
        // von Klammern.
        let mut ende = nach.len();
        let mut tiefe = 0usize;
        let mut zeilenanfang = false;
        for (i, c) in nach.char_indices() {
            match c {
                '{' => tiefe += 1,
                '}' => tiefe = tiefe.saturating_sub(1),
                '\n' => {
                    zeilenanfang = true;
                    continue;
                }
                ' ' | '\t' if zeilenanfang => continue,
                '[' | '*' if zeilenanfang && tiefe == 0 => {
                    ende = i;
                    break;
                }
                _ => {}
            }
            zeilenanfang = false;
        }
        out.push((key, nach[..ende].trim().to_string(), vorgabe));
        rest = &nach[ende..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(n: &str) -> Vec<(String, String)> {
        vec![("n".to_string(), n.to_string())]
    }

    #[test]
    fn einfache_nachricht_und_folgezeilen() {
        let mut t = PluginTexte::default();
        t.add(
            "de",
            "# Kommentar\na = Hallo { $n }\nb =\n    Zwei\n    Zeilen\n    .attr = weg\nc = { a }!\n",
        );
        assert_eq!(t.text("de", "a", &args("Welt")), "Hallo Welt");
        assert_eq!(t.text("de", "b", &[]), "Zwei\nZeilen");
        assert_eq!(t.text("de", "c", &args("Ann")), "Hallo Ann!");
        assert_eq!(t.text("de", "fehlt", &[]), "fehlt");
    }

    #[test]
    fn auswahl_und_terme() {
        let mut t = PluginTexte::default();
        t.add(
            "en",
            "-marke = Planora\nteile = { $n ->\n    [one] ein Teil\n   *[other] { $n } Teile\n}\nm = { -marke } { \"x\" }\n",
        );
        assert_eq!(t.text("en", "teile", &args("1")), "ein Teil");
        assert_eq!(t.text("en", "teile", &args("3")), "3 Teile");
        assert_eq!(t.text("en", "m", &[]), "Planora x");
    }

    #[test]
    fn eigene_texte_kennen_jeden_schluessel() {
        let mut schluessel = std::collections::BTreeSet::new();
        for (k, de, en) in TABELLE {
            assert!(!de.is_empty() && !en.is_empty(), "{k}");
            // Ein doppelter Schlüssel verdeckte den zweiten Text.
            assert!(schluessel.insert(*k), "doppelt: {k}");
        }
        assert!(t("dialog-fehlt", &[("id", "x")]).contains('x'));
    }
}
