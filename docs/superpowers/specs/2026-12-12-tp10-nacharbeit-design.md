# TP 10 Nacharbeit – Entwurf

Stand: freigegeben von Dennis (2026-12-12), von master 3faa48f7.

## Absicht

TP 10 „Prüfen und Messen“ ist mit den Paketen 1–3 gemergt. Dennis will **vor dem nächsten Release** alle noch offenen TP-10-Punkte erledigt haben, weil ein externer Tester die App bekommt. Maßstab (Dennis, 2026-12-12): **die beste Erfahrung für den Benutzer**, auch wo sie von Fusion abweicht.

Quellen der Punkte:
- Handtest Paket 2 (Vault-Notiz „2026-12-12 TP10 Handtest Paket 2“), Befunde 1–5;
- Folgepunkte (a)–(d) und Z-10h-1 in `docs/superpowers/offene-punkte.md` (Abschnitt „Isokurven (10h)“, Paket 3);
- kleine Punkte aus dem Abschlussreview von Paket 3;
- Rest-Handtest von Paket 3.

## Ziele

- Jeder Punkt unten ist behoben, getestet oder als begründete Entscheidung in `offene-punkte.md` vermerkt.
- Keine Verschlechterung: Volltest Windows und WSL grün, Messtests im Release ohne Rückschritt.

## Nicht-Ziele

- Fusion-Vergleich F1–F13: macht Dennis selbst.
- Neue Funktionen; Optik-Arbeiten aus TP 29.
- Spindel- und Horntorus als neue Grundkörper (`primitives.rs` verbietet `major ≤ minor` weiter).
- STEP-Import von Spindeltori: Der Leser überspringt sie weiter (`planora-step/src/read/geom.rs`, `step-r-torus-self-intersecting`). Spindeltori entstehen nur durch Drehen (`revolve.rs`, Bogen über die Achse hinaus) und Verrunden (`blend/analytic.rs`, Radius größer als der Abstand zur Achse).

## Anti-Ziele

- Ein Messwert, der falsch, aber plausibel aussieht. Lieber ungenau mit Hinweis als still daneben.
- Eine Kernel-Änderung (Z-10h-1), die Boolean, Verrunden oder STEP-Import verschlechtert.
- Das Release wartet auf die Kernel-Arbeit, obwohl alles andere fertig ist.

## Ansätze

- **A) Ein Zweig für alles:** nur ein Durchlauf von Prüfung und Handtest. Aber die riskante Kernel-Änderung hält alles andere auf.
- **B) Zwei Zweige – gewählt (Dennis, 2026-12-12):**
  - **Zweig 1 `feature/tp10-nacharbeit`:** Befunde, Folgepunkte (a)–(d), kleine Punkte.
  - **Zweig 2 `feature/tp10-spindeltorus`:** nur Z-10h-1.
  - Beide werden vor dem Release fertig, jeder mit eigenem Volltest, Handtest und Merge (nur auf „bitte mergen“).
  - Zweig 1 kann zuerst gemergt werden. Zweig 2 startet nach Zweig 1 von master, damit sich die Pakete nicht stören.

## Zweig 1 – Nacharbeit

### N1 Position und Abmessungen aus der genauen Geometrie (Befund 1)

- **Heute:** `state.rs` `make_body` nimmt `bounds_of(&mesh)`, also die Hülle des tesselierten Netzes. Das ergibt Abmessungen 29,95 statt 30 beim Zylinder r 15. Ein Körper, der über die Positionsfelder verschoben wird, landet etwa 0,025 mm daneben (`properties.rs` `body()`, `moved = to - min`).
- **Soll:** Für B-Rep-Körper kommen „Position x/y/z“ und „Abmessungen“ aus der genauen Geometrie. Ein Zylinder r 15 zeigt 30,000 × 30,000. Wer die Position auf 5 setzt, bekommt einen Körper, dessen genaue Hülle bei 5,000 beginnt.
- **Neue Funktion im Kernel:** eine öffentliche, genaue Hülle eines `Solid`. Sie ist die Vereinigung aus:
  - (1) genauen Kantenhüllen (Kreis und Ellipse über ihre Scheitel, wie `planora-drawing/src/section.rs` `curve_bounds`);
  - (2) den Netzpunkten;
  - (3) den analytischen Extrempunkten im Inneren von Kugel- und Torusflächen, soweit sie innerhalb der beschnittenen Fläche liegen.
  - Für Freiformflächen reichen (1) und (2): Die Punkte liegen auf der Fläche, der Fehler ist also höchstens die Sehnenabweichung nach innen, nie nach außen.
  - Die Funktion meldet mit, ob die Hülle genau ist. Ist sie es nicht (Freiformfläche oder B-Spline-Kante beteiligt), stellen die Eigenschaften den Werten von „Abmessungen“ ein „≈“ voran. Die Positionsfelder bleiben eingebbar, ohne Zeichen. *(Entscheidung Claude, Builder-Check)*
  - `planora-drawing` soll danach dieselbe Funktion nutzen, wenn das ohne Änderung seiner Ergebnisse geht. Sonst bleibt es, wie es ist (Entscheidung des Umsetzers).
  - Unverändert bleiben ausdrücklich `planora-feature/src/plane_rect.rs` `solid_bounds` (Ebenen-Rechtecke) und `drawing_state.rs` `exact_bounds`. *(Entscheidung Claude, Builder-Check)*
- **Netzkörper** behalten die Netzhülle, denn ihr Netz *ist* die Geometrie.
- `Body.bounds` bleibt das, was das Zeichnen braucht. Die genaue Hülle wird getrennt geführt, damit Bildausschnitt, Auswahl und Ähnliches unverändert bleiben.
- **Tests:**
  - Zylinder r 15 hat Abmessungen 30 ± 1e-9.
  - Position setzen und danach die genaue Hülle prüfen.
  - Kugel r 20 hat 40 × 40 × 40.
  - Ein Quader mit verrundeter Kante ändert sich nicht.

### N2 Strg-Fang: sichtbar vor verdeckt (Befund 3)

- **Heute:** `measure_target.rs` `snapped` nimmt mit Strg den Kandidaten mit dem kleinsten Bildschirmabstand, ohne Tiefe. Von oben gesehen gewinnt beim Rohr der verdeckte Bodenkreis (z = 0) statt des Schnittkreises (z = 15).
- **Soll (Entscheidung Claude, auf Dennis' Vorgabe „beste Erfahrung“):**
  - **Kandidaten:** Heute zählen nur die Fangpunkte des einen Elements unter der Maus. Neu zählen dazu die Fangpunkte aller Kanten, Schnittkanten und Kreisflächen, deren Fangpunkt auf dem Bildschirm höchstens **12 px** vom Cursor liegt. Mit Strg gilt zusätzlich weiter das Element unter der Maus mit unbegrenzter Reichweite. Das ganze Modell wird nicht durchsucht; die Kandidaten kommen aus den Kanten, deren Bildschirmhülle den 12-px-Kreis berührt. *(Builder-Check)*
  - **Sichtbarkeit eines Punkts:** Ein Punkt auf der Geometrie (Ende, Mitte) wird an sich selbst geprüft. Ein Kreismittelpunkt erbt die Sichtbarkeit seines Kreises: sichtbar, wenn mindestens einer von 16 gleich verteilten Punkten des Kreises sichtbar ist. Mittelpunkte von Schnittkreisen sind immer sichtbar. *(Builder-Check)*
  - Unter den Kandidaten, deren Bildschirmabstand höchstens **4 px** über dem besten liegt, gewinnt ein **sichtbarer** vor einem verdeckten.
  - Unter mehreren sichtbaren gewinnt der kleinste Bildschirmabstand, bei Gleichstand der näher zur Kamera.
  - „Sichtbar“ prüft dieselbe Tiefe wie `section_edge_under`/`visible` (mit `depth_tolerance`). Eine Schnittkante liegt auf der Schnittfläche und gilt als sichtbar.
  - Ohne Strg (8-px-Reichweite) gilt dieselbe Regel.
  - Liegt nur ein verdeckter Kandidat in Reichweite, wird er weiter gefangen. Man kann also weiterhin auf verdeckte Punkte zielen, wenn nichts Sichtbares daneben liegt.
- **Doku:** Die Regel „Bildschirmabstand statt 3D-Nähe“ wird ergänzt, in `offene-punkte.md` (E2-118 und folgende) und in `docs/funktionen.md`.
- **Tests:**
  - Rohr mit Schnitt z = 15 von oben: Strg nahe der Mitte fängt (cx, cy, 15).
  - Ohne Schnitt fängt es die obere Kreismitte.
  - Ein einzelner verdeckter Punkt wird weiter gefangen.

### N3 Abstandspfeil beim Umkehren (Befund 2)

- **Entscheidung, keine Änderung:** Der Pfeil ist der Abstandsgriff. Ziehen in Pfeilrichtung vergrößert den Abstand.
- Würde er sich beim Umkehren mitdrehen, bewirkte dieselbe Mausbewegung danach das Gegenteil. Welche Seite weggeschnitten ist, zeigt das Modell selbst.
- Wird als „Entscheidung, kein offener Punkt“ in `offene-punkte.md` (10c) eingetragen.

### N4 Griffe unter der Maus deutlich hervorheben (Befund 4)

- **Heute:** `plane_grip.rs` `paint_one` hellt nur um 40 % auf und verbreitert von 2 auf 3 px. Im Hellmodus ist das kaum zu sehen.
- **Soll:** Ein heißer Griff ist auf einen Blick erkennbar, im Dunkel- und im Hellmodus:
  - Strichbreite 2 → 4 px;
  - Pfeilspitzen und Kreisscheibe um 40 % größer;
  - dazu ein weicher Halo (breiterer, halbdurchsichtiger Strich darunter) in der Auswahlfarbe.
- Gilt für alle `PlaneGrip`-Griffe, nicht nur im Querschnitt.
- **Test:** `paint_one` liefert für heiß andere Breiten und Größen als für kalt (über eine reine Funktion, die die Maße liefert).

### N5 Netz importieren prüft neu (Befund 5)

- **Heute:** Wird eine Datei auf der Platte geändert und im offenen Fenster erneut gewählt, bleibt die alte Prüfung stehen. Erst nach dem Schließen und Öffnen stimmt sie. Ein Cache nach Pfad gibt es in `import_dialog.rs` nicht. Die Ursache liegt vermutlich in `FileChooser`: Ein zweites Wählen derselben Datei meldet kein `Chosen`.
- **Soll:** Jedes Wählen einer Datei, auch derselben, liest und prüft neu.
- Zuerst die Ursache finden, dann beheben.
- **Test:** dieselbe Datei zweimal wählen und dazwischen ändern; danach zeigt die Prüfung den neuen Stand.

### N6 (a) Netzkrümmung nur bei Bedarf, mit Cache

- **Heute:** `planora-render/src/analysis.rs` `build_analysis` ruft `mesh_vertex_curvatures` für jeden Netzkörper bei jedem Neubau, im UI-Faden und für alle Analysearten. Das kostet etwa 57 ms je 100 000 Ecken.
- **Soll:**
  - Rechnen nur, wenn eine Analyse die Krümmung braucht (Krümmungskarte).
  - Ein Cache je Netz (Schlüssel: Netzkennung und Netzstand). Er wird verworfen, wenn sich das Netz ändert.
  - Zebra, Entformung und Isokurven rechnen keine Krümmung mehr.
- **Test:**
  - Ein Zähler bzw. eine Testhilfe zeigt: Zebra auf einem Netzkörper ruft keine Krümmung.
  - Zwei Neubauten mit Krümmungskarte rechnen einmal.

### N7 (b) `plan_upload` kennt die Texturgrenze

- **Heute:** `analysis.rs` `plan_upload` prüft Puffer- und Bindungsgrenzen, aber im Rückfall (`vertex_evals`) nicht die Höhe der Eckenwert-Textur (`gpu.rs` `vertex_eval_size`, `max_texture_dimension_2d`). Große Modelle auf alter GL-Grafik werden ganz grau, statt hintere Körper wegzulassen.
- **Soll:** `plan_upload` rechnet die Texturhöhe mit und lässt Körper weg wie bei den anderen Grenzen. Die bestehende Warnung „nicht alle Körper“ erscheint.
- **Test:** reine Funktion mit künstlich kleiner `max_texture_dimension_2d`. Die Planung nimmt weniger Körper, keiner wird grau.

### N8 (c) Kämme und Isolinien ohne Ruckeln

- **Heute:** `shape_view.rs` `strokes()` baut je Bild alle Strich-Eckpunkte neu (`push_stroke`). 1000 gekrümmte Kämme kosten 31 ms je Bild (13,6 ms Linien, 10,5 ms Hüllen, 6,6 ms Zähne).
- **Soll, als Messziel** *(Nachweis: Dennis' Release-Messung im Handtest; der Messtest gibt Zahlen aus, prüft aber keine Schwelle, wie die bestehenden – Entscheidung Claude, Builder-Check)*:
  - **≤ 4 ms je Bild** für 1000 Flächen mit gekrümmten Kämmen, im Release auf Dennis' Rechner, sowohl bei stehender Ansicht als auch beim Drehen.
  - Die Messung kommt als Messtest in `tests/stroke_timing.rs` (Release, wie die bestehenden), mit einem zweiten Fall „Drehen“, bei dem sich die Kamera jedes Bild ändert.
- **Weg (Entscheidung Claude, Builder-Check):** Die Bildschirmbreite der Striche wandert in den Shader (`stroke.wgsl`). Die CPU liefert Weltpunkte nur einmal je Geometriestand, im Grafikspeicher gehalten. Ein Cache je Ansicht allein hilft beim Drehen nicht und reicht deshalb nicht.
  - Umfang: die Striche aus `shape_view.rs` (Kämme, Hüllen, Isolinien). Skizzen, Raster und Profile dürfen den alten Weg behalten, wenn der Umbau dort mehr Risiko als Nutzen bringt.
  - Die Schnittebene wird im Shader angewendet (Verwerfen hinter der Ebene) statt auf der CPU, soweit `cut_drawn` damit gleich bleibt. Kämme mit Fuß auf der weggeschnittenen Seite fallen weiterhin ganz weg; das bleibt auf der CPU, je Geometrie- und Schnittstand.
- Tiefenversatz, Kantenglättung und Schnittebene bleiben wie heute; die bestehenden Tests in `shape_view.rs` und `shape_section.rs` bleiben grün.

### N9 (d) Pipeline-Bau beim Start

- **Heute:** `GpuScene::install` (`app.rs`) baut alle Pipelines beim Start im UI-Faden. Im Debug-Testbau dauert das kalt etwa 2 min. Einen `PipelineCache` gibt es nicht.
- **Vorgehen:**
  1. Zuerst im Release-Bau messen: kalter Start (mit gelöschtem Treiber-Shader-Cache, ohne Neustart) und warmer Start, unter Windows; WSL (GL/llvmpipe) wird gemessen und nur vermerkt. *(Entscheidung Claude, Builder-Check)*
  2. Liegt Windows kalt und warm unter **0,5 s**, wird nur die Messung in `offene-punkte.md` vermerkt und nichts umgebaut.
  3. Sonst: Die Analyse-Pipelines (Analyse, Zugänglichkeit, Kappen) werden erst beim ersten Gebrauch gebaut, nicht beim Start. Wo das Backend es kann (Vulkan), kommt ein wgpu-`PipelineCache` in `LOCALAPPDATA\PlanoraCAD\cache` dazu.
  4. Das Zeichnen der Körper muss sofort gehen.
- **Test:** Die Messung als Protokoll im Plan bzw. Notiz. Bei Umbau ein Test, dass die Analyse-Pipeline vor dem ersten Gebrauch nicht existiert und danach schon.

### N10 Kleine Punkte aus dem Review

1. **Rückgängig/Wiederholen bei gelöschter Analyse (`inspect_windows.rs` `edited_gone`):**
   - Kommt die bearbeitete Analyse durch Strg+Y (oder Strg+Z) zurück, während das Fenster noch offen ist, verbindet sich das Fenster wieder mit ihr. Der Hinweis „gelöscht“ verschwindet, und OK legt keine zweite Analyse an.
   - Gilt in allen sieben Analysefenstern.
   - Test je Fenster über den gemeinsamen Helfer.
2. **Veraltete Auftragsparameter (`isocurve_cache.rs`):** Entscheidung, keine Änderung. Ein laufender Auftrag rechnet höchstens einmal zu Ende, und das Ergebnis wird verworfen. Das kostet Rechenzeit, zeigt aber nie Falsches. Ein Teilabbruch würde den Cache verkomplizieren. Vermerk in `offene-punkte.md`.
3. **Sofortbild beim Neuversuch (`app.rs`, Zustand `Retry`):**
   - Neuzeichnen wird nur angefordert, solange das Fenster sichtbar ist.
   - Bei minimiertem Fenster bleibt der Zustand stehen, bis wieder gemalt wird, ohne Dauerschleife.
4. **Negativtest `access_bookkeeping_idle`:** Karten mit Ebenen und ohne Textur ergeben `false`.
5. **`GpuFace` (`surface_eval.wgsl`):**
   - Kommentar an der Struktur: Sie muss genau 128 B bleiben; ein neues Feld kann den llvmpipe-Fehler zurückbringen.
   - Der Kommentar zur Grenze nennt sie als belegt nur für `basis_d2` (132 B).
6. **Rennen in `settle` (`tests/side_field_width.rs`):** `settle` gilt erst als fertig, wenn zwei Bilder hintereinander keinen Auftrag hatten. Zusätzlich darf kein Text „rechnet“ enthalten.
7. **800×600 in Kommentaren:** Der Dateikopf von `tests/side_field_width.rs` und die übrigen Kommentare, die Prüfungen bei 800×600 nennen, werden auf 1920×1080 als Prüfauflösung umgeschrieben. Sie nennen keine kleinen Fenster mehr als Ziel. Testcode, der kleine Fenster absichtlich prüft, bleibt.

### Handtest Zweig 1

Nach dem Volltest, auf Dennis' Go:
- N1, N2, N4 und N5 an den Beispielen aus dem Handtest Paket 2;
- Kollision (Ring in Nut, Freiform-Gegenstücke), aus Paket 2 noch offen;
- Rest von Paket 3:
  - Vorzeichen der Entformschräge an einem Quader;
  - Ruckeln bei großen Modellen (N8);
  - Startzeit (N9).
- Nicht von Hand erzwingbar und darum nur über Tests abgedeckt: OOM-Schaltfläche, GL-Rückfall unter Linux. Das wird so vermerkt.

## Zweig 2 – Spindeltorus (Z-10h-1)

- **Heute:**
  - `geometry.rs` `Surface::pole_vs()` liefert für den Torus `[]`.
  - Bei einem Spindeltorus (minor > major) endet der Profilbogen aber auf der Achse, bei v = ±acos(−major/minor). Dort ist ein Pol.
  - `boolean/uv.rs` legt deshalb keine Polstrecke ein; Isolinien in V fehlen.
  - Aufrufer von `pole_vs`:
    - Boolean (`breaks.rs`, `split.rs`, `uv.rs`);
    - Verrunden (`blend/overlap.rs`);
    - STEP-Import (`seam.rs`, `topo.rs`, `weld.rs`); dort kommt heute kein Spindeltorus an.
- **Soll:**
  - `pole_vs()` liefert für Spindeltori die beiden Pol-v-Werte. Für normale Tori (minor < major) bleibt es `[]`.
  - Horntorus (minor = major): Pol bei v = π, genau ein Wert. Falls das Probleme macht, wird er wie bisher behandelt und das vermerkt.
- **Absicherung zuerst:** Bevor `pole_vs` geändert wird, kommen Tests, die das heutige Verhalten an allen Aufrufern festhalten:
  - Körper aus Drehen mit Spindeltorus-Fläche (Bogen über die Achse);
  - Boolean mit so einem Körper;
  - Verrunden, das eine Spindeltorus-Fläche erzeugt, und Verrunden daneben;
  - die STEP-Testdateien lesen unverändert (der Import selbst sieht keine Spindeltori).
  - Danach dürfen sich nur die erwarteten Ergebnisse ändern: Isolinien vorhanden, Netze geschlossen.
- **Tests:**
  - `surface_ops.rs`: Spindeltorus liefert zwei Pole, normaler Torus keine.
  - Isolinien in V auf einer Spindeltorus-Fläche vorhanden.
  - Alle STEP-Testdateien lesen wie vorher; der Validator ist grün; der STEP-Export eines gedrehten Spindeltorus-Körpers bleibt wie heute.
- **Rückzug:** Zeigt sich, dass ein Aufrufer mit dem neuen Pol nicht umgehen kann und das nicht im Rahmen zu lösen ist, bleibt `pole_vs` unverändert. Dann bekommt nur der Isolinien-Weg eine eigene Polbehandlung. Das wird vermerkt.
- **Handtest:** Ein Bogen wird über die Achse hinaus gedreht. An der Spindeltorus-Fläche werden die Isokurven angesehen. Danach wird eine Boolesche Operation damit gemacht.

## Rahmen für beide Zweige

- Texte nur über `tr!`/`msg!` in de und en.
- Kommentare deutsch.
- Prüfen mit `tools/pruefung.ps1` und `-Linux`.
- Bestandsliste in `offene-punkte.md` pflegen; jeder Punkt bekommt seinen Vermerk.
- Ubuntu bleibt unterstützt.
- Kein Dateiformatwechsel nötig. Nichts davon steht im `Snapshot`.

## Dem Umsetzer überlassen

- Wo genau die genaue Hülle im Kernel liegt und wie sie gecacht wird.
- Weg für N8 (Cache oder Shader), solange das Messziel erreicht wird.
- Form der Testhilfen (Zähler, reine Funktionen).
