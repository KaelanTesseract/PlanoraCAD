<#
.SYNOPSIS
  Speicherwaechter fuer tools/pruefung.ps1: haelt die Windows-Speicherauslastung unter der Grenze.

.DESCRIPTION
  Notbremse: Der Lauf selbst ist klein gehalten (WSL hoechstens 16 GB per .wslconfig, unter
  Windows 8 Build-Jobs und 16 Test-Threads). Der Waechter verhindert nur, dass der Rechner
  volllaeuft, wenn nebenbei viel offen ist.
  Liest alle 2 s die Auslastung wie der Task-Manager (GlobalMemoryStatusEx). Ab -Grenze (90 %)
  bremst er den Pruefungslauf:
    -Linux:  erst den Seiten-Cache in WSL leeren (gibt Speicher an Windows zurueck), hilft das
             nicht, alle Prozesse des Benutzers ci anhalten (SIGSTOP).
    Windows: alle Prozesse unterhalb des Pruefungslaufs anhalten (NtSuspendProcess).
  Unter -Frei (85 %) laeuft alles weiter. Endet der Pruefungslauf oder erscheint die Stopp-Datei,
  setzt der Waechter alles fort und schreibt seine Zahlen nach <Protokoll>.speicher.

  Angehaltene Prozesse geben ihren Speicher nicht frei, wachsen aber nicht weiter; so bleibt
  der Rechner fuer andere Arbeit bedienbar. Eine Pause kann Tests mit Wanduhr-Fristen kippen
  lassen; darum steht die Zahl der Pausen in der Zusammenfassung des Laufs.
#>
param(
    [Parameter(Mandatory)] [int]$Wachen,
    [Parameter(Mandatory)] [string]$Protokoll,
    [switch]$Linux,
    [int]$Grenze = 90,
    [int]$Frei = 85
)

$ErrorActionPreference = "Continue"

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PlanoraSpeicher {
    [StructLayout(LayoutKind.Sequential)]
    public class Status {
        public uint dwLength = 64; public uint dwMemoryLoad;
        public ulong total, avail, totalPage, availPage, totalVirtual, availVirtual, availExtended;
    }
    [DllImport("kernel32.dll")] static extern bool GlobalMemoryStatusEx([In, Out] Status s);
    [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
    [DllImport("ntdll.dll")] static extern int NtResumeProcess(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    const uint PROCESS_SUSPEND_RESUME = 0x0800;
    public static int Last() { var s = new Status(); GlobalMemoryStatusEx(s); return (int)s.dwMemoryLoad; }
    public static bool Halten(int pid, bool an) {
        IntPtr h = OpenProcess(PROCESS_SUSPEND_RESUME, false, pid);
        if (h == IntPtr.Zero) return false;
        int rc = an ? NtSuspendProcess(h) : NtResumeProcess(h);
        CloseHandle(h);
        return rc == 0;
    }
}
'@

$stopp = "$Protokoll.stopp"
$ereignisse = "$Protokoll.speicher"
function Write-Ereignis([string]$Text) {
    Add-Content -Path $ereignisse -Value ("{0}  {1}" -f (Get-Date -Format "HH:mm:ss"), $Text) -Encoding utf8
}

# Windows: alle Nachfahren des Pruefungslaufs (ohne den Waechter selbst und Konsolenfenster).
function Get-Nachfahren {
    $alle = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
    $kinder = @{}
    foreach ($p in $alle) {
        if (-not $kinder.ContainsKey([int]$p.ParentProcessId)) { $kinder[[int]$p.ParentProcessId] = @() }
        $kinder[[int]$p.ParentProcessId] += $p
    }
    $ergebnis = @()
    $offen = New-Object System.Collections.Queue
    $offen.Enqueue($Wachen)
    while ($offen.Count -gt 0) {
        $id = $offen.Dequeue()
        foreach ($k in @($kinder[$id])) {
            if ($k -eq $null -or $k.ProcessId -eq $PID) { continue }
            $offen.Enqueue([int]$k.ProcessId)
            if ($k.Name -ne "conhost.exe") { $ergebnis += [int]$k.ProcessId }
        }
    }
    $ergebnis
}

$angehalten = New-Object System.Collections.Generic.HashSet[int]
$pausiert = $false
$pausen = 0
$pauseSeit = $null
$pauseGesamt = [TimeSpan]::Zero
$spitze = 0
$letzteMeldung = Get-Date

function Anhalten {
    if ($Linux) {
        wsl.exe -d Ubuntu -u root --exec pkill -STOP -u ci | Out-Null
    } else {
        foreach ($id in Get-Nachfahren) {
            if (-not $angehalten.Contains($id) -and [PlanoraSpeicher]::Halten($id, $true)) { [void]$angehalten.Add($id) }
        }
    }
}

function Fortsetzen {
    if ($Linux) {
        wsl.exe -d Ubuntu -u root --exec pkill -CONT -u ci | Out-Null
    } else {
        foreach ($id in $angehalten) { [void][PlanoraSpeicher]::Halten($id, $false) }
        $angehalten.Clear()
    }
}

Write-Ereignis ("Waechter laeuft: Grenze {0} %, weiter ab {1} %, Last jetzt {2} %" -f $Grenze, $Frei, [PlanoraSpeicher]::Last())
try {
    while ((Get-Process -Id $Wachen -ErrorAction SilentlyContinue) -and -not (Test-Path $stopp)) {
        $last = [PlanoraSpeicher]::Last()
        if ($last -gt $spitze) { $spitze = $last }

        if (-not $pausiert -and $last -ge $Grenze) {
            if ($Linux) {
                # Erst den Seiten-Cache in WSL leeren: das gibt oft genug Speicher an Windows zurueck.
                wsl.exe -d Ubuntu -u root --exec sh -c "sync; echo 1 > /proc/sys/vm/drop_caches" | Out-Null
                Start-Sleep -Seconds 3
                $nach = [PlanoraSpeicher]::Last()
                Write-Ereignis "Last $last % -> WSL-Cache geleert -> $nach %"
                $last = $nach
            }
            if ($last -ge $Grenze) {
                Anhalten
                $pausiert = $true
                $pausen++
                $pauseSeit = Get-Date
                $letzteMeldung = Get-Date
                Write-Ereignis "Last $last % -> Lauf angehalten"
            }
        } elseif ($pausiert) {
            if ($last -le $Frei) {
                Fortsetzen
                $pausiert = $false
                $pauseGesamt += (Get-Date) - $pauseSeit
                Write-Ereignis ("Last $last % -> Lauf geht weiter (Pause {0:N0} s)" -f ((Get-Date) - $pauseSeit).TotalSeconds)
            } else {
                # Inzwischen gestartete Prozesse ebenfalls anhalten (unter Linux haelt pkill alle).
                Anhalten
                if (((Get-Date) - $letzteMeldung).TotalMinutes -ge 5) {
                    Write-Ereignis "Last $last % -> Lauf weiter angehalten"
                    $letzteMeldung = Get-Date
                }
            }
        }
        Start-Sleep -Seconds 2
    }
} finally {
    if ($pausiert) {
        Fortsetzen
        $pauseGesamt += (Get-Date) - $pauseSeit
    }
    Write-Ereignis ("ENDE Spitze {0} % | Pausen {1} | angehalten {2:N0} s" -f $spitze, $pausen, $pauseGesamt.TotalSeconds)
}
