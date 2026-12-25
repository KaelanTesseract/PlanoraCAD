# TP 13 „Flächen verschieben“: Messung in Fusion

Gemessen am 2026-12-25 über die Schnittstelle, eigenes Dokument, nichts gespeichert. Quader 40×30×20 mm, wenn nichts anderes steht. „Deckel“ ist die Fläche bei z=20. Ergänzt M1–M4b und die Nachmessung in `2026-12-23-tp13-direkt-aendern-design.md` §9.

Im parametrischen Dokument nimmt die Schnittstelle für „Verschieben“ keine Flächen an (interner Fehler, nichts ändert sich). Alle Werte stammen deshalb aus einem Dokument ohne Zeitleiste. Dort meldet sie auch bei Erfolg einen Fehler; gezählt hat der Körper danach.

| Fall | Ergebnis |
|---|---|
| W1 Deckel neben Rundung r3 (Kante bei x=40): z+5 / x+5 / 10° um Y durch (20,15,20) | V 29942,058 / 23942,058 (unverändert) / 23961,939, je F 7 |
| W2 nur die Rundung: z+5 / x+5 / x−5 | V 29942,058 / 26942,058 / 20942,058: die Nachbarebenen wandern mit |
| W2c Rundung und Deckel z+5 | V 29942,058 |
| Z1 Deckel zweier Körper z+5 in einem Schritt | beide V 30000 |
| Z2 Körper und Fläche gemischt z+5 | Körper wandert ganz, beim anderen nur der Deckel (V 30000); im parametrischen Dokument nur der Körper, die Fläche bleibt ohne Meldung stehen |
| Z3 zwei Körper, bei einem unmöglich | Fehler, beide bleiben, wie sie waren |
| Z4 Deckel z−25 | Fehler |
| Z5 keine Bewegung | Fehler „invalid transform“ (parametrisches Dokument) |
| Z6 alle Flächen x+5 | ganzer Körper wandert, V 24000 |
| Z7 Deckel kippt um Y durch (20,15,20): 60° / 85° / 90° | V 25856,406 F 5 / V 81105,246 F 5 / Fehler |
| Z7 Deckel dreht 180° um Y / Z10 30° um Z | unverändert, kein Fehler |
| Z11 Seite x=40 dreht 30° um Z durch (40,15,10) | V 24000, größtes x 48,66 |
| S1–S3 Langloch 30×10: gerade Seite, Halbrund oder alles verschoben | V 18429,204 unverändert (Lage nicht ausgelesen) |

**Noch offen** (Fusion ist bei der nächsten Messung abgestürzt): Lage des Langlochs, nur eine Fase, Rundung am Fuß eines Zapfens, senkrechte Eckrundung, Bewegungsarten mit eigenen Kanten und Punkten.

## Nachmessung am 2026-12-25, einzeln, ohne Absturz

Diese Werte ersetzen die oben noch offenen Fälle Langloch, Fase und Fußrundung.

- **S1 Langloch, nur gerade Seite y−2:** V 18429,204 unverändert. Beide Seiten und beide Halbrunde liegen 2 mm weiter (y 8 bis 18 statt 10 bis 20): Die glatte Kette wandert ganz mit.
- **C1 nur Fase (3 mm) x+1:** V 23865 → 23940. Nur die Fase bewegt sich und ist danach 2 × 2 mm; Deckel und Seite bleiben in ihrer Ebene.
- **B1 nur Fußrundung r2 am Zapfen r5, x+5:** V 24814,775 unverändert. Rundung, Mantel und Kappe liegen 5 mm weiter, der Quader bleibt.
- **Nicht gemessen:** senkrechte Eckrundung (gleiche Regel wie W2), Fase über ihre Größe hinaus, die Bewegungsarten mit eigenen Kanten und Punkten, das Fenster bei „Flächen“.
