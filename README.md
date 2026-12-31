<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/planoracad-logo-fuer-dunkel.png">
    <img src="assets/logo/planoracad-logo-fuer-hell.png" alt="PlanoraCAD" width="320">
  </picture>
</p>

<p align="center">
  <b>Kostenloses 3D-CAD für Windows und Ubuntu: Skizzen zeichnen, Körper bauen, technische Zeichnungen erstellen.</b>
</p>

<p align="center">
  <a href="https://github.com/KaelanTesseract/PlanoraCAD/releases"><img alt="Neueste Version" src="https://img.shields.io/github/v/release/KaelanTesseract/PlanoraCAD?include_prereleases&label=Version"></a>
  <a href="LICENSE"><img alt="Lizenz GPL-3.0" src="https://img.shields.io/badge/Lizenz-GPL--3.0-blue"></a>
  <img alt="Windows 10/11, 64 Bit" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(64%20Bit)-0078D6">
  <img alt="Ubuntu" src="https://img.shields.io/badge/Ubuntu-selbst%20bauen-E95420">
  <img alt="Geschrieben in Rust" src="https://img.shields.io/badge/Rust-1.88%2B-B7410E">
</p>

<p align="center">
  <b>Deutsch</b> · <a href="README.en.md">English</a>
  <br>
  <a href="https://github.com/KaelanTesseract/PlanoraCAD/releases">Herunterladen</a> ·
  <a href="https://dennis-guse.de/planoracad/wiki/">Handbuch</a> ·
  <a href="https://dennis-guse.de/projekte/planoracad.html">Projektseite</a> ·
  <a href="CHANGELOG.md">Änderungen</a> ·
  <a href="https://github.com/users/KaelanTesseract/projects/1">Was geplant ist</a>
</p>

<p align="center">
  <img src="docs/bilder/skizze-projizieren.webp" alt="PlanoraCAD mit einer Winkelhalterung: In einer Skizze auf der Grundplatte sind zwei Bohrungen bemaßt, links die Werkzeuge der Skizze, rechts die Abhängigkeiten" width="100%">
</p>

PlanoraCAD ist ein freies Programm, mit dem du Bauteile am Computer in 3D konstruierst: Halterungen, Gehäuse, Ersatzteile oder Teile für den 3D-Druck. Du zeichnest eine Skizze mit Maßen, machst daraus einen Körper und leitest davon eine technische Zeichnung ab. Jeder Schritt wird festgehalten. Änderst du später ein Maß, rechnet das Programm alles neu, was darauf aufbaut.

> [!NOTE]
> **Frühe Testversion.** Die aktuelle Version ist `0.0.2-dev.10` (Entwicklerkanal). Für Windows (64 Bit) gibt es einen fertigen Installer, unter Ubuntu baust du das Programm selbst. Sie ist zum Ausprobieren gedacht, noch nicht für den Alltag. Rechne mit Fehlern und sichere wichtige Projekte zusätzlich. Über jede [Rückmeldung](#fehler-melden-und-wünsche-äußern) freue ich mich.

## Inhalt

- [Was PlanoraCAD kann](#was-planoracad-kann)
- [Bilder](#bilder)
- [Herunterladen und installieren](#herunterladen-und-installieren)
- [Unter Ubuntu](#unter-ubuntu)
- [Updates und Sprache](#updates-und-sprache)
- [Plug-ins](#plug-ins)
- [Fehler melden und Wünsche äußern](#fehler-melden-und-wünsche-äußern)
- [Was noch nicht geht](#was-noch-nicht-geht)
- [Datenschutz](#datenschutz)
- [Für Entwickler](#für-entwickler)

## Was PlanoraCAD kann

**Skizzen**
- Eine Skizze mit einem Klick anlegen: „Skizze erstellen“ zeigt die Grundebenen zur Wahl, du klickst eine Ebene oder eine ebene Fläche an.
- Linien, Rechtecke, Kreise, Bögen, Polygone, Langlöcher, Ellipsen, Splines und Kegelschnitte zeichnen, viele davon in mehreren Arten.
- Maße direkt beim Zeichnen eintippen. Regeln wie „waagerecht“, „parallel“ oder „tangential“ entstehen von selbst.
- Ecken abrunden, Kurven stutzen, dehnen und versetzen, zwei Enden glatt verbinden, Teile verschieben, drehen und spiegeln.
- Kopieren, Ausschneiden und Einfügen, auch in eine andere Skizze.
- Das Programm zeigt, ob eine Skizze ganz bestimmt ist, und findet, was sich noch bewegen lässt.
- Anordnungen in Reihen, im Kreis oder entlang eines Pfads, die sich später noch ändern lassen.
- Text im Rahmen oder entlang einer Kurve, mit den Schriften deines Rechners. Höhe und Inhalt können Parameter nutzen.
- Kanten eines Körpers in die Skizze projizieren, DXF- und SVG-Dateien einfügen und ein Foto als Vorlage hinterlegen. Skizzen lassen sich auch als DXF speichern.
- 3D-Skizzen: Kurven frei im Raum zeichnen, zum Beispiel einen Kabelweg.
- Skizzen in Gruppen ordnen und je Skizze wählen, was angezeigt wird. Körper verdecken die Skizze, und „Slice“ schneidet weg, was vor der Skizzenebene liegt, und füllt die Schnittflächen.

**Körper**
- Extrudieren (Taste E) wie in Fusion: Start (Profilebene, Versatz oder Objekt), Richtung (eine Seite, zwei Seiten, symmetrisch) und Grenztyp (Abstand, Auf Objekt, Alle), je Seite mit eigenem Konuswinkel. Außer Skizzenprofilen gehen ebene Flächen und bei der dünnen Extrusion auch offene Kurven. Als Operation wählst du Verbinden, Ausschneiden, Schnittmenge oder Neuer Körper; die Länge ziehst du an einem Pfeil in der Ansicht, die Vorschau zeigt das Ergebnis.
- Drehen wie in Fusion: Die Achse ist eine Skizzenlinie, eine Körperkante, eine Ursprungsachse, eine Konstruktionsachse oder eine runde Fläche. Der Typ ist Vollständig, Teilweise (mit Winkel) oder Auf Objekt, dazu Richtung und Operation wie beim Extrudieren. Profile mit Löchern geben Körper mit Hohlraum; den Winkel ziehst du an einem Griff. Dazu gibt es Quader, Zylinder, Kugel und Kegel.
- Körper kombinieren: vereinigen, voneinander abziehen oder nur die Überschneidung behalten, auch mit mehreren Werkzeugkörpern auf einmal. „Körper teilen“, „Fläche teilen“ und „Silhouette geteilt“ zerlegen Körper und Flächen.
- Körper verschieben, drehen und kopieren (Taste M, oder Strg+C und Strg+V), an anderen Körpern ausrichten, mit „Maßstab“ vergrößern oder verkleinern und entfernen. Der Schritt lässt sich später mit Doppelklick ändern.
- Körper, Flächen und Arbeitsschritte in Reihen, im Kreis oder entlang eines Pfads anordnen und spiegeln.
- „Schale“: einen Körper zu einem Gehäuse mit gleichmäßiger Wand aushöhlen.
- Flächen eines fertigen Körpers ändern: „Drücken/Ziehen“ (Taste Q), „Fläche versetzen“, „Fläche ersetzen“, Flächen verschieben und mit „Verjüngung“ schräg stellen.
- Kanten runden oder abschrägen.
- Parameter mit Formeln: Maße bekommen einen Namen, etwa „Breite = 40“, und andere Maße rechnen damit.
- Hilfsebenen für Skizzen an jeder Stelle des Bauteils.
- Konstruktionsebenen auch lotrecht, durch zwei Kanten oder entlang eines Pfads, dazu Konstruktionspunkte in sechs Arten und eigene Koordinatensysteme (BKS).
- Bohrung (Taste H) wie in Fusion: an einem Punkt oder an vielen Skizzenpunkten, einfach oder mit zylindrischer oder konischer Senkung, als Durchgangsloch für eine Schraube oder mit Gewinde (metrisch, Zoll und Rohrgewinde). Gewinde werden gezeichnet oder auf Wunsch als echte Gänge modelliert, zum Beispiel für den 3D-Druck.
- Gewinde wie in Fusion an Bolzen und vorhandenen Löchern, dazu eigene Gewinde aus einer Textdatei.
- Konstruktionsachsen (Konstruieren): sechs Arten, nämlich durch Zylinder, Kegel oder Torus, lotrecht an einem Punkt, durch zwei Ebenen, durch zwei Punkte, durch eine Kante und lotrecht zur Fläche. Du kannst sie überall wählen, wo das Programm eine Achse braucht, zum Beispiel beim Drehen.
- Ansicht wie in Fusion: Navigationsleiste mit Orbit (frei oder abhängig, auch um einen gewählten Punkt), Ausrichten nach, Pan, Zoom und Zoom-Fenster; Mausrad-Zoom auf den Zeiger; Kameraart (orthogonal, Perspektive, Perspektive mit orthogonalen Flächen), sechs visuelle Stile bis zum Drahtkörper, Anpassen mit F6 oder Doppelklick auf die mittlere Taste, Würfelmenü, benannte Ansichten und bis zu vier Ansichtsfenster.
- Auswählen wie in Fusion: mit Fenster, Freihand oder Malen, mit Filter und Priorität, nach Name, Größe oder Begrenzung. Eine Auswahl lässt sich als Auswahlsatz speichern.
- Schnelle Bedienung: Markierungsmenü mit der rechten Maustaste, Befehlsbox mit der Taste S, Körper isolieren oder gegen Anklicken sperren.
- Messen (Prüfen → Messen, Taste I): Abstände, Winkel, Längen, Flächen und Radien von Flächen, Kanten, Punkten, Ebenen und Körpern, mit Messlinie in der Ansicht.
- Physisches Material (Bearbeiten → Physisches Material …): Aus einer Bibliothek mit 52 Werkstoffen (Metalle, Kunststoffe und 3D-Druck, Holz, Sonstiges) ziehst du ein Material auf einen Körper. Eigene Materialien legst du als Kopie mit eigener Dichte an. Ohne Zuweisung gilt das Standardmaterial des Dokuments; ab Werk gibt es keines, dann hat der Körper kein Material und keine Masse. Ein Standardmaterial setzt du für neue Dokumente in den Einstellungen, für das offene Dokument durch Ziehen auf den obersten Eintrag im Browser. Per Rechtsklick nimmst du ein Material wieder weg („Material entfernen“ am Körper, „Standardmaterial entfernen“ am obersten Eintrag).
- Erscheinungsbild (Bearbeiten → Erscheinungsbild …, Taste A): Körper und einzelne Flächen bekommen eine Farbe mit einfachem Glanz (Matt, Seidig oder Glänzend). Du wählst die Farbe aus einer Bibliothek oder legst eine eigene an. Eine Fläche zeigt ihre eigene Farbe vor der Farbe des Körpers. Ein Körper ohne Erscheinungsbild zeigt die Farbe seines Materials, und ohne Material bleibt er graublau. Ein Körper aus einem Plug-in zeigt zuerst seine Plug-in-Farbe, dann erst die Materialfarbe (Vorrang: Fläche, Körper, Plug-in, Material, Graublau). Die Farbe ändert nichts an Masse oder Gewicht. Per Rechtsklick nimmst du sie wieder weg.
- Eigenschaften (Rechtsklick auf einen Körper): Masse, Volumen, Dichte, Fläche, Begrenzungsrahmen, Schwerpunkt, Trägheitsmomente und Hauptachsen, auch für mehrere Körper zusammen (Strg + Klick). Bei Körpern aus echten Flächen rechnet das Programm genau, bei Netzen nur ungefähr (mit „≈“).
- Querschnittanalyse (Prüfen → Querschnittanalyse …): Eine Ebene schneidet das Modell auf, die Innenseite des Schnitts wird farbig gezeigt. Abstand und Winkel stellst du im Fenster oder mit der Maus am Griff ein. Im Messen-Fenster lassen sich Schnittkanten und -flächen messen, etwa die Wandstärke eines Rohrs.
- Interferenz (Prüfen → Interferenz …): Zeigt, welche Körper sich überschneiden und wie groß die gemeinsame Menge ist. Die Körper wählst du im Fenster oder in der Ansicht; die Überschneidungen erscheinen dort farbig und halbdurchsichtig. Die Ergebnisliste lässt sich nach Spalten sortieren. Der Befehl speichert nichts und ändert das Modell nicht.
- Zebra-Analyse (Prüfen → Zebra-Analyse …): Schwarz-weiße Streifen laufen über die Körper und zeigen, wie glatt Flächen ineinander übergehen: ein Knick als Sprung, ein tangentialer Übergang als Streifen ohne Sprung, ein krümmungsstetiger als sanft durchlaufende Streifen. Richtung, Zahl und Deckkraft der Streifen stellst du im Fenster ein. Jede Analyse steht im Ordner „Analyse“. In Zeichnungen und Exporten erscheinen keine Streifen.
- Krümmungskarte (Prüfen → Krümmungskarte …): Färbt die Körper nach der Wölbung ihrer Flächen: Bei „Gauß“ ist Grün flach oder nur in eine Richtung gebogen, Gelb bis Rot in beide Richtungen gleich herum gewölbt (Kuppel oder Mulde), Blau bis Violett sattelförmig; die Hauptkrümmungen zeigen nur Grün bis Rot. Art, Darstellung, Skala und Deckkraft stellst du im Fenster ein. Jede Analyse steht im Ordner „Analyse“. In Zeichnungen und Exporten erscheint keine Färbung.
- Minimalradius (Prüfen → Minimalradius …): Zeigt rot, wo Flächen enger gekrümmt sind als dein Minimalradius, und gelb, wo sie enger sind als dein größter Werkzeugradius. Das Fenster nennt den „Kleinsten Radius“; „Scharfe Kanten“ zeichnet Kanten mit Knick rot nach.
- Entformschräge (Prüfen → Entformschräge …): Zeigt, ob die Wände eines Teils schräg genug stehen, damit es sich aus einer Form lösen lässt. Grün heißt genug Schräge in Zugrichtung, Blau genug Schräge dagegen, Rot zu wenig; eine Toleranzzone ergänzt Gelb und Türkis. Zugrichtung, Winkel, Toleranz und Deckkraft stellst du im Fenster ein. Jede Analyse steht im Ordner „Analyse“. In Zeichnungen und Exporten erscheint keine Färbung.
- Zugänglichkeit (Prüfen → Zugänglichkeit …): Zeigt grün, welche Stellen man aus einer Richtung geradlinig erreicht, und rot, was verdeckt ist, zum Beispiel für den Fräser. Richtung 1, Richtung 2 oder beide wählst du im Fenster. Es sind höchstens 4 Analysen zugleich gefärbt. Jede Analyse steht im Ordner „Analyse“. In Zeichnungen und Exporten erscheint keine Färbung.
- Isokurvenanalyse (Prüfen → Isokurvenanalyse …): Zeichnet die gleichmäßig verteilten Parameterlinien einer Fläche oder eines ganzen Körpers, in Richtung U, V oder beiden. Auf Wunsch trägt jede Linie einen Krümmungskamm. Die Linien liegen auf der echten Fläche und enden am Rand. Jede Analyse steht im Ordner „Analyse“.
- Krümmungskammanalyse (Prüfen → Krümmungskammanalyse …): Zeichnet den Krümmungskamm an gewählten Körperkanten, bis zu 1000. Dichte und Maßstab stellst du im Fenster ein; der Maßstab gilt für alle gewählten Kanten gemeinsam. Jede Analyse steht im Ordner „Analyse“.
- Schwerpunkt (Prüfen → Schwerpunkt): Markiert den Schwerpunkt im Modell, legt ihn im Ordner „Analyse“ ab und folgt dem Körper bei Änderungen. Beim Messen lässt er sich als Punkt wählen.
- Die Stückliste füllt den Werkstoff jeder Zeile aus dem Material der Körper.

**Zeichnungen**
- Ansichten von vorne, oben, von der Seite und schräg, dazu Schnitte.
- Weitere Ansichten mit „Projizierte Ansicht“ aus einer vorhandenen ableiten.
- Maße, Mittellinien, Mittelpunktmarken, freie Texte, Schriftfeld, Stückliste und Positionsnummern.
- Ausgabe als PDF, SVG oder DXF.

**Austausch mit anderen Programmen**
- STEP lesen und schreiben, das übliche Format zwischen CAD-Programmen.
- Für den 3D-Druck STL und 3MF schreiben, dazu OBJ und glTF. STL und OBJ lesen.

**Arbeiten und Ordnung halten**
- Projekte mit Versionen: Jedes Speichern legt eine neue Version an. Du kannst zu einer alten zurückgehen oder davon abzweigen.
- Eine Zeitleiste zeigt alle Schritte des Dokuments. Du kannst zu jedem Schritt zurückspringen, Schritte umordnen und in Gruppen zusammenfassen.
- Rückgängig und Wiederherstellen für jede Änderung.
- Lange Rechnungen laufen im Hintergrund und lassen sich abbrechen.
- Tastenkürzel wie in gängigen CAD-Programmen, alle in den Einstellungen änderbar.
- Hell oder dunkel, Millimeter, Zentimeter, Meter oder Zoll, Deutsch oder Englisch.
- Felder und Spalten in eigene Fenster lösen, zum Beispiel auf einen zweiten Bildschirm. Das Programm öffnet sich in der Größe und Lage, in der du es geschlossen hast.
- Mit Zusatzmodulen (Plug-ins) erweitern, zum Beispiel aus dem Katalog im Programm. Module bringen eigene Befehle, Fenster und Arbeitsbereiche mit und können Körper ins Modell setzen, etwa ein Zahnrad. Ein Modul darf nur, was du ihm erlaubst.

Alles mit Einzelheiten steht im [Handbuch](https://dennis-guse.de/planoracad/wiki/) und unter [Funktionen im Detail](docs/funktionen.md).

**Warum PlanoraCAD?**
- **Kostenlos und offen:** Jeder darf den Quelltext ansehen, ändern und weitergeben (GPL-3.0).
- **Deine Dateien bleiben bei dir:** kein Konto, keine Cloud. Projekte sind normale Ordner auf deinem Rechner.
- **Nichts geht verloren:** Alte Versionen bleiben erhalten. Alle zwei Minuten sichert das Programm zusätzlich, und nach einem Absturz bietet es diesen Stand an.
- **Maße bleiben änderbar:** Du passt ein Bauteil an, statt es neu zu zeichnen.

## Bilder

<table>
  <tr>
    <td width="50%"><img src="docs/bilder/skizze-muster.webp" alt="Skizze mit einem großen Kreis und sechs kleinen Kreisen, die kreisförmig um die Mitte angeordnet sind"><br><sub>Runde Anordnung in einer Skizze</sub></td>
    <td width="50%"><img src="docs/bilder/skizze-text.webp" alt="Der Text „GARTENHAUS 2026“ steht im Bogen auf einer Kurve"><br><sub>Text entlang einer Kurve</sub></td>
  </tr>
  <tr>
    <td><img src="docs/bilder/skizze-3d.webp" alt="3D-Skizze mit einem Linienzug im Raum und der Triade zum Wechseln der Zeichenebene"><br><sub>3D-Skizze mit Kurven im Raum</sub></td>
    <td><img src="docs/bilder/leinwand.webp" alt="Ein Foto einer Hausfront liegt halb durchsichtig auf einer Ebene, darauf nachgezeichnete Umrisse"><br><sub>Bild als Vorlage zum Nachzeichnen</sub></td>
  </tr>
  <tr>
    <td><img src="docs/bilder/zeichnung-uebersicht.webp" alt="Technische Zeichnung der Winkelhalterung mit drei Ansichten, Schnitt A–A, Maßen und Schriftfeld"><br><sub>Technische Zeichnung mit Schnitt und Schriftfeld</sub></td>
    <td><img src="docs/bilder/projekte-fenster.webp" alt="Fenster „Projekte“ mit den Projekten 3D-Druck, Gartenhaus und Werkstatt"><br><sub>Projekte mit Vorschau und Versionen</sub></td>
  </tr>
</table>

Weitere Bilder und Anleitungen Schritt für Schritt findest du im [Handbuch](https://dennis-guse.de/planoracad/wiki/).

## Herunterladen und installieren

**Was du brauchst:** Windows 10 oder 11 (64 Bit) oder Ubuntu, eine Grafikkarte mit aktuellem Treiber und einen Bildschirm mit mindestens 1920 × 1080 Pixeln. Die Schritte hier gelten für Windows. Für Ubuntu siehe [Unter Ubuntu](#unter-ubuntu).

1. Öffne die Seite mit den [Veröffentlichungen](https://github.com/KaelanTesseract/PlanoraCAD/releases).
2. Klick bei der neuesten Version unter „Assets“ auf `planoracad-setup-x64.exe`.
3. Starte die Datei mit einem Doppelklick.
4. Windows zeigt wahrscheinlich „Der Computer wurde durch Windows geschützt“. Klick auf „Weitere Informationen“ und dann auf „Trotzdem ausführen“. Die Warnung kommt, weil die Datei nicht digital signiert ist. Lade das Programm deshalb nur von der Seite der Veröffentlichungen.
5. Der Installer führt dich durch fünf Schritte: „Willkommen“, „Lizenz“, „Ordner“, „Installieren“ und „Fertig“.
   - Bei „Lizenz“ setzt du den Haken „Ich stimme der Lizenz zu“.
   - Bei „Ordner“ wählst du „Nur für mich“ (ohne Administratorrechte, passt meistens) oder „Für alle Benutzer“ (Windows fragt dann nach deiner Erlaubnis). Die Verknüpfung auf dem Desktop ist schon angehakt.
6. Klick auf „Installieren“ und am Ende auf „Fertig“. PlanoraCAD steht danach im Startmenü und startet auf Wunsch gleich.

Hält dein Virenprogramm die Datei fest oder startet etwas nicht, schau unter [Häufige Probleme](docs/haeufige-probleme.md). Dein erstes Bauteil baust du mit der Anleitung [Erste Schritte](https://dennis-guse.de/planoracad/wiki/getting-started.html).

<details>
<summary><b>Deinstallieren und wo deine Daten liegen</b></summary>

**Deinstallieren:** In den Windows-Einstellungen unter „Apps“ nach „PlanoraCAD“ suchen und „Deinstallieren“ wählen. Deine Projekte, Einstellungen und Protokolle bleiben dabei erhalten.

**Wo deine Daten liegen:**
- **Projekte:** im Ordner `Dokumente\PlanoraCAD`. Einen anderen Ordner wählst du unter „Datei → Einstellungen …“ mit „Projektverzeichnis ändern …“.
- **Einstellungen, Protokoll, Absturzberichte und Rückmeldungen:** im Ordner `%APPDATA%\PlanoraCAD`. Tipp den Namen oben in die Adresszeile des Explorers.

Brauchst du die Ordner nicht mehr, löschst du sie nach dem Deinstallieren selbst.
</details>

### Unter Ubuntu

PlanoraCAD läuft auch unter Ubuntu. Jede Änderung wird dort automatisch geprüft. Ein fertiges Paket gibt es noch nicht, du baust das Programm einmal selbst aus dem Quelltext. Das dauert beim ersten Mal einige Minuten.

1. Installiere Rust, wie auf [rustup.rs](https://rustup.rs) beschrieben.
2. Installiere die nötigen Bibliotheken:

   ```sh
   sudo apt-get update
   sudo apt-get install -y build-essential pkg-config libclang-dev libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libxkbcommon-x11-0 libssl-dev
   ```

3. Lade den Quelltext und starte das Programm:

   ```sh
   git clone https://github.com/KaelanTesseract/PlanoraCAD.git
   cd PlanoraCAD
   cargo run -p planora-app --release
   ```

Unterschiede zu Windows:
- Es gibt keine Updates aus dem Programm. Für eine neue Version holst du den neuen Stand (`git pull`) und startest den Befehl aus Schritt 3 noch einmal.
- Projekte liegen in `~/Documents/PlanoraCAD`, die Einstellungen in `~/.config/planora-cad`.

## Updates und Sprache

**Updates**
- Beim Start schaut das Programm unter Windows höchstens einmal am Tag nach einer neuen Version. Zurzeit gibt es nur Entwicklerversionen (Kanal „Dev“). Unter Ubuntu aktualisierst du von Hand (siehe [Unter Ubuntu](#unter-ubuntu)).
- Gibt es eine, siehst du die Änderungen und wählst „Jetzt aktualisieren“, „Später“ oder „Diese Version überspringen“.
- Bei „Jetzt aktualisieren“ lädt das Programm den neuen Installer, prüft ihn, fragt nach ungespeicherter Arbeit und aktualisiert sich dann selbst. Danach startet die neue Version von allein.
- Klappt etwas nicht, läuft die bisherige Version weiter.
- Abschalten oder von Hand suchen: „Datei → Einstellungen …“, Abschnitt „Updates“. Alle Änderungen stehen in [CHANGELOG.md](CHANGELOG.md).

**Sprache**
- PlanoraCAD gibt es auf Deutsch und Englisch. Beim ersten Start nimmt es die Sprache von Windows, sonst Englisch.
- Umstellen: „Datei → Einstellungen …“, Abschnitt „Darstellung“.
- Du möchtest eine weitere Sprache beisteuern? Die Anleitung (auf Englisch) steht in [docs/uebersetzen.md](docs/uebersetzen.md).

## Plug-ins

PlanoraCAD lässt sich mit Plug-ins erweitern (Windows und Ubuntu). Ein Plug-in ist ein kleines WebAssembly-Programm, das in einer Sandbox läuft und nur darf, was du erlaubst. Du verwaltest Plug-ins im Fenster **Datei → Zusatzmodule → Verwalten …** und installierst sie dort aus dem **Katalog** (Reiter „Katalog“, kuratierte Liste), aus einer Datei (`.pcplugin`) oder über den GitHub-Link des Entwicklers; die Befehle stehen unter **Datei → Zusatzmodule** und lassen sich mit Tasten belegen. Plug-ins können eigene Daten im Dokument speichern (mit Rückgängig, in Versionen und Autosicherung), Knoten im Modellbrowser zeigen, Dialoge mit Formelfeldern öffnen, Dateien über den Datei-Dialog importieren und exportieren und, wenn du es erlaubst, einen Ordner benutzen oder Skizzenprofile lesen. Daten eines Plug-ins, das bei dir fehlt, bleiben beim Bearbeiten unverändert erhalten. Plug-ins müssen unter einer GPL-3.0-verträglichen Lizenz stehen. Mehr dazu: [Plug-ins benutzen](docs/plug-ins.md) und [Plug-ins entwickeln](docs/plugins/entwickler.md). Die Schnittstelle ist Version 1.1 (seit 1.0 festgeschrieben): PlanoraCAD 1.y lädt jedes Plug-in für 1.x mit x ≤ y, ein Bruch kommt nur mit 2.0; Plug-ins für 0.x müssen neu gebaut werden. Mit 1.1 können Plug-ins zusammengesetzte Körper setzen, etwa einen Block mit Tasche, Löchern und Rundungen in einem Schritt. Wer selbst Plug-ins baut (Rust, unter Windows und Ubuntu, ohne den Quellcode von PlanoraCAD), findet das SDK `planora-plugin` und den Cargo-Befehl `cargo planora` im Ordner `sdk/` (noch nicht auf crates.io); zum Ausprobieren gibt es einen Entwicklermodus mit Neu laden und Protokoll. Wer unter Ubuntu selbst baut, braucht dafür zusätzlich `libssl-dev` und `pkg-config`.

## Fehler melden und Wünsche äußern

Du hast einen Fehler gefunden, dir fehlt etwas oder du hast eine Frage? Sag es bitte, zwei Sätze reichen.

1. Wähl im Programm „Hilfe → Rückmeldung …“ (oder Strg+Umschalt+R).
2. Wähl Fehler, Wunsch oder Frage und schreib kurz, was passiert ist. Mit Häkchen entscheidest du, welche Angaben mitgehen.
3. Mit GitHub-Konto klickst du auf „Im Browser öffnen“. Ohne Konto klickst du auf „Ohne GitHub-Konto senden“, dann öffnet sich ein Formular auf dennis-guse.de.
4. Prüf die Angaben im Browser und schick das Formular ab.

Du kannst auch direkt auf GitHub eine [neue Meldung](https://github.com/KaelanTesseract/PlanoraCAD/issues/new/choose) anlegen. Geht beides nicht, schreib eine Mail an info@dennis-guse.de.

- Alle Wege Schritt für Schritt: [So meldest du etwas](docs/so-meldest-du-etwas.md)
- Lösungen für bekannte Fälle: [Häufige Probleme](docs/haeufige-probleme.md)
- Geplante Wünsche und laufende Arbeit: [Was geplant ist](https://github.com/users/KaelanTesseract/projects/1)

Meldungen auf GitHub sind öffentlich. Schreib deshalb nichts Privates hinein.

## Was noch nicht geht

- Einen fertigen Installer gibt es nur für Windows (64 Bit). Unter Ubuntu baust du das Programm selbst, und es gibt dort keine Updates aus dem Programm.
- Keine Baugruppen. Aus STEP-Baugruppen wird jeder Körper einzeln übernommen.
- Kein Loft und kein Sweep. Anordnen und Spiegeln gibt es für Körper, Flächen, Arbeitsschritte (auch Bohrungen und Gewinde), Ebenen, Achsen und Punkte und in der Skizze, noch nicht für Komponenten.
- Beim Extrudieren und Drehen sind Körper und gewölbte Flächen als Ziel noch nicht möglich, ebenso „Neue Komponente“ und das Extrudieren zu einer Fläche. Beim Drehen fehlen offene Kurven als Profil, und eine Achse außerhalb der Profilebene geht nur für Profile aus Linien parallel oder senkrecht zur Achse.
- Rundungen, Fasen und das Kombinieren von Körpern lehnt das Programm in manchen Fällen ab. Es liefert lieber kein Ergebnis als ein falsches.
- Aufwendige Rechnungen, vor allem mit Freiformflächen, können einige Sekunden dauern, Zeichnungen mit langen modellierten Gewinden auch rund eine Minute. Das Programm rechnet im Hintergrund, und du kannst abbrechen.
- Farben und Materialien gehen beim Austausch mit anderen Programmen nicht mit.
- Erscheinungsbilder zeigen nur Farbe und einfachen Glanz: keine Spiegelungen, keine Bildtexturen und kein Glas mit Durchsicht. Die volle Optik kommt später mit dem Rendern.
- Zweige lassen sich nicht wieder zusammenführen.
- Neue Versionen speichern teils in einem neueren Dateiformat. Ältere Versionen öffnen solche Dateien dann nicht. `0.0.2-dev.10` geht bis Dateiformat 54, `0.0.2-dev.9` bis 43, `0.0.2-dev.8` nur bis 36. Eine Datei, die Neues aus dev.10 enthält (zum Beispiel eine Bohrung oder eine Schale), lässt sich in dev.9 nicht öffnen. Welche Funktion welches Format braucht und was sich bei alten Dateien ändern kann, steht in den [Änderungen](CHANGELOG.md).

Die Grenzen jeder Funktion stehen unter [Funktionen im Detail](docs/funktionen.md).

## Datenschutz

- **Updates:** Das Programm fragt höchstens einmal am Tag bei GitHub (`api.github.com`) nach neuen Versionen, solange die Suche eingeschaltet ist. Mit derselben Suche holt es den Katalog der Zusatzmodule und die Liste neuer Versionen deiner Zusatzmodule. Zum Herunterladen verbindet es sich mit GitHub. Es schickt dabei keine Projekte, keine Namen und keine Kennung deines Rechners. GitHub sieht wie bei jeder Verbindung deine Internetadresse sowie Name und Version des Programms. Schaltest du die Suche ab, verbindet sich das Programm nie von selbst.
- **Rückmeldungen:** Das Programm schickt nichts von allein. Was mitgehen soll, siehst du vorher und kannst es abwählen. Benutzername, Projektpfade und Mailadressen entfernt das Programm vorher. Die Angaben stehen in der Adresse des Formulars und gehen deshalb schon beim Öffnen im Browser an GitHub oder an dennis-guse.de (sie können dort im Protokoll des Servers stehen). Gespeichert und gemeldet wird erst, wenn du im Formular auf „Absenden“ klickst.
- **Absturzberichte:** Stürzt das Programm ab, schreibt es einen Bericht auf deinen Rechner, ohne deinen Benutzernamen. Beim nächsten Start fragt es, ob du ihn schicken willst. Ohne dein Zutun verlässt er den Rechner nicht. Alte Berichte löscht das Programm nach 30 Tagen.
- **Protokoll:** Die Protokolldatei bleibt auf deinem Rechner. Projektinhalte stehen nicht darin.

Verantwortlich: Dennis Guse, Fischbeker Str. 2a, 23869 Elmenhorst. Kontakt: info@dennis-guse.de.

## Für Entwickler

PlanoraCAD ist in Rust geschrieben (Edition 2024, ab Rust 1.88), mit eigenem Geometrie-Kern. Die Oberfläche läuft mit egui/eframe und wgpu.

### Bauen und prüfen

```sh
cargo run -p planora-app --release
```

```sh
cargo fmt --all --check   # unter Windows je Crate: cargo fmt -p <crate> --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace   # Testläufer: cargo install cargo-nextest --locked
cargo test --workspace --doc
cargo deny check
```

Den vollen Lauf mit allen Schritten erledigt `powershell -File tools\pruefung.ps1` (Windows) bzw. `powershell -File tools\pruefung.ps1 -Linux` (prüft den aktuellen Commit in WSL Ubuntu mit `tools/pruefung.sh`). Die Integrationstests eines Crates liegen als einzelne Dateien in `tests/`, werden aber über `tests/all.rs` zu einem Testprogramm gebündelt; nach dem Anlegen einer neuen Testdatei `python tools/bundle-tests.py` ausführen.

**Handtest per Fernsteuerung (Windows):** Mit einem eigenen Testbuild lässt sich die App bedienen, ohne Maus und Tastatur zu belegen. Dafür `egui-mcp` einrichten (`cargo install egui_mcp --version 0.3.0 --locked`; die Version muss zu egui passen), dann:

```powershell
cargo build -p planora-app --features fernsteuerung-test
powershell -File tools\fern-test.ps1 -Start
powershell -File tools\fern-test.ps1 -Ende -Ordner <ausgegebener Ordner>
```

`-Start` nennt die Adresse für `egui-mcp` und legt einen eigenen Testordner an, eigene Projekte und Einstellungen bleiben unberührt. Die Verbindung hat kein Passwort und ist nur auf diesem Rechner erreichbar. Der Schalter ist standardmäßig aus; `tools\build-installer.ps1` bricht ab, wenn er in der Programmdatei steckt.

Unter Ubuntu braucht es zusätzlich die Bibliotheken aus [Unter Ubuntu](#unter-ubuntu) (dieselben wie in `.github/workflows/ci.yml`). Vor einem Merge wird lokal unter Windows und Ubuntu geprüft; die CI (`ci.yml`) läuft von Hand vor einem Release.

Jeden Montag prüft `.github/workflows/deps-check.yml` alle fremden Bibliotheken (auch die der Beispiel-Plug-ins): Sicherheitsmeldungen, Lizenzen, neuere Fassungen und die Ausnahmen in `deny.toml`. Der Bericht steht im Issue „Wöchentliche Prüfung der Bibliotheken“; bei einer Sicherheitsmeldung wird der Lauf rot. Geändert wird dabei nichts. Lokal geht dasselbe mit `python .github/scripts/deps_report.py` (braucht `cargo-deny` und `cargo-outdated`).

Den Installer baust du nach `cargo build --release -p planora-app` mit `tools\build-installer.ps1`. Er braucht Inno Setup 6.7 oder neuer für den Installationsteil und bettet ihn in die Oberfläche `planora-setup` ein. Das Ergebnis `planoracad-setup-x64.exe` mit Prüfsumme landet im Ordner `dist`.

### Aufbau

Der Workspace besteht aus 21 Crates unter `crates/`:

| Crate | Aufgabe |
|---|---|
| `planora-math` | Vektoren, Koordinatensysteme, Toleranzen, NURBS |
| `planora-kernel` | Geometrie-Kern (B-Rep): Körper, Boolesche Operationen, Rundungen |
| `planora-mesh` | Körper in Dreiecksnetze zerlegen, Volumen und Schwerpunkt |
| `planora-exchange` | Netze als STL, 3MF, OBJ und glTF; DXF, SVG und Bilder einlesen |
| `planora-step` | STEP lesen und schreiben |
| `planora-sketch` | Skizzen, Abhängigkeiten und Löser |
| `planora-text` | Schriften lesen und Text in Kurven setzen |
| `planora-drawing` | Technische Zeichnungen: Ansichten, Blatt, Maße, Ausgabe |
| `planora-compound` | Körper aus mehreren Formteilen in einem Schritt bauen (für Plug-ins) |
| `planora-material` | Physische Materialien: Bibliothek und Masse-Einheiten |
| `planora-measure` | Messen: Abstände, Winkel, Längen und Flächen |
| `planora-feature` | Feature-Baum, stabile Verweise, Neuberechnung |
| `planora-project` | Projekte, Versionen, Dateiformat, Einstellungen |
| `planora-render` | Kamera, Auswahl in der Ansicht, Darstellung mit wgpu |
| `planora-update` | Neue Versionen finden, laden und prüfen |
| `planora-plugin-api` | Schnittstelle für Plug-ins |
| `planora-plugin-host` | Plug-ins laden und in der Sandbox ausführen |
| `planora-i18n` | Sprachdateien (Fluent) und Zahlenformat |
| `planora-style` | Farben und Schriften für Programm und Installer |
| `planora-setup` | Installer-Oberfläche, steuert den Inno-Setup-Teil |
| `planora-app` | Das Programm: Fenster, Werkzeuge, Dialoge |

### Release und Absturzberichte

- Eine neue Version entsteht mit `tools\release.ps1`, einem Abschnitt in `CHANGELOG.md`, einem grünen Lauf von `ci.yml` und einem Tag. Der Tag startet `.github/workflows/release.yml`. Das baut die Windows-Version samt Installer und legt das Release an (Installer `planoracad-setup-x64.exe`, Prüfsumme, `THIRD-PARTY-LICENSES.txt` und die Symboldatei `.pdb`).
- Absturzberichte von Testern löst `tools\symbolize.ps1` mit der `.pdb` des Releases auf.
- Alle Schritte: [Updates und Versionen](docs/funktionen.md#updates-und-versionen). Rückmeldungen und Protokoll: [Rückmeldung, Absturzberichte und Protokoll](docs/funktionen.md#rückmeldung-absturzberichte-und-protokoll).
- Die Projekttafel einrichten: [Projekttafel einrichten](docs/projekttafel-einrichten.md).
- Offene Punkte mit Messwerten: [docs/superpowers/offene-punkte.md](docs/superpowers/offene-punkte.md).

### Drittanbieter

- Schrift: Montserrat, OFL 1.1; Symbolschrift Phosphor, MIT; Ersatzschrift Roboto 2.138, Apache-2.0 (siehe `crates/planora-app/assets/fonts/`).
- PDF-Ausgabe: Die Breiten der Helvetica-Buchstaben stammen aus der Adobe-Datei „Helvetica.afm“ der „Core 14 AFM Files“ (AFM 4.1, Version 002.000). Copyright (c) 1985, 1987, 1989, 1990, 1997 Adobe Systems Incorporated. All Rights Reserved. Helvetica is a trademark of Linotype-Hell AG and/or its subsidiaries. Bedingungen der Sammlung (Datei „MustRead.html“): Die Dateien dürfen für jeden Zweck und ohne Gebühr, mit oder ohne Änderung, genutzt, kopiert und weitergegeben werden, wenn alle Urheberrechtsvermerke erhalten bleiben, die AFM-Dateien nicht ohne diesen Hinweis weitergegeben werden, Änderungen deutlich vermerkt werden und der Hinweis selbst nicht verändert wird; Adobe ist nicht zur Unterstützung verpflichtet. Im Quelltext (`crates/planora-drawing/src/pdf_font.rs`) steht nur die Breitentabelle, neu nach dem westeuropäischen Zeichensatz (WinAnsi) angeordnet (eine vermerkte Änderung); die AFM-Datei selbst ist nicht enthalten, und die Schrift wird nicht in die PDF-Dateien eingebettet.

### Lizenz

PlanoraCAD steht unter der GPL-3.0-only, siehe [LICENSE](LICENSE). Die Lizenzen aller Bibliotheken liegen jedem Release als `THIRD-PARTY-LICENSES.txt` bei.
