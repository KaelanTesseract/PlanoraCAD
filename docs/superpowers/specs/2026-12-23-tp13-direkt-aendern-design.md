# TP 13: Direkt ändern – Entwurf

Stand: 2026-12-23. Zweig `feature/tp13-direkt`, Basis `master` 756d6069 (v0.0.2-dev.9, Dateiformat 43).
Status: **zur Freigabe durch Dennis**.

## 1. Worum es geht

In PlanoraCAD lässt sich ein fertiger Körper heute nur über neue Skizzen, Rundungen und Boolesche
Operationen ändern. Es fehlen die Befehle, mit denen man in Fusion direkt an Flächen und Körpern
arbeitet. Für den 3D-Druck fehlt vor allem die Wandstärke: ein Gehäuse aushöhlen, eine Seite offen.

Verhalten, Namen und Vorgaben folgen Autodesk Fusion. Grundlage sind eine Messung in Fusion
2707.1.23 (deutsche Oberfläche) am 2026-12-23 mit rund 110 Fällen (§9) und die Fusion-Hilfe.
Stellen ohne Messung tragen die Marke **[Abgleich]** und werden vor der jeweiligen Etappe geklärt.

## 2. Ziele, Nicht-Ziele, Anti-Ziele

**Ziele**
- Schale (Wandstärke), Drücken/Ziehen (Q), Fläche versetzen, Fläche ersetzen, Flächen verschieben,
  Verjüngung (Entformschräge), Fläche teilen, Körper teilen, Silhouette teilen, Kombinieren mit
  mehreren Werkzeugkörpern und „Werkzeuge behalten“.
- Jeder Befehl ist ein Zeitleistenschritt: bearbeitbar, mit Formeln in den Maßfeldern, ein
  Rückgängig-Schritt.
- Vier Etappen, jede für sich prüfbar und mergebar.

**Nicht-Ziele**
- Rundungen Stufe 2 (TP 15). Rundungen an Schnittkanten bleiben dort.
- „Neue Komponente“ beim Kombinieren (braucht Komponenten, TP 17).
- Der Dialog „Verschieben/Kopieren“ (TP 9). Hier entsteht nur, was er für „Flächen“ braucht.
- Netzkörper: Alle Befehle gelten für Volumenkörper.

**Anti-Ziele**
- Ein falscher Körper ohne Meldung. Lieber ein Fehler am Schritt, der sagt, woran es liegt.
- Alte Dateien werden anders geschrieben als bisher.
- Boolesche Operationen, Rundungen oder Schnitte rechnen nach dem Umbau anders oder langsamer.

## 3. Etappen

| Etappe | Inhalt | Dateiformat |
|---|---|---|
| **1 Schale** | Kernel (§5), Schale mit allen Optionen aus Fusion (§6) | 46 |
| **2 Flächen** | Drücken/Ziehen (Q, Markierungsmenü), Fläche versetzen, Fläche ersetzen, Flächen verschieben | nächste freie |
| **3 Teilen und Kombinieren** | Körper, Fläche und Silhouette teilen; Kombinieren mit mehreren Werkzeugen und Behalten | nächste freie |
| **4 Verjüngung** | feste Ebene und Trennlinie, eine/zwei Seiten/symmetrisch, relativ/absolut | nächste freie |

Begründung: Etappe 1 bringt den größten Nutzen und legt den Kernel-Teil, auf dem 2 und 4 aufbauen.
Etappe 3 ist davon unabhängig und kann vorgezogen werden. Etappe 4 steht zuletzt, weil sie die meisten
Sonderfälle hat und am seltensten gebraucht wird. Je Etappe folgt ein eigener Plan mit eigener
Freigabe. Steht `master` beim Mergen schon auf 46 oder höher, gilt die nächste freie Nummer.

## 4. Ansätze für den Kernel

Was der Kernel heute nicht kann: eine Fläche versetzen und die Nachbarn nachziehen. Ob dabei Kanten,
Rundungen oder ganze Flächen verschwinden, hängt vom Maß ab. Genau das kommt in den Messungen
ständig vor: Rundung 1 mm bei Wand 2 mm, Zapfen dünner als zwei Wände, Bohrung nah an der Wand.

| Weg | Für | Gegen |
|---|---|---|
| **1. Versetzte Flächen anordnen, Stücke nach Abstand auswählen (empfohlen)** | Verschwindende Flächen und durchdrungene Wände folgen aus einer Regel; gegen die Messwerte nachgerechnet | Anordnung und Abstandsprüfung sind neuer Kernel-Code; der erste Task muss zeigen, dass sie tragen |
| 2. Nachbarn neu schneiden, Sonderfälle einzeln | einfach und schnell, solange sich nichts auflöst | jede verschwindende Kante, Fläche oder Tasche ist ein eigener Sonderfall; viele Fusion-Fälle würden abgelehnt |
| 3. Je Fläche eine Platte bauen und Boolesch abziehen | kein neuer Kernel-Teil | sehr viele Boolesche Schritte; Platten an Rundungen berühren sich tangential, und das lehnt unser Kernel ab |

Empfehlung: Weg 1. Trägt der erste Task nicht (§5.5), wird **nicht** still auf Weg 2 gewechselt,
sondern Dennis gefragt.

Geprüft und verworfen: Auswahl nach Umlaufzahl. Schlägt ein ganzer Zylinder um (Zapfen r 1,5 bei
Wand 2), bleibt seine Umlaufzahl gleich, und es entstünde ein gültiger, aber falscher Körper mit
einem Scheinhohlraum.

## 5. Kernel für die Schale (`planora-kernel/src/face_ops/`)

### 5.1 Was die Schale ist
Jede Fläche hat einen Versatz: die Wandstärke t, entfernte Flächen 0. Der **Hohlraum** (innen) ist die
Menge der Punkte im Körper, die keine dieser Bedingungen ausschließt:
- *Fläche:* Der Fußpunkt liegt im Inneren einer behaltenen Fläche und der Abstand ist kleiner als t.
- *Einspringende Kante oder Ecke, scharf:* Der Fußpunkt liegt auf ihr, und der Punkt liegt bei
  **allen** angrenzenden Trägerflächen näher als deren Versatz. Das ist die Verlängerung bis zum Schnitt.
- *Einspringende Kante oder Ecke, rund:* Der Fußpunkt liegt auf ihr und der Abstand ist kleiner als t.
- Fußpunkte auf dem Rand zu einer entfernten Fläche zählen nur nach der scharfen Regel (mit Versatz 0).

Die **Außenhaut** entsteht genauso auf der anderen Seite; dort sind die Außenkanten die, die sich
öffnen. Schale = Außenkörper (oder der Körper selbst) minus Hohlraum (oder der Körper selbst). Der Rand
liegt auf der entfernten Fläche oder ihrer Verlängerung **[Abgleich]** bei schrägen Nachbarn.

### 5.2 Ablauf
1. **Träger.** Je Fläche die versetzte Trägerfläche; Ebene, Zylinder, Kegel, Kugel und Torus behalten
   ihre Art. Radius null oder umgeschlagen: kein Träger. Dazu bei „rund“ Zylinder oder Torus an
   Kanten und Kugeln an Ecken, an glatten Kanten zu entfernten Flächen ein senkrechter Streifen.
2. **Anordnen.** Jeder Träger bekommt ein begrenztes Stück mit sauberem Rand. Alle Schnittkurven mit
   den anderen Trägern und die mitgewanderten glatten Kanten werden zuerst gegenseitig an ihren
   Schnittpunkten geteilt und doppelte entfernt. Danach zerlegt `split_face` das Stück in Zellen.
3. **Auswählen.** Eine Zelle bleibt, wenn §5.1 dicht vor und dicht hinter ihr verschieden ausfällt. Daraus
   folgt auch ihre Richtung.
4. **Vernähen** mit `sew`, danach die Differenz mit dem vorhandenen Booleschen Kern.
5. **Prüfen.** `validate`; das Volumen liegt zwischen 0 und dem des Außenkörpers; Stichproben auf den
   neuen Flächen haben mindestens den Abstand t zur Haut. Sonst Fehler, nie ein halber Körper.

### 5.3 Was neu ist
Neu sind Träger, Anordnung, Abstandsprüfung und Auswahl. Wiederverwendet werden `intersect_surfaces`,
`seg_intersections`, `split_face`, `sew`, `boolean` und `split_lumps`; sie werden nur sichtbar gemacht
oder herausgezogen, nicht umgeschrieben. Alle vorhandenen Tests und Zeitmessungen bleiben grün.

Die Etappen 2 und 4 nutzen Träger, Anordnung und Vernähen mit. Ihre Auswahlregel ist eine andere,
weil dort nur einzelne Flächen wandern (O6c, O3 +6, D8). Sie wird mit dem Plan der Etappe 2
festgelegt und dort genauso gegen die Messwerte geprüft.

### 5.4 Kennungen
Unveränderte Flächen und der Rest entfernter Flächen behalten ihre Kennung. Neue Flächen bekommen als
Herkunft die Schale und als Rolle die Quelle dazu, damit Bezüge eindeutig bleiben:
`innen/<Herkunft>/<Rolle>`, `aussen/<Herkunft>/<Rolle>`, `rand/…`, `kante/…|…`, `ecke/…`. Der Bezug
`innen/7/Wand 3` bleibt so beim Ändern der Maße an seiner Wand. `role_label` übersetzt die Vorsilben.

### 5.5 Was der erste Kernel-Meilenstein zeigen muss
Bevor Dokument und Oberfläche dazukommen, laufen als Kernel-Tests: S1, S5, S5b, S5c, S6b, S8b, S8c,
S8d, S9b, S10, S16 und S21 aus §9, dazu ein Vierkantzapfen 3×3 bei Wand 2 (bleibt massiv) und ein
geschlossener Quader mit Dicke 16 (Fehler). Volumen auf 1e-6 relativ genau, Flächenzahl gleich. Geht
einer davon nicht, wird angehalten und berichtet.

### 5.6 Grenzen in Etappe 1
- **Freiformflächen** (NURBS, etwa aus STEP) werden mit Meldung abgelehnt. Fusion
  kann das. Ein genähertes Versetzen ist eine eigene Aufgabe mit eigenen Fragen zur Genauigkeit; sie
  steht in `offene-punkte.md` und kann nach Etappe 2 folgen.
- **„Abgerundet“** nur an geraden Kanten und Kreiskanten. An anderen Kanten kommt eine Meldung mit
  dem Hinweis auf „scharfkantig“.
- Tangentiale Berührung gekrümmter Flächen, die nicht aus der Nachbarschaft stammt, lehnt der Kernel
  wie bisher ab.

## 6. Etappe 1: Schale

### 6.1 Fenster
Name „Schale“ (en „Shell“), im Menü „Bearbeiten“ nach „Fase“ (ein Menü „Ändern“ gibt es bei uns nicht), in Werkzeugleiste, Markierungsmenü-Liste und
Befehlsbox. Die Suche findet den Befehl auch unter „Wandstärke“ und „Aushöhlen“. Fusion hat keine
Vorgabetaste; belegbar ist der Befehl trotzdem.

Felder in dieser Reihenfolge, gemessen in Fusion:

| Feld | Vorgabe | Werte |
|---|---|---|
| Flächen/Körper | Vorauswahl | Flächen (werden entfernt) oder Körper (hohl ohne Öffnung) |
| Tangentenkette | an | – |
| Wandungstyp | Scharfkantige Schale | Scharfkantige Schale, Abgerundete Schale |
| Innere Dicke | 0,00 mm | > 0; sichtbar bei Innen und Beide |
| Äußere Dicke | 0,00 mm | > 0; sichtbar bei Außen und Beide |
| Richtung | Innen | Innen, Außen, Beide |

- Tooltips sinngemäß wie in Fusion, eigener Wortlaut.
- Bei 0 zeigt die Ansicht keine Vorschau, OK ist gesperrt. Fusion weist 0 und negative Werte ab.
- Je sichtbarem Maß ein Pfeilgriff an der ersten gewählten Fläche bzw. am Körper: Ziehen und Tippen
  wie bei den vorhandenen Griffen (`pull_arrow.rs`). Genaue Lage in Fusion **[Abgleich]**.
- Vorschau des fertigen Körpers, abbrechbar im Hintergrund wie bei der Extrusion.
- Klick auf eine gewählte Fläche nimmt sie heraus. Körper wählt man im Browser oder mit der
  Körperauswahl. Fläche und eigener Körper schließen sich aus: Die neue Wahl ersetzt die alte.
- Mit Tangentenkette nimmt ein Klick alle glatt anschließenden Flächen mit (S6: Es bleiben zwei
  Platten). Der Schritt speichert die geklickten Flächen und den Schalter, nicht die Kette.

### 6.2 Verhalten (gemessen)
- Innen, Außen, Beide: Die ursprüngliche Haut liegt außen, innen bzw. dazwischen (S1–S3).
- „Abgerundet“ wirkt nur, wo sich Kanten öffnen: außen an Außenkanten, innen an einspringenden Kanten
  (S2r, S4r, S10). An einem Quader mit Richtung Innen ändert es nichts.
- Entfernte Flächen bekommen keinen Versatz; der Rand schließt bündig ab (S2: Oberkante bleibt bei 20).
- Mehrere Körper in einem Schritt, auch gemischt (S11, S11b). Jeder behält seinen Platz und Namen.
- Trennt die Schale einen Körper in mehrere Stücke, werden es mehrere Körper (S6).
- Alle Flächen gewählt wirkt wie Körper gewählt (S13).
- Zu dick heißt: Für einen gewählten Körper bleibt kein Hohlraum. Dann Fehler am ganzen Schritt, alle
  Körper bleiben (S9). Fällt nur ein Teil des Hohlraums weg, ist das in Ordnung (S8c, S16). Text: „Die Wand ist zu dick für diesen Körper.
  Kleinere Dicke oder andere Flächen wählen.“
- Ein Körper mit geschlossenem Hohlraum wird abgelehnt (S18). Ein offener lässt sich nochmals
  aushöhlen (S19).

### 6.3 Dokument
`FeatureKind::Shell { targets, tangent_chain, kind, direction, inside, outside }` in eigener Datei
`planora-feature/src/shell.rs`. Je Ziel ein `ShellTarget` mit Körper (`BodyRef`) und einer Liste von
Flächenbezügen; leere Liste heißt „hohl ohne Öffnung“. Der Schritt verbraucht seine Körper wie
Verrunden. Reihenfolge der Ergebnisse: je Ziel zuerst das Stück, das den Platz behält (das größte
Volumen, bei Gleichheit das mit dem kleinsten Schwerpunkt in x, y, z), danach die weiteren.
Beide Dicken werden gespeichert, auch wenn eine gerade nicht gilt. Innere und Äußere Dicke sind
Formelfelder.

Geht eine Fläche verloren, ist das ein Fehler am Schritt (harter Bezug, wie bei Verrunden).
Dateiformat 44 wird nur geschrieben, wenn eine Schale im Dokument steht.

### 6.4 Zusammenspiel
Browser, Zeitleiste, Eigenschaften, Rückgängig-Text, Symbol, Masse, Schnittansicht, Zeichnung, STEP und STL/3MF müssen
mit der Schale gehen. Rundungen an einem Körper mit geschlossenem Hohlraum lehnt der Kernel weiter ab (TP 15);
offene Schalen lassen sich verrunden.

## 7. Etappen 2 bis 4 in Kürze

Die Einzelheiten stehen im Plan der jeweiligen Etappe. Festgelegt ist hier:

**Etappe 2**
- *Drücken/Ziehen* ist kein eigener Schritt. Es öffnet je nach Auswahl Extrudieren (Profil),
  Abrunden (Kante) oder Fläche versetzen (Fläche). Q wird Vorgabetaste, der graue Platz im
  Markierungsmenü wird belegt. Bei Flächen steht im
  Fenster zusätzlich „Versatztyp“ (gemessen 2026-12-24): „Automatisch“ zeigt an der Endfläche einer
  Extrusion deren Abstand und an einer Rundung deren Radius und ändert diesen Schritt ohne neuen
  Eintrag in der Zeitleiste; sonst und bei „Neuer Versatz“ beginnt der Abstand bei 0 und es entsteht
  ein Schritt. Fasen, „Symmetrisch“ und „Zwei Seiten“ sind ungemessen und werden neu versetzt.
- *Fläche versetzen:* positiv = aus dem Körper heraus. Rundungen zu versetzten Nachbarn ziehen mit
  und behalten ihren Radius (O4, O5). 0 wird abgewiesen. Löst sich der Körper auf: Fehler (O1c).
- *Fläche ersetzen:* Ziel ist eine Ebene oder eine Fläche, die den Bereich ganz überdeckt; sonst Fehler
  (E2b). Eine Fläche eines anderen Volumenkörpers nimmt Fusion nur als „Fläche“, nicht über die
  API (E2, X6–X8). Laut Hilfe sind Volumenflächen, Flächen und Ebenen erlaubt; so bauen wir es.
- *Flächen verschieben:* Verschieben und Drehen von Flächen, die Nachbarn verlängern sich (M1–M4).
  Der Kernel-Teil nimmt eine starre Bewegung (`DMat4`), wie mit TP 9 abgesprochen; er und der Schritt
  entstehen hier. Der Eintrag im Dialog „Verschieben/Kopieren“ kommt
  dazu, sobald TP 9 in `master` ist; TP 9 hält die Objektart erweiterbar. Eine Bohrung, die ganz aus
  dem Körper geschoben wird, ist ein Fehler (M4b).

**7.1 Kernel-Regel der Etappe 2** (festgelegt am 2026-12-24, an den Messwerten in §9 geprüft)
- Jede bewegte Fläche bekommt einen neuen Träger, alle Ränder werden als Schnitt der neuen Träger
  nachgezogen. Material ist, wo diese Hülle eine positive Umlaufzahl hat. So wird eine über die
  Oberkante geschobene Tasche zum Zapfen (O6) und ein eingedrückter Zapfen zur Tasche (N4 −13). Fusion
  rechnet auch doppelt umgestülpte Formen so (U1–U5).
- Die in §4 verworfene Auswahl nach Umlaufzahl betraf die Schale. Ihr Gegenbeispiel, der
  umschlagende Zylinder, ist hier eigens geregelt: Radius ≤ 0 fällt weg, ein Kegel endet an der Spitze.
- Rundungen und gleichschenklige Fasen werden an der Form erkannt, nicht am Verlauf, und behalten
  ihre Größe (Y1–Y4). Sie werden nicht entfernt und neu gesetzt, sondern als rollende Kugel bzw. mit
  gleichen Schenkeln zwischen den neuen Trägern mitgeführt. Als Fase gilt eine Fläche nur, wenn
  keine ihrer Stützflächen selbst eine gleich schmale Fase wäre (H4–H6, H8). Neigen sich die
  Stützflächen gegeneinander, bleibt die Fase liegen (Z3). Ungleiche Fasen bleiben liegen (Y3). Glatte Nachbarn, die keine Rundung sind,
  wandern beim Versetzen als ganze Kette mit (L1–L5).
- Die bewussten Abweichungen stehen im Plan der Etappe 2 und in `offene-punkte.md`.

**Etappe 3**
- *Körper teilen:* mehrere Körper, mehrere Werkzeuge (Ebene, Fläche, Skizzenkurve), „Trennwerkzeuge
  verlängern“. Alle Stücke werden Körper (P3: drei). Kein Schnitt: Fehler (P1b, P4b).
- *Fläche teilen:* Flächenschnitt, entlang Vektor, nächster Punkt. Volumen und Lage bleiben.
- *Silhouette geteilt* (Name in der deutschen Fusion): Blickrichtung, Körper, Vorgang (nur Flächen,
  Schalenkörper, Volumenkörper).
- *Kombinieren:* Heute gibt es genau ein Werkzeug und kein Behalten. Extrusion und Drehung können
  seit TP 5 schon mehrere Körper verrechnen; dieser Weg (`combine.rs`) wird genutzt. Das Fenster
  bekommt Zielkörper, Werkzeugkörper (mehrere), Vorgang und „Werkzeuge behalten“. Schnittmenge gilt
  Ziel ∩ Vereinigung der Werkzeuge und kann mehrere Körper ergeben (C). Alte Schritte bleiben, wie sie sind.

### 7.2 Etappe 3 im Einzelnen (nachgemessen am 2026-12-24, Werte in §9)

**Körper teilen**
- Werkzeuge: Ebene, Körperfläche (auch eine eigene, P19), Skizzenkurve, ganzer Körper (P11, P12). Profil,
  Körperkante: nein (P18, P29). Das Fenster nimmt mehrere Werkzeuge (die Schnittstelle nur eines): zwei
  parallele Flächen bei z = 8 und z = 15 ergeben 9600, 6000 und 8400. Zwei Flächen, die aneinandergrenzen, lehnt
  Fusion mit einem Fehler ab; PlanoraCAD teilt dann nacheinander.
- Eine Skizzenkurve bringt den ganzen verbundenen Linienzug mit (P27) und schneidet senkrecht zur Skizze durch alles.
- „Verlängern“: Flächen werden zur vollen Trägerfläche (P4, P28), Kurvenenden laufen tangential weiter, auch an
  Bögen (P16). Ohne Verlängern muss das Werkzeug ganz durchgehen, sonst Fehler (P4b, P13b, P16b, P28b).
- Mehrere Ziele: Es genügt, wenn eines getroffen wird; die anderen bleiben unverändert (P7). Trifft keines: Fehler.
- Den Platz des alten Körpers behält das Stück auf der Innenseite des Werkzeugs: unter der Ebene (Gegenseite der
  Normale), im Zylinder, im Kreis, links der Laufrichtung einer einzelnen Kurve (P5, P13, P16, P17). Beim offenen
  Linienzug ist es die Innenseite des Knicks (P27, nur ein Fall gemessen). Alle weiteren Stücke werden neue Körper.

**Fläche teilen**
- Volumen und Lage bleiben. Getroffene Flächen werden geteilt, nicht getroffene bleiben (Q7). Trifft das Werkzeug
  gar nichts: Fehler (Q15). Liegt es genau auf einer Randkante, ändert sich nichts, ohne Fehler (Q14).
- Werkzeuge wie oben, auch mehrere zugleich (Q13).
- Flächenschnitt: senkrecht zur Skizze durch alles, trifft also am Zylinder vorn und hinten (Q11). Entlang Vektor:
  schräg zur Skizze möglich (Q19). Nächster Punkt: Kurve wird auf die Fläche gelotet, nur die nahe Seite (Q17).

**Silhouette teilen**
- Umriss = äußere Grenze des Schattens in Blickrichtung. Er besteht aus festen Linien (Kanten und Umrisslinien, an
  denen der Körper von vorn nach hinten umschlägt) und aus Wänden längs der Blickrichtung. Linien, die innerhalb
  des Schattens liegen, zählen nicht (S17).
- Trennebene: Spannen die festen Linien eine Ebene auf, gilt diese (S9, S10, S18). Gibt es nur Wände, liegt sie
  senkrecht zur Blickrichtung in der Mitte des Höhenbereichs, den alle Außenwände gemeinsam haben (S4: 4, S5: 2,5,
  S8: 12,5, S13: 7,5, S19: 15). Passt keine Ebene: Meldung, dass die Trennlinie nicht eben ist (S14 bis S16).
- „Nur Flächen“: Wände werden an der Trennebene geteilt, auch in Bohrungen (S6), gewölbte Flächen an ihren
  Umrisslinien, auch ohne gemeinsame Ebene (S15, S16).
- „Volumenkörper“: Schnitt mit der Trennebene. Das Stück auf der Seite, in die die Blickrichtung zeigt, behält den Platz.
- „Schalenkörper“: Am Vollkörper Fehler (R1 bis R3), am geschlossenen Hohlkörper wie „Volumenkörper“ (S11b).

**Kombinieren**
- Verbinden ohne Berührung: Das Werkzeug wird ein neuer Körper (C1). Berührung an Fläche oder Kante genügt für
  einen Körper (C5, C6).
- Ausschneiden ohne Berührung: kein Fehler, das Ziel bleibt, das Werkzeug ist verbraucht (C1). Bleibt nichts
  übrig oder ist die Schnittmenge leer: Fehler (C3, C1).
- „Behalten“ lässt alle Werkzeugkörper mit Namen und Kennung stehen (C4b, C8).

**Fenster in Fusion** (abgelesen am 2026-12-25; Reihenfolge wie im Fenster, Vorgabe in Klammern). Im Menü „Ändern“
stehen sie als Kombinieren, Fläche versetzen, Fläche ersetzen, Fläche teilen, Körper teilen, Silhouette geteilt.

| Fenster | Felder |
|---|---|
| Kombinieren | Zielkörper (einer, springt weiter), Werkzeugkörper (mehrere), Vorgang: Verbinden, Ausschneiden, Schnittmenge (Verbinden), Neue Komponente (aus), Werkzeuge beibehalten (aus) |
| Körper teilen | Zu teilender Körper (mehrere, springt nicht weiter), Teilungswerkzeug(e) (mehrere), Teilungswerkzeug(e) erweitern (an) |
| Fläche teilen | Zu teilende Flächen, Teilungswerkzeug, Kette auswählen (an), Teilungstyp: Mit Fläche trennen, Entlang eines Vektors, Nächstgelegener Punkt (Mit Fläche trennen), dann je nach Typ Teilungswerkzeug dehnen (an) oder Projektionsrichtung oder nichts |
| Silhouette geteilt | Ansichtsrichtung, Zielkörper, Vorgang: Nur Flächen teilen, Körper mit Wandung teilen, Volumenkörper teilen (Körper mit Wandung teilen) |

„Kette auswählen“ gilt für das Werkzeug: an wählt ein Klick den ganzen Linienzug, aus nur die eine Linie, die dann
auch allein verlängert wird. Der Wechsel des Teilungstyps leert keine Auswahl. Die Vorschau beim Körperteilen färbt
die Stücke verschieden und zeigt die Werkzeugflächen rot. Neue Körper heißen „Name (1)“, „Name (2)“.

**Etappe 4**
- *Verjüngung* (Name in der deutschen Fusion): Drehung um die Schnittlinie mit der festen Ebene;
  zwei Seiten und symmetrisch teilen die Fläche an der Ebene (D2, D3), einseitig nicht (D3b).
  Zylinder wird Kegel (D4). Rundungen zwischen geneigten Ebenen bleiben Zylinder mit gleichem Radius (D5).
  Relativ und absolut wie gemessen (D7, D7b). Trennlinie fest und wandernd **[Abgleich]**.

## 8. Prüfung

- Kernel: jeder Schale-Fall aus §9 als Test gegen Volumen, Oberfläche, Flächen- und Körperzahl.
  Dazu dieselben Fälle gedreht und verschoben (gleiches Volumen) und eine Punktprobe gegen §5.1.
- Dokument: Bearbeiten, Formeln, Verlust einer Fläche, Rückgängig, Datei schreiben und lesen, alte
  Dateien bytegleich.
- Oberfläche: Felder, Sperre bei 0, Auswahlregeln, Tangentenkette, Dock-Schlüssel, Befehlskatalog.
- Zeit: Schale an einem Gehäuse mit rund 60 Flächen unter 500 ms im Release.
- Am Ende der Etappe Volltest Windows, dann Linux (Ubuntu); Handtest nach eigenem Go.

## 9. Messwerte aus Fusion

Quader 40×30×20 mit Ecke im Ursprung, falls nichts anderes steht. V in mm³, F = Flächen.

**Schale** (Dicke 2, oben offen, wenn nicht anders genannt)

| Fall | Ergebnis |
|---|---|
| S1 innen | V 7152, F 11 |
| S2 / S2r außen scharf / rund | V 8912, F 11 / V 8707,9055, F 23 |
| S3 / S3r beide 2 innen, 1 außen | V 11376, F 11 / V 11326,8820, F 23 |
| S4 / S4a / S4r Körper innen / außen / außen rund | V 9024, F 12 / V 11904, F 12 / V 11564,4837, F 32 |
| S5 / S5b / S5c senkrechte Kanten r5 / r1 / r2 | V 6861,8583, F 19 / V 7134,8319, F 15 / V 7083,3274, F 15 |
| S5d senkrechte Kanten r1, außen | V 8759,2035, F 19 |
| S6 r5, eine Seite weg, Kette an | 2 Körper je V 2357,0796, F 10 |
| S6b wie S6, Kette aus | V 8078,4070, F 22 |
| S6c oben und vorn weg / S6d oben und unten weg | V 5856, F 10 / V 5280, F 10 |
| S7 Zylinder r10 h20 | V 2664,0706, F 5 |
| S7b Kugel r10 hohl | V 2044,1296, F 2 |
| S7c Kegelstumpf r10→r5 h20 | V 2047,4763, F 5 |
| S7d Kegel r10 h20 spitz, Boden weg | V 1114,2197, F 3 |
| S7e Torus R20 r6 hohl | V 7895,6835, F 2 |
| S8 Bohrung r4 bei (20,15) | V 8182,4424, F 14 |
| S8b Bohrung r4 bei (7,15) | V 8101,4144, F 14 |
| S8c Rippe 3×30×15 oben mittig, unten offen | V 8502, F 15 |
| S8d Zapfen r1,5 h10 oben mittig, unten offen | V 7222,6858, F 13 |
| S8e Tasche 10×10×5 oben mittig, unten offen | V 7632, F 21 |
| S9 Dicke 15, 16; Körper innen 10 | Fehler, Körper unverändert |
| S9d/S9e Dicke 0, −1 | abgewiesen |
| S10 L-Form (Ecke 20×15 weg), innen rund | V 6536,5487, F 16 |
| S10b / S10c L-Form außen scharf / rund | V 8312, F 15 / V 8089,5929, F 31 |
| S11 zwei Würfel 20, je oben offen | je V 3392, F 11 |
| S11b Würfel als Körper + Würfel mit Fläche | V 3904, F 12 und V 3392, F 11 |
| S13 alle Flächen | wie S4 |
| S14 / S14b rundum r5 / r1 hohl | V 7826,4304, F 52 / V 8948,0826, F 32 |
| S14c rundum r2, außen 1, hohl | V 5160,8081, F 52 |
| S15 / S15b Oberkanten r5 / r1, unten offen | V 6677,9704, F 19 / V 7122,3392, F 15 |
| S15c Oberkanten r5, oben weg mit Kette | V 2400, F 6 |
| S16 Nut 6×30×12 oben mittig, unten offen, Dicke 5 | V 16680, F 19 |
| S17 Bohrungswand weg | V 8822,9381, F 14 |
| S18 hohler Körper nochmals | Fehler |
| S19 innen 4 oben offen, danach 1 mit Seite x=40 | V 6136, F 21 |
| S20 senkrechte Kanten Fase 3 | V 6912,3532, F 19 |
| S21 Bohrung r4 bei (20,15), außen 5 | V 27005,3096, F 13 |

**Fläche versetzen, ersetzen, verschieben**

| Fall | Ergebnis |
|---|---|
| O1 oben +5 / −5 / −20 | V 30000 / 18000 / Fehler |
| O3 Bohrung r4 bei (20,15): +1, −1, +4, +6 | r3 / r5 / weg / weg |
| O4 r5, Seite +3 / −3 / −7 | V 25370,7963 / 21770,7963 / 19370,7963, alle vier r5 |
| O5 r5, eine Rundung +2 / −2 / −5 | r7 / r3 / weg; Nachbarebenen wandern mit |
| O6 Taschenboden +3 / +5 / +8 / −15 / −17 | V 23800 / 24000 / 24300 / 22000 / 22000 |
| O8 alle +2 | V 35904 |
| E1 oben durch Ebene z=28 / z=12 | V 33600 / 14400 |
| E2 oben durch Zylinderfläche r40, Scheitel z=30 | V 33917,25, F 6; zu kleine Fläche: Fehler |
| M1 oben: z+5 / x+5 / 10° um Y durch (20,15,20) | V 30000 / 24000 (unverändert) / 24000, höchster Punkt 23,527 |
| M4 Bohrung x+18 / x+40 | V 23191,2295, F 8 / Fehler |
| M3b Taschenboden z−5 | V 23000 |

**Nachmessung zu Etappe 2** (2026-12-24, nur über die API; „weg“ = Fläche verschwindet)

| Fall | Ergebnis |
|---|---|
| N1 senkrechte Kanten r5, Seite −24 / −29 / −30 / −32 | V 9170,7963, F 10 / 6170,7963, F 10 / 5570,7963, F 6 / 4431,8258, F 8 |
| N2 r5, eine Rundung +2 / −2 / −5 / −6 | V 26347,7874 / 20919,4689 / 17178,0972, F 9 / 15998,0972, F 9 |
| N2b nur eine Kante r5, Rundung +2 / −5 / −6 | V 26669,6902 / 17500, F 6 / 16320, F 6 |
| N3 Pyramide 20×20×10, eine Seite +1 / −1 / alle +1 | V 1474,7547 / 1192,1477 / 1982,7900, je F 5 |
| N4 Zapfen r4 h10, Mantel +2 / −2 / −4 / −6 | V 25130,9734 / 24125,6637 / 24000 / 24000 |
| N4 Zapfendeckel −5 / −10 / −13 / −35 | V 24251,3274 / 24000 / 23849,2036, F 8 / 24000 |
| N5 Taschenwand (10×10×5) +3 / +10 / +12 / −15 / −18 | V 23650, F 11 / 24000 / 24000 / 22750, F 10 / 22750, F 10 |
| N6 Fase 2 an einer Oberkante, oben +5 / −1 / −2 / −3; Fase selbst +1 | V 29940 / 22740 / 21540 / 20340; 23994,8528 |
| N7 Rundung 3 an einer Oberkante, oben +5 / −2 / −3 / −4; Seite +5 | V 29942,0575 / 21542,0575 / 20342,0575 / 19142,0575; 26942,0575 |
| N8 alle Kanten r3, oben +5 / −5; eine Kugelecke +1 | V 29302,2210 / 17379,4777; unverändert (23340,8494), alle F 26 |
| N9 Bohrung r4, Rand r1: Bohrung +1 / −1; oben +5; Rand +0,5 | V 23430,1670 / 22422,1606; 28737,6682; 23799,4325 (Rand r1,5, Bohrung r3,5, oben 20,5) |
| N13 Deckel zweier Würfel 10, je +2 | je V 1200, ein Schritt |
| N16 Kegelstumpf r10→r5 h10, Deckel +5 / +9 / +10 / +12 / −5 | V 2061,6702 / 2094,1333 / Fehler / 2094,3951, F 2 / 1210,8222 |
| N16 Kegelmantel +2 / −3 / −5 | V 3043,3976 / 605,4416 / 179,6074, F 2 |
| N17 L-Körper, Stufe z=10: +5 / +10 / +13 / −10 / −12; oben −10 / −13 | V 21000 / 24000 / 25800 / 12000 / 12000; 12000 / 10200 |
| N18 Bohrung r4 bei (30,15), rechts −6 / −8 / −14 / −16 | V 19394,6904, F 8 / 18391,2295, F 8 / 15600 / 14400 |
| N19 Tasche mit Eckrundung 2, Wand +3 / −3 / +8 | V 23667,1681, F 15 / 23367,1681, F 15 / 23908,5841, F 11 |
| N20 Zylinder r10 h20, Mantel −10 | Fehler |
| N21 Senkung r8 t5 über r4, Mantel +3 / +4 / +5 / −2; Boden +5 / +7 / −15 | V 22853,3187 / 22994,6904 / 23104,6461 / 21675,2214; 22994,6904 / 23296,2832 / 19978,7614 |
| L1–L3 Langloch r4, Mitten (14,15) und (26,15): beliebige Wand +1 / −1 | V 21994,5133 / 20029,2037, alles wandert mit |
| L4/L5 Stadion (gleiche Form als Körper): +1 / −1 | V 3970,7963 / 2005,4867 |
| F1 Pyramidenstumpf 45°, h6: oben +2 / −2 | V 1322,6667 / 1045,3333 |
| F2 Zylinder r10 h20, Deckelrundung 3: Mantel +2 | V 8910,2935, F 4, Rundung bleibt 3 |
| U1 Zapfen 10×10×10, vier Wände −4 / −5 / −6 | V 24040, F 11 / 24000 / 24040, F 11 |
| U1b Zapfen 10×16, vier Wände −6 / U1c Zapfen 10×10, zwei Wände −6 | V 24000 / 24000 |
| U2 Tasche 10×10×5, vier Wände +6 / U2b vier Wände und Boden +8 | V 23980, F 11 / 24108, F 11 |
| U2c Zapfen, vier Wände und Deckel −12 | V 23608, F 11 |
| U3 Pyramidenstumpf h6, oben +3 / +4 / +6 | V 1332 / 1333,3333, F 5 / 1344, F 10 (Doppelpyramide) |
| U4 Quader, alle −9 / −11 / −16 | V 528 / Fehler / Fehler |
| U5 Quader, vier Seiten −14 / −16; U6 rechts und links je −21 | V 480 / Fehler; Fehler |
| Y1/Y2 Fase 2 oder 12 ohne Verlauf, oben +5 | V 29940 / 27840, wie mit Verlauf |
| Y3/Y5 Fase 2×4, oben +5 | V 29392,5, Fase bleibt liegen und wird verlängert |
| Y4 Rundung 3 ohne Verlauf, oben +5; Rundung selbst +2 | V 29942,0575; 27559,0486 |
| Y7 Fase 2, Seite an der Fase +5 / −5 | V 26940 / 20940 |
| X2/X3/X4 zwei Seiten, Bohrung oder Seitenfläche durch waagrechte Ebene ersetzen | Fehler „glatte Verbindungen“ |
| X5 Stufe durch Ebene z=5 / X10 Rundung 3, oben durch Ebene z=25 | V 15000 / 29942,0575 |
| X6–X8 Ziel ist Fläche eines Volumenkörpers (API) | abgewiesen: „surface face or body“ |
| Z1 oben durch schräge Fläche z=24+0,2x / z=12+0,2x | V 33600 / 19200 |
| Z2 r5, oben durch z=24+0,2x / Z3 Fase 2 rechts, ebenso | V 32999,1149, F 10 / 31150, F 7 |
| Z4 beide Deckflächen des L-Körpers durch z=25 / Z5 Zapfendeckel durch z=26 | V 30000, F 6 / 24301,5929 |
| H4 Quader mit vier Fasen 5, Seite ±3 / H5 zwei Fasen | V 24800 / 21200; 25300 / 21700 |
| H6 Sechskantprisma SW 20 h10, eine Seite ±2 / H8 | V 3671,9477 / 3210,0675; 3439,3939 / 3108,0231 (keine Fasen) |
| K1 Bohrung mit Fase 1: Bohrung ±1 / oben +5 | V 23424,0413 / 22412,4485; 28729,7494 |
| K2 Zylinder r10 mit Fase 3: Mantel +2 / Deckel +2 | V 8736,7692 / 6657,0348 |
| K3 r5, oben und rechts +2 | V 27247,8760 |
| K4 alle Kanten r3, eine Rundung +1 | V 25111,9896, F 26 (wir: Meldung) |
| K5 Hohlkehle r3, Stufe ±3 / Kehle +1; K6 Fase in der Kehle, Stufe +3 | V 19857,9425 / 16257,9425; 18895,7522; 19935 |
| L6 Langloch, Bogen +4 / +5; L7 Stadion −4 / −5 | V 24000 / 24000, F 6; Fehler |

**Teilen, Kombinieren, Verjüngung**

| Fall | Ergebnis |
|---|---|
| P1 Ebene z=8 / P3 U-Form, Ebene z=10 | V 9600 + 14400 / V 9000 + 3000 + 3000 |
| Q1 vier Seiten mit Ebene | F 10, V unverändert |
| R1–R3 Silhouette „Schale“ an Vollkörper | Fehler; „Volumen“ teilt in zwei Hälften |
| C Quader mit zwei Eckpfosten: verbinden / ausschneiden / Schnittmenge | V 29000 / 23000 / 2 Körper je 500 |
| D1 vier Seiten 5°, feste Ebene unten / umgekehrt | V 21631,9629 / 26531,3281 |
| D2 5°/3° an z=8 / D3 symmetrisch 5° / D3b einseitig 5° | V 22902,8378, F 10 / 22749,0258, F 10 / 23532,9242, F 6 |
| D4 Zylinder r10 h20, 5° / D5 r5 mit Kette, 5° | V 5247,8946 / V 21207,0828 |
| D7 / D7b zweimal 5° dann 3°, relativ / absolut | V 20275,5417 / 22561,8790 |
| D8 vier Seiten 60° | V 3897,1143, F 5, Höhe 8,660 |

**Nachmessung zu Etappe 3** (2026-12-24, nur über die Schnittstelle; Quader 40×30×20 mit Ecke im Ursprung, wenn nichts anderes steht)

| Fall | Ergebnis |
|---|---|
| P2 Zylinderfläche r 5 in der Mitte | V 1570,7963 (innen, behält den Platz) + 22429,2037 |
| P4 / P4b Fläche 10×10 bei z = 12, verlängert / nicht | V 14400 + 9600 / Fehler „kein Schnittpunkt“ |
| P5 Skizzenlinie (10, −10) → (25, 40) | V 10500 (links) + 13500 |
| P6 zwei Ziele (zweites 10×10×20 bei x = 60), Ebene z = 8 | V 9600 + 14400 und 800 + 1200 |
| P7 zwei Ziele, Ebene x = 20 | V 12000 + 12000, zweites unverändert 2000 |
| P11 Körper 10×10×30 ab (−5, −5, −5) als Werkzeug | V 500 + 23500, Werkzeug bleibt |
| P12 Körper 10×10×10 ganz innen als Werkzeug | V 1000 + 23000 (mit Hohlraum) |
| P13 / P13b Linie (10, 10) → (20, 10), verlängert / nicht | V 16000 (y > 10) + 8000 / Fehler |
| P15 / P15b Kreis r 5 um (20, 15) / um (40, 15) | V 1570,7963 + 22429,2037 / 785,3982 + 23214,6018 |
| P16 / P16b Bogen um (20, 0) ab (30, 2), 60°, verlängert / nicht | V 7308,3626 + 16691,6374 / Fehler |
| P17 Spline durch (10, −5), (15, 15), (30, 35) | V 9586,8979 + 14413,1021 |
| P18 Profil, P29 Körperkante als Werkzeug | abgewiesen |
| P19 / P19b L-Stufe (x > 20 nur 8 hoch) mit eigener Stufenfläche / Stufenwand | V 9600 + 7200 / 12000 + 4800 |
| P20 Ebene auf der Deckfläche | Fehler „kein Schnittpunkt“ |
| P21 Ebene durch (0, y, 10), 15° um y | V 5598,0762 + 18401,9238 |
| P22 Kegelfläche r 12 → 2 über z = −2…22, Mitte (20, 15) | V 3442,3711 + 20557,6289 |
| P23 Kugelfläche r 10 um (40, 30, 20) | V 523,5988 + 23476,4012 |
| P24 Hohlkörper Wand 2, Ebene z = 10 | V 4512 + 4512 |
| P27 eine Linie aus dem Zug (10, 5), (10, 15), (30, 15), verlängert | V 9000 (rechts unten) + 15000 |
| P28 / P28b Mantelstück r 15 (z 5…15), verlängert / nicht | V 7068,5835 + 16931,4165 / Fehler |
| Q5 / Q5b kurze Linie oben, verlängert / nicht | F 7, E 15 / Fehler |
| Q6 Linie x = 10 auf allen sechs Flächen | F 10, E 20 |
| Q7 Seiten x+ und y+, Ebene x = 20 | F 7, E 15 |
| Q8 / Q8b Kreis r 5 oben / oben und unten | F 7, E 13 / F 8, E 14 |
| Q9 Kreis um (40, 15) oben | F 7, E 15 |
| Q10 / Q10b Zylindermantel r 10 mit Ebene quer / längs durch die Achse | F 4 / F 4 |
| Q11 / Q17 Kreis r 4 auf Mantel: Flächenschnitt und Vektor / nächster Punkt | F 5 / F 4 |
| Q12 Mantelfläche eines anderen Körpers oben | F 7, E 13 |
| Q13 vier Seiten, Ebenen z = 8 und z = 15 | F 14, E 28 |
| Q14 / Q15 Ebene z = 20 / z = 30 an den Seiten | unverändert F 6 / Fehler |
| Q18 Bogen wie P16 oben | F 7, E 17 |
| Q19 Kreis r 5 um (10, 15), 30 mm über z = 0, Vektor 30° geneigt | F 7, E 15 |
| S1 Zylinder r 10, 30 lang, liegend: Flächen / Volumen | F 6 / V 4712,3890 zweimal |
| S2 Zylinder stehend, h 20: Flächen / Volumen | F 4 / V 3141,5927 zweimal |
| S3 Kegelstumpf 10 → 5: Flächen / Volumen | unverändert F 3 / Fehler |
| S4 L-Stufe: Flächen / Volumen | Fehler / V 12000 + 4800 |
| S5 U-Form: Flächen / Volumen | F 14 / V 12000 + 3000 |
| S6 Bohrung r 4 senkrecht: Flächen / Volumen | F 12 / V 11497,3452 zweimal |
| S7 Bohrung r 4 quer: Flächen / Volumen | Fehler / V 11246,0178 zweimal |
| S8 zweiter Quader 20×30×20 ab (40, 0, 5): Flächen / Volumen | F 14 / V 16500 + 19500 |
| S9 Kugel r 10, Richtung 30° geneigt: Volumen | V 2094,3951 zweimal |
| S10 Quader, Richtung 30° geneigt: Flächen / Volumen | F 8 / V 12000 zweimal, je F 5 |
| S11 oben offene Kiste Wand 2: „Schale“ | V 2510,6667 + 4641,3333, mit 1 mm Falz |
| S11b / S11c geschlossener Hohlkörper Wand 2: „Schale“ / „Volumen“ | je V 4512 zweimal |
| S12 Torus 20/5: Flächen / Volumen | F 2 / V 4934,8022 zweimal |
| S13 nur Oberkanten r 5: Flächen / Volumen | F 14 / V 14296,8287 + 9000 |
| S14 Z-Form ohne gemeinsame Höhe: Flächen / Volumen | unverändert / Fehler „nur koplanare Trennlinien“ |
| S15 Zylinder r 10, h 30, 30° gekippt: Flächen / Volumen | F 4 / Fehler wie S14 |
| S16 Kegelstumpf 30° gekippt: Flächen / Volumen | F 4 / Fehler wie S14 |
| S17 Kugel r 8 mittig in der Deckfläche: Flächen / Volumen | F 11 / V 13072,3303 + 12000 |
| S18 Kugel r 8 um (40, 15, 16): Flächen / Volumen | F 13 / V 5503,7168 + 19736,1651 |
| S19 Platte z 10…20 mit Eckzapfen bis 0 und −2: Flächen / Volumen | F 16 / V 6000 + 8200 |
| C1 Werkzeug ohne Berührung: verbinden / ausschneiden / Schnittmenge | V 24000 + 125 / 24000 / Fehler |
| C2 ein Werkzeug trifft, eins nicht | V 26500 + 125 / 23500 / 500 |
| C3 Werkzeug deckt alles, ausschneiden | Fehler |
| C4 / C4b ausschneiden teilt, ohne / mit Behalten | V 6000 + 12000 / dazu Werkzeug 16000 |
| C5 / C6 verbinden an Fläche / nur an Kante | je ein Körper V 25000, F 9 / F 12 |
| C7 Schnittmenge mit zwei überlappenden Werkzeugen | V 14000 |
| C8 drei Werkzeuge, ausschneiden, behalten | V 19500, Werkzeuge je 3000 |
