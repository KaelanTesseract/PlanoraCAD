# Änderungen

Hier steht, was sich in jeder Version geändert hat. Die neueste Version steht oben.

## 0.0.2-dev.10

**Wichtig vor dem Update:** Diese Version liest und schreibt die Dateiformate bis 54, die Version 0.0.2-dev.9 nur die Formate bis 43. Ein Dokument mit einer Schale (Format 44), mit „Fläche versetzen“ oder „Fläche ersetzen“ (Format 45), mit einer Bohrung (Format 46), mit Körpern, die du mit den neuen Befehlen verschoben, ausgerichtet, skaliert, kopiert oder entfernt hast (Format 47), mit einem neuen Schritt „Kombinieren“, „Körper teilen“, „Fläche teilen“ oder „Silhouette geteilt“ (Format 48), mit einem Schritt „Gewinde“ oder eigenen Gewinden (Format 49), mit verschobenen Flächen (Format 50), mit „Verjüngung“ (Format 51), mit angeordneten oder gespiegelten Körpern, Ebenen, Achsen und Punkten oder einer „Anordnung auf Pfad“ (Format 52), mit modellierten Gewinden (Format 53) oder mit einer projizierten Achse, einer Anordnung auf einem geschlossenen Pfad oder einem neuen „Extrudieren“ oder „Drehen“, das mit einem Körper verbindet (Format 54), lässt sich in 0.0.2-dev.9 nicht mehr öffnen. Alle anderen Dateien bleiben unverändert im alten Format. Sichere wichtige Projekte vor dem Update.

**Plattformen:** Windows (64 Bit) mit Installer und Updates aus dem Programm. Ubuntu wird auch unterstützt: Dort baust du das Programm selbst und holst neue Versionen von Hand, Updates aus dem Programm gibt es dort nicht.

### Neu

- „Bohrung“ (Taste H) wie in Fusion: an einem Punkt mit bis zu zwei Bezugskanten oder an vielen Skizzenpunkten auf einmal. Es gibt einfache Bohrungen, zylindrische und konische Senkungen, mit Spitze oder flachem Boden, auf Tiefe, bis zu einem Ziel oder ganz durch. Bei einem schrägen oder runden Ziel endet das Loch genau an der Fläche.
- Durchgangslöcher für metrische Schrauben und Zollschrauben: Du wählst Schraube, Größe und Passung, das Programm nimmt den Durchmesser und, wo es sie kennt, auch die Maße der Senkung aus der Norm.
- Gewindebohrungen: metrisch, Zoll (UNC, UNF, UNEF) und Rohrgewinde (G, NPT, Rc). Das Programm schlägt die Größe vor, deren Kernloch zu deinem Durchmesser passt. Das Loch bekommt den passenden Durchmesser, die Ansicht zeichnet das Gewinde als Linie. Der Körper selbst bleibt glatt, auch in STEP und STL, solange „Modelliert“ aus ist.
- „Gewinde“ wie in Fusion, für Bolzen und schon vorhandene Löcher: Du wählst zylindrische Flächen, das Programm schlägt die Größe vor und bringt den Durchmesser auf das richtige Maß. Volle Länge oder ein Teil davon, rechts oder links (Menü „Erzeugen“ → „Gewinde …“).
- Modellierte Gewinde: Mit dem Haken „Modelliert“ in „Gewinde“ und „Bohrung“ entstehen echte Gänge im Körper, auch in STEP, STL, 3MF und in der Zeichnung, höchstens 200 Gänge je Fläche. Das geht auch in Langlöchern und an ovalen Zapfen. Eine Zeichnungsansicht mit 20 Gängen rechnet etwa 2 bis 6 Sekunden, mit 200 Gängen rund eine Minute, und auch der Blick genau längs der Gewindeflanke geht.
- Fase und Rundung an der Stirn eines fertigen modellierten Gewindes, außen und innen: alle Kanten der Stirn wählen, Maß kleiner als die Gangtiefe. Bisher ging das nur vor dem Gewinde.
- „Schneiden“ in der Skizze und die Querschnittanalyse gehen jetzt auch durch Freiformflächen und modellierte Gewindegänge.
- Eigene Gewinde: Fehlt eine Größe, trägst du sie in die Datei `threads.json` ein. Sie steht dann bei „Gewinde“ und „Bohrung“ zur Wahl.
- „Objektsichtbarkeit“ kann Gewinde aus- und einblenden.
- Zeichnung, „Mittelpunktmarke“ (Taste C) wie in Fusion: Klick auf einen Kreis, eine Bohrung oder eine Rundung, und in der Mitte steht ein Achsenkreuz. Jede der vier Linien lässt sich danach mit der Maus länger oder kürzer ziehen. Rückgängig nennt Marken und Texte beim Namen.
- Zeichnung, „Projizierte Ansicht“ (Taste P) wie in Fusion: Klick auf eine Ansicht, dann daneben. Gerade daneben entsteht die passende Seitenansicht, schräg daneben eine Isometrie aus dieser Ecke. Enter übernimmt, Esc verwirft.
- Zeichnung, „Text“ (Taste T) wie in Fusion: Feld aufziehen, schreiben, fertig. Höhe und Ausrichtung sind wählbar, ein Doppelklick ändert den Text später. Er kommt mit in PDF, SVG und DXF.
- Zeichnung, „Verschieben“ (Taste M) wie in Fusion: mehrere Ansichten, Maße, Positionsnummern und Texte auf einmal von Punkt zu Punkt verschieben.
- Zeichnung: Wer den Maßstab einer Ansicht ändert, ändert ihn jetzt auch für die von ihr abgeleiteten Ansichten, solange sie keinen eigenen haben.
- Schale (Wandstärke) wie in Fusion: Körper mit gleichmäßiger Wand aushöhlen, zum Beispiel Gehäuse für den 3D-Druck. Flächen zum Öffnen oder ganze Körper wählen, Wand nach innen, außen oder beiden Seiten, Ecken scharfkantig oder abgerundet, mit Vorschau und Pfeil zum Ziehen (Menü „Bearbeiten“ → „Schale …“). Geht auch an ovalen und freien Flächen.
- Drücken/Ziehen mit Q wie in Fusion, auch im Markierungsmenü: Je nach Auswahl extrudierst du eine Skizze, rundest eine Kante oder versetzt eine Fläche. An der Endfläche einer Extrusion ändert es deren Abstand, an einer Rundung den Radius.
- Fläche versetzen: Flächen, Bohrungen und Zapfen eines fertigen Körpers um einen Abstand verschieben. Rundungen und Fasen am Rand wandern mit. Geht auch an ovalen und freien Flächen.
- Fläche ersetzen: Flächen eines Körpers auf eine andere Fläche oder Ebene setzen.
- Verschieben/Kopieren (Taste M): Du kannst jetzt einen oder mehrere Körper auf einmal bewegen und drehen und siehst die neue Lage sofort. Zieh an den Griffen, tippe Abstände und Winkel ein, dreh um eine Achse oder setz einen Punkt genau auf einen anderen. Mit „Kopie erstellen“ bleibt das Original stehen.
- Flächen verschieben: Stell in „Verschieben/Kopieren“ (Taste M) „Objekt verschieben“ auf „Flächen“, und du bewegst einzelne Flächen statt des ganzen Körpers. Zieh einen Deckel höher, setz eine Bohrung an eine andere Stelle oder kipp eine Wand; der Rest des Körpers passt sich an, und die Vorschau zeigt es gleich.
- Ausrichten (Menü „Bearbeiten“): Klick auf eine Stelle an einem Körper und auf eine Stelle an einem anderen, schon sitzt er genau dort, etwa Ecke auf Ecke oder Fläche an Fläche. Mit „Umkehren“ und „Winkel“ drehst du ihn passend. Ändert sich das Ziel später, wandert der Körper mit.
- Maßstab (Menü „Bearbeiten“): Mach Körper größer oder kleiner, überall gleich oder in X, Y und Z verschieden. Ein Punkt deiner Wahl bleibt dabei liegen. Zieh an den Pfeilen oder tippe den Faktor ein; du siehst das Ergebnis sofort und kannst den Schritt später per Doppelklick ändern.
- Ovale Zylinder und Kegel: Sie entstehen, wenn du runde Körper je Achse verschieden streckst. Du kannst sie bohren, vereinigen, teilen, messen, zeichnen und als STEP speichern.
- Körper kopieren und einfügen: Strg+C merkt sich die gewählten Körper, Strg+V legt Kopien an, die du gleich an ihren Platz ziehen kannst. So baust du ein Teil einmal und benutzt es mehrfach.
- „Entfernen“ nimmt einen Körper weg, den du nicht mehr brauchst, ohne die Schritte davor zu löschen.
- Ein Verschieben lässt sich später ändern: Doppelklick auf den Schritt in der Zeitleiste öffnet das Fenster mit seinen Werten, auch bei Dokumenten aus älteren Versionen. Körper, Typ und Werte sind änderbar; spätere Schritte wie Rundungen bleiben an ihrem Körper.
- Körper teilen: Körper mit Ebenen, Flächen, Skizzenkurven oder anderen Körpern in Stücke zerlegen.
- Fläche teilen: neue Kanten auf Flächen ziehen, ohne die Form zu ändern, auch als Projektion einer Skizzenkurve. Als Werkzeug dient hier und bei „Körper teilen“ jede Fläche, auch eine frei geformte.
- „Verjüngung“ wie in Fusion: Wände schräg stellen, zum Beispiel damit ein Gussteil aus der Form geht. Du wählst eine Ebene als Zugrichtung, dann die Flächen und den Winkel, als Zahl oder mit dem Drehpfeil. Auf Wunsch kippen die Wände an einer Trennfuge, nach einer oder nach beiden Seiten.
- „Rechteckige Anordnung“ und „Runde Anordnung“ für Körper wie in Fusion: Du legst Kopien in Reihen oder rund um eine Achse an, mit Anzahl und Abstand, Pfeilen zum Ziehen und einem Kästchen an jeder Kopie, um einzelne wegzulassen (Menü „Erzeugen“).
- „Spiegeln“ für Körper: Kopien an einer Fläche oder Ebene spiegeln, als neue Körper oder gleich mit dem Original verbunden.
- „Anordnung auf Pfad“ wie in Fusion, für Körper und in Skizzen: Kopien folgen Kanten oder Skizzenkurven und drehen sich auf Wunsch mit.
- Auch Ebenen, Achsen und Punkte lassen sich anordnen und spiegeln. Auf den Kopien kannst du zeichnen.
- **Arbeitsschritte anordnen und spiegeln:** Ein Loch, ein Zapfen mit Rundung oder eine ganze Anordnung lässt sich mit einem Schritt wiederholen. „Angepasst“ rechnet jede Kopie an ihrem Ort neu, „Identisch“ kopiert die fertige Form.
- Silhouette geteilt: einen Körper an seinem Umriss teilen, gesehen aus einer Richtung deiner Wahl. Das geht auch an ovalen und freien Flächen.

### Geändert

- Im Browser stehen unter „Ursprung“ jetzt auch der Ursprungspunkt und die Achsen X, Y und Z, jeweils mit Auge. Ein Klick darauf füllt das Feld, das gerade auf einen Punkt oder eine Achse wartet, auch bei „Projizieren“ in der Skizze. Das Auge am Ordner schaltet alles darin.
- F6 („Anpassen“) passt auch das Zeichnungsblatt ein. Die Taste änderst du in den Einstellungen.
- Esc schließt Rückfragen wie „Dokument gesperrt“ oder „Änderungen speichern?“, als hättest du „Abbrechen“ gewählt.
- „Silhouette“ in der Skizze geht an Zylindern und Kegeln jetzt aus jeder Richtung, auch an ovalen.
- „Projizieren“ in der Skizze nimmt jetzt auch Körperecken und Konstruktionspunkte.
- Hängt der Abstand eines Versatzes an einem Parameter oder einer Formel, bleibt die Vorlage beim Ändern stehen, und nur die Kopie wandert.
- Lange Rechnungen halten das Fenster nicht mehr an: „OK“, die Zeitleiste, Rückgängig, das Öffnen und das Wiederherstellen einer Version oder nach einem Absturz rechnen im Hintergrund. Unten steht „Wird berechnet …“, mit „Abbrechen“ oder Esc hörst du auf, und das Dokument bleibt, wie es war.
- Viele Löcher auf einmal anordnen geht viel schneller, bei 256 Löchern etwa fünfzehn- bis fünfunddreißigmal so schnell wie vorher.
- „Projekte“ zeigt jetzt auch bei Teilen mit modellierten Gewinden ein Bild, sobald du sie einmal gespeichert oder geöffnet hast.
- Verbindest du mit „Extrudieren“ oder „Drehen“ zwei Körper zugleich, bleiben auf der gemeinsamen Fläche keine Linien mehr stehen. Schritte in älteren Dokumenten ändern sich nicht.
- Die „Kreisförmige Anordnung“ in Skizzen heißt jetzt „Runde Anordnung“, wie in Fusion.
- „Verschieben/Kopieren“ ist im Markierungsmenü jetzt auch im Modell frei.
- Befehlsfenster wie „Extrudieren“ öffnen rechts unter dem Navigationswürfel und verdecken das Modell nicht mehr. Alle übrigen Fenster öffnen in der Mitte. Beide bleiben dann stehen: Wird ihr Inhalt größer, wachsen sie nach unten und rechts. Vorher rutschten die Knöpfe unter dem Zeiger weg.
- „Kopieren“ und „Einfügen“ im Menü „Bearbeiten“ gelten jetzt auch für Körper, nicht nur für Skizzen.
- Körper behalten im Baum ihren Platz, auch wenn du sie verschiebst, verbindest oder anders änderst.
- „In Browser suchen“ und „In Fenster suchen“ finden jetzt auch Körper aus Schritten, die mehrere Körper haben. Die Suche an einem Schritt zeigt immer dessen eigene Körper in ihrem letzten Stand, nicht mehr einen anderen Körper, der davon abhängt.
- „Kombinieren“ nimmt mehrere Werkzeugkörper auf einmal und kann sie stehen lassen („Werkzeuge beibehalten“). Die Körper wählst du in der Ansicht oder im Browser, eine Vorschau zeigt das Ergebnis.
- Die Taste H startet im Modell „Bohrung“. Hattest du H schon selbst belegt, bleibt deine Belegung.
- In den Einstellungen stehen Hinweise auf Tasten, die ein Plug-in dem Programm abnimmt, jetzt vor den Hinweisen auf bloße Vorschläge. Bei vielen Plug-ins gehen sie nicht mehr in der gekürzten Liste unter.
- „Drehen“ aus dem Kontextmenü des Baums lässt sich jetzt mit der Leertaste wiederholen.
- Einzelne Punkte einer fertigen Skizze bleiben in der Ansicht sichtbar. Vorher erschienen sie erst, wenn du mit der Maus darüberfuhrst.

- „Bohrung“: Eine vorher gewählte Fläche wird mit der Klickstelle übernommen, die Zahl der Skizzenpunkte lässt sich mit einem Kreuz leeren, und Maßlinien zeigen die Abstände zu den Bezugskanten. Löschst du einen Skizzenpunkt, bleibt die Bohrung mit einer Warnung stehen.
- „Bohrung“ und „Gewinde“ merken sich deine letzte Wahl, bis du das Programm beendest, auch den Haken „Modelliert“.
- Mehr Senkmaße für Durchgangslöcher: metrisch bis M64, dazu Sechskantschrauben in Zoll und Zollgrößen bis 1 1/2.
- Gewindelinien enden sauber an schrägen Schnitten und Fasen.
- Drücken/Ziehen ändert jetzt auch Fasen, schon versetzte Flächen und schräge Wände, deren Skizzenlinie kein Maß hat. Wartet Q auf deine Wahl, leuchtet das Profil unter dem Zeiger. An einer Fase ziehst du den Abstand jetzt auch am Pfeil; an Rundungen und Fasen sitzt er in der Mitte der Fläche.
- „Drücken/Ziehen“, „Schale“ und „Verschieben/Kopieren“ stehen in der Leiste unter „Ändern“.
- „Kombinieren“ und „Körper teilen“ zeigen das Werkzeug in Rot. Das gilt auch für Flächen und Skizzenkurven als Werkzeug. Bei „Fläche teilen“ ist es hell violett, und die zu teilende Fläche ist blau; Linien sind im hellen Design kräftiger violett.
- „Ausrichten“ geht jetzt auch an Kugeln, Ringen und ovalen Kanten.
- „Drehen“ nimmt eine Linie neben dem Profil gleich als Achse. „Anordnung auf Pfad“ belegt den Startpunkt neben dem Original vor.
- Klicken und Halten öffnet eine Liste aller Flächen unter dem Zeiger, auch der verdeckten. Zeigst du auf eine Zeile, siehst du den Umriss ihrer Fläche über dem Modell.
- Körper, Skizzen und Ebenen lassen sich zusammen wählen und mit Entf auf einmal löschen.
- Pfeile für Längen rasten beim Ziehen auf runde Werte ein, die zum Zoom passen: weit weg in 10-mm-Schritten, nah dran in 1-mm-Schritten oder feiner. Eintippen kannst du weiter jeden Wert.
- Ist ein Körper an einer Ecke oder Fläche ausgerichtet und du ziehst mit Q an dieser Fläche, ändert sich die Extrusion selbst. Die ausgerichtete Stelle bleibt am Ziel.
- Bearbeitest du einen Schnitt, stehen ausgeblendete Körper nicht mehr in der Liste. Ein inzwischen eingeblendeter Körper steht ohne Haken da.
- „Extrudieren“: Der Pfeil ist kleiner und rastet auf der Höhe anderer Körper ein. Profile leuchten erst unter dem Zeiger, und ein Kreuz leert das Profilfeld.
- Die Listen im Rechtsklickmenü der 3D-Ansicht und der Zeitleiste haben die Reihenfolge von Fusion.
- Rechtsklick ins Leere bietet „Orbitmittelpunkt festlegen“ und „Orbitmittelpunkt zurücksetzen“. Nach „festlegen“ klickst du den Punkt an, um den sich die Ansicht drehen soll.
- Der Baum bleibt beim Skizzieren links stehen, die Werkzeugleiste steht daneben. So kannst du zum Beispiel eine Achse im Baum anklicken und projizieren.
- Kurze Meldungen wie „Öffnen abgebrochen.“ verschwinden nach etwa zehn Sekunden von selbst.
- Das Mausrad rollt die Tabs, wenn nicht alle in die Zeile passen.
- Zeichnung: Solange eine Ansicht rechnet, steht „Abbrechen“ auf dem Blatt, danach „Neu berechnen“. Überholte Rechnungen enden sofort, zum Beispiel nach Strg+Z.
- Plug-ins: Die Lizenzangabe „MIT/Apache-2.0“ gilt wie „MIT OR Apache-2.0“.

### Behoben

- Rückfragen liegen immer vor allen anderen Fenstern. „Dokument gesperrt“ verschwand ab dem zweiten Mal hinter „Projekte“.
- Strg+Z nimmt ein Umbenennen auch bei offener Skizze zurück, in der Reihenfolge, in der du gearbeitet hast. Umbenennen und „Entfernen“ sind immer zwei Schritte.
- „Projekte“ zeigt das neue Vorschaubild sofort, statt weiter „Miniatur zu aufwendig“ zu melden.
- Zeichnung: Das Ausgabedatum im Schriftfeld ist jetzt das Datum deiner Uhr. Kurz nach Mitternacht stand dort noch der Vortag.
- Zeichnung: Ist nicht bekannt, wie weit die Berechnung einer Ansicht ist, steht dort nur „wird berechnet …“ statt dauernd „0 %“.
- Eine lange Meldung unten links verkürzt die Werkzeugleiste nicht mehr, und Esc räumt sie weg.
- An Körpern mit modelliertem Gewinde blockiert „Ausrichten“ das Fenster nicht mehr.
- „Bohrung“, „Extrudieren“ und „Drehen“ rechnen auch dann im Hintergrund und abbrechbar, wenn du bestätigst, bevor die Vorschau fertig ist. Solange noch gerechnet wird, steht dort nicht mehr „Das Werkzeug berührt keinen Körper“.
- Am Ende einer langen Bohrung bleibt das Fenster nicht mehr stehen, auch nicht, wenn die Bohrung abgelehnt wird.
- „Extrudieren“ und „Drehen“ zeigen nach „OK“ sofort „Wird berechnet …“ mit „Abbrechen“, auch solange das Programm noch die berührten Körper sucht.
- Die rote Vorschau beim Ausschneiden und Bohren ist gleichmäßig gefärbt, ohne Streifen, Keile und Flecken, auch beim Drehen der Ansicht.
- Liegen Kanten in der Ansicht übereinander, wählt der Klick die vordere.
- Rundung und Fase an einer Skizzenecke auf dem Ursprung kürzen die Linien.
- Zeichnung: Modellierte Gewinde zeichnet das Programm jetzt auch, wenn du genau längs der Gewindeflanke blickst. Vorher kam nach langem Rechnen eine Meldung.
- Zeichnung: Eine Platte mit hunderten Freiformlöchern lässt sich jetzt auch genau von der Seite zeichnen. Vorher kam nach langem Rechnen „zu aufwendig“.
- An großen Freiformkörpern gehen Schritte, die den Körper nicht ändern (Achse, Punkt, Skizze), samt Rückgängig sofort. Vorher wurde jedes Mal das ganze Netz neu gerechnet, rund eine Sekunde.
- „Exportieren“ mit „Alle sichtbaren Körper“ lässt ausgeblendete Körper jetzt wirklich weg und sagt, wie viele es sind. Vorher kamen sie mit in die Datei.
- STEP-Dateien: Ovale Zylinder und Kegel bleiben beim Lesen ovale Flächen und werden nicht mehr zu Freiformflächen. Angeschnittene Ringe und Schnitte dicht am Pol einer Kugel lehnt das Programm nicht mehr ab.
- Verknüpfen klappt jetzt auch, wenn eine runde Wand eine andere von innen genau berührt, zum Beispiel ein Zapfen im Rohr.
- Verknüpfen klappt jetzt auch, wenn die Spitze eines Kegels genau auf der Wand eines Zylinders liegt und wenn ein Körper extrem flach gedrückt ist.
- Vereinigen klappt jetzt auch, wenn sich zwei Körper nur an einer Kante berühren und ihre Wände dort in dieselbe Richtung laufen.
- „Messen“ zeigt Volumen und Fläche jetzt auch dann richtig, wenn eine geschlossene Freiformfläche eine Bohrung hat.
- Änderst du einen Schritt, bleibt die gewählte Fläche, Kante oder Ecke dieselbe oder ist nicht mehr gewählt. Vorher konnte die Auswahl auf eine andere Fläche springen, auch bei Ecken in „Messen“.
- Esc bei offener Auswahlliste schließt nur noch die Liste. Vorher schloss sich das ganze Fenster.
- Dünne Wände an sehr flachen Bögen lassen sich jetzt ausschneiden. Vorher brach das Programm zum Beispiel bei Radius 1000 mm und 1 mm Wand mit einer Fehlermeldung ab.
- Nimmst du beim Bearbeiten einer Extrusion oder Drehung einen weiteren Körper auf, bleiben spätere Schritte an diesem Körper heil. Vorher meldeten sie „Körper … ist nicht vorhanden“.
- Die Vorschau in „Extrudieren“ und „Drehen“ erscheint jetzt sofort, wenn sie fertig gerechnet ist. Vorher blieb manchmal die alte stehen, bis du die Maus bewegt hast.
- Stellst du die Maßeinheit um, während ein Fenster offen ist, bleiben die eingetippten Längen gleich und werden in der neuen Einheit angezeigt. Vorher wurden zum Beispiel aus 5 mm beim Wechsel auf Zoll 127 mm. Das betraf „Extrudieren“, Rundung und Fase, Konstruktionsebenen und -punkte, Benutzerkoordinatensysteme, „Verschieben/Kopieren“, die Querschnittanalyse, das Einfügen von DXF, SVG und Leinwänden, das Kalibrieren und die Felder beim Zeichnen von Skizzen.
- Nach „Version wiederherstellen“ und nach dem Übernehmen einer Sperre hat das Dokument wieder ein Vorschaubild.
- Ist ein Dokument gesperrt, kommt die Frage jetzt sofort. Vorher rechnete das Programm erst das ganze Dokument und danach noch einmal.
- Die Leiste „… wird geöffnet“ mit „Abbrechen“ liegt jetzt vor dem Fenster „Projekte“.
- Unterdrückst du einen Körper, zeigt der Baum weiter seine Zeile. Vorher stand dort der Schritt, der aus ihm ausschneidet.
- „Projizieren“ nennt den Grund, wenn eine Achse senkrecht zur Skizze steht.
- F6 passt die Ansicht auch bei offenem Befehlsfenster ein.
- Der Pfeil an Rundung und Fase bleibt auf runden Werten und springt nicht mehr auf krumme.
- STEP-Dateien aus anderen Programmen, deren Kanten ein wenig neben den Flächen liegen, lassen sich jetzt einlesen (bis zur Genauigkeit der Datei, höchstens 0,01 mm). Das gilt bis 0,001 mm auch, wenn die Datei eine feinere Genauigkeit nennt, als sie einhält, wie es bei FreeCAD vorkommen kann. Vorher kam „Die Kante … liegt nicht auf der Fläche“.
- Ein Rechteck in einer 3D-Skizze ist nicht mehr sofort „1 überzählig“.
- „Skizze erstellen“: Eine Grundebene lässt sich auch anklicken, wenn hinter ihr ein Körper liegt.
- Esc bricht das Ziehen an einem Griff auch ab, wenn gerade noch ein Zahlenfeld aktiv war.
- Esc schließt „STEP importieren“, „Netz importieren“, „Exportieren“, „Projekte“, „Einstellungen“, „Zusatzmodule“, „Protokoll“ und „Über PlanoraCAD“. Tippst du gerade in einem Feld, verlässt das erste Esc nur das Feld. Läuft gerade eine Berechnung oder ist eine Dateiauswahl offen, endet zuerst die.
- Rückgängig und andere Schritte halten das Fenster bei sehr großen Netzen nicht mehr an. Ein unverändertes Netz wird nicht mehr neu aufgebaut.
- Löschst du den Körper eines Plug-ins, verschwindet er sofort aus dem Baum des Plug-ins.
- Dunkle Symbole im Katalog der Plug-ins sind auch im dunklen Design zu sehen.
- Mit OpenGL bleibt das Fenster nicht mehr schwarz. Die Kanten sind dort etwas stufiger als mit Vulkan oder DirectX.
- Der rote Hinweis beim Verschieben eines Schritts in der Zeitleiste ist nicht mehr nur ein Wort breit.
- Enthält ein Dokument Teile, die diese Version nicht kennt, sagt PlanoraCAD das beim Öffnen. Vorher fehlten sie ohne Hinweis, auch nach dem Speichern.
- Dauert die Vorschau in „Extrudieren“, „Drehen“ und „Bohrung“ länger, zeigt die Ansicht sofort das neue Werkzeug und im Fenster steht „Wird berechnet …“. Vorher blieb an einem modellierten Gewinde sekundenlang die alte Vorschau stehen. Das Ergebnis kommt auch früher.
- Rückgängig und Wiederholen rechnen nur noch die geänderten Schritte neu. Strg+Z nach einer Skizze dauerte an einem modellierten Gewinde vorher rund 6 Sekunden.
- Die Knöpfe unten in den Befehlsfenstern bleiben immer zu sehen. Ist das Programmfenster niedrig, rollt nur der Inhalt darüber.
- Auswahllisten zeigen alle Einträge, solange der Platz reicht. Beim Maßstab in „Neue Zeichnung“ waren es vorher nur sieben von zehn.
- „wird berechnet …“ und „Abbrechen“ sind auf dem Blatt auch in sehr kleinen Ansichten lesbar.

### Hinweise

- Neue Tasten im Modell: Q, H, M, Strg+C und Strg+V. Du kannst sie wie alle anderen in „Datei → Einstellungen …“ ändern.
- Bekannte Grenzen: Netz-Körper lassen sich mit den neuen Befehlen nicht bewegen (das geht nur im Eigenschaftenfenster) und nicht skalieren. Verjüngen geht an ovalen Flächen nicht. Aus STEP-Dateien kommen ovale Flächen als Freiformflächen zurück, Form und Volumen bleiben gleich. Ausrichten geht nicht an Kugel-, Torus- und Freiformflächen und nicht an Ebenen und Achsen. Analysen sind ausgeblendet, solange die Vorschau läuft.

## 0.0.2-dev.9

**Wichtig vor dem Update:** Diese Version liest und schreibt Dateien bis Dateiformat 43, die Version 0.0.2-dev.8 nur bis Format 36. Sobald du in einem Dokument etwas Neues benutzt (siehe „Hinweise“), lässt sich diese Datei in 0.0.2-dev.8 nicht mehr öffnen. Dateien ohne neue Funktionen bleiben im alten Format. Sichere wichtige Projekte vor dem Update.

**Plattformen:** Windows (64 Bit) mit Installer und Updates aus dem Programm. Ubuntu wird auch unterstützt: Dort baust du das Programm selbst und holst neue Versionen von Hand, Updates aus dem Programm gibt es dort nicht.

### Neu

- Auswählen in der 3D-Ansicht wie in Fusion: Mit der linken Taste ziehst du ein Fenster (Taste 1), eine Freihandform (2) oder malst über die Teile (3). Umschalt fügt hinzu, Strg schaltet um. Dazu gibt es Auswahlpriorität, Auswahlfilter und „Durch alles wählen“. Auch in Fenstern wie „Abrunden“ kannst du so mehrere Kanten auf einmal wählen.
- Auswahlsätze: Eine Auswahl lässt sich unter einem Namen im Browser speichern und später wieder aufrufen.
- Weitere Auswahlwerkzeuge (Menü „Auswählen“): nach Name, nach Größe, nach Begrenzung, Auswahl invertieren sowie „Anfangsknoten und Umgrenzung“ für zusammenhängende Flächen.
- Markierungsmenü: Ein Rechtsklick in der Ansicht öffnet ein Rad mit acht Befehlen und darunter die Liste zum Element. Wer mit der rechten Taste zieht, wählt den Befehl in dieser Richtung direkt.
- Befehlsbox (Taste S): Sie öffnet sich am Zeiger, zeigt angeheftete Befehle und durchsucht alle Befehle.
- Körper isolieren, und Körper, Skizzen oder Konstruktionsgeometrie auf „Nicht auswählbar“ stellen.
- „In Browser suchen“, „In Fenster suchen“ und „In Zeitachse suchen“ zeigen dir, wo ein Element steckt.
- Ansicht wie in Fusion: Navigationsleiste mit Orbit (frei oder abhängig, auch um einen gewählten Punkt), Ausrichten nach, Pan, Zoom und Zoom-Fenster. Anpassen geht mit F6 oder einem Doppelklick auf die mittlere Taste.
- Drei Kameraarten (orthogonal, Perspektive, Perspektive mit orthogonalen Flächen) und sechs visuelle Stile bis zum Drahtkörper.
- Bis zu vier Ansichtsfenster nebeneinander (Umschalt+1 wechselt), benannte Ansichten im Browser und eine eigene Ausgangsansicht über das Menü am Ansichtswürfel.
- Ein gemeinsames Fenster „Konstruktionsgeometrie“ für Ebenen, Achsen und Punkte.
- Drei neue Ebenenarten: „Lotrechte Ebene“, „Ebene durch zwei Kanten“ und „Ebene entlang Pfad“. Ebenen können außerdem einen Versatz und eine eigene Größe haben.
- Konstruktionspunkte in sechs Arten: an Scheitelpunkt, durch zwei Kanten, durch drei Ebenen, in der Mitte von Kreis, Kugel oder Torus, an Kante und Ebene und entlang Pfad.
- Benutzerkoordinatensystem (BKS): ein eigenes Koordinatensystem mit Fangpunkt, drei Winkeln und drei Versätzen. Sein Ursprung, seine Achsen und seine Ebenen lassen sich als Bezug wählen.
- „Objektsichtbarkeit“ in der Navigationsleiste blendet ganze Arten aus, zum Beispiel alle Ebenen, Achsen, Punkte oder Skizzen. Ebenen können ihren Namen zeigen.
- Konstruktionsachsen und Konstruktionspunkte lassen sich in 3D-Skizzen einbeziehen und auf Flächen projizieren; Ursprungs- und BKS-Achsen lassen sich jetzt auch auf Flächen projizieren.
- Querbohrungen werden jetzt genau berechnet: Eine runde Bohrung quer durch eine Welle, auch außermittig oder schräg, hat glatte Kanten, die genau auf Welle und Bohrung liegen. Flächen, Kanten und Ecken zählt das Programm wie Fusion, wenn man die Nahtkanten nicht mitzählt (jeder Zylindermantel hat bei uns eine Naht, die Fusion nicht zeigt). Eine zweite Bohrung im selben Teil bleibt genauso genau.
- T-Stück und Kreuzstück aus zwei gleich dicken Rohren lassen sich jetzt bauen. Vorher lehnte das Programm sie ab. Die Kanten sind wie in Fusion Ellipsenbögen, die sich an zwei Punkten kreuzen.
- Auch Schnitte mit Kegeln und Kugeln (Zylinder mit Kegel, Kegel mit Kegel, Kugel mit Zylinder oder Kegel) werden jetzt genau berechnet.
- Liest das Programm eine STEP-Datei mit solchen Bohrungen ein, erkennt es die Kanten wieder als genau.

### Geändert

- Linke Maustaste: Ziehen dreht die Ansicht nicht mehr, sondern wählt aus. Gedreht wird mit Umschalt und mittlerer Taste oder mit der linken Taste am Ansichtswürfel. Die mittlere Taste schwenkt.
- Mausrad: Es zoomt auf den Zeiger und dreht jetzt wie in Fusion: nach vorn heraus, nach hinten hinein. Wer es wie bisher möchte, setzt in „Datei → Einstellungen …“ den Haken „Zoomrichtung umkehren“.
- Taste S: Sie öffnet jetzt die Befehlsbox. Die Übersicht der Tastenkürzel steht weiter unter „Ansicht → Tastenkürzel …“.
- Neue Dokumente beginnen in der orthogonalen Ansicht, wie in Fusion.
- Einige Befehle heißen jetzt wie in der deutschen Fusion, zum Beispiel „Skizze fertig stellen“, „Wiederherstellen“ und „Ausrichten nach“.
- Konstruktionsachsen sind jetzt so lang wie in Fusion.

### Behoben

- Die Plug-in-Laufzeit wurde wegen gemeldeter Sicherheitslücken aktualisiert (wasmtime 50.0.5).

### Hinweise

- Ein höheres Dateiformat schreibt das Programm nur, wenn das Dokument eine dieser Funktionen enthält: Auswahlsätze (Format 37), neue Ebenenarten sowie Versatz und Größe von Ebenen (38), Konstruktionspunkte (39), benannte Ansichten, eigene Ausgangsansicht oder Vorderseite (40), Benutzerkoordinatensystem (41), Achsen als neue Quelle beim Einbeziehen und Projizieren (42), gesperrte Objekte und Isolierung (43). Ältere Versionen lehnen solche Dateien als „zu neu“ ab. Daten gehen dabei nicht verloren.
- Alte Dokumente: Ursprungsachsen, die in eine 3D-Skizze einbezogen sind, werden beim Neuberechnen kürzer und gehen nicht mehr durch den Ursprung. Maße und Abhängigkeiten an den Enden dieser Linien können sich verschieben. Bitte prüfe solche Skizzen nach dem Öffnen.
- Keine stillen Fehler bei Schnitten: Findet das Programm den Schnitt zweier Flächen nicht vollständig, meldet es „Der Schnitt von … mit … ist unvollständig“, statt einen fehlerhaften Körper zu bauen. Die früher genannten seltenen stillen Lücken bei Freiformflächen waren nach neuer Messung vermutlich ein Messfehler; in über 1300 Prüffällen trat keine auf.
- Bekannte Grenzen: „Drücken/Ziehen“, „Bohrung“ und „Verschieben/Kopieren“ stehen im Markierungsmenü schon am Platz, sind am Körper aber noch grau. Rundungen an den neuen, genau berechneten Schnittkanten lehnt das Programm meist noch ab.

## 0.0.2-dev.8

### Neu

- Extrudieren wie in Fusion (Taste E): Das Fenster kennt jetzt Start (Profilebene, Versatz, Objekt), Richtung (eine Seite, zwei Seiten, symmetrisch) und Grenztyp (Abstand, Auf Objekt, Alle) mit eigenem Konuswinkel je Seite. Neben Skizzenprofilen lassen sich ebene Flächen und, bei der dünnen Extrusion, offene Kurven extrudieren; die Wand legst du auf Seite 1, Seite 2 oder in die Mitte. Als Operation gibt es Verbinden, Ausschneiden, Schnittmenge und Neuer Körper mit einer Liste der betroffenen Körper; das Programm schlägt beim Öffnen eine Operation vor. Die Länge ziehst du an einem Pfeil in der Ansicht, die Vorschau zeigt das Ergebnis. Beim Bearbeiten folgen spätere Schritte dem Körper der Extrusion. Noch nicht möglich: Körper und gewölbte Flächen als Ziel, „Neue Komponente“ und Extrudieren zu einer Fläche. Dateien, die diese Möglichkeiten nutzen, haben das Dateiformat 35; ältere Programmversionen können sie nicht öffnen.
- Drehen wie in Fusion: Das Fenster „Drehen“ kennt jetzt die Achse (Skizzenlinie, Körperkante, Ursprungsachse oder runde Fläche, auch außerhalb der Profilebene mit „Projektionsachse“), den Typ „Vollständig“, „Teilweise“ (mit Winkel) und „Auf Objekt“, die Richtung (eine Seite, zwei Seiten, symmetrisch) und die Operation Verbinden, Ausschneiden, Schnittmenge und Neuer Körper mit einer Liste der betroffenen Körper. Profile mit Löchern geben Körper mit Hohlraum, Profile neben der Achse geben Ringe und Rohre, und auch Profile aus Splines lassen sich teilweise drehen. Den Winkel ziehst du an einem Griff, die Vorschau zeigt das Ergebnis. Der Befehl hat keine Standardtaste, du kannst ihm in den Einstellungen eine geben. Noch nicht möglich: gewölbte Flächen und Körper als Ziel sowie offene Kurven als Profil. Dateien, die diese Möglichkeiten nutzen, haben das Dateiformat 35; ältere Programmversionen können sie nicht öffnen. Plug-ins können Teilwinkel und Löcher jetzt ebenfalls drehen.
- Der Befehl „Boolesche Operation“ heißt jetzt „Kombinieren“ (englisch „Combine“), wie in Fusion.
- Konstruktionsachsen (Menü „Konstruieren“, nach den Ebenen sechs eigene Einträge „Achse durch …“ und „Achse lotrecht …“): Es gibt die sechs Arten wie in Fusion: durch Zylinder, Kegel oder Torus, lotrecht an einem Punkt, durch zwei Ebenen, durch zwei Punkte, durch eine Kante und lotrecht zur Fläche. Jede Achse steht als eigener Schritt im Ordner „Konstruktion“ (Name „Achse 1“, „Achse 2“ …), lässt sich ein- und ausblenden, umbenennen, bearbeiten (Doppelklick) und löschen und zeigt in der Ansicht eine Vorschau. Du kannst sie in der Ansicht oder im Baum anklicken, überall wo das Programm eine Achse braucht: beim Drehen, bei „Ebene unter Winkel“, im Drehprofil und bei der Zugrichtung der Entformschräge und der Zugänglichkeit. Jede Art ist ein eigener Befehl ohne Standardtaste, den du in den Einstellungen belegen kannst. Dateien mit einer Konstruktionsachse haben das Dateiformat 36; ältere Programmversionen können sie nicht öffnen.
- Drehen: Ein positiver Winkel dreht jetzt wie in Fusion zuerst zur Seite der Skizzennormalen. Ob du die Achsenlinie von oben nach unten oder von unten nach oben gezeichnet hast, ist egal. Teildrehungen in Dateien mit Dateiformat 35 (nie veröffentlicht), die eine abwärts gezeichnete Linie oder ein Profil links der Achse nutzen, drehen dadurch jetzt auf die Seite wie in Fusion.
- Drehen mit „Projektionsachse“ aus: Liegt die Achse außerhalb der Ebene des Profils, dreht das Programm um die Achse im Raum, wie Fusion. Das geht für Profile aus Linien, die parallel oder senkrecht zur Achse liegen und ganz auf einer Seite der Achse. Ein Profil, das über die Achse hinausreicht, wird abgelehnt (Fusion tut dasselbe). Schräge Achsen gehen noch nicht.
- Extrudieren und Drehen: Ist als Operation „Neuer Körper“ gewählt, hängt der Schritt nicht mehr an einer vorher gewählten Körperliste, und das Fenster leert sie beim Übernehmen.
- Ein Plug-in-Körper bleibt nach dem Verbinden mit einer Extrusion ein Plug-in-Körper. Bezüge von Plug-ins auf eine Extrusion mit Operation werden richtig mitgeführt; lässt sich der Körper nicht eindeutig finden, meldet das Programm es, statt still einen anderen zu nehmen.
- Neue Namen: Die Befehle heißen „Extrudieren“ und „Drehen“ statt „Skizze extrudieren“ und „Skizze drehen“, wie in Fusion. Schon belegte Tasten bleiben erhalten Neue Drehschritte heißen im Verlauf „Drehen: Skizze 1“ statt „Rotation: Skizze 1“; Namen in gespeicherten Dateien bleiben, wie sie sind.
- Drehen: Ist schon eine Achse gewählt, ersetzt ein Klick auf eine andere Konstruktionsachse (im Baum oder in der Ansicht) sie direkt.

### Hinweise

- Ältere Programmstände öffnen Dateien im Dateiformat 35 oder 36 nicht („zu neu“). Daten gehen dabei nicht verloren.
- Mehrere Profile, die sich berühren, ergeben beim Extrudieren und beim Drehen jetzt einen Körper statt mehrerer. Alte Dateien können dadurch weniger Körper haben; ein späterer Schritt, der sich auf einen weggefallenen Körper bezieht, meldet das und muss neu gesetzt werden.
- Abziehen ohne gemeinsames Volumen (die Körper berühren sich nur an einer Fläche, Kante oder Ecke) gibt den Körper unverändert zurück, wie in Fusion. Bezüge auf eine frühere Einprägung an der Berührfläche lösen sich nicht mehr auf.
- Körper, die sich nur an einer Kante oder in einem Punkt berühren, gelten jetzt wie in Fusion als gültiger Körper. Ältere Programmversionen öffnen Dateien mit eingelesenen STEP-Körpern dieser Art nicht. Eine STEP-Datei, in der ein Teil aus mehreren getrennten Volumenkörpern besteht, öffnet jetzt als mehrere Körper.

## 0.0.2-dev.7

### Neu

- Querschnittanalyse (Prüfen → Querschnittanalyse …): Eine Ebene schneidet das Modell auf und zeigt die Innenseite des Schnitts farbig. Abstand und Winkel stellst du im Fenster ein oder ziehst den Griff in der Ansicht; die Ebene lässt sich umkehren, Farbe und Schraffur wählst du selbst. Im Fenster „Messen“ lassen sich Schnittkanten und Schnittflächen messen, zum Beispiel die Wandstärke eines Rohrs. Jeder Schnitt steht im Ordner „Analyse“, sichtbar ist immer nur einer. Körper, deren genaue Kontur noch nicht berechnet werden kann, zeigen einen Hinweis statt einer Linie. Dateien mit Querschnitten können ältere Programmversionen nicht öffnen.
- Interferenz (Prüfen → Interferenz …): Zeigt, welche Körper sich überschneiden und wie groß die gemeinsame Menge ist. Die Körper wählst du im Fenster oder in der Ansicht. Die Überschneidungen erscheinen in der Ansicht halbdurchsichtig und farbig, je Gruppe eine Farbe. Im Fenster „Interferenzergebnisse“ lässt sich die Liste nach jeder Spalte sortieren. Mit „Berührende Flächen einbeziehen“ zeigt das Ergebnis auch Körper, deren Flächen nur aufeinanderliegen, etwa eine Welle in einer Bohrung. Kann das Programm ein Paar nicht berechnen, steht in seiner Zeile „nicht berechenbar“, der Grund steht im Hinweis. Netzkörper und ausgeblendete Körper werden mitgeprüft. Der Befehl speichert nichts und ändert das Modell nicht.
- Zebra-Analyse (Prüfen → Zebra-Analyse …): Schwarz-weiße Streifen laufen über die Körper und zeigen, wie glatt die Flächen ineinander übergehen. Ein Knick zeigt sich als Sprung der Streifen, ein tangentialer Übergang als Streifen ohne Sprung, aber mit Knick im Verlauf, ein krümmungsstetiger Übergang als sanft durchlaufende Streifen. Du wählst die Körper, die Richtung der Streifen (senkrecht oder waagerecht), ihre Zahl und die Deckkraft. „Streifen fixieren“ hält sie beim Drehen der Ansicht fest, „Hohe Qualität“ glättet die Ränder. Jede Analyse steht im Ordner „Analyse“ und lässt sich ein- und ausblenden, umbenennen, bearbeiten und löschen; mehrere können zugleich sichtbar sein. Zeichnungen und Exporte zeigen keine Streifen. Der Befehl hat keine Standardtaste, du kannst ihm eine in den Einstellungen geben. Auf sehr alten Grafikkarten sind die Streifen an gekrümmten Flächen etwas weniger genau; das Programm weist dann darauf hin. Dateien mit Zebra-Analysen können ältere Programmversionen nicht öffnen.
- Krümmungskarte (Prüfen → Krümmungskarte …): Die Körper werden nach der Wölbung ihrer Flächen eingefärbt. Bei „Gauß“ heißt Grün flach oder nur in eine Richtung gebogen (Ebene, Zylinder, Bohrung, Kegel), Gelb bis Rot in beide Richtungen gleich herum gewölbt (Kuppel oder Mulde) und Blau bis Violett sattelförmig; bei den Hauptkrümmungen gibt es nur Grün über Gelb nach Rot, je stärker gebogen, desto roter. Du wählst die Art (Gauß, kleinste oder größte Hauptkrümmung), die Darstellung (glatt oder in Bändern), die Skala oder die Grenzen und die Deckkraft; „Hohe Qualität“ glättet die Ränder. Jede Analyse steht im Ordner „Analyse“ und lässt sich ein- und ausblenden, umbenennen, bearbeiten und löschen. Zeichnungen und Exporte zeigen keine Färbung. Der Befehl hat keine Standardtaste, du kannst ihm eine in den Einstellungen geben. Netzkörper (zum Beispiel aus STL-Dateien) werden ebenfalls nach ihrer Krümmung gefärbt, auch auf sehr alten Grafikkarten. Dateien mit Krümmungskarten haben das Dateiformat 31; ältere Programmversionen können sie nicht öffnen.
- Minimalradius (Prüfen → Minimalradius …): Zeigt, wo ein Fräser nicht hineinpasst. Flächen, die enger gekrümmt sind als der „Minimalradius“, werden rot, Flächen zwischen „Minimalradius“ und „Größter Werkzeugradius“ gelb, alle übrigen grün. Das Fenster nennt außerdem den „Kleinsten Radius“ der Körper; der Wert steht auch in den Eigenschaften. „Scharfe Kanten“ zeichnet Kanten mit Knick rot nach. Die Analyse steht im Ordner „Analyse“ und verhält sich wie die Krümmungskarte; auch sie hat keine Standardtaste, und auch sie macht die Datei zum Dateiformat 31.
- Entformschräge (Prüfen → Entformschräge …): Zeigt, ob die Wände eines Teils schräg genug stehen, damit es sich aus einer Form lösen lässt. Du wählst die Körper und die Zugrichtung (eine gerade Kante, eine ebene, zylindrische oder kegelige Fläche, eine Konstruktions- oder Ursprungsebene oder eine Ursprungsachse; ein Pfeil in der Ansicht zeigt sie, „Richtung umkehren“ dreht sie um). Grün heißt genug Schräge in Zugrichtung, Blau genug Schräge dagegen, Rot zu wenig. Mit der Toleranzzone kommen Gelb und Türkis für den Bereich dazwischen dazu. Du stellst die Winkel (vorgegeben −2° und +2°), die Toleranz, die Deckkraft und „Hohe Qualität“ ein. Jede Analyse steht im Ordner „Analyse“ und lässt sich ein- und ausblenden, umbenennen, bearbeiten und löschen. Zeichnungen und Exporte zeigen keine Färbung. Der Befehl hat keine Standardtaste, du kannst ihm eine in den Einstellungen geben. Dateien mit dieser Analyse haben das Dateiformat 32; ältere Programmversionen können sie nicht öffnen.
- Zugänglichkeit (Prüfen → Zugänglichkeit …): Zeigt, welche Stellen eines Teils man aus einer Richtung geradlinig erreicht, zum Beispiel mit einem Fräser. Grün heißt erreichbar, Rot verdeckt. Du wählst die Körper, die Richtung wie bei der Entformschräge und „Richtung 1“, „Richtung 2 (umgekehrt)“ oder „Beide“; bei „Beide“ ist eine Stelle grün, wenn sie aus mindestens einer Richtung erreichbar ist. Es zählt nur die Sichtlinie, die Größe des Werkzeugs spielt keine Rolle. Verdecken können nur die Körper, die du in der Analyse gewählt hast. Es werden höchstens 4 Zugänglichkeitsanalysen zugleich gefärbt („Beide“ zählt doppelt); weitere bleiben grau, und ihre Zeile im Browser nennt den Grund. Sonst verhält sie sich wie die Entformschräge, auch bei Taste und Dateiformat 32.
- Die sieben Flächenanalysen (Zebra, Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit, Isokurven, Krümmungskamm) haben im Menü „Prüfen“ eigene Symbole.
- Krümmungskarte: Netzkörper (zum Beispiel aus STL-Dateien) sind jetzt nach ihrer Krümmung gefärbt statt grau, auch auf sehr alten Grafikkarten.
- Isokurven und Krümmungskamm enden an der Ebene einer sichtbaren Querschnittanalyse; was weggeschnitten ist, wird nicht gezeichnet.
- Zugänglichkeit: Bis zu 8 Analysen können zugleich gefärbt sein (vorher 4), und es verdecken jetzt alle sichtbaren Körper, nicht nur die gewählten.
- Zugänglichkeit und Minimalradius haben den Knopf „Erneut versuchen“, wenn die Rechnung oder der Grafikspeicher nicht gereicht hat.
- Zusatzmodule, Schnittstelle 1.1: Ein Modul kann zusammengesetzte Körper setzen (`insert-compound`, `replace-compound`): Formteile aus Extrusion oder Drehung, verknüpft (vereinen, abziehen, schneiden), als Muster vervielfältigt und verrundet oder gefast, in einem Rückgängig-Schritt. Flächen behalten ihre Rolle nach dem Schlüssel des Schritts, darum halten Bezüge aus Skizzen und Features beim Bearbeiten, auch wenn sich Maße oder Lochzahl ändern. Module für 1.0 laufen unverändert; ein Modul mit `api = "1.1"` lädt erst ab PlanoraCAD 1.1. Dateien mit solchen Körpern haben das Dateiformat 33.
- Das SDK `planora-plugin` hat dafür den Bauer `Compound` und, mit dem Merkmal `kern` (nur im Repository, Kern unter GPL-3.0-only, am besten als Entwicklungs-Abhängigkeit), einen Test-Host, der den Körper wirklich baut und das Volumen setzt. Das neue Beispiel-Modul „Beispiel-Block“ („Block mit Tasche“: Breite, Tiefe, Höhe, Taschentiefe, Lochzahl und Rundung) zeigt es; die Beschreibung steht in `docs/plugins/entwickler.md`.
- Extrudieren hat das Feld „Verjüngungswinkel“ (Taper Angle) wie Fusion: Ein positiver Winkel macht den Querschnitt entlang der Richtung größer, Löcher werden kleiner. Dateien mit einer verjüngten Extrusion haben das Dateiformat 33.
- Isokurvenanalyse (Prüfen → Isokurvenanalyse …): Zeichnet die Parameterlinien von Flächen oder ganzen Körpern, in Richtung U, V oder beiden. Anzahl je Richtung (1 bis 20) und Krümmungskämme an den Linien stellst du im Fenster ein. Die Linien liegen auf der echten Fläche und enden genau am Rand. Jede Analyse steht im Ordner „Analyse“ und lässt sich ein- und ausblenden, bearbeiten und löschen. Dateien mit Isokurvenanalysen haben das Dateiformat 34.
- Krümmungskammanalyse (Prüfen → Krümmungskammanalyse …): Zeichnet den Krümmungskamm an bis zu 1000 gewählten Körperkanten. Dichte (2 bis 100) und Maßstab (0,01 bis 100) gelten für alle gewählten Kanten gemeinsam. Jede Analyse steht im Ordner „Analyse“.
- Physisches Material: Rechtsklick auf ein Material unter „In diesem Entwurf“ bietet „Aus Bibliothek aktualisieren“. Das Material wird dann so, wie es in der Bibliothek steht, neu übernommen. Der Eintrag erscheint nur, wenn es das Material in der Bibliothek oder unter deinen eigenen gibt.
- Maßeinheit Zentimeter und Meter: Unter „Datei → Einstellungen …“, „Darstellung“, „Maßeinheit“ gibt es jetzt auch cm und m (neben mm und Zoll). Das gilt für Längen, Flächen, Volumen, Masse und Schwerpunkt. Zeichnungen bleiben bei Millimeter oder Zoll.
- „Auswahl neu“ im Messen-Fenster und „Schwerpunkt“ im Menü haben eigene Symbole.
- Eigenschaften von Netzkörpern zeigen auch die Zahl der Punkte und ob das Netz ausgerichtet ist.
- Querschnittanalyse: Ein Schnitt durch Rundungen, zum Beispiel durch eine Bohrung mit gerundeter Kante, ist jetzt in jeder Lage genau, auch schräg oder parallel neben der Bohrungsachse.
- Querschnittanalyse: Beim Messen rasten Zeiger und Messung an Schnittkanten ein (Strg), auch auf der Mitte eines Kreises. So lässt sich die Wandstärke eines Rohrs messen.
- Querschnittanalyse: Im Fenster sind jetzt beide Griffe sichtbar, der Pfeil für den Abstand und der Bogen für den Winkel.
- Querschnittanalyse: Geschlossene Netzkörper (Körper aus Dreiecken, etwa aus STL-Dateien) werden im Schnitt gefüllt, offene nicht.

### Geändert

- Entformschräge: Die Toleranz ist jetzt wie in Fusion ein Versatz zum Winkel (vorgegeben 0,5°, einstellbar von 0 bis 5°), und die Toleranzanzeige ist für neue Analysen eingeschaltet. Winkel kannst du nur noch bis ±15° eingeben. Ältere Dateien behalten ihre Werte.
- Isokurven und Krümmungskamm: Neue Analysen starten mit 5 Linien je Richtung, Dichte 50, Maßstab 1, ohne Kämme und mit „U und V“. Gespeicherte Analysen behalten ihre Werte.
- Krümmungskamm: Ein Maßstab von 0 ist jetzt erlaubt. Ältere Programmversionen lassen solche Analysen beim Öffnen einer Datei weg und weisen darauf hin.
- Isokurven und Krümmungskamm bleiben auch mit 1000 Flächen und Kanten flüssig; das Zeichnen der geraden Linien dauert nicht mehr 60, sondern unter 1 Millisekunde je Bild.
- Minimalradius: Ein spitzer Kegel meldet „scharf“ statt 0 mm. Bei Freiformflächen prüft das Programm den kleinsten Radius jetzt mit einer Schranke nach, statt nur zu probieren.
- Zebra und Krümmungskarte: Am Pol einer Kugel oder an einer Kegelspitze entstehen keine grauen Stellen mehr, und die Streifen laufen dort durch, wo die Spiegelung genau nach oben zeigt.
- Zebra und andere Flächenanalysen: Ist eine Analyse für die Grafikkarte zu groß, lädt das Programm so viele Körper hoch, wie passen; die übrigen erscheinen normal gezeichnet. Freiformflächen mit höherem Grad werden genauer gerechnet.
- Bearbeitest du eine ältere Zebra-Analyse, zeigt die Vorschau ihre Streifen auch dann, wenn eine neuere Analyse denselben Körper deckt.
- Rückgängig im Hauptfenster schließt das offene Analysefenster nicht mehr. Es weist darauf hin, dass die Analyse weg ist, und „OK“ legt eine neue an.
- Boolesche Operationen (Vereinen, Abziehen, Schneiden) rechnen deutlich schneller, große zusammengesetzte Körper bauen in rund 1 s statt bis zu 25 s, mit demselben Ergebnis. Ein schräger Schnitt durch einen Kegel ergibt jetzt eine exakte Ellipse statt einer Freiformkante.
- Die Beispiel-Module stehen auf der Schnittstelle 1.1 und haben darum höhere Versionen: „Beispiel-Hallo“ 0.3.0, „Beispiel-Fläche“ 0.4.0, „Beispiel-Zahnrad“ 0.2.0. Ein Programm mit 1.0 bekommt so kein Paket unter alter Nummer, das es nicht laden kann.
- Zugänglichkeit und Entformschräge: „Beide“ lädt das Netz nur noch einmal hoch, weil beide Richtungen sich einen Puffer teilen. Die beiden Dialoge nutzen einen gemeinsamen Dialogteil. Ein Neuversuch nach zu wenig Grafikspeicher läuft einmal nach 5 Sekunden und danach erst wieder nach einer Änderung am Modell. Die Textur wird freigegeben, sobald keine Zugänglichkeitsanalyse mehr sichtbar ist.
- Messen ist schneller: Große Körper und Freiformflächen liefern die erste Messung in einem Bruchteil der früheren Zeit, und Masse und Schwerpunkt von Körpern mit vielen gekrümmten Flächen rechnen auf mehreren Kernen. Eine Probe mit rund 500 Freiformflächen braucht statt gut 5 s nur noch knapp eine halbe Sekunde (auf einem Rechner mit vielen Kernen).
- Beim Ziehen einer Messauswahl bleiben die alten Werte stehen, bis die neuen da sind, und eine Auswahl findet ihre Flächen und Kanten nach einer Neuberechnung wieder.
- Volumen und Fläche im Eigenschaftenfeld zeigen drei Nachkommastellen (vorher zwei).
- Die Genauigkeit der Masse ist für neue Einstellungen „Niedrig“. Eine vorhandene Einstellungsdatei behält „Hoch“.
- Beim Ziehen über Körper und bei Mehrfachauswahl (Strg) leuchten jetzt alle Flächen der Körper in der Auswahlfarbe, nicht nur ihr Umriss (Netzkörper behalten den Umriss).
- Entf löscht bei Mehrfachauswahl alle gewählten Körper in einem Schritt (vorher nur den zuletzt gewählten), auch ausgeblendete und Netzkörper.
- Wer einen Schwerpunkt anlegen will, obwohl schon die höchste Zahl an Analysen da ist, bekommt jetzt eine Meldung.
- Querschnittanalyse: Die Berechnung der Schnittlinien bricht beim Weiterziehen ab und nutzt nur wenige Prozessorkerne, damit die Oberfläche flüssig bleibt.
- Querschnittanalyse: Messen über dem Schnitt ruckelt nicht mehr.
- Querschnittanalyse: Beim Laden bleiben alle sichtbaren Querschnitte sichtbar, es schneidet der erste.
- Querschnittanalyse: Das Auge am Ordner „Analyse“ blendet genau einen Querschnitt ein.
- Interferenz: Zeigt öfter ein Volumen und erkennt jetzt auch Berührungen an Rundungen und Freiformflächen.
- Interferenz: Netzkörper und ausgeblendete Körper werden mitgeprüft.
- Interferenz: Ab welcher Größe eine Überlappung zählt, wächst mit der gemeinsamen Fläche der Körper.
- Eigenschaften: Abmessungen und Position eines Körpers kommen aus seiner genauen Form. Ein Zylinder mit Radius 15 zeigt jetzt 30 statt 29,95. Bei Freiformflächen steht „≈“ vor den Abmessungen.
- Griffe unter der Maus sind deutlich zu erkennen: dickere Linie, größere Pfeile und Scheiben und ein heller Schein in der Auswahlfarbe, im hellen wie im dunklen Erscheinungsbild.
- Krümmungskämme und Isokurven ruckeln bei vielen Flächen nicht mehr. Sie liegen jetzt unter den Umrissen der Ebenen und den Schnittkonturen.
- Die Krümmung von Netzkörpern wird nur noch für die Krümmungskarte und den Minimalradius berechnet und je Netz gemerkt.
- Auf älterer Grafik lässt der Rückfall bei zu großen Modellen hintere Körper weg, statt alles grau zu zeichnen.
- Der Start ist schnell, auch beim ersten Start nach einer Grafiktreiber-Aktualisierung. Die Analyse wird im Hintergrund vorbereitet, solange steht in der Statuszeile und im Analysefenster „Analyse wird vorbereitet …“ und die Körper werden normal gezeichnet. Kann die Grafikkarte die Analyse nicht darstellen, steht dort „Analyse auf dieser Grafikkarte nicht verfügbar“.
- Die Analyse, die gerade geöffnet ist, wird zuerst vorbereitet. Nach einem Kaltstart, etwa nach einer Grafiktreiber-Aktualisierung, ist Zebra nach rund 2 s bereit statt nach rund 67 s. Die übrigen Analysen folgen danach im Hintergrund.
- Die Auswahl unter der Maus ist bei großen Modellen deutlich schneller.
- Die genauen Abmessungen eines Körpers sind schneller berechnet: Bei einem großen Körper mit vielen gekrümmten Flächen dauert es 61 ms statt 938 ms.

### Behoben

- Isokurven auf Drehflächen, deren Profilbogen auf der Achse endet (Spindeltorus), jetzt auch in der zweiten Richtung.
- Körper aus einem Bogen, der bis an die Drehachse reicht (Spindeltorus): Volumen und Oberfläche stimmen jetzt, die Darstellung ist geschlossen. Boolesche Operationen mit einem Zylinder um die Achse und Rundungen an der Bodenkante gelingen jetzt.
- Isokurven: Ein Fehler beim Nachschärfen an einer Ecke ist behoben. Gerade NURBS-Kanten tragen keine Rauschzähne mehr am Krümmungskamm, und ein leerer Schnitt zeichnet keine Linie mehr.
- Isokurven und Krümmungskamm: Eine ausgeblendete Analyse zeigt das Warnzeichen, wenn ihr Ziel verloren ist. Ein Abbruch behält die schon fertigen Flächen.
- Messen: Beim kürzesten Abstand fehlten manche Fußpunkte, streifende Berührungen von Körpern wurden nicht sicher erkannt, und über der Spitze eines Kegels stimmten die Werte nicht. Das ist behoben.
- Messen erkennt Kreise und Zylinder aus STEP-Dateien auch dann, wenn sie als NURBS gespeichert sind: Radius, Durchmesser und Abstand zweier Kreise werden angezeigt.
- Messen: Eine nicht ebene oder entartete Auswahl liefert einen Hinweis („Das Profil ist nicht eben.“, „Richtung nicht bestimmbar“) statt falscher Zahlen. Ein Profil ohne Tiefe zeigt „Das Profil hat keine Tiefe.“.
- STEP-Import: Eine Schale, deren Flächen nach innen zeigen, wird gedreht und zählt als geschlossener Körper, mit einer Warnung. Vorher galt sie als nicht geschlossen.
- Die Beschriftungen der Messwerte folgen jetzt einem Sprachwechsel sofort.
- Wenn eine Einstellung oder ein Material nicht gespeichert werden konnte (zum Beispiel weil die Datei nicht beschreibbar ist), meldet PlanoraCAD das jetzt, statt es zu verschweigen.
- Querschnittanalyse: Eine Freiformfläche, die sich nicht schneiden lässt, ließ vorher die ganze Kontur des Körpers wegfallen.
- 3D-Skizzen fangen nicht mehr an Körperecken, die im Querschnitt weggeschnitten sind.
- Eigenschaften: Wer die Position eines Körpers setzt, bekommt ihn genau dort, ohne Versatz von etwa 0,025 mm.
- Strg-Fang: Sichtbare Punkte gewinnen vor verdeckten, wenn sie fast gleich weit vom Zeiger liegen. Bei einem Rohr mit Schnitt von oben rastet der Zeiger auf dem Schnittkreis ein statt auf dem verdeckten Bodenkreis.
- Netz importieren: Ist eine andere Datei markiert, verschwindet die alte Prüfung. Wird eine Datei geändert und im offenen Fenster erneut gewählt, liest und prüft das Programm sie neu.
- Analysefenster: Holst du eine gelöschte Analyse mit Rückgängig oder Wiederholen zurück, während ihr Fenster offen ist, findet das Fenster sie wieder. Der Hinweis „gelöscht“ verschwindet, und OK legt keine zweite Analyse an.
- Beenden, während die Analyse noch vorbereitet wird, hängt nicht mehr. Das Programm schließt sofort, und was gespeichert werden muss, wird vorher gespeichert.
- Nach einem Update nutzt PlanoraCAD keine Grafikvorbereitung der alten Version mehr. Übrig gebliebene temporäre Dateien davon werden beim Start aufgeräumt.
- Rechner ohne Vulkan: Unter Windows (Grafik über DirectX 12, etwa ältere Intel-Grafik, virtuelle Maschinen oder Fernzugriff) waren Zebra, Krümmungskarte, Entformschräge und Zugänglichkeit „nicht verfügbar“; sie werden dort jetzt gezeichnet. Unter Linux mit OpenGL lässt sich die Zugänglichkeit jetzt ebenfalls aufbauen.

## 0.0.2-dev.6

### Neu

- Zeitleiste wie in Fusion: Unten im Fenster steht eine Leiste mit einem Eintrag je Schritt und einem Marker für das ganze Dokument; die Rückrollstellen je Körper und die Sperre beim Aufbauen gibt es nicht mehr. Neue Schritte entstehen vor dem Marker, spätere Schritte arbeiten mit dem neuen Stand weiter. Doppelklick auf einen Schritt bearbeitet ihn, der Marker springt dabei vorübergehend hinter ihn. Schritte lassen sich per Ziehen umordnen (verbotene Ziele zeigt die Leiste rot mit dem Grund), mehrere wählen und in Gruppen zusammenfassen; „Marker hierhin“ setzt den Marker hinter einen Schritt. Alle neuen Tasten (Anfang, zurück, vor, Ende, Abspielen, Marker hierhin, Gruppe erstellen) sind belegbar. Dateien mit Gruppen haben das Dateiformat 28, alle anderen bleiben unverändert; ältere Dateien mit Rückrollstellen öffnen sich mit einem Hinweis. Läuft unter Windows und Ubuntu.
- Messen (Prüfen → Messen, Taste I) wie in Fusion: Zwei Auswahlen (Punkte, Kanten, Flächen, Körper) zeigen Abstand, kürzesten Abstand, Winkel, Fläche, Länge, Radius und Durchmesser, mit Linien und Schildern im Modell. Eine zweite Einheit und die Genauigkeit lassen sich einstellen und bleiben gemerkt. Messen geht auch in einer offenen Skizze.
- Physisches Material: Im Fenster „Physisches Material“ stehen 52 Materialien (Metalle, 3D-Druck, Holz, Sonstiges), eigene lassen sich anlegen. Ein Material ziehst du auf einen Körper. Das Fenster „Eigenschaften“ zeigt Masse, Volumen, Trägheit und Hauptachsen, auch für mehrere Körper zusammen. „Prüfen → Schwerpunkt“ legt eine Analyse im Ordner „Analyse“ an. Der Werkstoff erscheint in Stückliste und Schriftfeld. Ein Körper ohne Material hat keine Masse und wird graublau gezeigt; fehlt einem Körper das Material, sagt die Schwerpunkt-Analyse, welchem.
- Erscheinungsbild (Taste A): Körper zeigen die Farbe ihres Materials mit einfachem Glanz. Im Fenster „Erscheinungsbild“ ziehst du Farben und Lacke auf einen ganzen Körper oder auf einzelne Flächen (Fläche vor Körper), „Eigene Farbe …“ legt eine neue an. „Erscheinungsbild entfernen“ im Kontextmenü nimmt sie wieder weg; die Masse bleibt davon unberührt.
- Zusatzmodule speichern ihre Daten im Dokument; Rückgängig gilt dafür wie für alles andere. Daten eines fehlenden Moduls bleiben erhalten und lassen sich mit „Daten entfernen …“ löschen. Module bringen Einträge im Modellbrowser, eigene Dialoge mit allen üblichen Bausteinen, einen Datei-Dialog und Befehle, die in der Tastenbelegung erscheinen.
- Arbeitsbereiche von Zusatzmodulen: Ein Modul kann eigene Bereiche mit Leiste, Baum und Zeichenfläche anbieten; der Umschalter oben wechselt zwischen Konstruktion, Zeichnung und diesen Bereichen. Zoomen, Verschieben, Gitter, Lineale, Auswahl und Fangen wie in Fusion macht PlanoraCAD selbst. Die Fläche lässt sich abdocken, Dialoge zeigen eine Vorschau.
- Zusatzmodule fügen sich ein wie eingebaute Befehle: in Menüs, Leiste, Kontextmenü und Statuszeile, mit eigener Einstellungsseite, Kopieren und Einfügen und mit Symbolen für helles und dunkles Aussehen. Sprache, Einheit und Dezimalzeichen folgen der Einstellung von PlanoraCAD.
- Zusatzmodule rechnen im Hintergrund: Lange Aufgaben eines Moduls laufen weiter, während du arbeitest. Die Statuszeile zeigt einen Balken mit „Abbrechen“; das Ergebnis wird ein eigener Rückgängig-Schritt. Passt es nicht mehr, weil du das Dokument inzwischen geändert hast, schreibt PlanoraCAD nichts.
- Zusatzmodule haben einen eigenen Datenordner für Einstellungen und Zwischenergebnisse. Im Fenster „Zusatzmodule“ siehst du, wie viel Platz er belegt, und kannst den Zwischenspeicher leeren. Beim Entfernen eines Moduls wird der Ordner gelöscht, ein Update behält ihn.
- Zusatzmodule lesen und schreiben auch große Dateien (über 64 MB) in Stücken; das Ziel wird erst am Ende ersetzt, eine halbe Datei bleibt nie zurück.
- Befehle eines Zusatzmoduls, die über mehrere Klicks offen bleiben, werden ein Rückgängig-Schritt. Strg+Z, ein Tabwechsel oder das Öffnen einer Skizze brechen sie ab, ohne Spur, wie in Fusion. Rückgängig-Schritte nennen auch Werte, etwa „Raster füllen: 400 Rechtecke“.
- Nach „Neu starten“ eines ausgefallenen Zusatzmoduls baut es seinen Stand aus dem offenen Dokument neu auf.
- Das Beispiel-Modul „Beispiel-Fläche“ (Version 0.3.0) zeigt das alles: „Raster füllen“ im Hintergrund, „Rechtecke verschieben“ (mehrmals ziehen, Eingabe übernimmt als ein Schritt, Esc verwirft), „Rechtecke importieren“ und „Rechtecke exportieren“ (mit Datum und Uhrzeit im Kopf), die zuletzt benutzte Gitterweite im Datenordner.
- Zusatzmodule können Körper ins Modell setzen (Recht „Modell ändern“, beim ersten Gebrauch fragt PlanoraCAD nach): aus einem Profil extrudiert oder gedreht, aus einer STEP-Datei oder aus einem Netz. Ein solcher Körper ist ein gewöhnlicher Körper: Du kannst ihn verschieben, mit anderen verrechnen, bohren, verrunden, in die Stückliste nehmen und exportieren. Er hat einen eigenen Eintrag im Verlauf mit dem Symbol des Moduls, ein Befehl ist ein Rückgängig-Schritt. Doppelklick oder „<Name> bearbeiten“ öffnet den Dialog des Moduls und ersetzt den Körper in einem Schritt; Name, Farbe, Ordner und Bemerkung, die du selbst geändert hast, bleiben dabei stehen. Skizzen und Features auf seinen Flächen halten, solange das Modul die Kontur gleich aufbaut. Fehlt das Modul, bleibt der Körper benutzbar; ein Hinweis am Körper sagt, dass Bearbeiten erst wieder mit dem Modul geht. Dateien mit solchen Körpern haben das Dateiformat 26, alle anderen bleiben unverändert.
- Zusatzmodule können Körper lesen (Hülle, Volumen), Abstand und Überschneidung zweier Körper messen, Körper hervorheben, im Modell einen Körper wählen lassen und ein Skizzenprofil über eine stabile Kennung wiederfinden. Das Beispiel-Modul „Beispiel-Zahnrad“ zeigt das: ein Stirnrad erzeugen und per Doppelklick bearbeiten, „Abstand prüfen“ für zwei Körper.
- Zusatzmodule, Schnittstelle 1.0: Die Schnittstelle ist jetzt festgeschrieben (`planora:plugin@1.0.0`, im Manifest `api = "1.0"`). Spätere 1.x-Versionen fügen nur hinzu und brechen nichts. Neu sind feste Kennungen für Fehler, auf die ein Modul reagieren kann (darunter `cancelled`, wenn eine Modellrechnung abgebrochen wird, und `service-unavailable`); der Export `shutdown` heißt `on-shutdown`.
- Werkzeuge für Modul-Entwickler, auch ohne PlanoraCAD-Quellcode, unter Windows und Ubuntu: das SDK `planora-plugin` (Rust) und der Cargo-Befehl `cargo planora` mit `new` (Modul anlegen), `build`, `check` (prüft das Modul wie PlanoraCAD beim Laden, auch auf einem Build-Server) und `pack` (packt die `.pcplugin`). Mit dem Test-Host lassen sich Module mit `cargo test` prüfen. Die Crates sind für crates.io vorbereitet, aber noch nicht dort veröffentlicht; bis dahin kommen sie aus dem Repository (`cargo planora new` mit `--sdk-git`).
- Entwicklermodus (Einstellungen → Plug-ins): Im Fenster „Zusatzmodule“ lädt „Aus Ordner laden …“ ein Modul direkt aus seinem Bauordner, ohne es zu installieren. „Neu laden“ startet es neu; auf Wunsch lädt es sich nach jedem Bauen selbst neu. Ein Entwicklungs-Modul darf dieselbe Kennung haben wie ein installiertes und hat eigene Daten, Einstellungen und Rechte.
- Protokoll je Zusatzmodul („Protokoll …“ im Fenster „Zusatzmodule“): Einträge des Moduls, Fehler, Entscheidungen zu Rechten, Zeitüberschreitungen und Abstürze, mit Filter, Suche, „Leeren“ und „Kopieren“. Stürzt ein Entwicklungs-Modul ab, steht im Protokoll ein Aufrufstapel mit Funktionsnamen, Datei und Zeile (dafür braucht der Bau Debug-Angaben).
- Lizenzen von Zusatzmodulen: Das Fenster „Zusatzmodule“ zeigt je Modul die Lizenzen aller enthaltenen Bibliotheken mit dem Lizenztext. Ältere Pakete ohne Liste zeigen „keine Angaben“.
- Das Beispiel-Modul „Zahnrad“ zeigt jetzt fast alles an einem Modul, darunter „Gegenrad einfügen“ im Kontextmenü, eine Einstellungsseite und „Zahnradsatz aus Liste“ als Hintergrundaufgabe mit „Abbrechen“.

### Geändert

- Zusatzmodule: PlanoraCAD lädt nur noch Module für die Schnittstelle 1.0 (ab 1.0 gilt: Version 1.y lädt jedes Modul für 1.x mit x ≤ y; ein Bruch kommt nur mit 2.0). Module für 0.x laden nicht mehr, bleiben aber im Fenster „Zusatzmodule“ sichtbar, sind aus und sagen, dass eine neue Fassung nötig ist; der Katalog zeigt das statt „Installieren“. Ihre Entwickler müssen sie neu bauen.
- Die Verlaufsleiste heißt jetzt Zeitleiste und zeigt immer alle Schritte statt nur die des gewählten Körpers. Der Baum links zeigt Körper hinter dem Marker als „nicht berechnet“. Strg+Z bricht zuerst Laufendes ab (offenes Bearbeiten, Plug-in-Dialog, Ziehen), dann macht es Rückgängig.

### Behoben

- Kopieren und Einfügen über die Zwischenablage des Systems ging seit der neuen Oberflächenbibliothek nicht mehr. Es geht wieder.
- Die Laufzeit der Zusatzmodule (wasmtime) ist auf 50.0.4 aktualisiert; das schließt 15 bekannte Sicherheitslücken.

## 0.0.2-dev.5

### Neu

- Zusatzmodule (Plug-ins): PlanoraCAD lässt sich jetzt durch kleine Zusatzprogramme erweitern. Unter „Datei → Zusatzmodule“ öffnet sich ein eigenes Fenster (es lässt sich wie die anderen Fenster abdocken): links die Liste der installierten Module, rechts Beschreibung und Rechte. Ein Modul kann hier ein- und ausgeschaltet, aktualisiert und entfernt werden. Stürzt ein Modul ab, läuft PlanoraCAD weiter, und das Modul lässt sich neu starten.
- Zusatzmodule installieren: aus einer Datei oder über den Link zu einem GitHub-Repository. Das Programm prüft einmal am Tag, ob es Neuerungen gibt, und lädt sie erst, wenn du auf „Aktualisieren“ klickst.
- Katalog: Im Fenster „Zusatzmodule“ gibt es einen Reiter „Katalog“ mit einer Auswahl an Modulen zum Aussuchen und Installieren. Beim ersten Start weist ein Hinweis darauf hin.
- Rechte der Zusatzmodule: Ein Modul bekommt nur die Rechte, die du ihm erlaubst. Beim ersten Gebrauch fragt PlanoraCAD nach, du wählst „Erlauben“, „Nur diesmal“ oder „Ablehnen“ und kannst die Entscheidung später zurücknehmen. Wird ein Modul entfernt, verschwinden auch seine Rechte. Bei einem Update bleiben sie nur, wenn Autor, Herkunft und Netzadressen gleich geblieben sind.
- Fenster merken: PlanoraCAD öffnet sich so, wie du es zuletzt geschlossen hast, also mit derselben Größe und Lage, auch maximiert und auf dem richtigen Bildschirm (wie in Fusion). Eine nicht mehr vorhandene Lage, etwa nach dem Abstecken eines Bildschirms, wird abgefangen. Unter Linux mit Wayland wird die Lage nicht gespeichert.
- Absturzbericht: Endet das Programm ohne Bericht, etwa weil es von außen beendet wurde, zeigt der nächste Start den Hinweis „unerwartet beendet“. „Als Rückmeldung öffnen“ hängt jetzt die letzten Schritte und das Protokoll an, damit sich nachvollziehen lässt, was zuletzt passiert ist. Es wird nichts ohne dein Zutun gesendet.
- Konstruktionsebenen haben Ziehgriffe wie in Fusion: einen Pfeil für den Abstand der Versatzebene und einen Drehpfeil für den Winkel. Die Tangentialebene hat einen Drehpfeil am Berührpunkt, mit dem sie sich um die Achse der Fläche dreht.
- Skizze, Rundung: Am Bogen sitzt ein Griff für den Radius, den du ziehen kannst. Die Fase hat einen Griff je Abstand und startet bei einem Fünftel der kürzeren Linie.
- Rückmeldung im Feld: Wenn ein Wert nicht passt, steht am Feld der Grund: „Wert zu klein“ (unter 0,01 mm), „Wert zu groß“ oder „Passt hier nicht“ (zum Beispiel bei einem unmöglichen Fasenwinkel). Zieht man einen Griff über die Grenze, bleibt der Wert am größten passenden Stand, und die Vorschau bleibt sichtbar.
- Skizze: Lehnt PlanoraCAD das Ziehen an einem Muster ab, nennt die Meldung den Grund, zum Beispiel „Die Richtungslinien des Musters sind parallel.“, und die Statuszeile zeigt „Nicht lösbar: …“. Die Meldung wechselt mit der Sprache der Oberfläche.
- Zeichnungen: Schnitte und Ansichten gelingen jetzt auch bei Körpern in allgemeiner Lage, etwa bei schräg durchbohrten Kugeln, Kegeln oder Zylindern, die vorher abgelehnt wurden. Verdeckte Kanten sind gestrichelt, die Kegelspitze erscheint ohne Streifen.
- Stückliste: Sie zählt nur noch eingeblendete Körper. Fehlen welche, steht unter der Zeichnung und im Fenster „Blattangaben“ der Hinweis „N ausgeblendete Körper sind nicht in der Stückliste.“

### Geändert

- Bedienung wie in Fusion: In Erzeugen-, Bearbeiten- und Ebenen-Fenstern bricht Esc ab und Enter bestätigt, auch direkt im Zahlenfeld. Das gilt jetzt auch für Verrunden/Fase, Maß bearbeiten, Neue Zeichnung, Netz-Import, SVG, DXF und Leinwand einfügen, Isoparametrische Kurve und Profil drehen. In den Blattangaben bleibt Enter bewusst ohne Wirkung, weil das Fenster viele Textfelder hat.
- Skizze: Esc beendet ein Zeichenwerkzeug, wenn noch nichts gesetzt wurde. Esc oder Rechtsklick nimmt beim Ziehen eines Griffs nur den Zug zurück. Ein Zug beginnt erst nach wenigen Pixeln Mausbewegung, ein reiner Klick setzt wie bisher.
- Umbenennen (Baum, Gruppe, Zeichnungsliste): Das Namensfeld hat sofort den Fokus, und der Name ist markiert.
- Während „Skizze erstellen“ oder „Skizzenebene neu festlegen“ auf einen Klick wartet, ruhen Rückgängig und Wiederholen. Ein bloßes Öffnen einer Skizze setzt keinen Punkt „•“ mehr an den Reiter.
- Gezogene Werte werden gerundet wie in Fusion: Längen auf 0,01 mm (Zoll auf 0,001), Winkel auf 0,1°.
- Felder am Zeiger weichen auf die andere Seite aus, wenn sie sonst eine schwebende Leiste verdecken würden.
- Ausgeblendete Körper: Sie erscheinen nicht mehr in Zeichnungsansichten, Vorschaubildern und im Export (PDF, DXF, SVG). Maße und Positionsnummern an ausgeblendeten Körpern ruhen, werden nicht mehr rot gemeldet und stehen in den Listen grau mit „Körper ausgeblendet“. Wieder eingeblendet ist alles zurück. In Schnittansichten gilt dasselbe.
- Skizzen mit Mustern rechnen schneller, vor allem mit Bögen: Eine Skizze mit 200 Bögen braucht nur noch etwa 1 ms statt 194 ms. Das Ziehen von Kurven in großen Skizzen ist etwas flüssiger.
- Ebenen: Drei fast auf einer Geraden liegende Punkte werden für „Ebene durch drei Punkte“ abgelehnt. Die Mittelebene zweier fast paralleler Ebenen liegt jetzt in der Mitte, nicht mehr unter Umständen weit entfernt.
- Neuere Oberflächenbibliothek (egui 0.37) und aktualisierte Programmbausteine. Die Oberfläche sieht aus wie vorher; im Parameterfenster rollt eine neue Zeile ganz ins Bild.

### Behoben

- Beim Schneiden gekrümmter Körper entstanden an Kegelspitzen kleine Streifen im Netz. Sie sind beseitigt.
- Wurde ein Körper ausgeblendet, gingen die Schnittmaße später sichtbarer Körper verloren. Das passiert nicht mehr.
- Der Hinweis „Erst eine Ebene … wählen“ blieb nach dem Wahlmodus stehen. Er verschwindet jetzt.
- Der Export zeichnete ausgeblendete Körper mit; er lässt sie jetzt weg wie der Bildschirm.
- Ein gezogener Wert zeigte im Feld einen langen Zahlenrest wie „20,990000000000002“. Jetzt steht dort „20,99“.

## 0.0.2-dev.4

### Neu

- „Name für Zeichnungen“: Neues Feld in „Datei → Einstellungen …“ unter „Projekte“. Dieser Name steht in neuen Zeichnungen unter „Erstellt“. Ab Werk ist das Feld leer; der Windows-Benutzername wird nicht mehr genommen. Zeichnungen, die es schon gibt, behalten ihren Eintrag.
- Absturzbericht: Unter Windows schreibt das Programm jetzt auch bei harten Abstürzen (etwa Zugriffsfehler oder Stapelüberlauf) einen Bericht, nicht nur bei einem Rust-Absturz.

### Geändert

- Skizze, Rundung: Das Radiusfeld startet wie in Fusion mit einem Radius aus der kürzeren der beiden Kurven. Die Maus ändert den Radius nicht mehr; getippt wird wie bisher.
- Versionen: Der Hauptzweig heißt auf Englisch jetzt „Main“ (wie in Fusion). In den Dateien bleibt er „Haupt“, alte Dateien ändern sich nicht. Ein neuer Zweig darf nicht „Haupt“ oder „Main“ heißen.
- „Skizze erstellen“: Eine eigene Taste wirkt jetzt auch bei offener Skizze (sie wird erst geschlossen), und „Letzten Befehl wiederholen“ kennt den Befehl.

### Behoben

- Blattangaben: Die Felder springen nicht mehr nach oben, wenn eine Warnung wie „Eigentümer fehlt“ beim Tippen verschwindet. Vorher landete der nächste Klick leicht im falschen Feld.
- Schnittansicht: Ein Klick knapp neben eine Ansicht beginnt die Schnittlinie trotzdem. Ein Klick ins Leere sagt jetzt, dass er in keiner Ansicht liegt, statt „nur aus gerader Ansicht“.
- Skizze: Esc beendet „Projizieren“ samt seiner Meldung „Nichts Neues …“; vorher blieb sie stehen.
- „Skizze erstellen“: Offene Fenster für DXF, SVG und Leinwand gehen beim Start zu, der Wahlmodus endet beim Wechsel in die Zeichnung, und eine sichtbare Grundebene geht vor einer, die nur für die Wahl eingeblendet ist.

## 0.0.2-dev.3

### Neu
- Skizzen: „Skizze erstellen“ wie in Fusion. Das Symbol steht vorn in der Werkzeugleiste unten, im Menü „Erzeugen“ ersetzt es die vier Einträge „Skizze auf …“. Ist nichts gewählt, erscheinen die drei Grundebenen halbdurchsichtig (auch wenn „Ursprung“ ausgeblendet ist), und ein Klick auf eine Ebene oder ebene Fläche legt die Skizze an. Esc bricht ab. Mit einer gewählten Ebene oder Fläche startet die Skizze sofort. Eine Taste lässt sich in den Einstellungen belegen.
- Skizzen: Zeichnen und Prüfen wie in Fusion. Neu sind die Mittelpunktlinie (erster Klick ist die Mitte, die getippte Länge gilt für die ganze Linie), die Übergangskurve unter „Bearbeiten → Ändern“ (verbindet zwei Enden glatt, wahlweise nur in der Richtung oder auch in der Krümmung) und der Krümmungskamm (Rechtsklick auf eine Kurve, Dichte und Maßstab einstellbar). Der Bogen „Mittelpunkt“ folgt der Richtung der Maus in beiden Drehrichtungen, und beim Bemaßen zweier Linien wählt die Lage des Zeigers zwischen Winkel und Gegenwinkel.
- Skizzen: Kreis, Polygon und Rechteck haben in der 3D-Skizze jetzt dieselben Felder am Zeiger wie in 2D. Die Felder nehmen keinen Mausklick an, ein Klick setzt den Punkt wie sonst. Der Kreis „2 Tangenten“ fragt den Radius, das Polygon über eine Kante Länge, Winkel und Seitenzahl.
- Skizzen: Oben im Skizzenfeld steht der Status (unterbestimmt, bestimmt, Widerspruch, nicht gelöst). Eine ganz bestimmte Skizze zeigt im Baum ein rotes Schloss. „Skizze berechnen“ rechnet die ganze Skizze neu. „Unterbestimmte finden“ listet, was sich noch bewegen lässt; ein Klick auf die Zeile holt das Element ins Bild.
- Skizzen: Löschst du einen Körper, auf den sich projizierte Kurven beziehen, bleibt die Skizze jetzt stehen und zeigt eine Warnung. Der Dialog „Verlorene Projektionen“ verknüpft die Kurven neu, löst sie oder löscht sie.
- Skizzen: Große Skizzen rechnen viel schneller. Ziehst du in einer Kette aus 200 Kurven in 3D einen Punkt, rechnet sie etwa 0,03 s pro Mausbewegung statt über 30 s, eine DXF-Datei mit 1000 Bögen in etwa 0,01 s statt in über 2 Minuten. Kleine Skizzen rechnen wie vorher.
- Skizzen: Löschst du eine Linie oder eine andere Kurve (Entf oder das X in „Unterbestimmte finden“), gehen ihre freien Endpunkte samt Maßen mit, wie in Fusion. Punkte, die noch eine andere Kurve benutzt, eingezogene Punkte (etwa ein Ursprung aus „3D-Geometrie einbeziehen“) und die Mitte eines Kreismusters bleiben stehen.
- Skizzen mit einem Krümmungskamm, einer Übergangskurve, die am Ende in der Richtung der anschließenden Kurve verläuft, einem glatten Ellipsenbogen oder einem Gegenwinkel (der Ergänzungswinkel zu 180°) werden im neuen Dateiformat 21 gespeichert und lassen sich von älteren Programmversionen nicht öffnen. Dasselbe gilt für eine Datei mit einer projizierten Kurve, deren Quelle gelöscht ist oder im Verlauf hinter der Skizze steht. Alle anderen Dateien bleiben unverändert. Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.
- Skizzen: Kopieren, Ausschneiden und Einfügen (Strg+C, Strg+X, Strg+V) in der Skizze, auch in eine andere Skizze oder ein anderes Dokument. Die Kopie hängt nach dem Einfügen am Zeiger und lässt sich verschieben; beides zusammen ist ein Schritt in „Rückgängig“.
- Skizzen: „Als DXF speichern“ im Rechtsklickmenü einer Skizze im Baum. Du wählst die Einheit und ob projizierte Geometrie und Konstruktionsgeometrie mitkommen. Nur ebene Skizzen gehen.
- Skizzen: Skizzengruppen im Baum. Mit Strg-Klick mehrere Skizzen wählen, „Gruppe erstellen“, per Ziehen ordnen, mit einem Auge die ganze Gruppe ausblenden.
- Skizzen: Die Höhe eines Textes nimmt eine Formel mit Parametern, und im Text steht `{Name}` für den Wert eines Parameters. Löschst du einen Parameter, der nur im Text vorkommt, fragt das Programm vorher nach. Ein Text hat außerdem einen Drehgriff, und sein Rahmen wächst mit, wenn der Text nicht mehr hineinpasst.
- Skizzen: Neu im Klappmenü „Projizieren/Einschließen“ sind „Drehprofil“ (der Umriss eines Körpers, um eine Achse in die Skizzenebene gedreht) und „Isoparametrische Kurve“ (U- und V-Linien einer Körperfläche als 3D-Kurven).
- Skizzen mit Gruppen, einer Höhenformel, einem Drehprofil oder einer Isokurve werden im neuen Dateiformat 22 gespeichert; ältere Programmversionen melden „zu neu“. Alle anderen Dateien bleiben unverändert. Windows und Ubuntu verhalten sich gleich.
- Skizzen: Anzeige wie in Fusion. Körper verdecken jetzt Skizzenlinien, Profile, Konstruktionsebenen und das Raster, auch bei geöffneter Skizze. Neu ist der Haken „Slice“, der alles zwischen Kamera und Skizzenebene wegschneidet. Die Haken für die Anzeige (Skizzenraster, Fang, Slice, Profil, Punkte, Maße, Abhängigkeiten, Konstruktion, Projiziert) stehen hinter einem Symbol neben dem Skizzennamen. Skizzenraster und Fang gelten für alle Skizzen, die übrigen Haken je Skizze und werden mit ihr gespeichert. Jedes Umschalten steht im Verlauf des Dokuments; bei offener Skizze nimmt Strg+Z nur die Zeichenschritte zurück, die Haken erst nach dem Beenden der Skizze. Für jeden gibt es einen Befehl ohne feste Taste.
- Skizzen: Fertige Skizzen lassen sich in 3D anklicken; ein Rechtsklick bietet „Skizze bearbeiten“, „Maße anzeigen“ und „Ausblenden“. „Maße anzeigen“ gibt es auch im Menü der Skizze im Baum. In den Fenstern „Ebene unter Winkel“ und „Ebene durch drei Punkte“ kannst du Skizzenlinien und Skizzenpunkte anklicken. Beim Ziehen an einem Drehgriff steht der Winkel neben dem Zeiger.
- Skizzen mit einem abweichenden Anzeigehaken werden im neuen Dateiformat 23 gespeichert; ältere Programmversionen melden „zu neu“. Alle anderen Dateien bleiben unverändert.
- Skizzen: Fertige Skizzen mit sehr vielen Kurven bleiben flüssig (rund 20-mal schneller pro Bild in einer Skizze mit 250 Texten), und große Skizzen mit Mustern rechnen schneller.

### Behoben
- Ein Absturz beim Tippen in den Feldern am Zeiger (etwa Strg+A im Winkelfeld des Polygons in der 3D-Skizze) ist behoben.

## 0.0.2-dev.2

### Neu
- Fenster abdocken: Dialoge, der Feature-Baum, die rechte Spalte und das Skizzenfeld lassen sich über das Symbol in ihrer Kopfzeile in ein eigenes Fenster lösen, zum Beispiel auf einen zweiten Bildschirm. Mit demselben Symbol kehren sie zurück; die Lage wird gemerkt.
- Neuer Installer im Look des Programms (Graphit-Stil) mit großem Wechselbild beim Installieren. Die Wahl „Nur für mich“ oder „Für alle Benutzer“ und die stillen Updates bleiben wie bisher.
- Skizzen: 3D-Skizze wie in Fusion. Mit dem Haken „3D-Skizze“ in der Skizzenpalette zeichnest du Linien, Bögen, Splines, Kreise, Rechtecke, Ellipsen, Punkte, Text und Kegelschnitte frei im Raum. Eine Triade zeigt die Zeichenebene: Ein Klick auf eine ihrer Ebenen oder Alt wechselt die Ebene, die Drehbögen (oder Tab und ein getippter Winkel) drehen sie, Pfeil hoch sperrt die Lage und hebt den Punkt nur noch in die Höhe; alle drei Tasten sind belegbar. Die Abhängigkeiten aus Fusions 3D-Liste und die Maße Abstand, Länge, Radius, Durchmesser und Winkel wirken auch auf 3D-Kurven; für Linien entlang Z gibt es „Parallel zu Z“. Unter „Projizieren/Einbeziehen“ sind neu „3D-Geometrie einbeziehen“ (Kanten, Flächen, Ecken, Konstruktionsebenen und -achsen, Kurven anderer Skizzen in Raumlage, lila und verknüpft), „Auf Fläche projizieren“ (Nächster Punkt oder Entlang Vektor) und „Schnittkurve“. „Verschieben/Kopieren“ hat in einer 3D-Skizze Z-Abstand, X- und Y-Winkel. Projizieren und Schneiden nehmen 3D-Kurven als Quelle. 3D-Kurven ergeben keine Profile, und Stutzen, Rundung, Versatz, Muster, Spiegeln und Skalieren gehen an ihnen nicht. Skizzen mit 3D-Inhalt werden im neuen Dateiformat 20 gespeichert und lassen sich von älteren Programmversionen nicht öffnen. Alle anderen Dateien bleiben unverändert, und 2D-Skizzen rechnen so schnell wie vorher. Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.
- Skizzen: DXF und SVG einfügen, Leinwand wie in Fusion. Das neue Menü „Einfügen“ hat „DXF einfügen …“, „SVG einfügen …“ und „Leinwand …“. DXF-Dateien aus anderen Programmen kommen in der richtigen Größe in die Skizze (Einheit aus der Datei, sonst aus den Einstellungen), wahlweise als eine Skizze oder eine Skizze je Layer; die Geometrie bleibt frei und lässt sich bemaßen. SVG-Dateien werden fest eingefügt und lassen sich mit Feldern oder Griffen verschieben, drehen, spiegeln und skalieren. Eine Leinwand legt ein PNG-, JPG- oder TIFF-Bild mit einstellbarer Deckkraft auf eine Ebene oder ebene Fläche; im Baum gibt es den Ordner „Leinwände“ mit Auge, und „Kalibrieren“ stellt das Bild über zwei Punkte auf das richtige Maß. Fremde und kaputte Dateien werden im Hintergrund gelesen, lassen sich abbrechen und hinterlassen bei Fehlern nichts. Dokumente mit einer Leinwand oder mit eingeschaltetem Kontrollpunktrahmen werden im neuen Dateiformat 19 gespeichert und lassen sich von älteren Programmversionen nicht öffnen. Alle anderen Dateien bleiben unverändert. Im Abhängigkeitsbefehl wirkt „Fest“ jetzt schon beim ersten Klick, wie die Fixierung in Fusion; „Fixierung aufheben“ löst feste Punkte und Kurven wieder (auch die fest eingefügten SVG-Kurven). Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.
- Skizzen: Text wie in Fusion. „Erzeugen → Text“ zieht mit zwei Klicks einen Rahmen auf; im Skizzenfeld tippst du den Text und wählst Schriftart, Fett, Kursiv, Höhe, Zeichenabstand, Winkel, Umkehren und Ausrichtung, mit Vorschau. Mit „Text auf Pfad“ steht der Text auf einer Kurve, etwa oben auf einem Kreis, und folgt ihr; „An Pfad anpassen“ verteilt ihn über die ganze Länge. Die Buchstaben sind Profile mit Löchern: Ein Klick beim Extrudieren wählt den ganzen Text, Strg+Klick einen Buchstaben. Ein Doppelklick öffnet den Text wieder, „Text auflösen“ macht feste Kurven daraus. Fehlt eine Schrift auf dem Rechner, nimmt das Programm Montserrat und sagt es; der Name der Schrift bleibt erhalten. Skizzen mit Text werden im neuen Dateiformat 18 gespeichert und lassen sich von älteren Programmversionen nicht öffnen. Alle anderen Dateien bleiben unverändert. Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.
- Skizzen: Projizieren, Schneiden und Silhouette wie in Fusion. „Projizieren“ (Taste P) nimmt Kanten, Flächen oder ganze Körper, mit Filter und Schalter „Projektionsverknüpfung“; die lila Kurven folgen dem Körper, bleiben bei verlorenem Bezug an ihrer letzten Stelle stehen (die Skizze zeigt eine Warnung) und lassen sich mit „Verknüpfung aufheben“ lösen. „Schneiden“ legt die Schnittkurven von Skizzenebene und Körper in die Skizze, „Silhouette“ den Umriss gekrümmter Flächen. Neu sind auch fünf Konstruktionsebenen (Versatz, unter Winkel, Mitte, durch drei Punkte, Tangential) im Menü „Konstruieren“, Skizzen auf diesen Ebenen und „Skizzenebene neu festlegen“. Skizzen, Konstruktionsebenen und die Grundebenen im Ordner „Ursprung“ lassen sich wie Körper mit dem Auge im Baum (oder Taste V) aus- und einblenden, auch ganze Ordner; die Sichtbarkeit wird mit der Datei gespeichert. Eingeblendete Grundebenen lassen sich in der Ansicht wählen. Dateien mit Ebenen, den neuen Projektionen oder etwas Ausgeblendetem werden im Format 16 gespeichert und lassen sich von älteren Programmversionen nicht öffnen; alle anderen bleiben unverändert. Alte Kantenkopien auf nicht mehr vorhandene Kurven werden beim Laden verworfen. Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.
- Skizzen: Zwei neue Kurven wie in Fusion. Der „Spline mit Kontrollpunkten“ wird von Punkten nur angezogen (Grad 5 oder 3), der „Kegelschnitt“ geht von Start zu Ende über einen Scheitel, mit Rho als Maß für die Fülle. Beide stehen im Klappmenü des Spline-Knopfs, lassen sich stutzen, dehnen, abrunden, kopieren und mustern und haben Griffe zum Ziehen.
- Skizzen: Am Spline durch Stützpunkte gibt es Tangentengriff und Krümmungsgriff. Mit ihnen legst du Richtung und Krümmung an einem Stützpunkt fest, auch mit Maßen und Abhängigkeiten. Ein Spline mit Kontrollpunkten lässt sich auf Grad 5 oder 3 stellen, und „Kontrollpunkt einfügen“ fügt einen Punkt ohne Formänderung ein.
- Skizzen: „Glatt“ gilt jetzt auch am Bogen, am Kegelschnitt und zwischen Splines mit stetiger Krümmung, nicht mehr nur tangential. Ein älteres Glatt an einem Bogen bleibt, wie es war.
- Skizzen: Projizierte Freiformkanten werden meist nicht mehr übersprungen, sondern feste Splines, die dem Körper folgen. „Schneiden“ geht jetzt auch am schrägen Kegel (Ellipse, Parabel, Hyperbel).
- Skizzen mit Spline mit Kontrollpunkten, Kegelschnitt, projizierter Freiformkante oder Griffen werden im neuen Dateiformat 17 gespeichert und lassen sich von älteren Programmversionen nicht öffnen. Alle anderen Dateien bleiben unverändert.
- Skizzen: Muster wie in Fusion. „Rechteckige Anordnung“ legt Kopien in zwei Richtungen mit Anzahl und Abstand an, „Kreisförmige Anordnung“ um eine Mitte, voll, über einen Winkel oder symmetrisch. Du siehst die Kopien vorab, kannst einzelne abwählen und das Muster später wieder öffnen oder über die Maße ändern; ändert man die Vorlage, folgen die Kopien. Ein Muster hat höchstens 900 Plätze, die Vorlage mitgezählt, und alle Kopien zusammen höchstens 3600 Kurven. Der ältere Knopf „Muster …“ im Skizzenfeld (Kopien mit Versatz) heißt jetzt „Lineares Muster …“.
- Skizzen: Die Skizzenbemaßung (Taste D) sucht sich das passende Maß selbst: direkt, waagerecht oder senkrecht je nach Lage des Zeigers, Durchmesser, Radius, Halbachse oder Winkel. Gegen eine Mittellinie entsteht ein Durchmessermaß; Tab oder der Knopf „Ø/R“ wechselt zwischen Durchmesser und Radius. Ein Doppelklick auf den Maßtext in der Zeichnung öffnet sein Feld.
- Skizzen: Drei neue Abhängigkeiten, „Konzentrisch“, „Kollinear“ und „Glatt“, mit Knöpfen im Skizzenfeld; alle lassen sich in den Einstellungen belegen.
- Skizzen: Das Langloch „Gesamt“ merkt sich die Gesamtlänge als eigenes Maß. Der Rasterfang bindet an einen Punkt, der schon auf dem Rasterpunkt liegt, statt einen zweiten daraufzulegen.
- Skizzen mit einem Muster oder einer der neuen Abhängigkeiten werden im neuen Dateiformat 15 gespeichert und lassen sich von älteren Programmversionen nicht öffnen. Alle anderen Dateien bleiben unverändert.
- PlanoraCAD spricht jetzt Deutsch und Englisch. Beim ersten Start nimmt das Programm die Sprache von Windows; gibt es sie nicht, ist es englisch. Unter „Datei → Einstellungen …“ lässt sich die Sprache wechseln, alle Texte wechseln sofort mit. Auf einem deutschen Windows bleibt alles wie bisher.
- Zahlen erscheinen in der Sprache des Programms: deutsch mit Komma (38,8), englisch mit Punkt (38.8). Eintippen geht in beiden Sprachen mit Komma und mit Punkt.
- Beim Exportieren einer Zeichnung kannst du eine andere Sprache für die Zeichnung wählen, zum Beispiel eine englische Zeichnung aus dem deutschen Programm.
- Weitere Sprachen lassen sich ohne Programmieren hinzufügen: eine Textdatei je Sprache in den Ordner `languages` legen. Wie das geht, steht auf Englisch in `docs/uebersetzen.md`.
- Rückmeldung und Absturzbericht: Das Formular und die Vorlage öffnen sich in der Sprache des Programms. Protokoll und Absturzbericht sind immer englisch.
- Maßeinheit Zoll: Unter „Datei → Einstellungen …“ lässt sich „Zoll“ statt „Millimeter“ wählen. Längen, Flächen und Volumen erscheinen dann in in, in² und in³, und eingetippte Zahlen gelten als Zoll. Hinter einer Zahl darf ein Zeichen stehen („2 in“, „50mm“), so lassen sich Einheiten mischen. Gespeicherte Formeln behalten ihren Wert. Jede Zeichnung hat ihre eigene Einheit; eine Zeichnung in Zoll trägt den Vermerk „Maße in Zoll“. Beim Umstellen gehen noch nicht bestätigte Eingaben in offenen Fenstern verloren.
- Skizzen zeichnen wie in Fusion: Beim Zeichnen stehen Felder neben dem Zeiger (Länge und Winkel, Breite und Höhe, Durchmesser, Radius und Öffnungswinkel, Halbachsen). Was du eintippst, wird festgehalten und beim Setzen zu einem Maß; Zahlen, Einheiten, Parameter und Formeln gehen wie sonst. Enter setzt den Punkt, ein Linienzug endet mit Esc oder Doppelklick. Der Zeiger rastet jetzt auch an Mittelpunkten, Schnittpunkten, Kreismitten und dem Ursprung ein, gestrichelte Hilfslinien zeigen die Verlängerung vorhandener Punkte. Waagerecht, senkrecht, parallel, rechtwinklig und tangential entstehen von selbst, ein Zeichen zeigt es schon vor dem Klick; mit gedrückter Strg-Taste bleibt alles aus. Neu sind ein Skizzenraster mit Fang, der Knopf „Blick auf“, das Aufziehen eines Rahmens zum Auswählen (von links nach rechts: ganz enthalten, von rechts nach links: auch berührt), die Kettenauswahl per Doppelklick und das Ziehen ganzer Kurven. Alte Dateien bleiben unverändert. Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.
- Skizzen wie in Fusion: Jede eingeschlossene Fläche ist ein eigenes Profil, auch wenn sich Linien kreuzen oder ein Kreis im Rechteck liegt. Die Profile sind in der Skizze hell eingefärbt und lassen sich beim Extrudieren und Drehen in der Ansicht anklicken; mehrere gewählte Profile ergeben einen oder mehrere Körper. Neu sind die Werkzeuge Stutzen (Taste T), Dehnen und Brechen unter „Ändern“ sowie der Ellipsenbogen, der beim Stutzen und Brechen einer Ellipse entsteht. Lose Linien stören nicht mehr und müssen nicht erst gelöscht werden. Alte Projekte ergeben dieselben Körper wie vorher. Eine Skizze mit Ellipsenbogen kann ältere Programmversionen nicht mehr öffnen.
- Skizzen: mehr Arten zu zeichnen, wie in Fusion. Rechteck, Kreis und Bogen gibt es jetzt in mehreren Varianten, zum Beispiel das Rechteck von der Mitte aus, den Kreis durch drei Punkte oder an drei Kurven anliegend und den Bogen, der glatt an eine Linie anschließt. Neu sind außerdem das Polygon mit frei wählbarer Seitenzahl und das Langloch, auch als gebogenes Langloch. Die Varianten erreichst du mit Rechtsklick auf den Knopf in der Leiste, mit längerem Halten der Maustaste oder im Menü „Erzeugen“. Wer im Linienwerkzeug am letzten Punkt die Maus zieht, zeichnet einen Bogen, der an die Linie anschließt. Neu ist auch die Mittellinie, eine strichpunktierte Hilfslinie. Eine Skizze mit Mittellinie kann ältere Programmversionen nicht mehr öffnen. Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.
- Skizzen: Formen ändern, wie in Fusion. Ecken lassen sich abrunden oder abschrägen, eine Kurve oder eine ganze Kette lässt sich in einem Abstand nachzeichnen, und Teile der Skizze lassen sich verschieben, kopieren, drehen und vergrößern oder verkleinern. Dafür gibt es neue Knöpfe in der Leiste und die Tasten F (Rundung), O (Versatz) und M (Verschieben). Ändert man später den Abstand einer Nachzeichnung, folgt sie, und die Vorlage bleibt stehen; hängt der Abstand an einem Parameter, rutscht die Vorlage noch mit. Sehr lange Ketten folgen nicht mehr, und bei manchen Kurven ist die Nachzeichnung nur angenähert. Alte Dateien bleiben unverändert. Wo es von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`.

### Behoben
- STEP-Import: Körper mit einer Ringfläche (Torus) ohne Naht kamen nicht an, zum Beispiel eine Welle mit gerundeter Kante, ein Rohrbogen oder ein Ring. Solche Flächen bekommen jetzt wie Zylinder und Kugel ihre Naht beim Einlesen.
- Eine neue Schnittansicht landete manchmal auf dem Schriftfeld. Jetzt weicht sie auf die andere Seite der Ausgangsansicht aus, rückt näher heran oder schiebt die Ausgangsansicht ein Stück zur Seite, wenn dort Schriftfeld, Tabellen oder der Blattrand im Weg sind.

## 0.0.2-dev.1

Das ist die erste Entwicklerversion mit Update-Funktion. Sie ist noch nicht für den Alltag gedacht.

### Neu
- Das Programm kann sich selbst aktualisieren. Beim Start schaut es im Hintergrund nach, ob es eine neuere Version gibt, und zeigt dann ein Fenster mit den Änderungen. Du entscheidest, ob du jetzt aktualisierst, später erinnert werden willst oder diese Version überspringst. Vor dem Neustart fragt das Programm wie beim Schließen, ob ungespeicherte Arbeit gespeichert werden soll.
- Unter „Datei → Einstellungen …“ gibt es einen Abschnitt für Updates. Dort lässt sich die Prüfung ausschalten oder von Hand starten.
- Es gibt drei Kanäle: Dev, Beta und Stabil. Im Moment gibt es nur Dev-Versionen.
- PlanoraCAD kommt jetzt als Installer (`planoracad-setup-x64.exe`). Du wählst „Nur für mich“ (ohne Administratorrechte) oder „Für alle Benutzer“, bekommst einen Eintrag im Startmenü und kannst eine Verknüpfung auf dem Desktop anlegen. Deinstallieren geht über „Einstellungen → Apps“ in Windows; deine Projekte, Einstellungen und Protokolle bleiben dabei erhalten. Ein Update lädt den neuen Installer, prüft ihn mit einer Prüfsumme und startet ihn im Hintergrund. Bei „Für alle Benutzer“ fragt Windows dabei nach Administratorrechten; lehnst du ab, läuft die bisherige Version weiter.
- Zu jeder Veröffentlichung gehört eine Datei mit den Lizenzen aller verwendeten Bibliotheken und Schriften.
- Verlaufsleiste unten im Fenster: Sie zeigt die Schritte des gewählten Körpers. Mit dem Marker lässt sich zu einem früheren Schritt zurückgehen, ohne etwas zu löschen.
- Tastenkürzel wie in gängigen CAD-Programmen, zum Beispiel E zum Extrudieren, F zum Verrunden und V zum Ein- und Ausblenden. Alle Kürzel lassen sich in den Einstellungen ändern. „Ansicht → Tastenkürzel …“ zeigt eine Übersicht mit Suche.
- Rückmeldung aus dem Programm: „Hilfe → Rückmeldung …“ (oder Strg+Umschalt+R) öffnet ein Fenster. Du wählst Fehler, Wunsch oder Frage und schreibst kurz, was passiert ist. Darunter steht jede Angabe, die das Programm dazulegt (Version, System, Grafikkarte, letzte Schritte, auf Wunsch Protokollzeilen und ein Bild vom Programmfenster), mit Häkchen und Vorschau; Benutzername, Projektpfade und Mailadressen sind schon entfernt. „Im Browser öffnen“ öffnet ein ausgefülltes Formular auf GitHub. Abgeschickt wird erst, wenn du dort selbst auf den Knopf klickst.
- Rückmeldung ohne GitHub-Konto: Der Knopf „Ohne GitHub-Konto senden“ öffnet ein ausgefülltes Formular auf dennis-guse.de. Du brauchst dafür kein Konto. Die Angaben gehen mit dem Öffnen des Formulars an dennis-guse.de (sie stecken in der Adresse und können dort im Protokoll des Servers stehen); gemeldet wird aber erst, wenn du dort auf „Absenden“ klickst. Bilder und Dateien hängst du dort an; das Programm öffnet dafür einen Ordner mit den fertigen Dateien. Nur wenn der Browser sich gar nicht öffnen lässt, bleibt die Mail an info@dennis-guse.de.
- Absturzbericht: Stürzt das Programm ab, schreibt es vorher einen kurzen Bericht. Der Bericht bleibt auf deinem Rechner und enthält deinen Benutzernamen nicht. Beim nächsten Start fragt das Programm, ob du ihn als Rückmeldung schicken möchtest. Du kannst ihn vorher ansehen, später entscheiden oder löschen. Auf Wunsch kommt eine Kopie des offenen Projekts als ZIP-Datei (`.pcad.zip`) mit in den Rückmeldungsordner; für das Formular darf sie höchstens 25 MB groß sein. Der Bericht enthält auch Adressen aus dem Programm, mit denen sich der Fehler später in der Programmdatei genau finden lässt. Alte Berichte räumt das Programm nach 30 Tagen selbst weg. Endet das Programm ohne Bericht unerwartet, weist es beim nächsten Start kurz darauf hin.
- Ausführliches Protokoll: Unter „Datei → Einstellungen …“, Abschnitt „Updates“, gibt es den Schalter „Ausführliches Protokoll“. Ist er an, schreibt das Programm mehr in die Protokolldatei auf deinem Rechner, zum Beispiel jeden Befehl und wie lange er dauert. Projektinhalte stehen nicht drin, und es wird nichts gesendet. Der Schalter bleibt nach einem Neustart erhalten.
- Nach einem Update zeigt das Programm „Aktualisiert auf …“ mit dem Knopf „Rückmeldung geben“.
- Zu jeder Veröffentlichung gehört jetzt auch die Datei `planoracad-windows-x64.pdb`. Du brauchst sie nicht. Sie hilft nur dabei, Absturzberichte zu lesen, und das Programm lädt sie nie herunter.
- Neues Menü „Hilfe“ mit „Rückmeldung …“, „Häufige Probleme“ und „Über PlanoraCAD“ (stand bisher im Menü „Datei“).
- Skizzen mit Abhängigkeiten und Maßen, Freiformflächen aus Ellipsen und Splines, Rundungen und Fasen, Boolesche Operationen (Vereinigen, Abziehen, Schneiden).
- Feature-Baum: Alles, was du baust, steht als Liste von Schritten. Ändert sich ein Maß, rechnet das Programm die folgenden Schritte neu.
- Parameter und Formeln: Maße bekommen einen Namen und lassen sich ausrechnen.
- Speichern in Projekten und Ordnern, mit Versionen und Zweigen. Rückgängig und Wiederholen für alle Änderungen.
- Austausch mit anderen Programmen: Netze und STEP-Dateien lassen sich ein- und ausgeben.
- Zeichnungen mit Ansichten, Schnittansichten, Maßen, Mittellinien, Stückliste und Positionsnummern. Eine Zeichnung kann als PDF ausgegeben werden.

### Verbessert
- Neues, ruhigeres Aussehen („Graphit“): helles oder dunkles Aussehen, neue Schrift, einheitliche Symbole. Die Felder schweben frei über der 3D-Ansicht.
- Das Programm merkt sich, ob du das helle oder das dunkle Aussehen gewählt hast.
- Eingabefelder zeigen im hellen Aussehen deine Eingabe jetzt in kräftiger Schrift, nicht mehr in blassem Grau.
- Das Fenster „Projekte“ zeichnet sich nach dem Laden sofort neu, ohne dass man die Maus bewegen muss.

### Bekannte Grenzen
- Updates gibt es nur unter Windows.
- Stürzt das Programm ab, ohne dass Rust es merkt (zum Beispiel wenn Windows es hart beendet), gibt es keinen Absturzbericht. Das Programm weist beim nächsten Start nur darauf hin.
- Wird Windows bei laufendem Programm abgemeldet oder heruntergefahren, kann beim nächsten Start „unerwartet beendet“ erscheinen (nicht geprüft).
- Für die Meldung ohne GitHub-Konto brauchst du einen Browser. Das Formular nimmt höchstens 10 Dateien, je 25 MB, zusammen 30 MB.
- Jede Meldung auf GitHub ist öffentlich.
- Manche Lagen bei Freiformflächen und bei Körpern, die sich nur berühren, kann das Programm noch nicht rechnen. Es nennt dann den Grund, statt ein falsches Ergebnis zu zeigen.
- Die ausführliche Liste steht in `docs/superpowers/offene-punkte.md`.
