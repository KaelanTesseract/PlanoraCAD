# TP 11: Bohrung und Gewinde wie Fusion – Entwurf

Stand: 2026-12-24 (nach dem Handtest mit Fusion). Zweig `feature/tp11-bohrung`, von master `756d6069`. **Von Dennis freigegeben am 2026-12-23** (eigene Tabellen, drei Etappen).

## 1. Worum es geht

Löcher entstehen in PlanoraCAD heute über Skizze und Extrusion. Senkungen brauchen mehrere
Schritte, Gewinde fehlen ganz. Fusion hat dafür zwei Befehle: „Bohrung“ (H) und „Gewinde“. Beide
sollen sich hier genauso verhalten. Der Platz „Bohrung“ im Markierungsmenü ist seit TP 8 da, aber grau.

Grundlage ist eine Messung in Fusion 2707.1.23 vom 2026-12-23 (§3). Was dort nicht zu messen war,
war mit **[Abgleich]** markiert. Der Handtest vom 24.12.2026 hat diese Stellen geprüft; die Messwerte sind
hier eingearbeitet. Was danach noch ungemessen ist, steht als „nicht gemessen“ da und in
`offene-punkte.md`, Abschnitt „Handtest mit Fusion am 24.12.2026“.

## 2. Ziele, Nicht-Ziele, Anti-Ziele

**Ziele**
- „Bohrung“ mit allen Platzierungen, Bohrungstypen, Gewindetypen und Ausdehnungen.
- „Gewinde“ an zylindrischen Flächen, kosmetisch und später modelliert.
- Eigene Gewindebibliothek, metrisch und Zoll, durch den Nutzer erweiterbar.
- H belegt und änderbar, Platz im Markierungsmenü und in der Befehlsbox (S) aktiv.

**Nicht-Ziele**
- Bohrungsnotiz und Bohrungstabelle in der Zeichnung (TP 21), Verbindungselemente (TP 19).
- Fusions Nebennormen: ACME, Trapez, Holz-, Blech- und Kunststoffgewinde, GOST, GB, JIS. Sie kommen
  in `offene-punkte.md`; die erweiterbare Bibliothek deckt Einzelfälle ab.
- Kegelige Gewinde am Bolzen und modellierte kegelige Gewinde: Beides kann Fusion auch nicht.

**Anti-Ziele**
- Keine Tabellen, Texte oder Dateien aus Fusion im Repo. Messwerte dienen nur dem Vergleich.
- Kein modelliertes Gewinde, das spätere Schnitte am Körper unbemerkt unmöglich macht.

## 3. Was Fusion tut (gemessen)

**Bohrung**
- **Tiefe** zählt von der Skizzen- bzw. Platzierungsebene bis zur Schulter. Die Spitze kommt dazu:
  Ø 10, Tiefe 20, 118° reicht bis 23,004. „Bis“ endet bei einem Punkt und bei einer Ebene senkrecht zur Bohrachse ebenso
  mit der Schulter am Ziel. Sonst ist die Zielfläche selbst der Boden, ohne Spitze (gemessen am
  24.12.2026).
- Eine Spitze, die über den Boden hinausragt, öffnet das Loch dort. „Flach“ ist 180°.
- **Zylindrische Senkung:** Tiefe ab der Platzierungsebene. Die Bohrtiefe schließt die Senkung ein.
  Bohrtiefe kleiner als Senktiefe ist ein Fehler.
- **Konische Senkung:** Durchmesser an der Platzierungsebene. Bohrtiefe kleiner als Senktiefe ist
  erlaubt; dann sitzt die Spitze direkt unter dem Kegel.
- **„Alle“** geht von der Ebene in Bohrrichtung, nicht nach hinten.
- Liegt die Ebene über dem Körper, zählen Tiefe und Senkung trotzdem ab der Ebene.
- **Mehrere Punkte** sind ein Feature. Punkte neben dem Körper stören nicht, solange einer trifft.
  Trifft keiner: „Kein Zielkörper zum Schneiden gefunden“. Geschnitten werden alle getroffenen
  sichtbaren Körper.
- **Gewindebohrung:** Der Durchmesser kommt aus dem Gewinde, das Feld Durchmesser zählt nicht. M10x1,5
  6H ergibt Ø 8,526, die Mitte des Toleranzfelds am Kern.
- **Gewindelänge** zählt ab der Platzierungsebene, der **Versatz** ab dem Boden der Senkung. Länge 15,
  Versatz 5 und Senktiefe 6 ergibt Gewinde von 11 bis 15 unter der Ebene.
- Gewindelänge über die Bohrtiefe hinaus ist ein Fehler („Gewindetiefe überschreitet Bohrungstiefe“).
- **Kegelig (NPT, Rc):** immer kosmetisch. Kegel mit 1,7899° halbem Winkel, am Eintritt (bei Senkung an
  deren Boden) mit dem größeren Durchmesser, nach der nutzbaren Länge weiter als Zylinder mit
  Kernlochdurchmesser. Im Fenster geht das nur bei Einfach und Konisch, bei zylindrischer Senkung ist es
  gesperrt (gemessen am 24.12.2026).

**Gewinde**
- Auch ein **kosmetisches** Gewinde ändert den Zylinder: außen auf den mittleren Außendurchmesser
  (M10x1,5 6g: 9,850), innen auf den mittleren Kerndurchmesser (8,526). Das gilt für die ganze Fläche,
  auch wenn das Gewinde nur einen Teil bedeckt, und auch bei weit abweichendem Durchmesser (12 → 9,85).
- **Modelliert** ist ein Trapezprofil mit ebenen Flanken (60°), zylindrischem Grund und zylindrischer
  Spitze, ohne Auslauf und ohne Rundung. An den Enden steht das Profil gerade abgeschnitten.
- Länge und Versatz zählen hier beide ab dem gewählten Ende; Länge 10, Versatz 5 sind 10 mm Gewinde.
  Länge über die Fläche hinaus ist ein Fehler.
- **Größenvorschlag:** außen die nächste Größe zum Durchmesser. Innen ergibt 8,5 M8x1,25 und 9,9 bis
  10,3 M10; der Befehl „Gewinde“ vergleicht also mit dem Nenn- und nicht mit dem Kerndurchmesser. Im
  Fenster „Bohrung“ zählt dagegen der Kerndurchmesser (gemessen am 24.12.2026): Ø 10 ergibt M12, Ø 20
  M22.

**Gewinde, Nachmessung am 25.12.2026** (Schnittstelle, Fusion 2707.1.23; Zylinder Ø 10 × 30, M10x1,5 6g)
- **Fase und Rundung am Rand wandern mit** und behalten ihr Maß: Ø 10 mit Fase 1 × 45° → V 2271,614 mm³,
  Kegel 45° von z 29 bis 30; Ø 12 mit derselben Fase genauso. Ø 12 mit Fase 3 × 45° → 2175,062. Rundung R 1 an
  Ø 10 und an Ø 12 → 2279,699.
- Mehrere Flächen in einem Schritt bekommen alle dasselbe Maß (Ø 10 und Ø 12 → beide 9,850).
- Außen- und Innenfläche zusammen, Ebene oder Kegel: Fehler.
- Ein zweites Gewinde auf derselben Fläche ist erlaubt, das spätere bestimmt das Maß (M10, dann M8x1,25 →
  7,866; Loch 6H M10, dann M12x1,75 → 10,2735). Zwei Teilgewinde M10 an beiden Enden gehen ebenso.
- Halbe Zylinder gehen (halbes Loch Ø 9 → 8,526). Passt das Maß schon (Ø 9,85), bleibt der Körper gleich.
- Der Schaft darf größer werden als der Kopf daneben (Ø 10 auf Kopf Ø 20, M24x3 → 23,7645, V 16448,235).
- Länge plus Versatz genau gleich der Fläche geht, darüber ist ein Fehler. Wird der Bolzen später zu kurz,
  steht der Fehler am Schritt und der Zylinder behält Ø 10; wird er wieder länger, ist alles heil.
- Länge 0 geht: Der Zylinder ändert sich, ohne Gewindelinie. Negative Länge und negativer Versatz: Fehler.
- **Glatt anschließende Nachbarn wandern mit, nichts wird abgelehnt.** Langloch 25 × 9 in 40 × 30 × 30, nur ein Ende
  gewählt, 6H → beide Enden Ø 8,526, Ebenen rücken nach, V 30194,739 (mit beiden Enden gewählt gleich). Langbolzen
  26 × 10 × 30, ein Ende, 6g → 25,85 × 9,85, V 7014,039. Rundung R 5 an einer Kante eines Quaders 20 × 20 × 30, 6g →
  Ø 9,85, die beiden anschließenden Seiten rücken nach (19,925 × 19,925), V 11754,010.
- **Gestufter Bolzen** (Ø 12 × 10, darauf Ø 10 × 20), beide Flächen, M10: verschmilzt zu einem Zylinder Ø 9,85 × 30 mit
  einer Linie. Teillänge 5 ab `Low` → eine Linie z 0 bis 5. Teillänge 15 → Fehler: Länge plus Versatz muss auf
  **jede gewählte Fläche des Körpers vor dem Schritt** passen (hier 10).
- Nicht gemessen: welches Ende bei Teillänge die Vorgabe ist (nur im Fenster zu sehen).

**Dialoge (Vorgaben)**
- Bohrung: Platzierung „An Punkt (einzelne Bohrung)“ / „Aus Skizze (mehrere Bohrungen)“; ein
  vorgewählter Skizzenpunkt stellt auf „Aus Skizze“. Grenzen „Abstand“ / „Bis“ / „Alle“, „Richtung
  umkehren“. Bohrungstyp „Einfach“ / „Zylindrische Senkung“ / „Konische Senkung“. Gewindetyp „Einfach“ /
  „Durchgang“ / „Gewinde“ / „Gewinde mit Verjüngung“. Bohrungspunkt „Flach“ / „Winkel“ (Vorgabe
  Winkel, 118°). Tiefe, Durchmesser. Liste der Körper mit Haken.
- Gewinde: Flächen, Modelliert (aus), Volle Länge (an), Gewindebibliothek, Gewindetyp (metrisches
  ISO-Profil), Größe, Bezeichnung, Klasse (6g/6H), Richtung (Rechts), Größe speichern (aus).

**Fenster „Bohrung“ (gemessen am 24.12.2026)**
- „Bis“ zeigt keinen Versatz, „Alle“ weder Bohrungspunkt noch Winkel. „Richtung umkehren“ steht in Fusion
  auch bei „Bis“, dreht dort aber nur vom Ziel weg („Kein Zielkörper“). Wir lassen es dort weg.
- Steht die Grenze schon auf „Bis“, setzt der erste Klick die Bohrung, erst der nächste das Ziel.
  Bei „Aus Skizze“ sind mehrere Punkte möglich; dort wählt man das Feld „Ziel“ selbst (nicht mit Fusion verglichen).
- Ein Klick auf einen Skizzenpunkt stellt selbst auf „Aus Skizze“ um.
- „Durchgang“ beginnt mit der kleinsten Größe. Durchmesser und Senkmaße sind grau, die Schraube wechselt mit
  der Senkung.
- „Gewinde“ beginnt mit voller Länge. Die Startmaße der zylindrischen Senkung sind bei Ø 10: Ø 11, 1 mm tief.
- Tiefe und Durchmesser hängen beim ersten Mal vom Ausschnitt ab, danach gelten die zuletzt benutzten Werte
  über Dokumente hinweg.
- Bezugskanten zeigen den Abstand mit drei Stellen. Esc bei offener Auswahlliste schließt nur die Liste.
- Einzelne Punkte fertiger Skizzen bleiben sichtbar.

## 4. Ansätze

**Gewindetabellen**
- **A, empfohlen:** Größenlisten und Normformeln selbst erfassen. Ein Vergleich für M3, M6, M10, M10x1
  und M20 (6H, 6g, 4g6g) traf Fusion am Bolzen auf höchstens 0,003 mm und innen auf höchstens
  0,006 mm; einzige Ausnahme war der Kern von M20 (0,013 mm). Die Reste sind Rundungen der Norm, eine
  kleine Tabelle der Toleranzwerte je Steigung räumt sie aus.
  Stichprobe am 25.12.2026 (M3, M8, M10, M12, M16, M20): D1 und D2/d2 des Grundprofils werden wie in der Norm auf
  0,001 mm gerundet, erst danach kommen Abmaß und halbe Toleranz dazu (M10 6H 8,526; M12 6H 10,2735; M20 6H 17,519).
  So trifft die Rechnung Fusion an Kern innen und Flanke auf 0,0001 mm.
- B: FreeCADs Tabelle (LGPL-2.1+). Enthält sichtbare Fehler und bringt fremde Lizenz ins Repo.
- C: Aus Fusion auslesen. Ausgeschlossen (Autodesk-Material).

**Modellierte Gewinde**
- **A, empfohlen:** eigene Etappe am Schluss. Ein Versuch am heutigen Kernel zeigt, dass kurze Gewinde
  gehen, lange Außengewinde an der Rechengrenze scheitern und spätere Schnitte am Gewinde fast immer
  abgelehnt werden (13 von 14). Das ist Kernel-Arbeit, und dort arbeitet gerade TP 13.
- B: als eigenes Teilprojekt nach TP 11.
- C: sofort mit den Grenzen des Kernels. Abgelehnt: unzuverlässig.

**Bohrkörper**
- **A, gewählt:** je Punkt ein Drehkörper aus einem Profil (`revolve`), dann vom Körper abziehen. Nur
  Ebenen, Zylinder und Kegel, also der schnelle, erprobte Weg des Kernels.
- B: mehrere Zylinder nacheinander. Mehr Schnitte, mehr Berührflächen, langsamer.

## 5. Etappen

| Etappe | Inhalt | Danach möglich |
|---|---|---|
| 1 | Bohrung mit allem aus §6, Bibliothek, Gewindebohrungen kosmetisch, H und Menüs | alle Löcher |
| 2 | Befehl „Gewinde“ kosmetisch, eigene Bibliothekseinträge | Bolzen, vorhandene Löcher |
| 3 | „Modelliert“ in beiden Befehlen, mit Kernel-Arbeit | 3D-Druck von Gewinden |

Bis Etappe 3 steht „Modelliert“ grau da und nennt den Grund. Jede Etappe bekommt einen eigenen Plan.

## 6. Etappe 1: Bohrung

**Feature.** Neu `FeatureKind::Hole` mit eigener Datei `hole.rs`:
- Platzierung: *an Punkt* (Fläche oder Ebene, Punkt, bis zu zwei Bezugskanten mit Abstand) oder *aus
  Skizze* (Liste von Skizzenpunkten, auch aus mehreren Skizzen, sofern ihre Ebenen parallel sind).
- „An Punkt“ rastet auf Mitten runder Kanten, Kantenmitten und Ecken ein und **speichert das als
  Bezug**: Wandert die Kante, wandert die Bohrung mit. Ein freier Punkt wird in Koordinaten der
  Platzierungsebene gespeichert. Mit Bezugskanten zählen die Abstände, der Punkt legt nur die Seite fest.
- Ist noch keine Fläche gewählt, stellt ein Klick auf einen Skizzenpunkt auf „Aus Skizze“ und wählt nur
  ihn. Ist dort noch kein Punkt gewählt, stellt ein Klick auf eine Körperfläche auf „An Punkt“, eine
  Ebene nicht. Mit gewählter Fläche ist der Skizzenpunkt ein Punktbezug.
- Ein Klick auf einen neuen Punkt derselben Fläche misst die Abstände zu den Bezugskanten positiv neu;
  die Seite ist die des Klicks. Gemessene Abstände, mit dem Griff gezogene Maße und das übernommene
  Kernmaß werden in der Anzeigeeinheit auf mindestens 0,001 mm genau gerundet (Nachkommastellen: mm 3, cm
  4, Zoll 5, m 6). Gespeichert wird der gezeigte Wert.
- Typ, Gewindetyp, Spitze, Ausdehnung (Abstand, Bis ohne Versatz, Alle), Richtung umkehren, Teilnehmer.
  „Richtung umkehren“ fehlt bei „Bis“, Bohrungspunkt und Winkel der Spitze fehlen bei „Alle“.
- Startmaße der Senkung bei „Einfach“ und Gewinden: Durchmesser 1,1 × Bohrung, zylindrisch 1 mm tief,
  konisch 90°. Solange niemand den Senkdurchmesser anfasst, folgt er der Bohrung, auch bei einer anderen
  Gewindegröße. Maße aus einer Datei und zuletzt benutzte bleiben stehen.
  Bis 1 mm Bohrungstiefe ist die unberührte Senktiefe die halbe Tiefe, die unberührte Gewindelänge ist
  höchstens die Bohrungstiefe, und die unberührte Bohrungstiefe weicht einer Senkung aus der Norm aus:
  Startmaße ergeben immer eine gültige Bohrung.
- Die Datentypen `Extent`, `ExtentTarget` und `Participants` kommen aus dem Extrudieren. Die Länge
  rechnet die Bohrung selbst. Ist das Ziel ein Punkt oder eine Ebene senkrecht zur Bohrachse, liegt
  dort die Schulter, und die Spitze geht darüber hinaus. An jeder anderen Fläche endet das Bohrloch
  genau an ihr: Der Boden folgt der Fläche, eine Spitze gibt es nicht. Die Senkung wird nie gekürzt;
  liegt das Ziel ganz über ihrem Boden, bleibt nur sie. Ebene Ziele gelten unbegrenzt, runde
  (Zylinder, Kegel, Kugel) nur so weit, wie es die Fläche am Körper gibt (gemessen am 24.12.2026: neben
  dem Ende eines Zylinders „Kein Zielkörper“). Trifft die Achse die Fläche nicht oder trifft nicht der
  ganze Querschnitt, ist das ein Fehler mit Grund. „Richtung umkehren“ wirkt bei „Bis“
  nicht, „Form anpassen“ gibt es nicht (wie Fusion mit der Vorgabe „aus“).
- Ziele für „Bis“: Flächen, Ebenen, Ecken und Konstruktionspunkte. Liegt das Ziel hinter der Ebene,
  dreht die Bohrung um, wie das Extrudieren heute (nicht gemessen).
- Körper: Das Fenster hakt die sichtbaren getroffenen Körper an. Würde dabei ein ausgeblendeter Körper
  mitgetroffen, wird die Auswahl als feste Liste gespeichert, sonst als `Auto`. Späteres Ein- und
  Ausblenden ändert die Bohrung nicht.
- Gewinde in der Bohrung: „Volle Länge“ oder Länge und Versatz. Geprüft wird gegen die tatsächliche
  Tiefe, bei „Bis“ bis zum Ziel (schräges oder rundes Ziel: bis zu seiner flachsten Stelle), bei „Alle“ bis zum letzten Austritt. Vorgabe: volle
  Länge; ohne sie beginnt das Feld Länge mit 10 mm.
- Jeder Wechsel von „Einfach“ zu einem Gewinde schlägt die Größe mit dem nächsten Kerndurchmesser vor.
  Zurück auf „Einfach“ wird der Kerndurchmesser der Durchmesser.
- Alle Maße sind Ausdrücke wie sonst auch, mit Parametern.

**Bezüge.** Skizzen, Fläche, Bezugskanten und eingerastete Punkte sind harte Bezüge wie beim
Extrudieren. Wird eine Skizze gelöscht, geht die Bohrung mit, auch wenn sie noch Punkte aus einer
anderen Skizze hat. Verschwindet nur einer von mehreren Punkten, bleibt der Rest stehen und das Feature
warnt.

**Rechnen.** Profil je Bohrung in `hole_profile.rs` (reine Funktion, ohne Kernel prüfbar), Drehkörper,
Differenz mit jedem Teilnehmer. Trifft kein Punkt, ist das ein Fehler. Flächen bekommen feste Namen
(Wand, Senkung, Senkboden, Spitze, Verjüngung, je Punkt), damit spätere Bezüge halten.

**Kosmetisches Gewinde.** Das Feature merkt sich Gewindedaten je Wand. Die Ansicht zeichnet darauf eine
Schraubenlinie mit der echten Steigung im Gewindebereich, ein- und ausblendbar unter
„Objektsichtbarkeit“. Der Körper selbst behält die glatte Wand. STEP und STL enthalten das Gewinde nicht.

**Durchgang.** Durchmesser nach ISO 273 (fein, mittel, grob) für metrische und nach ASME B18.2.8 für
Zoll-Schrauben. Zur Wahl stehen Zylinderschraube ISO 4762, Senkschraube ISO 10642, Sechskantschraube
ISO 4017 und die entsprechenden ASME-Schrauben. Zur zylindrischen Senkung passen alle außer der
Senkschraube (Vorgabe Zylinderschraube), zur konischen nur die Senkschraube; passt die Schraube nach dem
Umschalten nicht mehr, gilt die Vorgabe. Jede Norm beginnt mit ihrer kleinsten Größe und behält danach
ihre Wahl. Durchmesser und Senkmaße sind grau und zeigen die Normmaße nach DIN 974 (zylindrisch) und
ISO 15065 (konisch), einen Durchmessergriff gibt es nicht. Bei Sechskantschrauben ISO 4017 gelten die in
Fusion abgelesenen Senkmaße (Dennis, 24.12.2026). Fehlt ein Senkmaß, sind die
Senkfelder frei und beginnen mit den Startmaßen der Senkung. Abweichende Maße aus einer Datei bleiben,
bis der Nutzer die Schraube ändert.

**Bedienung.** Fenster `hole_dialog.rs` mit den Feldern aus §3, Vorschau des Schnitts, Griffe für Tiefe
und Durchmesser (nur bei „Einfach“). Enter übernimmt, Esc verwirft alles. Doppelklick in der Zeitleiste öffnet dasselbe
Fenster. Ein Befehl ist ein Rückgängig-Schritt. H startet; ein vorgewählter Skizzenpunkt oder eine
Fläche wird übernommen. Ist H schon belegt, zeigt die Einstellung den Konflikt wie bei anderen Tasten.

**Vorgaben.** Die Maße beginnen mit den zuletzt benutzten Werten: Sie gelten nach OK für alle Tabs bis
zum Programmende, Abbrechen merkt nichts. Beim ersten Mal bekommen Tiefe und Durchmesser denselben Wert
aus dem Ausschnitt: S ist die kleinere sichtbare Kantenlänge der Ansicht in mm in der Entfernung des
Blickziels (ohne die Bereiche unter den Feldern), w = 0,15 · S, gerundet auf die Schrittweite
10^⌊log10(w/2)⌋ (S 121,7 → 18; S 243,4 → 40). Die Regel ist aus zwei Messungen genähert.

**Ansicht.** Einzelne Skizzenpunkte (keine Kurve benutzt sie) fertiger Skizzen sind dauerhaft zu sehen
und sehen aus wie in der offenen Skizze. Körper verdecken sie; Auge und „Punkte anzeigen“ gelten.

## 7. Gewindebibliothek

Neue Datei `thread_library/` im Crate `planora-feature`, rein aus Zahlen und Formeln:
- **ISO metrisch** M1 bis M64, Regel- und Feingewinde, Klassen 6H, 6g, 4g6g.
- **UNC, UNF, UNEF**, Klassen 1A/2A/3A und 1B/2B/3B.
- **G (Rohr, zylindrisch)**, **NPT** und **Rc** (kegelig, nur in Bohrungen).
- Je Eintrag Nenndurchmesser, Steigung und Klasse; Außen-, Flanken- und Kernmaß werden gerechnet und in
  die Mitte des Toleranzfelds gelegt, wie Fusion es tut.

Jede Zahl braucht vor dem Einbau eine öffentliche Quelle, die im Kopf der Datei steht, und einen Test
gegen einen zweiten, unabhängigen Wert. Für die Zollklassen ist die Quelle noch zu belegen; nachgerechnet
ist nur 1/4-20 UNC in 2A und 2B (Flankenmaß auf 0,002 mm). Klassen ohne Beleg bleiben weg und kommen in
`offene-punkte.md`; sie halten Etappe 1 nicht auf.

**Eigene Einträge (Etappe 2)** liegen als lesbare Datei im Einstellungsordner. Das Dokument speichert
die gerechneten Maße mit, damit eine Datei auf jedem Rechner gleich aussieht.

## 8. Etappe 2: Gewinde

Neu `FeatureKind::Thread` in `thread.rs`: Flächen, Bibliothek, Typ, Größe, Bezeichnung, Klasse,
Richtung, volle Länge oder Länge und Versatz ab einem Ende, Größe speichern.
- Der Zylinder wird mit dem Versetzen von Flächen aus TP 13 auf das Maß aus §3 gebracht. Fasen, Rundungen und
  glatt anschließende Nachbarn wandern mit.
- Lässt sich die Fläche nicht auf das Maß bringen (etwa weil sie dabei verschwindet), ist das ein Fehler mit Grund.
- Weicht der Durchmesser um mehr als eine Steigung vom Gewinde ab, warnt das Fenster. Fusion warnt hier
  nicht; das ist eine bewusste Ergänzung, gerechnet wird wie in Fusion.

## 9. Etappe 3: Modellierte Gewinde

Ziel: Länge bis 20 Gänge außen und innen, gültiger und dichter Körper, und spätere Querbohrungen und
ebene Schnitte müssen gehen. Zuerst ein Versuch am Kernel mit klarem Ausgang: Gelingt das nicht mit
vertretbarem Aufwand, entscheidet Dennis neu. Den Entwurf dafür schreibt Etappe 3 selbst.

### 9.1 Entwurf (26.12.2026)

**Gemessen in Fusion** (M10x1,5; außen 6g, innen 6H; ohne Speichern):

- Fusion bringt zuerst die Wand auf das Maß, eine Fase wandert mit. Dann schneidet es die Nut nur auf der
  Länge der Zylinderwand. Die Nut läuft nie in eine Fase, einen Kopf oder den Bohrgrund.
- Ein Ende an einer ebenen Stirn: Die Stirn bekommt den Umriss des Gewindes. Jedes andere Ende (Fase,
  Teillänge): eine ebene Fläche zwischen Grund und Spitze quer zur Achse.
- Der Gang ist immer am unteren Ende der Wand verankert, auch bei Versatz und bei Länge ab dem oberen Ende.
- Außen: Spitze `major`, Grund `minor`. Innen: Spitze `minor`, Grund `major`. Flanken 60° durch
  `pitch_diameter`.
- Querloch und Längsnut vor dem Gewinde gehen, sie schneiden die Gänge durch.
- Teillänge über die Wand hinaus ist ein Fehler. „Modelliert“ ist ab Werk aus, in beiden Befehlen.

| Fall (Ø 10 mm, wenn nicht anders genannt) | Volumen mm³ |
|---|---|
| Bolzen 30 lang, volle Länge, rechts oder links | 1897,398 |
| dasselbe mit Fase 1 mm oben | 1895,960 |
| Bolzen 30 lang, Gewinde 10 lang | 2156,495 |
| Bolzen 20 lang auf Kopf Ø 16 × 5 | 2270,230 |
| Platte 20 × 20 × 20, Loch Ø 8,4 durch | 6663,563 |
| Platte 20 × 20 × 20, Gewindebohrung 12 tief, 118°, Gewinde 10 lang | 7168,983 |
| Bolzen 30 lang, vorher Querloch Ø 3 in der Mitte | 1835,041 |
| Bolzen 30 lang, vorher Nut 2 breit, ab 3,5 mm von der Achse | 1841,165 |

**Wege.** (a) Nut als Boolescher Schnitt: scheitert ab etwa 10 Gängen und bei manchen Größen ganz.
(b) Gewinde nur als Netz: Körper wäre danach nicht mehr bearbeitbar, das ist das Anti-Ziel. (c) **Gewählt:**
Der Umriss quer zur Achse ist überall gleich, nur gedreht. Die Gewindeflächen lassen sich deshalb direkt
aufbauen und anstelle der glatten Wand in den Körper einsetzen, ohne Schnitt.

**Ergebnis des Versuchs:** M3, M10, M24 und M64 mit 20 Gängen gültig und dicht, Volumen auf 0,0001 % genau,
Aufbau unter 1 ms. Ebene Schnitte, schräge Schnitte und Querbohrungen: 90 von 90 Lagen (M3, M10, M24, je
3 Gänge). Wände mit vorhandenem Querloch oder Nut: außen 6 von 6, innen 12 von 12. STEP hin und zurück geht
(M3, M10, M64). Nicht probiert: das Einsetzen selbst, linksgängige Körper, Rundung am Gewindeende.
Voraussetzung: zwei Abschnitte je Gang, deren Grenzen nicht auf runden Bruchteilen der Steigung liegen.
Offen ist nur die Rechenzeit: Längsschnitte brauchen bei 20 Gängen 45 bis 50 Millionen Auswertungen, erlaubt
sind heute 15 Millionen; eine Längsnut braucht mehr als das Doppelte davon. Das löst Aufgabe 3 im Plan.

**Abweichungen von Fusion:** Eine Flanke besteht aus zwei Flächen je Gang statt aus einer; die Nähte werden
nicht gezeichnet. Höchstens 200 Gänge je Wand, darüber ein Fehler mit Grund. Der Startwinkel des Gangs folgt
Fusion (Messung T-D5). Kegelige Gewinde gibt es nicht modelliert, wie in Fusion.
An Wänden mit Querloch oder Nut rückt der Kernel die Wand für den Schnitt weg. Eine zur Wand hin gerundete Kante
und eine geteilte ebene Fläche an der Wand gehen deshalb nur, wenn die Wand mindestens 0,1 % des Radius über der
Spitze steht und an Ebenen quer zur Achse oder an Kegeln um sie endet (Stirn, Kopf, Fase, Senkung, Bohrgrund);
sonst kommt ein Fehler mit Grund. Der Bolzen Ø 10 mit M10 erfüllt das, auch mit Fase am Ende.
An einer glatten Wand geht eine geteilte Stirn immer.
Mit gerundeten Kanten darf die Wand höchstens 0,105 Steigungen (am Radius) neben der Spitze stehen (M10 auf Ø 10:
0,075 von 0,158). Der Schnitt lässt die Rundung auf dem alten Maß; an einem Bolzen Ø 10,8 fiele eine Rundung von 0,3
ganz weg. Darüber kommt ein Fehler mit dem Rat, die Wand vor dem Runden auf das Nennmaß zu bringen. Bis zur Grenze
bleibt eine kleine Abweichung: Bolzen Ø 10 × 20 mit Abflachung bei x = 3,8 und Rundung 2,4, Gang von 4 bis 14:
1319,706 mm³ bei Ø 10 und 1320,674 mm³ knapp an der Grenze (Ø 10,16). Rundungen, die kleiner sind als der Überstand,
fallen auch darunter weg (Nut mit Rundung 0,05 an R 5,0: 1327,910 mm³ wie die scharfe Nut; bei M10 geht es um höchstens
rund 0,04 mm³). Scharfe Kanten sind nicht begrenzt. Für gefaste gibt es keine Prüfung: An einem zu dicken Bolzen wird die
Fase kleiner oder fällt weg, einzelne scheitern (Fase 0,6 bei R 5,4 mit Fehler, 0,3 und 1,0 gehen). Das kosmetische
Gewinde verliert eine kleine Fase genauso (0,3 bei R 5,4: 1448,388 mm³ wie scharf). In Fusion ist das nicht gemessen.
Eine gerundete Kante ist nach außen gewölbt und läuft in eine ebene oder hohle Fläche aus. Geht die Wand anders
glatt in einen Nachbarn über (Langloch, Oval, Quaderkante), kommt bei jedem Ausgangsmaß ein Fehler.

**Zweite Messung in Fusion (26.12.2026, M10x1,5, volle Länge):** Fusion bringt die gewählte Fläche auf Maß und
zieht dann nur den Ring zwischen Spitze und Grund vom ganzen Körper ab.

| Fall (Bolzen Ø 10 × 10; Block 30 × 30 × 12, Loch Ø 8,526) | Volumen mm³ | Bei uns |
|---|---|---|
| Sackloch 12 tief (Block 17 hoch) mit Zapfen Ø 3 und Nut | 14566,174 | gleich, Zapfen bleibt |
| Platte mit zwei Armen, beide gewählt | 4955,000 | gleich, aber immer beide |
| Bolzen mit Nut 2 breit, Kanten scharf | 604,053 | gleich |
| dasselbe, Kanten Rundung 0,3 / Fase 0,3 | 603,894 / 603,843 | 603,993 / 603,961 |
| Stirn durch eine Ebene geteilt | 632,416 | geht, beide Hälften bleiben |
| D-Loch, Feder, Nase im Loch | 10061,385 / 10013,140 / 10001,861 | Fehler mit Grund |
| Nase außen, 1 mm oder 0,1 mm hoch | 635,760 / 633,060 | Fehler mit Grund |

- **Enden beim Aufmaß:** Eine Fase wandert mit der Wand, das Wandende bleibt auf seiner Höhe. An einem anderen
  Kegel (Bohrgrund) oder einer schrägen Stirn verschiebt es sich, bei Ø 8,4 auf 8,526 und 118° um 0,038 mm.
  Ein Gewinde bis zum Ende der Wand geht mit; ein Ende dazwischen bleibt auf seiner Höhe. Weil Fusion die Wand
  zuerst auf Maß bringt, beginnt der Gang am unteren Ende der neuen Wand.
- **Aufmaß neben vorhandenen Gängen:** Auch dann bringt das Gewinde seine Wand auf Maß. Der Kernel trennt dafür das
  Stück mit der Wand als Rohr ab, versetzt sie dort und fügt beide Stücke wieder zusammen
  (`thread_form/resize.rs`). Grenzen die Gänge direkt an die Wand, ist das ein Fehler mit Grund.
  Mehrere Wände wandern gemeinsam, auch wenn sich ihre Bohrungen kreuzen. Bliebe nach dem Zusammenfügen eine
  Fläche geteilt, ist das ebenfalls ein Fehler.
- **Glatt anschließende Nachbarn:** Am Langloch, am Langbolzen und an gerundeten Quaderkanten ist das modellierte
  Gewinde bei jedem Ausgangsmaß ein Fehler mit Grund. Kosmetisch wandern die Nachbarn mit (§3).
- **Material vor der Wand:** Fusion schneidet dahinter eine von außen unsichtbare Nut. Ein Gegenstück ließe sich
  dort nicht einschrauben. Bei uns ist das im Bereich des Gewindes ein Fehler mit Grund. Neben dem Gewinde bleibt
  das Material unverändert, ebenso ein Zapfen oder Stift, der die Wand nicht berührt.
- **Mehrere Stücke derselben Wand:** Fusion schneidet nur das gewählte Stück, unter den anderen entstehen
  Hohlräume. Bei uns bekommen alle Stücke das Gewinde.
- **Rundung und Fase:** Der Unterschied von 0,10 und 0,12 mm³ (0,02 %) kommt wohl daher, dass Fusion die Kante mit
  der Wand auf das Maß schiebt. Bei uns kürzt der Schnitt sie um den Überstand.

## 10. Datei

Format 46, nur wenn das Dokument eine Bohrung enthält. 44 ist die Schale, 45 sind versetzte und
ersetzte Flächen (beide TP 13); zusammen mit einer Bohrung ergibt es 46. Etappe 2 hat Format 49: mit einem Schritt „Gewinde“ oder einem eigenen Gewinde, auch in einer Bohrung. 47 gehört TP 9, 48 TP 13 Etappe 3. Alte Dateien bleiben bytegleich. Etappe 3 nimmt die dann nächste freie Nummer. Eine unbekannte Gewindebezeichnung ist kein Ladefehler, weil die Maße mitgespeichert sind.

## 11. Fehler und Randfälle

- Kein Körper getroffen, Bohrtiefe kleiner als zylindrische Senktiefe, Senkung nicht größer als die
  Bohrung, Gewinde länger als die Bohrung, Bohrachse trifft das Ziel von „Bis“ nicht: Fehler mit Grund
  am Feld.
- Zwei Punkte so nah, dass sich die Bohrungen überschneiden: erlaubt, nacheinander abgezogen.
- Senkung ragt über den Rand: erlaubt, wie in Fusion.
- Die Wand berührt eine vorhandene Fläche genau, und der Kernel kann nicht schneiden: Die übrigen Punkte
  werden gebohrt, das Feature warnt mit der Zahl der fehlenden Bohrungen. `combine` übergeht diesen Fall
  heute still, die Bohrung darf das nicht. Bleibt kein Punkt übrig, ist es ein Fehler.

## 12. Tests

- Profil: jede Kombination aus Typ, Gewindetyp, Spitze und Grenze gegen Maße und Volumen aus §3.
- Bibliothek: Stichproben gegen zwei Quellen, Klassen, Größenvorschlag.
- Neuberechnung: Punkt weg, Körper weg, Maß geändert, Bezug auf Bohrungsflächen bleibt.
- Datei: alte Dateien bytegleich, Hin- und Rückweg im neuen Format, Nummer nur bei Bedarf.
- Oberfläche: Vorauswahl, Esc hinterlässt nichts, ein Rückgängig-Schritt, H und Markierungsmenü.
  Angepasst werden `bedienung_timing.rs` und `command_catalog.rs`, die bisher „kommt noch“ erwarten.
- Messtest: 100 Bohrungen aus einer Skizze in einer Platte. Grenzwert nach der ersten Messung im Plan.
- Voller Lauf unter Windows und Ubuntu, danach Handtest auf Dennis' Go.

## 13. Was dem Bau überlassen ist

Meine Festlegungen, gern korrigieren: Aussehen der Schraubenlinie, Wahl der Schrauben beim Durchgang,
Umfang der Bibliothek, Startwerte, Umgang mit ausgeblendeten Körpern,
Warnung bei einzelnen fehlenden Bohrungen, Warnung bei stark abweichendem Durchmesser, Aufteilung der Dateien.

## 14. Abnahme

Etappe 1 ist fertig, wenn alle Fälle aus §3 zur Bohrung dieselben Maße ergeben wie Fusion, die Stellen aus dem
Handtest angeglichen sind, beide Volltests grün sind und `docs/funktionen.md`,
Changelog, `offene-punkte.md` und Vault-Notiz stimmen.
