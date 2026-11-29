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
    body::UNSUPPORTED,
    body::UNKNOWN_BODY,
    body::NOT_OWNER,
    body::IN_USE,
    body::TOO_MANY_BODIES,
    body::DOCUMENT_CHANGED,
];

/// Alle Grenzen des Plug-in-Vertrags: Name in kebab-case der Konstante (`MAX_BODY_PARAMS` wird
/// `max-body-params`) und Wert (Bytes, Zeichen oder Anzahl, je nach Grenze).
pub const LIMITS: &[(&str, u64)] = &[
    // Host: Zeichenfläche
    ("max-layers", planora_plugin_host::canvas::MAX_LAYERS as u64),
    // Host: Jobs
    ("max-running", planora_plugin_host::jobs::MAX_RUNNING as u64),
    ("max-queued", planora_plugin_host::jobs::MAX_QUEUED as u64),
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
    // Host: Dialoge, Adressen, Dienste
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
];
