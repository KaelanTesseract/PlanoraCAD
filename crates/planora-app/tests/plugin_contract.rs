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

/// Alle `.rs`-Dateien eines Ordners und seiner Unterordner, deren Dateiname `keep` annimmt,
/// sortiert.
fn files(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    fn walk(dir: &Path, keep: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            let p = e.expect("Eintrag").path();
            if p.is_dir() {
                walk(&p, keep, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && p.file_name().and_then(|n| n.to_str()).is_some_and(keep)
            {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(dir, &keep, &mut v);
    v.sort();
    v
}

/// Länge des Literals am Anfang von `s` (Zeichenkette, rohe Zeichenkette, Zeichen) oder des
/// Kommentars (Zeile oder Block, Blöcke wie in Rust verschachtelt); `None`, wenn dort keins beginnt.
fn literal_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if s.starts_with("//") {
        return Some(s.find('\n').unwrap_or(s.len()));
    }
    if s.starts_with("/*") {
        let (mut tiefe, mut i) = (0usize, 0);
        while i + 1 < b.len() {
            match &b[i..i + 2] {
                b"/*" => {
                    tiefe += 1;
                    i += 2;
                }
                b"*/" => {
                    tiefe -= 1;
                    i += 2;
                    if tiefe == 0 {
                        return Some(i);
                    }
                }
                _ => i += 1,
            }
        }
        return Some(b.len());
    }
    if b.first() == Some(&b'"') {
        let mut i = 1;
        while i < b.len() {
            match b[i] {
                b'\\' => i += 2,
                b'"' => return Some(i + 1),
                _ => i += 1,
            }
        }
        return Some(b.len());
    }
    if b.first() == Some(&b'r') {
        let hashes = b[1..].iter().take_while(|c| **c == b'#').count();
        if b.get(1 + hashes) == Some(&b'"') {
            let end = format!("\"{}", "#".repeat(hashes));
            let start = 2 + hashes;
            return Some(
                s[start..]
                    .find(&end)
                    .map_or(s.len(), |i| start + i + end.len()),
            );
        }
    }
    if b.first() == Some(&b'\'') {
        // Ein Zeichen ('x', '\n', '\''), keine Lebensdauer ('a).
        let rest = &s[1..];
        let c = rest.chars().next()?;
        let n = if c == '\\' {
            rest[1..].find('\'').map(|i| i + 2)?
        } else {
            c.len_utf8()
        };
        if rest[n..].starts_with('\'') {
            return Some(n + 2);
        }
    }
    None
}

/// Das Ende des Elements, das bei `start` beginnt: hinter der schließenden Klammer seines
/// Blocks oder hinter dem `;`, wenn es keinen Block hat.
fn item_end(src: &str, start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < src.len() {
        let rest = &src[i..];
        if let Some(n) = literal_len(rest) {
            i += n;
            continue;
        }
        let c = rest.chars().next().expect("Zeichen");
        match c {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            ';' if depth == 0 => return i + 1,
            _ => {}
        }
        i += c.len_utf8();
    }
    src.len()
}

/// Eine Quelldatei ohne alle Elemente unter `#[cfg(test)]` (Testmodule, Testfunktionen, Importe
/// nur für Tests), gleich wo sie stehen. Die Zeilen bleiben gleich gezählt (die Meldungen nennen
/// Zeilennummern).
fn production(src: &str) -> String {
    const MARK: &str = "#[cfg(test)]";
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find(MARK) {
        out.push_str(&rest[..i]);
        let end = item_end(rest, i + MARK.len());
        out.extend(rest[i..end].chars().filter(|c| *c == '\n'));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[test]
fn production_nimmt_jeden_testblock_heraus() {
    let src = "a\n#[cfg(test)]\nmod t { fn f() { let s = \"}\"; let c = '}'; } }\nb\n\
               #[cfg(test)]\nuse x::y;\nc\n#[cfg(test)]\nfn g<'a>(x: &'a str) { r#\"{\"#; }\nd\n";
    let p = production(src);
    assert_eq!(
        p.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>(),
        ["a", "b", "c", "d"]
    );
    assert_eq!(p.lines().count(), src.lines().count());
}

/// Klammern in Blockkommentaren (auch verschachtelten) zählen nicht.
#[test]
fn production_ueberspringt_blockkommentare() {
    let src = "a
#[cfg(test)]
mod t { /* } /* { */ } */ fn f() {} }
b
";
    let p = production(src);
    assert_eq!(
        p.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>(),
        ["a", "b"]
    );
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
        // Grenzen heißen `max-…`; dazu die Vorgabe `data-mb` des Manifests und die Kennzahlen
        // der Verbund-Anleitung (Vertrag 1.1, Namen aus dem Plan).
        let verbund = [
            "compound-steps",
            "compound-copies",
            "compound-edge-picks",
            "compound-key-chars",
            "taper-deg",
        ];
        assert!(
            name.starts_with("max-") || *name == "data-mb" || verbund.contains(name),
            "{name}"
        );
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
    // Das Dokument meldet die Summengrenze der Plug-in-Netze mit der Kennung des Schritt-Budgets.
    assert_eq!(f::plugin_codes::STEP_TOO_LARGE, h::codes::STEP_TOO_LARGE);
    // Ein abgebrochener Bau meldet die Kennung, die der Host bei Modellabfragen meldet.
    assert_eq!(f::plugin_codes::CANCELLED, h::codes::CANCELLED);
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
