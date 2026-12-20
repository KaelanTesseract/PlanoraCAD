//! Gemeinsame Hilfe der Formattests: die alten Beispieldateien (statt je Testdatei eine Kopie).

use std::path::Path;

/// Alle Dateien unter den vorhandenen Format-Testdaten; `exact` ist `true` für die Ordner, deren
/// Dateien schon bisher Byte für Byte zurückgeschrieben werden.
pub fn old_files() -> Vec<(String, String, bool)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).unwrap() {
        let dir = entry.unwrap().path();
        let n = dir.file_name().unwrap().to_string_lossy().to_string();
        if !dir.is_dir() || !(n == "data" || n == "step_fixtures" || n.starts_with("fixtures")) {
            continue;
        }
        let exact =
            ["data", "step_fixtures", "fixtures", "fixtures_format18"].contains(&n.as_str());
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for p in files {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"),
                exact,
            ));
        }
    }
    assert!(out.len() >= 14, "{}", out.len());
    out
}
