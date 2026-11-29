//! Plug-ins Etappe 7, Task 2: Kennungen und Grenzen des Programms an einer Stelle. Grundlage des
//! Gleichheitstests gegen die Tabelle im SDK (Task 6).

use planora_app::plugin_contract::{CODES, LIMITS};
use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates-Ordner")
        .to_path_buf()
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Alle `.rs`-Dateien eines Ordners (nicht rekursiv), die `keep` annimmt, sortiert.
fn files(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.expect("Eintrag").path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "rs")
                && p.file_name().and_then(|n| n.to_str()).is_some_and(&keep)
        })
        .collect();
    v.sort();
    v
}

/// Der Teil einer Quelldatei vor dem ersten `#[cfg(test)]` (die Testmodule stehen am Ende).
fn production(src: &str) -> &str {
    src.find("#[cfg(test)]").map_or(src, |i| &src[..i])
}

fn kebab(name: &str) -> String {
    name.to_lowercase().replace('_', "-")
}

#[test]
fn jede_max_konstante_steht_in_limits() {
    let mut found = Vec::new();
    for f in files(&crates().join("planora-plugin-host/src"), |_| true) {
        for line in production(&read(&f)).lines() {
            if let Some(rest) = line.trim_start().strip_prefix("pub const MAX_") {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_uppercase() || *c == '_')
                    .collect();
                found.push((f.clone(), kebab(&format!("MAX_{name}"))));
            }
        }
    }
    assert!(
        found.len() > 20,
        "zu wenige Grenzen gefunden: {}",
        found.len()
    );
    for (f, name) in &found {
        assert!(
            LIMITS.iter().any(|(n, _)| n == name),
            "{name} ({}) fehlt in LIMITS",
            f.display()
        );
    }
    // Das Dokument und das Paket (Festlegung des Plans).
    for name in [
        "max-body-ops",
        "max-section-bytes",
        "max-sections-total-bytes",
        "max-package",
        "max-wasm",
        "max-entries",
    ] {
        assert!(LIMITS.iter().any(|(n, _)| *n == name), "{name} fehlt");
    }
}

#[test]
fn limits_sind_eindeutig_und_kebab() {
    let mut names: Vec<&str> = LIMITS.iter().map(|(n, _)| *n).collect();
    names.sort_unstable();
    let n = names.len();
    names.dedup();
    assert_eq!(names.len(), n, "doppelter Name in LIMITS");
    for (name, value) in LIMITS {
        assert!(name.starts_with("max-"), "{name}");
        assert!(
            name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{name}"
        );
        assert!(*value > 0, "{name} ist 0");
    }
}

#[test]
fn spiegel_im_dokument_gleich_dem_host() {
    use planora_feature as f;
    use planora_plugin_host as h;
    assert_eq!(f::MAX_PARAMS_BYTES, h::MAX_BODY_PARAMS);
    assert_eq!(f::MAX_STEP_BODY_BYTES, h::MAX_STEP_BODY_BYTES);
    assert_eq!(f::MAX_PROFILE_POINTS, h::MAX_RECIPE_POINTS);
    assert_eq!(f::MAX_NAME_CHARS, h::MAX_BODY_NAME_CHARS);
    assert_eq!(f::MAX_FOLDER_CHARS, h::MAX_BODY_FOLDER_CHARS);
    assert_eq!(f::MAX_NOTE_CHARS, h::MAX_BODY_NOTE_CHARS);
    // Zwei Seiten melden dieselben Kennungen: gleich geschrieben.
    assert_eq!(
        f::plugin_codes::PARAMS_TOO_LARGE,
        h::codes::PARAMS_TOO_LARGE
    );
    assert_eq!(f::plugin_codes::INVALID_RECIPE, h::codes::INVALID_RECIPE);
}

#[test]
fn codes_sind_eindeutig_und_vollstaendig() {
    let mut v = CODES.to_vec();
    v.sort_unstable();
    let n = v.len();
    v.dedup();
    assert_eq!(v.len(), n, "doppelte Kennung in CODES");
    for c in planora_plugin_host::codes::HOST_CODES
        .iter()
        .chain(planora_feature::plugin_codes::BODY_CODES)
    {
        assert!(CODES.contains(c), "{c} fehlt in CODES");
    }
    for c in CODES {
        assert!(
            c.chars().all(|ch| ch.is_ascii_lowercase() || ch == '-'),
            "{c}"
        );
    }
}

#[test]
fn keine_kennung_als_freier_text() {
    let crates = crates();
    let mut sources: Vec<PathBuf> = Vec::new();
    sources.extend(files(&crates.join("planora-plugin-host/src"), |n| {
        n != "codes.rs"
    }));
    sources.extend(files(&crates.join("planora-feature/src"), |n| {
        n.starts_with("plugin_") && n != "plugin_codes.rs"
    }));
    sources.extend(files(&crates.join("planora-app/src"), |n| {
        n.starts_with("plugin_")
    }));
    assert!(sources.len() > 20, "zu wenige Quellen: {}", sources.len());
    let mut bad = Vec::new();
    for f in &sources {
        let src = read(f);
        for (i, line) in production(&src).lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for c in CODES {
                if line.contains(&format!("\"{c}\"")) || line.contains(&format!("\"{c}: ")) {
                    bad.push(format!("{}:{}: {c}", f.display(), i + 1));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "Kennung als freier Text (Konstante aus `codes` benutzen):\n{}",
        bad.join("\n")
    );
}

#[test]
fn jede_kennung_steht_in_der_doku() {
    let doc = read(&crates().join("../docs/plugins/entwickler.md"));
    let start = doc
        .find("## Fehlerkennungen")
        .expect("Abschnitt Fehlerkennungen");
    let rest = &doc[start + 3..];
    let section = &rest[..rest.find("\n## ").unwrap_or(rest.len())];
    for c in CODES {
        assert!(
            section.contains(&format!("`{c}")),
            "{c} fehlt im Abschnitt Fehlerkennungen"
        );
    }
}
