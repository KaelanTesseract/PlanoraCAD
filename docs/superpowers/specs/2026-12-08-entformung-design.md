# 10g Entformschräge und Zugänglichkeit – Entwurf

Stand: Entwurf zur Freigabe (2026-12-08). Zweig `feature/entformung`, Worktree `D:\Testumgebung\PlanoraCAD-entformung`, von master c719ee16.

## Absicht

Zwei Fusion-Analysen aus dem Menü „Prüfen“, die Formenbauer und Zerspaner brauchen:

- **Entformschräge** („Draft Analysis“) zeigt, ob jede Stelle eines Körpers genug Schräge hat, damit er sich in einer Zugrichtung aus dem Werkzeug ziehen lässt.
- **Zugänglichkeit** („Accessibility Analysis“) zeigt, welche Stellen aus einer Richtung erreichbar sind, etwa für einen Fräser. Erreichbar heißt hier: nicht von einem der gewählten Körper verdeckt.

Beide verhalten sich wie in Fusion und bauen auf 10e und 10f auf. Sie nutzen dieselbe Färbe-Pipeline, die exakte Flächenauswertung je Pixel und den Ordner „Analyse“.

## Ansätze

- **Entformschräge:** Es gibt nur einen sinnvollen Weg. Die GPU kennt seit 10e die exakte Normale je Pixel (`surface_eval.wgsl`). Daraus folgt der Winkel zur Zugrichtung und daraus die Farbe. Ein Weg über die Normalen der Netzpunkte wäre an Rundungen ungenau und wurde nicht weiter betrachtet.
- **Zugänglichkeit:** Drei Wege wurden betrachtet.
  - **Weg A, Tiefenkarte auf der GPU – gewählt (Dennis, 2026-12-08).** Die gewählten Körper werden aus der Zugriffsrichtung in eine Tiefenkarte gezeichnet, wie bei einem Schattenwurf. Jedes Pixel prüft, ob es in dieser Karte vorne liegt.
    - Vorteile: Das Ergebnis ist sofort und live da, wie in Fusion, und passt zum GPU-Weg aus 10e und 10f.
    - Nachteil: Die Grenze ist nur so fein wie die Karte, also leicht treppig.
  - **Weg B, CPU-Strahlen je Netzpunkt:** Unabhängig von der Grafikkarte, aber die Grenze ist grob und verwaschen, und die Farben kommen erst verzögert.
  - **Exakte Strahlen gegen die echten Flächen:** Für eine Live-Anzeige zu langsam, daher verworfen.

## Befehl „Entformschräge“

- Prüfen → „Entformschräge …“. Das Fenster heißt „Entformschräge“ (EN „Draft Analysis“), der Einstellungsschlüssel `pruefen.entformschraege`.
- Kein Standard-Tastenkürzel, wie in Fusion. Das Kürzel ist in den Einstellungen belegbar.
- Eingaben in dieser Reihenfolge:
  1. **Körper:** mindestens einer, wie bei Zebra.
  2. **Richtung (Zugrichtung).** Erlaubt sind:
     - eine gerade Körperkante;
     - eine ebene, zylindrische oder kegelige Fläche;
     - eine Konstruktionsebene, auch eine Ursprungsebene;
     - eine Ursprungsachse.

     Eine Ebene oder ebene Fläche liefert ihre Normale. Zylinder und Kegel liefern ihre Achse. Eine Kante liefert ihre Richtung.

     Daneben steht der Schalter **„Richtung umkehren“**. Im Ansichtsfenster zeigt ein Pfeil an der Mitte der gewählten Körper die Zugrichtung, solange das Fenster offen ist.
  3. **Entformschräge:** zwei Winkel, Start (negativ) und Stopp (positiv). Vorgabe −2° und +2°, wie Fusion (API `draftAngleNegative`/`draftAnglePositive`). Erlaubt sind −90° bis +90°, mit Start ≤ 0 ≤ Stopp.
  4. **Toleranzzone:** Schalter, Vorgabe aus. Ist er an, gibt es zwei weitere Winkel, Start und Stopp. Bedingung: Toleranz-Start ≤ Schräge-Start und Toleranz-Stopp ≥ Schräge-Stopp.
     - *Eigene Festlegung:* Die Vorgabe beim Einschalten ist Schräge ∓1°, also −3° und +3°. Die Fusion-Vorgabe ist nicht belegt.
  5. **Deckkraft:** 0–100 %, Vorgabe 100.
  6. **Hohe Qualität:** Vorgabe aus.
- Knöpfe OK und Abbrechen. Die Vorschau läuft, solange das Fenster offen ist. Abbrechen verwirft alles.

### Farben je Pixel

α ist der Entformwinkel am Pixel: `α = asin(n · d)` in Grad, mit der exakten äußeren Normalen n und der Zugrichtung d (Einheitsvektor). Bei 0° liegt eine Wand parallel zur Zugrichtung, bei +90° ist die Fläche der Zugrichtung zugewandt.

Laut [Autodesk-Supportartikel](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Information-about-Draft-analysis-colors-gradient.html) ist die Farbe ein stetiger Verlauf mit fünf Ankerfarben. An den Grenzwinkeln springt sie bewusst.

Ohne Toleranzzone:

| Bereich | Farbe |
|---|---|
| α ≥ Stopp | Grün (genug Schräge in Zugrichtung) |
| α ≤ Start | Blau (genug Schräge gegen die Zugrichtung, Gegenstück) |
| dazwischen | Rot (zu wenig Schräge) |

Mit Toleranzzone:

| Bereich | Farbe |
|---|---|
| α ≥ Toleranz-Stopp | Grün |
| Stopp ≤ α < Toleranz-Stopp | Gelb |
| Toleranz-Start < α ≤ Start | Türkis |
| α ≤ Toleranz-Start | Blau |
| Start < α < Stopp | Rot |

- **Verlauf innerhalb eines Bereichs** (*eigene Festlegung*): Die Helligkeit ändert sich leicht mit dem Abstand zur nächsten Grenze. In Rot ist die Mitte (α = 0) am dunkelsten. In Grün und Blau ist die Farbe an der Grenze hell und bei ±90° satt. An jeder Grenze springt der Farbton deutlich. Die genauen Farbwerte legt der Plan fest.
- **Deckkraft:** mischt Körperfarbe und Analysefarbe wie bei Zebra und Krümmung.
- **Hohe Qualität:** vier Unterabtastungen je Pixel, gemittelt, wie in 10f.

## Befehl „Zugänglichkeit“

- Prüfen → „Zugänglichkeit …“. Das Fenster heißt „Zugänglichkeit“ (EN „Accessibility Analysis“), der Einstellungsschlüssel `pruefen.zugaenglichkeit`. Kein Standard-Tastenkürzel.
- Eingaben:
  1. **Körper:** mindestens einer.
  2. **Richtung:** dieselben Arten wie oben, mit Pfeil im Ansichtsfenster.
  3. **Richtung ändern:** Auswahl „Richtung 1“ (Vorgabe), „Richtung 2 (umgekehrt)“ oder „Beide“. Das entspricht der Fusion-API mit One, Flipped und Both.
  4. **Deckkraft:** 0–100 %, Vorgabe 100.
- Knöpfe OK und Abbrechen, mit Vorschau wie oben.
- **Farben:** Grün heißt erreichbar, Rot verdeckt. Bei „Beide“ ist eine Stelle grün, wenn sie aus mindestens einer der zwei Richtungen erreichbar ist.

### Tiefenkarte (Weg A)

- **Karte zeichnen:** Für jede sichtbare Zugänglichkeitsanalyse und jede ihrer Richtungen werden nur ihre gewählten Körper orthografisch aus der Richtung d in eine Tiefentextur gezeichnet.
  - Der Ausschnitt ist der Hüllquader dieser Körper, projiziert auf die Ebene senkrecht zu d, mit kleinem Rand.
  - Die Karte wird neu gezeichnet, sobald sich Geometrie, Körperwahl, Richtung oder Sichtbarkeit ändern. Das deckt „bewegt sich ein Körper, rechnet Fusion sofort neu“ ab. Kamerabewegungen allein lösen kein Neuzeichnen aus.
- **Prüfung je Pixel:** Der exakte Flächenpunkt p und die äußere Normale n kommen aus der Auswertung von 10e. Gesucht wird in der Karte die Stelle `p + n · Versatz`, mit einem Versatz von etwa 1,5 Texelbreiten (Normalenversatz wie bei Schattenkarten). Liegt die Tiefe dieser Stelle nicht hinter dem gespeicherten Wert, plus einem kleinen festen Spielraum, ist der Punkt erreichbar.
  - Dadurch werden Wände parallel zu d als erreichbar gewertet: Ein Fräser fährt an ihnen entlang.
  - Flächen, die von d abgewandt sind, werden rot, weil vor ihnen Material liegt.
  - Die genauen Werte für Versatz und Spielraum legt der Plan fest. Sie werden mit Testkörpern eingestellt.
- **Größe und Grenzen** (*eigene Festlegungen*):
  - Die Karte ist 4096 × 4096 groß, in 32 Bit. Bei einem 200-mm-Teil sind das rund 0,05 mm je Texel.
  - Es gibt höchstens 4 Karten gleichzeitig, etwa 2 Analysen mit „Beide“ oder 4 mit einer Richtung. Darüber hinaus werden die zuletzt angelegten Analysen bevorzugt.
  - Jede weitere sichtbare Zugänglichkeitsanalyse bleibt grau. Ihre Zeile im Browser zeigt den Hinweis „Zu viele Zugänglichkeitsanalysen sichtbar“.
  - Die Plätze werden in jedem Bild neu vergeben. Wird ein Platz frei (Löschen, Ausblenden), wird eine graue Analyse wieder farbig.
  - Eine „Beide“-Analyse braucht zwei Plätze. Findet sie nur einen, bleibt sie ganz grau.
- **Welche Körper in die Karte kommen** (*eigene Festlegung*):
  - Nur gewählte Körper, die gerade sichtbar sind. Ein per Auge ausgeblendeter Körper verdeckt nicht, und ein Sichtbarkeitswechsel zeichnet die Karte neu.
  - Eine Schnittanalyse wirkt nicht auf die Karte. Sie verdeckt mit dem ganzen Körper, auch wenn der Schnitt einen Teil davon ausblendet.
- **Einbau:** Ob die Karten als Texturarray in die vorhandene Analyse-Pipeline passen oder eigene Bindungen brauchen, entscheidet der Plan nach Blick in den Code.
- **Ohne Speicherpuffer im Fragment-Shader** (GL-Rückfall): p und n kommen dann aus dem interpolierten Netz. Die Analyse funktioniert weiter, nur die Grenze ist etwas gröber.

## Gemeinsam (wie 10e und 10f)

- **Anlegen und bearbeiten:**
  - OK legt „Entformschräge1“ bzw. „Zugänglichkeit1“ und so weiter im Ordner „Analyse“ an. Jedes Anlegen ist ein Rückgängig-Schritt mit eigenem Text.
  - Bearbeiten geht per Doppelklick oder Rechtsklick → Bearbeiten. Dazu kommen Umbenennen, Löschen und das Auge für die Sichtbarkeit.
- **Mehrere Analysen:**
  - Mehrere sichtbare Analysen sind erlaubt, auch gemischt. Ein Körper in mehreren Analysen zeigt die zuletzt angelegte, wie bisher.
  - Es bleibt die gemeinsame Grenze von 32 gezeichneten Analysen (`MAX_ANALYSIS_SLOTS`).
- **Fehlende Bezüge:**
  - Fehlt ein Körper, zeigt er nichts.
  - Ist kein Körper übrig oder fehlt die Richtung, wird die Zeile rot mit Warnsymbol, wie bei Zebra. Dann wird nichts gefärbt.
  - Eine Richtung fehlt, wenn ihre Kante, Fläche oder Ebene gelöscht oder zurückgerollt ist, oder wenn die Fläche nicht mehr eben, zylindrisch oder kegelig ist.
- **Datei:** Neues Dateiformat 32. Gespeichert werden alle Eingaben einschließlich Richtungsbezug und Umkehrung, dazu Name und Sichtbarkeit. Dateien bis Format 31 laden unverändert.
- **Wo nicht gefärbt wird:** keine Färbung in Zeichnungen, beim Export und in Vorschaubildern. Schnittanalyse und diese Analysen kombinieren sich wie Schnitt und Zebra.
- **Reine Netzkörper (`MeshBody`):**
  - Bei der Entformschräge gilt die Netznormale (*eigene Festlegung*).
  - Bei der Zugänglichkeit verdecken Netzkörper, und sie werden auch selbst geprüft.
- **Neuer Richtungsbezug:** `PullDirection { reference, flip }` in `planora-feature`.
  - `reference` ist eines von: Ursprungsachse (`StdAxis`), Ebene (`PlaneBase`), gerade Kante (`EdgeRef`), Fläche (`FaceRef`).
  - Die Auflösung zu einem Einheitsvektor liegt neben `georef.rs`.
  - **Vorzeichen** (*eigene Festlegung*):
    - Ebene Körperfläche: die äußere Körpernormale. Eine umgedrehte Fläche liefert damit dieselbe Richtung.
    - Konstruktions- oder Ursprungsebene: ihre Normale.
    - Zylinder und Kegel: die Achsrichtung des Kernels.
    - Gerade Kante: vom Anfang zum Ende.
    - Ursprungsachse: +X, +Y oder +Z.
    - „Richtung umkehren“ dreht jeweils um.
    - Folge: Ein Quader, dessen Oberseite als Richtung gewählt ist, hat seine Zugrichtung nach oben.

## Nicht-Ziele

- Keine Legende mit Zahlen.
- Keine Verdeckung durch Körper, die nicht in der Analyse gewählt sind (*eigene Festlegung*; so verhält sich Fusion nach den gelesenen Quellen).
- Keine Teilungslinie und kein Entformen-Feature. Das Feature „Formschräge“ ist ein eigenes Teilprojekt.
- Kein Werkzeugdurchmesser bei der Zugänglichkeit. Es gilt reine Sichtlinie wie in Fusion.
- Keine Skizzenlinien als Richtung. Fusion nennt sie nicht.
- Kein Zugriff für Plugins, weil API 1.0 eingefroren ist. Eintrag in `docs/superpowers/offene-punkte.md`.

## Anti-Ziele

- Ein Quader mit Schräge muss gleichmäßig grün sein, ohne Flecken oder Facetten. Ein Zylinder entlang der Zugrichtung muss gleichmäßig rot sein.
- Bei der Zugänglichkeit darf eine offene Oberseite keine Schattenakne zeigen (Flecken durch Selbstverdeckung). Senkrechte Wände dürfen nicht rot flimmern.
- Kein spürbares Ruckeln beim Drehen der Ansicht.
- Körper ohne Analyse bleiben unverändert.

## Rahmen

- Texte nur über `tr!`/`msg!`, mit Schlüsseln in `de.ftl` und `en.ftl`.
- Deutsche Kommentare, englische Log- und Assert-Texte.
- Kein Autodesk-Material.
- Neue Abhängigkeiten nur mit `cargo deny check`.
- Geprüft wird bei 1920×1080.
- Volle Tests lokal auf Windows und WSL, kein CI vor dem Merge.

## Tests

- **Richtung auflösen:** Ursprungsachsen, Ursprungs- und Konstruktionsebenen, ebene Fläche (auch umgedrehte Fläche), Zylinder- und Kegelachse, gerade Kante, Umkehrung. Dazu Fehlerfälle: gebogene Kante, Kugelfläche, gelöschter Bezug.
- **Entformwinkel auf der GPU:** α je Pixel gegen die CPU-Rechnung aus `Surface`-Normalen, für alle Flächenarten, mit Toleranz 1e-3. Ohne GPU wird der Test übersprungen (`PLANORA_NO_GPU=1`).
- **Farbe des Entformwinkels in WGSL:** feste Winkel ergeben die erwarteten Zonen, mit und ohne Toleranzzone, auch genau an den Grenzen.
- **Zugänglichkeit auf der GPU:**
  - Eine Tasche im Quader mit Zugriff von oben: Boden und Wände grün, Unterseite rot.
  - Eine Hinterschneidung: der verdeckte Teil rot.
  - „Beide“ von oben und unten bei einem Quader: alles grün.
  - Ein zweiter gewählter Körper verdeckt, ein nicht gewählter nicht.
- **Dokument:** anlegen, bearbeiten, Rückgängig/Wiederholen, Format 32 hin und zurück, Laden von Format 31, fehlende Richtung macht die Zeile rot.
- **App:** Fenster, Vorgaben, Bedingungen der Winkel (die OK-Taste ist bei ungültigen Werten gesperrt), Menüeinträge, Kürzel in den Einstellungen.
