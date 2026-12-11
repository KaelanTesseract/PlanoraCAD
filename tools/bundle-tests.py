#!/usr/bin/env python3
"""Bündelt die Testdateien eines Crates zu EINEM Testprogramm (`tests/all.rs`).

Cargo baut sonst aus jeder Datei in `tests/` ein eigenes Programm, das jedes Mal alle
Abhängigkeiten neu linkt. Die Dateien bleiben, wo sie sind; `tests/all.rs` bindet sie per
`#[path]` als Module ein. Im Cargo.toml des Crates steht dafür `autotests = false` und ein
`[[test]] name = "all"`.

Aufruf:
    python tools/bundle-tests.py            # Liste in jedem gebündelten Crate neu schreiben
    python tools/bundle-tests.py --check    # nur prüfen (Rückgabe 1, wenn etwas fehlt)

Nach dem Anlegen einer neuen Testdatei genügt der erste Aufruf. Der Test
`all_test_files_are_listed` in jedem `all.rs` schlägt fehl, wenn eine Datei fehlt.

Ausnahme: Eine Datei mit eigenem `#[global_allocator]` (Zähl-Allokator) braucht ein eigenes
Programm. Sie kommt nicht in `all.rs`, sondern bekommt im Cargo.toml einen eigenen
`[[test]]`-Eintrag; das erledigt dieses Skript ebenfalls.
"""
from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BEGIN = "// --- BEGIN Testliste (tools/bundle-tests.py) ---"
END = "// --- END Testliste ---"
NL = "\n"

HEADER = '''//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p {crate} -E 'test(/^datei::/)'`
//! oder `cargo test -p {crate} --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

'''

GUARD = '''
/// Schlägt fehl, wenn eine Datei in `tests/` nicht in der Liste oben steht (sie liefe sonst
/// nie). Abhilfe: `python tools/bundle-tests.py`.
#[test]
fn all_test_files_are_listed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let listed = include_str!("all.rs");
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
        if stem == "all" {
            continue;
        }
        let own_allocator = std::fs::read_to_string(&path)
            .unwrap()
            .contains("#[global_allocator]");
        if !own_allocator && !listed.contains(&format!("mod {stem};")) {
            missing.push(stem);
        }
    }
    assert!(
        missing.is_empty(),
        "nicht in tests/all.rs eingetragen: {missing:?} - bitte `python tools/bundle-tests.py`"
    );
}
'''


def bundled_crates() -> list[pathlib.Path]:
    out = []
    for manifest in sorted((ROOT / "crates").glob("*/Cargo.toml")):
        text = manifest.read_text(encoding="utf-8")
        if re.search(r"^autotests\s*=\s*false", text, re.M) and 'name = "all"' in text:
            out.append(manifest.parent)
    return out


def standalone(f: pathlib.Path) -> bool:
    """Eigenes Programm nötig (eigener globaler Allokator)."""
    return "#[global_allocator]" in f.read_text(encoding="utf-8")


def test_files(crate: pathlib.Path) -> list[pathlib.Path]:
    return [f for f in sorted((crate / "tests").glob("*.rs")) if f.stem != "all"]


def manifest_with_standalone(crate: pathlib.Path) -> str:
    """Cargo.toml mit je einem `[[test]]` für jede Datei mit eigenem Allokator."""
    text = (crate / "Cargo.toml").read_text(encoding="utf-8")
    for f in test_files(crate):
        if standalone(f) and f'name = "{f.stem}"' not in text:
            text = (
                text.rstrip(NL)
                + NL + NL + "# Eigener globaler Allokator: eigenes Testprogramm." + NL
                + "[[test]]" + NL
                + f'name = "{f.stem}"' + NL
                + f'path = "tests/{f.name}"' + NL
            )
    return text


def listing(crate: pathlib.Path) -> str:
    lines = [BEGIN]
    for f in test_files(crate):
        if standalone(f):
            continue
        lines.append(f'#[path = "{f.name}"]')
        lines.append(f"mod {f.stem};")
    lines.append(END)
    return "\n".join(lines)


def render(crate: pathlib.Path) -> str:
    all_rs = crate / "tests" / "all.rs"
    body = listing(crate)
    if all_rs.exists():
        old = all_rs.read_text(encoding="utf-8")
        if BEGIN in old and END in old:
            start = old.index(BEGIN)
            end = old.index(END) + len(END)
            return old[:start] + body + old[end:]
    return HEADER.format(crate=crate.name) + body + "\n" + GUARD


def main() -> int:
    check = "--check" in sys.argv
    bad = False
    for crate in bundled_crates():
        all_rs = crate / "tests" / "all.rs"
        new = render(crate)
        old = all_rs.read_text(encoding="utf-8") if all_rs.exists() else ""
        manifest = crate / "Cargo.toml"
        new_manifest = manifest_with_standalone(crate)
        if new_manifest != manifest.read_text(encoding="utf-8"):
            if check:
                print(f"fehlender [[test]]-Eintrag: {manifest.relative_to(ROOT)}")
                bad = True
            else:
                manifest.write_text(new_manifest, encoding="utf-8", newline=NL)
                print(f"geschrieben: {manifest.relative_to(ROOT)}")
        if new != old:
            if check:
                print(f"veraltet: {all_rs.relative_to(ROOT)}")
                bad = True
            else:
                all_rs.write_text(new, encoding="utf-8", newline="\n")
                print(f"geschrieben: {all_rs.relative_to(ROOT)}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
