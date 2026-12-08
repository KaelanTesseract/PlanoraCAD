//! Die festen Kennungen und Grenzen des Vertrags, wie das Programm sie kennt.
//!
//! Eine Kennung ist der Anfang eines Fehlertexts vor „: “. Die Tabellen sind die eigene Fassung
//! des SDK (es kennt den Quelltext des Programms nicht); ein Test im Programm hält beide gleich.

/// Alle festen Fehlerkennungen, jede genau einmal.
pub const CODES: &[&str] = &[
    "not-in-job",
    "too-many-jobs",
    "no-document",
    "data-full",
    "not-appending",
    "transaction-open",
    "no-transaction",
    "params-too-large",
    "step-too-large",
    "invalid-recipe",
    "cancelled",
    "service-unavailable",
    "unsupported",
    "unknown-body",
    "not-owner",
    "in-use",
    "too-many-bodies",
    "document-changed",
];

/// Alle Grenzen: Name in kebab-case und Wert (Bytes, Zeichen oder Anzahl, je nach Grenze); dazu
/// die Vorgabe `data-mb` des Manifests.
pub const LIMITS: &[(&str, u64)] = &[
    // Zeichenfläche
    ("max-layers", 64),
    // Jobs
    ("max-running", 4),
    ("max-queued", 16),
    ("max-undelivered", 64),
    ("max-job-input", 256 << 20),
    // Körper
    ("max-body-params", 1 << 20),
    ("max-step-body-bytes", 256 << 20),
    ("max-recipe-points", 1_000_000),
    ("max-body-name-chars", 200),
    ("max-body-folder-chars", 200),
    ("max-body-note-chars", 1000),
    // Verbund-Körper (Vertrag 1.1); Verjüngung betragsmäßig kleiner als `taper-deg` Grad
    ("compound-steps", 10_000),
    ("compound-copies", 10_000),
    ("compound-edge-picks", 1000),
    ("compound-key-chars", 64),
    ("taper-deg", 89),
    // Menüs, Zwischenablage, Vorschau
    ("max-menu-items", 64),
    ("max-menu-depth", 3),
    ("max-tooltip", 1 << 10),
    ("max-clipboard", 1 << 20),
    ("max-preview-elements", 100_000),
    ("max-preview-height", 600),
    // Texte, Anmeldung, Netz, Griffe
    ("max-text", 4 << 10),
    ("max-commands", 100),
    ("max-command-string", 256),
    ("max-places", 8),
    ("max-workspaces", 8),
    ("max-toolbar-groups", 16),
    ("max-group-buttons", 32),
    ("max-net", 4),
    ("max-file-handles", 1024),
    ("max-bars", 16),
    ("max-folder-entries", 10_000),
    // Dialoge, Adressen, Dienste
    ("max-fields", 200),
    ("max-dialog-string", 1 << 10),
    ("max-table-rows", 10_000),
    ("max-table-columns", 32),
    ("max-options", 200),
    ("max-file-filters", 16),
    ("max-dialog-bytes", 16 << 20),
    ("max-url-len", 8 << 10),
    ("max-profile-key-bytes", 1_000_000),
    ("max-bytes", 64 << 20),
    ("max-tree-nodes", 10_000),
    ("max-tree-depth", 32),
    ("max-tree-string", 256),
    ("max-tree-commands", 32),
    ("max-tree-bytes", 16 << 20),
    ("max-path", 1 << 10),
    // Einstellungen, Dateien
    ("max-settings", 200),
    ("max-setting-value", 4 << 10),
    ("max-settings-total", 64 << 10),
    ("max-append-file", 16 << 30),
    // Dokument: Körper und Abschnitte
    ("max-body-ops", 1000),
    ("max-section-bytes", 64 * 1024 * 1024),
    ("max-sections-total-bytes", 512 * 1024 * 1024),
    // Paket
    ("max-package", 64 << 20),
    ("max-wasm", 32 << 20),
    ("max-entries", 1000),
    // Manifest: eine Vorgabe, keine Grenze (Platz im eigenen Datenordner ohne `data-mb`, MiB)
    ("data-mb", 1024),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eintraege_sind_einmalig() {
        let mut c = CODES.to_vec();
        c.sort_unstable();
        c.dedup();
        assert_eq!(c.len(), CODES.len());
        let mut l: Vec<_> = LIMITS.iter().map(|(n, _)| *n).collect();
        l.sort_unstable();
        l.dedup();
        assert_eq!(l.len(), LIMITS.len());
    }
}
