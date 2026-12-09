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
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

rustup target add wasm32-wasip2
if ($LASTEXITCODE -ne 0) { throw 'rustup target add wasm32-wasip2 ist fehlgeschlagen' }

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$flags = @("--remap-path-prefix=$root=/planora", "--remap-path-prefix=$cargoHome=/cargo") -join [char]0x1f

cargo build --release --quiet --manifest-path sdk/Cargo.toml -p cargo-planora
if ($LASTEXITCODE -ne 0) { throw 'Bau von cargo-planora ist fehlgeschlagen' }
$sdkZiel = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'sdk/target' }
$planora = Join-Path $sdkZiel 'release/cargo-planora.exe'

$daten = 'crates/planora-plugin-host/tests/data'
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("planora-pack-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    foreach ($name in 'beispiel-hallo', 'beispiel-flaeche', 'beispiel-zahnrad', 'beispiel-block', 'test-faelle') {
        $out = Join-Path $temp $name
        $env:CARGO_ENCODED_RUSTFLAGS = $flags
        try {
            & $planora planora pack --manifest-path "plugins/$name/Cargo.toml" --out $out
        } finally {
            Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
        }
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
