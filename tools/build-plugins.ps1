# Baut die Beispiel-Plug-ins (plugins/) und packt sie als .pcplugin nach
# crates/planora-plugin-host/tests/data/, dazu je Plug-in den Quell-Hash (<name>.quelle-sha256).
# Die SDK-Beispiele packt `cargo planora pack` (sdk/cargo-planora); der Hash zählt auch die
# SDK-Quellen (sdk/planora-plugin*) mit, damit eine SDK-Änderung ein neues Packen verlangt.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

rustup target add wasm32-wasip2
if ($LASTEXITCODE -ne 0) { throw 'rustup target add wasm32-wasip2 ist fehlgeschlagen' }

$daten = 'crates/planora-plugin-host/tests/data'
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("planora-pack-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    foreach ($name in 'beispiel-hallo', 'beispiel-flaeche', 'beispiel-zahnrad') {
        $out = Join-Path $temp $name
        cargo run --release --quiet --manifest-path sdk/Cargo.toml -p cargo-planora -- planora pack --manifest-path "plugins/$name/Cargo.toml" --out $out
        if ($LASTEXITCODE -ne 0) { throw "Packen von $name ist fehlgeschlagen" }
        $paket = Get-ChildItem -Path $out -Filter '*.pcplugin'
        if (@($paket).Count -ne 1) { throw "Von $name wurde nicht genau ein Paket gepackt" }
        Copy-Item -Force $paket.FullName "$daten/$name.pcplugin"
        cargo run --quiet -p planora-plugin-host --example source_hash -- "plugins/$name" $daten
        if ($LASTEXITCODE -ne 0) { throw "Quell-Hash von $name ist fehlgeschlagen" }
    }
} finally {
    Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
}

# test-faelle hat noch die alten Bindungen (bis Task 10b) und wird wie bisher gebaut und gepackt.
Push-Location plugins
try {
    cargo build --release --target wasm32-wasip2 -p test-faelle
    if ($LASTEXITCODE -ne 0) { throw 'Bauen von test-faelle ist fehlgeschlagen' }
} finally {
    Pop-Location
}
cargo run --quiet -p planora-plugin-host --example pack -- plugins/test-faelle plugins/target/wasm32-wasip2/release/test_faelle.wasm $daten
if ($LASTEXITCODE -ne 0) { throw 'Packen von test-faelle ist fehlgeschlagen' }
