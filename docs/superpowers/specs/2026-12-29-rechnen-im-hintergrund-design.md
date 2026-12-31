# Befehle rechnen im Hintergrund (T-B7)

Paket 3b vor 0.0.2-dev.10. Ziel wie in Fusion: Eine lange Rechnung lässt sich abbrechen, und das Hauptfenster bleibt bedienbar.

## Wo das Hauptfenster bisher steht
| Stelle | Rechnung | Bisher |
|---|---|---|
| „OK“ und „Übernehmen“ in allen Fenstern über `finish_run`: Extrudieren, Drehen, Bohrung, Schale, Fläche versetzen und ersetzen, Gewinde, Kombinieren, Teilen (3), Anordnen, Spiegeln, Verjüngung | Schritt und alles dahinter, danach Netze aller Körper | steht |
| Rundung und Fase, Werte ändern (`feature_dialog`) | ebenso | steht |
| Zeitleiste: Marker, Unterdrücken, Löschen, Umordnen | alles hinter der Stelle | steht |
| Rückgängig und Wiederholen | das ganze Dokument neu | steht |
| Öffnen | Datei lesen, das ganze Dokument, Netze | steht |
| Parameter, Verschieben, Ausrichten, Maßstab | alles hinter der Änderung | rechnet im Hintergrund |
| Vorschau, Export, Verbund-Körper, Miniaturen | | schon im Hintergrund |

## Gedanke: erst auf einer Kopie, dann nachspielen
Ein Befehl besteht aus Prüfen, Anlegen, Neuberechnen, Aufräumen bei Fehlern und Neuaufbau der Anzeige. Diese Reihenfolge bleibt an einer Stelle. Statt sie zu zerlegen, läuft der Befehl zweimal:

1. **Voraus:** Ein Arbeitsthread führt genau denselben Befehl auf einer Kopie aus (`AppState::rehearsal`). `planora_feature::ahead::record` hält jede Neuberechnung mit ihrem Anfangsstand fest.
2. **Nachspielen:** Das Fenster führt den Befehl am richtigen Dokument aus. Trifft eine Neuberechnung auf einen bekannten Anfangsstand, übernimmt sie das fertige Ergebnis (`ahead::replay`). Die Netze kommen ebenfalls von der Kopie.

Ein Ergebnis gilt nur, wenn Modell, Versionen und Ergebnisstände gleich sind. Neuberechnen hängt nur davon ab. Legt ein Befehl selbst eine Skizze an, bekommt sie in jedem Lauf einen eigenen Stand; dann zählt ihr Inhalt (`Sketch::same_content`). Passt etwas nicht, rechnet das Dokument selbst. Ein veraltetes Ergebnis kann so nicht hineingeraten, auch nicht durch einen vergessenen Sonderfall.

## Zustände
```
ruht ── Befehl ──> rechnet ── fertig ──> nachspielen ──> ruht
                      ├── Abbrechen, Esc ──────────────> ruht (nichts geändert)
                      ├── Modell geändert ─────────────> ruht (Meldung, nichts eingespielt)
                      └── Thread ohne Ergebnis ────────> ruht (Meldung)
```
- Je Tab läuft höchstens eine Rechnung (`AppState::background`).
- Die ersten 100 ms wartet das Fenster. Kurze Befehle enden so im selben Bild, ohne Flackern.
- Das Dokument ändert sich erst beim Nachspielen. Darum bleibt ein Befehl ein Rückgängig-Schritt, und ein Abbruch hinterlässt nichts.

## Verhalten der Fenster
- Unten im Hauptfenster steht „Wird berechnet …“ mit „Abbrechen“. Esc bricht ebenfalls ab.
- Das Befehlsfenster bleibt offen und ist gesperrt. Nach Erfolg schließt es. Nach Abbruch oder Fehler ist es wieder frei, alle Eingaben stehen noch da.
- Schließt der Nutzer das Fenster am Kreuz, endet die Rechnung. Nur im Parameterfenster gilt die letzte Eingabe schon als bestätigt: Sie wird noch zu Ende gerechnet und übernommen.
- Ansicht drehen, zoomen, auswählen und andere Tabs gehen weiter.
- Rückgängig und Wiederholen sind so lange gesperrt.
- Ändert etwas das Modell (zum Beispiel ein Plug-in), endet die Rechnung mit „Das Dokument hat sich geändert“. Zeichnungen und Ansichten zählen nicht dazu.

## Abbruch
Das Flag gilt für den ganzen Arbeitsthread. Die Neuberechnung prüft es vor jedem Schritt, der Kernel an jeder Prüfstelle einer Booleschen Operation (`boolean::with_cancel`). Vernetzen prüft es nicht. Für den Nutzer endet die Rechnung trotzdem sofort, der Thread läuft höchstens kurz nach.

## Fehlerweg
Scheitert der Schritt auf der Kopie, scheitert er beim Nachspielen genauso, mit derselben Meldung im Fenster und ohne neue Rechnung. Endet der Thread ohne Ergebnis, meldet das Fenster es und ändert nichts.

## Grenzen
- Stellt ein Plug-in beim Öffnen seine Daten um, passt das Ergebnis nicht, und das Fenster rechnet wie bisher.
- „Version wiederherstellen“ und das Wiederherstellen nach einem Absturz rechnen seit Paket 3d ebenfalls im Hintergrund (`What::Restore`, `What::Recover` in `opening.rs`). Ändert sich das Dokument inzwischen, wird das Ergebnis verworfen und gemeldet.
- Tests und Abläufe ohne Fenster rechnen wie bisher sofort. Nur das Programm schaltet den Hintergrund ein.
