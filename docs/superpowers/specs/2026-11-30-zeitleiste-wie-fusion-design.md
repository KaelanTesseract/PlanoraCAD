# Zeitleiste wie Fusion – Design

- Datum: 2026-11-30
- Status: **Freigegeben von Dennis am 2026-11-30**
- Ersetzt in Teilen: `specs/2026-10-24-verlaufsleiste-design.md` (Variante B „Marker je Körper“ und
  die Sperre „Körper ist zurückgesetzt“ fallen weg; Farben, Abspielknöpfe und Doppelklick bleiben).
- Belege zu Fusion: `.superpowers/sdd/zeitleiste/fusion-recherche.md` (Kürzel [API], [Tut],
  [Forum], [?]). Was dort nicht belegt ist, steht hier als **Annahme**.

## 1. Ziel und Warum

Die Leiste unten zeigt heute nur die Schritte **eines** Körpers (`Document::chain(tip)`), und jeder
Körper hat eigene Rückrollstellen (Format 11). Das passt nicht zu Fusion und hat zwei sichtbare
Fehler:

- Zwei Plug-in-Körper ohne Eltern erscheinen je als „Schritt 1 von 1“: Jeder ist ein eigener
  Körper mit einer Kette aus einem Schritt.
- Plug-in-Netzkörper (`PluginRecipe::Mesh`) erscheinen gar nicht, weil `produces_body`
  (`planora-feature/src/rollback.rs:12-24`) sie ausschließt und sie so nie eine Spitze sind.

Ziel: **eine** durchgehende Zeitleiste über alle Features des Dokuments, mit **einem** Marker,
Einfügen am Marker, Umordnen per Ziehen und Gruppen – so, wie Fusion sie bedient (Projektregel
„genau wie Fusion“). Die Reihenfolge von `Document::features` ist schon heute die Zeitleiste
(`model.rs:885`), und `insert_feature` fügt schon am Marker ein (`recompute.rs:50-83`). Der Umbau
ist darum vor allem: Rückrollstellen weg, Leiste über alles, Umordnen und Gruppen neu.

## 2. Ziele, Nicht-Ziele, Anti-Ziele

**Ziele**
- Eine Leiste mit allen Features: Skizzen, Ebenen, Leinwände, Grundkörper, Extrusionen, Boolesche
  Schritte, STEP- und Netzkörper, Plug-in-Körper aller Arten (auch Netz).
- Ein Marker für das ganze Dokument; Ziehen, Knöpfe, Pfeiltasten, „Marker hierhin“.
- Neue Schritte entstehen am Marker; was dahinter liegt, rechnet beim Vorschieben neu. Spätere
  Verbraucher eines Körpers arbeiten mit dem neuen Stand weiter (Umhängen, §4.3).
- Bearbeiten eines Schritts setzt den Marker vorübergehend hinter ihn, wie Fusion (§4.10).
- Umordnen per Ziehen (ein Schritt, mehrere, eine Gruppe), nur wenn der Marker am Ende steht.
- Gruppen: anlegen, auf-/zuklappen, umbenennen, auflösen (nur Gruppe / mit Inhalt).
- Mehrfachauswahl mit Strg und Umschalt.
- Alte Dateien mit Rückrollstellen öffnen sich ohne Datenverlust, mit Hinweis.
- Alles vor dem nächsten Push (Dennis' Wahl, Umfang C).

**Nicht-Ziele**
- „Design-Verlauf erfassen“ ausschalten (direktes Modellieren ohne Zeitleiste, Fusion [Tut]).
- Zeitleiste je Komponente: PlanoraCAD hat keine Komponenten.
- Verschachtelte Gruppen (Fusion erlaubt sie nicht, [Tut]).
- Neue Exportlogik: Export schreibt weiter den Stand am Marker.

**Anti-Ziele** (wäre trotz Funktion ein Fehlschlag)
- Beim Öffnen einer Format-11-Datei geht ein Feature, eine Skizze oder ein Wert verloren, oder die
  Datei lässt sich nicht mehr öffnen.
- Eine Datei ohne Gruppen wird anders geschrieben als bisher (außer dem bewusst entfallenden Feld
  `rueckrollstellen`, §5.2).
- Umordnen lässt einen Schritt vor seine Eltern rutschen und erzeugt so stillen Datenverlust
  (z. B. eine Projektion wird unbemerkt zur verlorenen Projektion).
- Ein abgelehntes Ziehen ändert doch etwas (Reihenfolge, Marker, Zähler, Rückgängig-Liste).
- Ein Umordnen braucht zwei Rückgängig-Schritte, oder Abbruch (Esc, Rechtsklick) hinterlässt etwas.
- Der Plug-in-`ModelCache` zeigt nach dem Umordnen einen alten Stand.
- Eine Sperre „zurückgesetzt“ taucht irgendwo noch auf (Menü, Befehlsfeld, Baum).

## 3. Ansätze

### 3.1 Rückrollstellen

| Weg | Inhalt | Bewertung |
|---|---|---|
| **R1 ganz entfernen** | Feld `Document::rollbacks`, `rollback.rs`-Logik, Sperre, Format-11-Schreibregel weg; Laden liest das alte Feld nur noch und zählt es | Ein Zustand, eine Wahrheit; viel Code fällt weg. **Empfehlung, Dennis' Wahl (Entscheidung 2).** |
| R2 intern behalten | Rückrollstellen bleiben im Modell, die Leiste zeigt sie nur nicht | Totes, aber wirksames Modell: Körper wären unsichtbar zurückgesetzt. Abgelehnt. |
| R3 beim Laden umrechnen | Globalen Marker vor die erste Rückrollstelle setzen | Setzt andere Körper mit zurück; ändert, was der Nutzer sieht. Abgelehnt (Dennis: Marker bleibt, Körper ganz berechnet, Entscheidung 3). |

### 3.2 Gruppen

| Weg | Inhalt | Bewertung |
|---|---|---|
| **G1 Nebentabelle mit Mitgliedern** | `TimelineGroups { groups: Vec<TimelineGroup { id, name, members: Vec<FeatureId> }>, next }` am `Document`; Invariante: Mitglieder liegen zusammenhängend in Listenordnung | Ändert weder Indizes noch Marker noch Neuberechnung; Mitgliedschaft ist eindeutig, auch am Rand. **Empfehlung.** |
| G2 Bereich (erste, letzte Id) | Gruppe als Spanne | Kompakt, aber unklar beim Einfügen am Rand und beim Löschen des Randschritts (Grenzen nachziehen). Abgelehnt. |
| G3 Eintrag in `features` | `FeatureKind::Group` wie Fusions `TimelineGroup` [API] | Marker, `index_of`, Neuberechnung, Status, Format, Plug-in-Abschnitte und Baum müssten Gruppen überall überspringen. Zu teuer, fehleranfällig. Abgelehnt. |

Name: `TimelineGroup` (nicht „Gruppe“ allein), damit es nicht mit den Skizzengruppen im Browser
(`sketch_groups.rs`, Format 22) verwechselt wird.

### 3.3 Prüfung beim Umordnen

| Weg | Bewertung |
|---|---|
| **P1 Kandidatenreihenfolge bauen und ganz prüfen** | Neue Reihenfolge erzeugen, dann für jeden Schritt alle Regeln (§4.4) prüfen. Linear in Schritten mal Bezügen; deckt Mehrfachauswahl und Gruppen ohne Sonderfälle ab. **Empfehlung.** |
| P2 nur die verschobenen Schritte gegen Eltern und Kinder prüfen | Schneller, übersieht aber die Körper-Verbrauch-Regel (§4.4 Regel 3) bei Mehrfachauswahl. Abgelehnt. |

## 4. Verhalten im Einzelnen

### 4.1 Inhalt der Leiste

- Ein Eintrag je Feature in `Document::features`, links alt, rechts neu (Fusion [Tut]).
  Zugeklappte Gruppen zeigen einen Eintrag für die ganze Gruppe.
- Symbol wie heute (`FeatureIcon`, Plug-in-Symbol bei `PluginBody`).
- **Farbe:** Ein Schritt, der einen Körper erzeugt oder ändert, trägt die Körperfarbe wie bisher
  (`body_color`, Palette `theme::BODY_COLORS`, Index aus `body_root`). Maßgeblich ist der Körper
  (Spitze aus `body_tips`), in dessen Kette der Schritt liegt; liegt er in mehreren, die erste
  Spitze in Baumreihenfolge. **Skizzen, Ebenen und Leinwände sind neutral** (Graphit-Grau, neues
  Theme-Token `STEP_NEUTRAL`). Begründung: Eine Skizze speist oft mehrere Körper; eine Körperfarbe
  wäre dann zufällig und spränge nach einem Vereinigen um. Plug-in-Netzkörper haben keine Spitze;
  sie bekommen die Palettenfarbe ihrer eigenen Kennung (`id % len`), damit sie wie Körper wirken.
- Schritte hinter dem Marker sind abgeblendet (wie heute `StepState::Inactive`).
- Statustext: „Schritt n von m“ (n = Marker, m = Anzahl Features); „Körper wählen“ entfällt.

### 4.2 Marker

- Ein senkrechter Strich mit Griff zwischen zwei Einträgen (wie heute `paint_marker`).
- **Ziehen:** rastet an jeder Lücke ein (`gaps`, `view.rs:695`), jetzt bis ganz ans Ende; es gibt
  kein `reachable_end` mehr.
- **Knöpfe:** Anfang, Schritt zurück, Abspielen/Anhalten, Schritt vor, Ende (Fusion [Tut]).
  Abspielen bleibt eine Geste = ein Rückgängig-Schritt (`is_playing`).
- **Pfeiltasten** links/rechts, wenn der Marker den Fokus hat (wie heute, `view.rs:755-775`).
- **Klick** auf einen Schritt wählt ihn (Marker bleibt). **Doppelklick** öffnet ihn
  (`open_step`); dabei springt der Marker vorübergehend hinter den Schritt (§4.10).
- **„Marker hierhin“** im Kontextmenü: Marker direkt hinter den Schritt (Fusion „Roll History
  Marker Here“ [Tut/Forum]); bei einer zugeklappten Gruppe nicht angeboten (Fusion [Forum]).
- Zugeklappte Gruppe: Der Marker steht nie in ihr (Fusion [Forum]). Schritt vor/zurück und
  Abspielen springen über die ganze Gruppe (**Annahme A3**). **Gebaut:** Landet der Marker doch in
  einer zugeklappten Gruppe (Ziehen, „Marker hierhin“, Einfügen, Rückgängig, Wiederholen, schneller
  Weg in `restore`), klappt sie auf (`AppState::open_marker_group`, zentral). Ob Fusion das so tut,
  ist nicht belegt (offene Punkte).
- Aufgeklappte Gruppe: Der Marker kann zwischen zwei Mitgliedern stehen (Fusion [Forum]).
- **Strg+Z bricht zuerst Laufendes ab** (offenes Bearbeiten, laufender Plug-in-Dialog, Ziehen) und
  macht erst dann Rückgängig. Ein Ziehen bricht ohne Spur ab bei Fokusverlust, nicht gezeichneter
  Leiste, Tabwechsel und Dokumentänderung.
- Jede Markerbewegung bleibt ein Rückgängig-Schritt „Zeitleistenmarke setzen“
  (`undo-timeline-marker`), wie heute der globale Marker.

### 4.3 Einfügen am Marker

- Jeder neue Schritt (Werkzeug, Import, Plug-in) entsteht direkt vor dem Marker; der Marker
  rückt hinter ihn (`insert_feature`, schon so). Fusion [Forum].
- Was hinter dem Marker liegt, bleibt unberechnet (`NotComputed`). Wird der Marker vorgeschoben,
  rechnet es neu. Scheitert ein Schritt dann, zeigt die Leiste ihn rot mit Meldung (**Fehler statt
  Sperre**); er wird nicht gelöscht, Rückgängig hilft.
- Die bisherige Sperre (`refuse_if_locked`/`lock_reason`) entfällt ganz: Auf jedem sichtbaren
  Körper darf man aufbauen, egal wo der Marker steht.

**Umhängen der Verbraucher – Festlegung (Claude, nach Fusion-Regel).** Ein `BodyRef { feature,
index }` meint einen bestimmten Stand eines Körpers. Beispiel: X erzeugt einen Körper, C
(Vereinigen) verbraucht X. Der Marker steht vor C, und der Nutzer fügt ein Verrunden F auf X ein.
Ohne Umhängen verbräuchten F und C beide X; C würde rot. In Fusion arbeitet C danach mit dem
verrundeten Körper weiter. PlanoraCAD macht es genauso:
- Auslöser: Der neue Schritt N verbraucht oder ersetzt Körper (`consumed_bodies()` nicht leer:
  Verschieben, Verrunden, Vereinigen). Schritte ohne Verbrauch (neue Körper, Skizzen, Import,
  Plug-in-Körper) hängen nichts um.
- Für jeden verbrauchten Stand `r` schreibt `insert_feature` in allen Features **hinter** N jeden
  Körperbezug, der genau `r` meint, auf den neuen Stand von N um: Verbraucher (Ziel und Werkzeug
  von Vereinigen, Körper von Verschieben und Verrunden) und Leser (Skizze auf Fläche, Ebene an
  Körper, Leinwand auf Fläche, Kopierquellen von Skizzen). Neuer Stand: `BodyRef { feature: N,
  index: 0 }` bei Verschieben und Verrunden. Bei Vereinigen gehen Bezüge auf das Ziel auf das
  Ergebnis; Bezüge auf das Werkzeug nur, wenn die Art das Werkzeug im Ergebnis aufgehen lässt
  (Vereinigung), sonst bleiben sie und werden wie in Fusion rot (das Werkzeug ist weg).
- Umgeschrieben wird nur, was einen `BodyRef` trägt (Vereinigen, Verschieben, Verrunden). Leser
  tragen `FaceRef`/`EdgeRef` nur mit `origin` und finden ihre Fläche über die sichtbaren Körper an
  ihrer Stelle; sie folgen dem neuen Stand darum ohne Umschreiben (Test
  `skizze_auf_flaeche_hinter_dem_marker_folgt_dem_neuen_stand`, Preflight F22).
- Kanten- und Flächennamen hängen an ihrem Ursprungs-Feature (`naming_origin`) und bleiben
  unverändert; umgehängt wird nur der Körperstand.
- Vor N kann es keinen Verbraucher von `r` geben, der noch gilt: Sonst wäre `r` am Marker nicht
  sichtbar und N hätte ihn nicht wählen können.
- Jedes umgeschriebene Feature bekommt eine neue Version (`bump`); so verwirft `cache_key` sein
  altes Ergebnis. Einfügen und Umhängen sind **ein** Rückgängig-Schritt mit dem Namen des neuen
  Schritts; Rückgängig stellt die alten Bezüge her. `edits` steigt einmal.
- Steht der Marker am Ende, gibt es nichts umzuhängen.
- **Beim Umordnen wird nicht umgehängt.** Dort verhindert Regel 3 (§4.4), dass ein Leser hinter
  seinen Verbraucher rutscht. Begründung: Umordnen soll die Bedeutung der Bezüge nicht still
  ändern; was ein Schritt meint, legt der Nutzer beim Anlegen fest.
- Gruppen: Steht der Marker **zwischen zwei Mitgliedern** derselben Gruppe, wird der neue Schritt
  Mitglied. Am Rand einer Gruppe (vor dem ersten oder hinter dem letzten Mitglied) bleibt er
  außerhalb (**Annahme A4**).

### 4.4 Umordnen per Ziehen

**Voraussetzungen**
- Marker steht am Ende (Dennis' Wahl, Fusion [Tut/Forum]). Sonst startet kein Ziehen; die
  Statuszeile sagt: „Zum Umordnen zuerst ans Ende der Zeitleiste springen.“
  (`history-move-needs-end`). Kein automatischer Sprung.
- Keine offene Skizze, kein offener Erzeugen-/Bearbeiten-Dialog und keine offene Rückfrage (`DocTab::dialog_open`, als `AppState::dialog_open` an der Leiste; sperrt nur das Umordnen).
- Schreibgeschützte Version: kein Ziehen.

**Was gezogen wird:** der Schritt unter der Maus; ist er Teil der Auswahl, die ganze Auswahl; eine
zugeklappte Gruppe und der Kopf einer aufgeklappten Gruppe ziehen alle Mitglieder. Mehrere Schritte
landen zusammenhängend in ihrer bisherigen Reihenfolge am Ziel (Fusion: abhängige mit auswählen und
zusammen ziehen [Tut]). **Gebaut (Ledger Task 10 und 13):** Eine ganze Gruppe (alle Mitglieder in der
Auswahl) wandert als Einheit mit, auch mehrere und zusammen mit losen Schritten; lose Schritte bleiben
lose (wie die Prüfung auf `NestedGroup`; Fusion bewegt ganze Gruppen als eine Einheit). Ohne diese
Regel löste ein Ziehen nach außen die Gruppe auf, so fand es die erste Prüfung.

**Regeln** (geprüft an der ganzen neuen Reihenfolge, Weg P1):
1. Kein Schritt vor seine Eltern.
2. Kein Schritt hinter seine Kinder (folgt aus 1, eigene Meldung für den Nutzer).
3. Kein Schritt, der einen Körper liest (Verrunden, Verschieben, Vereinigen, Skizze auf Fläche,
   Ebene an Körper, Leinwand auf Fläche), hinter den Schritt, der diesen Körper verbraucht
   (`consumed_bodies`), und kein Verbraucher vor einen solchen Leser. Sonst fände der Leser den
   Körper nicht mehr.
4. Ein Ziel in der eigenen Auswahl ist kein Ziel.
5. Eine Gruppe darf nicht in eine andere Gruppe (keine Verschachtelung).

**Vorher und nachher vergleichen – Festlegung (Claude, nach Fusion-Regel).** Die Regeln 1–3
gelten nur für **neue** Verstöße. `check_move` bestimmt die Verstöße der heutigen Reihenfolge und
die der neuen Reihenfolge. Abgelehnt wird nur, wenn die neue Reihenfolge einen Verstoß enthält,
den es vorher nicht gab. Verstöße, die schon bestehen (alte Dateien, Fehlerzustände), blockieren
unbeteiligte Verschiebungen nicht. Ein Verschieben, das bestehende Verstöße verringert, ist
erlaubt. Die Rückmeldung beim Ziehen nennt nur den ersten neuen Verstoß.

**Eltern – harte UND schwache Bezüge (Festlegung).** Eltern sind `dependencies()`,
`weak_dependencies()` und die losen Herkünfte der Kopien (`CopySource::loose_origins`), also
alles, was `cache_key` (`recompute.rs:335-369`) als Eingang zählt. Gezählt wird ein schwacher
Bezug nur, wenn er **heute intakt** ist (Quelle vorhanden und davor). Begründung:
- Schwach heißt in PlanoraCAD „Löschen der Quelle löscht nicht mit“ – das betrifft das Löschen,
  nicht die Reihenfolge.
- Schöbe man eine Projektion vor ihre Quelle, würde der Bezug still verloren (Warnung statt
  Kurve am Ort). Das ist genau das Anti-Ziel „Umordnen bricht Abhängigkeiten“.
- Fusion lässt einen Schritt nicht vor das Feature, von dem er abhängt [Forum]; projizierte
  Geometrie ist dort eine solche Abhängigkeit (**Annahme A1**).
- Ein schon verlorener Bezug hindert nichts: Es gibt nichts mehr zu brechen.

**Rückmeldung beim Ziehen**
- Ab 4 px Weg wird aus dem Klick ein Ziehen; ein halbdurchsichtiges Bild der Schritte folgt der
  Maus; am Rand der Leiste rollt sie mit.
- An der Lücke unter der Maus erscheint eine Einfügelinie: Akzentfarbe, wenn erlaubt; rot und
  Mauszeiger „verboten“, wenn nicht. Ein Tooltip nennt den Grund, z. B. „‚Extrusion 1‘ braucht
  ‚Skizze 1‘ davor.“ (Fusion gibt keinen Grund an [Forum]; PlanoraCAD tut es bewusst, §8 A2.)
- Loslassen auf erlaubtem Ziel: ein Rückgängig-Schritt „Schritte verschieben“. Loslassen auf
  verbotenem Ziel oder Esc/Rechtsklick: nichts geschieht, kein Rückgängig-Eintrag.
- Aufgeklappte Gruppe: Lücken zwischen Mitgliedern und die Innenränder (innerhalb der Klammer)
  machen den Schritt zum Mitglied; Lücken außerhalb der Klammer nicht. Wer ein Mitglied aus der
  Klammer zieht, nimmt es aus der Gruppe. **Abweichung vom ersten Entwurf:** Eine leere Gruppe
  entsteht nur durch Löschen, nicht durch Ziehen: Wer alle Mitglieder zieht, bewegt die ganze Gruppe
  (siehe oben), statt sie leerzuziehen. Grund: Ein Ziehen soll Gruppen nicht still auflösen. Ein
  **Randmitglied** (erstes oder letztes) lässt sich nach außen ziehen, auch an derselben Stelle:
  `behind_block` in `history_bar/drag.rs` deutet die Lücke direkt vor einem zusammenhängend
  gezogenen Block als die Stelle dahinter, damit sie kein „Ziel in der Auswahl“ ist (§5.4).
- Danach rechnet das Dokument neu; Schritte, die nun scheitern (Fusion-Beispiel: Verrunden nach
  Schale [Tut]), werden rot. Rückgängig stellt die alte Reihenfolge her.

### 4.5 Gruppen

- **Anlegen:** Mehrfachauswahl zusammenhängender Schritte, Kontextmenü „Gruppe erstellen“
  (Fusion [Tut]). Nicht zusammenhängend: Eintrag gesperrt, Tooltip „Nur zusammenhängende
  Schritte lassen sich gruppieren.“ Enthält die Auswahl nur einen Teil einer Gruppe oder eine
  ganze Gruppe: gesperrt, „Gruppen lassen sich nicht verschachteln.“ Ein einzelner Schritt darf
  eine Gruppe bilden (Fusion [Tut]: ein Eintrag je Gruppe genügt).
- Name: „Gruppe1“, „Gruppe2“ … (kleinste freie Zahl, **ohne Leerzeichen**; Fusion: „Group1“); die
  neue Gruppe ist aufgeklappt und direkt im Umbenennen-Modus (**Annahme A5**). **Abweichung vom
  ersten Entwurf** („Gruppe n“ mit Leerzeichen): gebaut wie die Skizzengruppen im Baum.
- Marker-Lage egal: Gruppieren ändert keine Reihenfolge.
- **Auf-/Zuklappen:** Plus/Minus am Gruppeneintrag (Fusion [Tut]). Zuklappen ist gesperrt, wenn
  der Marker zwischen zwei Mitgliedern steht (Tooltip „Der Marker steht in der Gruppe.“,
  **Annahme A3**). Der Zustand gilt je Tab, ist kein Rückgängig-Schritt und wird nicht
  gespeichert; nach dem Öffnen sind alle Gruppen zugeklappt, außer der, in der der Marker steht.
- Zugeklappt: ein Eintrag mit Gruppensymbol, neutraler Farbe, Name; Fehler/Warnung des
  schlimmsten Mitglieds als Abzeichen; Tooltip mit Name und Liste der Mitglieder (Fusion zeigt
  beim Überfahren die betroffenen Features [Tut]).
- Aufgeklappt: eine flache Klammer über den Mitgliedern mit Name und Minus-Knopf.
- **Umbenennen:** Kontextmenü oder Doppelklick auf den Namen der Klammer; Enter übernimmt, Esc
  bricht ab (nichts bleibt). Leer heißt: alter Name.
- **Auflösen** (Kontextmenü „Löschen“ an der Gruppe, Fusion [Tut/Forum]): kleine Rückfrage
  (`.fixed()`) mit „Nur Gruppe löschen“ (Inhalt bleibt, Fusion „Delete group and expand its
  contents“), „Gruppe und Inhalt löschen“ und „Abbrechen“. „Mit Inhalt“ verhält sich wie das
  heutige Löschen mehrerer Schritte samt Rückfrage zu Abhängigen.
- **Unterdrücken** am Gruppeneintrag unterdrückt alle Mitglieder in **einem** Rückgängig-Schritt;
  „Aktivieren“ hebt es für alle wieder auf, ebenfalls in einem Schritt. Festlegung (Claude, nach
  Fusion-Regel); **Annahme A6**, weil das Fusion-Verhalten nicht belegt ist.

### 4.6 Kontextmenü

An einem Schritt (Reihenfolge; heutige Einträge aus `step_menu_items`, `view.rs:633-661`, bleiben):
1. Bearbeiten (Skizze: „Skizze bearbeiten“)
2. Marker hierhin
3. Umbenennen
4. Unterdrücken / Aktivieren (gilt für die ganze Auswahl)
5. Im Browser suchen (wählt die Baumzeile und rollt hin; Fusion [Tut/Forum])
6. Gruppe erstellen (nur mit Mehrfachauswahl, Regeln §4.5)
7. Skizzenebene neu festlegen (nur Skizze, wie heute)
8. Verlorene Projektionen verwalten (wie heute)
9. Löschen (gilt für die ganze Auswahl)

An einer Gruppe: Aufklappen/Zuklappen, Umbenennen, Unterdrücken/Aktivieren, Im Browser suchen
(wählt alle Mitglieder), Löschen (Rückfrage §4.5). Kein „Marker hierhin“ (Fusion [Forum]).

Im Baum an einer Körperzeile neu: „In Zeitleiste suchen“ (wählt die Schritte des Körpers, rollt
zum letzten).

Die genauen deutschen Fusion-Bezeichnungen prüft der Umsetzer (§8 A8).

### 4.7 Mehrfachauswahl

- Klick: nur dieser Schritt. Strg+Klick: hinzu/weg. Umschalt+Klick: Bereich vom letzten
  geklickten bis hier (Fusion [Tut]). Zugeklappte Gruppe zählt als ihre Mitglieder.
- Auswahl je Tab in `AppState` (neues Feld `timeline_selection: Vec<FeatureId>`), nicht im
  Rückgängig. Klick auf leere Leiste oder Esc leert sie. Gelöschte Ids fallen heraus.
- Die erste gewählte Id füllt weiter `selected_feature` (Eigenschaften, Baum-Markierung).

### 4.8 Fehler- und Warnfarben, Tooltips, Barrierefreiheit

- Rot = Fehler, gelb = Warnung (Fusion [Forum/Support]); Abzeichen wie heute (`view.rs:562-573`).
  Unterdrückt: durchgestrichen/abgeblendet wie heute.
- Tooltip am Schritt: Name, Art, Zustand (Fehlertext, Warnung, „Zurückgesetzt“ hinter dem Marker,
  „Unterdrückt“), Plug-in (`history-plugin-body-owner`), Doppelklick-Hinweis. Steht der Marker
  nicht am Ende, zusätzlich „Zum Umordnen erst ans Ende springen.“
- AccessKit-Texte (über `tr!`): Schritt „Schritt { $n }: { $name }, { $state }“; Gruppe „Gruppe
  { $name }, { $count } Schritte, auf-/zugeklappt“; Marker wie heute `history-marker-label`;
  Einfügelinie beim Ziehen „Hier einfügen“ / „Hier nicht möglich: { $why }“.

### 4.9 Tasten

Fusion hat für die Zeitleiste keine voreingestellten Kürzel (Nutzer wünschen sich eins für „Roll
History Marker Here“ [Tut/Forum]). Neue Aktionen in `keymap/defaults.rs`, alle belegbar, Bereich
`Model`, Voreinstellung leer:

| Id | Aktion |
|---|---|
| `zeitleiste.anfang` | Marker zum Anfang |
| `zeitleiste.zurueck` | Ein Schritt zurück |
| `zeitleiste.vor` | Ein Schritt vor |
| `zeitleiste.ende` | Marker zum Ende |
| `zeitleiste.abspielen` | Abspielen/Anhalten |
| `zeitleiste.marker_hierhin` | Marker hinter den gewählten Schritt |
| `zeitleiste.gruppe_erstellen` | Gruppe aus der Auswahl |

Die Pfeiltasten am fokussierten Marker bleiben die dokumentierte feste Ausnahme
(`keymap-fixed-history-bar`). Entf löscht die Auswahl über die bestehende Aktion
`modell.loeschen`. Esc bricht ein Ziehen ab. Die Tastenübersicht und der Keymap-Test zählen die
neuen Aktionen mit.

### 4.10 Bearbeiten eines Schritts: Marker springt vorübergehend

**Festlegung (Claude, nach Fusion-Regel).** Wie in Fusion zeigt das Bearbeiten den Stand des
Modells beim bearbeiteten Schritt.

**Heute:** Doppelklick in Leiste oder Baum ruft `open_step` → `browser::edit`
(`browser.rs:2981-3010`). Eine Skizze öffnet sich (`open_sketch`), ein Plug-in-Körper geht an
sein Plug-in (`plugin_edit_requests`), eine Leinwand oder ein anderes Feature öffnet den Dialog
„Bearbeiten“ (`edit_request` → `open_edit_in`). Der Marker bleibt dabei stehen. Ein Schritt
hinter dem Marker bekommt nur neue Werte; seine Folgen rechnen erst, wenn der Marker vorrückt.
Ein Schritt vor dem Marker wird mit allen späteren Schritten im Blick bearbeitet.

**Neu:**
- Beim Öffnen merkt sich die Bearbeitung den alten Marker `m0` und setzt den Marker hinter den
  Schritt (Index + 1). Das gilt für Skizzen, den Dialog „Bearbeiten“, Leinwände und
  Plug-in-Körper, egal ob der Weg über die Leiste oder den Baum geht.
- Beim **Bestätigen** (Dialog OK, „Skizze fertig stellen“, Ergebnis des Plug-ins) übernimmt das
  Dokument die Änderung, dann kehrt der Marker auf `m0` zurück. Das ist **ein**
  Rückgängig-Schritt mit dem heutigen Namen der Änderung. Das Sprungziel ist kein eigener Schritt:
  Vorher- und Nachher-Bild tragen beide `m0`.
- Beim **Abbrechen** (Esc, Abbrechen, Plug-in bricht ab) kehrt der Marker auf `m0` zurück; das
  Dokument ist inhaltlich wie vorher, und es gibt keinen Rückgängig-Eintrag. Die Zähler
  (`edit_count`, `model_edit_count`) dürfen steigen, damit kein Zwischenspeicher einen alten
  Stand zeigt.
- Während der Bearbeitung ist die Leiste gesperrt (heutiges `lock`): kein Ziehen, kein Abspielen.
  Speichern oder ein Bild für Rückgängig während der Bearbeitung schreibt `m0`, nicht den
  vorübergehenden Marker.
- Steht der Schritt hinter `m0`, springt der Marker dafür nach vorn; beim Zurückkehren sind die
  Schritte dahinter wieder unberechnet (wie vorher).
- Die Rückkehr rechnet nur neu, was sich geändert hat (`cache_key`); Messtest mit vielen
  Schritten.

## 5. Modell und Dateiformat

### 5.1 Wegfall der Rückrollstellen (`planora-feature`)

- Entfällt: `Document::rollbacks`, `set_rollback(_with_report)`, `clear_rollbacks(_with_report)`,
  `clear_all_rollbacks`, `rollback_in_chain`, `rolled_back`, `rolled_back_from`,
  `replace_rollbacks`, `checked_rollbacks`, `prune_rollbacks`, `check_rollback_invariants`
  (`ops.rs:610`), der Abgleich in `delete_with_dependents` (`ops.rs:481-482`) und in
  `recompute_features` (`recompute.rs:138-148`: nur noch „Index ≥ Marker → `NotComputed`“).
- `is_active(id)`: nur noch `index < marker`.
- Bleibt (für Baum und Farben): `body_tips`, `chain`, `produces_body`, `present_weak_dependencies`.
  `rollback.rs` wird zu `timeline.rs` (Ketten, Umordnen, Prüfung); Gruppen in
  `timeline_groups.rs`.
- `Snapshot`: `rollbacks` entfällt; neu `dropped_rollbacks: usize` (nur für den Hinweis nach dem
  Öffnen, wie `dissolved_patterns`; kein Inhalt, nicht gespeichert, nicht in `same_model`).

### 5.2 Laden und Schreiben alter Dateien (`planora-project`)

- `VersionFile::rueckrollstellen` (`format.rs:60`) bleibt als Lesefeld. `rollbacks_from`
  (`convert.rs:5408`) wird zu „zählen“: Längengrenze (`check_len`, `proj-l-rollbacks`) und die
  Regel „erst ab Format 11“ bleiben (eine kaputte Datei bleibt kaputt); unbekannte Kennungen
  prüft es nicht mehr, sie werden ohnehin verworfen. Ergebnis landet in `dropped_rollbacks`.
- Nach dem Öffnen (`state.rs` bei `dissolved_patterns`, ~1900) steht in der Statuszeile, falls
  `dropped_rollbacks > 0`: „Diese Datei hatte Rückrollstellen für einzelne Körper. Die gibt es
  nicht mehr: Alle Körper werden ganz berechnet, der Zeitleistenmarker steht, wo er war. Beim
  nächsten Speichern entfallen sie auch in der Datei.“ (`open-rollbacks-dropped`). Das Dokument
  gilt nach dem Öffnen als unverändert; erst Speichern schreibt.
- Schreiben: `rueckrollstellen` bleibt immer leer und fehlt darum (`skip_serializing_if`). Die
  Regel „11 mit Rückrollstellen“ in `format_with` (`convert.rs:153`) entfällt.
- **Bytegleichheit:** Dateien ohne Rückrollstellen bleiben Byte für Byte gleich. Eine Datei mit
  Rückrollstellen kann es nicht bleiben, denn ihr Inhalt ändert sich bewusst (Dennis'
  Entscheidung 3). Sie wird mit der Nummer geschrieben, die ihr übriger Inhalt braucht; nur mit
  Rückrollstellen als einzigem Format-11-Merkmal also mit einer kleineren Nummer. Das ist richtig
  nach der Regel „neues Format nur, wenn das Dokument das Neue enthält“ und macht die Datei sogar
  wieder für ältere Programme lesbar.
- Ältere Versionen in einem `.pcad`-Projekt (schreibgeschützt) zeigen den Hinweis ohne den Satz
  zum Speichern (Umsetzer wählt den Text).

### 5.3 Gruppen-Daten und Format 28

```rust
pub struct TimelineGroupId(pub u64);
pub struct TimelineGroup { pub id: TimelineGroupId, pub name: String, pub members: Vec<FeatureId> }
pub struct TimelineGroups { pub groups: Vec<TimelineGroup>, pub next: u64 }
```

- Invarianten (geprüft in `check_invariants` und beim Bauen aus dem Snapshot): Mitglieder nicht
  leer, vorhanden, in Listenordnung, lückenlos zusammenhängend; jedes Feature in höchstens einer
  Gruppe; Gruppen in Listenordnung; Name nicht leer, Länge begrenzt; Anzahl begrenzt.
- Gehören zum `Snapshot` (`timeline_groups`) und damit zu Datei und Rückgängig. Sie zählen **nicht
  zum Modell** (wie Skizzengruppen): `edit_count` steigt, `model_edit_count` nicht; `same_model`
  ignoriert sie; der schnelle Weg in `restore` übernimmt sie.
- Pflege: `insert_feature` (Mitglied nur strikt zwischen zwei Mitgliedern, §4.3),
  `delete_with_dependents` (Ids entfernen, leere Gruppen fallen weg), `move_steps` (§5.4).
- **Format 28** nur, wenn es mindestens eine Gruppe gibt: neue Spitze in `format_with`
  (`if !s.timeline_groups.groups.is_empty() { 28 }`), `FORMAT_VERSION = 28`. Datei-Feld
  `zeitleistengruppen: Vec<ZeitleistengruppeDto { name, schritte: Vec<u64> }>` mit
  `skip_serializing_if = "Vec::is_empty"`, Lesen begrenzt (`check_len`), vor Format 28 ein Fehler
  (`proj-since-format`). Die Kennung wird nicht gespeichert (beim Laden 1..n, `next = n + 1`): Sie
  dient nur Rückgängig und dem Klappzustand je Tab. So bleibt eine Datei ohne Gruppen bytegleich,
  auch wenn einmal eine Gruppe angelegt und wieder aufgelöst wurde.

### 5.4 `move_steps` und Prüfung

```rust
pub enum DropTarget { Before(FeatureId), End }
pub enum DropGroup { Outside, Into(TimelineGroupId) }
impl Document {
    /// Prüft, ohne etwas zu ändern (für die Rückmeldung beim Ziehen).
    pub fn check_move(&self, ids: &[FeatureId], to: DropTarget, group: DropGroup) -> Result<(), MoveRefusal>;
    pub fn move_steps(&mut self, ids: &[FeatureId], to: DropTarget, group: DropGroup)
        -> Result<RecomputeReport, FeatureError>;
}
pub enum MoveRefusal { MarkerNotAtEnd, Unknown, TargetInSelection,
    ParentAfter { step: FeatureId, parent: FeatureId },
    ChildBefore { step: FeatureId, child: FeatureId },
    BodyConsumed { reader: FeatureId, consumer: FeatureId }, NestedGroup, NoChange }
```

- Ablauf: Kandidatenreihenfolge bauen → Verstöße der Regeln 1–3 für heute und für die
  Kandidatenreihenfolge bestimmen (`order_violations(order) -> BTreeSet<Violation>`, Festlegung
  (Claude, nach Fusion-Regel), §4.4) → abgelehnt nur, wenn `nachher \ vorher` nicht leer ist;
  `MoveRefusal` trägt den ersten neuen Verstoß → bei Ablehnung nichts ändern
  (keine Version, kein Zähler). Bei Erfolg: Liste umstellen, Gruppen anpassen, `edits += 1`,
  `recompute()`. `NoChange` (gleiche Reihenfolge **und** gleiche Gruppen) ist kein Fehler, aber
  auch kein Rückgängig-Schritt. Der Randmitglied-Fall unten ist **kein** `NoChange`.
- Randmitglied an derselben Stelle aus der Klammer gezogen (gleiche Reihenfolge, nur die Gruppe
  ändert sich): kein `NoChange`, sondern eine reine Gruppenänderung – ein Rückgängig-Schritt, ohne
  Neuberechnung und ohne Modellzähler (`edit_count` steigt, `model_edit_count` nicht; Festlegung
  (Claude), Fix-Runde Task 10).
- Ganze Gruppen (alle Mitglieder gewählt) bewegen sich als Einheit, wie in Fusion – auch mehrere
  und zusammen mit losen Schritten; lose Schritte bleiben lose. `Into(g)` mit einer anderen ganzen
  Gruppe in der Auswahl ist `NestedGroup`; ist g selbst ganz gewählt, wandert g.
- Versionen der Schritte bleiben; `cache_key` merkt selbst, wo sich Eingänge ändern (schwache
  Bezüge „davor“, sichtbare Körper bei lesenden Schritten). Unbeteiligte Schritte werden
  wiederverwendet.
- `ParentAfter` und `ChildBefore` unterscheiden sich nur in der Meldung: Wurde der gezogene Schritt
  verletzt, heißt es „braucht ‚Eltern‘ davor“; wurde ein anderer Schritt verletzt, „‚Kind‘ braucht
  ihn davor“.
- `check_references` (`ops.rs:500`) bleibt für das Anlegen/Ändern; `check_move` nutzt dieselbe
  Elternliste plus schwache Bezüge.

### 5.5 Rückgängig und Beschriftungen

- Ein Befehl = ein Schritt: Umordnen (auch mehrere Schritte, auch Gruppe), Gruppe erstellen,
  umbenennen, auflösen, Gruppe unterdrücken, Mehrfach-Löschen, Einfügen samt Umhängen (§4.3),
  Bearbeiten samt Markersprung (§4.10).
- `undo_labels.rs` (~285): `before.rollbacks`-Zweig und `undo-history-marker` entfallen. Neu, vor
  dem Vergleich der Arten: gleiche Ids, andere Reihenfolge → `undo-timeline-move` („Schritte
  verschieben“); Gruppen anders → `undo-timeline-group-create` / `-dissolve` / `-rename`. Löschen
  mit Inhalt und Unterdrücken behalten ihre heutigen Namen.

### 5.6 Zwischenspeicher

- Plug-in-`ModelCache` (`plugin_model.rs:261`) hängt an `model_edit_count`; `move_steps` erhöht
  `edits`, also ist er danach ungültig. Test dafür.
- Gruppenänderungen ändern `model_edit_count` nicht; der Cache bleibt (richtig, das Modell ist
  gleich).
- `finished_cache` (Skizzenlinien) hängt an Skizzenständen: Rechnet eine Projektion nach dem
  Umordnen neu, ändert sich ihr Stand von selbst.
- Rückgängig eines Umordnens nimmt den vollen Weg (`RestoreKind::Full`), weil sich `features`
  ändert – wie heute bei jeder Modelländerung.

### 5.7 Körpernamen und -reihenfolge

- Körpernamen hängen am Feature und dem Index im Ergebnis (`recompute.rs:254-258`), nicht an der
  Listenposition: Umordnen ändert sie nicht.
- Baum-Reihenfolge nach `body_root` (kleinste Kennung): ebenfalls stabil. Farben ebenso.
- Die Reihenfolge in `visible_bodies` (Plug-in-Abfragen, Stücklisten-Reihenfolge) kann sich ändern;
  Stücklisten-Schlüssel hängen an der Herkunft, nicht am Index (Test).

## 6. Baum links

- Sperranzeige weg: `is_locked` (`browser.rs:673`) und die gedämpfte Darstellung gesperrter
  Körperzeilen entfallen. Körper hinter dem Marker gibt es im Baum nicht (wie heute).
- Sortierung bleibt nach `body_root` (`browser.rs:666`).
- Klick auf eine Körperzeile wählt nicht mehr den „Körper der Leiste“: `history_choice`,
  `select_body`, `history_body` (`state.rs:278`, ~1383-1395) entfallen. Neu: „In Zeitleiste
  suchen“ (§4.6).
- `roll_back_to`/`roll_to_end` (`browser.rs:244-260`) bleiben als Wege zum Marker; das Menü
  „Bearbeiten → Zum Ende der Zeitleiste“ (`app.rs:3063`) bleibt.

## 7. Was wegfällt, was neu getestet wird

**Code, der wegfällt**
- `history_bar/model.rs`: `lock_hint`, `global_hint`, `Activity::rolled`, `StepView::shared`,
  `marker_position(tip)`, `move_marker(tip)`, `dropped_rollbacks`, `to_start(tip)`, `is_locked`,
  `lock_reason`, `refuse_if_locked`, `reachable_end`, `go_to(tip)` (ersetzt durch Funktionen ohne
  `tip`). `steps()` läuft über `doc.features()`.
- Sperr-Aufrufer: `state.rs` ~2129, ~2394, ~2449, ~4019, ~6276, ~6393; `app.rs` ~2619-2636
  (`create_blocked` ohne Sperre, `do_create`-Filter); `commands.rs` ~170-180 (Vergleich mit
  `lock_hint`); `browser.rs` ~1925, ~2348.
- `view.rs`: `reach`, `Bar::hidden`, Statuszweig „Alles aktivieren“/„Gesamter Verlauf
  zurückgesetzt“, `Action::ActivateAll`.
- Texte (de+en): `history-lock-hint`, `history-global-hint`, `history-body-gone`,
  `history-choose-body`, `history-choose-body-first`, `history-activate-all`,
  `history-global-reset`, `history-global-reset-hint`, `history-recompute-all`,
  `undo-history-marker`, `feature-step-not-in-history`, `feature-rollback-unknown`,
  `feature-rollback-twice`, `feature-rollback-same-body`, `proj-rollback-unknown`.
  Bleiben: `history-rolled-back`, `history-before-step-one` (Marker bei 0), `proj-feat-rollbacks`,
  `proj-l-rollbacks`.

**Tests, die wegfallen oder umgeschrieben werden**
- `planora-feature/tests/rollback.rs` (fällt weg; Fälle zu Marker und Löschen wandern nach
  `recompute.rs`/neu `timeline.rs`).
- `weak_refs.rs`, `snapshot.rs`, `plugin_bodies.rs` (feature und app): Rückroll-Fälle raus.
- `planora-project/tests/rollbacks_format.rs` → „Format 11 lesen, verwerfen, zählen, ohne Feld
  schreiben“.
- `planora-app/tests/history_bar.rs`, `history_bar_actions.rs`, `history_bar_ui.rs`, `history.rs`,
  `feature_tree.rs`, `feature_state.rs`, `tree_ui.rs`, `undo_labels.rs`, `keymap_model.rs`.

**Neue Testfälle (Stichworte)**
- Leiste: zwei Plug-in-Körper ohne Eltern → „Schritt 2 von 2“, beide sichtbar; Plug-in-Netzkörper
  erscheint; Skizzen/Ebenen neutral, Körperschritte in Körperfarbe.
- Marker: Ziehen bis ans Ende, Knöpfe, Pfeiltasten, „Marker hierhin“, Abspielen = ein
  Rückgängig-Schritt; zugeklappte Gruppe wird übersprungen.
- Einfügen am Marker: neuer Schritt vor den zurückgesetzten; Vorschieben rechnet; Fehler rot statt
  Sperre; Mitglied nur strikt in der Gruppe.
- Umhängen (§4.3): Verrunden auf X vor Vereinigen C eingefügt → C nutzt das Ergebnis von F und
  rechnet grün; ebenso vor Verschieben und vor Verrunden; Skizze auf Fläche hinter dem Marker folgt
  dem neuen Stand; Vereinigen eingefügt: Bezüge aufs Ziel umgehängt, aufs Werkzeug nur bei
  Vereinigung; umgehängte Features haben neue Versionen, Unbeteiligte werden wiederverwendet;
  Einfügen ohne Verbrauch und Einfügen am Ende hängen nichts um; ein Rückgängig-Schritt, Rückgängig
  stellt die alten Bezüge her, Wiederholen wieder die neuen.
- `check_move`: harte Eltern, schwache intakte Eltern (Projektion), verlorene schwache Quelle hindert
  nicht, Kinder, Körper-Verbrauch (Skizze auf Fläche hinter Vereinigen), Mehrfachauswahl,
  Ziel in Auswahl, Marker nicht am Ende, Verschachtelung; Ablehnung ändert nichts (Zähler, Version).
- `check_move` vorher/nachher: bestehender Verstoß (z. B. Datei mit Schritt vor seiner Quelle)
  blockiert ein unbeteiligtes Verschieben nicht; Verschieben, das einen Verstoß behebt, ist
  erlaubt; Verschieben, das einen bestehenden Verstoß verringert und einen neuen erzeugt, wird
  abgelehnt; die Meldung nennt nur den neuen Verstoß.
- Bearbeiten (§4.10): Doppelklick auf einen frühen Schritt setzt den Marker hinter ihn; OK →
  Änderung übernommen, Marker zurück auf `m0`, genau ein Rückgängig-Schritt, dessen Bilder beide
  `m0` tragen; Abbrechen → Inhalt gleich, Marker `m0`, kein Rückgängig-Eintrag; Skizze öffnen und
  fertig stellen ebenso; Schritt hinter dem Marker; Speichern während der Bearbeitung schreibt `m0`.
- `move_steps`: ein Rückgängig-Schritt, Rückgängig stellt Reihenfolge und Gruppen her,
  `model_edit_count` steigt, Unbeteiligte werden wiederverwendet (`RecomputeReport::reused`).
- Gruppen: anlegen (zusammenhängend/nicht), auf/zu (gesperrt mit Marker innen), umbenennen
  (Esc lässt nichts), auflösen nur Gruppe / mit Inhalt, Unterdrücken aller Mitglieder, leere
  Gruppe entfällt nach Löschen/Wegziehen.
- Format: ohne Gruppen bytegleich (alle Format-Proben 1–27); mit Gruppe Format 28 hin und zurück;
  Gruppenfeld vor Format 28 ist ein Fehler; kaputte Gruppen (Lücke, doppelt, unbekannt) beim Laden
  abgelehnt; Format-11-Datei: alle Körper berechnet, Marker gleich, Hinweis, Speichern ohne Feld.
- Undo-Beschriftungen für Umordnen und Gruppen; Keymap: neue Aktionen belegbar, Übersicht.
- Messtest `history_perf.rs`: Leiste mit 500 Features zeichnen, `check_move` bei 500 Features.

## 8. Offene Annahmen

- **A1 Schwache Bezüge blockieren.** Belegt ist nur „nicht vor das Feature, von dem es abhängt“
  [Forum]. Dass Fusion Projektionen dabei mitzählt, ist nicht belegt. Festlegung: blockieren
  (§4.4), weil sonst still Daten verloren gehen.
- **A2 Grund beim verbotenen Ziehen.** Fusion zeigt keinen [Forum]. Festlegung: Tooltip mit Grund –
  ein Zusatz, der keine Fusion-Bedienung ändert. Abweichung in `offene-punkte.md` vermerken.
- **A3 Zugeklappte Gruppe = ein Schritt** beim Vor/Zurück/Abspielen; Zuklappen gesperrt, wenn der
  Marker innen steht. Belegt ist nur, dass der Marker nie in einer zugeklappten Gruppe steht.
- **A4 Einfügen am Gruppenrand bleibt außerhalb.** Belegt ist nur „Marker in die aufgeklappte
  Gruppe rollen, dann hinzufügen“ [Forum]. Ohne zweite Markerlage am Rand ist „strikt innen“ die
  eindeutige Regel; ans Ende einer Gruppe kommt man per Ziehen auf den Innenrand.
- **A5 Name „Gruppe1“ (ohne Leerzeichen), direkt umbenennen.** Nicht belegt; Fusion nennt „Group1“.
- **A6 Unterdrücken einer Gruppe** wirkt auf alle Mitglieder, in einem Rückgängig-Schritt;
  Aktivieren hebt es für alle auf. Festlegung (Claude, nach Fusion-Regel); das Fusion-Verhalten
  ist nicht belegt [?].
- **A7 Bearbeiten mit Markersprung.** Festlegung (Claude, nach Fusion-Regel): Der Marker springt
  vorübergehend hinter den bearbeiteten Schritt und kehrt beim Bestätigen oder Abbrechen zurück
  (§4.10). Dass Fusion so rollt, ist allgemein bekannt, in der Recherche aber nicht belegt.
- **A11 Umhängen nur beim Einfügen.** Festlegung (Claude, nach Fusion-Regel), §4.3. Offen bleibt
  das Gegenstück beim Löschen: Wer den eingefügten Schritt löscht, löscht nach heutiger Regel die
  umgehängten Verbraucher als Abhängige mit (bzw. bekommt die Rückfrage). Fusion hängt dabei
  vermutlich zurück; das ist nicht Teil dieser Spec.
- **A8 Deutsche Bezeichnungen** („Marker hierhin“, „Gruppe erstellen“, „Im Browser suchen“, „In
  Zeitleiste suchen“) sind Arbeitstitel; der Umsetzer gleicht sie mit der deutschen Fusion ab, ohne
  Autodesk-Material zu übernehmen. **Stand Task 15:** Die Recherche belegt nur die englischen Namen
  („Roll History Marker Here“, „Find in Browser“, „Find in Timeline“); die deutschen bleiben
  unbelegt und stehen als offener Punkt in `offene-punkte.md`.
- **A9 Klappzustand** wird nicht gespeichert (Fusion: unbelegt).
- **A10 Mehrfach-Unterdrücken** wirkt wie heute je Feature (Abhängige werden übersprungen, nicht
  selbst unterdrückt); Fusion unterdrückt Abhängige mit [Tut] – Unterschied im Ergebnis keiner,
  in der Anzeige gering.

## 9. Dem Umsetzer überlassen

- Pixelmaße der Klammer, des Gruppensymbols, der Einfügelinie; Ziehbild; Rollgeschwindigkeit am
  Rand.
- Ob `steps()` die Gruppen schon flach oder als Baum liefert (`TimelineItem::Step | Group`).
- Name und Ort des neutralen Theme-Tokens; genaue Tooltip-Texte (de+en über `tr!`).
- Aufteilung von `view.rs` (heute ~930 Zeilen) in Leiste, Ziehen und Gruppen.
- Ob `request_delete` mehrere Ids direkt nimmt oder schleift (ein Rückgängig-Schritt ist Pflicht).
- Grenzen (Länge Gruppenname, Anzahl Gruppen) passend zu den Skizzengruppen.
- Pflege von `docs/superpowers/offene-punkte.md` (Abschnitt „Verlaufsleiste und Feature-Baum“ wird
  „Zeitleiste“) und der Handliste.

## 10. Etappen (Vorschlag)

Jede Etappe endet mit fmt, clippy `-D warnings`, allen Tests auf Windows und WSL.

1. **Ein Marker, eine Leiste.** Rückrollstellen raus (§5.1), Laden alter Dateien mit Hinweis
   (§5.2), Sperre raus (§7), Leiste über alle Features mit Farben (§4.1), Marker (§4.2).
   Behebt schon den Auslöser. Tests: Format 11, Plug-in-Körper, Netzkörper, Marker.
2. **Umhängen beim Einfügen.** Umschreiben der Körperbezüge hinter dem Marker in
   `insert_feature` (§4.3), neue Versionen der betroffenen Features, ein Rückgängig-Schritt.
   Tests: Einfügen vor Vereinigen, Verschieben, Verrunden; Leser folgen; Rückgängig/Wiederholen.
3. **Bearbeiten mit Markersprung.** §4.10 für Skizze, Dialog „Bearbeiten“, Leinwand und
   Plug-in-Körper; Rückgängig-Bilder mit `m0`. Tests wie in §7.
4. **Auswahl und Menü.** Mehrfachauswahl (§4.7), Kontextmenü vollständig (§4.6, ohne Gruppen),
   „In Zeitleiste suchen“ im Baum, Tastenaktionen (§4.9), Mehrfach-Löschen/-Unterdrücken.
5. **Umordnen.** `check_move` mit Vorher-/Nachher-Vergleich und `move_steps` (§5.4) mit Tests,
   Undo-Beschriftung, dann das Ziehen in der Leiste mit Rückmeldung (§4.4).
6. **Gruppen.** Modell, Snapshot, Format 28 (§5.3), Pflege in Einfügen/Löschen/Umordnen; Oberfläche
   (§4.5), Marker in Gruppen, Ziehen mit Gruppen, Unterdrücken der ganzen Gruppe.
7. **Abschluss.** Messtests im Release, Doku, Handliste; Handtest bei 1920 × 1080 nur nach
   ausdrücklichem Go von Dennis.
