# Teilprojekt 10b – Material und physikalische Eigenschaften

Stand: 2026-11-25, Zweig `feature/material`. Vorgänger: 10a Messen (gemergt 9f7f5a52).
Einordnung: [Teilprojekte Prüfen und Messen] im Vault, Zeile 10b.

## 1. Absicht

Jeder Körper bekommt ein physikalisches Material mit Dichte. PlanoraCAD zeigt daraus Masse,
Schwerpunkt und Trägheit, genau gerechnet auf der echten Geometrie, so wie Fusion im Fenster
„Eigenschaften“ und mit dem Befehl „Schwerpunkt“. Dennis nutzt das für alles Gängige: Metallteile,
3D-Druck (Filament, Harz), Holz und Sonstiges (Glas, Beton, Gummi). Masse und Werkstoff sollen auch
in der Stückliste der Zeichnung stehen.

Maßstab für das Verhalten ist Fusion (Hilfe zu „Physical Material“, „Center of Mass“, „Properties“).
Wo PlanoraCAD bewusst abweicht, steht es in §12.

## 2. Ziele

1. **Materialbibliothek** im Programm mit öffentlichen Dichtewerten (Liste in §5), in vier Gruppen:
   Metalle, Kunststoffe und 3D-Druck, Holz und Holzwerkstoffe, Sonstiges.
2. **Eigene Materialien** (Dennis' Wahl 2A): ein Material kopieren, umbenennen, Dichte ändern. Gilt
   in allen Projekten und wird in jedes Projekt kopiert, das es nutzt.
3. **Fenster „Physisches Material“** (Menü Ändern) wie Fusion: Abschnitte „In diesem Entwurf“ und
   „Bibliothek“, Zuweisen per Ziehen auf Körper im Ansichtsfenster oder Browser.
4. **Standardmaterial**: Jeder Körper ohne eigene Zuweisung hat das Standardmaterial des Dokuments
   (neu: aus den Einstellungen, ab Werk „Stahl“ wie Fusion).
5. **Fenster „Eigenschaften“** (Rechtsklick auf Körper) wie Fusion: Masse, Volumen, Dichte, Fläche,
   Begrenzungsrahmen, Schwerpunkt, Trägheitsmomente am Schwerpunkt und am Ursprung,
   Hauptträgheitsmomente und Hauptachsen, Rechengenauigkeit. Mehrere Körper zusammen.
6. **Genaue Rechnung** (Dennis' Wahl 1A): alle Werte als Flächenintegrale über die echten B-rep-
   Flächen, nicht über das Anzeigenetz. Das „≈“ im Eigenschaftenfeld fällt für B-rep-Körper weg.
7. **Befehl „Schwerpunkt“** (Menü Prüfen): Symbol im Modell, Eintrag im neuen Browser-Ordner
   „Analyse“, assoziativ, gespeichert, als Fangpunkt beim Messen nutzbar.
8. **Stückliste und Schriftfeld**: Werkstoff je Zeile automatisch aus dem Material der Körper.
9. **Dateiformat 25** mit Materialien, Zuweisungen, Standardmaterial und Schwerpunkt-Analysen.

## 3. Nicht-Ziele (kommen später)

- Erscheinungsbild (Farbe, Textur). Das Material ändert die Körperfarbe in 10b **nicht**; das kommt
  im eigenen Schritt „Erscheinungsbild“ nach 10b.
- Material an Komponenten und Vererbung über Komponenten (gibt es erst mit Teilprojekt 17).
- Mechanische Kennwerte (E-Modul, Festigkeit, Wärme) und Simulation.
- Füllgrad beim 3D-Druck. Fusion rechnet ihn auch nicht ein; Masse gilt für massives Material.
- Materialien aus Dateien laden (STEP-Materialangaben, Bibliotheken anderer Programme).
- Schriftfeld-Feld „Gewicht“ automatisch füllen (bleibt Blatt-Text wie heute).

## 4. Anti-Ziele

- Keine Autodesk-Bibliothek, keine Namen oder Werte aus Fusion-Materialdateien. Jede Dichte in der
  Datenliste hat eine öffentliche Quelle (Lehrbuch-/Normwert, Wikipedia, Datenblatt eines
  Filamentherstellers) in einer Spalte daneben.
- Keine Werte, die genau aussehen, aber aus dem Netz kommen: Wo nur genähert wird (Netz-Körper),
  steht „≈“ davor.
- Das Fenster darf beim Rechnen nicht einfrieren (Hintergrundrechnung wie bei Messen).

## 5. Materialbibliothek

Neue Datei `crates/planora-material/data/materials.txt` (Plan: Textliste statt TOML, keine neue Abhängigkeit) (eigenes kleines Crate `planora-material`
mit Bibliothek, Einheiten und Typen; kein UI). Je Eintrag: feste Kennung (`steel`, `pla`, …),
Gruppe, Dichte in kg/m³, Quelle; Namen über `tr!` (de/en, Schlüssel `material-<kennung>`).

Startliste (Dichte in g/cm³; Umsetzer prüft jeden Wert gegen die genannte Art von Quelle und trägt
die Quelle ein; Abweichung bis ±2 % zum Wert hier ist erlaubt, wenn die Quelle es so sagt):

- **Metalle:** Stahl 7,85 · Edelstahl 1.4301 7,90 · Gusseisen 7,20 · Aluminium 6061 2,70 ·
  Aluminium 7075 2,81 · Aluminiumguss AlSi10Mg 2,68 · Kupfer 8,96 · Messing CuZn37 8,44 ·
  Bronze CuSn8 8,80 · Titan Ti-6Al-4V 4,43 · Zink 7,14 · Magnesium AZ31 1,77 · Blei 11,34 ·
  Silber 10,49 · Gold 19,32
- **Kunststoffe und 3D-Druck:** PLA 1,24 · PETG 1,27 · ABS 1,04 · ASA 1,07 · TPU 95A 1,21 ·
  PA12 1,01 · PA6 1,14 · PC 1,20 · PP 0,90 · PE-HD 0,95 · POM 1,41 · PMMA 1,18 · PVC hart 1,40 ·
  Harz (Standard, SLA) 1,18 · PLA-CF 1,29 · PETG-CF 1,30
- **Holz und Holzwerkstoffe:** Fichte 0,47 · Kiefer 0,52 · Buche 0,72 · Eiche 0,69 · Birke 0,65 ·
  Ahorn 0,65 · Balsa 0,16 · Sperrholz Birke 0,68 · MDF 0,75 · Spanplatte 0,65 · OSB 0,62
- **Sonstiges:** Glas (Kalk-Natron) 2,50 · Beton 2,40 · Granit 2,70 · Gummi (NR) 1,20 ·
  Silikon 1,10 · Kork 0,24 · CFK 1,60 · GFK 1,90 · Keramik (Aluminiumoxid) 3,95 · Wasser 1,00

**Eigene Materialien** liegen in `config.json` (neuer Abschnitt `materials`, nachsichtig gelesen
wie `MeasureConfig`): Kennung `user-<zufällig>`, Name, Dichte, Gruppe „Eigene“. Erzeugt über
Rechtsklick auf ein Material → „Kopieren und bearbeiten …“: kleines Fenster mit Name (Pflicht,
eindeutig) und Dichte (> 0, in g/cm³; Eingabe auch mit Einheit wie bei Maßfeldern, z. B.
`1250 kg/m^3`). Eigene Materialien lassen sich in der Bibliothek umbenennen, ändern und löschen.

## 6. Material im Dokument

- Das Dokument führt eine Liste **„In diesem Entwurf“**: alle Materialien, die das Dokument nutzt,
  je mit Kennung, Name und Dichte als **Kopie**. Dadurch rechnet eine Datei auf jedem Rechner gleich,
  auch ohne die eigenen Materialien des Erstellers. Bibliotheksmaterialien speichern Kennung und
  Dichte; ist die Kennung bekannt, wird der Name in der aktuellen Sprache gezeigt.
- **Standardmaterial des Dokuments**: neue Dokumente übernehmen es aus der Einstellung
  „Standardmaterial“ (Einstellungen, Bereich Allgemein; ab Werk Stahl). Dateien vor Format 25
  bekommen Stahl. „Kein Eintrag“ in der Datei heißt Stahl. Ändern: Material im Fenster auf den Dokumentknoten (oberster Browser-Eintrag)
  ziehen, wie in Fusion auf die Stammkomponente.
- **Zuweisung je Körper**: `BTreeMap<BodyKey, MaterialKennung>` im Snapshot, neben
  `parts_overrides`. Fehlt ein Eintrag, gilt das Standardmaterial. Ein Körper, der durch eine
  Änderung wegfällt, verliert seinen Eintrag beim nächsten Speichern nicht stillschweigend: die
  Zuweisung bleibt am `BodyKey` stehen, so wie `parts_overrides` es heute tun.
- Ein Material im Abschnitt „In diesem Entwurf“ bearbeiten (Rechtsklick → „Bearbeiten …“, nur bei
  eigenen) ändert die Dichte für alle Körper des Dokuments; die Bibliothek bleibt unverändert.
  „Aus dem Entwurf entfernen“ geht nur für unbenutzte Materialien (Standardmaterial zählt als
  benutzt).
- Jede Zuweisung und Änderung ist **ein** Rückgängig-Schritt mit Namen („Material zuweisen“,
  „Standardmaterial ändern“, „Material bearbeiten“) in `undo_labels.rs`.
- Netz-Körper (STL, `BodyKind::Mesh`) bekommen ebenfalls ein Material (Abweichung, §12.3).
- **Format nur bei Bedarf** (wie bisher, `required_format`): Eine Datei wird nur dann Format 25,
  wenn sie Material- oder Analysedaten braucht: eine Zuweisung, ein Standardmaterial außer Stahl,
  ein anderes Material im Entwurf als Stahl oder eine Schwerpunkt-Analyse. Sonst bleibt sie im
  bisherigen Format und bytegleich. Ein neues Dokument mit Standardmaterial PLA ist also sofort 25.
- Schwerpunkt-Analysen sind eine eigene Liste im Snapshot, kein Feature der Zeitleiste (wie Fusion).

## 7. Fenster „Physisches Material“

Menü **Ändern → Physisches Material**, außerdem Rechtsklick auf einen Körper im Browser oder im
Modell → „Physisches Material …“. Befehl in der Tastenbelegung ohne Standardtaste (änderbar).
Andockbar und frei wie die übrigen Fenster.

```
┌ Physisches Material ───────────────── ✕ ┐
│ [Suchen …                           ]   │
│ ▾ In diesem Entwurf                     │
│    ■ Stahl              7,850 g/cm³  ★  │  ★ = Standardmaterial
│    ■ PLA                1,240 g/cm³     │
│ ▾ Bibliothek                            │
│   ▸ Metalle                             │
│   ▾ Kunststoffe und 3D-Druck            │
│      ■ PETG             1,270 g/cm³     │
│      …                                  │
│   ▸ Holz und Holzwerkstoffe             │
│   ▸ Sonstiges                           │
│   ▸ Eigene                              │
│                              [Schließen]│
└─────────────────────────────────────────┘
```

- **Ziehen** eines Eintrags auf einen Körper im Ansichtsfenster (Treffer über die Auswahl von
  Messen/Viewport) oder im Browser weist zu; der Körper unter dem Zeiger wird beim Ziehen
  hervorgehoben. Sind Körper ausgewählt und der Zielkörper gehört dazu, bekommen alle ausgewählten
  das Material (Fusion: vorab markieren, dann zuweisen).
- Ziehen auf den Dokumentknoten setzt das Standardmaterial.
- Nach der ersten Zuweisung wandert ein Bibliotheksmaterial nach „In diesem Entwurf“.
- Suche filtert beide Abschnitte nach Namen (Groß/klein egal, Teilwort).
- Tooltip je Eintrag: Name, Dichte in g/cm³ und kg/m³, Quelle (nur Bibliothek).
- „Schließen“ und Esc schließen; das Fenster ist kein Befehl, der andere Werkzeuge beendet.

## 8. Fenster „Eigenschaften“

Rechtsklick auf einen oder mehrere Körper (Browser oder Modell) → **Eigenschaften**. Zeigt die
Werte der Auswahl; ändert sich die Auswahl, solange das Fenster offen ist, folgt es ihr nicht
(wie Fusion: Fenster gilt für das, worauf geklickt wurde). Änderungen am Modell rechnen neu.

```
┌ Eigenschaften ──────────────────────────────── ✕ ┐
│ Allgemein                                         │
│   Name           Extrusion1                       │
│   Material       PLA                              │
│ Physikalisch               Genauigkeit [Hoch ▾]   │
│   Masse          12,345 g                         │
│   Volumen        9955,645 mm³                     │
│   Dichte         0,001 g/mm³                      │
│   Fläche         2 634,000 mm²                    │
│   Welt X / Y / Z 10,000 / 20,000 / 30,000 mm      │
│   Schwerpunkt    5,000 / 10,000 / 15,000 mm       │
│ ▸ Trägheit am Schwerpunkt (g·mm²)  Ixx Ixy Ixz …  │
│ ▸ Trägheit am Ursprung (g·mm²)                    │
│ ▸ Hauptachsen                                     │
│                         [In Zwischenablage] [OK]  │
└───────────────────────────────────────────────────┘
```

- **Mehrere Körper**: Masse, Volumen, Fläche addiert; Schwerpunkt massengewichtet; Trägheit über
  Steiner auf den gemeinsamen Schwerpunkt; Dichte = Masse/Volumen (bei gleichem Material die
  Materialdichte); Material „verschieden“, wenn nicht alle gleich; Name „n Körper“.
- **Einheiten** nach Längeneinheit des Dokuments: mm → g, mm³, g/mm³, mm², g·mm²; cm → g, cm³,
  g/cm³; m → kg, m³, kg/m³; Zoll → lb, in³, lb/in³, lb·in². Drei Nachkommastellen, Zahlenformat
  aus `planora_i18n` (Dezimalkomma auf Deutsch).
- **Welt X/Y/Z**: Ausdehnung des achsparallelen Begrenzungsrahmens in Weltkoordinaten (genau aus der
  Geometrie: Kanten- und Flächenextreme, nicht aus Netzpunkten).
- **Trägheit**: volle 3×3-Tensoren (Ixx, Iyy, Izz und Deviationsmomente mit Vorzeichen-Konvention
  Ixy = −∫xy dm, wie Fusion und Lehrbuch) am Schwerpunkt und am Ursprung.
  **Hauptachsen**: drei Hauptmomente aufsteigend und ihre Einheitsvektoren (Eigenwerte und
  -vektoren des Schwerpunkt-Tensors; bei gleichen Momenten beliebige orthogonale Basis, Vorzeichen
  so, dass die größte Komponente positiv ist).
- **Genauigkeit** Niedrig / Mittel / Hoch / Sehr hoch (Fusion hat die gleiche Wahl; ab Werk
  **Hoch**, gemerkt in `config.json`): relative Zielgenauigkeit 1e-3 / 1e-5 / 1e-8 / 1e-10.
- **In Zwischenablage**: alle Zeilen als Text (Bezeichnung Tab Wert Einheit), wie die Werte beim
  Messen.
- Netz-Körper: dieselben Zeilen mit „≈“ und Hinweis „aus dem Netz gerechnet“; bei offenem Netz
  statt Volumen, Masse, Schwerpunkt und Trägheit „–“ mit Hinweis „Netz ist nicht geschlossen“.
- Das bestehende **Eigenschaftenfeld** (Seitenleiste, `properties.rs`) zeigt für Körper zusätzlich
  Material und Masse und nutzt dieselbe genaue Rechnung (ohne „≈“ bei B-rep).

## 9. Befehl „Schwerpunkt“

Menü **Prüfen → Schwerpunkt** (Befehl ohne Standardtaste, änderbar). Kleines Befehlsfenster:
Auswahlfeld „Körper“ (einer oder mehrere, nur Körper), OK / Abbrechen. Vorauswahl wird übernommen.

- OK legt eine **Analyse** „Schwerpunkt1“, „Schwerpunkt2“ … im neuen Browser-Ordner **„Analyse“**
  an (Ordner erscheint, sobald es eine Analyse gibt; 10c Querschnitt nutzt ihn später mit). Ein
  Rückgängig-Schritt.
- Im Modell: Schwerpunktsymbol (Kreis mit vier abwechselnd gefüllten Vierteln, feste
  Bildschirmgröße 16 px, Theme-Farben, immer im Vordergrund) am gemeinsamen Schwerpunkt der Körper.
- Klick auf das Symbol wählt es und zeigt im Eigenschaftenfeld die Koordinaten (Welt) und die
  Gesamtmasse; Tooltip zeigt die Koordinaten.
- **Assoziativ**: ändert sich ein Körper oder sein Material, rechnet das Symbol neu (Hintergrund).
  Fällt ein Körper weg, zählt nur der Rest; fallen alle weg, bleibt der Eintrag mit Warnsymbol und
  Tooltip „Keine Körper mehr vorhanden“.
- Browser-Rechtsklick: Ein-/Ausblenden (Auge), Bearbeiten (öffnet das Befehlsfenster mit der
  gespeicherten Auswahl), Umbenennen, Löschen. Ordner „Analyse“: Auge blendet alle aus.
- **Messen** (10a) bekommt das Symbol als Fangpunkt: ein Klick darauf wählt den Punkt; Abstände
  wie bei einem Eckpunkt.

## 10. Genaue Rechnung

Divergenzsatz über die Randflächen, relativ zum Bezugspunkt `o` = Mitte des Begrenzungsrahmens
(wie `planora-mesh/src/mass.rs`, gegen Auslöschung weit vom Ursprung). Mit `r = p − o` und der
äußeren Normale `n`:

- V = ⅓ ∮ r·n dA; erste Momente ∫ rᵢ dV = ½ ∮ rᵢ² nᵢ dA; zweite Momente ∫ rᵢ² dV = ⅓ ∮ rᵢ³ nᵢ dA
  und ∫ rᵢ rⱼ dV = ½ ∮ rᵢ² rⱼ nᵢ dA (i ≠ j). Fläche = ∮ dA.
- Jede Fläche über ihren Parameterbereich: `n dA = (S_u × S_v) du dv` mit Orientierung der Fläche
  im Körper. Der vorhandene NURBS-Weg aus 10a (`planora-measure/src/values.rs`: Zerlegung des
  beschnittenen UV-Gebiets in Dreiecke, Schnitt an Knotenlinien, adaptives Gauß/Duffy,
  `triangle_integral`) wird **verallgemeinert auf einen Integranden mit mehreren Komponenten** und
  für **alle** Flächenarten genutzt (Ebene, Zylinder, Kegel, Kugel, Torus, NURBS, Rotations- und
  Extrusionsflächen). Der Green-Kurzweg für den Flächeninhalt bleibt für `face_area` bestehen.
- Neue öffentliche Funktion in `planora-measure`:
  `mass_properties(solid: &Solid, tol: f64) -> Result<BodyMass, MassError>` mit Volumen, Fläche,
  Schwerpunkt, Tensor am Schwerpunkt, Begrenzungsrahmen, erreichter Genauigkeit. Dichte und Masse
  kommen in der App dazu (Masse = Dichte·V, Tensor·Dichte).
- Abbruchkriterium: adaptive Verfeinerung bis die geschätzte relative Abweichung des Volumens und
  der Spur des Tensors unter `tol` liegt. Erreicht eine Fläche das Ziel nicht (Grenze an
  Unterteilungen), wird der Wert trotzdem gezeigt und die Genauigkeitszeile sagt „nicht erreicht“.
- Netz-Körper: `planora_mesh::mass_properties` erweitert um zweite Momente (Spatprodukt-Formeln je
  Tetraeder), Fläche und Begrenzungsrahmen aus dem Netz.
- **Vorrang**: Richtigkeit vor Laufzeit. Ebenen, Zylinder, Kegel, Kugeln und Tori bekommen
  Gauß-Regeln mit fester, ausreichender Ordnung in Richtung der Erzeugenden (dort ist der Integrand
  ein Polynom bzw. eine glatte periodische Funktion), damit „Hoch“ ohne viel Verfeinerung erreicht
  wird; adaptiv wird vor allem an NURBS und an Beschnittkanten. Intern rechnet die Schätzung mit
  Reserve (Ziel `tol/10`).
- **Laufzeit-Ziele** (Release, ein Kern): Quader, Zylinder, Kugel < 5 ms bei „Hoch“; STEP-Teil mit
  rund 500 Flächen < 1 s bei „Hoch“. Rechnung als Hintergrund-Job (`planora-app/src/jobs.rs`),
  zwischengespeichert je Körper und Genauigkeit, verworfen bei Geometrieänderung. Verfehlt ein
  großes Teil das Laufzeitziel, bleibt die Genauigkeit; die gemessenen Zeiten kommen dann mit Grund
  in `offene-punkte.md` (wie bei 10a).

## 11. Stückliste und Schriftfeld

- Stückliste: Spalte „Werkstoff“ automatisch = Materialname der Körper der Zeile (mehrere
  verschiedene durch „, “ getrennt). Manuelle Überschreibung der Zelle bleibt wie heute.
- Schriftfeld „Material“: automatisch = Name, wenn alle sichtbaren Körper der Zeichnung dasselbe
  Material haben, sonst „verschieden“. Die bisherige Projektangabe „Werkstoff“ bleibt als
  Überschreibung erhalten: ist sie manuell gesetzt, gewinnt sie wie bisher (Schriftfeld und
  Stückliste).

## 12. Abweichungen und Entscheidungen (Claudes Entscheidungen, von Dennis prüfbar)

1. Material färbt den Körper nicht (Fusion: Physical Material bringt eine Farbe mit). Grund:
   Erscheinungsbild ist ein eigener Schritt; sonst ändern sich alle bestehenden Modelle farblich.
2. Material nur je Körper, Standardmaterial je Dokument statt Stammkomponente (keine Komponenten).
3. Netz-Körper bekommen Material und Näherungswerte mit „≈“ (Fusion zeigt für Netzkörper keine
   physikalischen Werte). Grund: STL-Teile für den 3D-Druck wiegen zu können.
4. Zuweisen per Ziehen wie Fusion; zusätzlich der Rechtsklick „Physisches Material …“ am Körper,
   der das Fenster öffnet (in Fusion gibt es diesen Eintrag ebenfalls im Kontextmenü).
5. Eigene Materialien in `config.json` statt eigener Bibliotheksdatei; Kopie im Dokument.
6. Genauigkeit ab Werk „Hoch“ (Fusion: „Niedrig“), weil die genaue Rechnung schnell genug ist.
7. Startliste der Materialien und Werte aus §5 sind Claudes Auswahl.
8. Ordner „Analyse“ kommt schon in 10b (Plan sah ihn in 10c vor), weil der Schwerpunkt ihn braucht.
9. Dateiformat 25 nur bei Bedarf, „kein Eintrag“ = Stahl (bisherige Regel des Projekts).
10. Richtigkeit hat Vorrang vor dem Laufzeitziel; Verfehlungen werden mit Zahlen dokumentiert.

## 13. Prüfung

Automatische Tests (Werte gegen geschlossene Formeln, relative Abweichung ≤ 1e-8 bei „Hoch“ wo
nicht anders gesagt; meldet eine Fläche dabei „nicht erreicht“, ist der Test rot):
- Quader 10×20×30, Zylinder, Kugel, Kegel(stumpf), Torus: V, Fläche, Schwerpunkt, Tensor.
- Quader und Kugel: Deviationsmomente betragsmäßig ≤ 1e-8·Spur (Fusion-Forumfehler „Würfel nicht
  diagonal“ darf nicht auftreten).
- Platte mit Loch (beschnittene Fläche), Rotationskörper aus NURBS-Profil gegen Pappus,
  NURBS-Freiformfläche gegen sehr feines Netz (≤ 1e-6).
- Körper 50 000 mm vom Ursprung: gleiche Werte wie am Ursprung (verschoben).
- Gedrehter Quader: Hauptmomente wie ungedreht, Hauptachsen = gedrehte Achsen.
- Zwei Körper mit verschiedenen Materialien: Summen, Schwerpunkt, Steiner.
- Netz-Körper (STL-Würfel) mit „≈“; offenes Netz → „–“.
- Format 25: Hin- und Rückweg; Dateien 1–24 laden mit Stahl und speichern ohne Material- und
  Analysedaten im alten Format bytegleich; mit Zuweisung, anderem Standardmaterial oder Analyse als 25.
- Rückgängig/Wiederholen für Zuweisen, Standardmaterial, Bearbeiten, Schwerpunkt anlegen/löschen.
- Stückliste und Schriftfeld: automatischer Werkstoff, gemischte Materialien, Überschreibung.
- Bibliothek: jede Kennung hat de- und en-Text und eine Quelle; Dichten > 0.
- Laufzeitziele aus §10 als Release-Test (ignoriert im Normallauf, wie bei Messen).

Handtest (vorher Go von Dennis): Material zuweisen per Ziehen (einzeln, Vorauswahl, Dokumentknoten),
eigenes Material anlegen und in neuem Projekt wiederfinden, Eigenschaften für einen und zwei Körper,
Einheiten mm und Zoll, Schwerpunkt anlegen, ändern, Fangpunkt beim Messen, Stückliste. Wenn
möglich Vergleich mit Fusion über eine STEP-Probe.

Lokal Windows und WSL (Ubuntu) voll, kein CI vor dem Merge; `cargo deny` für das neue Crate.

## 14. Etappen

1. Crate `planora-material`: Typen, Bibliothek (TOML im Binary eingebettet), Einheiten, Texte.
2. Genaue Rechnung `mass_properties` in `planora-measure` (verallgemeinerter Integrand) und
   Netz-Erweiterung in `planora-mesh`.
3. Dokument: Materialien im Entwurf, Standardmaterial, Zuweisungen, Rückgängig, Format 25.
4. Fenster „Physisches Material“ mit Ziehen, Suche, eigenen Materialien, Einstellung.
5. Fenster „Eigenschaften“ und Eigenschaftenfeld, Hintergrundrechnung, Zwischenablage.
6. Befehl „Schwerpunkt“, Ordner „Analyse“, Symbol, Fangpunkt in Messen, Format 25 Teil 2.
7. Stückliste und Schriftfeld.
8. Doku (README mit Windows und Ubuntu, `offene-punkte.md`, Wiki-Notizen), Abschlussprüfung.

## 15. Dem Umsetzer überlassen

- Innere Aufteilung des verallgemeinerten Integranden und der Fehlerschätzung.
- Genaue Darstellung des Ziehens (Zeiger, Hervorhebung), solange sie dem Theme folgt.
- Reihenfolge der Materialien innerhalb einer Gruppe (Vorschlag: wie in §5).
- Form der Fehlermeldungen, wenn eine Fläche nicht integrierbar ist (dann „–“ mit Grund im Tooltip).
