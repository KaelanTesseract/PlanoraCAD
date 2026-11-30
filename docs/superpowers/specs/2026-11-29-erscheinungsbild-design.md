# Erscheinungsbild (A) – leichte Vorversion

Stand: 2026-11-29, Zweig `feature/erscheinungsbild`. Vorgänger: 10b Material (gemergt 4e2b718f).
Gehört zu Teilprojekt 10 „Prüfen und Material“ (Gegenüberstellung Fusion: „Erscheinungsbild (A)“).

## 1. Absicht

Man soll im Modell auf einen Blick sehen, welcher Körper aus welchem Material ist (Dennis,
2026-11-29). Dafür reicht jetzt eine leichte Fassung: Farbe und ein einfacher Glanz. Echte
Materialoptik (Spiegelungen, Durchsicht, Holzbilder) kommt später mit „Rendern“ (TP 29) und wird
dann überarbeitet.

Dazu gehört eine Änderung an 10b (Dennis, 2026-11-29): **Ohne Zuweisung hat ein Körper kein
Material.** Es gibt kein still gesetztes Standardmaterial mehr; ein Material wird bewusst gewählt.

## 2. Ziele

1. **Materialfarbe:** Jeder Körper mit Material wird in der Farbe und Glanzstufe seines Materials
   gezeichnet (Stahl grau glänzend, Messing gelblich glänzend, PLA Kunststofffarbe matt, Buche
   hellbraun matt …). Körper ohne Material bleiben im heutigen Graublau.
2. **Einfacher Glanz:** Ein Glanzlicht (Blinn-Phong) mit drei Stufen: matt, seidig, glänzend.
   Metalle glänzen, Kunststoffe sind seidig oder matt, Holz und Stein matt.
3. **Fenster „Erscheinungsbild“** (Taste A, Menü Bearbeiten wie Fusion „Ändern“): Abschnitte
   „In diesem Entwurf“ und „Bibliothek“, Schalter **„Anwenden auf: Körper | Flächen“** wie
   Fusion. Ziehen eines Erscheinungsbilds auf einen Körper (Browser oder Modell) bzw. auf eine
   Fläche (Modell) überschreibt nur das Aussehen, nie die Masse.
4. **Eigene Farbe:** In der Bibliothek ein Eintrag „Eigene Farbe …“ mit Farbwähler und
   Glanzstufe; das Ergebnis liegt danach unter „In diesem Entwurf“ und lässt sich ziehen.
5. **Überschreiben entfernen:** Rechtsklick auf Körper → „Erscheinungsbild entfernen“ (Körper und
   alle seine Flächen zurück aufs Material); Rechtsklick auf eine überschriebene Fläche im Modell
   → „Erscheinungsbild der Fläche entfernen“.
6. **Kein Standardmaterial mehr still:** Ohne Zuweisung „kein Material“ – graublau, keine Masse,
   „–“ in Stückliste und Schriftfeld (Details §6).
7. Gespeichert in der Datei, Rückgängig je Schritt.

## 3. Nicht-Ziele

- Spiegelungen, Umgebung, Durchsicht (Glas wird nur als hellblaue Farbe gezeigt), Bilder und
  Maserung auf Flächen, Rauheitsregler, Abziehbilder: alles TP 29 „Rendern“.
- Erscheinungsbild an Komponenten (kommt mit TP 17).
- Austausch von Farben über STEP/3MF/OBJ (README nennt das schon als Grenze).
- Farben in Zeichnungen (Zeichnungen bleiben schwarz-weiß).

## 4. Anti-Ziele

- Keine Autodesk-Namen oder -Farbwerte aus deren Bibliothek; eigene Werte.
- Die bunten Körpermarken in Browser und Zeitleiste (`BODY_COLORS`) bleiben unverändert; sie
  sind keine Materialfarbe.
- Auswahl, Hervorhebung und Skizzenmodus-Dämpfung müssen auf jeder Farbe deutlich bleiben.

## 5. Aussehen und Bibliothek

- Ein **Erscheinungsbild** ist: Kennung, Name (über `tr!` bzw. eigener Name), Farbe sRGB,
  Glanzstufe `Matt | Seidig | Glänzend`.
- **Jedes der 52 Materialien** bekommt in `crates/planora-material/data/materials.txt` zwei neue
  Spalten: Farbe (`#rrggbb`) und Glanzstufe. Werte sind Claudes Wahl, typisch für das Material,
  untereinander gut unterscheidbar, auf hellem und dunklem Hintergrund lesbar. Eigene Materialien
  (10b) bekommen beim Anlegen ebenfalls Farbe und Glanz (Felder im Fenster „Kopieren und
  bearbeiten“, vorbelegt vom kopierten Material).
- **Erscheinungsbild-Bibliothek** (neue Datei `data/appearances.txt` im selben Crate), Gruppen:
  Lack (z. B. Weiß, Schwarz, Rot, Blau, Grün, Gelb, Orange, Grau; glänzend), Kunststoff
  (dieselben Farben seidig plus Transparentgrau), Metall (Stahl, Edelstahl gebürstet, Aluminium,
  Messing, Kupfer, Gold, Chrom; glänzend bzw. seidig), Sonstiges (Gummi schwarz matt, Holz hell,
  Holz dunkel, Beton). Rund 30 Einträge; genaue Liste Claudes Wahl.
- Graublau „kein Material“ bleibt der heutige Wert aus `Palette::face_base` (Theme hell/dunkel).

## 6. Kein Material (Änderung an 10b)

- `Document::body_material(key)` liefert `Option<Material>`: Zuweisung, sonst das
  **Dokument-Standardmaterial, falls bewusst gesetzt**, sonst `None`.
- Das Dokument-Standardmaterial ist ab Werk **leer**. Setzen bleibt möglich: Ziehen auf den
  Dokumentknoten (wie 10b) oder Einstellung „Standardmaterial“ für neue Dokumente, die jetzt ab
  Werk **„Kein Material“** steht (Auswahl: „Kein Material“ plus alle Materialien). „Entfernen“
  des Dokument-Standards: Rechtsklick auf den Dokumentknoten → „Standardmaterial entfernen“.
- Rechtsklick auf einen Körper → „Material entfernen“ (Zuweisung weg).
- Ohne Material:
  - Eigenschaftenfeld und Fenster „Eigenschaften“: Volumen, Fläche, Welt X/Y/Z und
    **geometrischer Mittelpunkt** (Volumenschwerpunkt) wie bisher; Material „–“; Masse, Dichte,
    Trägheit und Hauptachsen „–“ mit Hinweis „Kein Material zugewiesen“.
  - Mehrere Körper, gemischt mit/ohne Material: Volumen und Fläche summiert; Masse, Dichte,
    Trägheit „–“ mit Hinweis „Material fehlt bei: <Namen>“; Mittelpunkt wie beim Schwerpunkt-Befehl.
  - **Schwerpunkt-Befehl** (Dennis, 2026-11-29): alle gewählten Körper ohne Material → geometrischer
    Mittelpunkt (gleiche Dichte); alle mit Material → massengewichtet wie bisher; gemischt → kein
    Symbol, Eintrag mit Warnsymbol und Tooltip „Material fehlt bei: <Namen>“.
  - Stückliste: Werkstoff „–“; Zeile mit gemischt ohne/mit Material zeigt die vorhandenen Namen.
    Schriftfeld: Name bei einheitlichem Material, „verschieden“ bei mehreren, „–“ wenn keiner der
    sichtbaren Körper ein Material hat; manuelle Projektangabe gewinnt wie bisher.
- **Dateien:** „Kein Eintrag“ heißt jetzt „kein Material“ (nicht mehr Stahl). Dateien ≤ 24 hatten
  nie Material und bleiben bytegleich. Format-25-Dateien (nur seit dem 10b-Merge, unveröffentlicht)
  laden; Körper, die dort still Stahl waren, haben danach kein Material (bewusst hingenommen).
  Ein gesetztes Dokument-Standardmaterial wird jetzt auch dann gespeichert, wenn es Stahl ist.

## 7. Fenster „Erscheinungsbild“

Menü **Bearbeiten → Erscheinungsbild …**, Taste **A** (änderbar), Rechtsklick auf Körper →
„Erscheinungsbild …“. Andockbar (`dock_key("appearance")`), gleicher Aufbau wie „Physisches
Material“:

```
┌ Erscheinungsbild ──────────────────────── ✕ ┐
│ Anwenden auf: (•) Körper  ( ) Flächen        │
│ [Suchen …                              ]     │
│ ▾ In diesem Entwurf                          │
│    ■ Stahl (aus Material)        glänzend    │
│    ■ Lack Rot                    glänzend    │
│ ▾ Bibliothek                                 │
│   ▸ Lack  ▸ Kunststoff  ▸ Metall  ▸ Sonstiges │
│   ＋ Eigene Farbe …                           │
│                                  [Schließen] │
└──────────────────────────────────────────────┘
```

- Farbfeld je Zeile zeigt die Farbe mit angedeutetem Glanz; Tooltip: Name, Farbe (#rrggbb),
  Glanzstufe.
- **Ziehen** wie beim Material (Hervorhebung des Ziels beim Ziehen). „Körper“: Ziel ist der
  Körper unter dem Zeiger bzw. alle ausgewählten Körper (Strg+Klick, R4 aus 10b), wenn der Ziel-
  körper dazugehört. „Flächen“: Ziel ist die Fläche unter dem Zeiger.
- „In diesem Entwurf“ listet die Erscheinungsbilder der zugewiesenen Materialien („aus
  Material“) und alle benutzten Überschreibungen; Ziehen eines Eintrags aus „In diesem Entwurf“
  auf einen anderen Eintrag dort ersetzt ihn überall (Fusion „austauschen“); ein Schritt.
  Ersetzen übernimmt Farbe und Glanz der Quelle in den Ziel-Eintrag; der Ziel-Eintrag behält
  seine Kennung. Ist das Ziel ein Eintrag „aus Material“, ändert sich Farbe/Glanz der
  Material-Kopie im Dokument (alle Körper mit diesem Material, Masse unverändert); ist es eine
  Überschreibung, ändern sich alle Stellen, die sie nutzen.
- Zuweisen auf einen Körper lässt vorhandene Flächen-Überschreibungen dieses Körpers stehen (sie
  haben Vorrang). „Erscheinungsbild entfernen“ am Körper entfernt Körper- **und** alle
  Flächen-Überschreibungen des Körpers in einem Schritt; „Material entfernen“ fasst
  Erscheinungsbilder nicht an.
- „Eigene Farbe …“ öffnet ein kleines Fenster: Name (vorbelegt „Eigene Farbe #rrggbb“),
  Farbwähler, Glanzstufe (vorbelegt „Seidig“). Eigene Farben gelten nur im Dokument (unter
  „In diesem Entwurf“), nicht in den Einstellungen; bearbeiten und unbenutzte entfernen per
  Rechtsklick dort.
- Flächen ohne stabile Kennung (z. B. Netzkörper) können keine Flächen-Überschreibung bekommen:
  das Ziel wird beim Ziehen nicht hervorgehoben, Hinweis in der Statuszeile.

## 8. Vorrang und Zeichnen

- Farbe einer Fläche: Flächen-Überschreibung → Körper-Überschreibung → Material des Körpers →
  Graublau. Glanz folgt derselben Quelle.
- Hervorhebung (Auswahl, Hover, Kantenwahl) und Skizzenmodus-Dämpfung wirken wie bisher über der
  Farbe.
- Shader: Glanzlicht Blinn-Phong mit Blickrichtung (neue Uniform), Glanzstufe je Ecke; Stärke und
  Exponent je Stufe Claudes Wahl, so dass glänzend klar sichtbar, matt ohne Glanzlicht ist.
- Netzkörper bekommen Material- und Körper-Erscheinungsbild, keine Flächen-Überschreibung.

## 9. Dokument und Datei

- Snapshot: `appearances` mit benutzten Erscheinungsbildern (Kopien wie Materialien in 10b:
  Kennung, Name, Farbe, Glanz), Körper-Überschreibungen `BTreeMap<BodyKey, Kennung>`,
  Flächen-Überschreibungen `Vec<(BodyKey, feature::FaceRef, Kennung)>` (stabile Flächenmarke aus
  `planora-feature/src/refs.rs`). Findet sich eine Flächenmarke nach einer Änderung nicht mehr,
  bleibt der Eintrag stehen und wirkt nicht (wie bei Skizzen auf Flächen).
- Material-Kopien im Dokument (10b) bekommen Farbe und Glanz.
- **Format 27** (26 ist von Plug-ins belegt, Entscheidung R4) nur bei Bedarf: wenn Erscheinungsbild-Daten vorliegen oder eine Material-Kopie
  vom Bibliothekswert abweichende Farbe/Glanz hat; sonst bleibt die Datei im bisherigen Format.
  Reine Material-Zuweisungen bleiben Format 25.
- Rückgängig-Namen: „Erscheinungsbild zuweisen“, „Erscheinungsbild der Fläche zuweisen“,
  „Erscheinungsbild entfernen“, „Erscheinungsbild ersetzen“, „Material entfernen“,
  „Standardmaterial entfernen“.

## 10. Prüfung

Automatische Tests: Materialfarbe erscheint im Szenenpuffer; graublau ohne Material; Vorrang
Fläche > Körper > Material; Glanzstufe kommt im Puffer an; Ziehen auf Körper, Vorauswahl,
Fläche; Ersetzen in „In diesem Entwurf“; Entfernen; Rückgängig-Namen; Format 27 Hin/Rück, alte
Dateien bytegleich, 25 ohne neue Daten bleibt 25; Flächenmarke nach Änderung (bleibt/wirkt nicht);
kein Material: Eigenschaften „–“, geometrischer Mittelpunkt, Schwerpunkt gemischt → Warnung,
Stückliste „–“; Einstellung „Kein Material“ ab Werk; jede Bibliotheksfarbe gültig und de/en-Text.
Handtest (vorher Go): Unterscheidbarkeit der Materialien auf hell/dunkel, Glanz sichtbar,
Flächen-Überschreibung, Auswahl auf farbigen Körpern deutlich. Lokal Windows und WSL voll, kein CI.

## 11. Entscheidungen (Claudes, von Dennis prüfbar)

1. Glanz in drei Stufen statt Regler.
2. Farben und Glanz der 52 Materialien und die ~30 Bibliotheks-Erscheinungsbilder sind Claudes Wahl.
3. Format 27 (26 ist von Plug-ins belegt, Entscheidung R4) nur bei Bedarf.
4. Flächen-Überschreibung über die stabile Flächenmarke; nicht auffindbare Marken bleiben still
   stehen.
5. „Material entfernen“, „Standardmaterial entfernen“ und „Erscheinungsbild entfernen“ als
   Rechtsklick-Einträge (Fusion hat ähnliche Einträge).
6. Glas nur als hellblaue Farbe, keine Durchsicht.
7. Ersetzen übernimmt Farbe/Glanz in den Ziel-Eintrag (bei „aus Material“ in die Material-Kopie).
8. Körper-Zuweisung lässt Flächen-Überschreibungen stehen; „Erscheinungsbild entfernen“ am Körper
   räumt beides ab.
9. Eigene Farben nur im Dokument, nicht in den Einstellungen gemerkt.

## 12. Etappen

1. Bibliothek: Farben/Glanz für Materialien, Erscheinungsbild-Bibliothek, Typen.
2. „Kein Material“: `Option<Material>`, Einstellung, Eigenschaften/Schwerpunkt/Stückliste, Datei.
3. Zeichnen: Materialfarbe, Glanz-Shader, Vorrang.
4. Dokument und Format 27: Überschreibungen Körper/Fläche, Rückgängig.
5. Fenster „Erscheinungsbild“: Ziehen, Anwenden auf, Ersetzen, eigene Farbe, Entfernen, Taste A.
6. Doku, Gesamtprüfung.
