//! Die festen Kennungen und Grenzen des Plug-in-Vertrags an einer Stelle (Etappe 7, Task 2).
//!
//! Die Tabellen sind die Grundlage des Gleichheitstests gegen die Tabelle im SDK (Task 6): Das
//! Programm kennt Host und Dokument, darum steht die Zusammenfassung hier. Eine Kennung ist der
//! Anfang eines Fehlertexts vor „: “ und wird nicht übersetzt; der Text danach darf sich
//! unterscheiden.

use planora_feature::plugin_codes as body;
use planora_plugin_host::codes as host;

/// Alle festen Fehlerkennungen des Programms (Host und Dokument), jede genau einmal.
pub const CODES: &[&str] = &[
    host::NOT_IN_JOB,
    host::TOO_MANY_JOBS,
    host::NO_DOCUMENT,
    host::DATA_FULL,
    host::NOT_APPENDING,
    host::TRANSACTION_OPEN,
    host::NO_TRANSACTION,
    host::PARAMS_TOO_LARGE,
    host::STEP_TOO_LARGE,
    host::INVALID_RECIPE,
    host::CANCELLED,
    host::SERVICE_UNAVAILABLE,
    body::UNSUPPORTED,
    body::UNKNOWN_BODY,
    body::NOT_OWNER,
    body::IN_USE,
    body::TOO_MANY_BODIES,
    body::DOCUMENT_CHANGED,
];

/// Alle Grenzen des Plug-in-Vertrags: Name in kebab-case der Konstante (`MAX_BODY_PARAMS` wird
/// `max-body-params`) und Wert (Bytes, Zeichen oder Anzahl, je nach Grenze). Dazu die Vorgabe
/// `data-mb` des Manifests, die der Test-Host ebenso nachbildet.
pub const LIMITS: &[(&str, u64)] = &[
    // Host: Zeichenfläche
    ("max-layers", planora_plugin_host::canvas::MAX_LAYERS as u64),
    // Host: Jobs
    ("max-running", planora_plugin_host::jobs::MAX_RUNNING as u64),
    ("max-queued", planora_plugin_host::jobs::MAX_QUEUED as u64),
    (
        "max-undelivered",
        planora_plugin_host::jobs::MAX_UNDELIVERED as u64,
    ),
    (
        "max-job-input",
        planora_plugin_host::jobs::MAX_JOB_INPUT as u64,
    ),
    // Host: Körper
    (
        "max-body-params",
        planora_plugin_host::MAX_BODY_PARAMS as u64,
    ),
    (
        "max-step-body-bytes",
        planora_plugin_host::MAX_STEP_BODY_BYTES as u64,
    ),
    (
        "max-recipe-points",
        planora_plugin_host::MAX_RECIPE_POINTS as u64,
    ),
    (
        "max-body-name-chars",
        planora_plugin_host::MAX_BODY_NAME_CHARS as u64,
    ),
    (
        "max-body-folder-chars",
        planora_plugin_host::MAX_BODY_FOLDER_CHARS as u64,
    ),
    (
        "max-body-note-chars",
        planora_plugin_host::MAX_BODY_NOTE_CHARS as u64,
    ),
    // Host: Menüs, Zwischenablage, Vorschau
    ("max-menu-items", planora_plugin_host::MAX_MENU_ITEMS as u64),
    ("max-menu-depth", planora_plugin_host::MAX_MENU_DEPTH as u64),
    ("max-tooltip", planora_plugin_host::MAX_TOOLTIP as u64),
    ("max-clipboard", planora_plugin_host::MAX_CLIPBOARD as u64),
    (
        "max-preview-elements",
        planora_plugin_host::MAX_PREVIEW_ELEMENTS as u64,
    ),
    (
        "max-preview-height",
        planora_plugin_host::MAX_PREVIEW_HEIGHT as u64,
    ),
    // Host: Texte, Anmeldung, Netz, Griffe
    ("max-text", planora_plugin_host::MAX_TEXT as u64),
    ("max-commands", planora_plugin_host::MAX_COMMANDS as u64),
    (
        "max-command-string",
        planora_plugin_host::MAX_COMMAND_STRING as u64,
    ),
    ("max-places", planora_plugin_host::MAX_PLACES as u64),
    ("max-workspaces", planora_plugin_host::MAX_WORKSPACES as u64),
    (
        "max-toolbar-groups",
        planora_plugin_host::MAX_TOOLBAR_GROUPS as u64,
    ),
    (
        "max-group-buttons",
        planora_plugin_host::MAX_GROUP_BUTTONS as u64,
    ),
    ("max-net", planora_plugin_host::MAX_NET as u64),
    (
        "max-file-handles",
        planora_plugin_host::MAX_FILE_HANDLES as u64,
    ),
    // Programm: Fortschrittsbalken aus `ui.progress` je Plug-in
    ("max-bars", crate::plugin_status::MAX_BARS as u64),
    (
        "max-folder-entries",
        planora_plugin_host::MAX_FOLDER_ENTRIES as u64,
    ),
    // Host: Dialoge, Adressen, Dienste
    ("max-fields", planora_plugin_host::MAX_FIELDS as u64),
    (
        "max-dialog-string",
        planora_plugin_host::MAX_DIALOG_STRING as u64,
    ),
    ("max-table-rows", planora_plugin_host::MAX_TABLE_ROWS as u64),
    (
        "max-table-columns",
        planora_plugin_host::MAX_TABLE_COLUMNS as u64,
    ),
    ("max-options", planora_plugin_host::MAX_OPTIONS as u64),
    (
        "max-file-filters",
        planora_plugin_host::MAX_FILE_FILTERS as u64,
    ),
    (
        "max-dialog-bytes",
        planora_plugin_host::MAX_DIALOG_BYTES as u64,
    ),
    (
        "max-url-len",
        planora_plugin_host::rights::MAX_URL_LEN as u64,
    ),
    (
        "max-profile-key-bytes",
        planora_plugin_host::services::MAX_PROFILE_KEY_BYTES as u64,
    ),
    ("max-bytes", planora_plugin_host::services::MAX_BYTES as u64),
    (
        "max-tree-nodes",
        planora_plugin_host::services::MAX_TREE_NODES as u64,
    ),
    (
        "max-tree-depth",
        planora_plugin_host::services::MAX_TREE_DEPTH as u64,
    ),
    (
        "max-tree-string",
        planora_plugin_host::services::MAX_TREE_STRING as u64,
    ),
    (
        "max-tree-commands",
        planora_plugin_host::services::MAX_TREE_COMMANDS as u64,
    ),
    (
        "max-tree-bytes",
        planora_plugin_host::services::MAX_TREE_BYTES as u64,
    ),
    ("max-path", planora_plugin_host::services::MAX_PATH as u64),
    // Host: Einstellungen, Dateien
    (
        "max-settings",
        planora_plugin_host::settings::MAX_SETTINGS as u64,
    ),
    (
        "max-setting-value",
        planora_plugin_host::settings::MAX_SETTING_VALUE as u64,
    ),
    (
        "max-settings-total",
        planora_plugin_host::settings::MAX_SETTINGS_TOTAL as u64,
    ),
    (
        "max-append-file",
        planora_plugin_host::stuecke::MAX_APPEND_FILE,
    ),
    // Verbund-Körper (Vertrag 1.1): Schritte und Kopien je Körper, Kantenwahlen je Schritt,
    // Zeichen eines Schlüssels; Verjüngung betragsmäßig kleiner als `taper-deg` Grad.
    ("compound-steps", planora_compound::MAX_STEPS as u64),
    ("compound-copies", planora_compound::MAX_COPIES as u64),
    (
        "compound-edge-picks",
        planora_compound::MAX_EDGE_PICKS as u64,
    ),
    ("compound-key-chars", planora_compound::MAX_KEY_CHARS as u64),
    ("taper-deg", planora_compound::MAX_TAPER_DEG as u64),
    // Dokument: Körper und Abschnitte
    ("max-body-ops", planora_feature::MAX_BODY_OPS as u64),
    ("max-section-bytes", planora_feature::MAX_SECTION_BYTES),
    (
        "max-sections-total-bytes",
        planora_feature::MAX_SECTIONS_TOTAL_BYTES,
    ),
    // Paket
    ("max-package", planora_plugin_host::package::MAX_PACKAGE),
    ("max-wasm", planora_plugin_host::package::MAX_WASM),
    (
        "max-entries",
        planora_plugin_host::package::MAX_ENTRIES as u64,
    ),
    // Manifest: eine Vorgabe, keine Grenze (Platz im eigenen Datenordner ohne `data-mb`, MiB)
    (
        "data-mb",
        planora_plugin_host::manifest::DEFAULT_DATA_MB as u64,
    ),
];
