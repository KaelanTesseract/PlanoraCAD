# Häufige Probleme

## Windows zeigt beim ersten Start eine Warnung

Der Installer ist nicht signiert. Darum kann Windows, wenn du `planoracad-setup-x64.exe` startest, eine blaue Warnung zeigen („SmartScreen“). Klick auf „Weitere Informationen“ und dann auf „Trotzdem ausführen“.

Die Prüfsumme, mit der das Programm Updates kontrolliert, schützt nur vor Fehlern bei der Übertragung. Lade das Programm nur von der [Seite der Veröffentlichungen](https://github.com/KaelanTesseract/PlanoraCAD/releases) im Repo.

## Die 3D-Ansicht zeigt Fehler oder das Programm läuft nicht richtig

Aktualisiere den Treiber deiner Grafikkarte. Die Treiber gibt es bei den Herstellern der Karte. Starte das Programm danach neu. Hilft das nicht, melde es bitte (siehe [So meldest du etwas](so-meldest-du-etwas.md)). Schreib dazu, welche Grafikkarte du hast.

## Das Virenprogramm hält die Datei fest

Manche Virenprogramme prüfen eine neue Programmdatei erst eine Weile oder halten sie an. Warte, bis die Prüfung fertig ist, und starte das Programm dann noch einmal.

## Das Update klappt nicht

1. Hast du die Frage von Windows nach Administratorrechten abgelehnt (bei „Für alle Benutzer“)? Dann läuft die bisherige Version einfach weiter. Starte das Update noch einmal und antworte mit „Ja“.
2. Zeigt das Programm nur den Knopf „Download-Seite öffnen“? Dann wurde es nicht mit dem Installer installiert, zum Beispiel direkt aus dem Bauordner gestartet. Lade `planoracad-setup-x64.exe` von der [Seite der Veröffentlichungen](https://github.com/KaelanTesseract/PlanoraCAD/releases) und installiere es.
3. Klappt es trotzdem nicht? Das Programm schreibt den Verlauf in die Datei `planoracad-update.log` im Temp-Ordner. Drück die Windows-Taste und R, tipp `%TEMP%` ein und such die Datei. Lade danach den neuen Installer von der Release-Seite und führ ihn selbst aus. Er ersetzt die alte Version; deine Projekte und Einstellungen bleiben erhalten.

Unter Ubuntu (selbst gebaut) gibt es keine Updates über das Programm. Dort holst du den neuen Quellcode von Hand und baust das Programm neu, siehe [README](../README.md#unter-ubuntu).

## Eine Datei lässt sich nicht öffnen: „mit einer neueren Programmversion erstellt“

Die Datei enthält etwas, das deine Version noch nicht kennt. Projekte mit neuen Funktionen aus 0.0.2-dev.10, zum Beispiel einer Bohrung oder einer Schale, lassen sich in 0.0.2-dev.9 nicht öffnen. Nimm die neuere Version. Sichere wichtige Projekte vor einem Update.

## Nach dem Update sieht ein altes Projekt anders aus

Einige Schritte rechnen jetzt genauer. Eine Rundung, die bisher einen Fehler zeigte, kann jetzt gelingen. Ein Körper mit einem versteckten Fehler kann jetzt abgelehnt werden. Was sich genau ändern kann, steht in den [Änderungen](../CHANGELOG.md) unter „Hinweise zu alten Dateien“.

Schau in der Zeitleiste nach dem Schritt mit der Meldung und öffne ihn mit einem Doppelklick. Über „Projekte“ kannst du auch zu einer früheren Version zurückgehen.

## Eine Rechnung dauert sehr lange

Unten steht „Wird berechnet …“. Mit „Abbrechen“ oder Esc hörst du auf, und das Dokument bleibt, wie es war. Lange dauern vor allem modellierte Gewinde mit vielen Gängen, auch in der Zeichnung. Brauchst du die echten Gänge nicht, nimm bei „Bohrung“ oder „Gewinde“ den Haken „Modelliert“ heraus.

## Etwas anderes?

Dann melde es bitte: [So meldest du etwas](so-meldest-du-etwas.md).
