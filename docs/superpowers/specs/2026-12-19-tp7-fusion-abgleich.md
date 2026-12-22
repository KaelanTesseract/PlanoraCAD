# TP 7, Etappe 1: Fusion-Abgleich

Stand 2026-12-19. Dieses Papier hält fest, was Fusion zeigt (Spec 5, 10, 11) und was nicht.

**Wichtig vorweg:** Die Fusion-Verbindung ist mitten in der Messung weggebrochen (Anfrage ohne Antwort, danach „Server unavailable“, der Fusion-Prozess lief nicht mehr). Gemessen ist nur der erste Teil (Abschnitte 1 bis 3). Alles andere steht als **nicht gemessen** da und muss in einer neuen Fusion-Sitzung nachgeholt werden (Abschnitt 8 nennt das Skript-Gerüst). Es wurde nichts gespeichert; das Testdokument ist mit dem Absturz verschwunden.

**Nachtrag Task 1b (2026-12-20):** Die Vergleichsfälle (6.1) und die Felder der lotrechten Ebene sind nachgemessen. Fusion stürzte danach erneut ab (Ursache in 8). Weiter **nicht gemessen**: Standardgröße einer Ebene, Felder und „Größe“ der übrigen Methoden, Achsendialog, Typ-Wechsel beim Bearbeiten, englische Namen.

Fusion-Version: 2705.1.30 (Task 1b: 2707.1.23), deutsche Oberfläche, Einheit mm (die API rechnet in cm; hier sind alle Zahlen in mm umgerechnet, soweit angegeben).

## 1. Aufbau des Dialogs (gemessen über „aktiver Befehl“)

Alle Konstruktionsbefehle öffnen **denselben Dialog** mit zwei Auswahllisten oben. Das entspricht der Spec (5.1).

| Feld | Art | Einträge (deutsch, wie in Fusion) |
|---|---|---|
| Typ | Auswahlliste | Ebene, Achse, Punkt |
| Methode (bei Typ Ebene) | Auswahlliste | Versatz, An Winkel, Tangente, Mittelfläche, Lotrechte Ebene, Durch zwei Kanten, Durch drei Punkte, Entlang Pfad |

Reihenfolge der Methoden-Liste = Reihenfolge der Spec (5.2), nur die Namen weichen ab (Abschnitt 4).
Gemessen bei Methode „Versatz“: Felder in dieser Reihenfolge: Typ, Methode, Auswahl „Ebene“, Auswahlliste „Größe“ mit den Einträgen **Abstand / Auf Objekt**. Das ist die „Ausdehnung“ der Spec (Abstand / Bis Objekt): Fusion nennt das Feld in der deutschen Oberfläche **„Größe“**.
Das Feld „Standard / Erweitert“ (Anzeigegröße) war in der Feldliste des Befehls nicht zu sehen (vermutlich ein eigenes Element, das die Abfrage nicht liefert). In der API heißt es `isExtended` und gibt es für **Ebenen und Achsen** (Eigenschaft von `ConstructionPlaneInput` und `ConstructionAxisInput`, bei Achsen als Vorschau-Funktion gekennzeichnet). Damit ist die Spec-Annahme „Größe Standard/Erweitert für alle Ebenen“ bestätigt, und **Achsen haben es auch** (5.4: „Größe“ bei Achsen übernehmen, nicht entfallen lassen).
Gemessen in Task 1b (Fusion 2707.1.23) bei Methode „Lotrechte Ebene“ (Dialog ohne Auswahl): Typ, Methode, Auswahl **„Fläche“**, Auswahlliste **„Ebenenrichtung“ (U / V)**, Auswahlliste **„Größe“ (Abstand / Auf Objekt)**. Ein Zahlenfeld zeigt der Dialog erst nach der Auswahl (nicht gemessen). Hinweistext: Ebene lotrecht zu einer Ebene oder Fläche; „optional einen Punkt oder eine Fläche“ zur Feinlage. Die API (`setByPerpendicularToPlane`) bestätigt: Basis = ebene Fläche, Zylinder-/Kegel-/Torusfläche, Konstruktionsebene, Profil oder Skizze; Abstand; optionales Bezugsobjekt (Ecke, Konstruktionspunkt, Skizzenpunkt, ebene Fläche, Konstruktionsebene); U oder V.
Weitere Befehle laut Befehlsliste: `FusionDragWorkPlaneExtentCommand` „Arbeitsebenengrenze ziehen“ und `FusionDragWorkAxisExtentCommand` „Grenze der Arbeitsachse ziehen“ (die Anzeigegröße lässt sich in Fusion auch ziehen; nicht Teil von E1).
Nicht gemessen: Felder und „Größe“-Einträge der übrigen 6 Ebenenmethoden und aller Achsenmethoden; ob sich Typ oder Methode beim Bearbeiten ändern lässt (Bearbeiten-Befehle heißen in Fusion je Methode eigen, z. B. „Konstruktionsebene bearbeiten“ / „Konstruktionsachse bearbeiten“, siehe 4; ihr Dialog wurde nicht geöffnet).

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

STOP-Regel: Es wurde **keine** zusätzliche Methode und **kein** neuer Ausdehnungs-Typ mit eigener Rechnung gefunden. (Stand Task 1; Task 1b hat Spec 5.3 nur in der Rechnung der lotrechten Ebene angepasst, siehe 7.6.)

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

Folge für „Senkrechte Ebene“ (Spec 5.3, Richtung U/V): Gilt U/V im Dialog als die API-Richtungen `uDirection`/`vDirection`, dann muss der Bau auf XZ **U = y-Achse des Rahmens, V = x-Achse** nehmen (nur dort vertauscht). **Gemessen in Task 1b (6.1):** Die API-Wahl „U“ (`useUDirection = true`, im Dialog „Ebenenrichtung U“) nimmt genau `uDirection` der Basis, auf XZ also Z: die lotrechte Ebene auf XZ mit U hat die Normale (0, 0, 1). Der Bau nimmt auf XZ also U = y-Achse unseres Rahmens, V = x-Achse. Ob die Dialogbeschriftung U wirklich `useUDirection = true` ist, wurde nicht im Dialog nachgeprüft (Fusion stürzte beim Öffnen des Bearbeiten-Dialogs ab); der Name des API-Arguments und die Reihenfolge U/V im Dialog sprechen dafür.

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
- Lotrechte Ebene: **Abstand / Auf Objekt** (gemessen in Task 1b; wie Spec „Abstand / Bis Objekt“), dazu „Ebenenrichtung U / V“.
- Alle anderen Methoden (An Winkel, Tangente, Mittelfläche, Zwei Kanten, Drei Punkte, Entlang Pfad) und alle Achsenmethoden: **nicht gemessen**. Aus der API ist ableitbar: „Entlang Pfad“ hat Position oder Auf Objekt (`setByPath`, `setByPathToObject`); alle anderen Methoden haben in der API nur eine Fassung, also vermutlich keine Auswahl.
- Das Feld „Größe“ aus 1 ist **nicht** die Anzeigegröße „Standard/Erweitert“ (diese ist `isExtended`).

## 6. Vergleichsfälle (Step 2): in Task 1b gemessen (6.1), außer Standardgröße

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

(Der API-Ursprung einer Fläche hängt von der Fläche ab: mal eine Ecke, mal die Mitte (z = 20 und z = 0: Mitte). Er ist nicht als Bezugspunkt zu nehmen.)

**Regel für Körperflächen:** `normal`, `uDirection`, `vDirection` der API sind der **Parameter-Rahmen der Fläche**, nicht die Außennormale (z. B. Fläche z = 0: Normale +Z, obwohl außen −Z). U/V der lotrechten Ebene folgen diesem Parameter-Rahmen. Als Basis gemessen sind nur die Fläche z = 20 (dort fallen Parameter-Normale und Außennormale zusammen) und die Grundebenen; alle anderen Flächen sind **nicht gemessen**.

### 6.1 Nachmessung (Task 1b, Fusion 2707.1.23, neues Dokument, über die API)

Testkörper neu gebaut und geprüft (Begrenzungsquader): Quader (0, 0, 0)–(40, 30, 20), Zylinder (70, −10, 0)–(90, 10, 30), Achse +Z durch (80, 0, 0). Ebenen per `constructionPlanes.createInput()` + `setBy…`, abgelesen `geometry.origin / normal / uDirection / vDirection`. Alle Ebenen gesund (`healthState` 0). Werte in mm, gerundet auf 1e-6 (gemessen mit 6 Nachkommastellen; „−0“ als 0 geschrieben). Pfad-Skizze auf XY: Linie L1 (0, 0, 0)→(30, 40, 0), Linie L2 (30, 40, 0)→(60, 40, 0), Kette L1+L2 Länge 80.

| Fall | Ursprung | Normale | U (x-Achse) | V |
|---|---|---|---|---|
| Lotrecht, Fläche z=20, Richtung U, Abstand 5 | (25, 15, 20) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| Lotrecht, Fläche z=20, Richtung V, Abstand 5 | (20, 20, 20) | (0, 1, 0) | (0, 0, 1) | (1, 0, 0) |
| Lotrecht, Fläche z=20, U bzw. V, Abstand 0 | (20, 15, 20) | U: (1, 0, 0); V: (0, 1, 0) | (0, 0, 1) | U: (0, −1, 0); V: (1, 0, 0) |
| Lotrecht auf XY, U, Abstand 5 | (5, 0, 0) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| Lotrecht auf XY, V, Abstand 5 | (0, 5, 0) | (0, 1, 0) | (0, 0, 1) | (1, 0, 0) |
| Lotrecht auf XZ, U, Abstand 5 | (0, 0, 5) | (0, 0, 1) | (0, 1, 0) | (−1, 0, 0) |
| Lotrecht auf XZ, V, Abstand 5 | (5, 0, 0) | (1, 0, 0) | (0, 1, 0) | (0, 0, 1) |
| Lotrecht auf YZ, U, Abstand 5 | (0, 5, 0) | (0, 1, 0) | (1, 0, 0) | (0, 0, −1) |
| Lotrecht auf YZ, V, Abstand 5 | (0, 0, 5) | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |
| Lotrecht, Zylindermantel, U, Abstand 0 | (80, 10, 15) | (−1, 0, 0) | (0, 1, 0) | (0, 0, −1) |
| Lotrecht, Zylindermantel, V, Abstand 0 | (80, 10, 15) | (0, 0, 1) | (0, 1, 0) | (−1, 0, 0) |
| Lotrecht, Zylindermantel, U, Abstand 5 | (75.205745, 8.775826, 15) | (−0.877583, −0.479426, 0) | (−0.479426, 0.877583, 0) | (0, 0, −1) |
| Lotrecht, Zylindermantel, V, Abstand 5 | (80, 10, 20) | (0, 0, 1) | (0, 1, 0) | (−1, 0, 0) |
| Zwei Kanten parallel: K1 (0,0,0)→(40,0,0), K2 (40,30,20)→(0,30,20) | (0, 0, 0) | (0, 0.554700, −0.832050) | (−1, 0, 0) | (0, 0.832050, 0.554700) |
| Zwei Kanten parallel, Reihenfolge getauscht | (40, 30, 20) | (0, 0.554700, −0.832050) | (−1, 0, 0) | (0, 0.832050, 0.554700) |
| Zwei Kanten schneidend: K1 (0,0,20)→(40,0,20), K2 (0,30,20)→(0,0,20) | (0, 0, 20) | (0, 0, −1) | (−1, 0, 0) | (0, 1, 0) |
| Zwei Kanten schneidend, Reihenfolge getauscht | (0, 0, 20) | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |
| Zwei Kanten schneidend: K1 (40,0,0)→(40,0,20), K2 (40,0,0)→(40,30,0) | (40, 0, 0) | (−1, 0, 0) | (0, −1, 0) | (0, 0, 1) |
| Entlang Pfad L1 allein, proportional 0,25 | (7.5, 10, 0) | (0.6, 0.8, 0) | (0, 0, 1) | (0.8, −0.6, 0) |
| Entlang Pfad L1 allein, absolut 10 | (6, 8, 0) | (0.6, 0.8, 0) | (0, 0, 1) | (0.8, −0.6, 0) |
| Entlang Pfad Kette, proportional 0,5 | (24, 32, 0) | (0.6, 0.8, 0) | (0, 0, 1) | (0.8, −0.6, 0) |
| Entlang Pfad Kette, absolut 60 | (40, 40, 0) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| Entlang Pfad Kette, absolut 100 (über das Ende, Länge 80) | (80, 40, 0) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| Entlang Pfad Kette, Bis Objekt Skizzenpunkt (45, 40, 0), Versatz 0 | (45, 40, 0) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| dto., Versatz +5 | (50, 40, 0) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| dto., Versatz −5 | (40, 40, 0) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| Entlang Pfad Kette, Bis Objekt Skizzenpunkt (45, 50, 0) (neben dem Pfad), Versatz 0 | (45, 40, 0) | (1, 0, 0) | (0, 0, 1) | (0, −1, 0) |
| Entlang Pfad Körperkante (40,0,0)→(40,0,20), proportional 0,25 | (40, 0, 5) | (0, 0, 1) | (0, −1, 0) | (1, 0, 0) |
| Versatz, Fläche z=20, Abstand 5 | (20, 15, 25) | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |
| Versatz, XY, Abstand 5 | (0, 0, 5) | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |
| Versatz, XZ, Abstand 5 | (0, 5, 0) | (0, 1, 0) | (0, 0, 1) | (1, 0, 0) |
| Versatz Bis Objekt: Fläche z=20 durch Skizzenpunkt (45, 50, 0) | (20, 15, 0) | (0, 0, 1) | (1, 0, 0) | (0, 1, 0) |
| Versatz Bis Objekt: Fläche x=40 durch Skizzenpunkt (45, 50, 0) | (45, 15, 10) | (1, 0, 0) | (0, 1, 0) | (0, 0, 1) |
| Versatz Bis Objekt: XZ durch Ecke (40, 30, 20) | (0, 30, 0) | (0, 1, 0) | (0, 0, 1) | (1, 0, 0) |
| Größe „Standard“ der Ebene (Kantenlänge) | nicht gemessen (Fusion vorher abgestürzt) | | | |

Was daraus folgt (Regeln, an allen Fällen oben geprüft):

- **Lotrechte Ebene, ebene Basis:** „Ebenenrichtung U“ heißt: die neue Ebene steht **senkrecht auf U** (Normale = U der Basis), sie enthält V und die Basisnormale; der Abstand verschiebt sie **entlang U**. Bei „V“ entsprechend Normale = V, Abstand entlang V. Ausgangspunkt (Abstand 0) ist bei Flächen die Flächenmitte (Fläche z=20: (20, 15, 20) = Schwerpunkt), bei Grundebenen der Ursprung. Rahmen der neuen Ebene: U' = Basisnormale, V' = N × U'. U und V der Basis sind die API-Richtungen `uDirection`/`vDirection` (XZ: U = Z, V = X; Fläche z=20: U = X, V = Y). **Das widerspricht der bisherigen Spec-Rechnung 5.3** („enthält … die gewählte Richtung U bzw. V … liegt im Abstand entlang der anderen Richtung“); die Spec ist angepasst.
- **Lotrechte Ebene, gekrümmte Basis (Zylinder):** Auch hier gibt es U und V. U: Ebene enthält Achse und Flächennormale (Axialschnitt), der Abstand wirkt als **Bogenlänge um die Achse** (5 mm bei r = 10 → 0,5 rad). V: Ebene senkrecht zur Achse (Querschnitt), Abstand entlang der Achse. Ohne Bezugsobjekt liegt die Stelle bei (80, 10, 15): Mitte des Flächen-Parameterbereichs (Winkel 90°, halbe Höhe); in der Oberfläche wählt man die Stelle per Klick bzw. über „Auf Objekt“.
- **Zwei Kanten:** Ursprung: parallel = Anfangspunkt der ersten Kante; schneidend = Schnittpunkt (in allen drei schneidenden Fällen; im Fall „getauscht“ ist der Anfang von K1 (0, 30, 20), der Ursprung aber (0, 0, 20)). Schneidend: Normale = Richtung K1 × Richtung K2 (Richtungen Anfang→Ende). Parallel: Normale = w × Richtung K1, w = Einheitsvektor vom Anfang K1 senkrecht zur zweiten Kante (Fall 1: w = (0, 0.832050, 0.554700), Fall 2: w = (0, −0.832050, −0.554700)); beide Reihenfolgen ergeben so dieselbe Normale, wie gemessen. U/V sind in allen Fällen genau Fusions Vorgaberahmen `Plane.create(origin, normal)` (geprüft für alle fünf Normalen).
- **Entlang Pfad:** Normale = Tangente in Laufrichtung; Proportional bezieht sich auf die Kettenlänge; **Absolut über das Ende hinaus wird gerade verlängert** (100 auf Länge 80 → (80, 40, 0)), entgegen der API-Hilfe („clamped“) und wie in der Spec. Auf Objekt: nächster Punkt des Pfades zum Objekt, Versatz vorzeichenbehaftet entlang der Laufrichtung; gemessen nur auf einer Kette gerader Linien (Bögen und Splines nicht gemessen). Rahmen bei Skizzenpfad: U = Skizzennormale (0, 0, 1), V = N × U; bei Körperkante (Normale +Z): U = (0, −1, 0), V = (1, 0, 0). PlanoraCAD nimmt als Regel: U = Außennormale der angrenzenden Fläche, die die Kante in Pfadrichtung durchläuft, V = N × U (nur an dieser einen Kante gemessen).
- **Versatz / Auf Objekt:** Ebene parallel zur Basis durch den Punkt; Ursprung = Basisursprung (Grundebene) bzw. Flächenmitte, entlang der Normalen in den Punkt geschoben; Normale und Rahmen wie die Basis (Fläche: Parameter-Rahmen der API). Diese Ursprungsregel ist nur an drei Fällen gezeigt (Fläche z = 20, Fläche x = 40, XZ); andere Flächen und Konstruktionsebenen sind nicht gemessen.

## 7. Folgerungen für Spec und Plan

1. Fusion hat tatsächlich einen gemeinsamen Dialog mit Typ- und Methodenliste (bestätigt Spec 5.1).
2. Die Ausdehnung heißt in der deutschen Fusion „Größe“ (Abstand / Auf Objekt); die Anzeigegröße „Standard/Erweitert“ gilt auch für **Achsen**.
3. „Senkrechte Ebene“ heißt in der deutschen Fusion „Lotrechte Ebene“.
4. U/V auf der XZ-Ebene: Fusion u = Z, v = X (nicht wie unser x = X, y = Z).
5. Keine weitere Methode und kein neuer Ausdehnungs-Typ gefunden (STOP-Regel nicht ausgelöst).
6. Task 1b: Spec 5.3 angepasst, nur wo gemessen: Rechnung der lotrechten Ebene (Normale = gewählte Richtung U/V, Abstand entlang dieser Richtung, Ausgangspunkt Flächenmitte bzw. Ursprung) und U/V auch auf gekrümmter Basis (U = Axialschnitt mit Abstand als Bogenlänge, V = Querschnitt mit Abstand entlang der Achse); Feldname „Ebenenrichtung“. Alles Übrige der Spec bleibt.

## 8. Nachzuholen (neue Fusion-Sitzung, neues Dokument, nie speichern)

- Skript-Gerüst: `app.documents.add(FusionDesignDocumentType)`; Quader und Zylinder wie in Abschnitt 6; Ebenen per `rootComponent.constructionPlanes.createInput()` und `setByPerpendicularToPlane` / `setByTwoEdges` / `setByPath` / `setByPathToObject` / `setByOffsetThroughPoint`; ablesen `plane.geometry.origin / normal / uDirection`; Außennormale der Körperflächen mit `face.evaluator.getNormalAtPoint`.
- Den Dialog der anderen Methoden öffnen: ein Skript ruft `ui.commandDefinitions.itemById('<Id>').execute()` (z. B. `ConstructionPlaneAlongPathCommand`, `ConstructionPlanePerpendicularToPlaneCommand`), dann liefert die Lese-Abfrage „aktiver Befehl“ die Felder. Hinweis: **Das Beenden (`terminateActiveCommand`) und sofortige Neustarten in einem Skript hat Fusion zum Absturz gebracht**; Befehle nacheinander in getrennten Aufrufen beenden und starten.
- **Zweiter Absturz (Task 1b, Fusion 2707.1.23):** Vorher liefen 11 Skripte gut (Dokument anlegen, Körper, alle Ebenen über die API, Befehlsliste lesen; `ConstructionPlanePerpendicularToPlaneCommand` per `execute()` öffnen, Felder lesen, in **eigenem** Lese-Skript `terminateActiveCommand()`, danach war wieder „Auswählen“ aktiv). Der Absturz kam beim nächsten, normalen Skript: `ui.activeSelections.clear()`, `ui.activeSelections.add(<Ebene perpTop_U>)`, dann `ui.commandDefinitions.itemById('FusionDcEditConstructionPlanePerpendicularToPlaneCommand').execute()` → Zeitüberschreitung, Fusion beendet. Das Testdokument („Unbenannt“, zweites Dokument) ging ungespeichert verloren; das Dokument des Nutzers wurde nicht angefasst. **Folge: Bearbeiten-Befehle nie per Skript starten, auch nicht mit Vorauswahl; Dialogfelder nur noch von Hand (Dennis) oder per Bildschirmsteuerung ablesen.**
- Zu klären: Typ-Wechsel beim Bearbeiten, Felder je Methode, englische Namen (Fusion mit englischer Oberfläche), „Größe“ je Methode, Achsen-„Größe“/„Ausdehnung“, Standardkantenlänge einer Ebene, Wirkung des Versatzes.

## E2: Punkte (Task 1 von TP 7 E2, 2026-12-20)

**Stand: nichts gemessen.** Beim Start von Task 1 antwortete die Fusion-Anbindung schon beim ersten Skript mit „Server \"Autodesk Fusion\" unavailable“ (Fusion lief nicht oder die Anbindung war getrennt). Nach der Regel dieses Auftrags wurde **nicht** erneut versucht und nichts neu gestartet (siehe Abschnitt 8 zur Absturzgeschichte). Alles unten ist deshalb **nach der Fusion-Hilfe und der API-Beschreibung, aus dem Gedächtnis, und gerechnet, nicht gemessen**. Es gibt keinen Messwert. Die Fälle in E2.3 sind die Erwartung aus der Geometrie; sie müssen in einer späteren Fusion-Sitzung nachgemessen werden (Skript siehe E2.4).

### E2.1 Namen der sechs Punkt-Befehle

| Methode | Deutsch (Fusion, Befehlsliste aus Abschnitt 4) | Englisch (Fusion-Hilfe, ungeprüft) |
|---|---|---|
| An Scheitelpunkt | Punkt an Scheitelpunkt | Point at Vertex |
| Durch drei Ebenen | Punkt durch drei Ebenen | Point Through Three Planes |
| Kante und Ebene | Punkt an Kante und Ebene | Point at Edge and Plane |
| Durch zwei Kanten | Punkt durch zwei Kanten | Point Through Two Edges |
| Entlang Pfad | Punkt entlang Pfad | Point Along Path |
| Mitte von Kreis/Kugel/Torus | Punkt in der Mitte des Kreises/der Kugel/des Torus | Point at Center of Circle/Sphere/Torus |

- Die deutschen Namen stammen aus der in Abschnitt 4 gemessenen Befehlsliste. Tooltips und Befehls-IDs (`ConstructionPoint…`) wurden **nicht** gelesen. Nachzuholen.
- Die englischen Namen sind aus der Hilfe, nicht an einer englischen Oberfläche gesehen.
- Das Menü heißt in Fusion „Konstruieren > Punkt …“ (englisch „Construct“). Ein Punkt heißt im Baum „Punkt1“, „Punkt2“ … (englisch „Point1“ …).

### E2.2 API und Methoden (Fusion-Hilfe, ungeprüft)

`rootComponent.constructionPoints.createInput()` liefert ein `ConstructionPointInput` mit **fünf** Methoden: `setByPoint`, `setByTwoEdges`, `setByThreePlanes`, `setByCenter`, `setByEdgePlane`. Ein `setByPath` oder Ähnliches für Punkte **gibt es nach der Hilfe nicht** (anders als bei Ebenen). „Punkt entlang Pfad“ ist also nur über die Oberfläche da; seine Rechnung muss aus Fusions Bedienung und dem Verhalten der Ebene „Entlang Pfad“ (Abschnitt 6.1: proportional über die Kettenlänge, absolut über das Ende hinaus gerade verlängert) abgeleitet und von Hand (Dennis) abgeglichen werden.

Eingaben nach der API-Beschreibung:
- `setByPoint(point)`: `point` ist ein `Base`: Scheitelpunkt (`BRepVertex`), Skizzenpunkt (`SketchPoint`) oder Konstruktionspunkt (`ConstructionPoint`). Kanten- oder Flächenmitten werden **nicht** genannt.
- `setByTwoEdges(edgeOne, edgeTwo)`: zwei gerade Kanten oder Skizzenlinien; der Punkt liegt dort, wo sie sich schneiden.
- `setByThreePlanes(planeOne, planeTwo, planeThree)`: Flächen oder Konstruktionsebenen.
- `setByCenter(circularEntity)`: Kreis-, Bogen-, Ellipsen-Kante, Skizzenkreis, Kugel- oder Torusfläche.
- `setByEdgePlane(edge, plane)`: gerade Kante und Ebene/Fläche.

### E2.3 Testfälle für Task 2 (alle **gerechnet**, nicht gemessen; mm)

Testkörper wie in Abschnitt 6.1: **Quader** von (0,0,0) bis (40,30,20); **Zylinder** Radius 10, Achse +Z durch (80,0,0), Höhe 30 (Grundkreis z=0, Deckelkreis z=30). Skizze auf XY mit Kreis um (80,0,0), Radius 10, und Skizzenpunkt (10,10,0).

| Nr. | Methode | Eingabe | Erwartete Lage | Status |
|---|---|---|---|---|
| P1 | An Scheitelpunkt | Ecke (40,30,20) des Quaders | (40, 30, 20) | gerechnet |
| P2 | An Scheitelpunkt | Skizzenpunkt (10,10,0) | (10, 10, 0) | gerechnet |
| P3 | An Scheitelpunkt | Konstruktionspunkt aus P1 | (40, 30, 20) | gerechnet |
| P4 | Durch zwei Kanten | Quaderkante (0,0,0)–(40,0,0) und Kante (0,0,0)–(0,30,0) | (0, 0, 0) | gerechnet |
| P5 | Durch zwei Kanten, **windschief** | Kante (0,0,0)–(40,0,0) und Kante (0,30,0)–(0,30,20) (Abstand 30, kreuzen sich nicht) | **offen**: Fehler oder Mitte des kürzesten Abstands (0, 15, 0) | nicht messbar |
| P6 | Durch drei Ebenen | Quaderflächen x=40, y=30, z=20 | (40, 30, 20) | gerechnet |
| P7 | Durch drei Ebenen | Grundebenen YZ, XZ, XY | (0, 0, 0) | gerechnet |
| P8 | Mitte von Kreis | Deckelkreis des Zylinders | (80, 0, 30) | gerechnet |
| P9 | Mitte von Kreis | Grundkreis des Zylinders | (80, 0, 0) | gerechnet |
| P10 | Mitte von Kreis | Skizzenkreis um (80,0,0) | (80, 0, 0) | gerechnet |
| P11 | Mitte der Kugel / des Torus | Kugel- oder Torusfläche | Kugelmittelpunkt bzw. Mittelpunkt des Torus (Mittelkreis-Mitte) | Körper noch nicht gebaut, nicht gemessen |
| P12 | Kante und Ebene | Kante (0,0,0)–(40,0,0), Ebene x=20 (Quaderschnitt, innerhalb) | (20, 0, 0) | gerechnet |
| P13 | Kante und Ebene, **außerhalb** | dieselbe Kante, Ebene x=60 | **offen**: (60, 0, 0) falls Fusion die Kante verlängert, sonst Fehler | nicht messbar |
| P14 | Kante und Ebene, parallel | Kante (0,0,0)–(40,0,0), Ebene y=10 | kein Schnitt: Fehler erwartet | nicht messbar |
| P15 | Entlang Pfad | Pfad aus 6.1 (L1 (0,0,0)→(30,40,0), L2 (30,40,0)→(60,40,0), Länge 80) | Annahme nach der Ebene „Entlang Pfad“: proportional 0,5 → Kettenlänge 40 liegt noch auf L1 (L1 ist 50 lang) = (24, 32, 0), der Knick (30, 40, 0) liegt bei 50; absolut 100 → (80, 40, 0) | nicht messbar (keine API) |

### E2.5 Nachmessung (2026-12-21, Fusion-API, neues ungespeichertes Dokument)

Gemessen mit `constructionPoints.createInput()` an Quader 40×30×20 im Ursprung, Zylinder r 10 h 30 um (80, 0), Skizzenpunkt (10, 10, 0), Kugel r 10 um (150, 0, 50), Torus (Achse x = 150, Rohrmitte x = 170, Rohr r 5):

| Fall | Fusion | PlanoraCAD |
|---|---|---|
| P1 | (40, 30, 20) | gleich |
| P2 | (10, 10, 0) | gleich |
| P3 | (40, 30, 20) | gleich |
| P4 | (0, 0, 0) | gleich |
| P5 windschief | Fehler „Linien schneiden sich nicht“ | Fehler, gleich |
| P6 | (40, 30, 20) | gleich |
| P7 | (0, 0, 0) | gleich |
| P8 | (80, 0, 30) | gleich |
| P9 | (80, 0, 0) | gleich |
| P10 | (80, 0, 0) | gleich |
| P11 Kugel | (150, 0, 50) = Kugelmitte | gleich |
| P11 Torus | (150, 0, 50) = Mitte auf der Achse | gleich |
| P12 | (20, 0, 0) | gleich |
| P13 außerhalb | (60, 0, 0): Fusion verlängert die Kante | gleich (unendliche Gerade) |
| P14 parallel | Fehler „ausgewählte Fläche und Linie sind parallel“ | Fehler, gleich |

Damit sind die Entscheidungen 2 und 3 aus E2.4 bestätigt. P15 (Entlang Pfad) hat keine API und bleibt für den Abgleich von Hand offen. Ebenfalls nicht über die API messbar: Wer an gleicher Stelle gewinnt, Konstruktionspunkt oder Körperecke (PlanoraCAD wählt seit dem Handtest 2026-12-21 den Punkt).

### E2.4 Entscheidungen für spätere Tasks (aus der Hilfe, mit Vorbehalt)

1. **`setByPoint` nimmt nur Ecke, Skizzenpunkt und Konstruktionspunkt.** E2 baut diese drei. Die Fangpunkte (Kanten- und Flächenmitten) gehören zum UCS und kommen in E3; Spec 6 und `offene-punkte.md` sind angepasst. Wenn eine spätere Messung zeigt, dass die Oberfläche (nicht die API) mehr annimmt, wird das nachgezogen.
2. **Windschiefe Kanten** (P5): offen. Vorläufige Lösung in PlanoraCAD: Mitte des kürzesten Abstands **nicht** annehmen, sondern **Fehler/Warnung am Feature** („Kanten schneiden sich nicht“), bis Fusion gemessen ist. Das ist die vorsichtige Wahl: ein Fehler lässt sich später lockern.
3. **Kante-Ebene außerhalb der Kante** (P13): offen. Spec 6 sagt „auch in Verlängerung“; das gilt nur vorläufig. Die Rechnung nimmt die unendliche Gerade, das lässt sich auf die Kante begrenzen.
4. **Entlang Pfad** (P15): keine API. Rechnung von Hand abgleichen: Proportional 0…1 über die Kettenlänge, Physisch als Abstand, über das Ende gerade verlängert (wie bei der Ebene, 6.1).
5. **Gemessen wurde nichts**: Skript-Gerüst für die nächste Sitzung (neues, ungespeichertes Dokument; Körper wie oben; `constructionPoints.createInput()`; `setBy…`; `add(input)`; ablesen `point.geometry` (cm, mal 10 für mm); Außennormalen nicht nötig). Windschief und außerhalb in `try/except` ausgeben, damit Fehlertext sichtbar wird (nur für diese Messung; Fehler nicht verschlucken). Nie `execute()` auf Befehle, nie `terminateActiveCommand()`.

## E3: Benutzerkoordinatensystem und Ebenennamen (gemessen 2026-12-21)

Fusion 2707.1.23, neue ungespeicherte Dokumente, nur über die API (`userCoordinateSystems`, Vorschau-Schnittstelle) und lesend über `commandDefinitions`. Längen in mm. Quader 40×30×20 im Ursprung.

### E3.1 Namen

| Deutsch (Oberfläche) | Englisch (Hilfe) |
|---|---|
| Benutzerkoordinatensystem (BKS) | User Coordinate System (UCS) |
| Benutzerkoordinatensystem (BKS) bearbeiten | – |
| Feature „Benutzerkoordinatensystem1“ | nicht gemessen |
| Kinder: O, X, Y, Z, XY, XZ, YZ (nicht umbenennbar) | gleich |

Felder laut Hilfe: Fangpunkt; X-, Y-, Z-Winkel; Versatz X, Y, Z; optional Z-Achse und X-Achse (Kante oder Fläche). Die Hilfe nennt keinen Schalter zum Umkehren. Im Menü „Konstruieren“ ist der Befehl der erste Eintrag, danach ein Trenner, dann „Ebene versetzen“.

„Objektsichtbarkeit“ (Reihenfolge, alle an): Alle Arbeitselemente | Ursprungsebenen, Namen der Ursprungsebenen, Ursprungsachsen, Ursprungspunkte, Konstruktionsebenen, Namen der Konstruktionsebenen, Konstruktionsachsen, Konstruktionspunkte, Skizzen, Benutzerkoordinatensysteme, Gelenkursprünge, Gelenkursprungsachsen, Gelenke. Ort laut Hilfe: Navigationsleiste → Anzeigeeinstellungen. Umbenennen einer Ebene ändert auch die Beschriftung.

Umsetzung (Task 9): Das Menü steht in der Navigationsleiste unter „Anzeigeeinstellungen“ als drittes Untermenü nach „Darstellungsstil“ und „Kamera“. Es fehlen die Einträge ohne Objekte in PlanoraCAD (Ursprungsachsen, Ursprungspunkte, Gelenkursprünge, Gelenkursprungsachsen, Gelenke). Die Schalter gelten als Programmeinstellung; Lage der Namen und Zuordnung der BKS-Kinder sind eigene Festlegungen (nicht gemessen, E3.6). Begründung und Regeln in `offene-punkte.md`, TP 7 E3, Task 9.

### E3.2 Grundlage der Ausrichtung

`h(z, X, Z)` = X-Richtung zu gegebener Z-Richtung `z` und Bezugssystem mit den Achsen `X`, `Z`:
- `z` parallel zu `X`: `Z`
- `z` senkrecht zu `X`: `X`
- sonst: **minus** die normierte Projektion von `X` in die Ebene senkrecht zu `z`

`Y = z × x`. Jeder der folgenden Fälle passt dazu.

| Nr. | Fangpunkt | O | X | Y | Z |
|---|---|---|---|---|---|
| U1 | Ecke (40,30,20), Skizzenpunkt, Konstruktionspunkt | Punkt | 1,0,0 | 0,1,0 | 0,0,1 |
| U2 | Kante (40,30,0)→(0,30,0), Mitte | 20,30,0 | 0,0,1 | 0,1,0 | −1,0,0 |
| U3 | Kante (40,0,0)→(40,30,0), Mitte | 40,15,0 | 1,0,0 | 0,0,−1 | 0,1,0 |
| U4 | Linie Richtung (1,1,0) | Anfang | −0,7071; 0,7071; 0 | 0,0,1 | 0,7071; 0,7071; 0 |
| U5 | Linie Richtung (1,2,3) | Anfang | −0,9636; 0,1482; 0,2224 | 0; −0,8321; 0,5547 | 0,2673; 0,5345; 0,8018 |
| U6 | Linie Richtung (0,1,1) | Anfang | 1,0,0 | 0; 0,7071; −0,7071 | 0; 0,7071; 0,7071 |
| U7 | Linie Richtung (1,0,1) | Anfang | −0,7071; 0; 0,7071 | 0,−1,0 | 0,7071; 0; 0,7071 |
| U8 | Fläche +X, Mitte | 40,15,10 | 0,0,1 | 0,−1,0 | 1,0,0 |
| U9 | Fläche −Z, Mitte | 20,15,0 | 1,0,0 | 0,−1,0 | 0,0,−1 |
| U10 | Deckfläche + Kante (40,0,20)→(40,30,20), Mitte | 40,15,20 | 0,1,0 | −1,0,0 | 0,0,1 |
| U11 | Fläche −X + Kante (0,30,20)→(0,0,20), Mitte | 0,15,20 | 0,−1,0 | 0,0,1 | −1,0,0 |
| U12 | Kreiskante, Skizzenkreis, Profil: Mitte | Mittelpunkt | 1,0,0 | 0,1,0 | 0,0,1 |
| U13 | Skizzenbogen: Anfang, Mitte, Ende | Kurvenpunkt | 1,0,0 | 0,1,0 | 0,0,1 (Bogennormale) |
| U14 | Zylinder: Anfang, Mitte, Ende | auf der Achse | 1,0,0 | 0,1,0 | 0,0,1 (Achse) |
| U15 | Kugel, Torus | Mittelpunkt | 1,0,0 | 0,1,0 | 0,0,1 |
| U16 | Endfläche einer doppelt geneigten Extrusion, Mitte (Skizzenebene durch die Welt-Gerade (2,1,0), 50° geneigt, Normale 0,3426; −0,6852; 0,6428; L 20° gedreht, 10 mm) | 7,915; 7,422; 19,251 | −0,9395; −0,2498; 0,2344 | 0; −0,6842; −0,7293 | 0,3426; −0,6852; 0,6428 |

- Bei Kanten ist Z die Kantenrichtung, bei Flächen die Außennormale. Bei „Fläche + Kante“ ist X die Kantenrichtung (nicht der Umlaufsinn der Fläche).
- **Mitte einer Fläche oder eines Profils** ist die Mitte des Begrenzungsrechtecks, nicht der Schwerpunkt (die API-Doku sagt es anders). L-Fläche mit den Ecken (0,0), (40,0), (40,10), (10,10), (10,30), (0,30): Ursprung (20,15), Schwerpunkt wäre (15,10). Profil ebenso. Platte 40×30 mit Loch: (20,15) ab ihrer Ecke. Profil: Rechteck in den Achsen der Skizze (dasselbe L um 30° gedreht: (9,8205; 15,4904)); im Fall U16 liegt die Mitte des Profils bei (7,678; 15,198; 12,108). Fläche: Fusion nimmt den Parameterbereich der Fläche. Bei Endflächen entspricht das dem Rechteck mit u = Welt-Y in die Fläche projiziert und normiert (bei Normale parallel zu Welt-Y: Welt-X) und v = n × u, aus den Kleinst- und Größtwerten der Umrisspunkte (9 doppelt geneigte Fälle gemessen); Startflächen folgen den Achsen der Skizze. PlanoraCAD nimmt überall die Regel der Endfläche (Abweichung bei Startflächen schräger Skizzen).
- **Schräge Fläche** mit Normale (−0,6; 0,8; 0): X −0,8; −0,6; 0 · Y 0,0,1. Mit Kante (140,30,0)→(100,0,0): X −0,8; −0,6; 0 (Kantenrichtung, ohne Minus).
- Zylinder mit Achse (0,0,−1) (nach unten extrudiert): X 1,0,0 · Y 0,−1,0 · Z 0,0,−1. „Anfang“ und „Ende“ hängen von der Baurichtung ab.
- Für einen offenen Bogen lehnt Fusion den Mittelpunkt ab.
- `globalOrientParameterOne/Two` änderten bei Zylinder, Kugel und Torus nichts.
- Konstruktionsebene und -achse nimmt die API nicht als Fangpunkt an.

### E3.3 Achsausrichtung

Grundsystem ist das des Fangpunkts, nicht die Welt.

| Nr. | Eingabe | X | Y | Z |
|---|---|---|---|---|
| U20 | Ecke, Z = Kante +y | 1,0,0 | 0,0,−1 | 0,1,0 |
| U21 | Ecke, Z = Linie (1,2,3) | wie U5 | wie U5 | wie U5 |
| U22 | Kante −x (U2), Z = Kante +y | 0,0,1 | 1,0,0 | 0,1,0 |
| U23 | Ecke, X = Kante −x | −1,0,0 | 0,−1,0 | 0,0,1 |
| U24 | Ecke, X = Kante +z | 0,0,1 | 0,−1,0 | 1,0,0 |
| U25 | Ecke, X = Linie (1,2,3) | 0,2673; 0,5345; 0,8018 | 0,8944; −0,4472; 0 | 0,3586; 0,7171; −0,5976 |
| U26 | Z = Kante +y, X = Kante −x | −1,0,0 | 0,0,1 | 0,1,0 |
| U27 | Z = Kante +y, X = Linie (1,2,3) | −0,3162; 0; −0,9487 | −0,9487; 0; 0,3162 | 0,1,0 |
| U28 | Z = Kante +y, X = Kante +y | 1,0,0 | 0,0,−1 | 0,1,0 |

- Nur Z: `x = h(z, X, Z)`. Nur X: `z = h(x, Z, X)` (dieselbe Regel, Rollen getauscht). Beide: Z gilt genau, X ist der Hinweis; ein X parallel zu Z wird nicht beachtet (wie nur Z).
- Zulässig waren Kante, Skizzenlinie, ebene Fläche (Normale), Zylinderfläche (Achse), Achse, Ebene.

### E3.4 Winkel und Versatz

- Lage = Grundsystem (nach der Achsausrichtung) · Rx · Ry · Rz: Drehung um die mitgedrehten Achsen, erst X, dann Y, dann Z.
- Der Versatz läuft entlang der Achsen des Grundsystems **vor** den Winkeln.

| Nr. | Eingabe (Ecke 40,30,0) | Ergebnis |
|---|---|---|
| U30 | X 30°, Y 40°, Z 50° | X 0,4924; 0,87; 0,0252 · Y −0,5868; 0,3105; 0,7478 · Z 0,6428; −0,383; 0,6634 |
| U31 | Z 90°, Versatz 1/2/3 | O 41,32,3; X 0,1,0 |
| U32 | Kante U2, Z 90°, Versatz 1/2/3 | O 17,32,1; X 0,1,0; Y 0,0,−1; Z −1,0,0 |
| U33 | Z = Kante +y, Z-Winkel 30°, Versatz 1/2/3 | O 41,33,−2; X 0,866; 0; −0,5 |
| U34 | X 400° / X −200° | angenommen, wie 40° / 160° |

### E3.5 Darstellung, Nutzung, Löschen

- Die Ansicht zeigt nur ein Dreibein mit Pfeilen in Bildschirmgröße (X rot, Y grün, Z blau), keine Ebenen.
- Die sieben Kinder haben eigene Augen, Vorgabe **aus**. Ist das BKS ausgeblendet, sind auch eingeschaltete Kinder nicht zu sehen; ihr Auge bleibt an.
- Als Bezug angenommen: Skizze auf XY/XZ/YZ, Versatz- und Winkelebene, Achse durch zwei Punkte und aus zwei Ebenen, Punkt aus Achse und Ebene, Drehachse, Projizieren/Einbeziehen von O (Punkt), X (Linie) und einer senkrechten Ebene (Linie), BKS auf dem Ursprung eines BKS.
- Das BKS folgt seinem Bezug (Kasten 20 → 35: O z = 35).
- Bezug gelöscht: **Warnung**, das BKS bleibt an der gemerkten Stelle. BKS gelöscht: Seine Skizze geht mit.

Fusion-API-Vergleich der BKS-Nutzungen (2026-12-22, ungespeichertes Testdokument):

- **Angenommen:** Extrusion „Auf Objekt“ bis zur BKS-XY-Ebene und Start „Objekt“ auf ihr; Arbeitsfläche (Canvas) auf der BKS-XY-Ebene; Drehprofil um die BKS-Z-Achse; Schnittanalyse auf der BKS-XY-Ebene; Formschrägenanalyse mit BKS-Z-Achse oder BKS-XY-Ebene als Richtung; „Auf Fläche projizieren“ mit dem BKS-Ursprung als Quelle; BKS-Achse als Projektionsrichtung; BKS-Achsen als Quelle.
- **Von der API abgelehnt:** „Auf Objekt“ mit BKS-Ursprung oder BKS-Achse (die API nimmt nur Konstruktionsebene, Profil, Körperfläche, Körper, Körperecke); BKS-Ebene als Zielfläche von `projectToSurface` (die API nimmt nur `BRepFace`; die Fusion-Hilfe erlaubt Arbeitsebenen, PlanoraCAD bleibt dabei).
- **Ergebnis:** PlanoraCAD stimmt überall überein. Einzige Lücke war „Achsen als Quelle für Auf Fläche projizieren“; sie ist mit dem Nachtrag Achsstrecken geschlossen (`2026-12-22-tp7-achsstrecken-design.md`).

### E3.6 Nicht gemessen

- Wo und wie groß Fusion Ebenennamen zeichnet (nicht im API-Bild), ob sie auch an den Kinderebenen eines BKS stehen und ob „Objektsichtbarkeit“ je Dokument oder je Programm gilt.
- Auswahl der Fangpunkte in der Oberfläche; laut Hilfe hält Strg die Fläche unter dem Zeiger fest.
- Griffe und Größe des Dreibeins, Feldreihenfolge des Fensters.
- Anzeigelänge der Ursprungs- und BKS-Achsen. Dass Fusion sie in Bildschirmgröße zeichnet, ist eine Beobachtung, keine Messung.

### E3.7 Achsstrecken (gemessen 2026-12-22)

Fusion nimmt eine Achse nie unendlich, sondern als endliche Strecke, und zwar zoomunabhängig gleich für Einbeziehen, Projizieren und „Auf Fläche projizieren“. Die Regel je Achsenart (Überstand p an der Bezugsstrecke):

- Durch Kante oder Skizzenlinie: 10 % (Kante 40 → −4…44).
- Durch zwei Punkte: 20 %.
- Durch Zylinder, Kegel, Torus: Ausdehnung der Fläche ±50 % (Zylinder h30 → −15…45).
- Lotrecht an Punkt: Körperausdehnung ±20 % (h20 → −4…24).
- Lotrecht zur Fläche: Körperausdehnung ±50 % (h20 → −10…30).
- Durch zwei Körperflächen: ±20 %, mindestens etwa 0,423 × größte Hüllbox-Kante (42,3 mm bei 100 mm).
- Zwei Ursprungsebenen: x −1…23,5. Ursprungsachse: 1,75…22,5. BKS-Achse: 11,75…22,5 (nur Plusrichtung).
- Alle Zeilen, Messwerte und Festlegungen ohne Messung stehen in `2026-12-22-tp7-achsstrecken-design.md`.
