# TP 10 Abschluss, Paket 1: Bestandsliste (Messen 10a, Material 10b)

Diese Tabelle führt jeden Eintrag aus `offene-punkte.md` (10a ab Z. 3614, 10b ab Z. 3706) und die Nicht-Ziele der Teilprojekt-Specs. Jede Zeile trägt in „Paket-Punkt“ eine Kennung (`P1-n`, `Z-10a-n`, `Z-10b-n`) oder einen Strich: Der Strich steht bei Entscheidungen, die kein offener Punkt sind, und bei Punkten, die in ein anderes Teilprojekt wandern. Grundlage ist die Spec `specs/2026-12-10-tp10-abschluss-design.md`.

**Spalten:** Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status.

**Kennungen:** `P1-1` bis `P1-40` sind die Nummern der Spec, Paket 1. `Z-10a-n` und `Z-10b-n` sind Zusatzpunkte aus der Prüfung der Spec („Bestandsliste je Paket“).

**Status-Werte:**
- `offen`
- `erledigt` (mit Zusatz in Klammern)
- `verschoben nach …`
- `bleibt eigene Festlegung`
- `Entscheidung, kein offener Punkt`

**Fertig heißt:** Das Paket ist fertig, wenn in der Tabelle kein Status `offen` mehr steht.

**Lücken-Regel:** Ein echter offener Punkt, der hier fehlt, gehört automatisch zu diesem Paket, wenn er in 10a oder 10b liegt. Er bekommt eine neue Zeile und wird nach demselben Maßstab erledigt.

## Bestand

| Quelle (Datei:Zeile) | Kurztext | Paket-Punkt | Status |
|---|---|---|---|
| offene-punkte.md:3617 | Mindestabstand gekreuzter Zylinder ist nur Näherung, soll exakt werden | Z-10a-5 | erledigt (Task 4: `CirclePair::crossed`, „Min.“ aus `closest`) |
| offene-punkte.md:3618 | Erste Messung großer Körper kalt zu langsam, Ziel 150/50 ms | P1-16 | erledigt (Task 6: Grobnetz je Fläche erst bei Bedarf; 2×490 Flächen kalt 5/4 ms, warm 3/5 ms; Freiform-Löcher kalt 25/21 ms, warm 19/22 ms; Release-Test kalt < 150 und warm < 50 ms) |
| offene-punkte.md:3619 | Flächeninhalt analytischer Flächen per Green/Romberg | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3620 | Flächeninhalt knotenreicher Freiformflächen braucht 20–145 ms | P1-17 | erledigt (Task 3: 4 bis 11 ms, Median unter 20 ms getestet) |
| offene-punkte.md:3621 | Abweichung je Teilstück gerichtet gemessen, Schranke bleibt | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3622 | Körper ganz in einem anderen: Abstand Oberfläche–Oberfläche oder 0 | P1-3 | bleibt eigene Festlegung (Task 4, F2 nicht belegt: Abstand Oberfläche–Oberfläche) |
| offene-punkte.md:3623 | Face- und Edge-Nummern nach Neuberechnung unsicher | P1-4 | erledigt (Task 8: `measure_topo`, Wiederfinden über Id, Flächenmarke, dann Art und Lage innerhalb 1 % der Diagonale; nicht eindeutig leert die Auswahl mit Hinweis) |
| offene-punkte.md:3624 | NURBS-Kreise und -Zylinder aus STEP werden nicht erkannt | P1-5 | erledigt (Task 5: Erkennung auf Kerntoleranz 1e-6, 64 Abtastpunkte; Radius, Durchmesser, Kreispaar) |
| offene-punkte.md:3625 | Strg-Fang nach Bildschirmabstand statt 3D-Trefferpunkt | P1-1 | bleibt eigene Festlegung (Task 9, F1 nicht belegt: Fangpunkt nach Bildschirmabstand; F1 in „In Fusion nachsehen“) |
| offene-punkte.md:3626 | Komponentenwahl bis TP 17 fest eingestellt | – | verschoben nach TP 17 |
| offene-punkte.md:3627 | „Auswahl neu“ nutzt Wiederholen-Symbol statt Neustart-Symbol | P1-2 | erledigt (Task 9: eigenes gezeichnetes Symbol `HandIcon::RestartSelection`; Motiv zur Sichtprüfung im Handtest) |
| offene-punkte.md:3628 | Auswahl 2 nur in Umrisslinien heller, Szene gleich | – | verschoben nach TP 29 |
| offene-punkte.md:3629 | Rundung bei genau .5 geht halb-gerade (12,5 wird 12) | P1-23 | erledigt nach Handtest (Commits a6c9b222, 9ac61da6: `fmt_num` rundet Hälften vom Nullpunkt weg, 12,5 wird 13, wie `sketch_view::format_number`; Gleitkommareste zählen nicht mehr, F5 bleibt in „In Fusion nachsehen“) |
| offene-punkte.md:3630 | Messen schließt bei anderem Befehl, Wahlmodus oder Werkzeugwechsel | Z-10a-1 | bleibt eigene Festlegung (Task 9, F7 nicht belegt; F7 in „In Fusion nachsehen“) |
| offene-punkte.md:3631 | Winkelbereiche und ΔXYZ-Regeln nach Spec, Handtest steht aus | Z-10a-2 | bleibt eigene Festlegung (Task 9, F8 nicht belegt; F8 in „In Fusion nachsehen“) |
| offene-punkte.md:3634 | Entartete Richtungen und nicht endliche Hüllen geben 0°/90°/NaN | Z-10a-3 | erledigt (Task 5: Hinweis „Richtung nicht bestimmbar“, nicht endliche Eingaben `Unsupported`) |
| offene-punkte.md:3635 | Koordinaten über 1e4 mm: Sehnengrenze und Cache-Schlüssel stimmen nicht | P1-26 | erledigt (Task 4: Sehne je Element, Vorwärmen und Messen mit gleichem Schlüssel) |
| offene-punkte.md:3636 | Berührung über globales Flag, streifende Berührung etwa 1e-15 | P1-27 | erledigt (Task 4: Grenze relativ zur Lage, Linien-Suche bei streifendem Lot) |
| offene-punkte.md:3637 | Randkurven gelten als eben, Hüllquader ungenauer Flächen nur geschätzt | P1-28 | erledigt (Task 5: Ebenheitsprüfung, Hinweis „Das Profil ist nicht eben.“; Task 6: sicherer Quader `face_box` für ungenaue und unvernetzbare Flächen) |
| offene-punkte.md:3638 | Stammfunktionen ohne Betrag, `rule(n)` fällt still auf 16 | P1-29 | erledigt (Task 3) |
| offene-punkte.md:3639 | Fußpunkt: fehlende innere Minima, Kegel-Spitze, feste 256 Abtastungen | P1-30 | erledigt (Task 4) |
| offene-punkte.md:3640 | Zuwächse an Freiform-Polen bei schrägem Rand übersprungen | P1-31 | erledigt (Task 3) |
| offene-punkte.md:3641 | Punkte, Ebenen und Körper haben keinen Umriss, nur Markierung | – | verschoben nach TP 29 |
| offene-punkte.md:3641 | Schilder überlappen nach dem Klemmen am Ansichtsrand wieder | Z-10a-4 | erledigt (Task 9: `place_label` weicht nach dem Klemmen nach oben aus, sonst bleibt das Schild am Rand und das nächste weicht aus) |
| offene-punkte.md:3642 | Netzkopie und Elemente werden im UI-Thread bei jeder Änderung neu gebaut | P1-19 | erledigt (Task 7: `Body::solid` als `Arc<Solid>` mit Stempel, unveränderte Körper behalten ihren `Arc`; volles Netz eines Netz-Körpers im Hintergrund je Quelle und Stempel; Skizzenstand zählt nur bei Auswahl in der offenen Skizze) |
| offene-punkte.md:3643 | Beschriftungen bleiben nach Sprachwechsel alt | P1-24 | erledigt (Task 9: `Value` ohne `label`, Beschriftung `id.label()` erst beim Zeichnen) |
| offene-punkte.md:3643 | Schreibfehler der Konfiguration werden ignoriert (Lücke, Messen) | P1-35 | erledigt (Task 9: Meldung `measure-settings-not-saved`, auch wenn das Fenster im selben Bild schließt) |
| offene-punkte.md:3644 | Werte beim Ziehen einer Auswahl kurz weg, exakter Punktvergleich | P1-18 | erledigt (Task 9: alte Werte bis zum neuen Ergebnis, Punktvergleich `same_point` relativ 1e-9) |
| offene-punkte.md:3645 | Alte Paar-Linie und alter Kopierwert nach Wechsel von Auswahl 2 | P1-25 | erledigt (Task 9: Paarwerte, Linie und Bogen beim Wechsel sofort weg; Kopieren während einer Rechnung gesperrt) |
| offene-punkte.md:3648 | Handtest: Rundung bei genau .5 gegen Fusion prüfen | P1-23 | erledigt nach Handtest (Hälften vom Nullpunkt weg; F5 in „In Fusion nachsehen“) |
| offene-punkte.md:3649 | Handtest: schließt Messen in Fusion bei anderem Befehl? | Z-10a-1 | bleibt eigene Festlegung (Task 9, F7 in „In Fusion nachsehen“) |
| offene-punkte.md:3650 | Handtest: Auswahl 2 nur in Umrisslinien heller, reicht das? | – | verschoben nach TP 29 |
| offene-punkte.md:3651 | Handtest: alte Paar-Linie und Wert beim Ziehen | P1-25 | erledigt (Task 9: Verhalten mit Tests belegt, siehe P1-18 und P1-25) |
| offene-punkte.md:3652 | Handtest: Face-/Edge-Nummern nach Neuberechnung | P1-4 | erledigt (Task 8: `measure_topo`, Wiederfinden über Id, Flächenmarke, dann Art und Lage innerhalb 1 % der Diagonale; nicht eindeutig leert die Auswahl mit Hinweis) |
| offene-punkte.md:3653 | Handtest: Strg-Fang nach Bildschirmabstand, Hover bei Punkten und Profilen | P1-1 | bleibt eigene Festlegung (Task 9: Strg-Fang wie P1-1, F1 in „In Fusion nachsehen“; Hover ohne Element erledigt mit P1-33) |
| offene-punkte.md:3654 | Handtest: Winkelbereiche und ΔXYZ-Regeln | Z-10a-2 | bleibt eigene Festlegung (Task 9, F8 in „In Fusion nachsehen“) |
| offene-punkte.md:3655 | Handtest: Körper ganz in einem anderen, Abstand größer 0 | P1-3 | bleibt eigene Festlegung (Task 4, F2 in „In Fusion nachsehen“) |
| offene-punkte.md:3658 | Halbkanten entdoppeln, erste Kurve umdrehen, Lücken unter `seam_tol` | P1-32 | erledigt (Task 5: Lückenschluss bei der Fläche neu, Test war rot; Gebiet seit `83b26c7e` geschlossen) |
| offene-punkte.md:3659 | `solid_mesh` vernetzt ganzen Körper, `refine` rechnet Lot neu | P1-20 | erledigt (Task 6: `tessellate_face` je Fläche, `solid_mesh` entfällt; `refine` merkt sich Lote je Seite und Punkt) |
| offene-punkte.md:3660 | Gauß-Legendre mehrfach im Repo, `loop_length` summiert unsortiert | P1-29 | erledigt (Task 3) |
| offene-punkte.md:3661 | `MeasureProfiles`: Altlasten, Profil ohne Tiefe, Hover ohne Element | P1-33 | erledigt (Task 9: `MeasureProfiles::prune` in `sync`; Kante, Ecke oder Skizzenkurve hinter einem Profil gewinnt nicht mehr (Abstand zur Skizzenebene); Profil ohne Tiefe zeigt Hinweis „Das Profil hat keine Tiefe.“ in der Winkel- bzw. Abstandszeile; Umriss unter dem Zeiger nur mit Element) |
| offene-punkte.md:3662 | Testlücken 10a (Zoll, Klammerwerte, Winkel, Bögen, Filter u. a.) | P1-38 | erledigt (Task 15: Zoll, Klammerwerte, Fläche in Klammern, entgegengesetzte Richtungen, Bogen ohne Vollkreis, Kreisring, Kegelrichtung, Körperfilter, Hinweis beim Überfahren, Abbruch in der Suchschleife, Skizze beenden bei offenem Messen, Skizze auf geneigter Ebene) |
| offene-punkte.md:3662 | Klemmtest-Mutationsprobe, Warm-Test-Speicher, Strg/Umschalt im Fenster | Z-10a-6 | erledigt (Task 6: Warm-Test prüft den Speicher, Tempotest mit genau 490 Flächen; Task 9: Mutationsprobe gemacht, `labels_stay_inside_the_viewport` ohne Klemmen rot; Task 15: Strg rastet ein, Umschalt blendet Fangsymbole aus und wählt das ganze Element, mit echten Tastenereignissen im Fenster) |
| offene-punkte.md:3663 | Doppelter Code: Sehnenformel, `to2`, Hüllquader-Faltung, Einheitenlisten | P1-34 | erledigt (Task 15: Sehnenformel nur in `closest`, `region::to2`, alle 3D-Hüllquader über `coarse::bounds`, Einheitenliste `config::MEASURE_UNIT_IDS` als Grundlage von `SecondaryUnit`) |
| offene-punkte.md:3664 | Wackeltest `install_button_starts_link_install` zeitabhängig | P1-37 | erledigt (Task 15: `katalog_warten` wartet auf `Plugins::settled()` statt auf Bilder und Ruhezeit; 20 Läufe in Folge grün) |
| offene-punkte.md:3712 | Material färbt den Körper nicht (Erscheinungsbild prüfen) | Z-10b-1 | erledigt (Erscheinungsbild; F10 bestätigt nur, dass ein Material die Farbe des Körpers bestimmt, mehr belegt es nicht) |
| offene-punkte.md:3713 | Material nur je Körper, Standardmaterial je Dokument | – | verschoben nach TP 17 |
| offene-punkte.md:3714 | Netzkörper bekommen Näherungswerte mit „≈“, Fusion zeigt nur Netzangaben | P1-6 | teilweise erledigt (Task 11, F3: Die Fusion-Hilfe nennt für Netzkörper auch Fläche, Dichte, Masse und Volumen, die Annahme „nur Netzangaben“ ist also nicht belegt; die Näherung „≈“ bleibt. Ergänzt sind die belegten Netzangaben Punkte und Ausrichtung; „positives Volumen“ fehlt, weil der Bericht kein vorzeichenbehaftetes Volumen führt; F3 in „In Fusion nachsehen“) |
| offene-punkte.md:3715 | Rechtsklick „Physisches Material …“ zusätzlich zu Fusion | Z-10b-2 | bleibt eigene Festlegung (F6 nicht belegt) |
| offene-punkte.md:3716 | Eigene Materialien in `config.json`, Kopie je Dokument | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3717 | Genauigkeit ab Werk „Hoch“ statt Fusion-„Niedrig“ | P1-7 | erledigt (Task 11: neue Einstellungen beginnen mit „Niedrig“; eine vorhandene Datei ohne gültige Angabe behält „Hoch“, `Config::pin_legacy_accuracy_at` schreibt es beim Start einmal fest) |
| offene-punkte.md:3718 | Startliste und Dichtewerte gegen Materialbibliothek prüfen | P1-8 | bleibt eigene Festlegung (Task 13, F4 nicht belegt: keine Abweichung feststellbar, kein Wert geändert, keine Klasse umbenannt; jede Dichte hat eine öffentliche Nicht-Autodesk-Quelle in `materials.txt`, Test `library_densities_match_the_checked_values`; F4 in „In Fusion nachsehen“) |
| offene-punkte.md:3719 | Browser-Ordner „Analyse“ schon in 10b | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3720 | Dateiformat 25, „Kein Material“ ersetzt Stahl-Regel | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3721 | Richtigkeit vor Laufzeitziel | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3725 | Mehrfachauswahl zeigt Körper nur als Umriss statt gefärbt | Z-10b-3 | erledigt (Task 13: ab zwei gewählten Körpern färbt die Szene jede Fläche jedes Körpers, `AppState::scene_marks`; Netzkörper ohne Flächen behalten den Umriss; F11 nicht belegt, eigene Begründung: gleiche Farbe wie eine gewählte Fläche) |
| offene-punkte.md:3725 | Strg-Mehrfachauswahl als neue App-Funktion, Regeln der Liste | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3726 | Einstellung „Standardmaterial“ unter „Darstellung“ | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3727 | Menüplatz „Physisches Material …“ unter „Bearbeiten“ | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3728 | Kontextmenü am Körper, „Eigenschaften“ nur dort | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3729 | Eigener Andockschlüssel `material_edit` | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3730 | Ziehen färbt nur Umriss und Fläche, nicht den ganzen Körper | Z-10b-3 | erledigt (Task 13: der Körper unter dem Zeiger leuchtet mit allen Flächen, die Szene wird nur beim Wechsel des Körpers neu gebaut; Umriss nur noch bei Netzkörpern) |
| offene-punkte.md:3731 | Schwerpunkt-Fenster füllt Körperfeld per Klick, schließt bei Moduswechsel | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3732 | Schwerpunkt-Ort rechnet je Bild aus Cache und Material | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3733 | Analysen: Kennungen, Namen, Auge am Ordner | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3734 | Fangen beim Messen: Symbol gewinnt vor dem, was dahinter liegt | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3735 | `MassError::NotMeasurable` für nicht integrierbare Flächen | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3736 | `BodyMass::combine` bezieht Tensor auf mittlere Dichte | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3737 | Einheiten cm und m gebaut, aber nicht erreichbar | Z-10b-4 | erledigt (Task 12: „Datei → Einstellungen …“ → „Darstellung“ → „Maßeinheit“ bietet Millimeter, Zentimeter, Meter und Zoll; Längen, Flächen, Volumen, Masse und Schwerpunkt folgen; Zeichnungen bleiben bei Millimeter/Zoll, siehe `offene-punkte.md`, Abschnitt „Vorgemerkt für andere Teilprojekte“) |
| offene-punkte.md:3737 | Eigenschaftenfeld zeigt für Volumen und Fläche zwei statt drei Stellen | P1-12 | erledigt (Task 11: Volumen und Fläche im Eigenschaftenfeld über `fmt3`, drei Nachkommastellen, Einheiten aus `current_mass_units`) |
| offene-punkte.md:3738 | Netzkörper: innen gekehrtes Netz zählt wie Körper, offenes Netz Näherung | – | Entscheidung, kein offener Punkt |
| offene-punkte.md:3742 | Laufzeit Grundkörper unter 5 ms gemessen, Ziel erreicht | – | erledigt (Ziel erreicht) |
| offene-punkte.md:3743 | Keine STEP-Probe mit rund 500 Flächen, 1-s-Ziel ungeprüft | P1-40 | erledigt (Task 14: selbst erzeugte Probe `planora-step/tests/data/freiform_platte_500.step`, 490 Flächen, davon 484 NURBS, GPL-3.0-only, Generator `write_freeform_plate_sample`; Release-Messtest `mass_perf_freeform_plate_500` mit Schranke 1 s, gemessen Median 0,46–0,47 s auf 32 Threads; ohne Parallelisierung waren es 5,1 s, darum rechnet `mass_properties` die Flächen jetzt mit rayon parallel) |
| offene-punkte.md:3744 | `MassCache` verwirft bei jedem Stand alle Ergebnisse | P1-21 | erledigt (Task 7: Einträge je Körperstempel, nur geänderte oder fehlende Körper werden verworfen) |
| offene-punkte.md:3745 | Plug-in-Tests schlagen unter Last manchmal fehl | P1-37 | erledigt (Task 15: fester Ruhezustand `Plugins::settled()`, Katalog-Stand `Catalog::generation`; `planora-plugin-host` und `addins_window` dreimal parallel grün) |
| offene-punkte.md:3749 | Ältere PDFs und Zeichnungen zeigen noch „Stahl“ | P1-36 | erledigt (Klärung, kein Code) |
| offene-punkte.md:3750 | Entf bei Mehrfachauswahl löscht nur den zuletzt gewählten Körper | P1-10 | erledigt (Task 13: Entf löscht die Ursprünge aller Strg-gewählten Körper, auch Netzkörper und ausgeblendete, mit einer Rückfrage und einem Rückgängig-Schritt) |
| offene-punkte.md:3751 | Gemischte Materialien ergeben Stücklistenzeile „Stahl, PLA“ | P1-9 | verschoben nach TP 17 |
| offene-punkte.md:3752 | STEP-Schale mit verkehrter Orientierung gilt als nicht geschlossen | P1-11 | erledigt (Task 14: der Leser drehte stimmige, nach innen gekehrte Schalen schon beim Aufbau, aber ohne Meldung; jetzt Warnung `step-r-shell-turned`, dazu nach dem Normalisieren die Probe aufs Netzvolumen mit `Solid::turned_inside_out` als Sicherheitsnetz; Tests `inside_out_shell_is_turned_and_measurable`, `inside_out_step_shell_is_measurable`) |
| offene-punkte.md:3753 | Kopie im Dokument lässt sich nicht aus der Bibliothek erneuern | P1-15 | erledigt (Task 13: Rechtsklick „In diesem Entwurf“ → „Aus Bibliothek aktualisieren“, nur wenn es das Material in der Bibliothek oder unter den eigenen gibt; ein Schritt „Material bearbeiten“) |
| offene-punkte.md:3755 | Strg-Liste und Anker bei Direktzuweisung | P1-35 | erledigt (Task 13, Ruling: Direktzuweisung beendet die Strg-Liste, `AppState::select_single_body` an allen vier Stellen; vorbeugend: über die Befehle heute nicht erreichbar, weil die Neuberechnung Liste und Anker dem Körper selbst zuordnet) |
| offene-punkte.md:3756 | Fehlertexte werden im Rechen-Thread übersetzt | P1-24 | erledigt (Task 7: `MassFailure` und `ComStatus` halten Schlüssel, Text erst beim Zeichnen; Task 9: Beschriftungen der Messwerte ebenso) |
| offene-punkte.md:3757 | Zwischenspeicher verwirft bei jeder Modelländerung alles | P1-21 | erledigt (Task 7: wie oben, je Körperstempel) |
| offene-punkte.md:3758 | Eigenschaftenfeld zeigt 2 statt 3 Nachkommastellen | P1-12 | erledigt (Task 11: wie P1-12) |
| offene-punkte.md:3759 | Ausgeblendete Analyse bleibt beim Messen wählbar | P1-13 | erledigt (Task 10: `to_element` gibt für einen ausgeblendeten Schwerpunkt `None`, eine gewählte Auswahl wird beim Ausblenden leer; Fangen war schon gesperrt) |
| offene-punkte.md:3760 | Menüsymbol von „Schwerpunkt“ ist das Messen-Symbol | P1-14 | erledigt (Task 10: eigenes gezeichnetes Symbol `HandIcon::CenterOfMass`, Kreis mit zwei gefüllten Vierteln und dünnem Achsenkreuz; Motiv zur Sichtprüfung im Handtest) |
| offene-punkte.md:3761 | Zeichnungsansicht aktualisiert Schwerpunkt-Werte im Eigenschaftenfeld nicht | – | verschoben nach Zeichnungen Stufe 2 |
| offene-punkte.md:3762 | `add_center_of_mass` an `MAX_ANALYSES` ohne Rückmeldung | P1-35 | erledigt (Task 10: OK meldet an der Grenze „Es gibt schon { $max } Analysen; mehr gehen nicht.“, `analysis-limit-reached`; andere Gründe ohne diesen Text) |
| offene-punkte.md:3763 | Doppelte Namen in handbearbeiteter `config.json` | P1-35 | erledigt (Task 13: beim Laden bekommt der zweite Name „ (2)“, der dritte „ (3)“ …, Groß/klein egal; Protokolleintrag und einmal `material-config-renamed` in der Statuszeile) |
| offene-punkte.md:3764 | Schreibfehler beim Schließen bleibt unsichtbar | P1-35 | erledigt (Task 13: schließt das Fenster im selben Bild, zeigt die Statuszeile `material-not-saved`) |
| offene-punkte.md:3765 | `title_material_auto` ist nicht zwischengespeichert | P1-22 | erledigt (Task 10: `AppState::title_material` mit Zwischenspeicher je Inhaltsstand und Sprache) |
| offene-punkte.md:3766 | Schwerpunkt hat keine eigene Fehlerschranke | P1-35 | erledigt (Task 10: Abbruch prüft auch die ersten Momente gegen `share · V · Diagonale`, Schwerpunktfehler ≤ tol/10 · Diagonale) |
| offene-punkte.md:3767 | Dünne Freiformkörper brauchen doppelte Rechenzeit | P1-22 | erledigt (Task 10: Der zweite Durchlauf traf jeden Freiformkörper, nicht nur dünne; das Verhältnis dünn/dick lag schon vorher bei 0,98, das Ziel 1,3 war also erreicht. Jetzt kommt der Maßstab der Dreiecksverfeinerung vorab aus einer groben Stufe-0-Schätzung von Volumen und Fläche, ein Durchlauf (Test `mass_passes`); Freiformkörper brauchen etwa die halbe Zeit: Platte 0,5/20 mm 3,9/4,6 ms statt 6,9/7,0 ms, gemessen mit `cargo test -p planora-measure --release --test mass_perf -- --ignored --nocapture --test-threads=1`) |
| offene-punkte.md:3768 | `parse_density` nimmt keinen Exponenten an | P1-35 | erledigt (Task 13: `7,85e3 kg/m^3`, `1e-3 g/mm^3` usw.; die Einheit beginnt am ersten Buchstaben, der kein Exponent ist) |
| offene-punkte.md:3769 | Testlücken 10b (Symbol wandert, Messen nach Löschen, Mehrfachauswahl u. a.) | P1-39 | erledigt (Task 15: Symbol wandert nach Geometrieänderung, Messen nach Löschen des Körpers, Kante neben dem Symbol wählbar, Stückliste nach Zuweisung und Sprachwechsel, Material für drei gewählte Körper in einem Schritt) |
| offene-punkte.md:3770 | Laufende Aufträge eines abgewählten Körpers werden nicht abgebrochen | P1-35 | erledigt (Task 7: `MassCache::end_frame` je Bild bricht nicht mehr angefragte Aufträge ab) |
| 2026-11-24-messen-design.md:25 | Komponenten-Filter erst mit Komponenten | – | verschoben nach TP 17 |
| 2026-11-24-messen-design.md:26 | Masse, Dichte, Trägheit, Schwerpunkt gehören zu 10b | – | erledigt (10b) |
| 2026-11-24-messen-design.md:27 | Messen im Arbeitsbereich Zeichnung | – | verschoben nach Zeichnungen Stufe 2 |
| 2026-11-24-messen-design.md:28 | Messungen werden nicht im Dokument gespeichert | – | Entscheidung, kein offener Punkt |
| 2026-11-24-messen-design.md:29 | Messen an Netzkörpern nutzt das Netz als echte Geometrie | – | Entscheidung, kein offener Punkt |
| 2026-11-25-material-design.md:39 | Erscheinungsbild (Farbe, Textur) kommt in eigenem Schritt | – | erledigt (Erscheinungsbild) |
| 2026-11-25-material-design.md:40 | Fortsetzung: Farbe des Materials erst nach 10b | – | erledigt (Erscheinungsbild) |
| 2026-11-25-material-design.md:41 | Material an Komponenten und Vererbung | – | verschoben nach TP 17 |
| 2026-11-25-material-design.md:42 | Mechanische Kennwerte und Simulation | – | Entscheidung, kein offener Punkt |
| 2026-11-25-material-design.md:43 | Füllgrad beim 3D-Druck wird nicht eingerechnet | – | Entscheidung, kein offener Punkt |
| 2026-11-25-material-design.md:44 | Materialien aus Dateien laden | – | Entscheidung, kein offener Punkt |
| 2026-11-25-material-design.md:45 | Schriftfeld-Feld „Gewicht“ bleibt Blatt-Text | – | Entscheidung, kein offener Punkt |

## In Fusion nachsehen

Hier sammelt das Paket die Punkte „eigene Festlegung, nicht von Fusion bestätigt“. Dennis vergleicht sie im Handtest in Fusion. Jeder Eintrag hat eine Kennung und einen Satz in eigenen Worten; die Belege stehen in `tp10-abschluss-paket1-fusion.md`. „Nicht belegt“ heißt: Die öffentlichen Hilfeseiten sagen dazu nichts Eindeutiges. „Nicht prüfbar“ heißt: Die Seiten nennen den Gegenstand gar nicht, ein Vergleich ist nur in Fusion selbst möglich. „Nicht aufgeführt“ heißt: Die Seite nennt den Wert nicht in ihrer Liste.

**Eingetragen nach dem Handtest (2026-12-11):**

- F12: Messen mit dem Filter „Körper“ zeigt beim Klick auf einen Körper keine eigenen Körperwerte (Volumen, Fläche), nur die Werte der Auswahl. Ob Fusion hier mehr zeigt, ist nicht belegt; nachsehen.

**Eingetragen von Task 2 (Belege aus der öffentlichen Hilfe):**

- Z-10b-2: Kontextmenü „Physisches Material …“ am Körper; die öffentliche Hilfe kennt nur das Ziehen eines Materials auf den Körper, ein Menüeintrag ist nicht belegt.
- F1 (P1-1): Welcher Fangpunkt rastet bei Strg beim Messen (3D-Nähe oder Bildschirm-Nähe)? Nicht belegt; Task 9 fängt nach Bildschirmabstand.
- F2 (P1-3): Körper ganz in einem anderen: Messen zeigt 0 oder den Abstand der Oberflächen? Nicht belegt; Task 4 behält den Abstand der Oberflächen.
- F5 (P1-23): Rundung bei genau .5 in angezeigten Werten. Nicht belegt. Nach dem Handtest (Schwerpunkt 0,1125 erschien je nach Gleitkommarest als 0,112 oder 0,113) rundet `fmt_num` Hälften vom Nullpunkt weg (12,5 wird 13), wie schon `sketch_view::format_number`. In Fusion nachsehen, ob es dort ebenso rundet.
- F7 (Z-10a-1): Schließt Messen, wenn ein anderer Befehl, Wahlmodus oder Werkzeugwechsel beginnt? Nicht belegt; Task 9 behält die eigene Festlegung.
- F8 (Z-10a-2): Wertebereiche der Winkel und Vorzeichen von ΔX/ΔY/ΔZ. Nicht belegt; Winkel und Deltas gelten wie in Spec 10a.
- F9 (Z-10b-4, Ruling P12): Sind cm, m und ft als Dokumenteinheit in Fusion wirklich wählbar? Nicht aufgeführt: Die öffentliche Liste nennt für Konstruktionen nur Millimeter, Zentimeter und Zoll. Task 12 bietet cm und m trotzdem an (Rückbau: zwei Listeneinträge).
- F4 (P1-8): Stimmen unsere Dichten mit der Fusion-Bibliothek überein (Abweichung über 1 %)? Nicht prüfbar, weil die Hilfe weder Klassen noch Dichten nennt. Korrigiert wird nur mit einer öffentlichen Nicht-Autodesk-Quelle (Ruling P14, bewusste Abweichung von Spec Z. 103); Task 13 hat keinen Wert geändert.
- F11 (Z-10b-3): Färbt Fusion gewählte oder beim Ziehen getroffene Körper ganz ein? Nicht belegt; Task 13 färbt jede Fläche in der Auswahlfarbe, Netzkörper behalten den Umriss.
- F10 (Z-10b-1): Nur bestätigt, dass ein physisches Material die Farbe des Körpers festlegt. Wie genau es aussieht (Glanz, Helligkeit, Vorrang vor dem Erscheinungsbild), belegt die Seite nicht; Z-10b-1 bleibt „erledigt (Erscheinungsbild)“.

Task 9 hat F1, F7 und F8 gegen den Stand der Hilfe bestätigt: nicht belegt, das Messen behält seine eigenen Festlegungen (Strg rastet auf den im Bild nächsten Fangpunkt; Messen endet bei anderem Befehl, Wahlmodus oder Werkzeug; Winkel und Deltas wie in Spec 10a).

**Eingetragen von Task 9:**

- P1-33: Kante, Ecke oder Skizzenkurve hinter einem Profil gewinnt nicht gegen das Profil (Abstand zur Skizzenebene, bei Gleichstand die Kante). Ein Profil ohne Tiefe zeigt den Hinweis „Das Profil hat keine Tiefe.“.
- P1-18: Beim Ziehen oder Neuberechnen derselben Auswahl bleiben die alten Werte stehen, bis das neue Ergebnis da ist; ein neuer Klick leert sofort.
- P1-4: Nach einer Neuberechnung findet Messen Flächen und Kanten über Kennung, Flächenmarke, dann Art und Lage (innerhalb 1 % der Diagonale) wieder; ist das nicht eindeutig, wird die Auswahl mit einem Hinweis geleert.

**Eingetragen von Task 10 (eigene Festlegungen, in den Belegen nicht beschrieben):**

- P1-13: Ist ein ausgeblendeter Schwerpunkt beim Messen wählbar, und bleibt eine Auswahl beim Ausblenden stehen? (Task 10: nicht wählbar, die Auswahl wird leer.)
- P1-14: Motiv des Menüsymbols „Schwerpunkt“ (Task 10: eigene Zeichnung, Kreis mit zwei gefüllten Vierteln). Gleiches gilt für das Symbol „Auswahl neu“ (P1-2, Task 9).
- P1-35: Meldung an der Grenze der Analysen (Task 10: eigener Text `analysis-limit-reached`).

**Eingetragen von Task 11 (F3 und F5 in den Belegen nicht so belegt, wie die Spec annimmt):**

- F3 (P1-6): Zeigt Fusion für Netzkörper wirklich keine Masse und Dichte? Die Hilfe listet sie dort auf; die Spec nahm das Gegenteil an. Task 11 behält Masse, Volumen und Fläche mit „≈“ und ergänzt Punkte und Ausrichtung.
- Netzkörper-Eigenschaft „positives Volumen“ (P1-6): Die Hilfe nennt diese Zeile bei den Netzprüfungen; unser Bericht führt kein vorzeichenbehaftetes Volumen, deshalb fehlt sie. Nachsehen, ob sie im Alltag vermisst wird.
- F5 (P1-23): siehe oben; seit dem Handtest rundet `fmt_num` Hälften vom Nullpunkt weg.
- P1-7: Beginnt Fusion mit der Genauigkeit „Niedrig“? Nicht belegt; Task 11 setzt „Niedrig“ für neue Einstellungen (eine vorhandene Datei behält „Hoch“).
- Z-10a-5: „Min. Abstand“ zweier Kreise ist der echte kürzeste Abstand und nie negativ; ob Fusion bei gekreuzten Zylindern ebenso rechnet, ist nicht verglichen.

**Eingetragen von Task 12 (Einheiten cm und m):**

- Fläche, Volumen und Trägheit zeigen in Metern mindestens drei gültige Ziffern (höchstens neun Nachkommastellen), in allen Einheiten, damit kleine Werte nicht als 0 erscheinen; Längen bleiben bei drei bzw. fünf Nachkommastellen. Wie Fusion in Metern rundet, ist nicht belegt.
- Masse, Dichte und Schwerpunkt behalten drei Nachkommastellen. In Metern zeigt die Masse kleiner Teile in kg deshalb wenige Ziffern (Rundung der Masse in kg). Ob Fusion kleine Massen genauer zeigt, ist nicht belegt; nachsehen.
- Zeichnungen bleiben bei Millimeter/Zoll, und Plug-ins sehen in cm und m Millimeter (siehe `offene-punkte.md`).

**Eingetragen von Task 13:**

- P1-15: Heißt der Eintrag in Fusion „Aus Bibliothek aktualisieren“ und gibt es ihn nur bei Materialien mit Bibliothekseintrag?
- P1-10: Löscht Fusion bei Entf alle gewählten Körper samt ausgeblendeter und Netzkörper in einem Schritt?
- P1-35 (Direktzuweisung): Ein Material direkt auf einen Körper zu ziehen beendet bei uns die Strg-Liste (Ruling, nach der Beschreibung der Quelle); Fusion hat dafür keinen Beleg.
- P1-35 (doppelte Namen): Eine handbearbeitete Datei mit doppelten Materialnamen bekommt „ (2)“, „ (3)“ …; eigene Regel.
- M-6 (Schlussprüfung): Bleibt in Fusion die Mehrfachauswahl erhalten, wenn man im Browser auf eine gewählte Zeile rechtsklickt? Bei uns bleibt die Strg-Liste nur auf der Ankerzeile (`select_body_plain`, `browser.rs`), auf einer anderen gewählten Zeile endet sie; nicht belegt, im Handtest gegen Fusion bestätigen.

## Kleinpunkte der Reviews (Task 15)

Task 15 ist die „minor (deferred)“-Punkte aus `progress.md` (Tasks 3–14) durchgegangen.

**Erledigt:**

- Task 3: Doku `QuadratureError` („Entwicklerfehler, nie als Nutzertext“) steht schon in `quadrature.rs`. Den Faktor `1.0 * h.w` gibt es nach dem Umbau von `first_derivs` auf `derivs_array` nicht mehr, ein Kommentar entfällt.
- Task 5: `SEAM_TOL` verweist auf die Kerntoleranz; ein Test hält beide gleich. Doc-Zeile in `angle.rs` umgebrochen. chain-Umdreh-Test mit drei Stücken (`profile_with_three_pieces_two_reversed_has_the_right_area`).
- Task 6: `parallel_planes_seed` versucht die Abkürzung nur noch, wenn |bound − gap| ≤ tie (Test `parallel_planes_seed_only_when_the_bound_is_the_plane_gap`). Doku von `face_box` ist vorhanden; `curve_box` (face_bounds.rs) und `sampled_curve_box` (exact.rs) tragen getrennte Namen.
- Task 8: Doku von `refind_edge` neu geschrieben (drei Stufen).
- Task 11: Eine vorhandene, aber unlesbare `config.json` liest sich wie eine alte Datei (Material-Genauigkeit Hoch), eine fehlende wie neu.
- Task 12: Doku von `fmt_num_min_sig` nennt keine Massen mehr. `SecondaryUnit` baut auf `config::MEASURE_UNIT_IDS` auf.
- Task 14: `step_speaks_english` lässt die große Tempo-Probe aus. Bitgleich-Test 1-Thread-Pool gegen Standardpool. Grundkörper mit weniger als 8 gekrümmten Flächen rechnen seriell (`map_items`).
- Task 4 (Auflage an Task 6): `closest_perf` prüft kalt < 150 ms und warm < 50 ms (erfüllt von Task 6).
- Schlussprüfung M-1: Beim Schließen von Messen gibt `planora_measure::release_cache()` den Zwischenspeicher der Grobstücke frei (bis zu 8 Körper), damit sie nicht im Speicher bleiben; spätere Messungen bauen die Stücke bei Bedarf neu.

**Verhaltensänderungen durch diese Kleinpunkte** (vom Controller-Zusatzauftrag gedeckt, für den Abschlussbericht):

- Eine vorhandene, aber unlesbare `config.json` ergibt jetzt Material-Genauigkeit Hoch (wie eine alte Datei) statt Niedrig.
- `parallel_planes_seed` bricht zusätzlich ab, wenn die Gruppenschranke über gap + tie liegt; das spart nur Lote, das Ergebnis bleibt gleich.
- Masse und Hüllquader rechnen bei weniger als 8 gekrümmten Flächen seriell statt parallel; die Werte sind bitgleich (Test).

**Beobachtete Wackeltests** (nicht geändert, im Volltest grün):

- `plugins::finished_net_result_requests_repaint`: Ursache nicht sicher erkennbar.
- `export_dialog::the_window_with_the_chooser_fits_without_scrolling`: die Dateiauswahl lädt nichts im Hintergrund, Ursache nicht sicher erkennbar.
- `job_log_keeps_only_the_last_entries`: die Grenze 64 gilt beim Einfügen, rot werden kann nur der 30-s-Wächter.

**Schlussprüfung (Befunde M-2 bis M-8, nur festgehalten, kein Code geändert):**

- M-2: `MassCache` füllt mit einem Thread je Körper den gemeinsamen rayon-Pool, bei vielen gewählten Körpern kann die Neuberechnung des Kerns hinter einem Bündel warten (keine Verklemmung); der Handtest entscheidet, ob ein eigener kleiner Pool für die Hintergrundmasse nötig ist.
- M-3: `end_frame` steht nur in `viewport.rs`, daher rechnen `MassCache`-Aufträge in Zeichnung und Plug-in-Bereich zu Ende statt abgebrochen zu werden; bleibt aufgeschoben (kein Livelock).
- M-4: `pin_legacy_accuracy_at` schreibt die Schlüssel der `config.json` alphabetisch (`serde_json` ohne `preserve_order`); Werte und unbekannte Felder bleiben gleich, die nächste normale Speicherung stellt die Reihenfolge wieder her; ein Test dafür wäre nett, bleibt aufgeschoben.
- M-5: Der Bytegleich-Test `config_unknown_fields` ist um `materials.accuracy` erweitert, weil jede neu geschriebene `config.json` jetzt „low“ enthält; das ist eine bewusste Ausnahme von „alte Dateien bleiben bytegleich“, nur für `config.json` (nicht für Projektdateien), begründet durch die Unterscheidung neue/alte Einstellungen (Material-Genauigkeit).
- M-6: Strg-Liste bei Rechtsklick auf eine andere gewählte Zeile; möglicherweise gewollt, siehe „In Fusion nachsehen“ (M-6).
- M-7: Die Laufzeittests `closest_perf` und `mass_perf` (`--ignored`) teilen sich den rayon-Pool und `coarse::CACHE`; für den Tempolauf `--test-threads=1` verwenden, sonst messen sie sich gegenseitig.
- M-8: Der Wackeltest `job_log_keeps_only_the_last_entries` startet 100 Job-Threads, die neben dem vollen App-Testlauf im gemeinsamen Pool rechnen; das 30-s-Fenster ist unter Last knapp, nicht durch diesen Zweig aufgeweicht, wird beobachtet.
- Trägheitsanzeige (I-1): Die Nachkommastellen gelten je Matrix bzw. je Hauptmomente-Gruppe nach dem größten Betrag (`fmt_num_group_sig`); Werte unter 1e-9 des Maximums zeigen 0.

**Bewusst nicht gemacht (je ein Satz Begründung):**

- Task 3 (Spindeltorus-Rundreise, `debug_assert` in `LoopUv::increment`, ders-Tabelle, 10×10 nullen, Kegelrand): reine Test- und Stilpunkte ohne Fehlerbild; ein Umbau im heißen Pfad der Flächenformeln ist kein sicheres Aufräumen.
- Task 4 (Ellipsen-Abtastung, a/b bis 1e-12, `TOUCH_REL` ohne erzwingenden Test, Abbruch 1e-15): die Werte liegen innerhalb der Anzeige; neue Grenzen ändern gemeldete Fußpunkte.
- Task 5 (`face_circle` 1e-9, 64 Punkte, Negativtests, `checked_hull`, Ebenheit absolut, doppelte Abtastung): Toleranzen anfassen heißt Erkennung ändern, das ist kein Aufräumen.
- Task 6 (Abkürzung bei schon vernetzten Flächen, Schwanken um tie, `tessellate_face` O(F·E), Klonen in `contains`, Sehne statt Bogenlänge, Lücke ohne Eckpunkt-Lot): kann innerhalb von tie die gemeldeten Fußpunkte ändern bzw. ist Tempoarbeit ohne Messung.
- Task 6 (doppelte Kantenteilung in `tessellate_face`): Tempoarbeit ohne Messung; die Teilung ist doppelt, aber gleich, das Netz ändert sich nicht.
- Task 6 (Rot-Phase übersprungen, Golden-Hash): der Testablauf lässt sich nachträglich nicht wiederholen; ein Golden-Hash des Grobnetzes würde jede gewollte Netzänderung rot machen, die Tests prüfen stattdessen Abstände und Zeiten.
- Task 7 (`end_frame` nur im Modellbereich, tiefe Solid-Kopien in anderen Fenstern, `refresh_with`-Test): betrifft andere Arbeitsbereiche; Arc für Isokurven ist für Paket 3 vorgesehen.
- Task 7 (`revalidate`/`resolve` jedes Bild bei wartender Auswahl): nur solange ein Netz entsteht, und die Prüfung ist billig; ein Umbau ändert, wann die Auswahl wiederkommt.
- Task 7 (verlorener Netz-Auftrag bleibt bis zur Körperänderung ohne Wert): bewusst, keine Änderung (so dokumentiert).
- Task 8 (Stufe 1 ohne Eindeutigkeitsprüfung, Schwerpunkte je Kandidat, dünne Teile ohne Marke, Zwillingsflächen, Move-Feature): bewusste Festlegungen aus dem Review; eine Änderung ändert, welche Auswahl erhalten bleibt.
- Task 8 (`count()` zählt doppelte face_edges doppelt): bewusst, keine Änderung; der Vergleich zählt auf beiden Seiten gleich und bleibt damit sicher.
- Task 9 (`hit_point` mit Bild-lerp, Profil-Kante nur frontal, `Poll::Lost` ohne Test): Treffer ändern sich in Perspektive; `Poll::Lost` lässt sich nicht auslösen.
- Task 10 (`Ctx.diag`-Begründung, `mass_counters_for_tests` in der Lib-API): nur Kommentar bzw. dasselbe Muster wie `meshed_faces_for_tests`.
- Task 11 (Werte der Netz-Prüfung nicht an Zeile gebunden, Zweig Open und Pin-Aufruf ohne Test): reine Testlücken außerhalb des Auftrags von Task 15.
- Task 12 (STEP-Meldungen in m mit 3 Stellen, Plug-in-Texte mit Einheiten in cm/m, `SecondaryUnit` neben `DisplayUnit`): Verhaltensänderung der Anzeige bzw. Plug-in-Schnittstelle; die beiden Einheitenlisten teilen jetzt nur die Kennungen.
- Task 12 (< 1e-7 m³ zeigt weniger als 3 Ziffern): bewusst, keine Änderung (9-Stellen-Grenze der Anzeige).
- Task 13 (Strg-Listen-Test, `unique_name` „X (2) (2)“, `library_source` klont je Bild, Pin-Sortierung, fehlende Objekt-Tests): Namensregel und Pin-Format sind Verhalten, kein Aufräumen.
- Task 14 (Meldung „gedreht“ bei fehlgeschlagenem Normalisieren, `normalize_outward` ohne Schwelle): Verhaltensänderung im STEP-Import. Handtest-Punkt „MassCache auf allen Kernen, auf Ruckeln achten“ bleibt für den Handtest.
- 2D-Rechteck-Faltungen (`DVec2`) und die schrittweise Bounds-Struktur in `face_bounds.rs` laufen nicht über `coarse::bounds`: es sind keine 3D-Quader bzw. ein Baustein mit unendlichen Boxen.
- Übrige Doc-Zeilen über 100 Zeichen in anderen Dateien: vorbestehend, nicht Teil der Messen-Crates.

## Verschoben

- TP 17 (Komponenten): offene-punkte.md:3626, 3713, 3751 (P1-9); Messen-Spec:25; Material-Spec:41.
- TP 29 (Darstellung der Auswahl): offene-punkte.md:3628, 3641 (Umrisse), 3650.
- Zeichnungen Stufe 2: offene-punkte.md:3761; Messen-Spec:27.
