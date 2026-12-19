# TP 7, Etappe 1: Fusion-Abgleich

Stand 2026-12-19. Dieses Papier hält fest, was Fusion zeigt (Spec 5, 10, 11) und was nicht.

**Wichtig vorweg:** Die Fusion-Verbindung ist mitten in der Messung weggebrochen (Anfrage ohne Antwort, danach „Server unavailable“, der Fusion-Prozess lief nicht mehr). Gemessen ist nur der erste Teil (Abschnitte 1 bis 3). Alles andere steht als **nicht gemessen** da und muss in einer neuen Fusion-Sitzung nachgeholt werden (Abschnitt 8 nennt das Skript-Gerüst). Es wurde nichts gespeichert; das Testdokument ist mit dem Absturz verschwunden.

Fusion-Version: 2705.1.30, deutsche Oberfläche, Einheit mm (die API rechnet in cm; hier sind alle Zahlen in mm umgerechnet, soweit angegeben).

## 1. Aufbau des Dialogs (gemessen über „aktiver Befehl“)

Alle Konstruktionsbefehle öffnen **denselben Dialog** mit zwei Auswahllisten oben. Das entspricht der Spec (5.1).

| Feld | Art | Einträge (deutsch, wie in Fusion) |
|---|---|---|
| Typ | Auswahlliste | Ebene, Achse, Punkt |
| Methode (bei Typ Ebene) | Auswahlliste | Versatz, An Winkel, Tangente, Mittelfläche, Lotrechte Ebene, Durch zwei Kanten, Durch drei Punkte, Entlang Pfad |

Reihenfolge der Methoden-Liste = Reihenfolge der Spec (5.2), nur die Namen weichen ab (Abschnitt 4).
Gemessen bei Methode „Versatz“: Felder in dieser Reihenfolge: Typ, Methode, Auswahl „Ebene“, Auswahlliste „Größe“ mit den Einträgen **Abstand / Auf Objekt**. Das ist die „Ausdehnung“ der Spec (Abstand / Bis Objekt): Fusion nennt das Feld in der deutschen Oberfläche **„Größe“**.
Das Feld „Standard / Erweitert“ (Anzeigegröße) war in der Feldliste des Befehls nicht zu sehen (vermutlich ein eigenes Element, das die Abfrage nicht liefert). In der API heißt es `isExtended` und gibt es für **Ebenen und Achsen** (Eigenschaft von `ConstructionPlaneInput` und `ConstructionAxisInput`, bei Achsen als Vorschau-Funktion gekennzeichnet). Damit ist die Spec-Annahme „Größe Standard/Erweitert für alle Ebenen“ bestätigt, und **Achsen haben es auch** (5.4: „Größe“ bei Achsen übernehmen, nicht entfallen lassen).
Nicht gemessen: Felder und „Größe“-Einträge der übrigen 7 Ebenenmethoden und aller Achsenmethoden; ob sich Typ oder Methode beim Bearbeiten ändern lässt (Bearbeiten-Befehle heißen in Fusion je Methode eigen, z. B. „Konstruktionsebene bearbeiten“ / „Konstruktionsachse bearbeiten“, siehe 4; ihr Dialog wurde nicht geöffnet).

## 2. Methoden der API (Ebene und Achse)

Gemessen an `ConstructionPlaneInput` / `ConstructionAxisInput`:

| Spec-Methode | API |
|---|---|
| Versatzebene | `setByOffset` (Abstand), `setByOffsetThroughPoint` (Bis Objekt) |
| Ebene unter Winkel | `setByAngle` (Kante/Achse), `setByAngleOnCurvedFace` (gekrümmte Fläche, Achse aus Zylinder/Kegel) |
| Tangentialebene | `setByTangent`, `setByTangentAtPoint` (Tangente an Fläche und Punkt) |
| Mittelebene | `setByTwoPlanes` |
| Senkrechte Ebene | `setByPerpendicularToPlane` |
| Zwei Kanten | `setByTwoEdges` |
| Drei Punkte | `setByThreePoints`, `setByThreeSnapPoints` |
| Entlang Pfad | `setByPath` (Position auf dem Pfad), `setByPathToObject` (Bis Objekt, mit vorzeichenbehaftetem Versatz entlang des Pfades), `setByDistanceOnPath` (veraltet) |
| Achsen | `setByCircularFace`, `setByPerpendicularAtPoint`, `setByTwoPlanes`, `setByTwoPoints`/`setByTwoSnapPoints`, `setByEdge`, `setByNormalToFaceAtPoint`/`…AtSnapPoint`, `setByLine` (nicht parametrisch, gibt es als Dialogmethode nicht) |

Folgerungen:
- **Tangentialebene** hat zwei Fassungen: Tangente an eine Fläche bei Winkel (so hat es TP 5c) und Tangente an Fläche **mit Bezugspunkt** (`setByTangentAtPoint`). Die Spec nennt „optional Bezugsobjekt“ schon; passt.
- **Ebene unter Winkel** hat eine zweite Fassung für **gekrümmte Fläche** (Achse der Fläche). Die Spec 5.3 nennt nur Kante, Skizzenlinie, Achse. Der Dialog wählt dort vermutlich je nach Auswahl; nicht gemessen. Das ist **keine zusätzliche Methode**, sondern ein weiterer Auswahltyp.
- **Entlang Pfad** hat in der API nur zwei Wege, „Position“ (`setByPath`, hier proportional/absolut) und „Bis Objekt“ (`setByPathToObject`): deckt sich mit der Spec (Proportional/Absolut/Bis Objekt, Versatz nur bei Bis Objekt).
- Der **Versatz** ist in der API nur bei `setByPathToObject` und bei `setByOffsetThroughPoint` ein eigenes Argument; sonst ist er ein eigenes Feld des Dialogs und nicht der Eingabe-Methode (nicht gemessen, ob jede Methode ihn zeigt).

STOP-Regel: Es wurde **keine** zusätzliche Methode und **kein** neuer Ausdehnungs-Typ mit eigener Rechnung gefunden. Die Spec bleibt unverändert.

## 3. Standardebenen: Rahmen in Fusion und in PlanoraCAD (gemessen)

Fusion-API (`geometry`, Ursprung jeweils (0, 0, 0), Entwurf Z oben):

| Ebene | normal | uDirection | vDirection |
|---|---|---|---|
| XY | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |
| XZ | (0, 1, 0) | (0, 0, 1) | (1, 0, 0) |
| YZ | (1, 0, 0) | (0, 1, 0) | (0, 0, 1) |

Achsen: X = (1,0,0), Y = (0,1,0), Z = (0,0,1).

PlanoraCAD (`StandardPlane::frame`, `model.rs`): XY x=X, y=Y, z=Z; XZ x=X, y=Z, z=−Y; YZ x=Y, y=Z, z=X. `fusion_normal` liefert die Fusion-Normale (XZ: +Y).

Vergleich:
- **XY und YZ** sind gleich: Fusion-U = unser x, V = unser y.
- **XZ unterscheidet sich:** Fusion-U = Z, V = X, Normale +Y. Unser Rahmen hat x = X, y = Z, z = −Y. Fusions U ist also **unser y**, Fusions V **unser x**, die Normale ist entgegengesetzt zu unserem z.

Folge für „Senkrechte Ebene“ (Spec 5.3, Richtung U/V): Gilt U/V im Dialog als die API-Richtungen `uDirection`/`vDirection`, dann muss der Bau auf XZ **U = y-Achse des Rahmens, V = x-Achse** nehmen (nur dort vertauscht). **Nicht gemessen**, ob die Beschriftung U/V im Dialog dieser API-Richtung folgt; das ist mit dem Fall in Abschnitt 6 zu klären, bevor Task 2 die Tests festschreibt.

## 4. Deutsche und englische Namen

Deutsch gemessen (Befehlsnamen der deutschen Fusion, Auszug aus den Befehlsdefinitionen; Methodennamen aus der Auswahlliste des Dialogs):

| Spec-Name | Menü-/Befehlsname (de, Fusion) | Methodenname im Dialog (de) | Englisch |
|---|---|---|---|
| Versatzebene | Ebene versetzen | Versatz | nicht gemessen |
| Ebene unter Winkel | Ebene an Winkel | An Winkel | nicht gemessen |
| Tangentialebene | Tangentialebene | Tangente | nicht gemessen |
| Mittelebene | Mittelfläche | Mittelfläche | nicht gemessen |
| Senkrechte Ebene | Lotrechte Ebene | Lotrechte Ebene | nicht gemessen |
| Ebene durch zwei Kanten | Ebene durch zwei Kanten | Durch zwei Kanten | nicht gemessen |
| Ebene durch drei Punkte | Ebene durch drei Punkte | Durch drei Punkte | nicht gemessen |
| Ebene entlang Pfad | Ebene entlang Pfad | Entlang Pfad | nicht gemessen |
| Achse durch Zylinder/Kegel/Torus | Achse durch Zylinder/Kegel/Torus | nicht gemessen | nicht gemessen |
| Achse lotrecht an Punkt | (kein eigener Befehl gefunden) | nicht gemessen | nicht gemessen |
| Achse durch zwei Ebenen | Achse durch zwei Ebenen | nicht gemessen | nicht gemessen |
| Achse durch zwei Punkte | Achse durch zwei Punkte | nicht gemessen | nicht gemessen |
| Achse durch Kante | Achse durch Kante | nicht gemessen | nicht gemessen |
| Achse lotrecht zur Fläche | Achse lotrecht zur Fläche | nicht gemessen | nicht gemessen |

Weitere gemessene Namen: Typ „Ebene / Achse / Punkt“; Auswahlfeld „Ebene“; Feld „Größe“ (Abstand / Auf Objekt); Bearbeiten-Fenster „Konstruktionsebene bearbeiten“, „Konstruktionsachse bearbeiten“, „Konstruktionspunkt bearbeiten“. Punktbefehle (E2): Punkt an Scheitelpunkt, Punkt durch drei Ebenen, Punkt an Kante und Ebene, Punkt durch zwei Kanten, Punkt entlang Pfad, Punkt in der Mitte des Kreises/der Kugel/des Torus.

Abweichungen zum jetzigen `de.ftl` (Schlüssel `plane-cmd-*`, `axis-cmd-*`):
- `plane-cmd-offset` = „Versatzebene“ → Fusion: „Ebene versetzen“ (Methode „Versatz“).
- `plane-cmd-angle` = „Ebene unter Winkel“ → Fusion: „Ebene an Winkel“ (Methode „An Winkel“).
- `plane-cmd-mid` = „Mittelebene“ → Fusion: „Mittelfläche“.
- `plane-cmd-tangent`, `plane-cmd-three-points`: gleich wie Fusion.
- Achsen: alle fünf gefundenen Namen gleich; „Achse lotrecht an Punkt“: **Vorschlag, mit deutscher Fusion abzugleichen** (Befehl wurde nicht gefunden).
- Neue Namen für E1, **Vorschlag, mit deutscher Fusion abzugleichen**, soweit nicht oben als gemessen: „Lotrechte Ebene“ (gemessen, anders als „Senkrechte Ebene“ der Spec!), „Ebene durch zwei Kanten“, „Ebene entlang Pfad“ (gemessen).
- Für die Spec 5.2: Der Menüeintrag heißt in Fusion **„Lotrechte Ebene“**, nicht „Senkrechte Ebene“. Der Bau übernimmt Fusions Namen (Spec 5.2, letzter Absatz verlangt das).

Entscheidung zum Typ-Wechsel beim Bearbeiten: **nicht gemessen** (Spec-Annahme „Typ nicht änderbar“ bleibt, mit Vermerk in `offene-punkte.md`).

## 5. Ausdehnung (Fusion-Feld „Größe“) je Methode

- Versatz: **Abstand / Auf Objekt** (gemessen).
- Alle anderen Methoden: **nicht gemessen**. Aus der API ist ableitbar: „Entlang Pfad“ hat Position oder Auf Objekt (`setByPath`, `setByPathToObject`); alle anderen Methoden haben in der API nur eine Fassung, also vermutlich keine Auswahl.
- Das Feld „Größe“ aus 1 ist **nicht** die Anzeigegröße „Standard/Erweitert“ (diese ist `isExtended`).

## 6. Vergleichsfälle (Step 2): nicht gemessen

Testkörper stand bereit (aber das Dokument ging verloren): Quader 40 × 30 × 20 mm mit einer Ecke im Ursprung (x 0..40, y 0..30, z 0..20), Zylinder r = 10 mm, h = 30 mm, Mittelpunkt des Bodens bei (80, 0, 0), Achse +Z.

Gemessene Flächendaten des Quaders (nur zur Orientierung, API-`geometry`; **die Flächennormale der API ist nicht nach außen gerichtet**, z. B. zeigt die Bodenfläche z = 0 nach +Z; Außennormale daher über `evaluator` bestimmen):

| Fläche | Ursprung (mm) | normal | uDirection | vDirection |
|---|---|---|---|---|
| y = 30 | (40, 30, 0) | (0, 1, 0) | (−1, 0, 0) | (0, 0, 1) |
| x = 40 | (40, 0, 0) | (1, 0, 0) | (0, 1, 0) | (0, 0, 1) |
| y = 0 | (0, 0, 0) | (0, −1, 0) | (1, 0, 0) | (0, 0, 1) |
| x = 0 | (0, 30, 0) | (−1, 0, 0) | (0, −1, 0) | (0, 0, 1) |
| z = 20 | (20, 15, 20) | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |
| z = 0 | (20, 15, 0) | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |

(Ursprung der Fläche ist nicht ihre Mitte, sondern ein beliebiger Punkt der Fläche.)

| Fall | Ursprung | Normale | x-Achse (U) |
|---|---|---|---|
| Lotrecht, ebene Basis, Richtung U, Fläche z=20, Abstand 5 | nicht gemessen | nicht gemessen | nicht gemessen |
| Lotrecht, ebene Basis, Richtung V | nicht gemessen | nicht gemessen | nicht gemessen |
| Lotrecht auf XY, XZ, YZ (U und V) | nicht gemessen | nicht gemessen | nicht gemessen |
| Lotrecht, gekrümmt (Zylinder) | nicht gemessen | nicht gemessen | nicht gemessen |
| Zwei Kanten parallel | nicht gemessen | nicht gemessen | nicht gemessen |
| Zwei Kanten schneidend | nicht gemessen | nicht gemessen | nicht gemessen |
| Entlang Pfad proportional | nicht gemessen | nicht gemessen | nicht gemessen |
| Entlang Pfad absolut | nicht gemessen | nicht gemessen | nicht gemessen |
| Entlang Pfad Bis Objekt (mit Versatz) | nicht gemessen | nicht gemessen | nicht gemessen |
| Versatz + Bis Objekt | nicht gemessen | nicht gemessen | nicht gemessen |
| Größe „Standard“ der Ebene (Kantenlänge) | nicht gemessen | | |

## 7. Folgerungen für Spec und Plan

1. Fusion hat tatsächlich einen gemeinsamen Dialog mit Typ- und Methodenliste (bestätigt Spec 5.1).
2. Die Ausdehnung heißt in der deutschen Fusion „Größe“ (Abstand / Auf Objekt); die Anzeigegröße „Standard/Erweitert“ gilt auch für **Achsen**.
3. „Senkrechte Ebene“ heißt in der deutschen Fusion „Lotrechte Ebene“.
4. U/V auf der XZ-Ebene: Fusion u = Z, v = X (nicht wie unser x = X, y = Z).
5. Keine weitere Methode und kein neuer Ausdehnungs-Typ gefunden; die Spec 5.3 und 5.4 bleiben deshalb unverändert, weil das Ergebnis unvollständig ist (siehe oben) und die Spec nicht auf Raten geändert werden soll.

## 8. Nachzuholen (neue Fusion-Sitzung, neues Dokument, nie speichern)

- Skript-Gerüst: `app.documents.add(FusionDesignDocumentType)`; Quader und Zylinder wie in Abschnitt 6; Ebenen per `rootComponent.constructionPlanes.createInput()` und `setByPerpendicularToPlane` / `setByTwoEdges` / `setByPath` / `setByPathToObject` / `setByOffsetThroughPoint`; ablesen `plane.geometry.origin / normal / uDirection`; Außennormale der Körperflächen mit `face.evaluator.getNormalAtPoint`.
- Den Dialog der anderen Methoden öffnen: ein Skript ruft `ui.commandDefinitions.itemById('<Id>').execute()` (z. B. `ConstructionPlaneAlongPathCommand`, `ConstructionPlanePerpendicularToPlaneCommand`), dann liefert die Lese-Abfrage „aktiver Befehl“ die Felder. Hinweis: **Das Beenden (`terminateActiveCommand`) und sofortige Neustarten in einem Skript hat Fusion zum Absturz gebracht**; Befehle nacheinander in getrennten Aufrufen beenden und starten.
- Zu klären: Typ-Wechsel beim Bearbeiten, Felder je Methode, englische Namen (Fusion mit englischer Oberfläche), „Größe“ je Methode, Achsen-„Größe“/„Ausdehnung“, Standardkantenlänge einer Ebene, Wirkung des Versatzes.
