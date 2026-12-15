# Nicht-mannigfaltige Kanten und Ecken im Kernel (Teil von TP 5a)

Stand 2026-12-15, Zweig `feature/tp5a-extrudieren` (Worktree `PlanoraCAD-tp5a`, Basis c914784e).

## Absicht und Warum

Körper, die sich nach einer Operation nur an einer Kante oder Ecke berühren, sollen wie in Autodesk
Fusion **ein Körper** bleiben. Heute meldet der Kernel „Kante N wird 4-mal verwendet“ bzw.
`AmbiguousContact`, oder die Nacharbeit von Handtest 2 teilt das Ergebnis behelfsweise in zwei Körper
(Commits d7c48374..c914784e). Dennis hat entschieden: jetzt in TP 5a, Weg A (echte nicht-mannigfaltige
Kante im Kernel).

## Gemessenes Fusion-Verhalten (Referenz, 2026-12-14/15)

| Fall | Fusion |
|---|---|
| Würfel 10 mm + Würfel 10 mm Kante an Kante, Verbinden | 1 Körper, 1 Lump, 1 Shell, 12 Flächen, 23 Kanten, 14 Ecken, 2000 mm³; eine Kante mit 4 Flächen |
| Würfel Ecke an Ecke, Verbinden | 1 Körper, 1 Lump, 1 Shell, 2000 mm³ |
| Ausschnitt lässt zwei Stücke übrig, die sich an einer Kante berühren | 1 Körper |
| Eine Skizze, zwei Rechtecke Kante an Kante, Neuer Körper | 1 neuer Körper |
| Verrunden der 4-Flächen-Kante | Fehler „Kante grenzt an mehr als zwei Flächen“ (sinngemäß) |
| Verrunden einer normalen Kante desselben Körpers | geht |
| Wandstärke (Shell) auf diesem Körper | geht (bei uns gibt es noch kein Shell-Feature) |
| STEP-Export | zwei `MANIFOLD_SOLID_BREP`, je ein `CLOSED_SHELL` |
| Schlitz trennt einen der Würfel | das abgetrennte Stück wird eigener Körper; was über die Kante zusammenhängt, bleibt ein Körper |
| Den einen Würfel ganz wegschneiden | 1 Körper, keine 4-Flächen-Kante mehr |
| STEP-Export eines solchen Körpers wieder importieren | 2 Körper (Import führt nicht zusammen) |
| Kanten überdecken sich nur teilweise (Würfel längs der Kante um 5 mm versetzt), Verbinden | 1 Körper, 2000 mm³ |

## Ziele

1. Der Kernel hält gültige Körper mit Kanten, die an 4 (allgemein 2k) Flächen grenzen, und mit
   Ecken, an denen sich Bereiche nur punktförmig berühren.
2. Boolesche Operationen liefern in diesen Fällen ein gültiges Ergebnis statt `AmbiguousContact`
   oder `ResultInvalid`.
3. Ein solcher zusammenhängender Körper ist in Feature-Schicht, Körperliste, Messen, Masse und
   Darstellung **ein** Körper, wie in der Tabelle oben.
4. Verrunden/Fasen einer nicht-mannigfaltigen Kante gibt eine klare, eigene Meldung (keine
   Autodesk-Texte übernehmen); Verrunden anderer Kanten desselben Körpers geht.
5. STEP-Export schreibt solche Körper als mehrere mannigfaltige Volumen (wie Fusion); STEP-Import
   nimmt nicht-mannigfaltige Dateien an.
6. Die Behelfslösungen aus der Nacharbeit fallen weg: Aufteilen in Körper an Kanten
   (`split_edge_touching_lumps` im Boolean-Pfad, `split_if_touching` im Boolean-Feature),
   die Meldung `extrude-self-touch-edge` (Schlüssel aus de/en .ftl entfernen) und die
   Sonderbehandlung „Kantenkontakt zählt nicht als Berührung“.

## Umfang der Berührungen (Entscheidung Dennis, 2026-12-15: „Alle geraden“)

Alle Berührungen entlang gerader Kanten und an Punkten gehören dazu:
- Kante deckungsgleich auf Kante, Ecke auf Ecke;
- Kanten, die sich nur teilweise überdecken (längs versetzt) – Boolean teilt die Kanten an den
  Enden der Überdeckung;
- eine gerade Kante, die im Inneren einer fremden Fläche liegt (Fläche wird entlang der Kante
  geteilt, so dass die Kante 4 Benutzungen bekommt);
- eine Ecke, die auf einer fremden Kante oder im Inneren einer fremden Fläche liegt (Kante bzw.
  Fläche bekommt dort eine Ecke).
Gekrümmte Linienberührungen (Zylinder auf Ebene, Zylinder an Zylinder tangential) sind
**nicht** Teil dieses Schritts und bleiben wie heute.

## Nicht-Ziele

- Offene, nicht-mannigfaltige Flächenverbände (Blechflansche, „Flossen“, Flächen mit drei
  angrenzenden Flächen). Nur geschlossene Volumen, die sich an Kanten/Ecken berühren.
- Ein Shell-/Wandstärke-Feature (gibt es noch nicht).
- Verrunden **über** die nicht-mannigfaltige Kante hinweg.
- Gekrümmte, tangentiale Linienberührungen (siehe Umfang).

## Anti-Ziele

- Ein echter Fehler (Lücke, falsch orientierte Fläche, doppelte Fläche) darf durch die gelockerte
  Prüfung nicht mehr als gültig durchgehen.
- Gewöhnliche Modelle dürfen ihre Körperzahl, Körperreihenfolge oder Körper-Schlüssel nicht ändern.
- Kein Absturz und kein stiller falscher Körper bei Folge-Features (Verrunden, Verschieben, Messen,
  Schnittansicht, Kollision) auf einem solchen Körper.

## Rahmen

- Rust-Workspace, eigener B-Rep-Kernel (`planora-kernel`), Feature-Schicht `planora-feature`,
  Netz `planora-mesh`, Messen `planora-measure`, STEP `planora-step`, App `planora-app`.
- Dateiformat unverändert: Projektdateien speichern nur den Feature-Baum, keine Topologie. Auf master
  ergaben alle betroffenen Fälle bisher einen Fehler; gespeicherte Dateien mit solchen Körpern gibt
  es also nicht.
- Neue Texte nur über `tr!`/.ftl (de und en). Keine Farb-Literale. Lizenzen per cargo deny.
- Volltest `tools/pruefung.ps1` (Windows, dann `-Linux`) vor dem Merge; Merge nur auf „bitte mergen“.

## Wege (entschieden)

- **A, echte nicht-mannigfaltige Kante im Kernel — gewählt.** Die Topologie (`HalfEdge {edge,
  forward}`, Partner per Suche über alle Loops) erlaubt schon mehrfach benutzte Kanten. Geändert
  werden Prüfung, Dichtheits-/Masseprüfung, Feature-Schicht, Kantenbezüge, Verrunden-Meldung und
  STEP-Export. Einziger Weg, der Kanten-/Flächenzahlen, Auswahl und Messen wie Fusion liefert.
- B, zwei getrennte Stücke unter einem Namen: schneller, aber doppelte Kante, abweichende Zählung
  und Auswahl, viele Sonderfälle. Verworfen.
- C, Stand der Nacharbeit (zwei Körper bzw. Fehlermeldung): von Dennis verworfen.

## Entwurf

### Kernel-Topologie und Prüfung (`validate.rs`)
- Kantenregel neu: je Kante Gesamtzahl der Benutzungen gerade und ≥ 2, Vorwärts- gleich
  Rückwärtsbenutzungen. Bisher `total == 2` und `forward == backward == 1`.
- Euler-Poincaré je Shell: für Shells mit nicht-mannigfaltigen Kanten oder Ecken so verallgemeinern,
  dass gültige Fälle (zwei Würfel an Kante/Ecke, verschachtelt mit Loch) bestehen und die bisherigen
  Fehlerfälle weiter erkannt werden. Wie (Korrekturterm je Klemmkante/-ecke oder Euler je
  Teilbereich nach gedanklichem Aufschneiden) entscheidet der Umsetzer; Tests beider Richtungen
  sind Pflicht.
- `ValidationError::EdgeUseCount` bleibt für ungerade/einseitige Zählungen.

### Shell- und Körperbegriff
- Eine Shell ist die Menge der Flächen, die über gemeinsame Kanten **oder gemeinsame Ecken**
  zusammenhängen (Ecke-an-Ecke ist in Fusion ebenfalls 1 Shell). Ein Körper (Lump) ist wie bisher
  eine äußere Shell mit ihren Hohlräumen; `split_lumps` bleibt shell-basiert.
- Folge: Kantenberührung und Eckberührung ergeben 1 Shell und 1 Körper. Getrennte Stücke ohne
  Berührung bleiben getrennte Körper (unverändert).
- Hohlräume, die die Außenhaut nur an einer Kante/Ecke berühren: gelten als Teil derselben Shell
  (keine Hohlraum-Shell mehr). Umsetzer prüft, dass Volumen und Innen/Außen-Klassifikation dabei
  stimmen.

### Boolesche Operationen (`boolean/`)
- `result_error`: Abbildung „Kante mehrfach benutzt ohne Überlappung → AmbiguousContact“ entfällt;
  ebenso der Zweig mit `split_edge_touching_lumps` nach der Ergebnisprüfung. Das Nähen (`sew.rs`)
  hängt die 3./4. Benutzung schon heute an dieselbe Kante.
- Ecken: die Nähstufe vereint Ecken mit gleicher Lage zu einer Ecke, damit sich Bereiche eine Ecke
  teilen (falls heute nicht schon so).
- Tests aus `boolean_basic.rs` und `lumps.rs`, die das alte Verhalten festschreiben, werden auf das
  neue Verhalten umgeschrieben (Liste in „Betroffene Tests“).

### Netz, Masse, Messen
- `planora-mesh` `is_watertight`: je gerichteter Netzkante gilt „Anzahl == Anzahl der Gegenrichtung“
  statt „genau einmal“. Damit ist ein solcher Körper geschlossen, `MassProperties.closed` true, kein
  „ungenau“-Kennzeichen.
- `planora-measure` `closed()`: gerade Benutzung und Vorwärts == Rückwärts statt `== 2`.
- `edges_between` (topology.rs) und `curvature::sharp_edges`: alle Flächenpaare einer Kante
  betrachten; eine nicht-mannigfaltige Kante gilt als scharfe Kante.

### Kantenbezüge (`refs.rs`)
- `EdgeRef` einer nicht-mannigfaltigen Kante braucht eine deterministische Wahl des Flächenpaars
  (z. B. das Paar, das als „Keil“ zusammengehört, nach kleinster stabiler Flächenkennung). Ein
  gespeicherter Bezug muss nach Neuberechnung dieselbe Kante treffen.

### Verrunden/Fasen
- `edge_sides` lehnt Kanten mit ≠ 2 Benutzungen ab; Meldungstext `kernel-blend-edge-used-times`
  umformulieren zu eigener, klarer Aussage (z. B. „Diese Kante grenzt an mehr als zwei Flächen und
  lässt sich nicht verrunden.“), de/en.
- Verrunden einer normalen Kante an einem nicht-mannigfaltigen Körper muss gehen, auch wenn sie an
  einer Klemmecke endet; sonst klare Meldung, nie Absturz. Probe-Test Pflicht.

### Feature-Schicht (`planora-feature`)
- Kantenberührung und Eckberührung zählen als Berührung: Verbinden nimmt den Nachbarn mit auf,
  Ergebnis ein Körper (wie Fusion). Der Operationsvorschlag/die Berührungsliste listet ihn.
- `merge_piece`: der Zweig für `AmbiguousContact` aus Kantenkontakt und die Meldung
  `extrude-self-touch-edge` entfallen. `AmbiguousContact` aus echten Flächen-Mehrdeutigkeiten
  (split.rs) bleibt wie bisher.
- `merge_touching` (mehrere Werkzeuge einer Extrusion): Werkzeuge, die sich nur an Kante/Ecke
  berühren, werden ein Körper (gemessen: zwei Rechtecke Kante an Kante → 1 neuer Körper).
- `split_if_touching`/Boolean-Feature: kein Aufteilen mehr an Kanten.
- Körper-Schlüssel (`piece_keys`, `largest_first`): für gewöhnliche Modelle unverändert; neue
  Zusammenfassungen ändern nur Fälle, die auf master Fehler waren.

### STEP
- Export: Körper mit nicht-mannigfaltigen Kanten/Ecken an diesen Stellen in mannigfaltige Volumen
  trennen (dafür die vorhandene Keil-Trennung aus `sew.rs` als eigene Funktion weiterverwenden,
  um Ecken erweitert) und je Volumen ein `MANIFOLD_SOLID_BREP` schreiben, wie Fusion.
- Import: eine einzelne `CLOSED_SHELL` mit mehrfach benutzten Kanten (nicht-mannigfaltig) wird
  angenommen (gelockerte Prüfung). Mehrere `MANIFOLD_SOLID_BREP`, die sich berühren, werden **nicht**
  zusammengeführt: Rundreise Export→Import ergibt wie in Fusion 2 Körper.

### Folge-Operationen auf einem solchen Körper (Entscheidung Claude, nach Fusion-Tabelle)
- Boolesche Operationen mit einem nicht-mannigfaltigen Körper als Eingang müssen gehen: Schlitz
  durch einen Würfel (abgetrenntes Stück eigener Körper, Rest bleibt verbunden), einen Würfel ganz
  wegschneiden (danach mannigfaltig, Klemmkante aufgelöst), dritten Körper an die Klemmkante setzen.
  Innen/Außen-Einordnung und Punkt-im-Körper an der Klemmkante entsprechend robust machen.
  Diese Fälle gehören zur Abnahme.

### App
- Körperliste, Eigenschaften (Volumen, Masse), Messen, Schnittansicht, Kollisionsprüfung und
  Auswahl funktionieren mit einem solchen Körper. Die Kante ist einmal anwählbar.

## Betroffene Tests (müssen auf neues Verhalten umgeschrieben werden)
`planora-kernel/tests/boolean_basic.rs` (boxes_touching_only_at_an_edge_do_not_panic,
edge_touch_union_is_reported_as_contact, cut_below_boss_with_same_footprint_leaves_two_lumps_touching_at_edges,
union_overlapping_one_lump_and_edge_touching_another_is_valid,
body_touching_itself_at_an_edge_stays_an_error, boxes_touching_only_at_a_corner_give_two_shells),
`boolean/mod.rs` Unit-Test edge_use_count_is_contact_only_without_interior_overlap,
`planora-kernel/tests/lumps.rs` gathered_lumps_are_valid_and_split_back,
`kernel_speaks_english.rs`, `planora-feature/tests/ops.rs` boolean_splits_pieces_touching_at_edges_into_bodies,
`extrude_handtest.rs` cut_below_boss_with_same_footprint_is_valid,
`extrude_ops.rs` join_with_edge_touching_neighbour_joins_only_the_face_contact und
one_tool_touching_by_face_and_by_edge_is_a_named_error, `planora-app/tests/extrude_state.rs`
edge_touching_neighbour_keeps_face_contact_in_the_list, Kollision (`interference_job`) und
Schnitt (`planora-drawing/src/section.rs`) prüfen.

## Dem Umsetzer überlassen
- Genaue Euler-Verallgemeinerung, Datenstruktur der Keil-Zuordnung, Reihenfolge der Schritte.
- Ob `gather_lumps` bleibt oder entfällt.
- Aufteilung in Tasks; Test-Hilfen für L- und Haken-Werkzeuge.

## Abnahme
- Neue Tests mit den Zahlen der Fusion-Tabelle (Körperzahl, Flächen 12, Kanten 23, Ecken 14,
  Volumen 2000 mm³ für Kante-an-Kante; 1 Körper für Ecke-an-Ecke; STEP mit 2 Volumen; Rundreise
  ergibt 2 Körper).
- Je ein Test für teilweise überdeckte Kante (1 Körper, 2000 mm³), Kante in fremder Fläche, Ecke
  auf fremder Kante und Ecke in fremder Fläche (je 1 Körper, gültig, Volumen = Summe).
- Folge-Operationen: Schlitz, Würfel wegschneiden, dritter Körper an der Klemmkante, Verrunden
  einer normalen Kante, Verrunden der Klemmkante (klare Meldung).
- Volltest Windows und Linux grün; danach Handtest auf Dennis' Go.
