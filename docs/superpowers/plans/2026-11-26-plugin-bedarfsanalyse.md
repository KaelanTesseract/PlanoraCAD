# Bedarfsanalyse Plug-in-Schnittstelle 1.0 – Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein freigabefähiges Dokument, das jede Funktion der Elektronik (E1–E12, Fusion Electronics) einer Fähigkeit der Schnittstelle zuordnet und jede Lücke einer Etappe.

**Architecture:** Kein Programmcode. Fünf Erhebungen laufen unabhängig (Schnittstelle heute, E1–E3 aus Code und Specs, E4–E12 aus dem Grobplan, Fusion Electronics, WebAssembly-Tauglichkeit der Elektronik-Crates) und schreiben je einen Teilbericht; eine Zusammenführung baut daraus Tabelle, Lückenliste und Etappenschnitt.

**Tech Stack:** Markdown; Lesen von Rust-Code; ein Bauversuch `cargo build --target wasm32-wasip2` in einer Wegwerfkopie.

**Spec:** `docs/superpowers/specs/2026-11-26-plugin-schnittstelle-1-0-design.md`

## Global Constraints

- Ergebnis: `docs/superpowers/specs/2026-11-26-plugin-bedarfsanalyse.md`, deutsch, einfache Sprache.
- Quellen nur lesen: `D:\Testumgebung\PlanoraCAD-platinen` (`feature/platinen`) wird nie geändert, kein Platinen-Code nach `feature/plugins-1-0`.
- Stichtag: Commit von `feature/platinen` beim Start im Dokument nennen.
- „Nötig“ = in E1–E12 oder in Fusion Electronics; Fusion-Funktionen außerhalb E1–E12 mit Priorität „später“.
- Fachlogik gehört ins Plug-in; Lücke ist nur, was das Programm bereitstellen muss.
- Zielwerte: heutige Messwerte (`board_perf.rs`, `schematic_perf.rs`), Ziel ×5 (10 000 Bauteile).
- Teilberichte liegen im Arbeitsordner `.superpowers/analyse/` (git-ignoriert), nur das Enddokument wird committet.
- Kein Autodesk-Material kopieren: Fusion-Funktionen nur benennen und beschreiben.

## Review Focus

- Eine Funktion von E1–E3 fehlt in der Tabelle → Zusammenführung gleicht gegen die Modul- und Befehlsliste von `feature/platinen` ab (Task 6, Schritt 2).
- Eine „vorhanden“-Zuordnung stimmt nicht mit der WIT 0.3 überein → jede Zeile nennt den Aufruf wörtlich aus `wit-0.3/plugin.wit` (Task 6, Schritt 3).
- Eine Lücke betrifft den Vertrag, wird aber auf „nach 1.0“ geschoben → Task 6 markiert vertragsrelevante Lücken gesondert.
- Zielwerte ohne Herleitung → Task 6 leitet Grenzen nachvollziehbar aus den Messtests ab.
- Bauversuch scheitert unbemerkt → Task 5 hält Befehl und Ausgabe fest.

---

### Task 1: Schnittstelle heute (0.3)

**Files:** Create: `.superpowers/analyse/1-schnittstelle.md`

- [ ] Liste aller Importe und Exporte aus `crates/planora-plugin-api/wit-0.3/plugin.wit`, je mit einem Satz Zweck.
- [ ] Liste aller Grenzen aus `docs/plugins/entwickler.md` (Tabelle) und Rechte.
- [ ] Bekannte Lücken aus `docs/superpowers/offene-punkte.md` (Abschnitte Plug-ins Etappe 1–3) und Vault „Plugin-System Ideen“ übernehmen.

### Task 2: E1–E3 aus Code und Specs

**Files:** Create: `.superpowers/analyse/2-e1-e3.md`

- [ ] Commit von `feature/platinen` notieren.
- [ ] Je Teilprojekt (E1 Bibliotheken, E2 Schaltplan, E3 Platine) alle Befehle, Werkzeuge, Dialoge, Ansichten, Dateiabschnitte, Tasten aus Specs und Code (`crates/planora-eda*`, `crates/planora-app/src/{schematic_*,board_*}.rs`, Keymap) auflisten.
- [ ] Je Eintrag: was das Programm dafür heute tut (Zeichnen, Eingabe, Fenster, Dateien, Rückgängig, Menüs), damit Task 6 die Fähigkeit ableiten kann.

### Task 3: E4–E12 aus dem Grobplan

**Files:** Create: `.superpowers/analyse/3-e4-e12.md`

- [ ] Aus `D:\Testumgebung\PlanoraCAD-platinen\docs\superpowers\specs\2026-11-13-platinen-grobplan.md` je Teilprojekt die geplanten Funktionen, besonders: Entflechten, Kupferflächen, Designregelprüfung (E4), Gerber/Excellon/Stückliste/Bestückung (E5), 3D-Platine und Gehäuse (E6), eigene Bauteile, Routing, KiCad-Austausch, Online-Suche, Simulation (E7–E11), Schaltungsbausteine (E12).
- [ ] Je Funktion: welche Programmleistung sie voraussichtlich braucht (Hintergrund-Rechnen, Netz, Dateien, Modell, 3D).

### Task 4: Fusion Electronics als Maßstab

**Files:** Create: `.superpowers/analyse/4-fusion.md`

- [ ] Funktionen der Fusion-Elektronik nach Bereichen (Schaltplan, Platine, Bibliotheken, Fertigung, 3D-Platine, Zusammenspiel mit Mechanik) aus öffentlicher Doku und Kenntnis benennen, nur in eigenen Worten.
- [ ] Je Funktion vermerken, ob sie in E1–E12 vorkommt; sonst Priorität „später“.

### Task 5: WebAssembly-Tauglichkeit der Elektronik-Crates

**Files:** Create: `.superpowers/analyse/5-wasm.md`

- [ ] In einer Wegwerfkopie (Scratchpad, nicht im Repo) `cargo build --target wasm32-wasip2 -p planora-eda -p planora-eda-lib -p planora-eda-convert` versuchen; Befehl und Ausgabe festhalten.
- [ ] Abhängigkeiten auflisten, die nicht bauen oder Programm-Crates sind (z. B. `planora-kernel`, Dateizugriff, Threads); je: auslagern, ersetzen oder Programmdienst nötig.

### Task 6: Zusammenführung

**Files:** Create: `docs/superpowers/specs/2026-11-26-plugin-bedarfsanalyse.md`

- [ ] Tabelle: Funktion → nötige Fähigkeit → vorhanden (Aufruf wörtlich aus WIT 0.3) / Lücke → Etappe → Priorität.
- [ ] Abgleich: jede Funktion aus Task 2–4 steht in der Tabelle.
- [ ] Querliegende Anforderungen mit hergeleiteten Zielwerten (Leistung, Speicher, Elemente, Dateigrößen, Rückgängig, zwei Fenster).
- [ ] Lückenliste, vertragsrelevante Lücken markiert.
- [ ] Vorschlag des Etappenschnitts 4 bis n mit Reihenfolge und Begründung; Umfang des Probe-Plug-ins bestätigen oder ergänzen.
- [ ] Commit: `Plug-in-Schnittstelle 1.0: Bedarfsanalyse`.
