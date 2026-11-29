#!/usr/bin/env bash
# Baut die Beispiel-Plug-ins (plugins/) und packt sie als .pcplugin nach
# crates/planora-plugin-host/tests/data/, dazu je Plug-in den Quell-Hash (<name>.quelle-sha256).
# Die SDK-Beispiele packt `cargo planora pack` (sdk/cargo-planora); der Hash zählt auch die
# SDK-Quellen (sdk/planora-plugin*) mit, damit eine SDK-Änderung ein neues Packen verlangt.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

rustup target add wasm32-wasip2

daten=crates/planora-plugin-host/tests/data
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT

for name in beispiel-hallo beispiel-flaeche beispiel-zahnrad; do
    cargo run --release --quiet --manifest-path sdk/Cargo.toml -p cargo-planora -- \
        planora pack --manifest-path "plugins/$name/Cargo.toml" --out "$temp/$name"
    pakete=("$temp/$name"/*.pcplugin)
    if [ "${#pakete[@]}" -ne 1 ]; then
        echo "Von $name wurde nicht genau ein Paket gepackt" >&2
        exit 1
    fi
    cp -f "${pakete[0]}" "$daten/$name.pcplugin"
    cargo run --quiet -p planora-plugin-host --example source_hash -- "plugins/$name" "$daten"
done

# test-faelle hat noch die alten Bindungen (bis Task 10b) und wird wie bisher gebaut und gepackt.
(cd plugins && cargo build --release --target wasm32-wasip2 -p test-faelle)
cargo run --quiet -p planora-plugin-host --example pack -- \
    plugins/test-faelle plugins/target/wasm32-wasip2/release/test_faelle.wasm "$daten"
