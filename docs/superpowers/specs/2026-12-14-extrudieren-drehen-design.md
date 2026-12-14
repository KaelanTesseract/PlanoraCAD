# Teilprojekt 5: Extrudieren und Drehen komplett – Entwurf

Stand: 2026-12-14. Gehört zur Beta-Roadmap (Vault: `Projekte/PlanoraCAD/2026-12-14 Nächster Schritt nach TP10 und Beta-Roadmap.md`, Punkt 1) und zu TP 5 der Gegenüberstellung mit Fusion.

## 1. Absicht

Extrudieren und Drehen sind die Werkzeuge, mit denen man beim 3D-Druck fast jedes Teil baut. Heute kann PlanoraCAD nur „Profil um eine Höhe hochziehen“ und „Profil, das an der Achse liegt, einmal ganz herumdrehen“. Verbinden und Ausschneiden sind ein eigener Schritt. Damit lässt sich kein Teil so bauen wie in Fusion: Loch ausschneiden, Platte symmetrisch hochziehen, Nut bis zu einer Fläche, halber Drehkörper, Ring aus einem Kreis.

Ziel: Beide Befehle verhalten sich wie in Fusion (Maßstab: offizielle Fusion-Hilfe, Abschnitt 9). Das ist Voraussetzung für die Beta und für TP 11 (Bohrung), TP 12 (Muster), TP 13 (Direkt ändern).

## 2. Ziele, Nicht-Ziele, Fehlschläge

**Ziele**
- Extrudieren: Typ (Extrusion, Dünne Extrusion), Profile (Skizzenprofile, ebene Körperflächen), Start (Profilebene, Versatz, Objekt), Richtung (Eine Seite, Zwei Seiten, Symmetrisch mit Halbe/Gesamte Länge), Grenztyp (Abstand, Auf Objekt, Alle), Konuswinkel, Wandstärke und Wandposition, Operation, Objekte zum Ausschneiden.
- Drehen: Profil (Skizzenprofile, ebene Flächen), Achse (Skizzenlinie, Körperkante, Konstruktionsachse, Ursprungsachse, zylindrische Fläche), Projektionsachse, Grenztyp (Teilweise, Auf Objekt, Vollständig), Richtung (Eine Seite, Zwei Seiten, Symmetrisch), Operation, Objekte zum Ausschneiden. Profile mit Löchern und Profile, die die Achse nicht berühren.
- Ein Befehl = ein Schritt in der Zeitleiste, auch mit Operation (Entscheidung Dennis, 2026-12-14: Weg 1). Doppelklick öffnet denselben Dialog, alles ist nachträglich änderbar, auch Operation und beteiligte Körper.
- Griffe im Ansichtsfenster: Abstandspfeil(e) für Extrudieren, Winkelgriff für Drehen; Vorschau live.
- Formeln/Parameter in allen Zahlenfeldern (wie heute Höhe und Verjüngung).

**Nicht-Ziele (mit Meldung bzw. Vermerk in offene-punkte.md)**
- Operation „Neue Komponente“: kommt mit TP 17. Der Eintrag erscheint nicht.
- Flächen extrudieren (offene Flächenkörper): kommt mit TP 24.
- Drücken/Ziehen (Q): TP 13.
- Kernel-Raumkurven (gekreuzte Zylinder): TP 6. Ein Ausschnitt, der so einen Schnitt bräuchte, scheitert mit der heutigen benannten Meldung.

**Fehlschläge, auch wenn es technisch läuft**
- Alte Dateien rechnen anders oder werden nicht mehr bytegleich geschrieben.
- Ein Ausschnitt liefert still einen falschen Körper (lieber benannt ablehnen).
- Zwei Schritte in der Zeitleiste für einen Befehl.
- Verhalten weicht ohne Begründung von Fusion ab.

## 3. Aufteilung

Zwei Teilprojekte, je eigener Plan, Handtest und Merge:

- **5a Extrudieren** (ohne Kernel-Neuland): Abschnitte 4, 6, 7, 8.
- **5b Drehen** (mit Kernel-Arbeit): Abschnitte 5, 6, 7, 8. Beginnt nach dem Merge von 5a und nutzt dessen Operation, Objektliste und Griffe.

## 4. Extrudieren (5a)

### 4.1 Dialog
Reihenfolge der Felder und Namen wie die deutsche/englische Fusion-Hilfe (Abschnitt 9): Typ · Profile · Tangentenkette (nur Dünn) · Start (+ Versatz bzw. Objekt) · Richtung (+ Messung bei Symmetrisch) · Grenztyp (+ Abstand bzw. Objekt/Dehnen/Versatz bzw. Umkehren) · Konuswinkel · Wandstärke, Wandposition (nur Dünn) · Operation · Objekte zum Ausschneiden. Bei „Zwei Seiten“ zwei Gruppen „Seite 1“ und „Seite 2“, jede mit eigenem Grenztyp, Wert und Konuswinkel.

### 4.2 Profile
- Skizzenprofile wie heute (`ProfileSel::Refs`, auch Text und Profile mit Löchern); Wahl der ganzen Skizze im Browser/in der Zeitleiste nimmt alle Profile.
- Neu: ebene Körperflächen als Profil. Gespeichert als stabiler Flächenverweis (`FaceRef`, wie Skizze auf Fläche). Verliert der Verweis seine Fläche, ist das ein Fehler am Feature (kein schwacher Bezug, denn ohne Profil gibt es keinen Körper).
- Gewählte Profile müssen in einer Ebene liegen, sonst Meldung.
- Dünne Extrusion nimmt auch offene Kurvenzüge; die Wand entsteht durch Versatz der Kurven (Wiederverwendung von `planora-sketch/src/offset.rs`), Wandposition Seite 1 / Seite 2 / Mittelpunkt.

### 4.3 Start
- Profilebene (Vorgabe), Versatz (Abstand entlang der Normalen, auch negativ), Objekt (Konstruktionsebene oder ebene Fläche; das Profil wird entlang der Extrusionsrichtung darauf verschoben). Ein gekrümmtes Startobjekt wird benannt abgelehnt (Vermerk, Fusion kann es).

### 4.4 Grenztyp
- **Abstand**: negativer Wert kehrt die Richtung um (Fusion-Verhalten, im Handtest gegen Fusion prüfen).
- **Auf Objekt**: Ziel Konstruktionsebene, Fläche, Körper oder Eckpunkt; Versatz zum Ziel; „Dehnen“ Zur ausgewählten Fläche / Zu angrenzenden Flächen bzw. Zu Körper / Durch Körper. In 5a gerechnet: Konstruktionsebene, ebene Fläche und Eckpunkt. Die Extrusion endet auf der Ebene durch das Ziel (gilt auch schräg zur Richtung: Endfläche liegt dann in der Zielebene, wenn der Kernel das ohne `boolean/**`-Änderung schafft, sonst benannt abgelehnt). „Dehnen“ wird gespeichert; bei ebenen Zielen rechnen „Zur ausgewählten Fläche“ und „Zu angrenzenden Flächen“ in 5a gleich (Ebene unbegrenzt) → Vermerk. Ziel Körper („Zu Körper“/„Durch Körper“) und gekrümmte Flächen: benannte Ablehnung in 5a, Vermerk, nach TP 6. Ziel parallel zur Richtung oder hinter dem Start → Meldung.
- **Alle**: durch alle sichtbaren Körper; Länge = Ausdehnung der Begrenzungsbox aller sichtbaren Körper plus Zuschlag, Umkehren per Schalter.
- Symmetrisch: „Halbe Länge“ = Wert je Seite, „Gesamte Länge“ = Wert über beide Seiten (Fusion).

### 4.5 Konuswinkel
Wie heute (`extrude_tapered`), je Seite getrennt. Zwei Seiten mit verschiedenem Konus: zwei Teilkörper, an der Profilebene zusammengefügt; geht das nicht ohne `boolean/**`-Änderung, benannte Ablehnung. Konus + Auf Objekt/Alle: Länge wie oben, Winkel gilt über die ganze Länge.

## 5. Drehen (5b)

- **Achse**: Skizzenlinie (heute), dazu Körperkante (gerade), Konstruktionsachse, Ursprungsachse, Achse einer zylindrischen Fläche. „Projektionsachse“ an: Achse auf die Profilebene projizieren; aus: Achse bleibt im Raum, muss dann in der Profilebene liegen, sonst Meldung.
- **Grenztyp**: Teilweise (Winkel, auch negativ = andere Richtung), Auf Objekt (Ebene, ebene Fläche, Eckpunkt; Winkel bis dorthin), Vollständig (360°).
- **Richtung**: Eine Seite, Zwei Seiten (je Seite eigener Winkel bzw. Ziel), Symmetrisch (nicht bei Auf Objekt, wie Fusion).
- **Kernel** (`revolve.rs`, `revolve_chain.rs`):
  - Teilwinkel: zwei ebene Stirnflächen am Anfang und Ende.
  - Profile, die die Achse nicht berühren (Ring, Rohr): Drehflächen ohne Pol (Zylinder, Kegelstumpf, Torus, Freiform-Drehfläche), bei 360° als nahtlose Bänder wie beim STEP-Import (Torusbänder ohne Naht).
  - Profile mit Löchern.
  - Profil kreuzt die Achse → Meldung (selbstdurchdringend).
  - Die Plug-in-Bauanleitung (`planora-compound`, heute Teilwinkel „unsupported“) bekommt die neuen Möglichkeiten automatisch über denselben Kernel-Aufruf.

## 6. Operation und beteiligte Körper (5a, von 5b genutzt)

- Operationen: Verbinden, Ausschneiden, Schnittmenge, Neuer Körper.
- **Vorschlag beim Öffnen** (Fusion-Verhalten aus der Praxis, nicht in der Hilfe; im Handtest gegen Fusion prüfen): kein Körper berührt → Neuer Körper; Profil auf einer Körperfläche und Richtung aus dem Körper heraus → Verbinden; in den Körper hinein → Ausschneiden. Wechselt beim Ziehen des Pfeils, solange der Nutzer die Operation nicht selbst gewählt hat.
- **Objekte zum Ausschneiden**: Liste der sichtbaren Körper, die das Werkzeug berührt, Häkchen je Körper, Vorgabe alle. Beim Bearbeiten: „Automatisch auswählen“ (neu nach Sichtbarkeit) oder „Anz. Körper“ (die gespeicherten behalten), wie Fusion.
- **Im Modell**: `FeatureKind::Extrude`/`Revolve` bekommen `op` und `participants: Vec<BodyRef>`. `consumed_bodies()` liefert bei Verbinden/Ausschneiden/Schnittmenge die beteiligten Körper; das Ergebnis ersetzt sie (wie `Boolean` und `Verrunden`), damit Sichtbarkeit, Körperspitzen und die Rückrollstellen der Verlaufsleiste ohne Sonderweg funktionieren. Bei Verbinden mit mehreren Körpern entsteht ein Körper; bei Ausschneiden bleibt je Körper ein Ergebnis.
- Zerfällt ein Körper beim Ausschneiden in getrennte Teile, entstehen getrennte Körper (Fusion). Ob der Kernel das heute in einer `Solid` mit mehreren Schalen liefert, klärt der Plan.
- Neuberechnung: Volumenprüfung wie bei `Boolean` (`check_volume`), Freiform-Fehlertexte wie `boolean_error`.

### 6.1 Festlegungen nach der Prüfung des Entwurfs (Claudes Entscheidungen, 2026-12-14)

- **„Sichtbar“** heißt im Modell: an dieser Stelle der Zeitleiste vorhanden und nicht verbraucht. Das Auge im Baum wirkt nur auf die Vorauswahl im Dialog beim Anlegen (ausgeblendete Körper sind nicht angehakt, wie Fusion). Die Geometrie hängt nie vom Auge ab, denn das Auge wird nicht gespeichert. Abweichung von Fusion („Automatisch auswählen“ rechnet dort nach aktueller Sichtbarkeit) → Vermerk in offene-punkte.md.
- **Beteiligte Körper im Modell**: `participants: Participants` mit `Auto` (bei jeder Neuberechnung alle vorhandenen Körper, die das Werkzeug berührt) und `Fixed(Vec<BodyRef>)`. Nach dem Anlegen steht `Fixed` mit der angehakten Liste; „Automatisch auswählen“ im Bearbeiten-Dialog schaltet auf `Auto`. Beides gehört ins Dateiformat 35.
- **Ergebnis-Reihenfolge und Namen**: Bei Neuer Körper wie heute ein Körper je Profilgruppe. Bei Verbinden/Ausschneiden/Schnittmenge ist Ergebnis `i` der `i`-te beteiligte Körper (Reihenfolge der Liste bzw. bei `Auto` Reihenfolge der Zeitleiste); zerfällt ein Körper in Teile, kommt das größte Teil an seinen Platz, die übrigen hinten an. Jedes Ergebnis behält Kennung und Namen des beteiligten Körpers (`body_key`/`naming_origin` folgen wie bei `Boolean` dem Ziel), wie Fusion.
- **Spätere Bezüge bei geänderter Operation oder Liste**: Beim Übernehmen der Änderung hängt die App spätere Körper-, Flächen- und Kantenverweise über die Körperkennung (`body_key`) um. Was sich nicht eindeutig umhängen lässt, wird Fehler am späteren Feature mit Meldung (nie still ein anderer Körper). Der Dialog nennt vor dem Übernehmen, wie viele spätere Schritte betroffen sind.
- **Beteiligter Körper passt nicht mehr**: Ist er verbraucht oder gelöscht → Fehler am Feature (wie `Boolean`, `BodyNotFound`). Berührt das Werkzeug ihn nicht mehr → Körper bleibt unverändert, Warnung am Feature; `check_volume` gilt nur für Körper mit echtem Schnitt. Berührt es keinen Körper, bei Ausschneiden/Schnittmenge → Fehler mit Meldung.
- **Harte Bezüge**: Profilfläche, Start-Objekt, Ziel bei „Auf Objekt“, Drehachse aus Kante/Fläche/Konstruktionsachse und Körper in `Fixed` stehen in `dependencies()` (wie die Skizzenebene). Fehlen sie, ist das ein Fehler am Feature. „Alle“ und `Auto` nehmen die an dieser Stelle vorhandenen Körper und sind keine gespeicherten Bezüge.
- **Grenze von 5a beim Kernel**: Keine Änderung unter `kernel/src/boolean/**` und an den geschützten Netz-Pfaden. Erlaubt sind kleine Hilfen außerhalb davon (z. B. Körper nach Schalen in getrennte Körper zerlegen, Länge bis Ebene). Was mehr braucht, wird benannt abgelehnt und kommt in offene-punkte.md (Ziel: nach TP 6).

## 7. Bedienung

- Taste E (Extrudieren, besteht); Drehen bekommt eine Zeile in der Tastentabelle ohne Vorgabetaste (Fusion hat keine offizielle), belegbar in den Einstellungen.
- Befehl „Boolesche Operation“ bleibt und heißt künftig wie Fusion „Kombinieren“ (Namensänderung nur in den Texten; Feature-Art unverändert).
- Griffe: Pfeil je Seite (ziehen ändert Abstand, Zahl am Zeiger), Winkelgriff für Konus und Drehwinkel. Abbruch (Esc, Rechtsklick) hinterlässt nichts; ein Befehl = ein Rückgängig-Schritt.
- Dialog im Graphit-Stil, `.dock_key`, Texte über `tr!` in de/en.

## 8. Daten und Prüfung

- Dateiformat 35, nur wenn ein Extrude/Revolve neue Felder vom Vorgabewert abweichend nutzt; alte Dokumente bleiben bytegleich (Golden-Dateien).
- Alte `Extrude`/`Revolve` = Neuer Körper, Eine Seite, Abstand bzw. Vollständig.
- Tests: Kernel-Proben je Grenztyp und Operation, Volumen gegen Handrechnung, Golden-Dateien, App-Tests mit echten Tasten, Formeln je Feld, Mutationsproben wie bisher. Vergleichswerte gegen Fusion über STEP-Proben im Handtest.
- Voller Lauf `tools/pruefung.ps1` Windows + Linux vor jedem Merge.

## 9. Quellen

Fusion-Hilfe (abgerufen 2026-12-14): SLD-REF-EXTRUDE, SLD-EXTRUDE-SOLID, GUID-D74BB28A-9570-43AD-97A4-E094021C036B (Drehen), SLD-REVOLVE-SOLID, deutsche Fassungen unter `cloudhelp/DEU/Fusion-Model/files/`; Tastenkürzel GUID-F0491540-0324-470A-B651-2238D0EFAC30. Nicht in der Hilfe belegt und deshalb im Handtest gegen Fusion zu prüfen: Vorgabewerte, automatischer Operationsvorschlag, negative Abstände, Konus je Seite, Lage von Seite 2 bei Dünn, Profil kreuzt Achse.

## 10. Dem Planer überlassen
- Zerlegung in Tasks und Reihenfolge innerhalb von 5a und 5b.
- Ob die Extrusionslänge bei „Alle“ und „Auf Objekt“ zentral im Feature oder im Kernel berechnet wird.
- Darstellung der Objektliste im Dialog (bei vielen Körpern scrollbar).
