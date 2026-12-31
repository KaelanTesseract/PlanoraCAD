# PlanoraCAD – Plug-ins

Plug-ins sind kleine Zusatzprogramme, die PlanoraCAD um Befehle erweitern, unter Windows und Ubuntu gleich. Sie laufen in einer abgeschirmten Umgebung (Sandbox) und dürfen nur das, was du ihnen erlaubst. Wie du selbst eines schreibst, steht in der [Entwickler-Anleitung](plugins/entwickler.md).

## Inhalt

- [Wo du Plug-ins findest](#wo-du-plug-ins-findest)
- [Der Katalog](#der-katalog)
- [Plug-in installieren](#plug-in-installieren)
- [Plug-in benutzen](#plug-in-benutzen)
- [Tastenkürzel](#tastenkürzel)
- [Arbeitsbereiche von Plug-ins](#arbeitsbereiche-von-plug-ins)
- [Einstellungen eines Plug-ins](#einstellungen-eines-plug-ins)
- [Rechtsklick und Tooltips auf der Fläche](#rechtsklick-und-tooltips-auf-der-fläche)
- [Statuszeile und Verlauf](#statuszeile-und-verlauf)
- [Kopieren und Einfügen auf der Fläche](#kopieren-und-einfügen-auf-der-fläche)
- [Plug-ins im Modellbrowser](#plug-ins-im-modellbrowser)
- [Körper von Plug-ins](#körper-von-plug-ins)
- [Daten im Dokument](#daten-im-dokument)
- [Fehlende Plug-ins und „Daten entfernen …“](#fehlende-plug-ins-und-daten-entfernen-)
- [Aufgaben im Hintergrund](#aufgaben-im-hintergrund)
- [Eigener Datenordner und „Zwischenspeicher leeren“](#eigener-datenordner-und-zwischenspeicher-leeren)
- [Rechte](#rechte)
- [Lizenzen eines Plug-ins](#lizenzen-eines-plug-ins)
- [Protokoll eines Plug-ins](#protokoll-eines-plug-ins)
- [Entwicklermodus (für Entwickler)](#entwicklermodus-für-entwickler)
- [Updates](#updates)
- [Ältere Plug-ins](#ältere-plug-ins)
- [Wenn ein Plug-in ausfällt](#wenn-ein-plug-in-ausfällt)
- [Plug-in entfernen](#plug-in-entfernen)

## Wo du Plug-ins findest

Plug-ins müssen unter einer Lizenz stehen, die zur GPL-3.0 passt. Der Installer liefert keine Plug-ins mit. Du findest sie im **Katalog** (Reiter im Fenster **Zusatzmodule**, siehe unten), als Datei (Endung `.pcplugin`) oder über den GitHub-Link des Entwicklers. Installiere nur Plug-ins, denen du vertraust. Signaturen prüft PlanoraCAD in dieser Version noch nicht.

## Der Katalog

Der Katalog ist eine kuratierte Liste von Plug-ins, die zu PlanoraCAD gehören. Beim ersten Start (auch nach einer Aktualisierung) fragt PlanoraCAD einmal: „Es gibt Zusatzmodule für PlanoraCAD, z. B. Elektronik. Jetzt ansehen?“ Mit **Katalog öffnen** springst du direkt in den Reiter, mit **Später** (oder Esc) schließt du die Frage; sie kommt danach nicht wieder. Den Katalog erreichst du jederzeit über **Datei → Zusatzmodule → Verwalten …**, Reiter **Katalog**.

- Links stehen Symbol, Name und Kategorie; oben kannst du suchen (Name und Beschreibung) und nach Kategorie filtern. Rechts stehen Beschreibung, Kategorie, Quelle (Repo-Link), Version und **Installieren**. Eine Version steht dort nur bei einem installierten Plug-in (seine Version oder die eines gefundenen Updates), sonst „–“; die verlangten Rechte siehst du erst im Installationsdialog. Ein zu langer Name wird in der Liste mit „…“ gekürzt.
- **Installieren** läuft wie über den Repo-Link: Du siehst im Dialog Name, Autor, Lizenz und Rechte und bestätigst. Das Paket wird von GitHub geholt; während es geholt wird, kannst du mit **Abbrechen** aufhören. Enthält das Release eine `.sha256`-Datei, wird die Prüfsumme geprüft; sie schützt nur gegen Übertragungsfehler und beweist nicht, woher das Paket stammt. Das Paket muss das Plug-in des Katalogeintrags sein (gleiche Kennung), sonst wird nichts installiert. Im Reiter **Installiert** steht als Herkunft „aus dem Katalog“; Updates kommen wie bei jedem Repo-Link-Plug-in.
- PlanoraCAD lädt den Katalog beim Öffnen des Reiters (höchstens alle 10 Minuten neu) und bei der täglichen Update-Suche aus dem öffentlichen GitHub-Repo `KaelanTesseract/PlanoraCAD-Plugins`. Die letzte Fassung bleibt auf der Festplatte; ohne Internet siehst du sie mit dem Hinweis „offline – Stand vom …“ und **Erneut versuchen**; dasselbe gilt, wenn der neue Katalog nicht lesbar war. Wurde der Katalog noch nie geladen, steht dort „Der Katalog konnte nicht geladen werden“ mit **Erneut versuchen**.
- Der Katalog zeigt nur Plug-ins von Dennis Guse. Einen Katalogeintrag für dein eigenes Plug-in gibt es nicht auf Zuruf; Plug-ins von anderen installierst du weiter über Datei oder Repo-Link.
- Es gibt keine Bewertungen, Download-Zahlen oder Bildschirmfotos. Eine Signaturprüfung gibt es nicht; geschützt wird nur über HTTPS zu GitHub und, falls das Release eine `.sha256` enthält, die Prüfsumme des Pakets (nur gegen Übertragungsfehler, kein Herkunftsnachweis).

## Das Fenster „Zusatzmodule“

Alle Plug-ins verwaltest du im Fenster **Zusatzmodule**: **Datei → Zusatzmodule → Verwalten …** (wie „Skripte und Zusatzmodule“ in Fusion). Es hat zwei Reiter: **Installiert** und **Katalog**. Im Reiter „Installiert“ steht links die Liste der Plug-ins mit Haken (ein- oder ausschalten, wirkt sofort und wird gleich gespeichert) und Zustand, rechts alles zum gewählten Plug-in: Version, Herkunft, Autor, Lizenz, Beschreibung, seine Rechte mit ihrem Stand und **Zurücknehmen**, bei einem Repo-Link die Quelle und die Updates, und **Entfernen**. Ein ausgeschaltetes Plug-in bleibt in der Liste, auch nach einem Neustart. Darüber steht, in welchem Ordner die installierten Plug-ins liegen. Wie andere Fenster lässt sich auch dieses abdocken.

## Plug-in installieren

1. Öffne **Datei → Zusatzmodule → Verwalten …**.
2. Entweder **Aus Datei …** wählen und die `.pcplugin` auswählen, oder in das Feld **Repo-Link** den GitHub-Link des Plug-ins eintragen (zum Beispiel `github.com/besitzer/mein-plugin`) und **Holen** wählen.
3. Prüfe im Dialog Name, Autor, Lizenz und gewünschte Rechte und bestätige.

Beim Repo-Link nimmt PlanoraCAD die neueste passende Veröffentlichung (Release) des Repos. Dort muss genau eine `.pcplugin` liegen; der Tag der Veröffentlichung ist die Version.

## Plug-in benutzen

Die Befehle eines Plug-ins stehen unter **Datei → Zusatzmodule**; hat ein Plug-in mehrere Befehle, stehen sie in einem Untermenü mit seinem Namen. Plug-ins öffnen eigene Dialoge und Meldungen. Ihre Dialoge sehen aus wie die eingebauten: Zahlenfelder mit Einheit nehmen auch Formeln und Parameter des Dokuments an (zum Beispiel `Breite/2`, mit fx), dazu gibt es Auswahllisten, Knopfgruppen, Tabellen, aufklappbare Gruppen und den Knopf **Auswählen** („Im Modell wählen“): Er startet die Auswahl einer Skizze oder eines Profils in der Ansicht; Esc, Rechtsklick oder ein zweiter Klick auf den Knopf brechen ab und lassen die bisherige Wahl stehen. Während eine Skizze offen ist, ist der Knopf gesperrt („Erst die Skizze fertig stellen.“), und ohne das Recht „Modell lesen“ geht er nicht.

Will ein Plug-in eine Datei lesen oder schreiben (Import, Export), öffnet es den Datei-Dialog von PlanoraCAD. Das Plug-in bekommt nur genau die Datei, die du dort wählst; beim Speichern fragt PlanoraCAD vor dem Überschreiben.

## Tastenkürzel

Jeder Plug-in-Befehl lässt sich wie ein eingebauter Befehl mit einer Taste belegen: „Datei → Einstellungen …“, Abschnitt „Tastenkürzel“; dort hat jedes Plug-in eine eigene Gruppe. Ein Plug-in kann ein Kürzel vorschlagen; PlanoraCAD übernimmt es nur, wenn die Taste frei ist. Nimmt ein Plug-in dem Programm eine Taste ab, steht dieser Hinweis in den Einstellungen vor den bloßen Vorschlägen. Deine Belegung bleibt gespeichert, auch wenn das Plug-in eine Zeit lang fehlt oder ausgeschaltet ist; solche Befehle stehen in der Gruppe „Plug-ins, die gerade nicht laufen“, und die Taste gilt wieder, sobald das Plug-in läuft. Plug-in-Befehle gelten überall, im Modell wie in der Skizze; gehört ein Befehl zu einem Arbeitsbereich des Plug-ins, gilt seine Taste nur dort (zwei Arbeitsbereiche dürfen dieselbe Taste für verschiedene Befehle nutzen).

## Arbeitsbereiche von Plug-ins

Manche Plug-ins bringen eigene Arbeitsbereiche mit, etwa eine Zeichenfläche für Schaltpläne. Das Beispiel-Plug-in „Beispiel-Fläche“ zeigt das mit „Fläche A“ und „Fläche B“.

- **Umschalter:** Sobald ein Plug-in einen Arbeitsbereich anbietet, steht im oberen Feld der Umschalter „Konstruktion“ / „Zeichnung“ / die Arbeitsbereiche der Plug-ins (mit ihrem Symbol). Jedes Tab merkt sich seinen Bereich.
- **Leiste und Browser:** Im Arbeitsbereich zeigt die Leiste die Befehle des Plug-ins in Gruppen, weitere hinter dem Pfeil „Weitere Befehle“. Der Browser links zeigt den Baum des Arbeitsbereichs, mit Augen zum Ein- und Ausblenden.
- **Zeichenfläche:** Zoomen und Verschieben wie im Modell (Mausrad, mittlere Maustaste), **F6** passt alles ein. Wählen wie in Fusion: Klick, Umschalt/Strg, Rahmen von links (ganz drin) oder von rechts (berührt), Esc leert die Auswahl. Gewählte Elemente lassen sich ziehen; was das Plug-in daraus macht, ist ein Rückgängig-Schritt. Unten steht die Lage des Zeigers.
- **Fangen:** Werkzeuge und Ziehen fangen am Gitter und an den Fangpunkten des Plug-ins (Ecken, Enden); eine Marke zeigt den Fangpunkt. Das Fangen am Gitter schaltet die Aktion „Auf Raster fangen“ ein und aus; sie hat keine feste Taste und lässt sich in den Einstellungen belegen.
- **Abdocken:** Im Rechtsklick eines Arbeitsbereichs im Umschalter oder mit dem Knopf **Abdocken** in der Leiste kommt die Fläche in ein eigenes Fenster. Das Hauptfenster zeigt dann einen anderen Bereich (einen anderen Arbeitsbereich desselben Plug-ins, sonst „Konstruktion“); beide Flächen sind gleichzeitig zu sehen und zu bedienen. Das Schließen-Symbol des Fensters dockt wieder an. Lage und Größe merkt sich PlanoraCAD, beim nächsten Start öffnet das Fenster wieder dort, wenn der Bildschirm noch da ist.
- **Fehlt das Plug-in** (nicht installiert, ausgeschaltet oder ausgefallen), verschwindet sein Arbeitsbereich aus dem Umschalter; ein offener Arbeitsbereich wechselt zurück auf „Konstruktion“ mit dem Hinweis „Der Arbeitsbereich „…“ steht nicht mehr zur Verfügung; die Ansicht ist wieder „Konstruktion“.“ Ein abgedocktes Fenster schließt sich. Die Daten des Plug-ins im Dokument bleiben erhalten (siehe [Fehlende Plug-ins](#fehlende-plug-ins-und-daten-entfernen-)).

## Einstellungen eines Plug-ins

Hat ein Plug-in Einstellungen, steht im Fenster **Zusatzmodule** (Plug-in gewählt) der Knopf **Einstellungen …**. Er öffnet den Dialog des Plug-ins; mit **OK** werden die Werte gespeichert (in deiner Konfiguration, getrennt von den Dokumenten) und das Plug-in erfährt, was sich geändert hat. **Abbrechen** ändert nichts. Die Werte bleiben nach einem Neustart und auch dann erhalten, wenn du das Plug-in ausschaltest. Längen stehen im Dialog in deiner Einheit (mm oder Zoll); ein Wechsel der Einheit ändert die gespeicherten Werte nicht. Das Beispiel-Plug-in „Beispiel-Fläche“ hat die Einstellung „Gitterweite“ (Raster der Flächen).

## Rechtsklick und Tooltips auf der Fläche

Auf der Fläche eines Plug-in-Arbeitsbereichs kann ein Rechtsklick auf ein Element ein Menü des Plug-ins öffnen (bei „Beispiel-Fläche“: „Löschen“ und das Untermenü „Ebene“). Mit einem laufenden Werkzeug beendet der Rechtsklick nur das Werkzeug. Ruht der Zeiger eine halbe Sekunde auf einem Element, zeigt ein Tooltip seine Angaben (etwa die Maße). Auch Plug-ins können ihre Befehle in die Menüs „Erstellen“, „Einfügen“ und „Prüfen“ legen; sie stehen dort am Ende, getrennt durch eine Linie.

## Statuszeile und Verlauf

Plug-ins melden Erfolg, Hinweise und Fehler in der Statuszeile, manche mit einem Knopf (etwa „Rückgängig“ nach „Löschen“) und einer Ablaufzeit; lange Arbeit zeigt ein Plug-in als Fortschrittsbalken (bei Aufgaben im Hintergrund mit **Abbrechen**, siehe unten). Hinweise von PlanoraCAD selbst (etwa „Erste Fläche wählen“) haben Vorrang. Die Statuszeile öffnet den **Verlauf** der letzten 50 Meldungen aller Plug-ins; Knöpfe alter Meldungen funktionieren dort weiter, solange das Plug-in läuft und das Dokument nicht gesperrt ist.

## Kopieren und Einfügen auf der Fläche

**Strg+C**, **Strg+X** und **Strg+V** gelten für die Fläche (oder den Dialog) eines Plug-ins, wenn sie gerade den Tastaturfokus hat (Klick hinein genügt); das Plug-in legt dann die Auswahl als Text in die Zwischenablage bzw. erzeugt aus dem Text Elemente (ein Rückgängig-Schritt). Ein Plug-in schreibt nur dann in die Zwischenablage, wenn du es gerade ausgelöst hast, und liest sie nie von sich aus. Die Tasten lassen sich in den Einstellungen umbelegen.

## Plug-ins im Modellbrowser

Ein Plug-in kann Knoten im Modellbrowser zeigen. Sie stehen unter einem eigenen Knoten mit dem Namen des Plug-ins; Der Knoten des Plug-ins ist zu Beginn aufgeklappt, tiefere Zweige sind zugeklappt und öffnen sich über das Dreieck. Ein Klick wählt den Knoten, das Auge (falls vorhanden) blendet ein und aus, der Rechtsklick zeigt die Befehle des Plug-ins für diesen Knoten. Ein ausgefallenes oder ausgeschaltetes Plug-in zeigt keine Knoten.

## Körper von Plug-ins

Mit dem Recht „Modell ändern“ kann ein Plug-in Körper ins Modell setzen, zum Beispiel ein Zahnrad. Solch ein Körper ist ein **gewöhnlicher Körper**: Du kannst ihn verschieben, mit anderen Körpern verrechnen (Vereinigen, Abziehen, Schneiden), bohren, verrunden, in die Stückliste nehmen und exportieren. Skizzen und Features, die du auf seine Flächen setzt, bleiben stehen, wenn das Plug-in den Körper später ändert, solange die Fläche noch da ist.

- **Verlauf und Rückgängig:** Jeder Körper steht mit einem eigenen Eintrag im Verlauf, mit dem Symbol des Plug-ins (`icons/plugin.png` im Paket; ohne eigenes Symbol zeichnet PlanoraCAD ein allgemeines). Ein Plug-in-Befehl ist **ein** Rückgängig-Schritt.
- **Bearbeiten:** Doppelklick auf den Körper oder im Rechtsklick **„<Name> bearbeiten“** öffnet den Dialog des Plug-ins mit den Werten, mit denen der Körper gebaut wurde. **OK** ersetzt den Körper in einem Schritt („<Name> bearbeiten“), **Abbrechen** lässt alles, wie es war. Das gilt auch für einen Körper, den du inzwischen verschoben oder verrechnet hast: Er gehört weiter dem Plug-in, das ihn gebaut hat.
- **Netzkörper verschieben:** Einen Netzkörper eines Plug-ins verschiebst und drehst du wie einen gewöhnlichen Netz-Körper (Ziehen, Position und Drehung in den Eigenschaften); jede Änderung ist ein Rückgängig-Schritt. Den Maßstab gibt es bei ihm nicht, er bleibt 1. Bearbeitest du ihn danach mit dem Plug-in, bleibt er, wo du ihn hingestellt hast.
- **Deine Änderungen gewinnen:** Hast du den Namen, die Farbe, den Ordner oder die Bemerkung eines Plug-in-Körpers selbst geändert, lässt das Plug-in sie beim Bearbeiten stehen. „Vorgabe“ bei der Farbe gibt dem Plug-in den Wert zurück. Farbe, Ordner und Bemerkung (sie erscheint in der Stückliste, gekürzt auf 80 Zeichen) gibt es nur bei Körpern von Plug-ins.
- **Ohne Plug-in:** Ist das Plug-in nicht installiert, abgeschaltet oder ausgefallen, bleibt der Körper, wie er ist: Du kannst ihn weiter benutzen, speichern und exportieren, und PlanoraCAD behält die Werte des Plug-ins. Am Körper steht ein Hinweis-Zeichen (das Warnzeichen; die endgültige Form ist noch offen) mit einem Tooltip, und „Bearbeiten“ meldet: „Der Körper stammt vom Plug-in „…“, das nicht läuft – Bearbeiten geht erst wieder mit dem Plug-in.“ Kommt das Plug-in zurück, lässt sich der Körper wieder bearbeiten.
- **Löschen:** Löschst du den Körper im Baum, verschwindet er sofort auch aus dem Baum des Plug-ins. Das Plug-in erfährt es nur mit dem Recht „Modell lesen“ (über `on-model`).
- **Dateien:** Ein Dokument mit Plug-in-Körpern wird mindestens im Dateiformat 26 gespeichert, mit neueren Funktionen in einem höheren; ältere PlanoraCAD-Versionen öffnen es nicht. Dokumente ohne Plug-in-Körper bleiben im bisherigen Format, Byte für Byte.

## Daten im Dokument

Manche Plug-ins speichern eigene Daten im Dokument (zum Beispiel eine Platine). Diese Daten gehören zum Dokument wie Skizzen und Körper:

- Jede Änderung durch einen Plug-in-Befehl ist **ein** Rückgängig-Schritt mit dem Text, den das Plug-in dafür angibt (auch mit Werten, etwa „Raster füllen: 400 Rechtecke“); **Rückgängig** und **Wiederherstellen** nehmen Modell und Plug-in-Daten immer gemeinsam zurück.
- Manche Befehle bleiben über mehrere Klicks offen und werden trotzdem **ein** Schritt (etwa „Rechtecke verschieben“ in „Beispiel-Fläche“: beliebig oft ziehen, **Eingabe** übernimmt, **Esc** verwirft). Drückst du währenddessen **Strg+Z** (oder **Strg+Y**), wechselst oder schließt du das Tab, öffnest du eine Skizze oder lädt das Dokument neu, bricht PlanoraCAD den offenen Befehl ab, wie Fusion: Es bleibt nichts davon, und Strg+Z nimmt dabei keinen älteren Schritt zurück. Speicherst du währenddessen, wird der Stand ohne den offenen Befehl gespeichert.
- Speichern, Versionen und Autosicherung enthalten die Daten. In der `.pcad`-Datei liegen sie im Ordner `plugin-daten`; gleiche Daten liegen dort nur einmal, auch über viele Versionen. Dateien ohne Plug-in-Daten bleiben genau wie bisher.
- Je Plug-in höchstens 64 MiB, alle zusammen höchstens 512 MiB je Dokument.
- Stammen die Daten von einer älteren Version des Plug-ins, stellt das Plug-in sie beim Öffnen um; das Dokument gilt dann als geändert. Läuft das Plug-in beim Öffnen noch nicht, passiert das, sobald es läuft (Rückgängig-Schritt „Daten von … umgestellt“). Stammen die Daten von einer neueren Version oder lässt sich das Umstellen nicht machen, kann das Plug-in sie nur lesen; sie bleiben unverändert erhalten, und ein Hinweis sagt es dir.
- Ist eine Datei mit Plug-in-Daten beschädigt oder fehlt sie, öffnet sich das Dokument trotzdem mit einem Hinweis; die Daten bleiben, wie sie sind, und werden beim Speichern unverändert mitgenommen.

## Fehlende Plug-ins und „Daten entfernen …“

Öffnest du ein Dokument mit Daten eines Plug-ins, das bei dir nicht installiert ist, sagt PlanoraCAD: „Diese Datei enthält Daten von „…“ (nicht installiert). Sie bleiben erhalten.“ Du kannst das Dokument ganz normal bearbeiten und speichern; die fremden Daten bleiben Byte für Byte unverändert. Im Modellbrowser steht dafür ein grauer Knoten „{Kennung} (nicht installiert)“.

Brauchst du die Daten nicht mehr, wähle im Rechtsklick dieses Knotens **Daten entfernen …**. PlanoraCAD fragt mit Name und Größe nach. Das Entfernen ist ein normaler Rückgängig-Schritt, und frühere Versionen des Dokuments behalten die Daten. Bei einem installierten Plug-in gibt es diesen Befehl nur, wenn seine Daten beschädigt sind: Dann steht im Modellbrowser ein grauer Knoten „{Name} (Daten beschädigt)“ mit demselben Rechtsklick, denn auch das Plug-in kann mit diesen Daten nichts anfangen.

## Aufgaben im Hintergrund

Lange Rechnungen (etwa „Raster füllen“ in „Beispiel-Fläche“) laufen im Hintergrund; du arbeitest währenddessen weiter, die Oberfläche ruckelt nicht. Die Statuszeile zeigt einen Balken mit dem Text der Aufgabe und, wenn mehrere laufen oder warten, ihre Zahl. **Abbrechen** rechts daneben bricht die gezeigte (jüngste) Aufgabe ab; danach zeigt die Statuszeile die nächste. Eine abgebrochene Aufgabe hinterlässt nichts im Dokument.

Ist die Aufgabe fertig, wird ihr Ergebnis **ein** eigener Rückgängig-Schritt. Hast du das Dokument inzwischen geändert oder ein anderes Tab gewählt, passt das Ergebnis oft nicht mehr: Dann schreibt PlanoraCAD nichts, und das Plug-in rechnet neu oder meldet es (bei „Beispiel-Fläche“ nach drei Versuchen „Raster füllen: Ergebnis veraltet“). Solange ein Befehl über mehrere Klicks offen ist (siehe oben), wartet das Ergebnis, bis er fertig ist. Stürzt eine Aufgabe ab, meldet das Plug-in es; das Plug-in selbst läuft weiter. Schaltest du das Plug-in aus, entfernst oder aktualisierst du es oder fällt es aus, enden seine Aufgaben ohne Ergebnis.

## Eigener Datenordner und „Zwischenspeicher leeren“

Jedes Plug-in darf ohne Nachfrage einen eigenen Ordner benutzen, für Einstellungen und Vorlagen (**Daten**) und für Zwischenergebnisse (**Zwischenspeicher**), etwa die zuletzt benutzte Gitterweite und eine Vorschau bei „Beispiel-Fläche“. Er liegt unter Windows in `%APPDATA%\PlanoraCAD\plugin-data\<Kennung>`, unter Ubuntu in `~/.local/share/planora-cad/plugin-data/<Kennung>`. Aus diesem Ordner kommt das Plug-in nicht heraus, und es darf nur so viel ablegen, wie es in seiner Beschreibung angibt (Standard 1 GB).

Im Fenster **Zusatzmodule** stehen beim gewählten Plug-in „Daten: … · Zwischenspeicher: …“ und der Knopf **Zwischenspeicher leeren**. Das Leeren geht auch, während das Plug-in läuft; es rechnet Fehlendes dann neu. Ein **Update** behält Daten und Zwischenspeicher, **Entfernen** löscht beides.

## Rechte

Ein neu installiertes Plug-in darf nichts. Braucht es ein Recht, fragt PlanoraCAD im Moment des ersten Gebrauchs: **Erlauben** (gilt auf Dauer), **Nur diesmal** oder **Ablehnen** (gilt auf Dauer). Für Daten im Dokument, Knoten im Baum, Befehle, Tasten und den Datei-Dialog braucht ein Plug-in kein Recht.

| Recht | Was das Plug-in damit darf | „Nur diesmal“ gilt |
| --- | --- | --- |
| Netz | bestimmte Webseiten abrufen (nur die Adressen, die es nennt, nur verschlüsselt) | für diese eine Anfrage; beim nächsten Mal fragt PlanoraCAD wieder |
| Ordner | Dateien in **einem** Ordner lesen, den du in der Nachfrage mit **Ordner wählen …** bestimmst; mit dem Haken **auch schreiben** darf es dort auch schreiben. Außerhalb des Ordners (auch über Verknüpfungen wie Symlinks oder Junctions) kommt es nicht | bis das Plug-in oder PlanoraCAD neu startet |
| Modell lesen | Skizzen, ihre Profile und die Körper (Hülle, Volumen) lesen, Abstand und Überschneidung zweier Körper messen, Körper hervorheben, bei Änderungen Bescheid bekommen, „Im Modell wählen“ in seinen Dialogen | bis das Plug-in oder PlanoraCAD neu startet |
| Modell ändern | Körper ins Modell setzen, ersetzen und entfernen (nur die eigenen); ein Befehl ist ein Rückgängig-Schritt, siehe [Körper von Plug-ins](#körper-von-plug-ins) | bis das Plug-in oder PlanoraCAD neu startet |

„Erlauben“ und „Nur diesmal“ beim Ordner gehen erst, wenn du einen Ordner gewählt hast. Im Fenster **Zusatzmodule** siehst du rechts beim gewählten Plug-in, welche Rechte es hat, wie du entschieden hast und beim Ordner-Recht den Ordner mit „nur lesen“ oder „lesen und schreiben“. Mit **Zurücknehmen** entziehst du ein Recht wieder; beim Ordner vergisst PlanoraCAD dabei auch den Ordner.

## Lizenzen eines Plug-ins

Im Fenster **Zusatzmodule** zeigt der Abschnitt **Lizenzen** beim gewählten Plug-in zuerst dessen eigene Lizenz und dann die Bibliotheken, die es enthält: je Bibliothek eine Zeile mit Name, Version und Lizenz (SPDX-Ausdruck), aufklappbar mit dem Lizenztext. Die ältere Schreibweise „MIT/Apache-2.0“ gilt wie „MIT OR Apache-2.0“. Passt eine Lizenz nicht zur GPL-3.0 von PlanoraCAD oder ist sie unbekannt, steht an der Zeile ein Hinweis; verboten wird nichts. Pakete, die ohne Lizenzliste gebaut wurden (ältere Pakete), und Pakete mit einer unlesbaren Liste zeigen „keine Angaben“; installieren und benutzen lassen sie sich trotzdem.

## Protokoll eines Plug-ins

Beim gewählten Plug-in öffnet **Protokoll …** ein Fenster mit allem, was das Plug-in über sich meldet: seine eigenen Einträge, Fehlermeldungen, deine Entscheidungen zu seinen Rechten, Zeitüberschreitungen und Abstürze, jeweils mit Uhrzeit und Stufe (Info, Warnung, Fehler). Du kannst nach einer Mindeststufe filtern, suchen, **Leeren** und **Kopieren** – praktisch, wenn du dem Autor einen Fehler melden willst. Das Protokoll hat je Plug-in höchstens 2000 Einträge (die ältesten fallen weg) und gilt nur bis zum Programmende. Wie andere Fenster lässt es sich abdocken.

## Entwicklermodus (für Entwickler)

Wer selbst Plug-ins schreibt, schaltet in den **Einstellungen** (Abschnitt Plug-ins) den **Entwicklermodus** ein; aus ist die Vorgabe. Dann bietet das Fenster **Zusatzmodule** **Aus Ordner laden …**: Ein frisch gebautes Plug-in läuft direkt aus seinem Bauordner, ohne es zu installieren, trägt das Kennzeichen „Entwicklung“, lässt sich mit **Neu laden** neu starten (oder lädt sich selbst neu, wenn der Entwickler neu baut) und hat ein Protokoll mit Aufrufstapel bei Abstürzen. Ein Entwicklungs-Plug-in hat eigene Daten, Einstellungen und Rechte, getrennt von einem installierten Plug-in gleicher Kennung. Als Nutzer brauchst du das nicht; die Einzelheiten stehen in der [Entwickler-Anleitung](plugins/entwickler.md#im-programm-ausprobieren-der-entwicklermodus).

## Updates

Für Plug-ins, die du über einen Repo-Link installiert hast, sucht PlanoraCAD beim Start (höchstens einmal am Tag) nach neuen Versionen; dabei holt es nur die Liste der Veröffentlichungen. Gibt es welche, erscheint ein Hinweis mit **Anzeigen**; er öffnet das Fenster **Zusatzmodule**. Dort findest du beim gewählten Plug-in **Nach Updates suchen** und **Aktualisieren auf …**. Erst wenn du **Aktualisieren auf …** wählst, lädt PlanoraCAD das neue Paket („Wird geholt …“) und zeigt dann die Änderungen und neu verlangte Rechte. Deine Rechte bleiben erhalten, solange Autor, Herkunft (derselbe Repo-Link) und die erlaubten Internet-Adressen gleich bleiben; sonst fragt PlanoraCAD neu. Eine ältere oder gleiche Version spielt PlanoraCAD nie als Update ein.

## Ältere Plug-ins

Diese Version von PlanoraCAD lädt Plug-ins für die Schnittstellen 1.0 und 1.1 (spätere Versionen von PlanoraCAD laden auch alle früheren 1.x, nie ein 0.x; ein Plug-in für eine neuere Nebenversion als die des Programms lädt nicht). Ein älteres Plug-in bleibt im Fenster **Zusatzmodule** sichtbar, ist aber aus und zeigt zum Beispiel: „Dieses Plug-in ist für die Schnittstelle 0.4 gebaut; PlanoraCAD braucht 1.1. Bitte eine neue Fassung des Plug-ins installieren.“ Der Katalog zeigt dieselbe Meldung statt **Installieren**. Seine Daten in deinen Dokumenten bleiben erhalten.

## Wenn ein Plug-in ausfällt

Hängt ein Plug-in, braucht es zu lange oder zu viel Speicher oder hält es die Oberfläche mehrere Bilder hintereinander mit zu viel Arbeit auf, hält PlanoraCAD es an und zeigt eine Meldung. PlanoraCAD selbst läuft weiter. Was geschehen ist, steht im [Protokoll](#protokoll-eines-plug-ins). Mit **Neu starten** startest du das Plug-in wieder; ist ein Dokument offen, baut es seinen Stand daraus neu auf. Ein Befehl, der gerade offen war, und laufende Aufgaben im Hintergrund sind dabei verworfen; das Dokument selbst bleibt unberührt. Fällt es mehrmals aus, bleibt es bis zum nächsten Programmstart aus.

## Plug-in entfernen

Im Fenster **Zusatzmodule** das Plug-in wählen und **Entfernen** drücken; sein eigener Datenordner wird dabei mit gelöscht. Plug-ins im Programmordner (mitgeliefert) kannst du ausschalten, aber nicht entfernen.
