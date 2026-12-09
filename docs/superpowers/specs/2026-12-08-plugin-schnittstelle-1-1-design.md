# Plug-in-Schnittstelle 1.1: zusammengesetzte Körper, Verjüngung, Verrunden und Fase

Stand 2026-12-08, Zweig `feature/plugins-1-1`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-1-1`, von master 7ec60722.

## Absicht

Das Plug-in `planora.gridfinity` soll Gridfinity-Behälter und -Grundplatten als **echte Volumenkörper** setzen. Dennis schneidet darin Aussparungen für Werkzeuge: Er skizziert auf der Oberseite und schneidet aus, oder er zieht einen Werkzeugkörper mit „Kombinieren“ ab. Ändert er danach Größe oder Höhe per Doppelklick, müssen die Aussparungen bleiben. Das Verhalten soll den Gridfinity-Generatoren für Fusion ähneln: Der Generator setzt einen Körper, und daran arbeitet man mit normalen Features weiter.

Die Anforderungen stehen im Vault: „2026-12-08 Gridfinity - Anforderungen an die Plug-in-Schnittstelle“ (A1–A8 Muss, B1–B3 Soll). Dennis, 2026-12-08: „Eigentlich soll alles umgesetzt werden.“ Das heißt: A1–A8, B1–B3 und dazu der Verjüngungswinkel im normalen Extrudieren, wie in Fusion.

## Ziele

1. Neue Bauanleitung **Verbund**: eine Folge von Schritten, die das Programm mit seinem Kern zu **einem** Volumenkörper rechnet. Schritte sind Formteile (Extrusion, auch verjüngt, oder Drehung) mit einer Operation sowie Verrunden und Fase (A1, B1).
2. **Verjüngte Extrusion** im Kern (A2). Sie steht dem Plug-in zur Verfügung und auch dem normalen Feature „Extrudieren“ mit dem Feld „Verjüngungswinkel“ wie in Fusion.
3. **Stabile Flächenrollen** über die ganze Folge, damit Bezüge ein `replace` überleben (A4).
4. **Nebenversion 1.1** ohne Bruch: 1.0-Plug-ins laufen unverändert (A5).
5. Fehler nennen die Nummer und den Schlüssel des Schritts (A6). Geschwindigkeit wie in A7. Gespeichert wird die Anleitung (A8).
6. Der Test-Host des SDK prüft den Aufbau und kann den Körper auf Wunsch wirklich bauen (B2). Dazu kommen Doku und ein Beispiel (B3).

## Nicht-Ziele

- Drehen mit Löchern oder unter 360° bleibt wie in 1.0.
- Das Plug-in liest keine B-Rep-Flächen oder -Kanten.
- Verbund-Körper bestehen nicht aus mehreren Teilkörpern. Das Ergebnis ist genau ein zusammenhängender Körper.
- Kein Loft und kein Sweep.
- Das normale Extrudieren bekommt nur den Verjüngungswinkel, nicht die übrigen Fusion-Felder, die PlanoraCAD noch nicht hat (Richtung, Operation, Ausdehnung). Die stehen schon als Abweichung in `offene-punkte.md`, sonst wird es dort ergänzt.

## Anti-Ziele (wäre ein Fehlschlag, auch wenn es läuft)

- Ein 1.0-Plug-in verhält sich anders als vorher, oder eine alte Datei wird nicht mehr bytegleich geschrieben.
- Eine Skizze auf der Oberseite oder ein Ausschnitt verliert nach einer Maßänderung über `on-edit-body` den Bezug.
- Ein Schritt, der wegfällt (zum Beispiel ohne Magnete), verschiebt die Rollen anderer Schritte.

## Gewählter Weg

Weg B aus der Anforderung: Die zusammengesetzte Anleitung wird im Programm gerechnet. Weg A (das Plug-in bringt den Kern mit und liefert STEP) scheitert an A4: Rollen gibt es nur für Rezepte, die das Programm selbst baut. Weg C (Netz) hat kein Volumen.

Für die stabilen Rollen gab es drei Möglichkeiten:
- **Feste Teilnummern** (Platz *k* in der Liste): Fällt ein Teil weg, muss das Plug-in leere Teile einfügen. Das ist fehleranfällig.
- **Leere Teile als Platzhalter:** Das ist dasselbe Problem.
- **Schlüssel je Schritt** (gewählt): Das Plug-in gibt jedem Schritt einen festen Namen wie `korpus` oder `magnete`. Die Rolle hängt am Namen, nicht am Platz. Fällt ein Schritt weg, bleiben die anderen Rollen gleich.

## Vertrag 1.1 (WIT)

`package planora:plugin@1.1.0`. Nach der Regel „Was eine Nebenversion 1.x ändern darf“ kommen nur neue Typen und Funktionen dazu. `body-recipe`, `extrude-recipe` und die übrigen 1.0-Typen bleiben unverändert. Die Welt `plugin` bekommt keinen neuen Export. Neu im Interface `bodies`:

```wit
/// Verjüngte Extrusion: die 1.0-Extrusion plus Winkel in Grad (0 = gerade Wände).
record tapered-extrude { base: extrude-recipe, taper: f64 }

variant shape { extrude(tapered-extrude), revolve(revolve-recipe) }

enum step-op { new, join, cut, intersect }

/// Rechteckmuster in der Ebene des Formteils: Richtung 1 = x-dir, Richtung 2 = normal × x-dir.
record grid-copies { count-1: u32, count-2: u32, step-1: f64, step-2: f64 }

/// Kopien eines Formteils: einmal, als Rechteckmuster oder an einer Liste von Verschiebungen (mm, Weltachsen).
variant copies { once, grid(grid-copies), at(list<tuple<f64, f64, f64>>) }

record shape-step { key: string, op: step-op, shape: shape, copies: copies }

/// Welche Fläche eines Schritts. side(n) zählt die Segmente der Außenkontur ab 1,
/// hole-side((j, n)) das Segment n von Loch j. all-sides = alle Seitenflächen, any = jede Fläche.
variant face-kind { top, bottom, side(u32), hole-side(tuple<u32, u32>), all-sides, any }

/// instance: Nummer der Kopie ab 1 (Musterreihenfolge: erst Richtung 1, dann 2); none = alle Kopien.
record face-pick { key: string, instance: option<u32>, face: face-kind }

/// Alle Kanten, an denen eine Fläche zu `a` und die andere zu `b` passt.
record edge-pick { a: face-pick, b: face-pick }

/// size: Radius beim Verrunden, Abstand bei der Fase (mm, gleichschenklig).
record blend-step { key: string, edges: list<edge-pick>, size: f64 }

variant compound-step { shape(shape-step), fillet(blend-step), chamfer(blend-step) }

record compound-recipe { steps: list<compound-step> }

insert-compound: func(recipe: compound-recipe, props: body-props, params: list<u8>) -> result<u64, string>;
replace-compound: func(body: u64, recipe: compound-recipe, props: body-props, params: list<u8>) -> result<_, string>;
```

Was 1.0 schon kann, gilt auch für Verbund-Körper: `own()`, `remove`, `on-edit-body`, `params`, `body-info.volume`, Recht `model-write`, ein Schritt im Verlauf je `document.begin`. `replace` mit einem einfachen Rezept auf einen Verbund-Körper ist erlaubt, ebenso umgekehrt `replace-compound` auf einen Körper aus `insert`. Die Anleitung wird dabei ausgetauscht, das Feature bleibt dasselbe.

**Versionen:** `API_MINOR` = 1, `API_VERSION` = "1.1" an allen drei Stellen (`planora-plugin-api`, `planora-plugin-package`, SDK). `api_supported` nimmt "1.0" und "1.1" an, der Test `versionsregel` wird angepasst. Der Linker bindet `@1.0.0` und `@1.1.0` nebeneinander (Test `linker_kennt_beide_fassungen`). Ein Plug-in mit `api = "1.0"`, das gegen 1.1 gebaut ist, meldet wie heute `plugin-contract-newer`.

## Regeln der Verbund-Anleitung

- Der **erste** Schritt ist ein Formteil mit `new`. Jeder weitere Formteil-Schritt hat `join`, `cut` oder `intersect`. Ein späteres `new` ist `invalid-recipe`. Ein Verrunden- oder Fase-Schritt als erster Schritt ebenfalls.
- **Schlüssel:** 1 bis 64 Zeichen aus `a–z`, `0–9`, `-`, `_`, eindeutig im Körper. Sonst gilt `invalid-recipe`.
- **Kopien:** Ein Formteil mit Kopien wird an allen Lagen gebaut, die Kopien zählen als ein Schritt. Bei `join` und `cut` darf das Programm die Kopien zuerst vereinen und dann einmal boolesch verknüpfen. Bei `intersect` wird mit der Vereinigung der Kopien geschnitten. Das Ergebnis ist dasselbe wie beim Verknüpfen der Kopien nacheinander.
- **Verrunden und Fase:** Die Kanten werden im Stand **nach** allen vorigen Schritten gesucht. Passt kein `edge-pick` auf eine Kante, ist das `invalid-recipe: Schritt k (schlüssel): keine Kante gefunden`. Scheitert der Kern (Radius zu groß), ebenso, mit dem Grund aus dem Kern.
- **Ergebnis:** genau ein zusammenhängender, gültiger Körper mit Volumen > 0. Zerfällt er (etwa weil ein Ausschnitt durchtrennt), ist das `invalid-recipe` mit dem Schritt, nach dem er zerfiel.
- **Grenzen** (neue Kennzahlen in `LIMITS` und in der Doku):
  - höchstens 10 000 Schritte je Körper,
  - höchstens 10 000 Kopien je Körper, über alle Schritte zusammen,
  - höchstens 1 000 `edge-pick` je Schritt,
  - `|taper|` < 89°, Größe beim Verrunden und bei der Fase > 1e-6 mm,
  - Punktegrenze und Byte-Budget wie in 1.0, über die ganze Anleitung gezählt.
- **Fehlermeldungen** (A6): `invalid-recipe: Schritt 37 (magnete): <Grund>` oder `unsupported: Schritt 37 (magnete): <Grund>`. Die Nummer zählt ab 1. Die Gründe sind deutsch und englisch, wie die übrigen Meldungen der Schnittstelle. `insert-compound` und `replace-compound` prüfen sofort mit demselben Code, der auch baut (`build_recipe`), wie heute.

## Rollen (A4)

Die Flächen eines Verbund-Körpers tragen als Herkunft die Feature-Id des Plug-in-Körpers, wie heute. Die Rolle ist `"<schlüssel>/<rolle>"` beziehungsweise `"<schlüssel>#<kopie>/<rolle>"` bei Formteilen mit Kopien. `<rolle>` ist die Kernrolle des Formteils, also „Deckel“, „Boden“, „Wand n“ oder „Loch j, Wand n“ bei der Extrusion. Bei der Drehung sind es die Rollen des Drehkerns, bei Verrunden und Fase „Rundung i“ und „Fase i“. Damit:

- bleibt `korpus/Deckel` dieselbe Fläche, wenn sich nur n × m, Höhe oder Wandstärke ändern und das Plug-in die Kontur in derselben Segmentreihenfolge liefert;
- verschiebt ein wegfallender Schritt nichts;
- läuft ein Kombinieren mit einem Werkzeugkörper nach `replace` weiter (Bezug auf den ganzen Körper).

`face-kind` im Vertrag wird auf diese Kernrollen abgebildet: `top` = Deckel, `bottom` = Boden, `side(n)` = Wand n, `hole-side((j, n))` = Loch j, Wand n. Beim Formteil `revolve` passt `side(n)` auf „Fläche n“, `top` und `bottom` passen dort nie. Die Kernrollen sind interne Texte. Das Plug-in sieht nur `face-kind`, so bleibt der Vertrag unabhängig von den Texten. Die Anzeige der Rollen in der Oberfläche (`role_label` in `blend/topo.rs`) lernt das Muster `schlüssel/rolle`, damit dort kein Rohtext erscheint.

**Pflichttests (A4):**
1. Ein Behälter-artiger Verbund (Korpus, ausgeschnittener Innenraum, Kopien von Löchern, Fase). Eine Skizze auf `korpus/Deckel` schneidet eine Tasche aus. `replace-compound` mit größerem n × m und anderer Höhe: Die Tasche ist noch da, ohne Warnung.
2. Derselbe Körper ohne den Schritt `magnete`: Die Rollen der übrigen Schritte bleiben gleich.
3. Kombinieren (Ausschneiden) mit einem Werkzeugkörper läuft nach `replace-compound` weiter.

## Verjüngte Extrusion im Kern (A2)

Die neue Funktion in `planora-kernel/src/extrude.rs` heißt `extrude_tapered(profile, frame, height, taper_deg, tol)`. `taper = 0` ruft genau den heutigen `extrude`, damit Ergebnis und Rollen bitgleich bleiben.

- **Geometrie:** Jede Kontur wird in der Höhe `h` um `d = h · tan(taper)` versetzt. Die Außenkontur wandert nach außen, wenn der Querschnitt wächst, die Löcher entgegengesetzt. Eine Linie wird eine schräge Ebene, ein Bogen ein Kegelflächenstück (`Surface::Cone`). Ecken ohne Tangentenübergang bekommen den Gehrungsschnitt der versetzten Nachbarn. Deckel und Boden bleiben eben.
- **Vorzeichen wie Fusion** (Dennis, 2026-12-08): Ein positiver Winkel macht den Querschnitt entlang der Extrusionsrichtung größer, ein negativer kleiner. Bei Löchern ist es umgekehrt: Sie werden bei positivem Winkel kleiner. Für Gridfinity-Füße heißt das: negativer Winkel.
- **Richtungen:** `one-side` und `reverse` wie in 1.0. `symmetric` verjüngt nach beiden Seiten gespiegelt, wie Fusion: zwei Hälften, die an der Skizzenebene zusammenstoßen. Das gibt es nur im Plug-in-Weg, weil das Feature „Extrudieren“ keine Richtung hat (siehe Nicht-Ziele).
- **Kollaps:** Wird ein Segment durch den Versatz kürzer als die Toleranz oder dreht es sich um, geht ein Bogenradius ≤ 0 oder schneiden sich Konturen, dann ist das ein Fehler „Verjüngung zu groß“. Im Plug-in heißt das `invalid-recipe`, im Feature erscheint ein Fehler am Feature wie bei anderen ungültigen Maßen.
- **Rollen:** dieselben wie bei `extrude`, also „Deckel“, „Boden“, „Wand n“ und „Loch j, Wand n“. Bei `symmetric` heißen die Wände der unteren Hälfte „Wand n, unten“ und „Loch j, Wand n, unten“. `side(n)` und `hole-side` passen auf beide Hälften. Ein Flächenbezug unterscheidet sie über die Rolle (Entscheidung des Bauenden).

## Verjüngungswinkel im Feature „Extrudieren“

- `FeatureKind::Extrude` bekommt `taper: f64`, Vorgabe 0.
- Der Dialog „Skizze extrudieren“ und das Bearbeiten-Fenster bekommen unter der Höhe das Feld „Verjüngungswinkel“ (en „Taper Angle“) in Grad, mit Formeln wie die übrigen Felder. Die Vorschau zeigt die Verjüngung.
- Datei: Das Feld wird nur geschrieben, wenn es ≠ 0 ist. Es braucht die neue Formatnummer (siehe unten).
- Rückgängig: Ein Befehl ist ein Schritt, wie bisher.

## Bauen, Geschwindigkeit, Abbrechen (A7)

- Gebaut wird in `planora-feature/src/plugin_bodies.rs` (`build_recipe` erhält den Fall Verbund). Es gibt keinen eigenen Pfad zum Prüfen.
- Die Kopien eines Schritts werden zuerst untereinander vereint, wenn sie sich nicht überlappen. Sie sind dann ein Körper mit mehreren Teilen, falls der Kern das trägt. Sonst werden sie in einem balancierten Baum verknüpft. Was schneller ist, entscheidet ein Messtest im Plan. Ein Stand mit mehreren Teilen ist nur ein Zwischenstand vor dem Verknüpfen: Verrunden und Fase lehnen Körper mit mehr als einer Schale ab (`blend/mod.rs`). Nach jedem Schritt ist der Körper wieder ein Teil.
- **Messtests** im Release-Build, als neue Messtests wie die übrigen:
  - Behälter 3 × 3 × 6 mit Magnetlöchern, Lippe und 2 Unterteilungen: < 1 s.
  - Grundplatte 6 × 6 mit Magnet- und Schraubenlöchern: < 3 s.
  Die Maße stammen aus der öffentlich beschriebenen Gridfinity-Norm: Raster 42 mm, Höhe 7 mm je Einheit, Fuß mit 45°-Schrägen und 0,8/1,8/2,15 mm Stufen, Magnetloch 6,5 × 2,4 mm, Schraubenloch 3 mm. Wo die Gridfinity-Session genauere Maße liefert, gelten ihre. Die Zahl der Schritte, Kopien und Rundungen ist dieselbe wie beim echten Plug-in. Nur darauf kommt es für die Zeit an. Kein fremder Code.
- **Abbrechen:** Heute läuft `Document::recompute` ohne Abbruch im selben Ablauf (`recompute.rs`). `boolean_cancellable` nutzt bisher nur die Kollisionsprüfung. Im Vertrag ändert sich nichts, weil das Bauen im Programm läuft.
- **Reihenfolge (Entscheidung des Bauenden, Dennis: „alles“):** Zuerst wird gemessen und optimiert. Liegt der Messtest danach noch über der Messlatte, gehört ein Fortschritt mit Abbrechen für das Bauen von Verbund-Körpern zum Umfang. Das gilt beim Neuberechnen und beim Prüfen in `insert-compound` und `replace-compound`; ein Abbruch meldet dem Plug-in `cancelled`. Das wird im Plan als eigenes, letztes Paket geführt.
- **Messrechner:** Die Messlatte gilt im Release-Build unter Windows auf Dennis' Rechner. Unter WSL wird der Wert nur berichtet.

## Datei (A8)

- `AnleitungDto` bekommt die Variante `verbund` mit Schritten (Schlüssel, Operation, Form, Kopien, Kanten, Größe), in deutschen Feldnamen wie die übrigen.
- `extrudieren` in `AnleitungDto` bleibt unverändert. Die verjüngte Extrusion im Verbund ist eine eigene Form `extrudieren` mit Feld `verjuengung`.
- **Neue Formatnummer:** die nächste freie Nummer (heute 32). Sie wird nur gebraucht, wenn das Dokument einen Verbund-Körper oder eine Extrusion mit Verjüngung ≠ 0 enthält. Die Regel steht in `format_with`. Andere offene Zweige (Platinen, Entformung) können vorher eine Nummer belegen; beim Merge wird dann neu gezählt.
- Alte Dateien werden bytegleich geschrieben (Rundreisetests wie bei den übrigen Formatstufen).

## SDK und Test-Host (B2)

- `planora-plugin`: WIT 1.1. Hüllen `bodies::insert_compound` und `bodies::replace_compound` im Makro `schnittstelle!`. Bequeme Bauer in Rust: `Compound::new().shape("korpus", Op::New, …)`, `.grid(…)`, `.fillet("boden", &[…], r)`. `LIMITS` und `CODES` werden ergänzt, ein Konsistenztest hält sie gleich.
- **Test-Host, Aufbau:** Er prüft Grenzen, Schlüssel, Operationen und Reihenfolge, Profile, Winkel, Kopienzahl und `edge-pick`-Zahl in derselben Reihenfolge und mit denselben Kennungen wie das Programm.
- **Test-Host, Bauen (optional):** Mit dem Cargo-Merkmal `kern` baut der Test-Host den Körper wirklich und setzt `body-info.volume`. Dazu bekommt er eine kleine Bauschicht, die dieselbe Baufunktion wie das Programm nutzt. Damit das SDK veröffentlichbar bleibt, liegt diese Baufunktion in einer eigenen Crate `planora-compound` (Kern-Anbindung und Rollenregeln). Programm und SDK nutzen sie beide. Sie hängt von `planora-kernel` ab. Für crates.io müssen dann `planora-kernel` und seine Abhängigkeiten mit veröffentlicht werden. Das bleibt Dennis' Schritt. Bis dahin ist `kern` ein Merkmal für Pfad-Abhängigkeiten im Repo. Von Dennis so entschieden.

## Doku und Beispiel (B3)

- `docs/plugins/entwickler.md`: neuer Abschnitt „Zusammengesetzte Körper (1.1)“ mit dem Beispiel, den Regeln, den Rollen und den Grenzen. Dazu kommen der Abschnitt „Versionen“ (erste Nebenversion), die Fehlerkennungen und die Kennzahlentabelle.
- `docs/funktionen.md` (und die Wiki-Session): der Verjüngungswinkel beim Extrudieren.
- **Neues Beispiel `plugins/beispiel-block`** mit dem Befehl „Block mit Tasche“: ein Block mit verjüngtem Rand, einer ausgeschnittenen Tasche, vier Löchern als Muster und gerundetem Taschenboden. Mit `on-edit-body` lassen sich die Maße ändern. Es wird nicht in den Katalog aufgenommen, sondern ins Paket der Beispiele wie die anderen Beispiele im Repo.
- `test-faelle` bekommt Fälle für Fehler (falscher erster Schritt, doppelter Schlüssel, keine Kante gefunden, Verjüngung zu groß, Grenzen).

## Was dem Bauenden überlassen bleibt

- Die Gehrung bei nicht tangentialen Bogen-Linien-Ecken und der genaue Kollaps-Test.
- Ob die Kopien als Körper mit mehreren Teilen oder im Baum verknüpft werden (nach Messung).
- Die Namen der Rust-Bauer im SDK.
- Wie die Bauschicht zwischen `planora-feature` und `planora-compound` aufgeteilt wird.

## Entscheidungen von Dennis (2026-12-08)

1. Vorzeichen der Verjüngung: positiv macht breiter, wie Fusion und Inventor.
2. Test-Host mit Kern: ja. Es gibt eine eigene Crate `planora-compound` und das Merkmal `kern`. Bis zur Veröffentlichung des Kerns auf crates.io geht das nur über Pfad-Abhängigkeiten im Repo.

## Entscheidungen des Bauenden (aus der Bauprüfung)

- Fortschritt und Abbrechen nur, wenn der Messtest nach dem Optimieren die Messlatte reißt. Dann ist es ein eigenes, letztes Paket.
- Die Messlatte gilt unter Windows im Release-Build. Unter WSL wird der Wert nur berichtet.
- Die Gridfinity-Maße für den Messtest kommen aus der öffentlich beschriebenen Norm. Wenn die Gridfinity-Session genauere Maße liefert, gelten ihre.
- Die Rollen bei `symmetric` heißen für die untere Hälfte „…, unten“.
- `role_label` zeigt Verbund-Rollen lesbar an.
