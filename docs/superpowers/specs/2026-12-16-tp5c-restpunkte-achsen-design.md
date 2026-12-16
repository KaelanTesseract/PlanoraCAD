# Teilprojekt 5c: Restpunkte von TP 5 und Konstruktionsachsen – Entwurf

Stand: 2026-12-16. Schließt TP 5 („Extrudieren und Drehen komplett“, Spec `2026-12-14-extrudieren-drehen-design.md`) vor dem Release v0.0.2-dev.8 ab. Zweig `feature/tp5c-achsen`, abgezweigt von master b8e152e8.

## 1. Absicht

TP 5a (Extrudieren) und TP 5b (Drehen) sind gemergt. Offen sind die Konstruktionsachsen, die der Entwurf von TP 5 als Drehachse nennt, einige Punkte, die sich erst gegen Fusion klären ließen, und Kleinigkeiten aus dem Extrudieren. Danach soll ein Release entstehen, damit der externe Tester den Stand bekommt. Leitlinie wie immer: Verhalten genau wie Autodesk Fusion; Abweichungen nur mit Begründung in `docs/superpowers/offene-punkte.md`.

## 2. Ziele, Nicht-Ziele, Fehlschläge

**Ziele**
- Konstruktionsachse als eigener Schritt im Verlauf mit den sechs Fusion-Arten (Abschnitt 4), nutzbar überall, wo heute eine Achse gewählt wird.
- Drehen verhält sich in den nachgemessenen Fällen wie Fusion (Abschnitt 5).
- Restpunkte des Extrudierens (Abschnitt 6).
- Release v0.0.2-dev.8 (Abschnitt 8).

**Nicht-Ziele** (bleiben mit Vermerk in offene-punkte.md, Ziel TP 6 oder eigenes TP)
- Alles, was eine Änderung unter `crates/planora-kernel/src/boolean/**` oder an den geschützten Netz-Pfaden bräuchte: „Auf Objekt“ mit gewölbter Fläche oder Körper als Ziel, Zylinder mit Zylinder schneiden, Verbinden an der Hohlraumwand (Handtest-2-Befund), „Dehnen“, gekrümmt-tangentiale Berührungen.
- Offene Kurven als Profil beim Drehen (Fusion dreht Körper auch nur aus Profilen und Flächen).
- Konstruktionspunkte als eigener Schritt, Konstruktionsachse in eine Skizze projizieren, Kreismuster. Diese Punkte gehören zu späteren TPs; Vermerk in offene-punkte.md.
- Pushen, Taggen, Veröffentlichen ohne ausdrückliches Wort von Dennis.

**Fehlschläge, auch wenn es technisch läuft**
- Alte Dateien rechnen anders oder werden nicht mehr bytegleich geschrieben.
- Eine Achse, deren Bezug verloren ist, wird still durch eine andere ersetzt (statt Fehler am Schritt).
- Ein Befehl erzeugt zwei Schritte im Verlauf oder zwei Rückgängig-Schritte.
- Verhalten weicht ohne Begründung von Fusion ab.

## 3. Ansätze

- **A (gewählt): Achse als eigener Schritt, gebaut wie die Konstruktionsebenen.** Neues `AxisFeature` neben `PlaneFeature` in `planora-feature` (eigene Datei, z. B. `axes.rs`), eigenes Fenster wie `plane_dialog.rs`, Eintrag im Baum, neues Dateiformat. Nutzt die vorhandenen Bausteine `resolve_axis`, `resolve_point`, `PointRef`, `AxisRef`. Dennis hat Weg A gewählt (2026-12-16).
- B: Achse als Sonderform der Ebene. Weniger Code, mischt aber zwei Begriffe in Namen, Symbolen und Bezügen und erschwert bytegleiche alte Dateien; Fusion trennt beides. Verworfen.
- C: Achse als versteckte Skizzenlinie. Verhält sich nicht wie Fusion (kein eigener Schritt, keine Flächen-Arten). Verworfen.
- Ablauf: ein Teilprojekt mit einem Plan und einem Handtest (Dennis, 2026-12-16): erst Abschnitte 5 und 6, dann 4, dann Release.

## 4. Konstruktionsachse

### 4.1 Arten (wie Fusion, Konstruieren → Achse …)

| Art | Eingabe | Ergebnis | Meldung |
|---|---|---|---|
| Durch Zylinder/Kegel/Torus | eine zylindrische, kegelige oder Torusfläche | Achse der Fläche | andere Fläche wird nicht angenommen |
| Senkrecht an Punkt | Klick auf eine Fläche | Normale der Fläche durch den Klickpunkt | – |
| Durch zwei Ebenen | zwei Ebenen (Ursprungs-, Konstruktionsebene, ebene Fläche) | Schnittlinie | parallele Ebenen |
| Durch zwei Punkte | zwei Punkte (Eckpunkt, Skizzenpunkt, Ursprung) | Gerade durch beide | gleicher Punkt |
| Durch Kante | gerade Kante oder Skizzenlinie; kreisförmige Kante | die Gerade; beim Kreis die Achse durch die Mitte senkrecht zur Kreisebene (wie Fusion `setByEdge`) | andere Kurve |
| Senkrecht zur Fläche an Punkt | eine ebene Fläche (oder Ebene) und ein Punkt | Normale durch den Punkt (projiziert auf die Fläche) | – |

- Richtung der Achse: wie die Quelle (Flächenachse, Kante vom Anfang zum Ende, Normale nach außen, Punkt 1 → Punkt 2, bei zwei Ebenen n1 × n2). Die Richtung wirkt bei Drehen nicht auf den Drehsinn (Abschnitt 5.1).
- „Senkrecht an Punkt“: Die Lage auf der Fläche wird so gespeichert, dass sie beim Neuberechnen erhalten bleibt (z. B. Flächenparameter u, v oder der 3D-Punkt, auf die Fläche projiziert). Die Wahl trifft der Planer; ändert sich die Fläche so, dass der Punkt nicht mehr darauf liegt, wird er auf die Fläche projiziert, gelingt das nicht, ist es ein Fehler am Schritt.
- Bezüge (Fläche, Kante, Punkt, Ebene) sind harte Bezüge in `dependencies()` wie bei den Ebenen. Fehlt einer, ist es ein Fehler am Schritt; die Achse wird nicht still ersetzt.

### 4.2 Bedienung
- Menü „Konstruieren“ → „Achse …“ mit einem Untermenü oder einer Auswahl der Art im Fenster, wie die Ebenen heute angeboten werden (der Planer folgt dem vorhandenen Muster der Ebenen). Texte wie die deutsche/englische Fusion, nur über `tr!` und .ftl.
- Fenster `Dialog::new` mit `.dock_key(…)` aus `detach::DIALOG_KEYS`. Vorschau der Achse in der Ansicht, solange das Fenster offen ist. Esc/Abbrechen hinterlässt nichts; OK legt genau einen Schritt und einen Rückgängig-Schritt an.
- Jede Art ist ein eigener Befehl in den Einstellungen, ohne Vorgabetaste (Fusion hat keine), belegbar.
- Baum: Ordner „Konstruktion“ wie die Ebenen; Name „Achse1“, „Achse2“ … (wie Fusion). Auge, Umbenennen, Bearbeiten (Doppelklick öffnet dasselbe Fenster), Löschen wie bei Ebenen.
- Ansicht: Linie in einer Farbe aus dem Thema (keine Farb-Literale), über `ViewportCallback::strokes` wie Ebenen. Länge: über die Bezugsgeometrie hinaus (Fusion zeigt die Achse etwas länger als die Quelle); bei unbegrenzter Quelle (zwei Ebenen) eine feste Anzeigelänge um den Bezugspunkt. Wählbar per Klick in der Ansicht und im Baum.

### 4.3 Nutzung als Achse
- `AxisRef` bekommt eine Variante für die Konstruktionsachse. Überall, wo heute eine Achse gewählt wird, nimmt die Wahl auch eine Konstruktionsachse an: Drehen, Ebene unter Winkel, Rotationsprofil (`spun_profile`), Entformschräge/Zugänglichkeit (`pull_dialog`, Zugrichtung). Der Planer listet die Stellen über die Nutzer von `AxisRef` und `resolve_axis`.
- Die Achse ist ein harter Bezug des nutzenden Schritts.

### 4.4 Datei
- Neues Dateiformat 36, nur wenn das Dokument eine Konstruktionsachse enthält. Alte Dateien werden bytegleich geschrieben und rechnen gleich. Ältere Programmstände melden „zu neu“.

## 5. Drehen nach der Fusion-Messung (2026-12-16)

Gemessen mit der Fusion-API, Profil Rechteck, Teilweise 90°, Neuer Körper.

### 5.1 Drehsinn
- Fusion: Ein positiver Winkel schwenkt das Profil zuerst auf die Seite der Skizzennormalen. Das gilt unabhängig von der Zeichenrichtung der Achsenlinie (Linie aufwärts und abwärts: beide z 0..2) und unabhängig davon, auf welcher Seite der Achse das Profil liegt (Profil x −2..−1: z 0..2). Skizze auf XZ (Normale +y): y 0..2; Skizze auf YZ (Normale +x): x 0..2; Achse X statt Y: z 0..2.
- Heute: `revolve_build.rs` nutzt die Achsrichtung so, wie sie kommt (`axis_dir × zero_dir · ROTATION_SIGN`), eine umgekehrte Linie dreht also auf die andere Seite. Neu: Die Achse wird so ausgerichtet, dass ein positiver Winkel zur Skizzennormalen hin dreht (bei ebener Fläche als Profil: ihre Außennormale; der Planer legt die Normale fest, die beim Profil aus einer Fläche gilt, und belegt sie mit einem Test). Griff und Vorschau folgen.
- Alte Dateien: Dateien vor Format 35 müssen gleich rechnen. Der Planer prüft, ob dort Teilwinkel oder andere Fälle vorkommen, deren Ergebnis sich durch die neue Ausrichtung ändert; falls ja, gilt die alte Ausrichtung für sie (Merker oder Formatgrenze wie bei `flaechen_zusammenfuehren`).

### 5.2 Projektionsachse aus, Achse außerhalb der Profilebene
- Fusion dreht um die echte Raumachse. Messung: Achse parallel zu y in der Höhe z = 1 cm über der Profilebene, Profil x 1..2, y 0..1, 90°: 2,3562 cm³, x 1,000..2,236, z 0,000..3,000. Mit Projektion an: x 0..2, z 0..2 (wie heute).
- Heute: Meldung `revolve-axis-not-in-plane`. Neu: Drehung um die Raumachse.
- Kernel: Kanten, die parallel oder senkrecht zur Achse liegen oder sie schneiden, ergeben Zylinder, Ebenen und Kegel; windschiefe Kanten ergeben ein Drehhyperboloid. Der Planer prüft, ob die Freiform-Drehung (`revolve_sweep`, NURBS) das schon abdeckt. Was der Kern nicht sicher bauen kann, wird mit eigener, verständlicher Meldung abgelehnt (nicht still falsch) und kommt in offene-punkte.md. Mindestens der gemessene Fall (Achse parallel zur Profilebene) muss gehen.
- Schneidet die Raumachse das Profil, gilt dieselbe Meldung wie heute beim Kreuzen der Achse.

### 5.3 Eckpunkt in der Profil-Halbebene als Ziel „Auf Objekt“
- Fusion lehnt ab („Drehung kann nicht abgeschlossen werden“). Unser `revolve-angle-zero` passt. Keine Änderung, Vermerk in offene-punkte.md auf „gegen Fusion bestätigt“. Gegenprobe gemessen: Punkt gegenüber (x −1,5) ergibt 180° (4,7124 cm³), Punkt bei z 1,5 über x 1,5 ergibt 45° (1,1781 cm³).

### 5.4 Kamera beim Menüweg
- Fusion bewegt die Kamera beim Start eines Befehls nicht. Unser Verhalten (Kamera bleibt) passt. Vermerk ändern, keine Codeänderung.

## 6. Restpunkte des Extrudierens

- **M3:** Eine feste Körperliste bleibt nach dem Umstellen auf „Neuer Körper“ als Abhängigkeit stehen. Neu: Bei „Neuer Körper“ stehen beteiligte Körper nicht in `dependencies()`; beim Übernehmen im Fenster wird die Liste geleert (gilt für Extrudieren und Drehen). Alte Dateien bleiben bytegleich, solange sie nicht bearbeitet werden.
- **M4:** Dünn mit Loch im Profil ergibt je Randschleife einen Körper. Fusion tut dasselbe (gemessen: Quadrat 4×4 mit Kreis r 1, Dünn 0,2 cm, Seite 1, 1 cm hoch: 2 Körper, 3,0400 und 1,3823 cm³). Keine Änderung, Vermerk „gegen Fusion bestätigt“.
- **Plug-in-Dienst `body_creator`** folgt einer Extrusion mit Operation noch nicht, und `rewire_consumers` hängt beim Einfügen einer solchen Extrusion am Marker spätere Bezüge nicht um. Beides nachziehen; was sich nicht eindeutig umhängen lässt, bleibt benannter Fehler (`BodyNotFound`).
- **Bezug auf eine Extrusion, die beim Merken noch „Neuer Körper“ war:** Nach dem Speichern geschützt machen, wenn das ohne neues Format geht (oder im Format 36 mit, falls ohnehin geschrieben); sonst Vermerk.
- **Namen:** Menüeintrag und Befehlsname „Skizze extrudieren“ → „Extrudieren“, „Skizze drehen“ → „Drehen“ (wie Fusion). Nur Texte; die Befehlskennungen in Keymap und Einstellungen bleiben, damit belegte Tasten erhalten bleiben.

## 7. Prüfung

- Tests je Abschnitt mit den Messwerten aus Abschnitt 5 und 6 als Sollwerten (`fusion_…`-Tests wie in `revolve_extent.rs`).
- Format: Roundtrip-Tests für Format 36, Bitgleichheit alter Dateien.
- Volltest Windows und Linux (`tools/pruefung.ps1`, `-Linux`), danach WSL aufräumen.
- Handtest nur nach Go von Dennis, 1920×1080 mit `tools/gui-drive.ps1`: alle sechs Achsarten, Achse als Drehachse, Bearbeiten und Löschen mit Bezügen, Drehsinn bei umgekehrter Linie, Projektionsachse aus, M3.
- Merge nur auf „bitte mergen“.

## 8. Release v0.0.2-dev.8

- Nach dem Merge auf master: `CHANGELOG.md` Abschnitt 0.0.2-dev.8 ergänzen (Konstruktionsachsen, Drehsinn, Projektionsachse, Namen) und die Hinweise aus offene-punkte.md übernehmen, die für Nutzer zählen (u. a. ältere Programmstände öffnen Format 35/36 nicht, mehrere sich berührende Profile ergeben einen Körper, Abziehen ohne Volumen).
- Version in `Cargo.toml` passend zum Tag; `tools/release.ps1` prüft Version, CHANGELOG und den CI-Lauf.
- CI auf GitHub nur jetzt (vor dem Release) für genau diesen Commit. Installer über `tools/build-installer.ps1`.
- Push, Tag und Veröffentlichung nur nach ausdrücklichem Wort von Dennis; die Schritte von `release.yml` nie zum Test auslösen.

## 9. Dem Planer überlassen

- Aufteilung in Tasks und Reihenfolge innerhalb der Abschnitte 5, 6 und 4.
- Speicherform von „Senkrecht an Punkt“, Anzeigelänge der Achse, genaue Menüform (Untermenü oder Auswahl im Fenster) nach dem Muster der Ebenen.
- Wie die Ausrichtung in 5.1 bei Profilen aus Flächen bestimmt wird, und ob alte Dateien einen Merker brauchen.
- Ob der Kern windschiefe Drehungen (5.2) schon kann; sonst Ablehnung mit Meldung.
