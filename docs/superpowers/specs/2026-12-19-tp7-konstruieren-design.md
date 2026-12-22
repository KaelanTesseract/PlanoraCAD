# Teilprojekt 7: Konstruieren komplett – Entwurf

Stand: 2026-12-19. Zweig `feature/tp7-konstruieren`, Worktree `D:\Testumgebung\PlanoraCAD-tp7`.

## 1. Absicht

Das Menü „Konstruieren“ soll so vollständig sein und sich so verhalten wie in Autodesk Fusion. Dazu gehören:
- der gemeinsame Dialog „Konstruktionsgeometrie“,
- alle Ebenen-, Achsen- und Punktarten,
- das Benutzerkoordinatensystem (UCS),
- die Ebenennamen in der Ansicht.

Dennis' Vorgabe für das UCS: „Es soll später genauso sein wie in Fusion.“ Das heißt: Dialog und Verhalten werden jetzt wie in Fusion gebaut. Nutzungen, für die es in PlanoraCAD noch keine Funktion gibt (Baugruppen-Verbindungen, Fertigung), kommen mit den jeweiligen Teilprojekten und werden in `offene-punkte.md` vermerkt.

Grundlage ist die Fusion-Hilfe „Construction geometry“ (Stand Dezember 2026) samt den Seiten der einzelnen Methoden.

## 2. Ziele, Nicht-Ziele, Fehlschläge

**Ziele**
- Ein Dialog „Konstruktionsgeometrie“ für alle Arten, mit den Feldern „Typ“ und „Methode“ oben (Weg A, von Dennis gewählt).
- Alle 8 Ebenen-, 6 Achsen- und 6 Punktmethoden von Fusion, dazu das UCS.
- „Versatz“, „Ausdehnung“ und „Größe“ (Standard/Erweitert) bei den Ebenen, so wie Fusion sie anbietet.
- Konstruktionspunkte und das UCS sind überall als Bezug nutzbar, wo PlanoraCAD heute Punkte, Achsen oder Ebenen annimmt: Konstruktionsgeometrie, Skizzenebene, Drehachse, „3D-Geometrie einbeziehen“, Projizieren.
- Ebenennamen in der Ansicht ein- und ausblendbar.

**Nicht-Ziele**
- Muster und Spiegeln von Konstruktionsgeometrie. Das gehört zu TP 12.
- UCS in Verbindungen, Baugruppen-Abhängigkeiten und Fertigung. Diese Funktionen gibt es noch nicht.
- Neue Auswahlwerkzeuge (Fenster, Filter, Auswahlliste). Das macht TP 8.

**Fehlschläge** (falsch, auch wenn es technisch läuft)
- Alte Dateien werden nicht mehr bytegleich geschrieben.
- Ein Befehl erzeugt mehr als einen Rückgängig-Schritt, oder ein Abbruch hinterlässt etwas.
- Bestehende Ebenen oder Achsen liegen nach dem Laden an anderer Stelle.
- Tastenbelegungen, die Nutzer schon gespeichert haben, gehen verloren.

## 3. Ansätze

- **A (gewählt): Ein neuer Dialog „Konstruktionsgeometrie“ ersetzt `PlaneDialog` und `AxisDialog`.** Typ und Methode stehen oben. Jeder Menüeintrag öffnet den Dialog vorgewählt. Im Modell bleiben die Features „Ebene“ und „Achse“ getrennt; „Punkt“ und „Koordinatensystem“ kommen als eigene Features dazu. Vorteil: wie Fusion, die Wahl-Logik gibt es nur einmal. Nachteil: Die zwei bestehenden Fenster werden umgebaut.
- **B (verworfen): Die Fenster bleiben, nur ein gemeinsamer Rahmen kommt dazu.** Das wäre nur äußerlich gemeinsam, der Code würde sich je Methode doppeln, und Punkte und UCS bräuchten trotzdem eigene Fenster.
- **C (verworfen): Alle Konstruktionsarten im Modell zu einem Feature zusammenlegen.** Dann lassen sich alte Dateien nicht mehr bytegleich schreiben.

## 4. Etappen

TP 7 ist zu groß für einen Durchgang. Es wird in drei Etappen geteilt, jede mit eigenem Plan, eigener Prüfung und eigenem Merge:

| Etappe | Inhalt | Dateiformat |
|---|---|---|
| **E1** | Gemeinsamer Dialog; alle Ebenen (3 neue Methoden, Versatz, Ausdehnung, Größe); Achsen in den neuen Dialog umziehen | nächste freie Nummer (siehe 4.1) |
| **E2** | Konstruktionspunkte (6 Methoden), als Bezug überall | nächste freie Nummer |
| **E3** | UCS; Ebenennamen und Objektsichtbarkeit in der Ansicht | 41 (nach TP 8 E2 mit 40) |

### 4.1 Dateiformat

Heute steht `FORMAT_VERSION` in master auf 36. TP 8 belegt 37. E1 nimmt die nächste freie Nummer beim Bau, voraussichtlich 38. Wird vorher ein anderer Zweig mit einer höheren Nummer gemergt, wird beim Einmergen umnummeriert. Neue Felder werden nur geschrieben, wenn sie vom Standard abweichen. Alte Dateien bleiben dadurch bytegleich, und ein Dokument bekommt die neue Nummer nur, wenn es das Neue wirklich enthält (Regel aus `CLAUDE.md`).

## 5. Der Dialog „Konstruktionsgeometrie“ (E1)

### 5.1 Aufbau

Von oben nach unten:
1. **Typ**: Auswahlliste Ebene / Achse / Punkt. „Punkt“ kommt in E2 dazu.
2. **Methode**: Auswahlliste mit den Methoden des Typs, in der Reihenfolge des Fusion-Menüs (5.2).
3. Die **Auswahlfelder** der Methode, mit den bestehenden Wahl-Regeln (`SlotKind`).
4. Die **Zahlenfelder** der Methode, mit Ausdrücken und Parametern wie heute.
5. **Ausdehnung** (wo die Methode sie hat, siehe 5.3).
6. **Versatz** (Ebenen außer Mittelebene und senkrechter Ebene).
7. **Größe**: Standard / Erweitert (alle Ebenen).
8. Die Knöpfe OK und Abbrechen wie bei den übrigen Dialogen.

Regeln:
- Ein Wechsel von Typ oder Methode leert die Auswahlfelder, die nicht passen. Die Zahlen behalten ihren Wert, wenn das Feld in der neuen Methode wieder vorkommt.
- Beim Bearbeiten (Doppelklick im Baum oder Verlauf) ist die **Methode** änderbar, der **Typ** nicht. Das Feature behält seinen Platz im Verlauf und seinen Namen; Abhängige rechnen neu. *Eigene Entscheidung:* Würde eine Ebene beim Bearbeiten zur Achse, wären alle Bezüge darauf (Skizzenebene, `PlaneBase::Plane`, Drehachse) ungültig. Erlaubt Fusion den Typwechsel beim Bearbeiten doch, wird das in `offene-punkte.md` vermerkt.
- Fenstertitel: „Konstruktionsgeometrie“. Beim Bearbeiten wie heute `edit-title` mit dem Namen.
- `.dock_key("construct")`, ein neuer Schlüssel in `detach::DIALOG_KEYS`. Die alten Schlüssel `plane_*` und `axis_*` werden aus der Liste genommen. Dann geht nach dem Update eine gemerkte abgedockte Lage dieser Fenster verloren; das ist hinnehmbar.
- Vorschau in der Ansicht wie heute, auch während Felder unvollständig sind, soweit die Methode schon rechnen kann.
- Ein OK ergibt einen Rückgängig-Schritt. Abbrechen, Esc, Rechtsklick oder ein Werkzeugwechsel hinterlassen nichts.
- Bei Fusion lässt sich nur eine Achse und ein Punkt je Befehl anlegen. Nach OK schließt der Dialog (wie heute).

### 5.2 Menü und Tasten

Das Menü „Konstruieren“ zeigt alle Methoden einzeln, in der Fusion-Reihenfolge:
- **Ebenen:** Versatzebene, Ebene unter Winkel, Tangentialebene, Mittelebene, Senkrechte Ebene, Ebene durch zwei Kanten, Ebene durch drei Punkte, Ebene entlang Pfad.
- **Achsen:** Achse durch Zylinder/Kegel/Torus, Achse lotrecht an Punkt, Achse durch zwei Ebenen, Achse durch zwei Punkte, Achse durch Kante, Achse lotrecht zur Fläche.
- **Punkte (E2):** Punkt an Scheitelpunkt, Punkt durch drei Ebenen, Punkt an Kante und Ebene, Punkt durch zwei Kanten, Punkt entlang Pfad, Punkt in der Mitte des Kreises/der Kugel/des Torus (Reihenfolge und Namen wie in Fusion gemessen, Abgleich E2.1).
- **E3:** Benutzerkoordinatensystem.

Die deutschen Namen übernimmt der Bau aus der deutschen Fusion, wo sie sich von dieser Liste unterscheiden. Vorhandene Namen bleiben, solange sie zur deutschen Fusion passen.

Jeder Eintrag ist eine eigene Aktion in `keymap/defaults.rs`, ohne Vorgabetaste (Fusion hat keine), in den Einstellungen belegbar. Die vorhandenen Aktionen `PlaneOffset` … `AxisPerpToFace` behalten ihre Kennungen (`konstruieren.*`). Gespeicherte Belegungen bleiben dadurch gültig. Neue Aktionen bekommen neue Kennungen nach demselben Muster.

### 5.3 Ebenen

Bestehende Methoden bleiben in ihrer Rechnung unverändert. Neu sind die Felder aus 5.1 und drei Methoden.

| Methode | Auswahl | Zahlen | Ausdehnung | Versatz |
|---|---|---|---|---|
| Versatzebene | Fläche oder Ebene | Abstand | **Abstand / Auf Objekt** (Skizzenpunkt oder Ecke; die Ebene geht durch diesen Punkt und folgt ihm) | ja |
| Ebene unter Winkel | gerade Kante, Skizzenlinie, Achse | Winkel | wie Fusion | ja |
| Tangentialebene | Zylinder- oder Kegelfläche; optional Bezugsobjekt | Winkel | wie Fusion | ja |
| Mittelebene | zwei Flächen oder Ebenen | – | wie Fusion | nein |
| **Senkrechte Ebene** (neu; Fusion: „Lotrechte Ebene“) | Auswahl „Fläche“: ebene Fläche oder Ebene, oder gekrümmte Fläche (Zylinder, Kegel, Torus) mit Stelle auf der Fläche; Auswahlliste **„Ebenenrichtung“ U/V** bei beiden; optional Bezugsobjekt | Abstand entlang der gewählten Richtung (gekrümmt, U: Bogenlänge um die Achse) | Abstand / Auf Objekt | nein |
| **Ebene durch zwei Kanten** (neu) | zwei gerade Kanten, Skizzenlinien oder Achsen, die in einer Ebene liegen; eine zweite, die das nicht tut, lässt sich nicht wählen | – | wie Fusion | ja |
| Ebene durch drei Punkte | drei Punkte | – | wie Fusion | ja |
| **Ebene entlang Pfad** (neu) | Pfad: Kante, Skizzenlinie, Kette verbundener Kanten, Achse; Kästchen „Tangentenkette“ | Abstand | **Proportional / Absolut / Auf Objekt** (Bezugsobjekt: Ecke, Konstruktionspunkt, Skizzenpunkt; dazu Versatz) | nur bei „Auf Objekt“ |

**Versatz:** Ein Abstand entlang der Normalen der fertigen Ebene, zusätzlich zur Rechnung der Methode, auch bei der Versatzebene mit „Auf Objekt“. Laut Fusion-Hilfe gibt es ihn bei allen Ebenen außer Mittelebene und senkrechter Ebene. Er wird mit dem Feature gespeichert und ist beim Bearbeiten änderbar. Standard ist 0. Im Modell ist er deshalb ein gemeinsames Feld von `PlaneFeature`. Bei „Ebene entlang Pfad“ ist es dasselbe Feld, angeboten nur bei „Auf Objekt“.

**Ausdehnung:** In Fusion legt sie die geometrische Größe der Ebene fest. Die Optionen, die die Fusion-Hilfe nicht nennt (bei Winkel-, Tangential-, Mittel-, Zwei-Kanten- und Drei-Punkte-Ebene), stellt der Bau in Fusion fest. Das geht über die Fusion-Verbindung, nur lesend, ohne ein Dokument zu speichern. Gibt es dort keine Auswahl, entfällt das Feld.

**Größe Standard / Erweitert:**
- *Standard* ist die heutige Regel aus `plane_rect.rs`.
- *Erweitert* füllt die aktuelle Ansicht.
- Die Größe wirkt nur auf die Anzeige, nicht auf die Geometrie. Sie wird je Ebene gespeichert, nur wenn sie „Erweitert“ ist.
- *Eigene Entscheidung:* „3D-Geometrie einbeziehen“ nutzt immer das Standard-Rechteck, weil „Erweitert“ von der Ansicht abhängt und nicht reproduzierbar ist. `include.rs` bleibt unverändert.
- Abweichung: Fusions „Standard“ passt die Ebene an die gewählte Geometrie an. PlanoraCAD behält seine Regel, weil „3D-Geometrie einbeziehen“ die Rechteckgröße reproduzierbar braucht. Das wird in `offene-punkte.md` vermerkt. Wenn der Fusion-Vergleich zeigt, dass Fusion an der Bezugsfläche misst, passt der Bau die Mitte an (`outline_anchor`), nicht die Größenregel.

**Rechnung der neuen Methoden** (in `planes.rs`, rein wie die bestehenden):
- *Senkrecht, ebene Basis* (gemessen, Fusion-Abgleich 6.1): Die Ebene steht **senkrecht auf der gewählten Richtung** U bzw. V der Basis (Normale = diese Richtung); sie enthält die Basisnormale und die andere Richtung. Der Abstand verschiebt sie entlang der gewählten Richtung, ausgehend von der Flächenmitte (bei Grundebenen und Konstruktionsebenen vom Ursprung). Rahmen der neuen Ebene: x = Basisnormale, y = Normale × x. Mit Bezugsobjekt geht sie durch dessen Punkt. U und V sind Fusions Richtungen: bei XY und YZ die x- bzw. y-Achse des `Frame`, bei **XZ vertauscht** (U = Z = y-Achse des Rahmens, V = X = x-Achse); bei Flächen und Konstruktionsebenen die x- bzw. y-Achse des `Frame`, mit Fusion zu vergleichen. Bei Körperflächen nimmt Fusion den **Parameter-Rahmen der Fläche** (API `normal`/`uDirection`/`vDirection`), nicht die Außennormale (z. B. Fläche z = 0: Normale +Z). Gemessen sind als Basis nur die Fläche z = 20 und die Grundebenen; andere Flächen stehen in `offene-punkte.md`. (Name im Dialog: Fusion sagt „Auf Objekt“, nicht „Bis Objekt“; so auch hier.)
- *Senkrecht, gekrümmte Basis* (gemessen am Zylinder): **U:** Die Ebene enthält die Flächennormale an der gewählten Stelle und die Achse der Drehfläche; der Abstand dreht sie als Bogenlänge auf der Fläche um die Achse. **V:** Die Ebene steht senkrecht auf der Achse durch die Stelle; der Abstand verschiebt sie entlang der Achse. Mit Bezugsobjekt: die Stelle auf der Fläche, die dem Punkt am nächsten liegt.
- *Zwei Kanten:* Die Ebene durch beide Geraden. Bei parallelen Geraden spannen der Abstand der Geraden und ihre Richtung die Ebene auf. Bei windschiefen Geraden kommt ein Fehler mit Meldung.
- *Entlang Pfad:* Der Punkt auf dem Pfad beim Anteil bzw. Abstand. Die Ebenennormale ist die Tangente dort. Über die Pfadenden hinaus wird gerade verlängert.

**Modell:** `PlaneDef` bekommt die Varianten `Perpendicular`, `TwoEdges` und `AlongPath`. `PlaneFeature` bekommt `offset`, `extent` und `size` mit Standardwerten; sie werden nur geschrieben, wenn sie abweichen. Die Bezüge zählen in den Abhängigkeiten wie bei den heutigen Methoden.

### 5.4 Achsen

Die sechs Methoden aus TP 5c bleiben in Rechnung und Modell unverändert. Sie ziehen nur in den gemeinsamen Dialog um. Fusion zeigt bei Achsen ebenfalls „Ausdehnung“ und „Größe“; was davon bei Achsen wirkt, stellt der Bau in Fusion fest und übernimmt es, sonst entfällt es.

## 6. Konstruktionspunkte (E2)

- **Neues Feature „Punkt“** (`FeatureKind::Point`, Modul `points.rs` in `planora-feature`). Im Baum steht es im Ordner „Konstruktion“, die Namen sind „Punkt1“, „Punkt2“ … wie in Fusion. In der Ansicht zeigt es ein Punktsymbol über `ViewportCallback::strokes`, mit der Farbe aus dem Thema.
- **Methoden:**
  - *An Scheitelpunkt:* Ecke, Skizzenpunkt oder anderer Fangpunkt. E2 nimmt nur Ecke, Skizzenpunkt und Konstruktionspunkt, wie die Fusion-API (`setByPoint`). Die weiteren Fangpunkte (Flächenmitten, Kantenpunkte, Kantenmitten) gibt es nur beim UCS (E3); Fusions API nimmt sie bei „Punkt an Scheitelpunkt“ nicht (siehe `offene-punkte.md`).
  - *Durch zwei Kanten:* Schnitt oder kürzester Abstand zweier Geraden.
  - *Durch drei Ebenen:* Schnitt von drei Ebenen oder Flächen.
  - *Mitte von Kreis/Kugel/Torus:* Kreiskante oder Skizzenkreis, Kugelfläche oder Torusfläche.
  - *An Kante und Ebene:* Gerade mit Ebene oder Fläche, auch in Verlängerung.
  - *Entlang Pfad:* Proportional (0 … 1) oder Physisch (Abstand), mit Tangentenkette.
- **Als Bezug:** `PointRef` bekommt die Variante `Construction(FeatureId)`. Damit gehen Punkte in Ebene durch drei Punkte, Achse durch zwei Punkte, „Achse lotrecht zur Fläche“ und als Bezugsobjekt. `IncludeRef::ConstructionPoint` ist heute ein Platzhalter; er wird mit dem Feature verbunden („3D-Geometrie einbeziehen“, Projizieren). Projektionsbezüge bleiben schwach (`weak_dependencies`).
- **Fangpunkte** brauchen das Wählen von Kantenmitten und Flächenmitten in 3D. Hier gibt es eine Überschneidung mit TP 8 (siehe 8).
- **Stand Task 1 (2026-12-20):** Die Fusion-Anbindung war nicht erreichbar, für E2 ist nichts gemessen; die Werte im Abgleich sind gerechnet. Entschieden ohne Fusion-Beleg: windschiefe Kanten = Fehler, Kante und Ebene mit der unendlichen Geraden, Kante parallel zur Ebene = Fehler, Pfad wie bei der Ebene „Entlang Pfad“. Nachmessen vor dem Handtest (offene-punkte.md, „TP 7 E2“). **Fangpunkte (Kanten-/Flächenmitten) gehören nur zum UCS (E3),** nicht zu „An Scheitelpunkt“.

## 7. Benutzerkoordinatensystem und Ebenennamen (E3)

**UCS** (Feature `FeatureKind::Ucs`, Befehl „Benutzerkoordinatensystem (BKS)“ / „User Coordinate System (UCS)“, Fenster im gemeinsamen Dialog-Rahmen mit eigenem `dock_key`):
- Fangpunkt als Ursprung (Ecke, Kanten- und Flächenmitten, Kreis- und Achspunkte, Skizzenprofil, Konstruktionspunkt); mit Strg bleibt die Fläche unter dem Zeiger gehalten.
- „Ausrichtung“ mit X-, Y-, Z-Winkel und X-, Y-, Z-Versatz, jeweils über Griffe in der Ansicht (drei Pfeile, drei Bögen) oder als Zahl.
- „Achsausrichtung“ (optional): Z-Achse und X-Achse je über eine Kante oder Fläche.
- Im Baum unter „Konstruktion“ mit den Kindern O, X, Y, Z, XY, XZ, YZ. In der Ansicht ein Dreibein; Ebenen, Achsen und Ursprung zeigt erst das Auge des Kindes (Vorgabe aus, gemessen 2026-12-21, Abgleich E3.5). Die Kinderebenen haben PlanoraCADs XZ-Richtung (−Y).
- Menü „Konstruieren“: als erster Eintrag, Taste `konstruieren.bks` ohne Vorgabetaste (Fusion hat keine), in den Einstellungen belegbar.
- **Nutzung jetzt:** Seine drei Ebenen, drei Achsen und sein Ursprung sind Bezüge: Skizzenebene, Basis anderer Konstruktionsgeometrie, Drehachse, Extrusion, Einbeziehen, Auf Fläche projizieren, Schnittkurve, Leinwand. Im Baum füllen die Kinder die Skizzenwerkzeuge, Konstruktionsgeometrie wählt man nur in der Ansicht. Ein Kind als Ebene, Achse, Punkt, BKS, Extrusion oder Drehung ist ein harter Bezug, in `copies` einer Skizze ein schwacher. Die Nutzung in Verbindungen und in der Fertigung bleibt offen, bis es diese Funktionen gibt.
- **Verlorener Fangpunkt:** Fehler am Feature (Fusion warnt und behält die Lage; Abweichung wie bei aller Konstruktionsgeometrie).

**Ebenennamen und Objektsichtbarkeit:** Fusion hat dafür in „Objektsichtbarkeit“ zwei Schalter („Namen der Ursprungsebenen“, „Namen der Konstruktionsebenen“). PlanoraCAD legt das Menü „Objektsichtbarkeit“ in der Navigationsleiste unter „Anzeigeeinstellungen“ an (nach „Darstellungsstil“ und „Kamera“), mit den Einträgen, zu denen es Objekte gibt; jeder Schalter hat eine belegbare Aktion ohne Vorgabetaste. Die Schalter sind eine Programmeinstellung (Konfiguration `hidden_objects`), nicht Teil des Dokuments. Die Namen stehen als Text an einer Ecke des Ebenenrechtecks. Lage, Größe und die Zuordnung der BKS-Kinder zu den Schaltern sind nicht gemessen (E3.6, `offene-punkte.md`).

**Stand 2026-12-21 (Abgleich E3):** Die Fangpunkte aus Abschnitt 6 gelten nur für das BKS: „Punkt an Scheitelpunkt“ nimmt in Fusion (API) nur Ecke, Skizzenpunkt und Konstruktionspunkt. **Dateiformat 41** (E3 nach TP 8 E2 mit 40); „zu neu“ ist 42. Ein Dokument bekommt 41 nur, wenn es ein BKS enthält.

## 8. Überschneidung mit TP 8

TP 8 (Zweig `feature/tp8-auswahl`) baut die Auswahl in `state.rs` um: Mehrfachauswahl, Auswahlliste, Filter und Priorität rund um `PickFilter` und `pick_with`.

- **E1** ändert dort nur wenig. Die neuen Methoden brauchen Kanten, Ketten und Stellen auf Flächen. Das geht mit den vorhandenen Pick-Arten. Neu ist höchstens eine Pick-Art „Stelle auf Fläche“; die gibt es für „Achse lotrecht an Punkt“ schon. Der Dialog-Code liegt in einer neuen Datei `construct_dialog.rs`, nicht in `state.rs`.
- **E2/E3** brauchen Fangpunkte (Kanten- und Flächenmitten) und Konstruktionspunkte als wählbare Objekte. Das trifft `pick_with` direkt. Deshalb starten E2 und E3 erst, wenn TP 8 in master ist, oder auf dessen Stand.
- In `state.rs` kommen in E1 nur die Aufrufe zum Öffnen des neuen Dialogs dazu, an der Stelle, an der heute `PlaneDialog` und `AxisDialog` geöffnet werden.

## 9. Prüfung

- **Einheitentests** je neuer Methode: Lage, Richtung, Fehlerfälle (windschiefe Kanten, Pfad ohne Länge, U/V an Grundebenen).
- **Dateiformat:** Alte Dateien (Formate bis 40; E3 schreibt 41) werden gelesen und bytegleich geschrieben. Ein Dokument mit den neuen Feldern bekommt die neue Nummer. Rundlauf für jede neue Methode.
- **Rückgängig:** Ein Befehl ergibt einen Schritt. Abbruch hinterlässt nichts. Ein Typwechsel beim Bearbeiten ergibt einen Schritt.
- `dialog_dock_keys`, Keymap-Tests, `all_test_files_are_listed`.
- **Fusion-Vergleich:** Für jede neue Methode wird mindestens ein Fall in Fusion nachgebaut und Lage, Richtung und Versatz verglichen. Das geht über die Fusion-Verbindung, nur lesend, ohne zu speichern. Die Ergebnisse kommen als Testfälle ins Repo.
- **Volltests:** `tools\pruefung.ps1`, danach `-Linux`. Danach die WSL aufräumen.
- **Handtest** je Etappe, nur nach ausdrücklichem Go.

## 10. Fusion-Abgleich und Umfang

- **Dennis' Freigabe (2026-12-19):** Für den Abgleich darf die Session über die Fusion-Verbindung ohne Rückfrage in einem neuen, ungespeicherten Dokument Testkörper und Konstruktionsgeometrie anlegen. Fusion-Dokumente werden nie gespeichert. Dieser Abgleich kann deshalb ein früher Task im Plan sein, auf dem die übrigen Tasks aufbauen.

- Zeigt Fusion bei einer Methode aus 5.3 oder 5.4 eine Option, die dieser Entwurf nicht nennt, gehört sie in E1. Das Ziel ist, dass sich alles wie in Fusion verhält. Wird E1 dadurch deutlich größer, meldet sich die Session vorher bei Dennis.
- Ist Fusion beim Bau nicht erreichbar, baut die Session nach der Hilfe und vermerkt den fehlenden Vergleich in `offene-punkte.md`.
- Eine zweite Kante, die nicht in einer Ebene mit der ersten liegt, lässt sich nicht wählen. Wird sie später durch Neuberechnung windschief, gibt es einen Fehler am Feature.
- „Auf Objekt“ mit einem Konstruktionspunkt kommt erst in E2, weil es `PointRef::Construction` erst dann gibt.

## 11. Vom Bau festzulegen

- Die genauen deutschen Namen und Feldbezeichnungen aus der deutschen Fusion.
- Die Ausdehnungs-Optionen, die die Hilfe nicht nennt, und was „Ausdehnung“ und „Größe“ bei Achsen bewirken (5.3, 5.4).
- Die U/V-Richtungen bei Flächen und Grundebenen (5.3).
- Die Aufteilung der Tasks im Plan je Etappe.
