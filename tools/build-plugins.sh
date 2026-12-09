#!/usr/bin/env bash
# Baut die Beispiel-Plug-ins (plugins/) und packt sie als .pcplugin nach
# crates/planora-plugin-host/tests/data/, dazu je Plug-in den Quell-Hash (<name>.quelle-sha256)
# und den Hash der Paketbytes (<name>.paket-sha256). Jedes Plug-in packt `cargo planora pack`
# (sdk/cargo-planora); der Quell-Hash zählt auch die SDK-Quellen (sdk/planora-plugin*), die
# Arbeitsbereiche (Cargo.toml, Cargo.lock von sdk/ und plugins/) und diese beiden Skripte mit,
# damit eine Änderung daran ein neues Packen verlangt.
#
# Die Pakete hängen nicht vom Ort des Checkouts ab: Pfade im plugin.wasm (Panik-Texte, DWARF von
# test-faelle) schreibt `--remap-path-prefix` auf feste Platzhalter um, das Repo auf /planora und
# CARGO_HOME auf /cargo (`cargo planora` selbst ergänzt CARGO_HOME und den Arbeitsbereich plugins/).
# Die Flags gelten nur für den Bau der Plug-ins, nicht für cargo-planora und source_hash.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

rustup target add wasm32-wasip2

cargo_home="${CARGO_HOME:-$HOME/.cargo}"
# Unter Git-Bash (Windows) sieht rustc `D:\…` statt `/d/…`: dann die Windows-Form.
repo="$root"
if command -v cygpath >/dev/null 2>&1; then
    repo="$(cygpath -w "$root")"
    cargo_home="$(cygpath -w "$cargo_home")"
fi
flags="--remap-path-prefix=$repo=/planora"$'\x1f'"--remap-path-prefix=$cargo_home=/cargo"

cargo build --release --quiet --manifest-path sdk/Cargo.toml -p cargo-planora
planora="${CARGO_TARGET_DIR:-sdk/target}/release/cargo-planora"

daten=crates/planora-plugin-host/tests/data
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT

# Ohne Treffer bleibt die Liste leer (statt des Musters selbst).
shopt -s nullglob

for name in beispiel-hallo beispiel-flaeche beispiel-zahnrad beispiel-block test-faelle; do
    CARGO_ENCODED_RUSTFLAGS="$flags" "$planora" \
        planora pack --manifest-path "plugins/$name/Cargo.toml" --out "$temp/$name"
    pakete=("$temp/$name"/*.pcplugin)
    if [ "${#pakete[@]}" -ne 1 ]; then
        echo "Von $name wurde nicht genau ein Paket gepackt" >&2
        exit 1
    fi
    cp -f "${pakete[0]}" "$daten/$name.pcplugin"
    cargo run --quiet -p planora-plugin-host --example source_hash -- "plugins/$name" "$daten"
done
