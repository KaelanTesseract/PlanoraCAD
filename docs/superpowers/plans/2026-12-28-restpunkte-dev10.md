# Restpunkte vor 0.0.2-dev.10

Entscheidung von Dennis (2026-12-28): Vor dem Release kommen alle offenen Punkte, auch die großen im Kernel.
Zweig `feature/restpunkte-dev10`, Ordner `D:\Testumgebung\PlanoraCAD-rest`.
Nummern verweisen auf [2026-12-28-restpunkte-bestand.md](2026-12-28-restpunkte-bestand.md): Teil T, M, O plus Nummer.

## Regeln für jede Etappe
- Verhalten genau wie Fusion. Vermutungen im Bestand zuerst am Code prüfen.
- Je Fehler zuerst ein Test, der ihn zeigt, dann die Korrektur. Was sich nicht nachstellen lässt, wird so vermerkt.
- Alte Dateien bytegleich; neues Dateiformat nur, wenn das Dokument Neues enthält.
- Texte nur über `tr!`/`msg!` in de und en. Kein Autodesk-Material, keine Testaufnahmen und keine fremden STEP-Dateien ins Repo.
- Während der Etappe nur betroffene Crates testen. Am Ende jeder Etappe fmt und clippy; Volltest Windows und Linux nach Etappe 3 und nach Etappe 6.
- `offene-punkte.md` in derselben Etappe nachführen. Jeder Punkt endet als behoben, veraltet (mit Beleg) oder begründete Abweichung.

## Etappe 1: kleine, sichere Fehler
| Paket | Punkte |
|---|---|
| 1a Klicken und Achsen | M-A1, M-B1, M-B6, M-B11, M-B12, O-A1, O-A4, O-A12 |
| 1b Fenster, Browser, Tasten | M-A2, M-A4, M-A5, M-A7, M-D3, M-D4, M-D5, M-F4, T-A12, T-A13, T-A16, T-A17, T-A18; O-A-II 2801, 4720, 4836, 4837, 1595 |
| 1c Schritte, Bohrung, Kernelmeldungen | M-A3, M-A6, M-F5, T-A1, T-A2, T-A3, T-A9, T-A11, T-A21, O-A6, O-A10, O-A11; O-A-II 4273, 4434, 4602 |
| 1d Aufräumen | T-A5, T-A6, T-A7, M-C1, O-F, Übernahme von `fix/plugins-kleinpunkte` (4 Commits) |

## Etappe 2: in Fusion nachmessen
Über die Schnittstelle, Dokumente nie speichern. Was nur im Fenster zu sehen ist, wird gesammelt; Maus und Tastatur nur mit Go von Dennis.
- Schnittstelle: M-B2 bis M-B5, M-B7, M-B8, M-C3, M-D6, M-E2, M-E3, M-F3, M-G3, T-A19, T-A22, T-B4, T-B9, T-B11, T-B12, T-B19 bis T-B21, T-B29, T-C1 bis T-C7, T-C11, T-C15 bis T-C17, T-D1 (Rand, Kegelspitze), T-D2, T-D4 bis T-D7 (Geometrie), O-A2 (Fälle 8 bis 13 gegenprüfen); O-A-II 1830.
- Nur Fenster: M-D1, M-D2, T-A4, T-A8, T-A14, T-A15, T-A20, T-B1 bis T-B3, T-B5, T-B26, T-B27, T-D3, übrige T-D1, T-D2, T-D4 bis T-D7, O-A5, O-A8, O-A9, O-C (E2-005, E2-006, E2-043, E2-060, E2-066, E3-035, E6-014), O-A-II 4444, 4831.

## Etappe 3: gemessene und mittlere Punkte
- Ergebnisse aus Etappe 2, soweit kein neuer Kernel nötig ist.
- Gewindelinien: T-B1, T-B2, T-B3, T-B5, T-A10, M-G1.
- Rechnen im Hintergrund, Tempo: T-B6, T-B7, T-B8, T-B18, M-B9, M-B10 (erst messen).
- Skizze: O-A3, O-A7, M-D6; O-A-II 2804.
- Bedienung: O-A8, O-A9, T-B26, T-B27, T-B28; O-A-II 4444, 4831, 4832, 1830.
- Bezüge und Nähte: M-E3, M-E4, T-B10, T-B21, M-C3.
- STEP, Messen, Netz: T-B22, T-B23, T-B24, T-B25.
- Zeichnung: T-B19, T-B20.
- Normgrößen für Gewinde und Senkungen aus frei nutzbarer Quelle: O-A-II 5079 bis 5116.

## Etappe 4: Rundungen im Kernel
O-A2, M-E1, M-F1, M-F2, T-C7, T-C14, T-C15, T-B29; O-A-II 4505.
Zielwerte aus Fusion: M-F1 39234,525 mm³, M-F2 56994,74 mm³, O-A2 siehe `offene-punkte.md` 4688 bis 4692.

## Etappe 5: Freiform und ovale Flächen
T-B4, T-C1, T-C2, T-C3, T-C4, T-C13, T-C16, T-C17. Eigener Entwurf vor dem Bau (Versatzfläche als genäherte NURBS mit nachgewiesener Toleranz).

## Etappe 6: Gewinde, Schnitte, Zeichnung
T-B9, T-B11 bis T-B17, T-C5, T-C6, T-C8 bis T-C12, M-G2, dazu das Fundament aus `offene-punkte.md` 17 bis 22 (exakte Prädikate, Kennungen, Validator, Toleranzen).

## Etappe 7: Handtests
- Ferngesteuert: Punkte aus O-B mit „fern“, dazu alles Sichtbare aus den Etappen 1 bis 6.
- Mit Go von Dennis (echte Maus): Fenster abdocken einschließlich 125 %, Installer, Update dev.9 auf dev.10.
- Linux: Start unter WSLg (Quader, Speichern, Öffnen, Dateifenster, Abdocken, Beenden).
- STEP: Dateien aus Fusion und FreeCAD einlesen, Körperzahl und Volumen vergleichen.

## Etappe 8: Release
Nach O-E: README.md, README.en.md, CHANGELOG, Wiki, Bilder, Version, Volltest, Merge, Push, CI, Tag.
Merge, Push und Release hat Dennis am 2026-12-28 beauftragt („… und dann das nächste release veröffentlichen“).

## Nicht in diesem Paket
Fester Inhalt späterer Teilprojekte: Komponenten und ihre Filter (TP 17, 18), Flächen extrudieren mit offenen Flächenkörpern (TP 24).
