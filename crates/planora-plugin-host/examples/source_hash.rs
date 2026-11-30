//! Schreibt den Quell-Hash eines Beispiel-Plug-ins nach `<ziel-ordner>/<name>.quelle-sha256` und
//! den Hash der Paketbytes nach `<ziel-ordner>/<name>.paket-sha256` (`<name>` ist der Name des
//! Plug-in-Ordners; gerechnet wird über genau den übergebenen Ordner). Das Paket selbst baut
//! `cargo planora pack`; das Skript kopiert es vorher als `<ziel-ordner>/<name>.pcplugin`. Wird von
//! `tools/build-plugins.ps1`/`.sh` aufgerufen:
//!
//! `cargo run -p planora-plugin-host --example source_hash -- <plugin-ordner> <ziel-ordner>`

#[path = "../tests/support/source_hash.rs"]
mod source_hash;

use std::path::Path;

fn run(dir: &Path, out_dir: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Ordnername fehlt")?
        .to_string();
    // Die Wurzel des Repos: dieses Beispiel liegt in `crates/planora-plugin-host/`.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let hash = source_hash::source_hash(&repo, dir).map_err(io)?;
    let paket = std::fs::read(out_dir.join(format!("{name}.pcplugin")))
        .map_err(|e| format!("{name}.pcplugin: {e}"))?;
    let paket_hash = source_hash::bytes_hash(&paket);
    std::fs::create_dir_all(out_dir).map_err(io)?;
    std::fs::write(
        out_dir.join(format!("{name}.quelle-sha256")),
        format!("{hash}\n"),
    )
    .map_err(io)?;
    std::fs::write(
        out_dir.join(format!("{name}.paket-sha256")),
        format!("{paket_hash}\n"),
    )
    .map_err(io)?;
    println!("{name}.quelle-sha256: {hash}");
    println!("{name}.paket-sha256: {paket_hash}");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out] = args.as_slice() else {
        eprintln!("Aufruf: source_hash <plugin-ordner> <ziel-ordner>");
        std::process::exit(2);
    };
    if let Err(e) = run(Path::new(dir), Path::new(out)) {
        eprintln!("Fehler: {e}");
        std::process::exit(1);
    }
}
