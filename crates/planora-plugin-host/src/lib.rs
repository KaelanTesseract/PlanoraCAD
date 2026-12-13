//! Plug-in-Schnittstelle (WebAssembly): Paketformat, Manifest, Rechte, Laufzeit, Fundorte und der
//! [`PluginHost`], der alle Plug-ins des Programms verwaltet.
//!
//! Der Host ruft Plug-ins nur auf dem aufrufenden (Oberflächen-)Thread auf; nur Übersetzen und
//! `init` laufen je Plug-in in einem Hintergrund-Thread. Was ein Plug-in vom Programm will,
//! landet in einem Postfach und kommt über [`PluginHost::poll`] als [`HostEvent`] heraus. Kein
//! Aufruf des Plug-ins wartet und keiner ruft in das Plug-in zurück: Ergebnisse (Rechte, Netz)
//! gehen erst beim nächsten `poll` als `on-result` an das Plug-in.
//!
//! Ausnahme: Dokument, gewählte Dateien, Ordner und Modell fragt das Plug-in
//! synchron über die [`HostServices`] des Programms ab, aber nur während eines Aufrufs vom
//! Oberflächen-Thread aus (nicht in `init`). Die Dienste gehören dem `PluginHost`
//! ([`PluginHost::set_services`], geteilt als `Arc<Mutex<Box<dyn HostServices>>>`) und werden der
//! Instanz nur für die Dauer eines Aufrufs gereicht.
//!
//! Zweite Ausnahme (Vertrag 0.5): Hintergrund-Aufgaben laufen in eigenen Instanzen und Fäden
//! ([`jobs`]); ihr Fortschritt und Ende kommen über [`PluginHost::poll`] heraus, ihr Ergebnis stellt
//! das Programm mit [`PluginHost::deliver_job`] zu.

mod bindings;
pub mod canvas;
pub mod codes;
pub mod command_places;
pub mod data;
pub mod dev;
pub mod jobs;
pub mod places;
mod raw;
pub mod rights;
pub mod runtime;
pub mod services;
pub mod settings;
pub mod stuecke;
pub mod texts;

// Manifest, Paket und Lizenzliste liegen in der Paket-Crate (auch für `cargo-planora`); hier bleiben
// die alten Pfade `planora_plugin_host::manifest::…` erhalten.
// Die festen Kennungen stehen in `codes`; hier bleiben die alten Pfade.
pub use codes::{NO_TRANSACTION, PARAMS_TOO_LARGE, STEP_TOO_LARGE, TRANSACTION_OPEN, with_text};
pub use jobs::{FinishedJob, JobFiles, JobOutcome, JobStart};
pub use planora_plugin_package::{license_list, licenses, manifest, package};
pub use raw::MAX_DIALOG_BYTES;
pub use services::{DocState, HostServices};

use canvas::{CanvasCall, CanvasMode, CanvasStats};
use command_places::{CommandPlace, resolve_places};
use manifest::{Manifest, Right};
use places::{Found, Places};
use planora_i18n::tr;
use rights::{Answer, Grant, Pending, Requests, Rights, Source, check_net_url};
use runtime::{
    Area, CallKind, CanvasEvent, ClipTarget, Command, CommandContext, Dialog, DialogEvent,
    DocumentEvent, Engine, FieldKind, FieldValue, FileFilter, FileMode, HostCalls, HostInfo,
    Instance, Level, PluginError, Profile, Registration, RequestResult, Section, SketchInfo,
    StatusText, TreeEvent, TreeNode, Workspace,
};
use runtime::{BodyInfo, BodyProps, BodyRecipe, CompoundRecipe};
use services::{check_rel_path, check_size, check_tree, clip_tooltips, unavailable};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use texts::PluginTexts;

/// Nach so vielen Ausfällen in einer Sitzung bleibt ein Plug-in bis zum Programmneustart aus.
const MAX_FAILURES: u8 = 3;
/// Mehr Ereignisse oder Ergebnisse als das nimmt das Postfach einer Instanz zwischen zwei
/// Abholungen nicht an (ein Plug-in könnte sonst in einer Schleife den Speicher füllen).
const MAX_QUEUE: usize = 1024;
/// So viele Bytes (ungefähr: Texte, Dialoge, Adressen) nehmen die Ereignisse im Postfach einer
/// Instanz höchstens auf; was darüber hinausgeht, wird verworfen (einmal mit einem
/// Protokoll-Hinweis). Ergebnisse zählen nicht mit: Netz-Antworten sind schon durch [`MAX_NET`]
/// gleichzeitige Anfragen und die Größengrenze des Programms begrenzt, die übrigen sind klein.
const MAX_MAILBOX_BYTES: usize = 8 << 20;
/// Höchstens so viele Netzanfragen eines Plug-ins laufen gleichzeitig.
pub const MAX_NET: usize = 4;
/// Längster Text einer Meldung oder eines Protokolleintrags (Bytes); länger wird gekürzt.
pub const MAX_TEXT: usize = 4 << 10;
/// Höchste Länge eines Stacktrace-Texts ([`HostEvent::Trace`]) in Bytes.
const MAX_TRACE: usize = 16 << 10;
/// Höchstzahl der Felder eines Dialogs.
pub const MAX_FIELDS: usize = 200;
/// Längste Zeichenkette in einem Dialog (Kennungen, Schlüssel, Textwerte; Bytes).
pub const MAX_DIALOG_STRING: usize = 1 << 10;
/// Höchstzahl der Befehle, die ein Plug-in in `init` anmeldet.
pub const MAX_COMMANDS: usize = 100;
/// Längste Zeichenkette eines Befehls (Kennung, Schlüssel, Symbol, Kürzel; Bytes).
pub const MAX_COMMAND_STRING: usize = 256;
/// Größte Länge von `params` eines Plug-in-Körpers (1 MiB; das Programm liest sie nie).
pub const MAX_BODY_PARAMS: usize = 1 << 20;
/// Byte-Budget eines offenen Schritts für Körperdaten (256 MiB; wie
/// `plugin_bodies::MAX_STEP_BODY_BYTES` des Programms): Summe aus `params`, Netz (12 Bytes je
/// Punkt, 4 je Index), Profilpunkten (8 Bytes je Koordinate) und STEP-Text aller `insert` und
/// `replace` des Schritts, geprüft vor dem Kopieren (Ruling 21).
pub const MAX_STEP_BODY_BYTES: usize = 256 << 20;
/// Höchstens so viele Punkte je Profil einer Bauanleitung (wie `MAX_PROFILE_POINTS` des Programms:
/// Linie 2, Bogen 1, Polylinie je Punkt); gezählt vor dem Kopieren.
pub const MAX_RECIPE_POINTS: usize = 1_000_000;
/// Zeichen im Namen eines Plug-in-Körpers (wie `plugin_bodies::MAX_NAME_CHARS` des Programms).
pub const MAX_BODY_NAME_CHARS: usize = 200;
/// Zeichen im Ordnernamen eines Plug-in-Körpers (wie `plugin_bodies::MAX_FOLDER_CHARS`).
pub const MAX_BODY_FOLDER_CHARS: usize = 200;
/// Zeichen der Bemerkung eines Plug-in-Körpers (wie `plugin_bodies::MAX_NOTE_CHARS`).
pub const MAX_BODY_NOTE_CHARS: usize = 1000;

/// Die offene Transaktion einer Instanz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Transaction {
    /// Hat `set`/`remove` schon etwas geändert?
    changed: bool,
    /// Ein langer Schritt (`begin-long`): bleibt über das Ende des Aufrufs offen.
    long: bool,
    /// Bytes der Körperdaten, die der Schritt schon hält ([`MAX_STEP_BODY_BYTES`]).
    body_bytes: usize,
}

/// Höchstzahl der Einträge eines Kontextmenüs der Zeichenfläche (Vertrag 0.4, `context-menu`).
pub const MAX_MENU_ITEMS: usize = 64;
/// Höchste Tiefe eines Kontextmenüs: Ebenen `0..MAX_MENU_DEPTH` (Menü, Untermenü, Untermenü).
pub const MAX_MENU_DEPTH: u8 = 3;
/// Längster Tooltip eines Elements der Zeichenfläche (Bytes; Vertrag 0.4, `tooltip`); länger wird
/// gekürzt.
pub const MAX_TOOLTIP: usize = 1 << 10;
/// Höchstens so viele Bytes darf `clipboard.write-text` schreiben (1 MiB); mehr wird vor dem
/// Kopieren abgewiesen.
pub const MAX_CLIPBOARD: usize = 1 << 20;
/// Höchstzahl der Plätze eines Befehls (Vertrag 0.4, `command.places`).
pub const MAX_PLACES: usize = 8;
/// Höchstzahl der Arbeitsbereiche eines Plug-ins (Vertrag 0.3; geprüft in `check_registration`).
pub const MAX_WORKSPACES: usize = 8;
/// Höchstzahl der Gruppen in der Werkzeugleiste eines Arbeitsbereichs.
pub const MAX_TOOLBAR_GROUPS: usize = 16;
/// Höchstzahl der Knöpfe einer Gruppe (sichtbar plus unter „mehr“).
pub const MAX_GROUP_BUTTONS: usize = 32;
/// Höchstzahl der Zeilen einer Tabelle im Dialog.
pub const MAX_TABLE_ROWS: usize = 10_000;
/// Höchstzahl Zeichenelemente in einer Dialog-Vorschau.
pub const MAX_PREVIEW_ELEMENTS: usize = 100_000;
/// Größte Höhe einer Dialog-Vorschau in Bildschirmpunkten.
pub const MAX_PREVIEW_HEIGHT: u32 = 600;
/// Höchstzahl der Spalten einer Tabelle im Dialog.
pub const MAX_TABLE_COLUMNS: usize = 32;
/// Höchstzahl der Einträge einer Auswahl oder Knopfreihe im Dialog.
pub const MAX_OPTIONS: usize = 200;
/// Höchstzahl der Filter im Datei-Dialog und der Endungen je Filter.
pub const MAX_FILE_FILTERS: usize = 16;
/// Höchstzahl der Einträge, die `folder.list` zurückgibt.
pub const MAX_FOLDER_ENTRIES: usize = 10_000;
/// So viele Griffe aus dem Datei-Dialog merkt sich eine Instanz höchstens (die ältesten fallen).
pub const MAX_FILE_HANDLES: usize = 1024;
/// Zeit je Plug-in und [`PluginHost::poll`] für alle Zustellungen (`on-result`) zusammen.
const POLL_BUDGET: std::time::Duration = std::time::Duration::from_millis(200);
/// Höchstens so viele Zustellungen je Plug-in und `poll`.
const MAX_DELIVERIES_PER_POLL: usize = 16;
/// Reicht das Budget in so vielen Bildern hintereinander nicht, zählt das als Ausfall.
const MAX_OVERLOADED_POLLS: u8 = 3;

/// Ergebnis einer Anfrage, die das volle Postfach nicht mehr annimmt.
fn queue_full() -> String {
    tr!("plugin-queue-full")
}

/// Kürzt `text` auf höchstens [`MAX_TEXT`] Bytes (an einer Zeichengrenze, mit „…“ am Ende).
fn clip(text: &str) -> String {
    raw::clip_to(text, MAX_TEXT)
}

/// Ungefähre Größe eines Ereignisses im Postfach (Bytes).
fn event_size(e: &HostEvent) -> usize {
    const BASE: usize = 64;
    BASE + match e {
        HostEvent::Message { text, .. }
        | HostEvent::Log { text, .. }
        | HostEvent::Trace { text, .. } => text.len(),
        HostEvent::OpenDialog { dialog, .. } => {
            dialog.id.len()
                + dialog.title_key.len()
                + dialog
                    .fields
                    .iter()
                    .map(|f| {
                        let texte = field_strings(&f.kind);
                        BASE + f.id.len()
                            + f.label_key.len()
                            + texte.iter().map(|t| BASE + t.len()).sum::<usize>()
                    })
                    .sum::<usize>()
        }
        HostEvent::ChooseFile {
            filters, suggested, ..
        } => {
            suggested.len()
                + filters
                    .iter()
                    .map(|f| {
                        BASE + f.label_key.len()
                            + f.extensions.iter().map(|e| BASE + e.len()).sum::<usize>()
                    })
                    .sum::<usize>()
        }
        HostEvent::Status { status, .. } => {
            status.text.len()
                + status
                    .button
                    .as_ref()
                    .map_or(0, |(label, command)| label.len() + command.len())
        }
        HostEvent::Progress { key, label, .. } => key.len() + label.len(),
        HostEvent::JobProgress { label, .. } => label.len(),
        HostEvent::JobEnded { .. } => 0,
        HostEvent::ProgressDone { key, .. } => key.len(),
        HostEvent::ClipboardWrite { text, .. } => text.len(),
        HostEvent::CloseDialog { id, .. } => id.len(),
        HostEvent::Net { url, .. } => url.len(),
        HostEvent::Failed { reason, .. } => reason.len(),
        HostEvent::Ask { .. } | HostEvent::Changed => 0,
    }
}

/// Alle Zeichenketten in der Art eines Felds (Werte, Formeln, Einträge, Zellen, Gruppen).
fn field_strings(kind: &FieldKind) -> Vec<&str> {
    match kind {
        FieldKind::Text(t) => vec![t.as_str()],
        FieldKind::Number(n) => vec![n.formula.as_str()],
        FieldKind::Choice((options, selected)) | FieldKind::Buttons((options, selected)) => options
            .iter()
            .flat_map(|o| [o.id.as_str(), o.label_key.as_str()])
            .chain([selected.as_str()])
            .collect(),
        FieldKind::Table((columns, rows, selected)) => columns
            .iter()
            .flat_map(|c| [c.id.as_str(), c.label_key.as_str()])
            .chain(rows.iter().flat_map(|r| {
                std::iter::once(r.id.as_str()).chain(r.cells.iter().map(String::as_str))
            }))
            .chain(selected.as_deref())
            .collect(),
        FieldKind::Group((title_key, _, members)) => std::iter::once(title_key.as_str())
            .chain(members.iter().map(String::as_str))
            .collect(),
        FieldKind::Label
        | FieldKind::Toggle(_)
        | FieldKind::Separator
        | FieldKind::Pick(_)
        | FieldKind::Preview(_) => Vec::new(),
    }
}

/// Prüft Tabellen, Auswahlen, Vorschauen (Höhe `1..=600`, gültige Zeichenbefehle) und Gruppen eines Dialogs: höchstens [`MAX_TABLE_ROWS`] Zeilen,
/// [`MAX_TABLE_COLUMNS`] Spalten (keine Zeile mit mehr Zellen), [`MAX_OPTIONS`] Einträge; eine
/// Gruppe nennt nur vorhandene Felder, die keine Gruppen sind, und jedes Feld steht in höchstens
/// einer Gruppe.
fn check_dialog_parts(d: &Dialog) -> Result<(), String> {
    let ids: BTreeSet<&str> = d.fields.iter().map(|f| f.id.as_str()).collect();
    let groups: BTreeSet<&str> = d
        .fields
        .iter()
        .filter(|f| matches!(f.kind, FieldKind::Group(_)))
        .map(|f| f.id.as_str())
        .collect();
    let mut grouped = BTreeSet::new();
    for f in &d.fields {
        match &f.kind {
            FieldKind::Table((columns, rows, _)) => {
                if columns.len() > MAX_TABLE_COLUMNS
                    || rows.len() > MAX_TABLE_ROWS
                    || rows.iter().any(|r| r.cells.len() > columns.len())
                {
                    return Err(tr!(
                        "plugin-dialog-table-too-large",
                        rows = MAX_TABLE_ROWS.to_string(),
                        columns = MAX_TABLE_COLUMNS.to_string()
                    ));
                }
            }
            FieldKind::Choice((options, _)) | FieldKind::Buttons((options, _)) => {
                if options.len() > MAX_OPTIONS {
                    return Err(tr!(
                        "plugin-dialog-too-many-options",
                        max = MAX_OPTIONS.to_string()
                    ));
                }
            }
            FieldKind::Preview((height, bytes)) => {
                let ok = (1..=MAX_PREVIEW_HEIGHT).contains(height)
                    && planora_plugin_api::draw::read_elements(bytes, MAX_PREVIEW_ELEMENTS).is_ok();
                if !ok {
                    return Err(tr!(
                        "plugin-dialog-bad-preview",
                        id = f.id.as_str(),
                        max = MAX_PREVIEW_HEIGHT.to_string()
                    ));
                }
            }
            FieldKind::Group((_, _, members)) => {
                for m in members {
                    let ok = ids.contains(m.as_str())
                        && !groups.contains(m.as_str())
                        && grouped.insert(m.as_str());
                    if !ok {
                        return Err(tr!("plugin-dialog-bad-group", id = m.as_str()));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Prüft einen Dialog eines Plug-ins: höchstens [`MAX_FIELDS`] Felder, jede Zeichenkette
/// höchstens [`MAX_DIALOG_STRING`] Bytes, Feld-Kennungen nicht leer und nicht doppelt.
fn check_dialog(d: &Dialog) -> Result<(), String> {
    if d.fields.len() > MAX_FIELDS {
        return Err(tr!(
            "plugin-dialog-too-many-fields",
            max = MAX_FIELDS.to_string()
        ));
    }
    let too_long = [d.id.as_str(), d.title_key.as_str()]
        .into_iter()
        .chain(d.fields.iter().flat_map(|f| {
            [f.id.as_str(), f.label_key.as_str()]
                .into_iter()
                .chain(field_strings(&f.kind))
        }))
        .any(|s| s.len() > MAX_DIALOG_STRING);
    if too_long {
        return Err(tr!(
            "plugin-dialog-string-too-long",
            max = MAX_DIALOG_STRING.to_string()
        ));
    }
    let mut ids = BTreeSet::new();
    for f in &d.fields {
        if f.id.is_empty() {
            return Err(tr!("plugin-dialog-empty-field-id"));
        }
        if !ids.insert(f.id.as_str()) {
            return Err(tr!("plugin-dialog-duplicate-field-id", id = f.id.as_str()));
        }
    }
    check_dialog_parts(d)
}

/// Prüft die Filter des Datei-Dialogs: höchstens [`MAX_FILE_FILTERS`] Filter und Endungen je
/// Filter, Texte höchstens [`MAX_COMMAND_STRING`] Bytes, der Vorschlag höchstens
/// [`MAX_DIALOG_STRING`].
fn check_file_dialog(filters: &[FileFilter], suggested: &str) -> Result<(), String> {
    let too_many = filters.len() > MAX_FILE_FILTERS
        || filters
            .iter()
            .any(|f| f.extensions.len() > MAX_FILE_FILTERS);
    let too_long = suggested.len() > MAX_DIALOG_STRING
        || filters.iter().any(|f| {
            f.label_key.len() > MAX_COMMAND_STRING
                || f.extensions.iter().any(|e| e.len() > MAX_COMMAND_STRING)
        });
    if too_many || too_long {
        return Err(tr!(
            "plugin-file-dialog-bad",
            max = MAX_FILE_FILTERS.to_string()
        ));
    }
    Ok(())
}

/// Ist `id` eine gültige Kennung eines Arbeitsbereichs: nicht leer, nur `[a-z0-9-]`?
fn workspace_id_valid(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Der Fehler „Arbeitsbereich ungültig“ für `id` mit dem Grund `reason`.
fn workspace_invalid(id: &str, reason: String) -> PluginError {
    PluginError::Load(tr!(
        "plugin-workspace-invalid",
        id = id.to_string(),
        reason = reason
    ))
}

/// Der Stacktrace für [`HostEvent::Trace`]: eine Zeile je Rahmen, gekürzt auf [`MAX_TRACE`] Bytes
/// (an einer Zeichengrenze, mit „…“ am Ende).
fn trace_text(frames: &[runtime::TraceFrame]) -> String {
    raw::clip_to(&runtime::format_trace(frames), MAX_TRACE)
}

/// Prüft die Anmeldung aus `init`: höchstens [`MAX_COMMANDS`] Befehle und [`MAX_WORKSPACES`]
/// Arbeitsbereiche, jede Zeichenkette höchstens [`MAX_COMMAND_STRING`] Bytes; Arbeitsbereiche
/// mit gültiger, eindeutiger Kennung, höchstens [`MAX_TOOLBAR_GROUPS`] Gruppen mit je höchstens
/// [`MAX_GROUP_BUTTONS`] Knöpfen (sichtbar plus „mehr“), jeder Knopf ein angemeldeter Befehl
/// dieses Arbeitsbereichs; `command.workspace` nennt einen angemeldeten Arbeitsbereich.
fn check_registration(r: &Registration) -> Result<(), PluginError> {
    if r.commands.len() > MAX_COMMANDS {
        return Err(PluginError::Load(tr!(
            "plugin-too-many-commands",
            max = MAX_COMMANDS.to_string()
        )));
    }
    if r.workspaces.len() > MAX_WORKSPACES {
        return Err(PluginError::Load(tr!(
            "plugin-too-many-workspaces",
            max = MAX_WORKSPACES.to_string()
        )));
    }
    let too_long = |s: &String| s.len() > MAX_COMMAND_STRING;
    if r.commands
        .iter()
        .any(|c| c.places.len() > MAX_PLACES || c.places.iter().any(too_long))
    {
        return Err(PluginError::Load(tr!(
            "plugin-too-many-places",
            max = MAX_PLACES.to_string()
        )));
    }
    // `hidden` steht für sich allein: sonst widerspräche er den anderen Plätzen.
    if r.commands
        .iter()
        .any(|c| c.places.iter().any(|p| p == "hidden") && c.places.iter().any(|p| p != "hidden"))
    {
        return Err(PluginError::Load(tr!("plugin-hidden-place-mixed")));
    }
    let commands_long = r.commands.iter().any(|c| {
        [
            Some(&c.id),
            Some(&c.label_key),
            c.icon.as_ref(),
            c.shortcut.as_ref(),
            c.workspace.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(too_long)
    });
    // Befehl, Arbeitsbereich und Gruppe haben je ihren Text (die Kennung des Befehls bleibt).
    let workspaces_long = r.workspaces.iter().any(|w| {
        [Some(&w.id), Some(&w.label_key), w.icon.as_ref()]
            .into_iter()
            .flatten()
            .any(too_long)
    });
    let groups_long = r.workspaces.iter().any(|w| {
        w.toolbar.iter().any(|g| {
            too_long(&g.id)
                || too_long(&g.label_key)
                || g.buttons.iter().chain(&g.more).any(too_long)
        })
    });
    let max = MAX_COMMAND_STRING.to_string();
    if commands_long {
        return Err(PluginError::Load(tr!(
            "plugin-command-string-too-long",
            max = max
        )));
    }
    if workspaces_long {
        return Err(PluginError::Load(tr!(
            "plugin-workspace-string-too-long",
            max = max
        )));
    }
    if groups_long {
        return Err(PluginError::Load(tr!(
            "plugin-group-string-too-long",
            max = max
        )));
    }
    let mut seen = BTreeSet::new();
    for w in &r.workspaces {
        if !workspace_id_valid(&w.id) {
            return Err(workspace_invalid(&w.id, tr!("plugin-workspace-bad-id")));
        }
        if !seen.insert(w.id.as_str()) {
            return Err(workspace_invalid(&w.id, tr!("plugin-workspace-duplicate")));
        }
        if w.toolbar.len() > MAX_TOOLBAR_GROUPS {
            return Err(workspace_invalid(
                &w.id,
                tr!(
                    "plugin-workspace-too-many-groups",
                    max = MAX_TOOLBAR_GROUPS.to_string()
                ),
            ));
        }
        for g in &w.toolbar {
            if g.buttons.len() + g.more.len() > MAX_GROUP_BUTTONS {
                return Err(workspace_invalid(
                    &w.id,
                    tr!(
                        "plugin-workspace-too-many-buttons",
                        max = MAX_GROUP_BUTTONS.to_string()
                    ),
                ));
            }
            for b in g.buttons.iter().chain(&g.more) {
                match r.commands.iter().find(|c| &c.id == b) {
                    None => {
                        return Err(workspace_invalid(
                            &w.id,
                            tr!("plugin-workspace-unknown-command", command = b.clone()),
                        ));
                    }
                    Some(c) if c.workspace.as_deref().is_some_and(|x| x != w.id) => {
                        return Err(workspace_invalid(
                            &w.id,
                            tr!("plugin-workspace-foreign-command", command = b.clone()),
                        ));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    for c in &r.commands {
        if let Some(w) = &c.workspace
            && !seen.contains(w.as_str())
        {
            return Err(workspace_invalid(
                w,
                tr!("plugin-workspace-unknown", command = c.id.clone()),
            ));
        }
    }
    if let Some(d) = &r.settings {
        check_dialog(d)
            .and_then(|()| settings::check_settings_dialog(d))
            .map_err(PluginError::Load)?;
    }
    Ok(())
}

/// Prüft ein Kontextmenü (`context-menu`): kürzt auf höchstens [`MAX_MENU_ITEMS`] Einträge und
/// entfernt Einträge mit `level` ab [`MAX_MENU_DEPTH`] oder über dem des vorherigen plus 1 (ein
/// tieferer Eintrag gehört nur unter ein Untermenü), Befehle, die `known` nicht kennt, leere
/// Untermenüs und doppelte, führende und abschließende Trennlinien. Das Ergebnis und ob etwas
/// entfallen ist.
pub fn check_menu(
    items: Vec<runtime::MenuItem>,
    known: &dyn Fn(&str) -> bool,
) -> (Vec<runtime::MenuItem>, bool) {
    use runtime::MenuKind;
    let total = items.len();
    let mut out: Vec<runtime::MenuItem> = Vec::new();
    for item in items.into_iter().take(MAX_MENU_ITEMS) {
        if item.level >= MAX_MENU_DEPTH {
            continue;
        }
        match &item.kind {
            MenuKind::Command(c) if !known(c) => continue,
            MenuKind::Submenu(k) if k.len() > MAX_COMMAND_STRING => continue,
            _ => {}
        }
        // Die Ebene darf nur unter einem Untermenü um eins steigen.
        let ok = match out.last() {
            None => item.level == 0,
            Some(prev) if matches!(prev.kind, MenuKind::Submenu(_)) => item.level <= prev.level + 1,
            Some(prev) => item.level <= prev.level,
        };
        if ok {
            out.push(item);
        }
    }
    // Leere Untermenüs und überzählige Trennlinien, bis nichts mehr wegfällt (das Entfernen
    // einer Trennlinie kann ein Untermenü leeren und umgekehrt).
    loop {
        let before = out.len();
        let mut next: Vec<runtime::MenuItem> = Vec::with_capacity(out.len());
        for (i, item) in out.iter().enumerate() {
            let after = out.get(i + 1).map(|n| n.level);
            let keep = match &item.kind {
                MenuKind::Command(_) => true,
                MenuKind::Submenu(_) => after.is_some_and(|l| l > item.level),
                MenuKind::Separator => {
                    let first_in_menu = next.last().is_none_or(|p| p.level < item.level);
                    let doubled = next
                        .last()
                        .is_some_and(|p| p.level == item.level && p.kind == MenuKind::Separator);
                    let last_in_menu = after.is_none_or(|l| l < item.level);
                    !(first_in_menu || doubled || last_in_menu)
                }
            };
            if keep {
                next.push(item.clone());
            }
        }
        out = next;
        if out.len() == before {
            break;
        }
    }
    let cut = out.len() != total;
    (out, cut)
}

/// Der zu speichernde Zustand eines Plug-ins: eingeschaltet oder nicht und die dauerhaft
/// beantworteten Rechte (Kennung des Rechts → `"allowed"` oder `"denied"`), dazu Autor und
/// Rechner (`net-hosts`) und Herkunft des Manifests, für das die Rechte erteilt wurden. Das Programm bildet
/// ihn auf `planora_project::config::PluginConfig` ab; der Host kennt die Konfiguration nicht.
///
/// Beim Start gelten gespeicherte Rechte nur nach [`Rights::carry_over_from`] gegen das
/// gefundene Manifest: ein anderer (oder kein gespeicherter) Autor oder eine andere Herkunft kostet
/// alle, andere Rechner kosten `net` (etwa nach einem Update über den Installer oder einem von Hand kopierten Ordner).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginState {
    pub enabled: bool,
    pub rights: BTreeMap<String, String>,
    /// Autor des Manifests beim Speichern; `None`: unbekannt (Rechte werden neu gefragt).
    pub author: Option<String>,
    /// Rechner aus `net-hosts` des Manifests beim Speichern.
    pub net_hosts: Vec<String>,
    /// Herkunft beim Speichern ([`Source::to_config`]); `None`: unbekannt (Rechte werden neu
    /// gefragt).
    pub source: Option<String>,
    /// Die Einstellungen des Plug-ins (Feld-Kennung → Wert als Text, siehe [`settings`]); auch
    /// Kennungen, die sein Dialog nicht kennt.
    pub settings: BTreeMap<String, String>,
}

impl Default for PluginState {
    fn default() -> Self {
        PluginState {
            enabled: true,
            rights: BTreeMap::new(),
            author: None,
            net_hosts: Vec::new(),
            source: None,
            settings: BTreeMap::new(),
        }
    }
}

/// Art eines Ausfalls ([`HostEvent::Failed`]): das Protokoll je Plug-in trennt danach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    /// Frist überschritten (auch: zu viel Arbeit je Bild über mehrere Bilder).
    Timeout,
    /// Abgestürzt: WebAssembly-Trap oder zu viel Arbeitsspeicher.
    Crash,
    /// Sonst ein Fehler (nicht ladbar, Start-Thread, Engine).
    Error,
}

impl FailKind {
    /// Die Art zu einem Fehler der Laufzeit.
    pub fn of(e: &PluginError) -> FailKind {
        match e {
            PluginError::Timeout => FailKind::Timeout,
            PluginError::Trap(_) | PluginError::OutOfMemory => FailKind::Crash,
            PluginError::Load(_) | PluginError::Plugin(_) => FailKind::Error,
        }
    }
}

/// Zustand eines Plug-ins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryState {
    /// Ausgeschaltet (oder noch nicht gestartet).
    Off,
    /// Wird im Hintergrund übersetzt und gestartet.
    Loading,
    /// Läuft; seine Befehle stehen in [`PluginHost::commands`].
    Running,
    /// Ausgefallen oder nicht startbar (Grund); „Neu starten“ ist möglich.
    Failed(String),
    /// Zu oft ausgefallen: bleibt bis zum Programmneustart aus.
    Stopped,
    /// Das Manifest nennt eine Fassung der Schnittstelle (`api`), die dieses Programm nicht lädt.
    /// Wird nie übersetzt oder gestartet, bleibt aber in der Liste (mit Meldung statt Einstellungen).
    Incompatible { api: String },
}

/// Ein Plug-in mit allen Fundorten seiner Kennung.
#[derive(Clone, Debug)]
pub struct PluginEntry {
    pub id: String,
    /// Alle Ordner mit dieser Kennung (die Verwaltung zeigt alle).
    pub found: Vec<Found>,
    /// Der Ordner, der läuft (Index in `found`); `None`, wenn keiner startbar ist.
    pub active: Option<usize>,
    pub state: EntryState,
    pub rights: Rights,
    /// Ausfälle in dieser Sitzung.
    pub failures: u8,
}

impl PluginEntry {
    /// Läuft (oder liefe) dieses Plug-in aus einem Entwicklungsordner? Das tut es, wenn dieser der
    /// aktive Fundort ist; ohne startbaren Fundort, wenn es einen Entwicklungsordner gibt (sein
    /// Stand gehört dann ihm, nicht dem installierten).
    pub fn is_dev(&self) -> bool {
        match self.active {
            Some(a) => self.found[a].origin == places::Origin::Dev,
            None => self.found.iter().any(|f| f.origin == places::Origin::Dev),
        }
    }

    /// Der Schlüssel für Zustand (Schalter, Einstellungen, Rechte-Entscheidungen) und Datenordner:
    /// `dev/<id>` für ein Entwicklungs-Plug-in, sonst `<id>`. Kennungen enthalten einen Punkt und
    /// nie einen Schrägstrich, `dev/<id>` stößt also nie an eine echte Kennung.
    pub fn state_key(&self) -> String {
        if self.is_dev() {
            format!("dev/{}", self.id)
        } else {
            self.id.clone()
        }
    }
}

/// Ein Befehl eines laufenden Plug-ins (für das Menü).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginCommand {
    /// `"<plugin-id>.<befehl-id>"` (nur zur Anzeige und als Schlüssel; ausgeführt wird mit
    /// [`PluginHost::run_command`] über `plugin` und `command`).
    pub full_id: String,
    /// Die Kennung des Befehls im Plug-in.
    pub command: String,
    /// Die Beschriftung in der eingestellten Sprache.
    pub label: String,
    /// Die Kennung des Plug-ins.
    pub plugin: String,
    /// Das vom Plug-in vorgeschlagene Kürzel (Text wie in der Tastenbelegung, noch ungeprüft).
    pub shortcut: Option<String>,
    /// Der Arbeitsbereich, in dem der Befehl steht (`None`: im Menü des Plug-ins).
    pub workspace: Option<String>,
    /// Die Plätze, an denen der Befehl steht (nie leer; ohne Angabe `[MenuAddins]`).
    pub places: Vec<CommandPlace>,
    /// Der Symbolschlüssel, wie angemeldet (ungeprüft).
    pub icon: Option<String>,
}

/// Ein Arbeitsbereich eines laufenden Plug-ins (Vertrag 0.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginWorkspace {
    /// Die Kennung des Plug-ins.
    pub plugin: String,
    /// Die Kennung des Arbeitsbereichs im Plug-in.
    pub id: String,
    /// Die Beschriftung in der eingestellten Sprache.
    pub label: String,
    /// Das Symbol des Arbeitsbereichs.
    pub icon: Option<String>,
    /// Die Gruppen der Werkzeugleiste.
    pub toolbar: Vec<PluginToolbarGroup>,
}

/// Eine Gruppe der Werkzeugleiste eines Arbeitsbereichs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginToolbarGroup {
    /// Die Kennung der Gruppe.
    pub id: String,
    /// Die Beschriftung in der eingestellten Sprache.
    pub label: String,
    /// Die sichtbaren Knöpfe (Kennungen der Befehle im Plug-in).
    pub buttons: Vec<String>,
    /// Die Knöpfe unter „mehr“ (Kennungen der Befehle im Plug-in).
    pub more: Vec<String>,
}

/// Was das Programm für ein Plug-in tun soll.
#[derive(Clone, Debug, PartialEq)]
pub enum HostEvent {
    /// Eine Meldung an den Nutzer (auch ein Fehler, den das Plug-in selbst zurückgibt).
    Message {
        plugin: String,
        level: Level,
        text: String,
    },
    /// Eine Meldung für die Statuszeile (`ui.status`, Vertrag 0.4).
    Status { plugin: String, status: StatusText },
    /// Einen Fortschrittsbalken zeigen oder erneuern (`ui.progress`, Vertrag 0.4); `fraction` in
    /// [0, 1], `None`: unbestimmt.
    Progress {
        plugin: String,
        key: String,
        label: String,
        fraction: Option<f32>,
    },
    /// Der Balken `key` ist fertig (`ui.progress-done`).
    ProgressDone { plugin: String, key: String },
    /// Text in die Zwischenablage des Systems schreiben (`clipboard.write-text`, Vertrag 0.4);
    /// nur aus einem Aufruf, den der Nutzer ausgelöst hat.
    ClipboardWrite { plugin: String, text: String },
    /// Ein Protokolleintrag des Plug-ins (`log.write`, stdout/stderr) fürs Programm-Protokoll.
    Log {
        plugin: String,
        level: Level,
        text: String,
    },
    /// Der Stacktrace eines Absturzes (Trap), eine Zeile je Rahmen ([`runtime::format_trace`]);
    /// nur für Entwicklungs-Plug-ins, steht vor dem zugehörigen [`HostEvent::Failed`].
    Trace { plugin: String, text: String },
    /// Einen Dialog öffnen.
    OpenDialog { plugin: String, dialog: Dialog },
    /// Einen Dialog schließen.
    CloseDialog { plugin: String, id: String },
    /// Den Nutzer nach einem Recht fragen; die Antwort geht an [`PluginHost::answer`].
    Ask {
        plugin: String,
        generation: u64,
        request: u64,
        right: Right,
    },
    /// Eine Netzanfrage (GET) ausführen; das Ergebnis geht an [`PluginHost::net_result`].
    Net {
        plugin: String,
        generation: u64,
        request: u64,
        url: String,
    },
    /// Den Datei-Dialog zeigen (Vertrag 0.2); das Ergebnis geht an [`PluginHost::file_chosen`].
    ChooseFile {
        plugin: String,
        generation: u64,
        request: u64,
        mode: FileMode,
        filters: Vec<FileFilter>,
        suggested: String,
    },
    /// Der Balken eines Jobs (Vertrag 0.5) zeigen oder erneuern: beim Start (`queued`: er wartet
    /// noch auf einen Platz), wenn er zu laufen beginnt und bei `job-ctx.progress`.
    JobProgress {
        plugin: String,
        id: u64,
        label: String,
        fraction: Option<f32>,
        queued: bool,
    },
    /// Der Job ist zu Ende (auch hart beendet mit dem Plug-in): sein Balken verschwindet.
    JobEnded { plugin: String, id: u64 },
    /// Das Plug-in ist ausgefallen (je Ausfall genau einmal); `kind` sagt, wie.
    Failed {
        plugin: String,
        reason: String,
        kind: FailKind,
    },
    /// Etwas Gespeichertes hat sich geändert: [`PluginHost::plugin_states`] neu speichern.
    Changed,
}

/// Das Postfach einer Instanz: alles, was das Plug-in während eines Aufrufs verlangt. Die
/// Host-Aufrufe tragen hier nur ein und kehren sofort zurück.
struct Mailbox {
    plugin: String,
    generation: u64,
    /// Die harte Frist des laufenden Aufrufs, vor jedem Dienst gemeldet ([`HostCalls::service_until`]).
    until: Option<std::time::Instant>,
    manifest: Manifest,
    /// Abbild von `PluginEntry::rights` (vor jedem Aufruf erneuert).
    rights: Rights,
    requests: Requests,
    events: Vec<HostEvent>,
    /// Ergebnisse für `on-result`, beim nächsten `poll` zugestellt.
    deliveries: Vec<(u64, RequestResult)>,
    /// Ungefähre Größe von `events`; zusammen mit `pending_bytes` höchstens
    /// [`MAX_MAILBOX_BYTES`].
    bytes: usize,
    /// Ungefähre Größe der wartenden Anfragen in `asks` und `waiting` (Netz-Adressen).
    pending_bytes: usize,
    /// Der Hinweis „Postfach voll“ steht schon im Protokoll (einmal je Instanz).
    full_noted: bool,
    /// Der Hinweis „Ereignis-Warteschlange voll, verworfen“ steht schon im Protokoll; gelöscht,
    /// sobald wieder ein Ereignis Platz findet.
    events_drop_noted: bool,
    /// Wie `events_drop_noted`, für die Ergebnis-Warteschlange (`deliveries`).
    deliveries_drop_noted: bool,
    /// Die offene Nachfrage je Recht (höchstens eine).
    asks: BTreeMap<Right, Pending>,
    /// Anfragen, die auf die offene Nachfrage ihres Rechts warten.
    waiting: Vec<Pending>,
    /// Netzanfragen, deren Ergebnis noch aussteht.
    net_open: BTreeSet<u64>,
    /// Die Dienste des Programms, nur während eines Aufrufs vom Oberflächen-Thread aus.
    services: Option<Services>,
    /// Rechte, die die Dienste umsetzen (`fs-folder`, `model-read`; vor jedem Aufruf erneuert).
    offered: BTreeSet<Right>,
    /// Die offene Transaktion; höchstens eine je Instanz.
    transaction: Option<Transaction>,
    /// Der offene Datei-Dialog (Kennung der Anfrage); höchstens einer je Instanz.
    file_open: Option<u64>,
    /// Griffe aus dem Datei-Dialog, die dieser Instanz gehören, in der Reihenfolge der Vergabe
    /// (höchstens [`MAX_FILE_HANDLES`], die ältesten fallen zuerst).
    handles: std::collections::VecDeque<u64>,
    /// Der laufende Aufruf darf nur lesen (`tree`, `section-upgrade`, `on-document`, `on-model`,
    /// `on-tree(select)`): kein `document.begin/set/remove/commit`, kein `files.write`/`folder.write`.
    read_only: bool,
    /// Der laufende Aufruf kommt vom Nutzer (Befehl, Ereignis der Fläche oder eines Dialogs,
    /// Einfügen, Kopieren, Ausschneiden): nur dann darf `clipboard.write-text` schreiben.
    user_call: bool,
    /// Rechte, für die „Nur diesmal“ gewählt wurde: gelten für die synchronen Dienste
    /// (`folder.*`, `model.*`) bis zum Ende dieser Instanz, werden nie gespeichert.
    once: BTreeSet<Right>,
    /// Rechte, die der Nutzer in dieser Instanz zurückgenommen hat: die Dienste melden dann
    /// „Recht zurückgenommen“ statt „nicht erteilt“ (bis zur nächsten Antwort).
    revoked: BTreeSet<Right>,
    /// Die angemeldeten Arbeitsbereiche (nach `init` gesetzt; Prüfung der Canvas-Aufrufe).
    workspaces: BTreeSet<String>,
    /// Die Einstellungen des Plug-ins (für `settings.get`; nach „OK“ im Dialog erneuert).
    settings: BTreeMap<String, String>,
    /// Der eigene Datenordner dieser Instanz (Vertrag 0.5; im Start-Thread vor `init` gesetzt,
    /// am Ende der Instanz mit [`data::Datenordner::abort_all`] abgeräumt).
    data: Option<Arc<data::Datenordner>>,
    /// Die Hintergrund-Aufgaben dieser Instanz (Vertrag 0.5; im Start-Thread vor `init` gesetzt,
    /// am Ende der Instanz mit [`jobs::Jobs::kill_all`] beendet).
    jobs: Option<Arc<jobs::Jobs>>,
    /// Der laufende Aufruf ist ein schreibender vom Oberflächen-Thread (nur dann `job.start`).
    writable_call: bool,
}

/// Darf ein Aufruf das Dokument und Dateien ändern?
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Read,
    Write,
}

/// Die Dienste des Programms, geteilt zwischen `PluginHost` und den Instanzen.
type Services = Arc<Mutex<Box<dyn HostServices>>>;

/// Ungefähre Größe einer wartenden Anfrage (Bytes).
fn pending_size(p: &Pending) -> usize {
    64 + match p {
        Pending::Net { url, .. } => url.len(),
        Pending::AskRight { .. } => 0,
    }
}

/// Das Recht, auf das eine offene Anfrage wartet.
fn pending_right(p: &Pending) -> Right {
    match p {
        Pending::AskRight { right, .. } => *right,
        Pending::Net { .. } => Right::Net,
    }
}

fn pending_request(p: &Pending) -> u64 {
    match p {
        Pending::AskRight { request, .. } | Pending::Net { request, .. } => *request,
    }
}

impl Mailbox {
    fn new(plugin: String, generation: u64, manifest: Manifest, rights: Rights) -> Mailbox {
        Mailbox {
            plugin,
            generation,
            until: None,
            manifest,
            rights,
            requests: Requests::default(),
            events: Vec::new(),
            deliveries: Vec::new(),
            bytes: 0,
            pending_bytes: 0,
            full_noted: false,
            events_drop_noted: false,
            deliveries_drop_noted: false,
            asks: BTreeMap::new(),
            waiting: Vec::new(),
            net_open: BTreeSet::new(),
            services: None,
            offered: BTreeSet::new(),
            transaction: None,
            file_open: None,
            handles: std::collections::VecDeque::new(),
            read_only: false,
            user_call: false,
            once: BTreeSet::new(),
            revoked: BTreeSet::new(),
            workspaces: BTreeSet::new(),
            settings: BTreeMap::new(),
            data: None,
            jobs: None,
            writable_call: false,
        }
    }

    /// Merkt sich einen Griff aus dem Datei-Dialog; über [`MAX_FILE_HANDLES`] fällt der älteste.
    fn add_handle(&mut self, h: u64) {
        if self.handles.contains(&h) {
            return;
        }
        while self.handles.len() >= MAX_FILE_HANDLES {
            self.handles.pop_front();
        }
        self.handles.push_back(h);
    }

    /// Setzt diese Programmversion das Recht um (selbst oder über die Dienste)?
    fn available(&self, right: Right) -> bool {
        right.available() || self.offered.contains(&right)
    }

    /// Entscheidung über ein Recht (Manifest, Verfügbarkeit, gespeicherte Antwort).
    fn decide(&self, right: Right) -> Option<Grant> {
        self.rights
            .decide_with(&self.manifest.rights, right, self.available(right))
    }

    /// Darf die Instanz `right` jetzt nutzen? Dauerhaft erlaubt oder, solange nichts
    /// gespeichert ist, in dieser Instanz „Nur diesmal“ erlaubt.
    fn allowed(&self, right: Right) -> bool {
        match self.decide(right) {
            Some(Grant::Allowed) => true,
            Some(Grant::Denied) => false,
            None => self.once.contains(&right),
        }
    }

    /// Fehler, wenn `right` nicht erteilt ist („zurückgenommen“, wenn der Nutzer es in dieser
    /// Instanz zurückgenommen hat).
    fn require(&self, right: Right) -> Result<(), String> {
        if self.allowed(right) {
            return Ok(());
        }
        if self.revoked.contains(&right) {
            return Err(tr!("plugin-right-revoked", right = right.id()));
        }
        Err(tr!("plugin-right-missing", right = right.id()))
    }

    /// Passen `size` weitere Bytes noch ins Postfach? Sonst einmal je Instanz ein Hinweis ins
    /// Protokoll (der selbst nicht mitzählt).
    fn fits(&mut self, size: usize) -> bool {
        if self
            .bytes
            .saturating_add(self.pending_bytes)
            .saturating_add(size)
            <= MAX_MAILBOX_BYTES
        {
            return true;
        }
        if !self.full_noted && self.events.len() < MAX_QUEUE {
            self.full_noted = true;
            self.events.push(HostEvent::Log {
                plugin: self.plugin.clone(),
                level: Level::Warning,
                text: format!(
                    "mailbox over {} MiB, entries dropped",
                    MAX_MAILBOX_BYTES >> 20
                ),
            });
        }
        false
    }

    fn event(&mut self, e: HostEvent) {
        let size = event_size(&e);
        if self.events.len() >= MAX_QUEUE {
            if !self.events_drop_noted {
                self.events_drop_noted = true;
                self.note_drop(tr!(
                    "plugin-queue-events-dropped",
                    max = MAX_QUEUE.to_string()
                ));
            }
        } else if self.fits(size) {
            self.events_drop_noted = false;
            self.bytes += size;
            self.events.push(e);
        }
    }

    fn deliver(&mut self, request: u64, r: RequestResult) {
        if self.deliveries.len() < MAX_QUEUE {
            self.deliveries_drop_noted = false;
            self.deliveries.push((request, r));
        } else if !self.deliveries_drop_noted {
            self.deliveries_drop_noted = true;
            self.note_drop(tr!(
                "plugin-queue-results-dropped",
                max = MAX_QUEUE.to_string()
            ));
        }
    }

    /// Hinweis ins Plug-in-Protokoll, dass eine volle Warteschlange verwirft. Er darf die
    /// Ereignis-Warteschlange um einen Eintrag überschreiten (je Warteschlange höchstens einer, bis
    /// wieder Platz ist): Einen wartenden Eintrag zu ersetzen, könnte eine Nachfrage oder
    /// Netzanfrage verlieren, auf die ein Zustand wartet. Zählt nicht zur Postfach-Größe.
    fn note_drop(&mut self, text: String) {
        self.events.push(HostEvent::Log {
            plugin: self.plugin.clone(),
            level: Level::Warning,
            text,
        });
    }

    /// Nimmt alle Ereignisse heraus.
    fn take_events(&mut self) -> Vec<HostEvent> {
        let events = std::mem::take(&mut self.events);
        self.bytes = self
            .bytes
            .saturating_sub(events.iter().map(event_size).sum());
        events
    }

    /// Nimmt alle Ergebnisse heraus.
    fn take_deliveries(&mut self) -> Vec<(u64, RequestResult)> {
        std::mem::take(&mut self.deliveries)
    }

    /// Legt nicht zugestellte Ergebnisse vor die inzwischen neu angefallenen zurück.
    fn requeue(&mut self, rest: Vec<(u64, RequestResult)>) {
        let newer = std::mem::replace(&mut self.deliveries, rest);
        self.deliveries.extend(newer);
    }

    /// Ist das Ereignis-Postfach voll?
    fn events_full(&self) -> bool {
        self.events.len() >= MAX_QUEUE
    }

    /// Eine Anfrage, die das Postfach nicht mehr annimmt: das Plug-in erfährt es über `on-result`,
    /// statt ewig zu warten. Es wird kein Zustand vermerkt, dessen Ereignis verloren ginge.
    fn overflow(&mut self, request: u64) {
        self.deliver(request, RequestResult::Failed(queue_full()));
    }

    fn net(&mut self, request: u64, url: String) {
        if self.net_open.len() >= MAX_NET {
            self.deliver(
                request,
                RequestResult::Failed(tr!("plugin-net-too-many", max = MAX_NET.to_string())),
            );
            return;
        }
        let e = HostEvent::Net {
            plugin: self.plugin.clone(),
            generation: self.generation,
            request,
            url,
        };
        let size = event_size(&e);
        if self.events_full() || !self.fits(size) {
            self.overflow(request);
            return;
        }
        self.net_open.insert(request);
        self.event(e);
    }

    /// Fragt nach `right`, wenn nicht schon gefragt wird; sonst wartet `p` auf diese Antwort.
    fn ask(&mut self, p: Pending) {
        let right = pending_right(&p);
        let request = pending_request(&p);
        let size = pending_size(&p);
        if self.asks.contains_key(&right) {
            if self.waiting.len() < MAX_QUEUE && self.fits(size) {
                self.pending_bytes += size;
                self.waiting.push(p);
            } else {
                self.overflow(request);
            }
            return;
        }
        let e = HostEvent::Ask {
            plugin: self.plugin.clone(),
            generation: self.generation,
            request,
            right,
        };
        if self.events_full() || !self.fits(event_size(&e) + size) {
            self.overflow(request);
            return;
        }
        self.pending_bytes += size;
        self.asks.insert(right, p);
        self.event(e);
    }

    /// Nimmt die offene Nachfrage zu `right` und alle Anfragen heraus, die auf sie warten.
    fn take_pending(&mut self, right: Right) -> Vec<Pending> {
        let mut done: Vec<Pending> = self.asks.remove(&right).into_iter().collect();
        let (same, other): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|p| pending_right(p) == right);
        self.waiting = other;
        done.extend(same);
        let size: usize = done.iter().map(pending_size).sum();
        self.pending_bytes = self.pending_bytes.saturating_sub(size);
        done
    }

    /// Erledigt eine Anfrage nach der Entscheidung für ihr Recht.
    fn resolve(&mut self, p: Pending, allowed: bool) {
        match p {
            Pending::AskRight { request, .. } => self.deliver(
                request,
                if allowed {
                    RequestResult::Granted
                } else {
                    RequestResult::Denied
                },
            ),
            Pending::Net { request, url } if allowed => self.net(request, url),
            Pending::Net { request, .. } => self.deliver(request, RequestResult::Denied),
        }
    }
}

fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn right_from_wit(r: runtime::Right) -> Right {
    match r {
        runtime::Right::Net => Right::Net,
        runtime::Right::FsFolder => Right::FsFolder,
        runtime::Right::ModelRead => Right::ModelRead,
        runtime::Right::ModelWrite => Right::ModelWrite,
    }
}

/// Die Host-Aufrufe einer Instanz: tragen nur ins Postfach ein (Texte gekürzt, Dialoge geprüft).
struct Recorder(Arc<Mutex<Mailbox>>);

impl HostCalls for Recorder {
    fn log(&mut self, level: Level, text: &str) {
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        mb.event(HostEvent::Log {
            plugin,
            level,
            text: clip(text),
        });
    }

    fn message(&mut self, level: Level, text: &str) {
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        mb.event(HostEvent::Message {
            plugin,
            level,
            text: clip(text),
        });
    }

    fn status(&mut self, status: StatusText) {
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        mb.event(HostEvent::Status { plugin, status });
    }

    fn progress(&mut self, key: &str, label: &str, fraction: Option<f32>) {
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        mb.event(HostEvent::Progress {
            plugin,
            key: key.to_string(),
            label: label.to_string(),
            fraction,
        });
    }

    fn progress_done(&mut self, key: &str) {
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        mb.event(HostEvent::ProgressDone {
            plugin,
            key: key.to_string(),
        });
    }

    fn settings_get(&self, key: &str) -> Option<String> {
        lock(&self.0).settings.get(key).cloned()
    }

    fn clipboard_write(&mut self, text: &str) -> Result<(), String> {
        let mut mb = lock(&self.0);
        if !mb.user_call {
            return Err(tr!("plugin-clipboard-not-allowed"));
        }
        if text.len() > MAX_CLIPBOARD {
            return Err(tr!("plugin-clipboard-too-large"));
        }
        let plugin = mb.plugin.clone();
        let e = HostEvent::ClipboardWrite {
            plugin,
            text: text.to_string(),
        };
        // Wie bei einem Dialog: passt der Text nicht mehr ins Postfach, ist das ein Fehler für das
        // Plug-in (statt dass das Schreiben still verloren geht).
        if mb.events_full() || !mb.fits(event_size(&e)) {
            return Err(queue_full());
        }
        mb.event(e);
        Ok(())
    }

    fn open_dialog(&mut self, d: Dialog) -> Result<(), String> {
        check_dialog(&d)?;
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        let e = HostEvent::OpenDialog { plugin, dialog: d };
        // Ein Dialog, der nicht mehr ins Postfach passt, ist ein Fehler für das Plug-in (statt
        // still zu verschwinden).
        if mb.events_full() || !mb.fits(event_size(&e)) {
            return Err(queue_full());
        }
        mb.event(e);
        Ok(())
    }

    fn close_dialog(&mut self, id: &str) {
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        mb.event(HostEvent::CloseDialog {
            plugin,
            id: id.to_string(),
        });
    }

    fn request_right(&mut self, r: runtime::Right) -> u64 {
        let right = right_from_wit(r);
        let mut mb = lock(&self.0);
        let request = mb.requests.next();
        match mb.decide(right) {
            Some(Grant::Allowed) => mb.deliver(request, RequestResult::Granted),
            Some(Grant::Denied) => mb.deliver(request, RequestResult::Denied),
            None => mb.ask(Pending::AskRight { request, right }),
        }
        request
    }

    fn right_granted(&self, r: runtime::Right) -> bool {
        let mb = lock(&self.0);
        mb.allowed(right_from_wit(r))
    }

    fn net_get(&mut self, url: &str) -> Result<u64, String> {
        let mut mb = lock(&self.0);
        check_net_url(&mb.manifest, url)?;
        let request = mb.requests.next();
        match mb.decide(Right::Net) {
            Some(Grant::Allowed) => mb.net(request, url.to_string()),
            Some(Grant::Denied) => mb.deliver(request, RequestResult::Denied),
            None => mb.ask(Pending::Net {
                request,
                url: url.to_string(),
            }),
        }
        Ok(request)
    }

    fn choose_file_refused(&mut self, reason: String) -> u64 {
        let mut mb = lock(&self.0);
        let request = mb.requests.next();
        mb.deliver(request, RequestResult::Failed(reason));
        request
    }

    fn choose_file(&mut self, mode: FileMode, filters: Vec<FileFilter>, suggested: &str) -> u64 {
        let mut mb = lock(&self.0);
        let request = mb.requests.next();
        if let Err(text) = check_file_dialog(&filters, suggested) {
            mb.deliver(request, RequestResult::Failed(text));
            return request;
        }
        if mb.file_open.is_some() {
            mb.deliver(
                request,
                RequestResult::Failed(tr!("plugin-file-dialog-busy")),
            );
            return request;
        }
        let e = HostEvent::ChooseFile {
            plugin: mb.plugin.clone(),
            generation: mb.generation,
            request,
            mode,
            filters,
            suggested: suggested.to_string(),
        };
        if mb.events_full() || !mb.fits(event_size(&e)) {
            mb.overflow(request);
            return request;
        }
        mb.file_open = Some(request);
        mb.event(e);
        request
    }

    fn document_get(&mut self) -> Option<Section> {
        self.with_services(|plugin, s| Ok(s.document_get(plugin)))
            .ok()
            .flatten()
    }

    fn document_state(&mut self) -> Option<runtime::DocState> {
        // Lesend: auch in lesenden Aufrufen erlaubt.
        self.with_services(|plugin, s| Ok(s.document_state(plugin)))
            .ok()
            .flatten()
            .map(|d| runtime::DocState {
                doc: d.doc,
                section: d.section,
                model: d.model,
            })
    }

    fn document_begin(
        &mut self,
        label_key: &str,
        text: Option<String>,
        long: bool,
    ) -> Result<(), String> {
        self.writable()?;
        if lock(&self.0).transaction.is_some() {
            return Err(TRANSACTION_OPEN.to_string());
        }
        if label_key.len() > MAX_COMMAND_STRING {
            return Err(tr!(
                "plugin-command-string-too-long",
                max = MAX_COMMAND_STRING.to_string()
            ));
        }
        let label = {
            let name = &lock(&self.0).manifest.name;
            match text {
                Some(t) => t,
                None if label_key.is_empty() => name.clone(),
                None => format!("{name}: {label_key}"),
            }
        };
        self.with_services(|plugin, s| s.document_begin(plugin, label_key, &label, long))?;
        lock(&self.0).transaction = Some(Transaction {
            changed: false,
            long,
            body_bytes: 0,
        });
        Ok(())
    }

    fn document_set(&mut self, section: Section) -> Result<(), String> {
        self.writable()?;
        self.in_transaction()?;
        check_size(section.bytes.len())?;
        self.with_services(|plugin, s| s.document_set(plugin, section))?;
        self.mark_changed();
        Ok(())
    }

    fn document_remove(&mut self) -> Result<(), String> {
        self.writable()?;
        self.in_transaction()?;
        self.with_services(|plugin, s| s.document_remove(plugin))?;
        self.mark_changed();
        Ok(())
    }

    fn document_commit(&mut self) -> Result<(), String> {
        self.writable()?;
        self.in_transaction()?;
        // Die Transaktion endet in jedem Fall; ein gescheitertes `commit` hat nichts geändert.
        let changed = lock(&self.0).transaction.take().is_some_and(|t| t.changed);
        self.with_services(|plugin, s| {
            if changed {
                s.document_commit(plugin)
            } else {
                // Ohne Änderung kein Schritt.
                s.document_rollback(plugin);
                Ok(())
            }
        })
    }

    fn document_rollback(&mut self) {
        if lock(&self.0).transaction.take().is_some() {
            let _ = self.with_services(|plugin, s| {
                s.document_rollback(plugin);
                Ok(())
            });
        }
    }

    fn files_read(&mut self, handle: u64) -> Result<Vec<u8>, String> {
        self.own_handle(handle)?;
        let bytes = self.with_services(|plugin, s| s.files_read(plugin, handle))?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn files_write(&mut self, handle: u64, bytes: &[u8]) -> Result<(), String> {
        self.writable()?;
        self.own_handle(handle)?;
        check_size(bytes.len())?;
        self.with_services(|plugin, s| s.files_write(plugin, handle, bytes))
    }

    fn files_size(&mut self, handle: u64) -> Result<u64, String> {
        self.own_handle(handle)?;
        self.with_services(|plugin, s| s.files_size(plugin, handle))
    }

    fn files_read_at(&mut self, handle: u64, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        self.own_handle(handle)?;
        check_size(len as usize)?;
        let bytes = self.with_services(|plugin, s| s.files_read_at(plugin, handle, offset, len))?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn files_append(&mut self, handle: u64, bytes: &[u8]) -> Result<(), String> {
        self.writable()?;
        self.own_handle(handle)?;
        check_size(bytes.len())?;
        self.with_chunk_services(|plugin, s| s.files_append(plugin, handle, bytes))
    }

    fn files_finish(&mut self, handle: u64) -> Result<(), String> {
        self.writable()?;
        self.own_handle(handle)?;
        self.with_chunk_services(|plugin, s| s.files_finish(plugin, handle))
    }

    fn files_abort(&mut self, handle: u64) {
        // Verwerfen ist auch in Lese-Aufrufen erlaubt (es ändert kein Ziel).
        if self.own_handle(handle).is_ok() {
            let _ = self.with_chunk_services(|plugin, s| {
                s.files_abort(plugin, handle);
                Ok(())
            });
        }
    }

    fn folder_list(&mut self, rel: &str) -> Result<Vec<String>, String> {
        check_rel_path(rel)?;
        lock(&self.0).require(Right::FsFolder)?;
        let names = self.with_services(|plugin, s| s.folder_list(plugin, rel))?;
        if names.len() > MAX_FOLDER_ENTRIES {
            return Err(tr!(
                "plugin-folder-too-many-entries",
                max = MAX_FOLDER_ENTRIES.to_string()
            ));
        }
        Ok(names)
    }

    fn folder_read(&mut self, rel: &str) -> Result<Vec<u8>, String> {
        check_rel_path(rel)?;
        lock(&self.0).require(Right::FsFolder)?;
        let bytes = self.with_services(|plugin, s| s.folder_read(plugin, rel))?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn folder_write(&mut self, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.writable()?;
        check_file_path(rel)?;
        lock(&self.0).require(Right::FsFolder)?;
        check_size(bytes.len())?;
        self.with_services(|plugin, s| s.folder_write(plugin, rel, bytes))
    }

    fn folder_size(&mut self, rel: &str) -> Result<u64, String> {
        check_rel_path(rel)?;
        lock(&self.0).require(Right::FsFolder)?;
        self.with_services(|plugin, s| s.folder_size(plugin, rel))
    }

    fn folder_read_at(&mut self, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        check_rel_path(rel)?;
        lock(&self.0).require(Right::FsFolder)?;
        check_size(len as usize)?;
        let bytes = self.with_services(|plugin, s| s.folder_read_at(plugin, rel, offset, len))?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn folder_append(&mut self, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.writable()?;
        check_file_path(rel)?;
        lock(&self.0).require(Right::FsFolder)?;
        check_size(bytes.len())?;
        self.with_chunk_services(|plugin, s| s.folder_append(plugin, rel, bytes))
    }

    fn folder_finish(&mut self, rel: &str) -> Result<(), String> {
        self.writable()?;
        check_file_path(rel)?;
        lock(&self.0).require(Right::FsFolder)?;
        self.with_chunk_services(|plugin, s| s.folder_finish(plugin, rel))
    }

    fn folder_abort(&mut self, rel: &str) {
        // Ohne Recht gibt es keinen Anhang; verwerfen auch in Lese-Aufrufen.
        if check_file_path(rel).is_ok() && lock(&self.0).require(Right::FsFolder).is_ok() {
            let _ = self.with_chunk_services(|plugin, s| {
                s.folder_abort(plugin, rel);
                Ok(())
            });
        }
    }

    // Eigener Datenordner (Vertrag 0.5): kein Recht, keine Nachfrage. Lesen auch in
    // Lese-Aufrufen, Schreiben nur in schreibenden. Die Plattenarbeit läuft ohne Sperre des
    // Postfachs (der Ordner wird vorher herausgenommen).

    fn data_list(&mut self, a: Area, rel: &str) -> Result<Vec<String>, String> {
        check_rel_path(rel)?;
        let names = self.data()?.list(a, rel)?;
        if names.len() > MAX_FOLDER_ENTRIES {
            return Err(tr!(
                "plugin-folder-too-many-entries",
                max = MAX_FOLDER_ENTRIES.to_string()
            ));
        }
        Ok(names)
    }

    fn data_size(&mut self, a: Area, rel: &str) -> Result<u64, String> {
        check_file_path(rel)?;
        self.data()?.size(a, rel)
    }

    fn data_read(&mut self, a: Area, rel: &str) -> Result<Vec<u8>, String> {
        check_file_path(rel)?;
        let bytes = self.data()?.read(a, rel)?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn data_read_at(
        &mut self,
        a: Area,
        rel: &str,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>, String> {
        check_file_path(rel)?;
        check_size(len as usize)?;
        let bytes = self.data()?.read_at(a, rel, offset, len)?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn data_write(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.writable()?;
        check_file_path(rel)?;
        check_size(bytes.len())?;
        self.data()?.write(a, rel, bytes)
    }

    fn data_append(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.writable()?;
        check_file_path(rel)?;
        check_size(bytes.len())?;
        self.data()?.append(a, rel, bytes)
    }

    fn data_finish(&mut self, a: Area, rel: &str) -> Result<(), String> {
        self.writable()?;
        check_file_path(rel)?;
        self.data()?.finish(a, rel)
    }

    fn data_abort(&mut self, a: Area, rel: &str) {
        // Verwerfen ist auch in Lese-Aufrufen erlaubt (es ändert kein Ziel).
        if check_file_path(rel).is_ok()
            && let Ok(d) = self.data()
        {
            d.abort(a, rel);
        }
    }

    fn data_remove(&mut self, a: Area, rel: &str) -> Result<(), String> {
        self.writable()?;
        check_file_path(rel)?;
        self.data()?.remove(a, rel)
    }

    fn data_usage(&mut self) -> u64 {
        self.data().map_or(0, |d| d.usage())
    }

    // Hintergrund-Aufgaben (0.5): nur aus schreibenden Aufrufen; `watch` braucht ein Dokument.

    fn job_start(
        &mut self,
        kind: String,
        input: Vec<u8>,
        label: String,
        watch: runtime::Watch,
        language: &str,
    ) -> Result<runtime::JobId, String> {
        let (jobs, schreibend) = {
            let mb = lock(&self.0);
            (mb.jobs.clone(), mb.writable_call)
        };
        if !schreibend {
            return Err(tr!("plugin-call-read-only"));
        }
        let jobs = jobs.ok_or_else(unavailable)?;
        check_size(input.len())?;
        let started = self
            .with_services(|plugin, s| Ok(s.document_state(plugin)))
            .ok()
            .flatten();
        if watch != runtime::Watch::None && started.is_none() {
            return Err(jobs::NO_DOCUMENT.to_string());
        }
        let start = JobStart {
            kind,
            input,
            label: label.clone(),
            watch,
            started,
        };
        let (id, queued) = jobs.start(start, language)?;
        let mut mb = lock(&self.0);
        let plugin = mb.plugin.clone();
        mb.event(HostEvent::JobProgress {
            plugin,
            id,
            label,
            fraction: None,
            queued,
        });
        Ok(id)
    }

    fn job_cancel(&mut self, id: runtime::JobId) {
        let jobs = lock(&self.0).jobs.clone();
        if let Some(j) = jobs {
            j.cancel(id);
        }
    }

    fn service_until(&mut self, until: std::time::Instant) {
        lock(&self.0).until = Some(until);
    }

    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>, String> {
        lock(&self.0).require(Right::ModelRead)?;
        let until = lock(&self.0).until;
        self.with_services(|plugin, s| {
            Self::frist_melden(plugin, s, until);
            s.model_sketches(plugin)
        })
    }

    fn model_profiles(&mut self, sketch: u64) -> Result<Vec<Profile>, String> {
        lock(&self.0).require(Right::ModelRead)?;
        let until = lock(&self.0).until;
        self.with_services(|plugin, s| {
            Self::frist_melden(plugin, s, until);
            s.model_profiles(plugin, sketch)
        })
    }

    fn model_profile(&mut self, sketch: u64, key: &str) -> Result<Option<Profile>, String> {
        lock(&self.0).require(Right::ModelRead)?;
        let until = lock(&self.0).until;
        self.with_services(|plugin, s| {
            Self::frist_melden(plugin, s, until);
            s.model_profile(plugin, sketch, key)
        })
    }

    fn model_bodies(&mut self) -> Result<Vec<BodyInfo>, String> {
        lock(&self.0).require(Right::ModelRead)?;
        let until = lock(&self.0).until;
        self.with_services(|plugin, s| {
            Self::frist_melden(plugin, s, until);
            s.model_bodies(plugin)
        })
    }

    fn model_distance(&mut self, a: u64, b: u64, until: std::time::Instant) -> Result<f64, String> {
        lock(&self.0).require(Right::ModelRead)?;
        self.with_services(|plugin, s| {
            s.model_deadline(plugin, until);
            s.model_distance(plugin, a, b)
        })
    }

    fn model_interference(
        &mut self,
        a: u64,
        b: u64,
        until: std::time::Instant,
    ) -> Result<f64, String> {
        lock(&self.0).require(Right::ModelRead)?;
        self.with_services(|plugin, s| {
            s.model_deadline(plugin, until);
            s.model_interference(plugin, a, b)
        })
    }

    fn model_highlight(&mut self, bodies: &[u64]) {
        // Kein Ergebnis zum Melden: ohne `model-read` geschieht nichts.
        if lock(&self.0).require(Right::ModelRead).is_err() {
            return;
        }
        let bodies = bodies.to_vec();
        let _ = self.with_services(|plugin, s| {
            s.model_highlight(plugin, bodies);
            Ok(())
        });
    }

    fn bodies_insert(
        &mut self,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<u64, String> {
        self.body_write(params.len())?;
        let id = self.with_services(|plugin, s| s.bodies_insert(plugin, recipe, props, params))?;
        self.mark_changed();
        Ok(id)
    }

    fn bodies_replace(
        &mut self,
        body: u64,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(), String> {
        self.body_write(params.len())?;
        self.with_services(|plugin, s| s.bodies_replace(plugin, body, recipe, props, params))?;
        self.mark_changed();
        Ok(())
    }

    fn bodies_insert_compound(
        &mut self,
        recipe: CompoundRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<u64, String> {
        self.body_write(params.len())?;
        // Der Bau endet vor der harten Frist des Aufrufs mit `cancelled` (Task 13, B4).
        let until = lock(&self.0).until;
        let id = self.with_services(|plugin, s| {
            Self::frist_melden(plugin, s, until);
            s.bodies_insert_compound(plugin, recipe, props, params)
        })?;
        self.mark_changed();
        Ok(id)
    }

    fn bodies_replace_compound(
        &mut self,
        body: u64,
        recipe: CompoundRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(), String> {
        self.body_write(params.len())?;
        let until = lock(&self.0).until;
        self.with_services(|plugin, s| {
            Self::frist_melden(plugin, s, until);
            s.bodies_replace_compound(plugin, body, recipe, props, params)
        })?;
        self.mark_changed();
        Ok(())
    }

    fn bodies_remove(&mut self, body: u64) -> Result<(), String> {
        self.body_write(0)?;
        self.with_services(|plugin, s| s.bodies_remove(plugin, body))?;
        self.mark_changed();
        Ok(())
    }

    fn bodies_check(&mut self, params: usize, bytes: usize) -> Result<(), String> {
        self.body_write(params)?;
        let used = lock(&self.0).transaction.map_or(0, |t| t.body_bytes);
        if used.saturating_add(bytes) > MAX_STEP_BODY_BYTES {
            return Err(STEP_TOO_LARGE.to_string());
        }
        Ok(())
    }

    fn bodies_spent(&mut self, bytes: usize) {
        if let Some(t) = lock(&self.0).transaction.as_mut() {
            t.body_bytes = t.body_bytes.saturating_add(bytes);
        }
    }

    fn bodies_own(&mut self) -> Result<Vec<BodyInfo>, String> {
        // `own` schreibt nichts: auch in Lese-Aufrufen (z. B. `on-model`, wo das Plug-in erfährt,
        // dass der Nutzer einen seiner Körper gelöscht hat), nur mit dem Recht `model-write`.
        lock(&self.0).require(Right::ModelWrite)?;
        self.with_services(|plugin, s| s.bodies_own(plugin))
    }

    fn canvas(&mut self, call: CanvasCall) -> Result<(), String> {
        // Nur angemeldete Arbeitsbereiche; auch in Lese-Aufrufen erlaubt (kein Dokument).
        if let Some(w) = call.workspace()
            && !lock(&self.0).workspaces.contains(w)
        {
            return Err(unknown_workspace(w));
        }
        self.with_services(|plugin, s| s.canvas(plugin, call))
    }
}

/// Prüft den Pfad einer Datei im Ordner: wie [`check_rel_path`], aber nicht leer (der Ordner
/// selbst ist keine Datei).
fn check_file_path(rel: &str) -> Result<(), String> {
    check_rel_path(rel)?;
    if rel.is_empty() {
        return Err(tr!("plugin-folder-bad-path", path = rel));
    }
    Ok(())
}

/// „Arbeitsbereich nicht angemeldet“ (der Name gekürzt).
fn unknown_workspace(w: &str) -> String {
    tr!(
        "plugin-canvas-unknown-workspace",
        workspace = raw::clip_to(w, 64)
    )
}

impl Recorder {
    /// Meldet den Diensten die harte Frist des Aufrufs (falls bekannt), damit eine Abfrage über
    /// viele Elemente des Modells sie selbst prüfen kann ([`HostServices::model_deadline`]).
    fn frist_melden(plugin: &str, s: &mut dyn HostServices, until: Option<std::time::Instant>) {
        if let Some(until) = until {
            s.model_deadline(plugin, until);
        }
    }

    /// Ruft die Dienste des Programms auf (das Postfach ist dabei nicht gesperrt); ohne Dienste
    /// (kein Programm, oder während `init`) ein Fehler.
    fn with_services<T>(
        &self,
        f: impl FnOnce(&str, &mut dyn HostServices) -> Result<T, String>,
    ) -> Result<T, String> {
        let (plugin, services) = {
            let mb = lock(&self.0);
            (mb.plugin.clone(), mb.services.clone())
        };
        let services = services.ok_or_else(unavailable)?;
        let mut s = lock(&services);
        f(&plugin, &mut **s)
    }

    /// Wie [`Self::with_services`] für `append`/`finish`/`abort` (auch im Ordner): meldet dem
    /// Programm vorher die Instanz ([`HostServices::chunk_instance`]), damit seine offenen
    /// Anhänge zur laufenden Instanz gehören und nur die älterer Instanzen verworfen werden.
    fn with_chunk_services<T>(
        &self,
        f: impl FnOnce(&str, &mut dyn HostServices) -> Result<T, String>,
    ) -> Result<T, String> {
        let generation = lock(&self.0).generation;
        self.with_services(|plugin, s| {
            s.chunk_instance(plugin, generation);
            f(plugin, s)
        })
    }

    /// Der eigene Datenordner dieser Instanz (aus dem Postfach genommen, damit keine Sperre über
    /// der Plattenarbeit liegt).
    fn data(&self) -> Result<Arc<data::Datenordner>, String> {
        lock(&self.0).data.clone().ok_or_else(unavailable)
    }

    /// Fehler, wenn der laufende Aufruf nur lesen darf.
    fn writable(&self) -> Result<(), String> {
        if lock(&self.0).read_only {
            return Err(tr!("plugin-call-read-only"));
        }
        Ok(())
    }

    /// Prüft einen ändernden Aufruf von `bodies` (Vertrag 0.6: `insert`, `replace`, `remove`) vor
    /// dem Dienst: schreibender Aufruf, Recht `model-write`, ein offener Schritt
    /// ([`NO_TRANSACTION`]) und `params` höchstens [`MAX_BODY_PARAMS`] ([`PARAMS_TOO_LARGE`]).
    fn body_write(&self, params: usize) -> Result<(), String> {
        self.writable()?;
        let mb = lock(&self.0);
        mb.require(Right::ModelWrite)?;
        if mb.transaction.is_none() {
            return Err(NO_TRANSACTION.to_string());
        }
        // Rückfall für Wege ohne rohes Heben; `raw::lift_body` prüft schon vor dem Kopieren.
        if params > MAX_BODY_PARAMS {
            return Err(PARAMS_TOO_LARGE.to_string());
        }
        Ok(())
    }

    /// Die offene Transaktion hat jetzt eine Änderung.
    fn mark_changed(&self) {
        if let Some(t) = lock(&self.0).transaction.as_mut() {
            t.changed = true;
        }
    }

    /// Fehler, wenn keine Transaktion offen ist.
    fn in_transaction(&self) -> Result<(), String> {
        if lock(&self.0).transaction.is_none() {
            return Err(tr!("plugin-transaction-not-open"));
        }
        Ok(())
    }

    /// Fehler, wenn der Griff nicht aus einem Datei-Dialog dieser Instanz stammt.
    fn own_handle(&self, handle: u64) -> Result<(), String> {
        if !lock(&self.0).handles.contains(&handle) {
            return Err(tr!("plugin-file-bad-handle"));
        }
        Ok(())
    }
}

/// Was der Hintergrund-Thread nach Übersetzen und `init` zurückgibt.
type Started = Result<(Instance, Registration, PluginTexts), PluginError>;

/// Nachricht eines Start-Threads.
struct Loaded {
    generation: u64,
    result: Started,
    /// Stacktrace eines Absturzes in `init` (nur Entwicklungs-Plug-ins).
    trace: Vec<runtime::TraceFrame>,
}

/// Was der Host je Eintrag zusätzlich braucht (Index wie `entries`).
#[derive(Default)]
struct Slot {
    enabled: bool,
    /// Generation der aktuellen (oder ladenden) Instanz; 0 = noch keine.
    generation: u64,
    instance: Option<Instance>,
    mailbox: Option<Arc<Mutex<Mailbox>>>,
    commands: Vec<Command>,
    workspaces: Vec<Workspace>,
    texts: Option<PluginTexts>,
    /// So viele `poll` hintereinander reichte das Zustell-Budget nicht ([`MAX_OVERLOADED_POLLS`]).
    overloaded: u8,
    /// Die Dauern von `on-canvas` der laufenden Instanz (Hinweis „langsames Plug-in“).
    canvas: CanvasStats,
    /// Der Hinweis „Kontextmenü gekürzt“ stand für die laufende Instanz schon im Protokoll.
    menu_cut_logged: bool,
    /// Der Einstellungsdialog der laufenden Instanz (`registration.settings`).
    settings_dialog: Option<Dialog>,
    /// Die Einstellungen des Plug-ins (aus der Konfiguration, nach „OK“ im Dialog erneuert);
    /// bleiben über Neustarts und Ausschalten erhalten.
    settings: BTreeMap<String, String>,
    /// Die Umgebung ([`PluginHost::env_generation`]), die die laufende (oder ladende) Instanz
    /// kennt: mit `host-info` beim Start oder durch `on-environment`.
    env_seen: u64,
    /// „Neu starten“ eines ausgefallenen Plug-ins: Die ladende Instanz bekommt nach `init`
    /// `on-document(recovered)` (nur dann; Update, Abschalten/Einschalten und Programmstart nicht).
    restarted_after_failure: bool,
    /// Die Instanz nach einem Ausfall läuft wieder; das Programm holt das Ereignis
    /// ([`PluginHost::take_recovered`]).
    recovered_pending: bool,
    /// Der Start-Faden der jüngsten Instanz (Entfernen wartet im Hintergrund auf ihn, damit er den
    /// Datenordner nicht hinterher wieder anlegt).
    starter: Option<std::thread::JoinHandle<()>>,
}

impl Slot {
    fn new() -> Slot {
        Slot {
            enabled: true,
            ..Slot::default()
        }
    }
}

/// Durchsucht die Fundorte und fasst die Ordner je Kennung zu Einträgen zusammen (Zustand `Off`,
/// ohne startbaren Ordner `Failed(problem)`).
fn scan_entries(places: &Places, dev: &[(PathBuf, String)]) -> Vec<PluginEntry> {
    let mut groups: BTreeMap<String, Vec<Found>> = BTreeMap::new();
    let devs = dev
        .iter()
        .map(|(dir, id)| places::examine_dev(dir, Some(id)));
    for f in places::scan(places).into_iter().chain(devs) {
        groups.entry(f.manifest.id.clone()).or_default().push(f);
    }
    groups
        .into_iter()
        .map(|(id, found)| {
            let active = places::pick_active(&found);
            let state = match active {
                Some(_) => EntryState::Off,
                None => match found
                    .iter()
                    .find(|f| places::api_incompatible(&f.manifest.api).is_some())
                {
                    Some(f) => EntryState::Incompatible {
                        api: f.manifest.api.clone(),
                    },
                    None => EntryState::Failed(
                        found
                            .iter()
                            .find_map(|f| f.problem.clone())
                            .unwrap_or_default(),
                    ),
                },
            };
            PluginEntry {
                id,
                found,
                active,
                state,
                rights: Rights::default(),
                failures: 0,
            }
        })
        .collect()
}

/// Der Eintrag, dessen Plug-in `plugin` läuft und den Befehl `command` angemeldet hat.
fn command_target(
    entries: &[PluginEntry],
    slots: &[Slot],
    plugin: &str,
    command: &str,
) -> Option<usize> {
    let i = entries.iter().position(|e| e.id == plugin)?;
    (entries[i].state == EntryState::Running && slots[i].commands.iter().any(|c| c.id == command))
        .then_some(i)
}

/// Der laufende Fundort.
fn active_found(e: &PluginEntry) -> Option<&Found> {
    e.active.map(|a| &e.found[a])
}

/// Woran `rescan` erkennt, ob ein Plug-in gleich blieb: Ordner und Version des aktiven Fundorts.
fn active_key(e: &PluginEntry) -> Option<(PathBuf, semver::Version)> {
    e.active
        .map(|a| (e.found[a].dir.clone(), e.found[a].manifest.version.clone()))
}

/// Übernimmt Schalter, Einstellungen und Rechte für `entry` (mit `slot`) aus `states`, unter dem
/// Schlüssel [`PluginEntry::state_key`]. Die Rechte nur nach [`Rights::carry_over_from`] gegen den
/// aktiven Fundort (gespeicherter Autor, Rechner und Herkunft); ohne startbaren Fundort keine.
fn load_state(entry: &mut PluginEntry, slot: &mut Slot, states: &BTreeMap<String, PluginState>) {
    let Some(c) = states.get(&entry.state_key()) else {
        return;
    };
    slot.enabled = c.enabled;
    slot.settings = c.settings.clone();
    let Some(found) = active_found(entry) else {
        return;
    };
    let mut loaded = Rights::default();
    for (id, grant) in &c.rights {
        let answer = match grant.as_str() {
            "allowed" => Answer::Allow,
            "denied" => Answer::Deny,
            _ => continue,
        };
        if let Some(r) = Right::from_id(id) {
            loaded.answer(r, answer);
        }
    }
    let saved_source = c.source.as_deref().map(Source::from_config);
    let kept = loaded.carry_over_from(
        c.author.as_deref(),
        &c.net_hosts,
        saved_source.as_ref(),
        &found.manifest,
        &found.source(),
    );
    let kept: Vec<(Right, Grant)> = kept.saved().collect();
    for (r, g) in kept {
        let answer = match g {
            Grant::Allowed => Answer::Allow,
            Grant::Denied => Answer::Deny,
        };
        entry.rights.answer(r, answer);
    }
}

/// Schreibt den Zustand von `entry` (mit `slot`) unter `key` in `out`: Rechte, Einstellungen,
/// Schalter, dazu Autor, Rechner und Herkunft des laufenden Fundorts (ohne startbaren die in `out`
/// gespeicherten). Ein Plug-in in Voreinstellung (an, keine Rechte, keine Einstellungen) fehlt.
fn store_state(out: &mut BTreeMap<String, PluginState>, e: &PluginEntry, s: &Slot, key: &str) {
    // Unbekannte Rechte (aus einer neueren Programmversion) bleiben erhalten.
    let mut rights: BTreeMap<String, String> = out
        .get(key)
        .map(|c| {
            c.rights
                .iter()
                .filter(|(k, _)| Right::from_id(k).is_none())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    for (r, g) in e.rights.saved() {
        let g = match g {
            Grant::Allowed => "allowed",
            Grant::Denied => "denied",
        };
        rights.insert(r.id().to_string(), g.to_string());
    }
    // Autor, Rechner und Herkunft des laufenden Fundorts (ohne startbaren die gespeicherten).
    let (author, net_hosts, source) = match active_found(e) {
        Some(f) => (
            Some(f.manifest.author.clone()),
            f.manifest.net_hosts.clone(),
            Some(f.source().to_config()),
        ),
        None => out
            .get(key)
            .map(|c| (c.author.clone(), c.net_hosts.clone(), c.source.clone()))
            .unwrap_or_default(),
    };
    let c = PluginState {
        enabled: s.enabled,
        rights,
        author,
        net_hosts,
        source,
        settings: s.settings.clone(),
    };
    if c.enabled && c.rights.is_empty() && c.settings.is_empty() {
        out.remove(key);
    } else {
        out.insert(key.to_string(), c);
    }
}

/// Alle Plug-ins des Programms: Fundorte, Zustand, Instanzen und das Ereignis-Postfach.
pub struct PluginHost {
    places: Places,
    /// Die Laufzeit samt Epochen-Takt; erst angelegt, wenn das erste Plug-in startet.
    engine: Option<Result<Arc<Engine>, String>>,
    /// Die zweite Laufzeit für Entwicklungs-Plug-ins ([`Engine::new_dev`], mit Namen und Zeilen im
    /// Stacktrace); erst angelegt, wenn das erste Entwicklungs-Plug-in startet.
    dev_engine: Option<Result<Arc<Engine>, String>>,
    entries: Vec<PluginEntry>,
    slots: Vec<Slot>,
    /// Der Stand aus der Konfiguration (auch für Plug-ins, die gerade nicht gefunden werden).
    base: BTreeMap<String, PluginState>,
    outbox: Vec<HostEvent>,
    next_generation: u64,
    /// Design, Einheit, Dezimalzeichen und Sprache für `host-info` und `on-environment`.
    environment: runtime::Environment,
    /// Die Umgebung hat sich seit der letzten Zustellung geändert.
    environment_changed: bool,
    /// Wächst mit jeder Änderung der Umgebung; Instanzen merken sich den Stand ([`Slot::env_seen`]).
    env_generation: u64,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
    /// Die Dienste des Programms ([`set_services`](Self::set_services)).
    services: Option<Services>,
    /// Lesender Zugriff der Jobs auf Dateigriffe ([`set_job_files`](Self::set_job_files)).
    job_files: jobs::SharedJobFiles,
    /// Fertige Jobs, in der Reihenfolge ihres Endes ([`take_finished_jobs`](Self::take_finished_jobs)).
    finished: Vec<FinishedJob>,
    /// Datenordner entfernter Plug-ins, die im Hintergrund gelöscht werden ([`Self::uninstall`]).
    deletions: Vec<(String, std::thread::JoinHandle<Result<(), String>>)>,
    /// Die Entwicklungsordner (Entwicklermodus) mit der zuletzt bekannten Kennung, höchstens einer
    /// je Kennung. Bleiben auch, wenn der Ordner verschwindet (der Eintrag zeigt dann den Grund).
    dev: Vec<(PathBuf, String)>,
    /// Test-Haken ([`Self::set_start_hook`]): läuft im Start-Faden, nachdem der Datenordner
    /// angelegt ist und bevor `init` läuft.
    start_hook: Option<StartHook>,
}

/// Ein Test-Haken im Start-Faden (siehe [`PluginHost::set_start_hook`]).
#[doc(hidden)]
pub type StartHook = Arc<dyn Fn() + Send + Sync>;

impl PluginHost {
    /// Durchsucht die Fundorte; die Laufzeit (mit ihrem Epochen-Takt) entsteht erst, wenn das erste
    /// Plug-in startet ([`start_all`](Self::start_all)).
    pub fn new(places: Places) -> PluginHost {
        let entries = scan_entries(&places, &[]);
        let slots = entries.iter().map(|_| Slot::new()).collect();
        let (tx, rx) = std::sync::mpsc::channel();
        PluginHost {
            places,
            engine: None,
            dev_engine: None,
            entries,
            slots,
            base: BTreeMap::new(),
            outbox: Vec::new(),
            next_generation: 1,
            environment: runtime::Environment {
                theme: runtime::Theme::Light,
                unit: runtime::LengthUnit::Mm,
                decimal: ".".to_string(),
                language: "en".to_string(),
            },
            environment_changed: false,
            env_generation: 0,
            tx,
            rx,
            services: None,
            job_files: Arc::new(Mutex::new(None)),
            finished: Vec::new(),
            deletions: Vec::new(),
            dev: Vec::new(),
            start_hook: None,
        }
    }

    /// Nur für Tests: `hook` läuft in jedem folgenden Start-Faden, nachdem er den Datenordner
    /// angelegt hat und bevor `init` läuft. Ein Test hält den Faden dort an und macht so
    /// Wettrennen mit dem Start (etwa das Entfernen) wiederholbar.
    #[doc(hidden)]
    pub fn set_start_hook(&mut self, hook: StartHook) {
        self.start_hook = Some(hook);
    }

    /// Übergibt den lesenden Zugriff der Jobs auf die Dateigriffe der Plug-ins (gilt auch für
    /// schon laufende Instanzen).
    pub fn set_job_files(&mut self, files: Arc<dyn JobFiles>) {
        *lock(&self.job_files) = Some(files);
    }

    /// Bricht den Job `id` von `plugin` ab (unbekannt: nichts). Wartet er noch, endet er sofort
    /// mit `cancelled`; läuft er, sieht er das Merkmal und endet spätestens nach
    /// [`jobs::CANCEL_GRACE`] hart.
    pub fn cancel_job(&mut self, plugin: &str, id: u64) {
        let Some(i) = self.running(plugin) else {
            return;
        };
        let jobs = self.slots[i]
            .mailbox
            .as_ref()
            .and_then(|mb| lock(mb).jobs.clone());
        if let Some(j) = jobs {
            j.cancel(id);
        }
    }

    /// Fertige Jobs (Reihenfolge des Endes); die App stellt sie in Task 10 zu.
    pub fn take_finished_jobs(&mut self) -> Vec<FinishedJob> {
        std::mem::take(&mut self.finished)
    }

    /// Ruft `on-job` als schreibenden Aufruf (Grenzen wie ein Befehl) mit den Diensten des
    /// Programms ([`set_services`](Self::set_services), also des aktiven Tabs) – derselbe Weg
    /// wie [`run_command_in`](Self::run_command_in). `outcome` hat das Programm entschieden
    /// (etwa `stale`). Läuft das Plug-in nicht mehr, geschieht nichts.
    pub fn deliver_job(&mut self, job: FinishedJob, outcome: JobOutcome) {
        let Some(i) = self.running(&job.plugin) else {
            return;
        };
        // Nur die Instanz, die ihn gestartet hat: eine neue kennt die Id nicht (und vergibt
        // dieselben Ids von vorn).
        if self.slots[i].generation != job.generation {
            return;
        }
        // Ab jetzt zählt der Job nicht mehr bei `jobs::MAX_UNDELIVERED`.
        let jobs = self.slots[i]
            .mailbox
            .as_ref()
            .and_then(|mb| lock(mb).jobs.clone());
        if let Some(j) = jobs {
            j.delivered(job.id);
        }
        let outcome = outcome.to_wit();
        self.call_as(i, Mode::Write, |inst| inst.on_job(job.id, &outcome));
    }

    /// Holt Fortschritt und Ende der Jobs von Eintrag `i` ab (und das Protokoll ihrer Fäden).
    fn poll_jobs(&mut self, i: usize) {
        let Some(mb) = self.slots[i].mailbox.clone() else {
            return;
        };
        if self.slots[i].instance.is_none() {
            return;
        }
        let jobs = lock(&mb).jobs.clone();
        let Some(jobs) = jobs else {
            return;
        };
        let plugin = self.entries[i].id.clone();
        for m in jobs.poll() {
            match m {
                jobs::Meldung::Fortschritt {
                    id,
                    label,
                    fraction,
                    queued,
                } => self.outbox.push(HostEvent::JobProgress {
                    plugin: plugin.clone(),
                    id,
                    label,
                    fraction,
                    queued,
                }),
                jobs::Meldung::Ende(f) => {
                    self.outbox.push(HostEvent::JobEnded {
                        plugin: plugin.clone(),
                        id: f.id,
                    });
                    self.finished.push(f);
                }
            }
        }
        self.drain(i);
    }

    /// Die Instanz von Eintrag `i` endet: alle Jobs hart beenden, ohne Ergebnis (auch schon
    /// fertige, noch nicht zugestellte verfallen); ihre Balken verschwinden.
    fn end_jobs(&mut self, i: usize) {
        let jobs = self.slots[i]
            .mailbox
            .as_ref()
            .and_then(|mb| lock(mb).jobs.take());
        let id = self.entries[i].id.clone();
        self.finished.retain(|f| f.plugin != id);
        let Some(jobs) = jobs else {
            return;
        };
        let (ids, alle) = jobs.kill_all();
        for job in ids {
            self.outbox.push(HostEvent::JobEnded {
                plugin: id.clone(),
                id: job,
            });
        }
        if !alle {
            self.outbox.push(HostEvent::Log {
                plugin: id,
                level: Level::Warning,
                text: tr!("plugin-job-threads-left"),
            });
        }
    }

    /// Übergibt die Dienste des Programms (Dokument, Dateien, Ordner, Modell). Sie gelten ab dem
    /// nächsten Aufruf eines Plug-ins; erst mit ihnen sind `fs-folder`, `model-read` und
    /// `model-write` verfügbar, soweit sie sie anbieten ([`HostServices::offers`]).
    pub fn set_services(&mut self, services: Box<dyn HostServices>) {
        self.services = Some(Arc::new(Mutex::new(services)));
    }

    /// Setzt diese Programmversion das Recht um? `net` immer, `fs-folder`, `model-read` und
    /// `model-write` nur mit Diensten, die sie anbieten.
    pub fn right_available(&self, right: Right) -> bool {
        right.available() || self.offered().contains(&right)
    }

    /// Ist `right` für das Plug-in `id` erteilt (im Manifest genannt, von dieser Programmversion
    /// umgesetzt und vom Nutzer dauerhaft erlaubt)? „Nur diesmal“ zählt hier nicht, dafür
    /// [`allowed_now`](Self::allowed_now). Unbekannte oder nicht startbare Plug-ins: `false`.
    pub fn granted(&self, id: &str, right: Right) -> bool {
        let Some(e) = self.index(id).map(|i| &self.entries[i]) else {
            return false;
        };
        let Some(found) = e.active.and_then(|a| e.found.get(a)) else {
            return false;
        };
        e.rights
            .decide_with(&found.manifest.rights, right, self.right_available(right))
            == Some(Grant::Allowed)
    }

    /// Darf die laufende Instanz von `id` `right` jetzt nutzen: dauerhaft erlaubt oder „Nur
    /// diesmal“ (bei `fs-folder`/`model-read`/`model-write` bis zum Ende der Instanz)? Für das
    /// Programm: `on-model` geht nur an Plug-ins, die das Modell lesen dürfen. Nicht laufend:
    /// `false`.
    pub fn allowed_now(&self, id: &str, right: Right) -> bool {
        let Some(i) = self.running(id) else {
            return false;
        };
        self.slots[i]
            .mailbox
            .as_ref()
            .is_some_and(|mb| lock(mb).allowed(right))
    }

    /// Bisherige Zeit der Instanz von Eintrag `i` in Programmdiensten.
    fn service_time(&self, i: usize) -> std::time::Duration {
        self.slots[i]
            .instance
            .as_ref()
            .map_or(std::time::Duration::ZERO, Instance::service_time)
    }

    /// Die Rechte, die die Dienste umsetzen.
    fn offered(&self) -> BTreeSet<Right> {
        let Some(s) = &self.services else {
            return BTreeSet::new();
        };
        let s = lock(s);
        [Right::FsFolder, Right::ModelRead, Right::ModelWrite]
            .into_iter()
            .filter(|r| s.offers(*r))
            .collect()
    }

    /// Die Fundorte, die dieser Host durchsucht hat.
    pub fn places(&self) -> &Places {
        &self.places
    }

    /// Alle Plug-ins, nach Kennung sortiert.
    pub fn entries(&self) -> &[PluginEntry] {
        &self.entries
    }

    /// Setzt nur die Sprache der gemerkten Umgebung, ohne `on-environment` auszulösen (Start des
    /// Programms und Tests). Im laufenden Betrieb gilt [`set_environment`](Self::set_environment):
    /// nur das erreicht auch laufende Plug-ins.
    pub fn set_language(&mut self, language: &str) {
        self.environment.language = language.to_string();
    }

    /// Merkt Design, Längeneinheit, Dezimalzeichen und Sprache: für `host-info` später gestarteter
    /// Instanzen und für [`deliver_environment`](Self::deliver_environment). Die Sprache gilt auch
    /// für die Beschriftungen und, nach der Zustellung, für `i18n`/`ui.status` laufender
    /// Instanzen. Mehrere Änderungen vor der Zustellung (etwa in einem Bild) werden eine.
    pub fn set_environment(&mut self, e: runtime::Environment) {
        if self.environment != e {
            self.environment = e;
            self.environment_changed = true;
            self.env_generation += 1;
        }
    }

    /// Meldet die gemerkte Umgebung (`on-environment`, Frist: Oberfläche) an jede laufende
    /// Instanz, wenn sie sich seit der letzten Zustellung geändert hat; sonst nichts. `true`,
    /// wenn sie zugestellt wurde (auch ohne laufendes Plug-in: die Zwischenspeicher des Programms
    /// sind dann trotzdem veraltet) und wenn eine zuvor ladende Instanz sie jetzt nachgeholt hat.
    /// Kein Nutzeraufruf: die Zwischenablage bleibt gesperrt.
    pub fn deliver_environment(&mut self) -> bool {
        let changed = std::mem::take(&mut self.environment_changed);
        let mut delivered = false;
        let e = self.environment.clone();
        for i in 0..self.entries.len() {
            // Nur laufende Instanzen; eine ladende holt es nach, sobald sie läuft (ihre
            // `host-info` kennt den Stand vom Start).
            if self.entries[i].state == EntryState::Running
                && self.slots[i].env_seen != self.env_generation
            {
                self.slots[i].env_seen = self.env_generation;
                self.call_as(i, Mode::Read, |inst| inst.on_environment(&e));
                delivered = true;
            }
        }
        // Auch eine späte Zustellung (die Instanz lud bei der Änderung noch) zählt: die
        // Zwischenspeicher des Programms müssen dann ebenfalls leer.
        changed || delivered
    }

    /// Übernimmt den gespeicherten Zustand und startet alle eingeschalteten Plug-ins im
    /// Hintergrund. Vorher versucht es, liegen gebliebene alte Ordner früherer Installationen zu
    /// löschen ([`places::remove_stale_olds`]). Danach räumt ein Hintergrund-Thread den
    /// Zwischenspeicher auf ([`places::prune_cache`]: Einträge, die keinem gefundenen Plug-in mehr
    /// gehören).
    pub fn start_all(&mut self, states: &BTreeMap<String, PluginState>) {
        self.base = states.clone();
        // Reste früherer Installationen, die sich damals nicht löschen ließen (vor jedem Start,
        // also bevor eine Installation laufen kann).
        places::remove_stale_olds(&self.places);
        for i in 0..self.entries.len() {
            self.apply_state(i, states);
            if self.slots[i].enabled && self.entries[i].state == EntryState::Off {
                self.start(i);
            }
        }
        self.prune_cache();
    }

    /// Startet [`places::prune_cache`] im Hintergrund (mit der Laufzeit, falls schon eine läuft).
    fn prune_cache(&self) {
        let engine = match &self.engine {
            Some(Ok(e)) => Some(Arc::clone(e)),
            _ => None,
        };
        let cache = self.places.cache.clone();
        let dirs: Vec<PathBuf> = self
            .entries
            .iter()
            .flat_map(|e| {
                // Entwicklungsordner liegen nie im Zwischenspeicher.
                e.found
                    .iter()
                    .filter(|f| f.origin != places::Origin::Dev)
                    .map(|f| f.dir.clone())
            })
            .collect();
        let _ = std::thread::Builder::new()
            .name("plugin-cache-cleanup".into())
            .spawn(move || places::prune_cache(engine.as_deref(), &cache, &dirs));
    }

    /// Läuft die Laufzeit (und mit ihr der Epochen-Takt)? Erst, seit ein Plug-in gestartet wurde.
    pub fn runtime_started(&self) -> bool {
        matches!(self.engine, Some(Ok(_))) || matches!(self.dev_engine, Some(Ok(_)))
    }

    /// Wie viele Meldungen aus `ui.status` ([`HostEvent::Status`]) bis zum nächsten
    /// [`poll`](Self::poll) im Ausgang liegen. Sie bleiben dort in Reihenfolge und fallen nicht
    /// heraus: Das Programm zählt vor und nach einem Aufruf und weiß so, aus welchem Tab oder
    /// Fenster eine Meldung kam.
    pub fn pending_statuses(&self) -> usize {
        self.outbox
            .iter()
            .filter(|e| matches!(e, HostEvent::Status { .. }))
            .count()
    }

    /// Warten Ergebnisse auf die Zustellung beim nächsten [`poll`](Self::poll)? Dann muss das
    /// Programm bald wieder zeichnen, auch wenn sonst nichts geschieht.
    pub fn has_pending(&self) -> bool {
        !self.outbox.is_empty()
            || !self.finished.is_empty()
            || !self.deletions.is_empty()
            || self.slots.iter().any(|s| {
                s.instance.is_some()
                    && s.mailbox.as_ref().is_some_and(|mb| {
                        let mb = lock(mb);
                        // Laufende und wartende Jobs: ihr Fortschritt, Nachrücken und Ende kommen
                        // nur über `poll`.
                        !mb.deliveries.is_empty() || mb.jobs.as_ref().is_some_and(|j| j.busy())
                    })
            })
    }

    /// Durchsucht die Fundorte neu (nach Installieren oder Entfernen). Plug-ins, deren aktiver
    /// Ordner gleich blieb (Ordner und Version), laufen weiter; geänderte werden beendet und neu
    /// gestartet (neue Generation), verschwundene beendet, neue mit `states` übernommen und,
    /// wenn eingeschaltet, gestartet. Schalter schon bekannter Plug-ins bleiben, wie sie in dieser
    /// Sitzung sind; Ausfallzähler und Rechte auch, solange der aktive Ordner gleich blieb. Sonst
    /// beginnt der Ausfallzähler bei null (auch ein angehaltenes Plug-in startet wieder), und die
    /// Rechte bleiben nur nach [`Rights::carry_over`] (gleicher Autor, gleiche Herkunft, gleiche
    /// Rechner).
    pub fn rescan(&mut self, states: &BTreeMap<String, PluginState>) {
        // Den Stand dieser Sitzung behalten, auch für Plug-ins, die gleich verschwinden.
        let mut base = self.plugin_states();
        for (k, v) in states {
            base.entry(k.clone()).or_insert_with(|| v.clone());
        }
        self.base = base;
        let mut fresh = scan_entries(&self.places, &self.dev);
        // Ändert sich die Kennung im Manifest eines Entwicklungsordners, folgt ihm sein Eintrag.
        let mut changed = Vec::new();
        for (k, (dir, id)) in self.dev.iter_mut().enumerate() {
            let known = fresh.iter().flat_map(|e| &e.found).find(|f| {
                f.origin == places::Origin::Dev && f.dir == *dir && !f.manifest.api.is_empty()
            });
            if let Some(f) = known
                && *id != f.manifest.id
            {
                id.clone_from(&f.manifest.id);
                changed.push(k);
            }
        }
        // Weiter höchstens ein Entwicklungsordner je Kennung: der Ordner mit der neuen Kennung
        // ersetzt einen anderen derselben Kennung (wie bei `add_dev`; ändern zwei auf dieselbe,
        // gilt der spätere).
        if !changed.is_empty() {
            let ids: Vec<String> = self.dev.iter().map(|(_, i)| i.clone()).collect();
            let keep: Vec<bool> = (0..ids.len())
                .map(|k| {
                    !changed
                        .iter()
                        .any(|&c| c != k && ids[c] == ids[k] && (!changed.contains(&k) || c > k))
                })
                .collect();
            if keep.contains(&false) {
                let mut k = 0;
                self.dev.retain(|_| {
                    k += 1;
                    keep[k - 1]
                });
                fresh = scan_entries(&self.places, &self.dev);
            }
        }
        // Beenden, was wegfällt oder sich ändert.
        for i in 0..self.entries.len() {
            let keep = fresh
                .iter()
                .find(|f| f.id == self.entries[i].id)
                .is_some_and(|f| active_key(f) == active_key(&self.entries[i]));
            if !keep {
                self.stop_instance(i);
            }
        }
        let mut old: BTreeMap<String, (PluginEntry, Slot)> = std::mem::take(&mut self.entries)
            .into_iter()
            .zip(std::mem::take(&mut self.slots))
            .map(|(e, s)| (e.id.clone(), (e, s)))
            .collect();
        let mut to_start = Vec::new();
        for mut entry in fresh {
            let i = self.entries.len();
            match old.remove(&entry.id) {
                Some((before, mut slot)) => {
                    let unchanged = active_key(&before) == active_key(&entry);
                    // Wechselt der Eintrag zwischen Entwicklungsordner und installiertem Stand,
                    // wechselt auch sein Zustand (`dev/<id>` gegen `<id>`): der alte steht schon
                    // in `base` (aus `plugin_states` oben), der des neuen Schlüssels wird geladen.
                    let switched = before.state_key() != entry.state_key();
                    if switched {
                        slot.enabled = true;
                        slot.settings.clear();
                        load_state(&mut entry, &mut slot, &self.base);
                    }
                    let old = active_found(&before).map(|f| (&f.manifest, f.source()));
                    entry.rights = match (switched, unchanged, active_found(&entry)) {
                        (true, _, _) => entry.rights,
                        (false, false, Some(new)) => before.rights.carry_over(
                            old.as_ref().map(|(m, s)| (*m, s)),
                            &new.manifest,
                            &new.source(),
                        ),
                        _ => before.rights,
                    };
                    if unchanged {
                        entry.failures = before.failures;
                        if entry.active.is_some() {
                            entry.state = before.state;
                        }
                    } else if entry.active.is_some() {
                        // Ein anderer Stand (Ordner oder Version) beginnt ohne Ausfälle.
                        entry.state = EntryState::Off;
                        if slot.enabled {
                            to_start.push(i);
                        }
                    }
                    self.entries.push(entry);
                    self.slots.push(slot);
                }
                None => {
                    self.entries.push(entry);
                    self.slots.push(Slot::new());
                    self.apply_state(i, &self.base.clone());
                    if self.slots[i].enabled {
                        to_start.push(i);
                    }
                }
            }
        }
        for i in to_start {
            if self.entries[i].state == EntryState::Off {
                self.start(i);
            }
        }
    }

    /// Übernimmt Schalter, Einstellungen und Rechte für Eintrag `i` aus `states`. Die Rechte
    /// nur nach [`Rights::carry_over_from`] gegen den aktiven Fundort (gespeicherter Autor,
    /// Rechner und Herkunft); ohne startbaren Fundort keine.
    fn apply_state(&mut self, i: usize, states: &BTreeMap<String, PluginState>) {
        load_state(&mut self.entries[i], &mut self.slots[i], states);
    }

    /// Der zu speichernde Zustand: der Stand aus `start_all`/`rescan`, darüber der aktuelle jedes
    /// gefundenen Plug-ins. Plug-ins in Voreinstellung (an, keine Rechte, keine Einstellungen)
    /// fehlen.
    pub fn plugin_states(&self) -> BTreeMap<String, PluginState> {
        let mut out = self.base.clone();
        for (e, s) in self.entries.iter().zip(&self.slots) {
            store_state(&mut out, e, s, &e.state_key());
        }
        out
    }

    /// Holt fertig gestartete Instanzen ab, stellt wartende Ergebnisse zu (`on-result`, Frist:
    /// Oberfläche) und gibt alle angefallenen Ereignisse zurück.
    ///
    /// Je Plug-in gilt ein Budget: höchstens [`MAX_DELIVERIES_PER_POLL`] Zustellungen und
    /// zusammen [`POLL_BUDGET`] Rechenzeit (eine angefangene Zustellung läuft bis zu ihrer Frist;
    /// Zeit in Programmdiensten zählt nicht), dazu höchstens 2 s Wanduhrzeit samt Diensten; der
    /// Rest kommt beim nächsten `poll`. Bleibt in [`MAX_OVERLOADED_POLLS`] Aufrufen hintereinander
    /// Arbeit liegen, weil die Zeit nicht reichte, oder dauert ein Bild 2 s oder länger, fällt das
    /// Plug-in nach so vielen Bildern aus („zu viel Arbeit“).
    pub fn poll(&mut self) -> Vec<HostEvent> {
        self.poll_deletions(None);
        while let Ok(loaded) = self.rx.try_recv() {
            self.finish_start(loaded);
        }
        for i in 0..self.slots.len() {
            self.poll_jobs(i);
        }
        for i in 0..self.slots.len() {
            let Some(mb) = self.slots[i].mailbox.clone() else {
                continue;
            };
            if self.slots[i].instance.is_none() {
                continue;
            }
            // Nur was jetzt da ist; was dabei neu anfällt, kommt beim nächsten `poll`.
            let mut due = lock(&mb).take_deliveries().into_iter();
            // Das Budget misst nur die Rechenzeit des Plug-ins, nicht die Zeit in Programmdiensten
            // (dieselbe Gutschrift wie bei der Frist).
            let start = std::time::Instant::now();
            let service_start = self.service_time(i);
            let mut delivered = 0;
            let mut alive = true;
            let mut used = std::time::Duration::ZERO;
            for (request, result) in due.by_ref() {
                if !self.call(i, |inst| inst.on_result(request, result)) {
                    alive = false;
                    break;
                }
                delivered += 1;
                used = start
                    .elapsed()
                    .saturating_sub(self.service_time(i).saturating_sub(service_start));
                // Zusätzlich eine feste Wanduhr-Grenze: sonst hielte ein Plug-in mit langsamen
                // Diensten (je Zustellung knapp unter der Frist) die Oberfläche jedes Bild lange auf.
                if delivered >= MAX_DELIVERIES_PER_POLL
                    || used >= POLL_BUDGET
                    || start.elapsed() >= CallKind::Ui.max_wall()
                {
                    break;
                }
            }
            if !alive {
                continue;
            }
            let mut mb = lock(&mb);
            mb.requeue(due.collect());
            // Ein Bild über der Wanduhr-Grenze zählt immer als Überlast.
            let overloaded = (used >= POLL_BUDGET && !mb.deliveries.is_empty())
                || start.elapsed() >= CallKind::Ui.max_wall();
            drop(mb);
            let slot = &mut self.slots[i];
            slot.overloaded = if overloaded {
                slot.overloaded.saturating_add(1)
            } else {
                0
            };
            if slot.overloaded >= MAX_OVERLOADED_POLLS {
                self.fail(i, FailKind::Timeout, tr!("plugin-too-much-work"));
            }
        }
        std::mem::take(&mut self.outbox)
    }

    /// Führt den Befehl `command` des laufenden Plug-ins `plugin` aus (beide Kennungen werden
    /// genau verglichen; eine Kennung mit Punkten lässt sich so nicht mit einer anderen
    /// verwechseln).
    pub fn run_command(&mut self, plugin: &str, command: &str) {
        self.run_command_in(
            plugin,
            command,
            CommandContext {
                workspace: None,
                target: None,
            },
        );
    }

    /// Wie [`PluginHost::run_command`], mit Arbeitsbereich und Ziel des Aufrufs (`ctx`).
    pub fn run_command_in(&mut self, plugin: &str, command: &str, ctx: CommandContext) {
        if let Some(i) = command_target(&self.entries, &self.slots, plugin, command) {
            self.call_user(i, Mode::Write, |inst| inst.run_command_in(command, &ctx));
        }
    }

    /// Meldet ein Ereignis eines Dialogs an sein Plug-in.
    pub fn dialog_event(&mut self, plugin: &str, dialog: &str, ev: DialogEvent) {
        if let Some(i) = self.running(plugin) {
            self.call_user(i, Mode::Write, |inst| inst.handle_dialog(dialog, ev));
        }
    }

    /// Meldet ein Ereignis des Dokuments (`on-document`, Frist: Oberfläche).
    pub fn deliver_document_event(&mut self, id: &str, e: DocumentEvent) {
        if let Some(i) = self.running(id) {
            self.call_as(i, Mode::Read, |inst| inst.on_document(e));
        }
    }

    /// Lässt das Plug-in einen Abschnitt mit älterem Schema umschreiben (`section-upgrade`, Frist:
    /// Befehl). Ein Fehler des Plug-ins und ein zu großes Ergebnis (bis 1 MiB über
    /// [`services::MAX_BYTES`]) kommen als Text zurück (kein Ausfall); ein noch größeres wird nicht
    /// gehoben und ist wie jeder Ausfall einer, der als sein Grund zurückkommt.
    pub fn upgrade_section(
        &mut self,
        id: &str,
        old_schema: u32,
        bytes: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let Some(i) = self.running(id) else {
            return Err(tr!("plugin-not-running"));
        };
        let out = self
            .invoke(i, Mode::Read, |inst| {
                inst.section_upgrade(old_schema, &bytes)
            })
            .map_err(|e| e.to_string())?;
        check_size(out.len())?;
        Ok(out)
    }

    /// Der Baum des Plug-ins (`tree`, Frist: Oberfläche), geprüft ([`services::MAX_TREE_NODES`]
    /// und die übrigen Grenzen). Ein Baum über den Grenzen ist ein Fehler des Plug-ins
    /// ([`PluginError::Plugin`], dazu ein Protokolleintrag), kein Ausfall. Ausnahme ist die
    /// Gesamtgrenze [`services::MAX_TREE_BYTES`] (16 MiB, Teil des Vertrags): einen größeren Baum
    /// hebt das Programm gar nicht; das ist ein Ausfall mit dem Grund „Der Baum ist größer als
    /// 16 MiB“.
    pub fn tree(&mut self, id: &str) -> Result<Vec<TreeNode>, PluginError> {
        let Some(i) = self.running(id) else {
            return Err(PluginError::Load(tr!("plugin-not-running")));
        };
        let mut nodes = self.invoke(i, Mode::Read, |inst| inst.tree())?;
        if let Err(text) = check_tree(&nodes) {
            self.outbox.push(HostEvent::Log {
                plugin: id.to_string(),
                level: Level::Warning,
                text: text.clone(),
            });
            return Err(PluginError::Plugin(text));
        }
        clip_tooltips(&mut nodes);
        Ok(nodes)
    }

    /// Meldet ein Ereignis eines Baumknotens (`on-tree`, Frist: Oberfläche).
    pub fn tree_event(&mut self, id: &str, node: &str, e: TreeEvent) {
        if let Some(i) = self.running(id) {
            // Auswählen liest nur; Sichtbarkeit und Befehle dürfen das Dokument ändern.
            let mode = if e == TreeEvent::Select {
                Mode::Read
            } else {
                Mode::Write
            };
            self.call_as(i, mode, |inst| inst.on_tree(node, e));
        }
    }

    /// Ruft `on-edit-body` beim laufenden Plug-in `plugin` (schreibender Aufruf, Frist: Befehl):
    /// der Nutzer will den Körper `body` bearbeiten, `params` sind die gespeicherten Werte des
    /// Plug-ins. `false`, wenn es nicht läuft (nicht installiert, aus, ausgefallen, lädt); dann
    /// meldet das Programm, dass Bearbeiten erst wieder mit dem Plug-in geht. Ein Fehler des
    /// Plug-ins kommt wie bei einem Befehl als Meldung.
    pub fn edit_body(&mut self, plugin: &str, body: u64, params: Vec<u8>) -> bool {
        let Some(i) = self.running(plugin) else {
            return false;
        };
        self.call_user(i, Mode::Write, |inst| inst.on_edit_body(body, &params));
        true
    }

    /// Meldet geänderte Skizzen (`on-model`, Frist: Oberfläche).
    pub fn model_changed(&mut self, id: &str, changed: Vec<u64>) {
        if let Some(i) = self.running(id) {
            self.call_as(i, Mode::Read, |inst| inst.on_model(&changed));
        }
    }

    /// Der Eintrag des laufenden Plug-ins `plugin`, wenn es den Arbeitsbereich `workspace`
    /// angemeldet hat.
    fn workspace_target(&self, plugin: &str, workspace: &str) -> Result<usize, PluginError> {
        let i = self
            .running(plugin)
            .ok_or_else(|| PluginError::Load(tr!("plugin-not-running")))?;
        if !self.slots[i].workspaces.iter().any(|w| w.id == workspace) {
            return Err(PluginError::Load(unknown_workspace(workspace)));
        }
        Ok(i)
    }

    /// Meldet ein Ereignis der Zeichenfläche (`on-canvas`, synchron, Frist: Oberfläche). Das
    /// Programm fasst die Bewegungen eines Bildes vorher zur letzten zusammen. `ReadOnly` (für
    /// `tool-ended(cancelled)`) erlaubt keine Änderung am Dokument; eine am Ende offene
    /// Transaktion wird verworfen. Ein Fehler des Plug-ins wird eine Meldung und kommt zurück,
    /// ein Ausfall stoppt die Instanz. Braucht das Plug-in über die letzten
    /// [`canvas::STATS_RING`] Ereignisse im Mittel mehr als [`canvas::SLOW_LIMIT_MS`] (ohne Zeit
    /// in Diensten), steht einmal je Instanz ein Hinweis im Protokoll.
    pub fn canvas_event(
        &mut self,
        plugin: &str,
        workspace: &str,
        e: CanvasEvent,
        mode: CanvasMode,
    ) -> Result<(), PluginError> {
        let i = self.workspace_target(plugin, workspace)?;
        let mode = match mode {
            CanvasMode::Write => Mode::Write,
            CanvasMode::ReadOnly => Mode::Read,
        };
        // Nur eine Handlung des Nutzers (Klick, Taste, Esc, Kontextmenü, Ziehen beendet) erlaubt
        // das Schreiben in die Zwischenablage. Bewegung, Ansicht, Auswahl, Werkzeugende und
        // Aktivieren/Deaktivieren kommen ohne Handlung (oder vom Programm): ins Dokument
        // schreiben bleibt dort erlaubt, in die Zwischenablage nicht.
        let user = mode == Mode::Write
            && matches!(
                e,
                CanvasEvent::PointerDown(_)
                    | CanvasEvent::PointerUp(_)
                    | CanvasEvent::Key(_)
                    | CanvasEvent::Escape
                    | CanvasEvent::Context(_)
                    | CanvasEvent::DragFinished(_)
            );
        let mut dauer = None;
        let r = self.invoke_with(i, mode, user, |inst| {
            let dienste = inst.service_time();
            let start = std::time::Instant::now();
            let r = inst.on_canvas(workspace, &e);
            let im_dienst = inst.service_time().saturating_sub(dienste);
            dauer = Some(start.elapsed().saturating_sub(im_dienst));
            r
        });
        match &r {
            Err(PluginError::Plugin(text)) => self.outbox.push(HostEvent::Message {
                plugin: plugin.to_string(),
                level: Level::Error,
                text: text.clone(),
            }),
            Err(_) => return r,
            Ok(()) => {}
        }
        if let Some(ms) = dauer.and_then(|d| self.slots[i].canvas.record(d)) {
            let name = active_found(&self.entries[i])
                .map_or_else(|| plugin.to_string(), |f| f.manifest.name.clone());
            self.outbox.push(HostEvent::Log {
                plugin: plugin.to_string(),
                level: Level::Warning,
                text: tr!(
                    "plugin-canvas-slow",
                    plugin = name,
                    ms = ms.to_string(),
                    limit = canvas::SLOW_LIMIT_MS.to_string()
                ),
            });
        }
        r
    }

    /// Der Baum eines Arbeitsbereichs (`workspace-tree`, Frist: Oberfläche), geprüft wie
    /// [`tree`](Self::tree).
    pub fn workspace_tree(
        &mut self,
        plugin: &str,
        workspace: &str,
    ) -> Result<Vec<TreeNode>, PluginError> {
        let i = self.workspace_target(plugin, workspace)?;
        let mut nodes = self.invoke(i, Mode::Read, |inst| inst.workspace_tree(workspace))?;
        if let Err(text) = check_tree(&nodes) {
            self.outbox.push(HostEvent::Log {
                plugin: plugin.to_string(),
                level: Level::Warning,
                text: text.clone(),
            });
            return Err(PluginError::Plugin(text));
        }
        clip_tooltips(&mut nodes);
        Ok(nodes)
    }

    /// Das Kontextmenü der Zeichenfläche an `at` für die Treffer `ids` (`context-menu`, Frist:
    /// Oberfläche, nur lesend), geprüft mit [`check_menu`]. Ein Ausfall (Absturz, Frist, zu große
    /// Antwort) stoppt die Instanz wie sonst und ergibt kein Menü; ebenso ein Plug-in, das nicht
    /// läuft oder den Arbeitsbereich nicht angemeldet hat. Wurde gekürzt, steht einmal je Start
    /// ein Hinweis im Protokoll.
    pub fn context_menu(
        &mut self,
        plugin: &str,
        workspace: &str,
        at: (f64, f64),
        ids: Vec<u64>,
    ) -> Vec<runtime::MenuItem> {
        let Ok(i) = self.workspace_target(plugin, workspace) else {
            return Vec::new();
        };
        let Ok(items) = self.invoke(i, Mode::Read, |inst| inst.context_menu(workspace, at, &ids))
        else {
            return Vec::new();
        };
        let known = |c: &str| self.slots[i].commands.iter().any(|k| k.id == c);
        let (items, cut) = check_menu(items, &known);
        if cut && !self.slots[i].menu_cut_logged {
            self.slots[i].menu_cut_logged = true;
            self.outbox.push(HostEvent::Log {
                plugin: plugin.to_string(),
                level: Level::Warning,
                text: tr!(
                    "plugin-menu-cut",
                    max = MAX_MENU_ITEMS.to_string(),
                    depth = MAX_MENU_DEPTH.to_string()
                ),
            });
        }
        items
    }

    /// Fügt `text` (aus der Zwischenablage) in `target` ein (`on-paste`, Frist:
    /// Oberfläche). Das Programm ruft das nur, wenn der Nutzer Einfügen ausgelöst hat; Text über
    /// [`MAX_CLIPBOARD`] wird nicht gesendet. Das Plug-in darf dabei in die Zwischenablage schreiben.
    pub fn paste(&mut self, plugin: &str, target: ClipTarget, text: &str) {
        if text.len() > MAX_CLIPBOARD {
            return;
        }
        if let Some(i) = self.running(plugin) {
            self.call_user(i, Mode::Write, |inst| inst.on_paste(&target, text));
        }
    }

    /// Kopiert aus `target` (`on-copy`): das Plug-in schreibt mit
    /// `clipboard.write-text` in die Zwischenablage.
    pub fn copy(&mut self, plugin: &str, target: ClipTarget) {
        if let Some(i) = self.running(plugin) {
            self.call_user(i, Mode::Write, |inst| inst.on_copy(&target));
        }
    }

    /// Schneidet aus `target` aus (`on-cut`).
    pub fn cut(&mut self, plugin: &str, target: ClipTarget) {
        if let Some(i) = self.running(plugin) {
            self.call_user(i, Mode::Write, |inst| inst.on_cut(&target));
        }
    }

    /// Der Tooltip des Elements `id` der Zeichenfläche (`tooltip`, Frist: Oberfläche, nur lesend),
    /// gekürzt auf [`MAX_TOOLTIP`] Bytes. Ein Ausfall (Absturz, Frist, zu große Antwort), ein leerer
    /// Text oder ein Plug-in, das nicht läuft oder den Arbeitsbereich nicht
    /// angemeldet hat, ergibt keinen Tooltip.
    pub fn tooltip(&mut self, plugin: &str, workspace: &str, id: u64) -> Option<String> {
        let i = self.workspace_target(plugin, workspace).ok()?;
        let text = self
            .invoke(i, Mode::Read, |inst| inst.tooltip(workspace, id))
            .ok()??;
        (!text.is_empty()).then(|| raw::clip_to(&text, MAX_TOOLTIP))
    }

    /// Der Einstellungsdialog des laufenden Plug-ins `id` (`registration.settings`),
    /// vorbelegt mit den gespeicherten Werten; `None` ohne Einstellungen oder wenn es nicht läuft.
    pub fn settings_dialog(&self, id: &str) -> Option<Dialog> {
        let i = self.running(id)?;
        let d = self.slots[i].settings_dialog.as_ref()?;
        Some(settings::prefill(d, &self.slots[i].settings))
    }

    /// Hat das laufende Plug-in `id` einen Einstellungsdialog (ohne ihn zu bauen)?
    pub fn has_settings(&self, id: &str) -> bool {
        self.running(id)
            .is_some_and(|i| self.slots[i].settings_dialog.is_some())
    }

    /// Die gespeicherten Einstellungen von `id` (leer bei einem unbekannten Plug-in).
    pub fn settings(&self, id: &str) -> BTreeMap<String, String> {
        self.index(id)
            .map(|i| self.slots[i].settings.clone())
            .unwrap_or_default()
    }

    /// Übernimmt die Werte des Einstellungsdialogs nach „OK“: mit den gespeicherten
    /// zusammengeführt ([`settings::merge`], unbekannte Kennungen bleiben), geprüft
    /// ([`settings::check_settings`]), im Zustand gemerkt ([`HostEvent::Changed`]); läuft das
    /// Plug-in, meldet `on-settings` die geänderten Kennungen (nur lesend, Frist:
    /// Oberfläche). Geändert ist, was anders ist als der gespeicherte Wert oder, ohne ihn, als
    /// die Vorgabe des Dialogs; ohne Änderung kein `on-settings`. Über der Grenze bleibt alles,
    /// wie es war.
    pub fn apply_settings(
        &mut self,
        id: &str,
        values: &[(String, FieldValue)],
    ) -> Result<(), String> {
        let i = self.index(id).ok_or_else(|| tr!("plugin-not-running"))?;
        let new = settings::values_to_settings(values);
        let stored = &self.slots[i].settings;
        let (merged, _) = settings::merge(stored, new.clone());
        settings::check_settings(&merged)?;
        // Was das Plug-in bisher sah: die Vorgaben seines Dialogs, darüber die gespeicherten Werte.
        let mut shown = self.slots[i]
            .settings_dialog
            .as_ref()
            .map(settings::defaults)
            .unwrap_or_default();
        shown.extend(stored.iter().map(|(k, v)| (k.clone(), v.clone())));
        let (_, changed) = settings::merge(&shown, new);
        if merged == *stored {
            return Ok(());
        }
        if let Some(mb) = &self.slots[i].mailbox {
            lock(mb).settings = merged.clone();
        }
        self.slots[i].settings = merged;
        self.outbox.push(HostEvent::Changed);
        if !changed.is_empty() && self.entries[i].state == EntryState::Running {
            self.call_as(i, Mode::Read, |inst| inst.on_settings(&changed));
        }
        Ok(())
    }

    /// Meldet ein Ereignis eines Knotens im Baum eines Arbeitsbereichs (`on-workspace-tree`,
    /// Frist: Oberfläche; Auswählen liest nur, wie [`tree_event`](Self::tree_event)).
    pub fn workspace_tree_event(
        &mut self,
        plugin: &str,
        workspace: &str,
        node: &str,
        e: TreeEvent,
    ) {
        if let Ok(i) = self.workspace_target(plugin, workspace) {
            let mode = if e == TreeEvent::Select {
                Mode::Read
            } else {
                Mode::Write
            };
            self.call_as(i, mode, |inst| inst.on_workspace_tree(workspace, node, e));
        }
    }

    /// Das Ergebnis des Datei-Dialogs ([`HostEvent::ChooseFile`]): `Some(griff)` für die gewählte
    /// Datei (das Programm vergibt den Griff und ordnet ihm die Datei zu), `None` für Abbrechen.
    /// Geht beim nächsten `poll` an das Plug-in; andere Generation oder unbekannte Anfrage: still
    /// verworfen.
    pub fn file_chosen(
        &mut self,
        plugin: &str,
        generation: u64,
        request: u64,
        handle: Option<u64>,
    ) {
        let Some(i) = self.running(plugin) else {
            return;
        };
        let Some(mb) = &self.slots[i].mailbox else {
            return;
        };
        let mut mb = lock(mb);
        if mb.generation != generation || mb.file_open != Some(request) {
            return;
        }
        mb.file_open = None;
        match handle {
            Some(h) => {
                mb.add_handle(h);
                mb.deliver(request, RequestResult::File(h));
            }
            None => mb.deliver(request, RequestResult::Cancelled),
        }
    }

    /// Die Antwort des Nutzers auf eine Nachfrage ([`HostEvent::Ask`]). Gehört sie zu einer
    /// anderen Generation oder ist sie unbekannt, wird sie still verworfen. Sie gilt für die
    /// nachfragende Anfrage und die bis dahin wartenden desselben Rechts. „Nur diesmal“
    /// ([`Answer::Once`]) wird nie gespeichert und fragt bei der nächsten Anfrage wieder: Bei
    /// `net` gilt es nur für diese eine Anfrage (und die wartenden), bei `fs-folder` und
    /// `model-read` zusätzlich für die synchronen Dienste (`folder.*`, `model.*`,
    /// `rights.granted`) bis zum Ende dieser Instanz (Neustart, Aus, Ausfall) oder bis zur
    /// nächsten Antwort.
    pub fn answer(&mut self, plugin: &str, generation: u64, request: u64, a: Answer) {
        let Some(i) = self.running(plugin) else {
            return;
        };
        let Some(mb) = self.slots[i].mailbox.clone() else {
            return;
        };
        let mut mb = lock(&mb);
        if mb.generation != generation {
            return;
        }
        let Some(right) = mb
            .asks
            .iter()
            .find(|(_, p)| pending_request(p) == request)
            .map(|(r, _)| *r)
        else {
            return;
        };
        self.entries[i].rights.answer(right, a);
        mb.rights = self.entries[i].rights.clone();
        mb.revoked.remove(&right);
        // `net` fragt je Abruf neu; „Nur diesmal“ gilt dort nur für die wartenden Abrufe.
        if a == Answer::Once && right != Right::Net {
            mb.once.insert(right);
        } else {
            mb.once.remove(&right);
        }
        if a != Answer::Once {
            self.outbox.push(HostEvent::Changed);
        }
        let allowed = a != Answer::Deny;
        for p in mb.take_pending(right) {
            mb.resolve(p, allowed);
        }
        self.outbox.extend(mb.take_events());
    }

    /// Hat der Nutzer über `right` von `id` dauerhaft entschieden (erlaubt oder abgelehnt)? Nur
    /// dann gibt es etwas zurückzunehmen ([`revoke`](Self::revoke)).
    pub fn has_decision(&self, id: &str, right: Right) -> bool {
        self.index(id)
            .is_some_and(|i| self.entries[i].rights.state(right).is_some())
    }

    /// Nimmt die dauerhafte Entscheidung über ein Recht zurück: beim nächsten Antrag
    /// wird wieder gefragt. Meldet [`HostEvent::Changed`].
    pub fn revoke(&mut self, id: &str, right: Right) {
        let Some(i) = self.index(id) else {
            return;
        };
        self.entries[i].rights.revoke(right);
        if let Some(mb) = &self.slots[i].mailbox {
            let mut mb = lock(mb);
            mb.rights = self.entries[i].rights.clone();
            mb.once.remove(&right);
            mb.revoked.insert(right);
        }
        self.outbox.push(HostEvent::Changed);
    }

    /// Vergisst den gespeicherten Stand von `id` ganz (nach „Entfernen“ und vor einer
    /// Neuinstallation): kein Eintrag mehr im Stand aus der Konfiguration, ein noch gefundenes
    /// Plug-in dieser Kennung (etwa das mitgelieferte unter dem entfernten) hat keine Rechte und
    /// keine Einstellungen mehr und ist eingeschaltet. Meldet [`HostEvent::Changed`].
    pub fn forget_state(&mut self, id: &str) {
        self.base.remove(id);
        // Der Stand eines laufenden Entwicklungs-Plug-ins (`dev/<id>`) bleibt unberührt.
        if let Some(i) = self.index(id).filter(|&i| !self.entries[i].is_dev()) {
            self.entries[i].rights = Rights::default();
            self.slots[i].enabled = true;
            self.slots[i].settings.clear();
            if let Some(mb) = &self.slots[i].mailbox {
                let mut mb = lock(mb);
                mb.rights = Rights::default();
                mb.once.clear();
                mb.settings.clear();
            }
        }
        self.outbox.push(HostEvent::Changed);
    }

    /// Nach dem Ersetzen von `id` (Installieren über ein vorhandenes, nach [`rescan`]): die
    /// Rechte nach [`Rights::carry_over`] gegen den vorigen Fundort `old` (Manifest und Herkunft,
    /// vor dem Installieren gemerkt) abgleichen und das
    /// Plug-in neu starten, damit der neue Code läuft, auch bei gleicher Version (die `rescan`
    /// weiterlaufen lässt). Auch ein noch ladendes Plug-in startet neu: Sein Lade-Faden las
    /// womöglich schon die ersetzten Dateien; sein Ergebnis wird bei Ankunft verworfen (andere
    /// Generation). Meldet [`HostEvent::Changed`].
    /// Läuft unter der Kennung eine Entwicklungskopie, geschieht nichts: Sie gewinnt, solange sie
    /// geladen ist, und läuft ungestört weiter (ihr Zustand gehört `dev/<id>`).
    ///
    /// [`rescan`]: Self::rescan
    pub fn replaced(&mut self, id: &str, old: Option<&Found>) {
        let Some(i) = self.index(id) else {
            return;
        };
        if self.entries[i].is_dev() {
            return;
        }
        let Some(new) = active_found(&self.entries[i]).cloned() else {
            return;
        };
        let old = old.map(|f| (&f.manifest, f.source()));
        let rights = self.entries[i].rights.carry_over(
            old.as_ref().map(|(m, s)| (*m, s)),
            &new.manifest,
            &new.source(),
        );
        if let Some(mb) = &self.slots[i].mailbox {
            lock(mb).rights = rights.clone();
        }
        self.entries[i].rights = rights;
        self.outbox.push(HostEvent::Changed);
        if self.slots[i].enabled && self.entries[i].state == EntryState::Loading {
            // `restart` lässt ein ladendes Plug-in in Ruhe; hier muss der neue Code laden.
            self.stop_instance(i);
            self.start(i);
        } else {
            self.restart(id);
        }
    }

    /// Nimmt den Ordner `dir` in den Entwicklermodus auf: [`dev::resolve_dev_dir`] findet den
    /// gebauten Ordner (auch aus dem Ordner der Kiste), dann gewinnt er gegen jedes installierte
    /// Plug-in derselben Kennung und startet sofort. Gibt die Kennung zurück. Der Entwicklungsordner
    /// hat eigene Daten, Einstellungen und Rechte-Entscheidungen (`dev/<id>`, [`PluginEntry::state_key`]);
    /// Körper im Dokument gehören der Kennung, das Plug-in darf also auch Körper des installierten
    /// bearbeiten. Je Kennung gibt es einen Entwicklungsordner (ein neuer ersetzt den alten). Ist
    /// der Ordner nicht startbar (Manifest kaputt, fremde Fassung), kommt der Grund als Fehler und
    /// nichts ändert sich.
    pub fn add_dev(&mut self, dir: PathBuf) -> Result<String, String> {
        let dir = dev::resolve_dev_dir(&dir)?;
        let found = places::examine_dev(&dir, None);
        if let Some(problem) = found.problem {
            return Err(problem);
        }
        let id = found.manifest.id;
        let same = self.dev.iter().any(|(d, i)| *d == dir && *i == id);
        self.dev.retain(|(d, i)| *d != dir && *i != id);
        self.dev.push((dir, id.clone()));
        if same {
            self.reload(&id);
        } else {
            self.rescan(&BTreeMap::new());
            self.outbox.push(HostEvent::Changed);
        }
        Ok(id)
    }

    /// Nimmt das Entwicklungs-Plug-in `id` aus dem Entwicklermodus: das Plug-in endet, ein
    /// installiertes derselben Kennung läuft wieder. Der Ordner und sein Zustand bleiben liegen
    /// (es wird nichts gelöscht).
    pub fn remove_dev(&mut self, id: &str) {
        let before = self.dev.len();
        self.dev.retain(|(_, i)| i != id);
        if self.dev.len() != before {
            self.rescan(&BTreeMap::new());
            self.outbox.push(HostEvent::Changed);
        }
    }

    /// Die Entwicklungsordner (so, wie [`add_dev`](Self::add_dev) sie aufgelöst hat), auch
    /// verschwundene.
    pub fn dev_dirs(&self) -> Vec<PathBuf> {
        self.dev.iter().map(|(d, _)| d.clone()).collect()
    }

    /// „Neu laden“ des Entwicklungs-Plug-ins `id`: das Manifest wird neu gelesen und die Instanz
    /// neu gestartet (auch bei gleicher Version; ein früherer Ausfall zählt nicht mehr). Ist der
    /// Ordner verschwunden oder kaputt, zeigt der Eintrag den Grund, und ein installiertes
    /// Plug-in derselben Kennung läuft. Ein kaputtes `plugin.wasm` ergibt `Failed` am Eintrag.
    /// Wirkt nur auf Entwicklungs-Plug-ins; ist das Plug-in ausgeschaltet, wird es nur neu gelesen.
    pub fn reload(&mut self, id: &str) {
        let Some(i) = self.index(id) else {
            return;
        };
        if !self.dev.iter().any(|(_, d)| d == id) {
            return;
        }
        self.stop_instance(i);
        self.entries[i].state = EntryState::Off;
        self.entries[i].failures = 0;
        self.rescan(&BTreeMap::new());
        // Bei gleichem Ordner und gleicher Version hat `rescan` nichts gestartet.
        if let Some(j) = self.index(id)
            && self.entries[j].active.is_some()
            && self.slots[j].enabled
            && self.entries[j].state == EntryState::Off
        {
            self.start(j);
        }
        self.outbox.push(HostEvent::Changed);
    }

    /// Der Schlüssel für Datenordner und gespeicherten Zustand von `id` ([`PluginEntry::state_key`];
    /// ohne Eintrag `id` selbst). Die Verwaltung rechnet damit Belegung, Löschen und Zwischenspeicher.
    pub fn state_key(&self, id: &str) -> String {
        self.index(id)
            .map_or_else(|| id.to_string(), |i| self.entries[i].state_key())
    }

    /// Das Ergebnis einer Netzanfrage ([`HostEvent::Net`]); geht beim nächsten `poll` an das
    /// Plug-in. Andere Generation oder unbekannte Anfrage: still verworfen.
    pub fn net_result(
        &mut self,
        plugin: &str,
        generation: u64,
        request: u64,
        result: RequestResult,
    ) {
        let Some(i) = self.running(plugin) else {
            return;
        };
        if let Some(mb) = &self.slots[i].mailbox {
            let mut mb = lock(mb);
            if mb.generation == generation && mb.net_open.remove(&request) {
                mb.deliver(request, result);
            }
        }
    }

    /// Startet ein laufendes oder ausgefallenes Plug-in neu (neue Instanz, neue Generation).
    /// Nach [`MAX_FAILURES`] Ausfällen wirkungslos.
    pub fn restart(&mut self, id: &str) {
        let Some(i) = self.index(id) else {
            return;
        };
        if !self.slots[i].enabled
            || !matches!(
                self.entries[i].state,
                EntryState::Running | EntryState::Failed(_)
            )
        {
            return;
        }
        let nach_ausfall = matches!(self.entries[i].state, EntryState::Failed(_));
        self.stop_instance(i);
        self.start(i);
        // Erst nach `start`: `stop_instance` hat die Merker gelöscht. Nur eine wirklich ladende
        // Instanz bekommt `recovered`.
        self.slots[i].restarted_after_failure =
            nach_ausfall && self.entries[i].state == EntryState::Loading;
    }

    /// Die Plug-ins, die nach „Neu starten“ eines Ausfalls wieder laufen und `on-document(recovered)`
    /// noch bekommen sollen; der Merker ist danach gelöscht. Das Programm liefert das Ereignis
    /// nur, wenn ein Dokument offen ist, und vor jedem anderen Dokument-Ereignis.
    pub fn take_recovered(&mut self) -> Vec<String> {
        let mut ids = Vec::new();
        for (slot, e) in self.slots.iter_mut().zip(&self.entries) {
            if std::mem::take(&mut slot.recovered_pending) && e.state == EntryState::Running {
                ids.push(e.id.clone());
            }
        }
        ids
    }

    /// Entfernt das vom Nutzer installierte Plug-in `id` samt seinem Datenordner: erst endet die
    /// laufende Instanz (ihre offenen Anhänge werden verworfen), dann wird der Ordner des
    /// Plug-ins gelöscht ([`places::uninstall`]). Der Datenordner ([`data::delete_all_in`]) geht
    /// im Hintergrund (er kann groß sein), nachdem ein noch ladender Start-Faden zu Ende ist;
    /// [`Self::has_pending`] bleibt so lange wahr. Bleibt eine mitgelieferte Kopie derselben
    /// Kennung, bleibt auch der Datenordner (er gehört dann ihr). Misslingt das Löschen des
    /// Plug-ins, startet es wieder. Ein Datenordner, der sich nicht löschen lässt, ist nur ein
    /// Hinweis im Protokoll (aus [`Self::poll`]). Danach die Fundorte neu durchsuchen ([`Self::rescan`]). Ein Update
    /// ([`places::install`]) behält den Datenordner.
    pub fn uninstall(&mut self, id: &str) -> std::io::Result<()> {
        let user = self.index(id).filter(|&i| {
            self.entries[i]
                .found
                .iter()
                .any(|f| f.origin == places::Origin::User)
        });
        let mut postfach = None;
        let mut starter = None;
        if let Some(i) = user {
            // Läuft der Entwicklungsordner, gehört die Instanz ihm: sie läuft ungestört weiter.
            let lief = self.slots[i].generation != 0 && !self.entries[i].is_dev();
            if lief {
                postfach = self.slots[i].mailbox.clone();
                starter = self.slots[i].starter.take();
                self.stop_instance(i);
                self.entries[i].state = EntryState::Off;
            }
            if let Err(e) = places::uninstall(&self.places, id) {
                if lief {
                    // Der alte Start darf nicht neben dem neuen in denselben Datenordner schreiben.
                    end_old_start(starter, postfach.as_ref());
                    self.start(i);
                }
                return Err(e);
            }
        } else {
            places::uninstall(&self.places, id)?;
        }
        // Bleibt eine mitgelieferte Kopie derselben Kennung, gehört ihr der Datenordner weiter:
        // Daten gelten je Kennung, nicht je Fundort (wie bei Fusion-Add-ins).
        let mitgeliefert = self.index(id).is_some_and(|i| {
            self.entries[i]
                .found
                .iter()
                .any(|f| f.origin == places::Origin::Bundled)
        });
        if mitgeliefert {
            // Ein noch ladender Start der entfernten Kopie schriebe sonst neben der mitgelieferten
            // in denselben Datenordner: erst sein Ende abwarten und seinen Datenzugang beenden.
            end_old_start(starter, postfach.as_ref());
            return Ok(());
        }
        let root = self.places.data();
        let plugin = id.to_string();
        let spawned = std::thread::Builder::new()
            .name(format!("plugin-remove-{id}"))
            .spawn(move || {
                // Ein noch ladender Start legt den Datenordner an und ruft `init`: erst sein Ende
                // abwarten, dann den Ordner aus dem Postfach nehmen (ein verspätetes `on-shutdown`
                // schreibt so nichts mehr), dann löschen.
                if let Some(s) = starter {
                    let _ = s.join();
                }
                if let Some(mb) = &postfach {
                    end_data(mb);
                }
                data::delete_all_in(&root, &plugin)
            });
        match spawned {
            Ok(h) => self.deletions.push((id.to_string(), h)),
            // Ohne Faden gleich hier löschen.
            Err(_) => {
                let r = data::delete_all_in(&self.places.data(), id);
                self.deletion_done(id, r);
            }
        }
        Ok(())
    }

    /// Meldet einen gescheiterten Löschversuch eines Datenordners im Protokoll.
    fn deletion_done(&mut self, id: &str, r: Result<(), String>) {
        if let Err(e) = r {
            self.outbox.push(HostEvent::Log {
                plugin: id.to_string(),
                level: Level::Warning,
                text: tr!("plugin-data-delete-failed", error = e),
            });
        }
    }

    /// Holt fertige Löschungen ab; mit `warten` wartet es auf die Löschung dieses Plug-ins (vor
    /// einem neuen Start desselben Plug-ins, damit das Löschen den neuen Ordner nicht trifft).
    fn poll_deletions(&mut self, warten: Option<&str>) {
        let mut k = 0;
        while k < self.deletions.len() {
            let (id, h) = &self.deletions[k];
            if !h.is_finished() && warten != Some(id.as_str()) {
                k += 1;
                continue;
            }
            let (id, h) = self.deletions.remove(k);
            let r = h.join().unwrap_or_else(|_| Err("panic".to_string()));
            self.deletion_done(&id, r);
        }
    }

    /// Der Datenordner der laufenden Instanz von `id` (für „Zwischenspeicher leeren“ in der
    /// Verwaltung: so verwirft er auch offene Anhänge im Zwischenspeicher); ohne Instanz `None`.
    pub fn data_folder(&self, id: &str) -> Option<Arc<data::Datenordner>> {
        let i = self.index(id)?;
        let mb = self.slots[i].mailbox.as_ref()?;
        lock(mb).data.clone()
    }

    /// Schaltet ein Plug-in ein (startet es) oder aus (beendet es). Ein zu oft ausgefallenes
    /// Plug-in bleibt bis zum Programmneustart aus.
    pub fn set_enabled(&mut self, id: &str, on: bool) {
        let Some(i) = self.index(id) else {
            return;
        };
        if self.slots[i].enabled != on {
            self.slots[i].enabled = on;
            self.outbox.push(HostEvent::Changed);
        }
        if on {
            if self.entries[i].state == EntryState::Off {
                self.start(i);
            }
        } else if self.entries[i].state != EntryState::Stopped {
            self.stop_instance(i);
            if self.entries[i].active.is_some() {
                self.entries[i].state = EntryState::Off;
            }
        }
    }

    /// Die Befehle aller laufenden Plug-ins mit Beschriftung in der eingestellten Sprache.
    pub fn commands(&self) -> Vec<PluginCommand> {
        let mut out = Vec::new();
        for (e, s) in self.entries.iter().zip(&self.slots) {
            if e.state != EntryState::Running {
                continue;
            }
            for c in &s.commands {
                let label = s.texts.as_ref().map_or_else(
                    || c.label_key.clone(),
                    |t| t.text(&self.environment.language, &c.label_key, &[]),
                );
                out.push(PluginCommand {
                    full_id: format!("{}.{}", e.id, c.id),
                    command: c.id.clone(),
                    label,
                    plugin: e.id.clone(),
                    shortcut: c.shortcut.clone(),
                    workspace: c.workspace.clone(),
                    places: resolve_places(&c.places).0,
                    icon: c.icon.clone(),
                });
            }
        }
        out
    }

    /// Die Arbeitsbereiche aller laufenden Plug-ins (Reihenfolge: Plug-in-Kennung, dann
    /// Anmeldung) mit Beschriftungen in der eingestellten Sprache.
    pub fn workspaces(&self) -> Vec<PluginWorkspace> {
        let mut order: Vec<usize> = (0..self.entries.len())
            .filter(|&i| self.entries[i].state == EntryState::Running)
            .collect();
        order.sort_by(|&a, &b| self.entries[a].id.cmp(&self.entries[b].id));
        let mut out = Vec::new();
        for i in order {
            let (e, s) = (&self.entries[i], &self.slots[i]);
            let label = |key: &str| {
                s.texts.as_ref().map_or_else(
                    || key.to_string(),
                    |t| t.text(&self.environment.language, key, &[]),
                )
            };
            for w in &s.workspaces {
                out.push(PluginWorkspace {
                    plugin: e.id.clone(),
                    id: w.id.clone(),
                    label: label(&w.label_key),
                    icon: w.icon.clone(),
                    toolbar: w
                        .toolbar
                        .iter()
                        .map(|g| PluginToolbarGroup {
                            id: g.id.clone(),
                            label: label(&g.label_key),
                            buttons: g.buttons.clone(),
                            more: g.more.clone(),
                        })
                        .collect(),
                });
            }
        }
        out
    }

    /// Der Text `key` aus den Sprachdateien des laufenden Plug-ins `plugin` in der Sprache
    /// `language` (sonst Englisch, sonst der Schlüssel selbst). Für die Beschriftungen seiner
    /// Dialoge, die das Programm in jedem Bild neu übersetzt.
    pub fn text(&self, plugin: &str, language: &str, key: &str) -> String {
        self.running(plugin)
            .and_then(|i| self.slots[i].texts.as_ref())
            .map_or_else(|| key.to_string(), |t| t.text(language, key, &[]))
    }

    /// Generation der laufenden Instanz von `id` (jeder Start zählt neu); `None`, wenn es nicht
    /// läuft.
    pub fn generation(&self, id: &str) -> Option<u64> {
        self.running(id).map(|i| self.slots[i].generation)
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    fn running(&self, id: &str) -> Option<usize> {
        self.index(id)
            .filter(|&i| self.entries[i].state == EntryState::Running)
    }

    /// Beendet die Instanz (falls eine läuft) und vergisst ihr Postfach; ein noch ladender Start
    /// wird beim Abholen verworfen (seine Generation stimmt dann nicht mehr).
    fn stop_instance(&mut self, i: usize) {
        self.end_long_step(i);
        self.retract(i);
        self.end_jobs(i);
        let slot = &mut self.slots[i];
        if let Some(mut inst) = slot.instance.take() {
            inst.shutdown();
        }
        if let Some(mb) = slot.mailbox.take() {
            end_data(&mb);
            // Protokoll aus `shutdown` noch weitergeben, alles andere verfällt.
            let events = lock(&mb).take_events();
            self.outbox.extend(
                events
                    .into_iter()
                    .filter(|e| matches!(e, HostEvent::Log { .. })),
            );
        }
        slot.commands.clear();
        slot.workspaces.clear();
        slot.settings_dialog = None;
        slot.texts = None;
        slot.generation = 0;
        slot.restarted_after_failure = false;
        slot.recovered_pending = false;
    }

    /// Startet Eintrag `i` im Hintergrund: Dateien lesen, übersetzen (mit Zwischenspeicher),
    /// Instanz anlegen, `init`.
    fn start(&mut self, i: usize) {
        // Wird der Datenordner dieses Plug-ins noch gelöscht (eben entfernt, gleich wieder
        // installiert), erst das abwarten.
        let id = self.entries[i].id.clone();
        self.poll_deletions(Some(&id));
        if self.entries[i].failures >= MAX_FAILURES {
            self.entries[i].state = EntryState::Stopped;
            return;
        }
        let Some(active) = self.entries[i].active else {
            return;
        };
        // Ein Entwicklungs-Plug-in läuft auf einer eigenen Laufzeit mit Debug-Angaben im
        // Stacktrace; sonst baute wasmtime bei jedem Absturz eines installierten Plug-ins den
        // teuren addr2line-Kontext (E7-019).
        let engine = if self.entries[i].is_dev() {
            self.dev_engine
                .get_or_insert_with(|| Engine::new_dev().map(Arc::new).map_err(|e| e.to_string()))
        } else {
            self.engine
                .get_or_insert_with(|| Engine::new().map(Arc::new).map_err(|e| e.to_string()))
        };
        let engine = match engine {
            Ok(e) => Arc::clone(e),
            Err(reason) => {
                let reason = reason.clone();
                self.entries[i].state = EntryState::Failed(reason.clone());
                self.outbox.push(HostEvent::Failed {
                    plugin: self.entries[i].id.clone(),
                    reason,
                    kind: FailKind::Error,
                });
                return;
            }
        };
        let generation = self.next_generation;
        self.next_generation += 1;
        let found = &self.entries[i].found[active];
        let manifest = found.manifest.clone();
        let dir: PathBuf = found.dir.clone();
        let mailbox = Arc::new(Mutex::new(Mailbox::new(
            self.entries[i].id.clone(),
            generation,
            manifest.clone(),
            self.entries[i].rights.clone(),
        )));
        // Auch `rights.request` in `init` kennt schon die Rechte, die die Dienste umsetzen.
        lock(&mailbox).offered = self.offered();
        // Einstellungen über der Grenze (etwa von Hand in `config.json`) kommen nicht an.
        let settings = match settings::check_settings(&self.slots[i].settings) {
            Ok(()) => self.slots[i].settings.clone(),
            Err(reason) => {
                self.outbox.push(HostEvent::Log {
                    plugin: self.entries[i].id.clone(),
                    level: Level::Warning,
                    text: reason,
                });
                BTreeMap::new()
            }
        };
        lock(&mailbox).settings = settings.clone();
        // Ein altes Postfach (ohne `stop_instance`) nimmt seinen langen Schritt und seine Jobs mit.
        self.end_long_step(i);
        self.end_jobs(i);
        let slot = &mut self.slots[i];
        slot.generation = generation;
        slot.overloaded = 0;
        slot.mailbox = Some(Arc::clone(&mailbox));
        self.entries[i].state = EntryState::Loading;

        self.slots[i].env_seen = self.env_generation;
        let info = HostInfo {
            api_version: planora_plugin_api::API_VERSION.to_string(),
            program_version: env!("CARGO_PKG_VERSION").to_string(),
            language: self.environment.language.clone(),
            theme: self.environment.theme,
            unit: self.environment.unit,
            decimal: self.environment.decimal.clone(),
            settings: settings.into_iter().collect(),
        };
        // Ein Entwicklungs-Plug-in hat eigene Daten (`dev/<id>`) und übersetzt ohne Zwischenspeicher.
        let dev = self.entries[i].is_dev();
        let cache = (!dev).then(|| self.places.cache.clone());
        let data_key = self.entries[i].state_key();
        let data_root = self.places.data();
        let job_files = Arc::clone(&self.job_files);
        let tx = self.tx.clone();
        let start_hook = self.start_hook.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("plugin-start-{}", manifest.id))
            .spawn(move || {
                // Je Instanz ein neuer Datenordner (eigene Anhänge); Reste früherer Läufe weg,
                // bevor `init` ihn benutzen kann. Plattenarbeit hier, nicht im Oberflächen-Thread.
                let d = data::Datenordner::in_root(&data_root, &data_key, manifest.data_mb);
                d.sweep_parts();
                lock(&mailbox).data = Some(Arc::new(d));
                if let Some(hook) = start_hook {
                    hook();
                }
                let mut trace = Vec::new();
                let result = start_instance(
                    &engine,
                    cache.as_deref(),
                    &dir,
                    &manifest,
                    info,
                    mailbox,
                    job_files,
                    dev,
                    &mut trace,
                );
                let _ = tx.send(Loaded {
                    generation,
                    result,
                    trace,
                });
            });
        match spawned {
            Ok(h) => self.slots[i].starter = Some(h),
            Err(e) => self.fail(
                i,
                FailKind::Error,
                tr!("plugin-start-thread-failed", error = e.to_string()),
            ),
        }
    }

    /// Übernimmt das Ergebnis eines Start-Threads, wenn es noch zur aktuellen Generation gehört.
    fn finish_start(&mut self, loaded: Loaded) {
        // Generationen sind im ganzen Host eindeutig; `rescan` darf die Reihenfolge ändern.
        let slot = self
            .slots
            .iter()
            .position(|s| s.generation != 0 && s.generation == loaded.generation);
        let Some(i) = slot.filter(|&i| self.entries[i].state == EntryState::Loading) else {
            // Veraltet (ausgeschaltet, neu gestartet, entfernt): `init` lief schon, also sauber
            // beenden.
            if let Ok((mut instance, _, _)) = loaded.result {
                instance.shutdown();
            }
            return;
        };
        match loaded.result {
            Ok((instance, registration, texts)) => {
                let slot = &mut self.slots[i];
                slot.instance = Some(instance);
                slot.commands = registration.commands;
                // Unbekannte Plätze: kein Fehler, ein Hinweis im Protokoll je Plug-in-Start.
                for c in &slot.commands {
                    for place in resolve_places(&c.places).1 {
                        self.outbox.push(HostEvent::Log {
                            plugin: self.entries[i].id.clone(),
                            level: Level::Warning,
                            text: tr!(
                                "plugin-unknown-place",
                                command = c.id.clone(),
                                place = place
                            ),
                        });
                    }
                }
                if let Some(mb) = &slot.mailbox {
                    lock(mb).workspaces = registration
                        .workspaces
                        .iter()
                        .map(|w| w.id.clone())
                        .collect();
                }
                slot.workspaces = registration.workspaces;
                slot.settings_dialog = registration.settings;
                slot.texts = Some(texts);
                slot.canvas = CanvasStats::default();
                slot.menu_cut_logged = false;
                slot.recovered_pending = std::mem::take(&mut slot.restarted_after_failure);
                self.entries[i].state = EntryState::Running;
                self.drain(i);
            }
            Err(e) => {
                self.drain(i);
                self.emit_trace(i, &e, &loaded.trace);
                self.fail(i, FailKind::of(&e), e.to_string());
            }
        }
    }

    /// Ruft die Instanz von Eintrag `i` auf (Rechte vorher abgeglichen, Postfach danach geleert).
    /// Ein Fehler des Plug-ins selbst wird eine Meldung, ein Ausfall stoppt die Instanz.
    /// `false`, wenn die Instanz danach nicht mehr läuft.
    fn call(&mut self, i: usize, f: impl FnOnce(&mut Instance) -> Result<(), PluginError>) -> bool {
        self.call_as(i, Mode::Write, f)
    }

    /// Wie [`call`](Self::call), mit Lese- oder Schreibmodus.
    fn call_as(
        &mut self,
        i: usize,
        mode: Mode,
        f: impl FnOnce(&mut Instance) -> Result<(), PluginError>,
    ) -> bool {
        self.call_with(i, mode, false, f)
    }

    /// Wie [`call_as`](Self::call_as), für einen Aufruf, den der Nutzer ausgelöst hat
    /// (`clipboard.write-text` ist erlaubt).
    fn call_user(
        &mut self,
        i: usize,
        mode: Mode,
        f: impl FnOnce(&mut Instance) -> Result<(), PluginError>,
    ) -> bool {
        self.call_with(i, mode, true, f)
    }

    fn call_with(
        &mut self,
        i: usize,
        mode: Mode,
        user: bool,
        f: impl FnOnce(&mut Instance) -> Result<(), PluginError>,
    ) -> bool {
        match self.invoke_with(i, mode, user, f) {
            Ok(()) => true,
            Err(PluginError::Plugin(text)) => {
                self.outbox.push(HostEvent::Message {
                    plugin: self.entries[i].id.clone(),
                    level: Level::Error,
                    text,
                });
                true
            }
            Err(_) => false,
        }
    }

    /// Ruft die Instanz von Eintrag `i` auf: Rechte und Dienste vorher ins Postfach, danach eine
    /// offene Transaktion zurückrollen (auch nach Absturz oder Frist), die Dienste wieder
    /// herausnehmen und das Postfach leeren. Ein Ausfall stoppt die Instanz ([`fail`](Self::fail));
    /// ein Fehler des Plug-ins selbst kommt unverändert zurück.
    fn invoke<T>(
        &mut self,
        i: usize,
        mode: Mode,
        f: impl FnOnce(&mut Instance) -> Result<T, PluginError>,
    ) -> Result<T, PluginError> {
        self.invoke_with(i, mode, false, f)
    }

    fn invoke_with<T>(
        &mut self,
        i: usize,
        mode: Mode,
        user: bool,
        f: impl FnOnce(&mut Instance) -> Result<T, PluginError>,
    ) -> Result<T, PluginError> {
        let offered = self.offered();
        let mailbox = self.slots[i].mailbox.clone();
        if let Some(mb) = &mailbox {
            let mut mb = lock(mb);
            mb.rights = self.entries[i].rights.clone();
            mb.offered = offered;
        }
        let Some(inst) = self.slots[i].instance.as_mut() else {
            return Err(PluginError::Load(tr!("plugin-not-running")));
        };
        if let Some(mb) = &mailbox {
            let mut mb = lock(mb);
            mb.services = self.services.clone();
            mb.read_only = mode == Mode::Read;
            mb.writable_call = mode == Mode::Write;
            mb.user_call = user;
        }
        let result = f(inst);
        // Ein Ausfall beendet die Instanz: dann endet auch ein langer Schritt.
        let failed = matches!(&result, Err(e) if !matches!(e, PluginError::Plugin(_)));
        if let Some(mb) = &mailbox {
            let (plugin, open) = {
                let mut mb = lock(mb);
                mb.services = None;
                mb.read_only = false;
                mb.writable_call = false;
                mb.user_call = false;
                // Ein langer Schritt (`begin-long`) bleibt über das Ende des Aufrufs offen.
                let ends = mb.transaction.is_some_and(|t| !t.long || failed);
                if ends {
                    mb.transaction = None;
                }
                (mb.plugin.clone(), ends)
            };
            if let (true, Some(s)) = (open, &self.services) {
                lock(s).document_rollback(&plugin);
            }
        }
        self.drain(i);
        if let Err(e) = &result
            && !matches!(e, PluginError::Plugin(_))
        {
            let frames = self.slots[i]
                .instance
                .as_ref()
                .map(|inst| inst.last_trace().to_vec())
                .unwrap_or_default();
            self.emit_trace(i, e, &frames);
            self.fail(i, FailKind::of(e), e.to_string());
        }
        result
    }

    /// Nimmt noch nicht abgeholte Nachfragen, Netzanfragen (der aktuellen Generation) und
    /// Dialoge und Fortschrittsbalken von Eintrag `i` aus dem Ausgang, weil die Instanz gleich
    /// verschwindet. Meldungen, Protokoll und Ausfälle bleiben.
    fn retract(&mut self, i: usize) {
        let id = &self.entries[i].id;
        let current = self.slots[i].generation;
        self.outbox.retain(|e| match e {
            HostEvent::Ask {
                plugin, generation, ..
            }
            | HostEvent::Net {
                plugin, generation, ..
            }
            | HostEvent::ChooseFile {
                plugin, generation, ..
            } => !(plugin == id && *generation == current),
            HostEvent::OpenDialog { plugin, .. }
            | HostEvent::Progress { plugin, .. }
            | HostEvent::JobProgress { plugin, .. } => plugin != id,
            _ => true,
        });
    }

    /// Die Instanz von Eintrag `i` endet (Ausfall, Neustart, Abschalten, Entfernen, Update): Ein
    /// offener langer Schritt wird im Programm verworfen (`rollback`). Die alte Instanz bekommt
    /// nichts mehr (kein `step-cancelled`).
    fn end_long_step(&mut self, i: usize) {
        let Some(mb) = &self.slots[i].mailbox else {
            return;
        };
        let (plugin, open) = {
            let mut mb = lock(mb);
            (mb.plugin.clone(), mb.transaction.take().is_some())
        };
        if let (true, Some(s)) = (open, &self.services) {
            lock(s).document_rollback(&plugin);
        }
    }

    /// Das Programm hat den offenen langen Schritt von `id` verworfen (Rückgängig, Wiederholen,
    /// Tab-Wechsel, …; siehe `cancel_long_steps` in der App): Die Instanz vergisst ihn, `set`,
    /// `commit` und `rollback` wirken danach nicht mehr auf ihn. `step-cancelled` stellt das
    /// Programm danach mit [`deliver_document_event`](Self::deliver_document_event) zu.
    pub fn long_step_cancelled(&mut self, id: &str) {
        let Some(i) = self.index(id) else {
            return;
        };
        if let Some(mb) = &self.slots[i].mailbox {
            let mut mb = lock(mb);
            if mb.transaction.is_some_and(|t| t.long) {
                mb.transaction = None;
            }
        }
    }

    /// Hat `id` gerade einen langen Schritt offen?
    pub fn has_long_step(&self, id: &str) -> bool {
        self.index(id)
            .and_then(|i| self.slots[i].mailbox.as_ref())
            .is_some_and(|mb| lock(mb).transaction.is_some_and(|t| t.long))
    }

    /// Holt die Ereignisse aus dem Postfach von Eintrag `i`.
    fn drain(&mut self, i: usize) {
        if let Some(mb) = &self.slots[i].mailbox {
            self.outbox.extend(lock(mb).take_events());
        }
    }

    /// Meldet den Stacktrace eines Absturzes von Eintrag `i`, aber nur für ein Entwicklungs-
    /// Plug-in (ein installiertes behält die kurze Meldung).
    fn emit_trace(&mut self, i: usize, e: &PluginError, frames: &[runtime::TraceFrame]) {
        if !matches!(e, PluginError::Trap(_)) || !self.entries[i].is_dev() || frames.is_empty() {
            return;
        }
        let text = trace_text(frames);
        self.outbox.push(HostEvent::Trace {
            plugin: self.entries[i].id.clone(),
            text,
        });
    }

    /// Ein Ausfall: Instanz weg, Zähler hoch, genau ein [`HostEvent::Failed`].
    fn fail(&mut self, i: usize, kind: FailKind, reason: String) {
        self.end_long_step(i);
        self.retract(i);
        self.end_jobs(i);
        let slot = &mut self.slots[i];
        slot.instance = None;
        if let Some(mb) = slot.mailbox.take() {
            end_data(&mb);
        }
        slot.commands.clear();
        slot.workspaces.clear();
        slot.settings_dialog = None;
        slot.texts = None;
        slot.generation = 0;
        slot.restarted_after_failure = false;
        slot.recovered_pending = false;
        let e = &mut self.entries[i];
        e.failures = e.failures.saturating_add(1);
        e.state = if e.failures >= MAX_FAILURES {
            EntryState::Stopped
        } else {
            EntryState::Failed(reason.clone())
        };
        self.outbox.push(HostEvent::Failed {
            plugin: e.id.clone(),
            reason,
            kind,
        });
    }

    /// Programmende: beendet alle laufenden Instanzen (`on-shutdown`, je Instanz mit der Frist
    /// der Oberfläche, also höchstens [`CallKind::max_wall`] lang) und verwirft ihre offenen
    /// Anhänge im Datenordner. Liefert die Zahl der beendeten Instanzen. Ein zweiter Aufruf (auch
    /// der aus `Drop`) findet keine Instanz mehr und tut nichts. Danach ist der Host nur noch
    /// zum Fallenlassen da.
    pub fn shutdown_all(&mut self) -> usize {
        let mut ended = 0;
        for slot in &mut self.slots {
            // Jobs zuerst: sie schreiben vielleicht noch in den Datenordner.
            let jobs = slot.mailbox.as_ref().and_then(|mb| lock(mb).jobs.take());
            if let Some(j) = jobs {
                j.kill_all();
            }
            // Herausnehmen: so ruft ein zweiter Aufruf `on-shutdown` nicht noch einmal.
            if let Some(mut inst) = slot.instance.take() {
                inst.shutdown();
                ended += 1;
            }
            if let Some(mb) = &slot.mailbox {
                end_data(mb);
            }
        }
        ended
    }
}

impl Drop for PluginHost {
    /// Wie [`PluginHost::shutdown_all`] (nach einem früheren Aufruf ohne Wirkung).
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

/// Die Instanz zum Postfach `mb` endet: ihr Datenordner verwirft die offenen Anhänge (die Ziele
/// bleiben unverändert). Das Postfach ist dabei nicht gesperrt.
/// Wartet auf den Start-Faden einer beendeten Instanz (ein noch ladendes `init` endet so vor
/// allem Weiteren) und nimmt danach ihren Datenordner aus dem Postfach ([`end_data`]).
fn end_old_start(
    starter: Option<std::thread::JoinHandle<()>>,
    postfach: Option<&Arc<Mutex<Mailbox>>>,
) {
    if let Some(s) = starter {
        let _ = s.join();
    }
    if let Some(mb) = postfach {
        end_data(mb);
    }
}

fn end_data(mb: &Arc<Mutex<Mailbox>>) {
    let d = lock(mb).data.take();
    if let Some(d) = d {
        d.abort_all();
    }
}

/// Im Hintergrund-Thread: Dateien lesen, Komponente laden, Instanz anlegen, `init`.
#[allow(clippy::too_many_arguments)] // Der Start-Thread reicht alles einzeln herein.
fn start_instance(
    engine: &Arc<Engine>,
    cache: Option<&std::path::Path>,
    dir: &std::path::Path,
    manifest: &Manifest,
    info: HostInfo,
    mailbox: Arc<Mutex<Mailbox>>,
    job_files: jobs::SharedJobFiles,
    dev: bool,
    trace: &mut Vec<runtime::TraceFrame>,
) -> Started {
    Engine::check_api(manifest)?;
    let (wasm, languages) = places::read_files(dir).map_err(|e| {
        PluginError::Load(tr!(
            "plugin-read-failed",
            plugin = &manifest.name,
            error = e.to_string()
        ))
    })?;
    let component = places::load_component_in(engine, cache, &wasm)?;
    let mut instance = engine.instantiate_component(
        manifest,
        &component,
        &languages,
        Box::new(Recorder(Arc::clone(&mailbox))),
    )?;
    // Die Jobs dieser Instanz: dieselbe Komponente, dasselbe Speicherkonto, derselbe Datenordner.
    let data = lock(&mailbox).data.clone();
    let basis = jobs::Basis {
        engine: Arc::clone(engine),
        component: component.clone(),
        manifest: manifest.clone(),
        generation: lock(&mailbox).generation,
        languages: languages.clone(),
        konto: instance.konto(),
        data,
        files: job_files,
        mailbox: Arc::downgrade(&mailbox),
    };
    lock(&mailbox).jobs = Some(Arc::new(jobs::Jobs::new(basis)));
    instance.set_trace(dev);
    let registration = match instance.init(info) {
        Ok(r) => r,
        Err(e) => {
            // Der Absturz in `init`: die Instanz geht gleich verloren, die Rahmen gehen mit.
            trace.extend_from_slice(instance.last_trace());
            return Err(e);
        }
    };
    if let Err(e) = check_registration(&registration) {
        instance.shutdown();
        return Err(e);
    }
    Ok((instance, registration, PluginTexts::new(&languages)))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn mailbox() -> Mailbox {
        let manifest = Manifest::parse(
            "id = \"a.b\"\nname = \"A\"\nversion = \"0.1.0\"\napi = \"1.0\"\nauthor = \"x\"\n\
             license = \"MIT\"\ndescription = \"d\"\nrights = [\"net\"]\nnet-hosts = [\"example.org\"]\n",
        )
        .unwrap();
        Mailbox::new("a.b".into(), 1, manifest, Rights::default())
    }

    fn voll() -> RequestResult {
        RequestResult::Failed(queue_full())
    }

    #[test]
    fn menu_is_checked() {
        use runtime::{MenuItem, MenuKind};
        let m = |level, kind| MenuItem { level, kind };
        let (out, cut) = check_menu(
            vec![
                m(0, MenuKind::Separator),
                m(0, MenuKind::Command("a".into())),
                m(0, MenuKind::Submenu("s".into())),
                m(1, MenuKind::Command("b".into())),
                m(3, MenuKind::Command("b".into())),
                m(0, MenuKind::Command("fremd".into())),
            ],
            &|c| c != "fremd",
        );
        assert_eq!(out.len(), 3);
        assert!(cut);
        let (out, _) = check_menu(
            (0..100)
                .map(|_| m(0, MenuKind::Command("a".into())))
                .collect(),
            &|_| true,
        );
        assert_eq!(out.len(), MAX_MENU_ITEMS);
        // Leere Untermenüs und doppelte, führende, abschließende Trennlinien fallen weg.
        let (out, cut) = check_menu(
            vec![
                m(0, MenuKind::Command("a".into())),
                m(0, MenuKind::Separator),
                m(0, MenuKind::Separator),
                m(0, MenuKind::Submenu("leer".into())),
                m(0, MenuKind::Separator),
                m(0, MenuKind::Submenu("s".into())),
                m(1, MenuKind::Separator),
                m(1, MenuKind::Command("b".into())),
                m(1, MenuKind::Separator),
                m(0, MenuKind::Separator),
            ],
            &|_| true,
        );
        assert!(cut);
        let kinds: Vec<_> = out.iter().map(|i| (i.level, &i.kind)).collect();
        assert!(
            matches!(
                kinds[..],
                [
                    (0, MenuKind::Command(_)),
                    (0, MenuKind::Separator),
                    (0, MenuKind::Submenu(_)),
                    (1, MenuKind::Command(_))
                ]
            ),
            "{kinds:?}"
        );
        // Ein sauberes Menü bleibt, ohne Hinweis.
        let (out, cut) = check_menu(vec![m(0, MenuKind::Command("a".into()))], &|_| true);
        assert_eq!((out.len(), cut), (1, false));
    }

    #[test]
    fn full_queue_records_no_state() {
        let mut mb = mailbox();
        mb.events = vec![HostEvent::Changed; MAX_QUEUE];
        mb.ask(Pending::AskRight {
            request: 1,
            right: Right::Net,
        });
        mb.net(2, "https://example.org/".into());
        assert!(mb.asks.is_empty(), "keine Nachfrage ohne Ereignis");
        assert!(
            mb.net_open.is_empty(),
            "keine offene Netzanfrage ohne Ereignis"
        );
        assert_eq!(mb.deliveries, vec![(1, voll()), (2, voll())]);
    }

    fn drop_notes(mb: &Mailbox) -> usize {
        mb.events
            .iter()
            .filter(|e| matches!(e, HostEvent::Log { .. }))
            .count()
    }

    #[test]
    fn full_event_queue_notes_drop_once() {
        let mut mb = mailbox();
        mb.events = vec![HostEvent::Changed; MAX_QUEUE];
        mb.event(HostEvent::Changed);
        mb.event(HostEvent::Changed);
        assert_eq!(
            drop_notes(&mb),
            1,
            "genau ein Hinweis, kein stilles Verwerfen"
        );
        assert_eq!(mb.events.len(), MAX_QUEUE + 1, "nur der Hinweis kommt dazu");
        assert!(
            matches!(
                mb.events.last(),
                Some(HostEvent::Log {
                    level: Level::Warning,
                    ..
                })
            ),
            "die wartenden Ereignisse bleiben"
        );
        // Ist wieder Platz, meldet das nächste Volllaufen erneut einmal.
        mb.take_events();
        mb.event(HostEvent::Changed);
        assert_eq!(drop_notes(&mb), 0);
        mb.events = vec![HostEvent::Changed; MAX_QUEUE];
        mb.event(HostEvent::Changed);
        mb.event(HostEvent::Changed);
        assert_eq!(drop_notes(&mb), 1);
    }

    #[test]
    fn full_delivery_queue_notes_drop_once() {
        let mut mb = mailbox();
        mb.deliveries = (0..MAX_QUEUE as u64)
            .map(|n| (n, RequestResult::Granted))
            .collect();
        mb.deliver(9999, RequestResult::Granted);
        mb.deliver(10000, RequestResult::Granted);
        assert_eq!(mb.deliveries.len(), MAX_QUEUE);
        assert_eq!(drop_notes(&mb), 1);
        // Wieder Platz: das nächste Volllaufen meldet sich erneut.
        mb.take_deliveries();
        mb.take_events();
        mb.deliver(1, RequestResult::Granted);
        mb.deliveries = (0..MAX_QUEUE as u64)
            .map(|n| (n, RequestResult::Granted))
            .collect();
        mb.deliver(9999, RequestResult::Granted);
        assert_eq!(drop_notes(&mb), 1);
    }

    #[test]
    fn full_waiting_list_answers_failed() {
        let mut mb = mailbox();
        mb.ask(Pending::AskRight {
            request: 1,
            right: Right::Net,
        });
        mb.waiting = (0..MAX_QUEUE as u64)
            .map(|n| Pending::AskRight {
                request: 100 + n,
                right: Right::Net,
            })
            .collect();
        mb.ask(Pending::Net {
            request: 2,
            url: "https://example.org/".into(),
        });
        assert_eq!(mb.waiting.len(), MAX_QUEUE);
        assert_eq!(mb.deliveries, vec![(2, voll())]);
    }
}

#[cfg(test)]
mod grenzen {
    use super::tests::mailbox;
    use super::*;
    use crate::runtime::Field;

    #[test]
    fn long_texts_are_clipped() {
        assert_eq!(clip("kurz"), "kurz");
        let long = "ä".repeat(MAX_TEXT);
        let c = clip(&long);
        assert!(c.len() <= MAX_TEXT, "{}", c.len());
        assert!(c.ends_with('\u{2026}'));
        let mut r = Recorder(Arc::new(Mutex::new(mailbox())));
        r.message(Level::Info, &"x".repeat(100_000));
        r.log(Level::Info, &"y".repeat(100_000));
        let mb = lock(&r.0);
        for e in &mb.events {
            match e {
                HostEvent::Message { text, .. } | HostEvent::Log { text, .. } => {
                    assert!(text.len() <= MAX_TEXT)
                }
                other => panic!("{other:?}"),
            }
        }
    }

    fn feld(id: &str) -> Field {
        Field {
            id: id.into(),
            label_key: "k".into(),
            kind: FieldKind::Text("t".into()),
        }
    }

    fn dialog(fields: Vec<Field>) -> Dialog {
        Dialog {
            id: "d".into(),
            title_key: "t".into(),
            fields,
        }
    }

    #[test]
    fn dialogs_are_checked() {
        assert!(check_dialog(&dialog(vec![feld("a"), feld("b")])).is_ok());
        assert!(check_dialog(&dialog(vec![feld("a"), feld("a")])).is_err());
        assert!(check_dialog(&dialog(vec![feld("")])).is_err());
        let viele = (0..=MAX_FIELDS).map(|n| feld(&n.to_string())).collect();
        assert!(check_dialog(&dialog(viele)).is_err());
        let genug = (0..MAX_FIELDS).map(|n| feld(&n.to_string())).collect();
        assert!(check_dialog(&dialog(genug)).is_ok());
        let mut lang = feld("a");
        lang.kind = FieldKind::Text("x".repeat(MAX_DIALOG_STRING + 1));
        assert!(check_dialog(&dialog(vec![lang])).is_err());
        let mut d = dialog(vec![]);
        d.title_key = "x".repeat(MAX_DIALOG_STRING + 1);
        assert!(check_dialog(&d).is_err());
        // Über den Host-Aufruf: `open-dialog` gibt den Fehler zurück, nichts landet im Postfach.
        let mut r = Recorder(Arc::new(Mutex::new(mailbox())));
        assert!(r.open_dialog(dialog(vec![feld("a"), feld("a")])).is_err());
        assert!(lock(&r.0).events.is_empty());
    }

    fn mit_art(id: &str, kind: FieldKind) -> Field {
        Field {
            id: id.into(),
            label_key: "k".into(),
            kind,
        }
    }

    fn tabelle(spalten: usize, zeilen: usize, zellen: usize) -> FieldKind {
        use crate::runtime::{Column, Row};
        let columns = (0..spalten)
            .map(|i| Column {
                id: i.to_string(),
                label_key: "s".into(),
            })
            .collect();
        let rows = (0..zeilen)
            .map(|i| Row {
                id: i.to_string(),
                cells: vec![String::new(); zellen],
            })
            .collect();
        FieldKind::Table((columns, rows, None))
    }

    #[test]
    fn dialog_parts_are_checked() {
        use crate::runtime::OptionItem;
        let ok = |kind| check_dialog(&dialog(vec![mit_art("t", kind)])).is_ok();
        assert!(ok(tabelle(MAX_TABLE_COLUMNS, 10, MAX_TABLE_COLUMNS)));
        assert!(!ok(tabelle(MAX_TABLE_COLUMNS + 1, 1, 0)));
        assert!(!ok(tabelle(2, MAX_TABLE_ROWS + 1, 0)));
        assert!(!ok(tabelle(2, 1, 3)), "mehr Zellen als Spalten");
        let eintraege = |n: usize| {
            (0..n)
                .map(|i| OptionItem {
                    id: i.to_string(),
                    label_key: "o".into(),
                })
                .collect::<Vec<_>>()
        };
        assert!(ok(FieldKind::Choice((eintraege(MAX_OPTIONS), "0".into()))));
        assert!(!ok(FieldKind::Buttons((
            eintraege(MAX_OPTIONS + 1),
            String::new()
        ))));
        // Texte in Einträgen zählen zur Längengrenze.
        assert!(!ok(FieldKind::Choice((
            eintraege(1),
            "x".repeat(MAX_DIALOG_STRING + 1)
        ))));
        // Gruppen: nur vorhandene Felder, keine Gruppen, jedes Feld höchstens einmal.
        let gruppe = |id: &str, members: &[&str]| {
            mit_art(
                id,
                FieldKind::Group((
                    "g".into(),
                    false,
                    members.iter().map(|m| (*m).into()).collect(),
                )),
            )
        };
        let gut = dialog(vec![feld("a"), feld("b"), gruppe("g", &["a", "b"])]);
        assert!(check_dialog(&gut).is_ok());
        for schlecht in [
            dialog(vec![feld("a"), gruppe("g", &["x"])]),
            dialog(vec![feld("a"), gruppe("g", &["g"])]),
            dialog(vec![feld("a"), gruppe("g", &["a"]), gruppe("h", &["a"])]),
            dialog(vec![gruppe("g", &[]), gruppe("h", &["g"])]),
        ] {
            assert!(check_dialog(&schlecht).is_err(), "{schlecht:?}");
        }
    }

    fn vorschau(height: u32, bytes: Vec<u8>) -> Field {
        mit_art("v", FieldKind::Preview((height, bytes)))
    }

    fn zeichnung(n: usize) -> Vec<u8> {
        use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units, Writer};
        let els: Vec<Element> = (0..n)
            .map(|i| Element {
                id: i as u64 + 1,
                style: Style {
                    color: Color::Role(ColorRole::Foreground),
                    width: 1.0,
                    width_units: Units::Screen,
                    dashed: false,
                    fill: None,
                },
                geometry: Geometry::Line {
                    a: [0.0, 0.0],
                    b: [1.0, 1.0],
                },
            })
            .collect();
        Writer::from(&els).finish()
    }

    #[test]
    fn preview_bytes_are_checked() {
        assert!(check_dialog(&dialog(vec![vorschau(120, zeichnung(1))])).is_ok());
        assert!(check_dialog(&dialog(vec![vorschau(120, zeichnung(0))])).is_ok());
        assert!(check_dialog(&dialog(vec![vorschau(120, vec![1, 2, 3])])).is_err());
        assert!(check_dialog(&dialog(vec![vorschau(0, zeichnung(0))])).is_err());
        assert!(check_dialog(&dialog(vec![vorschau(601, zeichnung(0))])).is_err());
        assert!(check_dialog(&dialog(vec![vorschau(600, zeichnung(0))])).is_ok());
        // Über den Host-Aufruf: `open-dialog` gibt den Fehler zurück, nichts landet im Postfach.
        let mut r = Recorder(Arc::new(Mutex::new(mailbox())));
        assert!(
            r.open_dialog(dialog(vec![vorschau(120, vec![1, 2, 3])]))
                .is_err()
        );
        assert!(lock(&r.0).events.is_empty());
    }

    /// Tabellengrenzen über `open-dialog`: 10 000 Zeilen und 32 Spalten gehen, 10 001 Zeilen
    /// oder 33 Spalten sind ein Fehler für das Plug-in (nichts landet im Postfach).
    #[test]
    fn table_limits() {
        assert_eq!((MAX_TABLE_ROWS, MAX_TABLE_COLUMNS), (10_000, 32));
        let mut r = Recorder(Arc::new(Mutex::new(mailbox())));
        let mit = |kind| dialog(vec![mit_art("t", kind)]);
        assert!(r.open_dialog(mit(tabelle(2, 10_000, 2))).is_ok());
        assert!(r.open_dialog(mit(tabelle(32, 1, 32))).is_ok());
        let n = lock(&r.0).events.len();
        assert!(r.open_dialog(mit(tabelle(2, 10_001, 2))).is_err());
        assert!(r.open_dialog(mit(tabelle(33, 1, 0))).is_err());
        assert_eq!(lock(&r.0).events.len(), n);
    }

    /// Ein Dialog, der nicht mehr ins Postfach passt, ist ein Fehler für das Plug-in.
    #[test]
    fn huge_dialog_is_refused() {
        let mut r = Recorder(Arc::new(Mutex::new(mailbox())));
        let mut zellen = tabelle(MAX_TABLE_COLUMNS, MAX_TABLE_ROWS, MAX_TABLE_COLUMNS);
        if let FieldKind::Table((_, rows, _)) = &mut zellen {
            for r in rows.iter_mut() {
                for c in r.cells.iter_mut() {
                    *c = "x".repeat(64);
                }
            }
        }
        let d = dialog(vec![mit_art("t", zellen)]);
        assert!(check_dialog(&d).is_ok());
        assert_eq!(r.open_dialog(d), Err(queue_full()));
        assert!(
            !lock(&r.0)
                .events
                .iter()
                .any(|e| matches!(e, HostEvent::OpenDialog { .. }))
        );
    }

    /// Ohne Dienste (etwa in `init`) und außerhalb einer Transaktion scheitern die Aufrufe, ohne
    /// etwas zu ändern; nur eigene Griffe gelten; Ordnerpfade werden vorher geprüft.
    #[test]
    fn calls_without_services() {
        use crate::runtime::Section;
        let mut r = Recorder(Arc::new(Mutex::new(mailbox())));
        assert_eq!(r.document_get(), None);
        assert!(r.document_begin("x", None, false).is_err());
        assert!(lock(&r.0).transaction.is_none());
        let s = Section {
            schema: 1,
            bytes: Vec::new(),
        };
        assert!(r.document_set(s).is_err());
        assert!(r.document_commit().is_err());
        r.document_rollback();
        assert!(r.files_read(1).is_err());
        lock(&r.0).add_handle(1);
        assert_eq!(r.files_read(1), Err(unavailable()));
        assert_ne!(r.folder_read("../x"), Err(unavailable()));
        // Ein freigegebenes Recht fehlt: `model-read` ist weder deklariert noch angeboten.
        assert_eq!(
            r.model_sketches(),
            Err(tr!("plugin-right-missing", right = "model-read"))
        );
    }

    /// Griffe fallen in der Reihenfolge ihrer Vergabe weg, nicht nach ihrem Wert.
    #[test]
    fn oldest_handles_fall_first() {
        let mut mb = mailbox();
        for h in (0..=MAX_FILE_HANDLES as u64).rev() {
            mb.add_handle(h + 10);
        }
        assert_eq!(mb.handles.len(), MAX_FILE_HANDLES);
        let erster = MAX_FILE_HANDLES as u64 + 10;
        assert!(!mb.handles.contains(&erster), "der zuerst vergebene fällt");
        assert!(
            mb.handles.contains(&10),
            "der kleinste, aber jüngste bleibt"
        );
        // Ein schon bekannter Griff zählt nicht doppelt.
        mb.add_handle(10);
        assert_eq!(mb.handles.len(), MAX_FILE_HANDLES);
    }

    /// Ordner-Dienst, der eine feste Zahl von Einträgen liefert.
    struct Ordner(usize);

    impl HostServices for Ordner {
        fn offers(&self, right: Right) -> bool {
            right == Right::FsFolder
        }
        fn document_get(&mut self, _: &str) -> Option<crate::runtime::Section> {
            None
        }
        fn document_begin(&mut self, _: &str, _: &str, _: &str, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn document_set(&mut self, _: &str, _: crate::runtime::Section) -> Result<(), String> {
            Ok(())
        }
        fn document_remove(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn document_commit(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn document_rollback(&mut self, _: &str) {}
        fn files_read(&mut self, _: &str, _: u64) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }
        fn files_write(&mut self, _: &str, _: u64, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn folder_list(&mut self, _: &str, _: &str) -> Result<Vec<String>, String> {
            Ok(vec!["a".to_string(); self.0])
        }
        fn files_size(&mut self, _: &str, _: u64) -> Result<u64, String> {
            Ok(10)
        }
        fn files_read_at(&mut self, _: &str, _: u64, _: u64, len: u32) -> Result<Vec<u8>, String> {
            Ok(vec![0; len as usize])
        }
        fn files_append(&mut self, _: &str, _: u64, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn files_finish(&mut self, _: &str, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn folder_size(&mut self, _: &str, _: &str) -> Result<u64, String> {
            Ok(10)
        }
        fn folder_read_at(
            &mut self,
            _: &str,
            _: &str,
            _: u64,
            len: u32,
        ) -> Result<Vec<u8>, String> {
            Ok(vec![0; len as usize])
        }
        fn folder_append(&mut self, _: &str, _: &str, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn folder_finish(&mut self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    /// Ein Recorder mit erteiltem `fs-folder` und dem Ordner-Dienst `n`.
    fn mit_ordner(n: usize) -> Recorder {
        let manifest = Manifest::parse(
            "id = \"a.b\"\nname = \"A\"\nversion = \"0.1.0\"\napi = \"1.0\"\nauthor = \"x\"\n\
             license = \"MIT\"\ndescription = \"d\"\nrights = [\"fs-folder\"]\n",
        )
        .unwrap();
        let mut rights = Rights::default();
        rights.answer(Right::FsFolder, Answer::Allow);
        let mut mb = Mailbox::new("a.b".into(), 1, manifest, rights);
        mb.offered = [Right::FsFolder].into();
        let services: Box<dyn HostServices> = Box::new(Ordner(n));
        mb.services = Some(Arc::new(Mutex::new(services)));
        Recorder(Arc::new(Mutex::new(mb)))
    }

    #[test]
    fn folder_list_is_capped() {
        assert_eq!(
            mit_ordner(MAX_FOLDER_ENTRIES)
                .folder_list("")
                .map(|v| v.len()),
            Ok(MAX_FOLDER_ENTRIES)
        );
        assert_eq!(
            mit_ordner(MAX_FOLDER_ENTRIES + 1).folder_list(""),
            Err(tr!(
                "plugin-folder-too-many-entries",
                max = MAX_FOLDER_ENTRIES.to_string()
            ))
        );
        assert!(mit_ordner(1).folder_list("nul").is_err(), "Gerätename");
    }

    /// Im Nur-Lesen-Modus scheitern alle ändernden Aufrufe, Lesen geht.
    #[test]
    fn read_only_mode_blocks_writes() {
        use crate::runtime::Section;
        let mut r = mit_ordner(1);
        lock(&r.0).read_only = true;
        lock(&r.0).add_handle(3);
        let verboten = Err(tr!("plugin-call-read-only"));
        assert_eq!(r.document_begin("x", None, false), verboten);
        let s = Section {
            schema: 1,
            bytes: Vec::new(),
        };
        assert_eq!(r.document_set(s), verboten);
        assert_eq!(r.document_remove(), verboten);
        assert_eq!(r.document_commit(), verboten);
        assert_eq!(r.files_write(3, b"x"), verboten);
        assert_eq!(r.folder_write("a.txt", b"x"), verboten);
        assert_eq!(r.files_append(3, b"x"), verboten);
        assert_eq!(r.files_finish(3), verboten);
        assert_eq!(r.folder_append("a.txt", b"x"), verboten);
        assert_eq!(r.folder_finish("a.txt"), verboten);
        assert!(r.folder_list("").is_ok());
        assert!(r.files_read(3).is_ok());
        assert_eq!(r.files_size(3), Ok(10));
        assert_eq!(r.files_read_at(3, 0, 4).map(|b| b.len()), Ok(4));
        assert_eq!(r.folder_size("a.txt"), Ok(10));
        assert_eq!(r.folder_read_at("a.txt", 0, 4).map(|b| b.len()), Ok(4));
        r.files_abort(3);
        r.folder_abort("a.txt");
        lock(&r.0).read_only = false;
        assert!(r.document_begin("x", None, false).is_ok());
    }

    /// Körper-Dienst, der seine Aufrufe zählt.
    struct Koerper(Arc<Mutex<Vec<&'static str>>>);

    impl HostServices for Koerper {
        fn offers(&self, right: Right) -> bool {
            right == Right::ModelWrite
        }
        fn document_get(&mut self, _: &str) -> Option<crate::runtime::Section> {
            None
        }
        fn document_begin(&mut self, _: &str, _: &str, _: &str, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn document_set(&mut self, _: &str, _: crate::runtime::Section) -> Result<(), String> {
            Ok(())
        }
        fn document_remove(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn document_commit(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn document_rollback(&mut self, _: &str) {}
        fn files_read(&mut self, _: &str, _: u64) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }
        fn files_write(&mut self, _: &str, _: u64, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn bodies_insert(
            &mut self,
            _: &str,
            _: BodyRecipe,
            _: BodyProps,
            _: Vec<u8>,
        ) -> Result<u64, String> {
            lock(&self.0).push("insert");
            Ok(7)
        }
        fn bodies_replace(
            &mut self,
            _: &str,
            _: u64,
            _: BodyRecipe,
            _: BodyProps,
            _: Vec<u8>,
        ) -> Result<(), String> {
            lock(&self.0).push("replace");
            Err("not-owner".into())
        }
        fn bodies_remove(&mut self, _: &str, _: u64) -> Result<(), String> {
            lock(&self.0).push("remove");
            Ok(())
        }
        fn bodies_own(&mut self, _: &str) -> Result<Vec<BodyInfo>, String> {
            lock(&self.0).push("own");
            Ok(Vec::new())
        }
    }

    /// Ein Recorder mit `model-write` im Manifest und dem Körper-Dienst; `erlaubt`: dauerhaft
    /// erlaubt.
    fn mit_koerpern(erlaubt: bool) -> (Recorder, Arc<Mutex<Vec<&'static str>>>) {
        let manifest = Manifest::parse(
            "id = \"a.b\"\nname = \"A\"\nversion = \"0.1.0\"\napi = \"1.0\"\nauthor = \"x\"\n\
             license = \"MIT\"\ndescription = \"d\"\nrights = [\"model-write\"]\n",
        )
        .unwrap();
        let mut rights = Rights::default();
        if erlaubt {
            rights.answer(Right::ModelWrite, Answer::Allow);
        }
        let mut mb = Mailbox::new("a.b".into(), 1, manifest, rights);
        mb.offered = [Right::ModelWrite].into();
        let aufrufe = Arc::new(Mutex::new(Vec::new()));
        let services: Box<dyn HostServices> = Box::new(Koerper(aufrufe.clone()));
        mb.services = Some(Arc::new(Mutex::new(services)));
        (Recorder(Arc::new(Mutex::new(mb))), aufrufe)
    }

    fn quader() -> BodyRecipe {
        use crate::runtime::{ExtrudeDirection, ExtrudeRecipe, Placement};
        BodyRecipe::Extrude(ExtrudeRecipe {
            plane: Placement {
                origin: (0.0, 0.0, 0.0),
                x_dir: (1.0, 0.0, 0.0),
                normal: (0.0, 0.0, 1.0),
            },
            profile: Profile {
                outer: Vec::new(),
                holes: Vec::new(),
                key: String::new(),
            },
            depth: 1.0,
            direction: ExtrudeDirection::OneSide,
        })
    }

    fn name() -> BodyProps {
        BodyProps {
            name: "K".into(),
            color: None,
            folder: None,
            note: None,
        }
    }

    /// `bodies.*` im Recorder: Recht, schreibender Aufruf, offener Schritt (nicht für `own`),
    /// `params` höchstens 1 MiB; erst dann der Dienst, dessen Fehlertext unverändert durchgeht.
    #[test]
    fn body_calls_are_gated() {
        // Ohne Recht: kein Dienst.
        let (mut r, aufrufe) = mit_koerpern(false);
        let fehlt = Some(tr!("plugin-right-missing", right = "model-write"));
        assert_eq!(r.bodies_insert(quader(), name(), Vec::new()).err(), fehlt);
        assert_eq!(r.bodies_own().err(), fehlt);
        assert!(lock(&aufrufe).is_empty());

        let (mut r, aufrufe) = mit_koerpern(true);
        // Nur lesen: nichts ändern; `own` schreibt nichts und geht auch hier (`on-model`).
        lock(&r.0).read_only = true;
        let verboten = Some(tr!("plugin-call-read-only"));
        assert_eq!(
            r.bodies_insert(quader(), name(), Vec::new()).err(),
            verboten
        );
        assert_eq!(r.bodies_remove(1).err(), verboten);
        assert_eq!(r.bodies_own().map(|v| v.len()), Ok(0));
        assert_eq!(*lock(&aufrufe), ["own"]);
        lock(&r.0).read_only = false;
        // Ohne Schritt: `no-transaction`; `own` geht.
        let ohne = Some(NO_TRANSACTION.to_string());
        assert_eq!(r.bodies_insert(quader(), name(), Vec::new()).err(), ohne);
        assert_eq!(
            r.bodies_replace(1, quader(), name(), Vec::new()).err(),
            ohne
        );
        assert_eq!(r.bodies_remove(1).err(), ohne);
        assert_eq!(r.bodies_own().map(|v| v.len()), Ok(0));
        assert_eq!(*lock(&aufrufe), ["own", "own"]);
        // Im Schritt: `params` über 1 MiB ohne Dienst, genau 1 MiB geht.
        r.document_begin("x", None, false).unwrap();
        assert_eq!(
            r.bodies_insert(quader(), name(), vec![0; MAX_BODY_PARAMS + 1]),
            Err(PARAMS_TOO_LARGE.to_string())
        );
        assert_eq!(lock(&r.0).transaction.map(|t| t.changed), Some(false));
        assert_eq!(
            r.bodies_insert(quader(), name(), vec![0; MAX_BODY_PARAMS]),
            Ok(7)
        );
        assert_eq!(lock(&r.0).transaction.map(|t| t.changed), Some(true));
        // Der Fehlertext des Programms kommt unverändert an.
        assert_eq!(
            r.bodies_replace(7, quader(), name(), Vec::new()),
            Err("not-owner".to_string())
        );
        assert_eq!(r.bodies_remove(7), Ok(()));
        assert_eq!(
            *lock(&aufrufe),
            ["own", "own", "insert", "replace", "remove"]
        );
    }

    /// Vorprüfung vor dem Heben (Minor 1): Recht, schreibender Aufruf und offener Schritt kommen
    /// vor allem anderen, dann `params`, dann das Byte-Budget des Schritts (Ruling 21).
    #[test]
    fn body_check_order_and_step_budget() {
        let (mut r, _) = mit_koerpern(false);
        let fehlt = Err(tr!("plugin-right-missing", right = "model-write"));
        assert_eq!(r.bodies_check(MAX_BODY_PARAMS + 1, usize::MAX), fehlt);
        let (mut r, aufrufe) = mit_koerpern(true);
        lock(&r.0).read_only = true;
        assert_eq!(
            r.bodies_check(MAX_BODY_PARAMS + 1, usize::MAX),
            Err(tr!("plugin-call-read-only"))
        );
        lock(&r.0).read_only = false;
        assert_eq!(
            r.bodies_check(MAX_BODY_PARAMS + 1, usize::MAX),
            Err(NO_TRANSACTION.to_string())
        );
        r.document_begin("x", None, false).unwrap();
        assert_eq!(
            r.bodies_check(MAX_BODY_PARAMS + 1, 0),
            Err(PARAMS_TOO_LARGE.to_string())
        );
        // Genau das Budget passt; was gezählt ist, fehlt danach.
        assert_eq!(r.bodies_check(0, MAX_STEP_BODY_BYTES), Ok(()));
        assert_eq!(
            r.bodies_check(0, MAX_STEP_BODY_BYTES + 1),
            Err(STEP_TOO_LARGE.to_string())
        );
        r.bodies_spent(MAX_STEP_BODY_BYTES - 10);
        assert_eq!(r.bodies_check(0, 10), Ok(()));
        assert_eq!(r.bodies_check(0, 11), Err(STEP_TOO_LARGE.to_string()));
        assert!(
            lock(&aufrufe).is_empty(),
            "die Vorprüfung ruft keinen Dienst"
        );
        // Ein neuer Schritt beginnt mit vollem Budget.
        r.document_rollback();
        r.document_begin("x", None, false).unwrap();
        assert_eq!(r.bodies_check(0, MAX_STEP_BODY_BYTES), Ok(()));
    }

    /// Eigener Datenordner (0.5): ohne Recht; in Lese-Aufrufen nur lesen; ohne Ordner (vor dem
    /// Start) nicht verfügbar.
    #[test]
    fn data_calls_without_right_and_read_only() {
        let root = std::env::temp_dir().join(format!("planora-data-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let manifest = mailbox().manifest;
        let mut r = Recorder(Arc::new(Mutex::new(Mailbox::new(
            "a.b".into(),
            1,
            manifest,
            Rights::default(),
        ))));
        assert_eq!(r.data_write(Area::Data, "a.txt", b"x"), Err(unavailable()));
        assert_eq!(r.data_usage(), 0);
        lock(&r.0).data = Some(Arc::new(data::Datenordner::in_root(&root, "a.b", 1)));
        assert_eq!(r.data_write(Area::Data, "a.txt", b"daten"), Ok(()));
        assert_eq!(r.data_append(Area::Cache, "b.txt", b"teil"), Ok(()));
        lock(&r.0).read_only = true;
        let verboten = Err(tr!("plugin-call-read-only"));
        assert_eq!(r.data_write(Area::Data, "a.txt", b"x"), verboten);
        assert_eq!(r.data_append(Area::Data, "a.txt", b"x"), verboten);
        assert_eq!(r.data_finish(Area::Cache, "b.txt"), verboten);
        assert_eq!(r.data_remove(Area::Data, "a.txt"), verboten);
        assert_eq!(r.data_read(Area::Data, "a.txt"), Ok(b"daten".to_vec()));
        assert_eq!(
            r.data_read_at(Area::Data, "a.txt", 1, 2),
            Ok(b"at".to_vec())
        );
        assert_eq!(r.data_size(Area::Data, "a.txt"), Ok(5));
        assert_eq!(r.data_list(Area::Data, ""), Ok(vec!["a.txt".to_string()]));
        assert_eq!(
            r.data_list(Area::Cache, ""),
            Ok(Vec::new()),
            "Zwischendatei unsichtbar"
        );
        assert_eq!(r.data_usage(), 9);
        r.data_abort(Area::Cache, "b.txt");
        assert_eq!(r.data_usage(), 5);
        assert!(r.data_read(Area::Data, "").is_err());
        assert!(r.data_read(Area::Data, "../a.txt").is_err());
        lock(&r.0).read_only = false;
        assert_eq!(r.data_remove(Area::Data, "a.txt"), Ok(()));
        assert_eq!(r.data_usage(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Die Stück-Aufrufe (0.5): fremder Griff, zu großes Stück, ungültiger Pfad scheitern im Host.
    #[test]
    fn chunk_calls_are_checked() {
        use crate::services::MAX_BYTES;
        let mut r = mit_ordner(1);
        lock(&r.0).add_handle(3);
        let griff = Some(tr!("plugin-file-bad-handle"));
        assert_eq!(r.files_size(4).err(), griff);
        assert_eq!(r.files_read_at(4, 0, 1).err(), griff);
        assert_eq!(r.files_append(4, b"x").err(), griff);
        assert_eq!(r.files_finish(4).err(), griff);
        let zu_gross = Err(tr!("plugin-data-too-large", max = "64"));
        assert_eq!(r.files_read_at(3, 0, MAX_BYTES as u32 + 1), zu_gross);
        assert_eq!(r.folder_read_at("a.txt", 0, MAX_BYTES as u32 + 1), zu_gross);
        assert_eq!(
            r.files_read_at(3, 0, MAX_BYTES as u32).map(|b| b.len()),
            Ok(MAX_BYTES)
        );
        assert!(r.folder_size("../a").is_err());
        assert!(r.folder_read_at("nul", 0, 1).is_err());
        let leer = Err(tr!("plugin-folder-bad-path", path = ""));
        assert_eq!(r.folder_append("", b"x"), leer);
        assert_eq!(r.folder_finish(""), leer);
        assert!(r.files_append(3, b"x").is_ok());
        assert!(r.files_finish(3).is_ok());
        assert!(r.folder_append("a.txt", b"x").is_ok());
        assert!(r.folder_finish("a.txt").is_ok());
    }

    #[test]
    fn one_file_dialog_at_a_time() {
        use crate::runtime::{FileFilter, FileMode};
        let mut r = Recorder(Arc::new(Mutex::new(mailbox())));
        let erst = r.choose_file(FileMode::Save, Vec::new(), "a.txt");
        let zweit = r.choose_file(FileMode::Open, Vec::new(), "");
        let viele = vec![
            FileFilter {
                label_key: "f".into(),
                extensions: Vec::new(),
            };
            MAX_FILE_FILTERS + 1
        ];
        let dritt = r.choose_file(FileMode::Open, viele, "");
        let mb = lock(&r.0);
        assert_eq!(mb.file_open, Some(erst));
        assert_eq!(
            mb.events
                .iter()
                .filter(|e| matches!(e, HostEvent::ChooseFile { .. }))
                .count(),
            1
        );
        let fehler: Vec<u64> = mb
            .deliveries
            .iter()
            .filter(|(_, r)| matches!(r, RequestResult::Failed(_)))
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(fehler, [zweit, dritt]);
    }

    fn befehl(id: &str) -> Command {
        Command {
            id: id.into(),
            label_key: "k".into(),
            icon: None,
            shortcut: None,
            workspace: None,
            places: Vec::new(),
        }
    }

    #[test]
    fn registration_is_checked() {
        let ok = Registration {
            commands: (0..MAX_COMMANDS).map(|n| befehl(&n.to_string())).collect(),
            workspaces: Vec::new(),
            settings: None,
        };
        assert!(check_registration(&ok).is_ok());
        let viele = Registration {
            commands: (0..=MAX_COMMANDS).map(|n| befehl(&n.to_string())).collect(),
            workspaces: Vec::new(),
            settings: None,
        };
        assert!(check_registration(&viele).is_err());
        let mut lang = befehl("a");
        lang.shortcut = Some("x".repeat(MAX_COMMAND_STRING + 1));
        assert!(
            check_registration(&Registration {
                commands: vec![lang],
                workspaces: Vec::new(),
                settings: None,
            })
            .is_err()
        );
    }

    /// Ein Stacktrace über [`MAX_TRACE`] (16 KiB) wird gekürzt: eine Zeile je Rahmen, am Ende „…“,
    /// gültiges UTF-8 auch mitten in einem mehrbyteigen Zeichen.
    #[test]
    fn trace_is_cut_at_max_trace() {
        assert_eq!(MAX_TRACE, 16 << 10);
        let rahmen = |n: usize| runtime::TraceFrame {
            function: Some(format!("zähler::schritt_{n}")),
            file: Some("src/lib.rs".into()),
            line: Some(n as u32),
        };
        // Wenige Rahmen bleiben ganz.
        let kurz: Vec<_> = (0..20).map(rahmen).collect();
        let voll = runtime::format_trace(&kurz);
        assert!(voll.len() < MAX_TRACE);
        assert_eq!(trace_text(&kurz), voll);
        // Dreitausend Rahmen sind weit über der Grenze.
        let lang: Vec<_> = (0..3000).map(rahmen).collect();
        let ganz = runtime::format_trace(&lang);
        assert!(ganz.len() > 4 * MAX_TRACE, "{} Bytes", ganz.len());
        let gekuerzt = trace_text(&lang);
        assert!(gekuerzt.len() <= MAX_TRACE, "{} Bytes", gekuerzt.len());
        // Fast bis zur Grenze gefüllt, mit dem Auslassungszeichen am Ende, vom Anfang her.
        assert!(gekuerzt.len() > MAX_TRACE - 8, "{} Bytes", gekuerzt.len());
        assert!(gekuerzt.ends_with('\u{2026}'));
        assert!(ganz.starts_with(gekuerzt.trim_end_matches('\u{2026}')));
        assert!(gekuerzt.starts_with("  0: zähler::schritt_0 (src/lib.rs:0)"));
    }

    /// Befehl, Arbeitsbereich und Gruppe haben je ihren Text für einen zu langen Text.
    #[test]
    fn area_and_group_texts_have_own_message() {
        let lang = "x".repeat(MAX_COMMAND_STRING + 1);
        let max = MAX_COMMAND_STRING.to_string();
        let grund = |r: &Registration| match check_registration(r) {
            Err(PluginError::Load(t)) => t,
            other => panic!("{other:?}"),
        };
        let mut befehl_lang = anmeldung(&["a"]);
        befehl_lang.commands[0].icon = Some(lang.clone());
        let befehl_text = grund(&befehl_lang);
        assert_eq!(
            befehl_text,
            tr!("plugin-command-string-too-long", max = max.clone())
        );
        let mut bereich_lang = anmeldung(&["a"]);
        bereich_lang.workspaces[0].label_key = lang.clone();
        let bereich_text = grund(&bereich_lang);
        assert_eq!(
            bereich_text,
            tr!("plugin-workspace-string-too-long", max = max.clone())
        );
        let mut gruppe_lang = anmeldung(&["a"]);
        gruppe_lang.workspaces[0].toolbar[0].label_key = lang;
        let gruppe_text = grund(&gruppe_lang);
        assert_eq!(gruppe_text, tr!("plugin-group-string-too-long", max = max));
        // Drei verschiedene Texte, jeder nennt seine Art.
        assert_ne!(befehl_text, bereich_text);
        assert_ne!(bereich_text, gruppe_text);
        assert_ne!(befehl_text, gruppe_text);
    }

    #[test]
    fn too_many_places_refused() {
        let mit = |places: Vec<String>| {
            let mut c = befehl("a");
            c.places = places;
            Registration {
                commands: vec![c],
                workspaces: Vec::new(),
                settings: None,
            }
        };
        let acht: Vec<String> = (0..MAX_PLACES).map(|n| format!("menu.x{n}")).collect();
        assert!(check_registration(&mit(acht.clone())).is_ok());
        let mut neun = acht;
        neun.push("menu.create".into());
        assert!(matches!(
            check_registration(&mit(neun)),
            Err(PluginError::Load(_))
        ));
        let lang = vec!["x".repeat(MAX_COMMAND_STRING + 1)];
        assert!(matches!(
            check_registration(&mit(lang)),
            Err(PluginError::Load(_))
        ));
    }

    /// `hidden` steht allein; mit einem weiteren Platz weist die Anmeldung ab.
    #[test]
    fn hidden_place_must_stand_alone() {
        let mit = |places: &[&str]| {
            let mut c = befehl("a");
            c.places = places.iter().map(|p| (*p).to_string()).collect();
            Registration {
                commands: vec![c],
                workspaces: Vec::new(),
                settings: None,
            }
        };
        assert!(check_registration(&mit(&["hidden"])).is_ok());
        for gemischt in [&["hidden", "menu.create"][..], &["menu.nirgends", "hidden"]] {
            let Err(PluginError::Load(text)) = check_registration(&mit(gemischt)) else {
                panic!("{gemischt:?} muss abgewiesen werden");
            };
            assert!(text.contains("hidden"), "{text}");
        }
    }

    fn gruppe(id: &str, buttons: &[&str]) -> crate::runtime::ToolbarGroup {
        crate::runtime::ToolbarGroup {
            id: id.into(),
            label_key: "k".into(),
            buttons: buttons.iter().map(|b| (*b).into()).collect(),
            more: Vec::new(),
        }
    }

    /// Eine Anmeldung mit je einem Arbeitsbereich pro Kennung: Befehl `c-<kennung>` im
    /// Arbeitsbereich, eine Gruppe mit diesem Knopf.
    fn anmeldung(ids: &[&str]) -> Registration {
        let mut commands = Vec::new();
        let mut workspaces = Vec::new();
        for id in ids {
            let cmd = format!("c-{id}");
            let mut c = befehl(&cmd);
            c.workspace = Some((*id).into());
            commands.push(c);
            workspaces.push(crate::runtime::Workspace {
                id: (*id).into(),
                label_key: "k".into(),
                icon: None,
                toolbar: vec![gruppe("g", &[&cmd])],
            });
        }
        Registration {
            commands,
            workspaces,
            settings: None,
        }
    }

    fn mit_knopf(id: &str, knopf: &str) -> Registration {
        let mut r = anmeldung(&[id]);
        r.workspaces[0].toolbar[0].buttons = vec![knopf.into()];
        r
    }

    /// Ein Befehl nennt einen Arbeitsbereich, den es nicht gibt.
    fn mit_befehl_in(id: &str) -> Registration {
        let mut r = anmeldung(&["a"]);
        let mut c = befehl("extra");
        c.workspace = Some(id.into());
        r.commands.push(c);
        r
    }

    fn mit_gruppen(id: &str, n: usize) -> Registration {
        let mut r = anmeldung(&[id]);
        r.workspaces[0].toolbar = (0..n).map(|i| gruppe(&format!("g{i}"), &[])).collect();
        r
    }

    fn mit_knoepfen(id: &str, n: usize) -> Registration {
        let mut r = anmeldung(&[id]);
        let cmd = format!("c-{id}");
        r.workspaces[0].toolbar = vec![gruppe("g", &vec![cmd.as_str(); n])];
        r
    }

    #[test]
    fn registration_checks_workspaces() {
        assert!(check_registration(&anmeldung(&["a", "b"])).is_ok());
        assert!(check_registration(&anmeldung(&["a-1", "b"])).is_ok());
        let acht: Vec<String> = (0..MAX_WORKSPACES).map(|n| format!("w{n}")).collect();
        let acht: Vec<&str> = acht.iter().map(String::as_str).collect();
        assert!(check_registration(&anmeldung(&acht)).is_ok());
        assert!(check_registration(&mit_gruppen("a", MAX_TOOLBAR_GROUPS)).is_ok());
        assert!(check_registration(&mit_knoepfen("a", MAX_GROUP_BUTTONS)).is_ok());
        let mut fremd = anmeldung(&["a", "b"]);
        // Ein Knopf von „a“ nennt den Befehl von „b“.
        fremd.workspaces[0].toolbar[0].buttons = vec!["c-b".into()];
        let mut mehr = anmeldung(&["a"]);
        // „mehr“ zählt mit: 32 sichtbar und einer unter „mehr“.
        mehr.workspaces[0].toolbar[0].buttons = vec!["c-a".into(); MAX_GROUP_BUTTONS];
        mehr.workspaces[0].toolbar[0].more = vec!["c-a".into()];
        let mut lang = anmeldung(&["a"]);
        lang.workspaces[0].label_key = "x".repeat(MAX_COMMAND_STRING + 1);
        for kaputt in [
            anmeldung(&["a", "a"]),
            anmeldung(&[""]),
            anmeldung(&["Groß"]),
            anmeldung(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]),
            mit_knopf("a", "gibt-es-nicht"),
            mit_befehl_in("c"),
            mit_gruppen("a", MAX_TOOLBAR_GROUPS + 1),
            mit_knoepfen("a", MAX_GROUP_BUTTONS + 1),
            fremd,
            mehr,
            lang,
        ] {
            assert!(matches!(
                check_registration(&kaputt),
                Err(PluginError::Load(_))
            ));
        }
    }

    #[test]
    fn mailbox_is_capped_in_bytes() {
        let mut mb = mailbox();
        // Direkt ins Postfach (ohne Kürzen): 1024 × 16 KiB wären 16 MiB.
        let big = "x".repeat(16 << 10);
        for _ in 0..MAX_QUEUE {
            mb.event(HostEvent::Message {
                plugin: "a.b".into(),
                level: Level::Info,
                text: big.clone(),
            });
        }
        // Über 8 MiB: verworfen, genau ein Hinweis.
        let hinweise = mb
            .events
            .iter()
            .filter(|e| matches!(e, HostEvent::Log { .. }))
            .count();
        assert_eq!(hinweise, 1);
        assert!(mb.bytes <= MAX_MAILBOX_BYTES);
        assert!(
            mb.events.len() < MAX_QUEUE,
            "nach Bytes begrenzt, nicht nach Zahl"
        );
        // Ein großes Netz-Ergebnis zählt nicht mit (begrenzt durch MAX_NET und das Programm).
        mb.deliver(
            7,
            RequestResult::Http(runtime::HttpResponse {
                status: 200,
                body: vec![0; 16 << 20],
            }),
        );
        assert!(matches!(mb.deliveries[..], [(7, RequestResult::Http(_))]));
        // Abgeholt ist wieder Platz.
        mb.take_events();
        assert_eq!(mb.bytes, 0);
    }

    #[test]
    fn waiting_requests_count_into_mailbox() {
        let mut mb = mailbox();
        // Eine offene Nachfrage zu `net`; weitere Netzanfragen warten mit ihrer Adresse.
        let url = format!("https://example.org/{}", "a".repeat(8 << 10));
        mb.ask(Pending::Net {
            request: 1,
            url: url.clone(),
        });
        let mut n = 1;
        while mb.deliveries.is_empty() {
            n += 1;
            assert!(n < 2000, "nie begrenzt");
            mb.ask(Pending::Net {
                request: n,
                url: url.clone(),
            });
        }
        // Die erste, die nicht mehr passt, bekommt `failed`; nichts wartet über der Grenze.
        assert!(matches!(mb.deliveries[..], [(r, RequestResult::Failed(_))] if r == n));
        assert!(mb.bytes + mb.pending_bytes <= MAX_MAILBOX_BYTES);
        assert_eq!(mb.waiting.len() as u64, n - 2);
        // Beantwortet: der Platz ist wieder frei.
        let done = mb.take_pending(Right::Net);
        assert_eq!(done.len() as u64, n - 1);
        assert_eq!(mb.pending_bytes, 0);
    }

    #[test]
    fn at_most_four_net_requests() {
        let mut mb = mailbox();
        for n in 1..=(MAX_NET as u64 + 2) {
            mb.net(n, "https://example.org/".into());
        }
        assert_eq!(mb.net_open.len(), MAX_NET);
        let failed: Vec<u64> = mb
            .deliveries
            .iter()
            .filter(|(_, r)| matches!(r, RequestResult::Failed(_)))
            .map(|(n, _)| *n)
            .collect();
        assert_eq!(failed, vec![MAX_NET as u64 + 1, MAX_NET as u64 + 2]);
    }

    #[test]
    fn commands_matched_exactly() {
        // `a.b` mit Befehl `c.x` und `a.b.c` mit Befehl `x` ergeben beide „a.b.c.x“.
        let entry = |id: &str| PluginEntry {
            id: id.into(),
            found: Vec::new(),
            active: None,
            state: EntryState::Running,
            rights: Rights::default(),
            failures: 0,
        };
        let slot = |cmd: &str| Slot {
            commands: vec![befehl(cmd)],
            ..Slot::new()
        };
        let entries = vec![entry("a.b"), entry("a.b.c")];
        let slots = vec![slot("c.x"), slot("x")];
        assert_eq!(command_target(&entries, &slots, "a.b.c", "x"), Some(1));
        assert_eq!(command_target(&entries, &slots, "a.b", "c.x"), Some(0));
        assert_eq!(command_target(&entries, &slots, "a.b", "x"), None);
        assert_eq!(command_target(&entries, &slots, "a", "b.c.x"), None);
    }
}
