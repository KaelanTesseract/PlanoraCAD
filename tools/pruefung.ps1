<#
.SYNOPSIS
  Voller Pruefungslauf fuer PlanoraCAD: fmt, Testliste, clippy, alle Tests (nextest),
  Doku-Tests, Messtests im Release-Build, cargo deny.

.DESCRIPTION
  Ohne Schalter: prueft den Arbeitsordner, in dem das Skript liegt, unter Windows.
  Mit -Linux:    prueft den aktuellen Commit (HEAD) in WSL Ubuntu (Benutzer ci) in einem
                 frischen Klon; das erledigt tools/pruefung.sh, danach wird dort aufgeraeumt.

  Speicher: Der Lauf bleibt klein (8 Build-Jobs, 16 Test-Threads, WSL hoechstens 16 GB), weil
  nebenbei am Rechner gearbeitet wird. Als Notbremse haelt tools/speicherwaechter.ps1 den Lauf
  an, solange Windows ueber -Speichergrenze (90 %) Arbeitsspeicher belegt; ab 85 % geht es
  weiter. Die Zusammenfassung nennt Spitze und Pausen.

  Nur ein Lauf je System gleichzeitig: weitere Laeufe warten, bis der vorige fertig ist.
  Die letzte Zeile lautet "ERGEBNIS: GRUEN" oder "ERGEBNIS: ROT"; das vollstaendige Protokoll
  liegt in %USERPROFILE%\pruefung-logs (Windows) bzw. ~/pruefung-logs (WSL).

.EXAMPLE
  powershell -File tools\pruefung.ps1
  powershell -File tools\pruefung.ps1 -Linux
  powershell -File tools\pruefung.ps1 -Aufraeumen     # danach target dieses Ordners loeschen
#>
param(
    [switch]$Linux,
    [string]$Stand = "",
    [int]$Jobs = 8,
    [int]$Speichergrenze = 90,
    [switch]$Aufraeumen
)

$ErrorActionPreference = "Stop"
$Repo = Split-Path -Parent $PSScriptRoot
Set-Location $Repo

$logDir = Join-Path $env:USERPROFILE "pruefung-logs"
New-Item -ItemType Directory -Force $logDir | Out-Null
$ordner = Split-Path -Leaf $Repo

# Speicherwaechter (eigener Prozess): haelt den Lauf an, solange Windows ueber der Grenze liegt.
function Start-Waechter([string]$Protokoll) {
    $argumente = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSScriptRoot\speicherwaechter.ps1`"",
        "-Wachen", $PID, "-Protokoll", "`"$Protokoll`"", "-Grenze", $Speichergrenze, "-Frei", ($Speichergrenze - 5))
    if ($Linux) { $argumente += "-Linux" }
    Start-Process powershell.exe -ArgumentList $argumente -WindowStyle Hidden -PassThru
}
function Stop-Waechter($Prozess, [string]$Protokoll) {
    New-Item -ItemType File -Force "$Protokoll.stopp" | Out-Null
    $Prozess | Wait-Process -Timeout 30 -ErrorAction SilentlyContinue
    Remove-Item "$Protokoll.stopp" -ErrorAction SilentlyContinue
    $zeile = Select-String -Path "$Protokoll.speicher" -Pattern "ENDE " -ErrorAction SilentlyContinue | Select-Object -Last 1
    if ($zeile) { "Speicher: " + ($zeile.Line -replace '^.*ENDE ', '') } else { "Speicher: Waechter ohne Bericht" }
}

if ($Linux) {
    if ($Stand -eq "") {
        $Stand = (git rev-parse HEAD).Trim()
        if ((git status --porcelain --untracked-files=no) -ne $null) {
            Write-Warning "Nicht eingecheckte Aenderungen werden in WSL NICHT mitgeprueft (nur der Commit $Stand)."
        }
    }
    # WSL klont aus dem Hauptarchiv; alle Arbeitsordner teilen sich dessen Commits.
    $common = (git rev-parse --path-format=absolute --git-common-dir).Trim()
    $haupt = Split-Path -Parent $common
    $toWsl = { param($p) $p = $p -replace '\\', '/'; "/mnt/" + $p.Substring(0, 1).ToLower() + $p.Substring(2) }
    $skript = & $toWsl (Join-Path $Repo "tools/pruefung.sh")
    $quelle = & $toWsl $haupt
    $wLog = Join-Path $logDir ("{0}-wsl-{1}" -f (Get-Date -Format "yyyyMMdd-HHmmss"), $ordner)
    $waechter = Start-Waechter $wLog
    try {
        wsl.exe -d Ubuntu -u ci --exec bash $skript $Stand --jobs $Jobs --quelle $quelle
        $rc = $LASTEXITCODE
    } finally {
        Write-Host (Stop-Waechter $waechter $wLog)
        Write-Host "Speicher-Protokoll: $wLog.speicher"
    }
    exit $rc
}

$env:CARGO_INCREMENTAL = "0"
$env:CARGO_PROFILE_DEV_DEBUG = "0"
$env:CARGO_PROFILE_TEST_DEBUG = "0"
$env:CARGO_PROFILE_RELEASE_DEBUG = "0"
$env:CARGO_BUILD_JOBS = "$Jobs"
$env:CARGO_TERM_COLOR = "never"

$log = Join-Path $logDir ("{0}-{1}.log" -f (Get-Date -Format "yyyyMMdd-HHmmss"), $ordner)

# Sperre: nur ein Windows-Lauf gleichzeitig (Platte und Kerne).
$sperrDatei = Join-Path $env:TEMP "planora-pruefung.lock"
$sperre = $null
$gewartet = $false
while ($sperre -eq $null) {
    try {
        $sperre = [System.IO.File]::Open($sperrDatei, "OpenOrCreate", "ReadWrite", "None")
    } catch {
        if (-not $gewartet) { Write-Host "Ein anderer Pruefungslauf laeuft, warte ..."; $gewartet = $true }
        Start-Sleep -Seconds 20
    }
}

$rot = $false
$zusammenfassung = @()
function Invoke-Schritt([string]$Titel, [string[]]$Befehle) {
    $beginn = Get-Date
    $rc = 0
    foreach ($Befehl in $Befehle) {
        Add-Content -Path $log -Value "=== ${Titel}: $Befehl" -Encoding utf8
        cmd /c "$Befehl >> `"$log`" 2>&1"
        if ($LASTEXITCODE -ne 0) { $rc = $LASTEXITCODE }
    }
    $dauer = (Get-Date) - $beginn
    $text = "{0,-28} {1,-7} {2,3} min {3:00} s" -f $Titel, $(if ($rc -eq 0) { "OK" } else { "FEHLER" }), [int][math]::Floor($dauer.TotalMinutes), $dauer.Seconds
    Add-Content -Path $log -Value "--- EXIT $rc" -Encoding utf8
    if ($rc -ne 0) { $script:rot = $true }
    $script:zusammenfassung += $text
    Write-Host $text
}

$gesamt = Get-Date
$waechter = Start-Waechter $log
$speicher = "Speicher: Waechter ohne Bericht"
try {
    Set-Content -Path $log -Value ("Stand: " + (git log --oneline -1)) -Encoding utf8
    # `cargo fmt --all` bricht unter Windows mit "os error 206" ab, darum je Crate.
    $fmt = Get-ChildItem (Join-Path $Repo "crates") -Directory |
        Where-Object { Test-Path (Join-Path $_.FullName "Cargo.toml") } |
        ForEach-Object { "cargo fmt -p $($_.Name) -- --check" }
    Invoke-Schritt "fmt" $fmt
    Invoke-Schritt "Testliste (all.rs)" "python tools\bundle-tests.py --check"
    Invoke-Schritt "clippy" @(
        "cargo clippy --workspace --all-targets -- -D warnings",
        # Der Schalter fuer ferngesteuerte Handtests ist sonst nirgends mitgebaut.
        "cargo clippy -p planora-app --lib --bins --features fernsteuerung-test -- -D warnings")
    Invoke-Schritt "Tests (nextest)" "cargo nextest run --workspace --no-fail-fast --test-threads 16"
    Invoke-Schritt "Doku-Tests" "cargo test --workspace --doc"
    # Messtests im Release-Build. Viele haben knappe Zeitgrenzen (einige ms) und laufen darum
    # einzeln nacheinander; nur die schweren Kernel-Reihen (ohne knappe Grenzen) laufen parallel.
    $messPakete = @("planora-sketch", "planora-feature", "planora-app", "planora-kernel", "planora-render", "planora-project")
    $messBasis = "cargo nextest run --cargo-profile release --run-ignored only --no-fail-fast " + (($messPakete | ForEach-Object { "-p $_" }) -join " ")
    Invoke-Schritt "Messtests (release, ignored)" @(
        "$messBasis -E `"package(planora-kernel)`"",
        "$messBasis -E `"not package(planora-kernel)`" --test-threads 1",
        # Aus planora-mesh nur die Zeitmessung "Nach Begrenzung"; die uebrigen ignorierten Reihen
        # dort sind lange Genauigkeitslaeufe ohne Zeitgrenze.
        "cargo nextest run --cargo-profile release --run-ignored only --no-fail-fast -p planora-mesh -E `"test(/^inside_timing::/)`" --test-threads 1",
        # Aus planora-drawing nur die Zeitmessung der Gewinde; die uebrigen ignorierten Tests dort
        # schreiben Musterblaetter.
        "cargo nextest run --cargo-profile release --run-ignored only --no-fail-fast -p planora-drawing -E `"test(/^modeled_thread::/)`" --test-threads 1")
    Invoke-Schritt "cargo deny" "cargo deny check"
    # SDK (sdk/) und Beispiel-Plug-ins (plugins/) sind eigene Arbeitsbereiche mit eigenem
    # Cargo.lock. --locked: ein veralteter Lockfile faellt auf, statt still neu geschrieben zu
    # werden (der Quell-Hash der Plug-in-Pakete zaehlt ihn mit).
    Invoke-Schritt "Lockfiles sdk/ plugins/" @(
        "cd sdk && cargo tree --locked --workspace --depth 0",
        "cd plugins && cargo tree --locked --workspace --depth 0")
    Invoke-Schritt "SDK" @(
        "cd sdk && cargo fmt --all --check",
        "cd sdk && cargo clippy --locked --workspace --all-targets -- -D warnings",
        "cd sdk && cargo test --locked --workspace --no-fail-fast",
        "cd sdk && cargo deny check")
} finally {
    $speicher = Stop-Waechter $waechter $log
    $sperre.Close()
}

if ($Aufraeumen) {
    Remove-Item -Recurse -Force (Join-Path $Repo "target") -ErrorAction SilentlyContinue
}

$dauer = (Get-Date) - $gesamt
$tests = Select-String -Path $log -Pattern "^\s*Summary \[" | ForEach-Object { "Tests: " + $_.Line.Trim() }
$ende = @("", "=== ZUSAMMENFASSUNG ($ordner)") + $zusammenfassung + $tests + $speicher +
    ("Gesamt: {0} min {1} s" -f [int][math]::Floor($dauer.TotalMinutes), $dauer.Seconds) +
    $(if ($rot) { "ERGEBNIS: ROT" } else { "ERGEBNIS: GRUEN" })
Add-Content -Path $log -Value $ende -Encoding utf8
$ende | ForEach-Object { Write-Host $_ }
Write-Host "Log: $log"
if ($rot) { exit 1 } else { exit 0 }
