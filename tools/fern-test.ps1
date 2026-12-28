<#
.SYNOPSIS
  Startet PlanoraCAD fuer einen ferngesteuerten Handtest und beendet es wieder.

.DESCRIPTION
  Die App laeuft minimiert, mit eigenem Testordner (APPDATA, LOCALAPPDATA und USERPROFILE zeigen
  dorthin) und einer Verbindung, die nur dieser Rechner erreicht. Maus und Tastatur bleiben frei:
  echte Eingaben wirken in der App nicht, bedient wird sie mit egui-mcp (attach auf die
  ausgegebene Adresse). Das Programm muss mit dem Schalter "fernsteuerung-test" gebaut sein.

  Zum Bedienen:
  - Druecken und Loslassen der Maus getrennt senden, sonst bleiben Auswahllisten verdeckt.
  - Strg+A in Textfeldern braucht ctrl und command zugleich, Tastenkuerzel der App nur ctrl.
  - Fenster nicht abdocken: Abgedockte Fenster fehlen im Bild.
  Bilder gehoeren in den Testordner oder den Scratchpad, nie ins Repo.

.EXAMPLE
  cargo build -p planora-app --features fernsteuerung-test
  powershell -File tools\fern-test.ps1 -Start
  powershell -File tools\fern-test.ps1 -Ende -Ordner <ausgegebener Ordner>
#>
param(
    [switch]$Start,
    [switch]$Ende,
    # Programmdatei; Vorgabe: target\debug\planora-app.exe dieses Arbeitsordners.
    [string]$Exe = "",
    # Testordner; Vorgabe: ein neuer Ordner im Temp-Verzeichnis.
    [string]$Ordner = "",
    # Anschluss; 0 = ein freier.
    [int]$Port = 0,
    # Mit -Ende: Testordner stehen lassen (etwa fuer einen zweiten Start mit denselben Projekten).
    [switch]$Behalten
)
$ErrorActionPreference = "Stop"
$Repo = Split-Path -Parent $PSScriptRoot
$merkName = "fern-test.json"

function Stop-Skript([string]$Text) {
    [Console]::Error.WriteLine("ABBRUCH: $Text")
    exit 1
}

# Nur das selbst gestartete Programm: Nummer, Startzeit und Datei muessen passen (Windows vergibt
# Nummern neu).
function Get-TestApp($Merk) {
    $p = Get-Process -Id $Merk.pid -ErrorAction SilentlyContinue
    if ($p -and $p.Path -eq $Merk.exe -and $p.StartTime.ToUniversalTime().Ticks.ToString() -eq $Merk.start) { return $p }
    return $null
}

if ($Start -eq $Ende) { Stop-Skript "Genau eines angeben: -Start oder -Ende." }

if ($Ende) {
    if (-not $Ordner) { Stop-Skript "-Ende braucht -Ordner (steht in der Ausgabe von -Start)." }
    $merkDatei = Join-Path $Ordner $merkName
    if (-not (Test-Path -LiteralPath $merkDatei)) { Stop-Skript "Kein Testordner dieses Skripts: $Ordner" }
    $merk = Get-Content -LiteralPath $merkDatei -Raw -Encoding UTF8 | ConvertFrom-Json
    $app = Get-TestApp $merk
    if ($app) {
        Stop-Process -InputObject $app -Force
        if (-not $app.WaitForExit(10000)) { Stop-Skript "Die App (Prozess $($merk.pid)) beendet sich nicht." }
        "App beendet (Prozess $($merk.pid))."
    } else {
        "Die App lief nicht mehr."
    }
    if ($Behalten) {
        "Testordner bleibt: $Ordner"
    } else {
        Remove-Item -LiteralPath $Ordner -Recurse -Force -Confirm:$false
        "Testordner geloescht: $Ordner"
    }
    exit 0
}

if (-not $Exe) { $Exe = Join-Path $Repo "target\debug\planora-app.exe" }
if (-not (Test-Path -LiteralPath $Exe)) {
    Stop-Skript "Programmdatei fehlt: $Exe`nErst bauen: cargo build -p planora-app --features fernsteuerung-test"
}
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($Exe))
if ($text.IndexOf("egui_inspection", [StringComparison]::Ordinal) -lt 0) {
    Stop-Skript "Ohne Fernsteuerung gebaut: $Exe`nNeu bauen: cargo build -p planora-app --features fernsteuerung-test"
}
$text = $null

if (-not $Ordner) { $Ordner = Join-Path ([IO.Path]::GetTempPath()) ("planora-fern-" + [Guid]::NewGuid().ToString("N").Substring(0, 8)) }
$Ordner = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Ordner)
$merkDatei = Join-Path $Ordner $merkName
if (Test-Path -LiteralPath $merkDatei) {
    $alt = Get-Content -LiteralPath $merkDatei -Raw -Encoding UTF8 | ConvertFrom-Json
    if (Get-TestApp $alt) { Stop-Skript "In diesem Testordner laeuft schon eine App (Prozess $($alt.pid))." }
} elseif ((Test-Path -LiteralPath $Ordner) -and (Get-ChildItem -LiteralPath $Ordner -Force | Select-Object -First 1)) {
    # -Ende loescht den Ordner, darum nie einen fremden nehmen.
    Stop-Skript "Der Ordner ist nicht leer und stammt nicht von diesem Skript: $Ordner"
}
if ($Port -eq 0) {
    $probe = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback, 0)
    $probe.Start()
    $Port = $probe.LocalEndpoint.Port
    $probe.Stop()
}

$umgebung = @{
    APPDATA         = Join-Path $Ordner "AppData\Roaming"
    LOCALAPPDATA    = Join-Path $Ordner "AppData\Local"
    USERPROFILE     = $Ordner
    EGUI_INSPECTION = "127.0.0.1:$Port"
}
$dokumente = Join-Path $Ordner "Documents"
foreach ($d in $umgebung.APPDATA, $umgebung.LOCALAPPDATA, $dokumente) { New-Item -ItemType Directory -Force -Path $d | Out-Null }

$vorher = @{}
try {
    foreach ($k in $umgebung.Keys) {
        $vorher[$k] = [Environment]::GetEnvironmentVariable($k, "Process")
        [Environment]::SetEnvironmentVariable($k, $umgebung[$k], "Process")
    }
    $app = Start-Process -FilePath $Exe -WorkingDirectory $Ordner -WindowStyle Minimized -PassThru
} finally {
    foreach ($k in $vorher.Keys) { [Environment]::SetEnvironmentVariable($k, $vorher[$k], "Process") }
}
@{ pid = $app.Id; start = $app.StartTime.ToUniversalTime().Ticks.ToString(); exe = $Exe; port = $Port } |
    ConvertTo-Json | Set-Content -LiteralPath $merkDatei -Encoding UTF8

# Warten, bis die Verbindung steht (der erste Start eines Debug-Builds dauert).
$frist = (Get-Date).AddSeconds(60)
$bereit = $false
while (-not $bereit -and (Get-Date) -lt $frist) {
    if ($app.HasExited) { Stop-Skript "Die App hat sich beendet (Code $($app.ExitCode)). Testordner: $Ordner" }
    $verbindung = New-Object Net.Sockets.TcpClient
    try { $verbindung.Connect("127.0.0.1", $Port); $bereit = $true } catch { Start-Sleep -Milliseconds 300 } finally { $verbindung.Close() }
}
if (-not $bereit) { Stop-Skript "Keine Verbindung nach 60 s (Prozess $($app.Id)). Aufraeumen: -Ende -Ordner `"$Ordner`"" }

# Die App beachtet -WindowStyle Minimized nicht, darum hier minimieren (7 = SW_SHOWMINNOACTIVE:
# ohne das Fenster zu wechseln, in dem gerade gearbeitet wird). Bilder gehen auch minimiert.
# Nicht MainWindowHandle: winit legt auch ein unsichtbares Hilfsfenster ohne Titel an, das Windows
# als sichtbar fuehrt. Das echte Fenster erscheint erst nach dem ersten Bild und hat einen Titel.
Add-Type -Namespace FernTest -Name Fenster -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int befehl);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextLength(IntPtr h);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr eltern, IntPtr nach, string klasse, string titel);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint prozess);
public static IntPtr Suche(int prozess) {
    IntPtr h = IntPtr.Zero;
    while ((h = FindWindowEx(IntPtr.Zero, h, null, null)) != IntPtr.Zero) {
        uint p;
        GetWindowThreadProcessId(h, out p);
        if (p == (uint)prozess && IsWindowVisible(h) && GetWindowTextLength(h) > 0) return h;
    }
    return IntPtr.Zero;
}
'@
$frist = (Get-Date).AddSeconds(20)
$ruhig = 0   # so viele Pruefungen hintereinander war das Fenster schon minimiert
while ($ruhig -lt 5 -and (Get-Date) -lt $frist) {
    if ($app.HasExited) { Stop-Skript "Die App hat sich beendet (Code $($app.ExitCode)). Testordner: $Ordner" }
    $fenster = [FernTest.Fenster]::Suche($app.Id)
    if ($fenster -ne [IntPtr]::Zero -and [FernTest.Fenster]::IsIconic($fenster)) {
        $ruhig++
    } else {
        $ruhig = 0
        if ($fenster -ne [IntPtr]::Zero) { [void][FernTest.Fenster]::ShowWindowAsync($fenster, 7) }
    }
    Start-Sleep -Milliseconds 300
}
if ($ruhig -lt 5) { "Hinweis: Das Fenster liess sich nicht minimieren." }
"Adresse: 127.0.0.1:$Port"
"Ordner:  $Ordner"
"Prozess: $($app.Id)"
if (-not (Get-Command egui-mcp -ErrorAction SilentlyContinue)) { "Hinweis: egui-mcp fehlt (cargo install egui_mcp --version 0.3.0 --locked)." }
