# Baut die Beispiel-Plug-ins (plugins/) und packt sie als .pcplugin nach
# crates/planora-plugin-host/tests/data/, dazu je Plug-in den Quell-Hash (<name>.quelle-sha256)
# und den Hash der Paketbytes (<name>.paket-sha256). Jedes Plug-in packt `cargo planora pack`
# (sdk/cargo-planora); der Quell-Hash zählt auch die SDK-Quellen (sdk/planora-plugin*), die
# Arbeitsbereiche (Cargo.toml, Cargo.lock von sdk/ und plugins/) und diese beiden Skripte mit,
# damit eine Änderung daran ein neues Packen verlangt.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

rustup target add wasm32-wasip2
if ($LASTEXITCODE -ne 0) { throw 'rustup target add wasm32-wasip2 ist fehlgeschlagen' }

$daten = 'crates/planora-plugin-host/tests/data'
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("planora-pack-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    foreach ($name in 'beispiel-hallo', 'beispiel-flaeche', 'beispiel-zahnrad', 'test-faelle') {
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
