# PlanoraCAD – Funktionen im Detail

Hier steht ausführlich, was PlanoraCAD kann, wie du es bedienst und wo die Grenzen liegen. Eine kurze Übersicht, den Download und die Hinweise zum Melden von Fehlern findest du in der [README](../README.md).

Die Texte stammen aus der Entwicklung und sind entsprechend genau. Viele Abschnitte verweisen am Ende auf `docs/superpowers/offene-punkte.md`; dort stehen die offenen Punkte und Messwerte noch ausführlicher.

## Inhalt

- [Grundkörper und Boolesche Operationen](#grundkörper-und-boolesche-operationen)
- [Extrudieren](#extrudieren)
- [Drehen](#drehen)
- [Skizzen](#skizzen)
- [Freiformflächen](#freiformflächen)
- [Bohrung](#bohrung)
- [Gewinde](#gewinde)
- [Rundungen und Fasen](#rundungen-und-fasen)
- [Schale (Wandstärke)](#schale-wandstärke)
- [Körper verschieben, skalieren, kopieren und entfernen](#körper-verschieben-skalieren-kopieren-und-entfernen)
- [Flächen direkt ändern](#flächen-direkt-ändern)
- [Teilen und Kombinieren](#teilen-und-kombinieren)
- [Anordnen und Spiegeln](#anordnen-und-spiegeln)
- [Netz-Austausch (Export und Import)](#netz-austausch-export-und-import)
- [STEP-Export (exakte Körper)](#step-export-exakte-körper)
- [STEP-Import (exakte Körper)](#step-import-exakte-körper)
- [Zeichnungen (Ansichten)](#zeichnungen-ansichten)
- [Zeichnungsblatt](#zeichnungsblatt)
- [Stückliste und Positionsnummern](#stückliste-und-positionsnummern)
- [Maße und Mittellinien](#maße-und-mittellinien)
- [Zeichnung als PDF](#zeichnung-als-pdf)
- [Schnittansichten](#schnittansichten)
- [Zebra-Analyse](#zebra-analyse)
- [Krümmungskarte](#krümmungskarte)
- [Minimalradius](#minimalradius)
- [Entformschräge](#entformschräge)
- [Zugänglichkeit](#zugänglichkeit)
- [Isokurvenanalyse](#isokurvenanalyse)
- [Krümmungskammanalyse](#krümmungskammanalyse)
- [Querschnittanalyse](#querschnittanalyse)
- [Interferenz](#interferenz)
- [Messen](#messen)
- [Material und physikalische Eigenschaften](#material-und-physikalische-eigenschaften)
- [3D-Auswahl](#3d-auswahl)
- [Bedienung: Markierungsmenü, Befehlsbox und Auswahlwerkzeuge](#bedienung-markierungsmenü-befehlsbox-und-auswahlwerkzeuge)
- [Ansicht und Navigation](#ansicht-und-navigation)
- [Feature-Baum](#feature-baum)
- [Zeitleiste](#zeitleiste)
- [Speichern, Projekte und Versionen](#speichern-projekte-und-versionen)
- [Rückgängig und Wiederherstellen](#rückgängig-und-wiederherstellen)
- [Parameter und Formeln](#parameter-und-formeln)
- [Neues Aussehen (Graphit)](#neues-aussehen-graphit)
- [Tastenkürzel und Maus](#tastenkürzel-und-maus)
- [Rückmeldung, Absturzberichte und Protokoll](#rückmeldung-absturzberichte-und-protokoll)
- [Updates und Versionen](#updates-und-versionen)
- [Sprache](#sprache)
- [Maßeinheit Zoll](#maßeinheit-zoll)

## Grundkörper und Boolesche Operationen

Hinweis: Der Befehl für Vereinigen, Abziehen und Schneiden heißt jetzt „Kombinieren“. Wo hier noch „Boolesche Operation“ steht, ist derselbe Befehl gemeint.

**Status:** frühe Entwicklung (Fundament, Kernel-Basis, Boolesche Operationen, Skizzen mit Constraint-Solver, Feature-Baum, Speichern mit Projekten und Versionen, Freiformflächen, Rundungen und Fasen, Netz-Austausch, STEP-Export, STEP-Import, Zeichnungen mit Ansichten, Zeichnungsblatt, Stückliste und Positionsnummern, PDF-Ausgabe, Schnittansichten, Rückgängig und Wiederherstellen, benannte Parameter mit Formeln).

Erste Version: Quader, Zylinder, Kugel, Kegel, Extrusion und Rotation von Skizzen, 3D-Ansicht mit Auswahl, Körper verschieben (siehe „Körper verschieben, skalieren, kopieren und entfernen“) sowie Boolesche Operationen (Vereinigen, Abziehen, Schneiden) für Körper mit Flächen aus Ebenen, Zylindern, Kegeln, Kugeln und Tori (Stufe A) und für Körper mit Freiformflächen aus Ellipsen und Splines (siehe „Freiformflächen“).

Bekannte Grenzen: Schnitte mit Raumkurven werden für die Fälle unter „Genaue Schnitte“ unten genau berechnet; bei Körpern aus einfachen Flächen gehen andere solche Schnitte noch nicht (mit Freiformflächen dagegen oft schon, siehe „Freiformflächen“). Findet das Programm den Schnitt zweier Flächen nicht vollständig, meldet es „Der Schnitt von … mit … ist unvollständig; das Ergebnis wäre falsch“, statt einen fehlerhaften Körper zu bauen. Manche genau tangentialen Lagen gekrümmter Flächen liefern eine Fehlermeldung statt eines Ergebnisses. Körper, die sich nur an einer geraden Kante oder an einer Ecke berühren (Kante an Kante, Kante oder Ecke auf einer Fläche des anderen Körpers, Ecke an Ecke), werden beim Vereinigen wie in Fusion ein gültiger Körper; Volumen, Netz und Eigenschaften stimmen. Die gemeinsame Kante gehört dann zu vier Flächen; sie lässt sich nicht verrunden oder fasen (eigene Meldung). Details: `docs/superpowers/offene-punkte.md`.

**Genaue Schnitte (Querbohrungen, T-Stück, Kegel und Kugel)**

- **Querbohrungen:** Eine runde Bohrung quer durch eine Welle wird genau berechnet, auch außermittig oder schräg. Die Kanten sind glatt und liegen genau auf Welle und Bohrung. Eine zweite Bohrung im selben Teil bleibt genauso genau.
- **Zählung:** Flächen, Kanten und Ecken stimmen, wenn man die Nahtkanten nicht mitzählt. Jeder Zylindermantel hat bei uns eine Naht, die nicht mitgezählt wird.
- **T-Stück und Kreuzstück:** Zwei gleich dicke Rohre lassen sich verbinden; vorher lehnte das Programm sie ab. Die Kanten sind Ellipsenbögen, die sich an zwei Punkten kreuzen.
- **Kegel und Kugel:** Auch Schnitte von Zylinder mit Kegel, Kegel mit Kegel sowie Kugel mit Zylinder oder Kegel werden genau berechnet.
- **STEP:** Liest das Programm eine STEP-Datei mit solchen Bohrungen ein, erkennt es die Kanten wieder als genau.
- **Rundungen:** An vielen dieser Schnittkanten gehen jetzt Rundungen und Fasen, zum Beispiel am Rand eines Querlochs in einer Welle. Wo es nicht geht, nennt das Programm den Grund.

## Extrudieren

Mit „Extrudieren“ (Taste E) machst du aus einer Skizze, einer Fläche oder einer Kurve einen Körper oder arbeitest etwas aus einem vorhandenen Körper heraus. Das Fenster heißt „Extrudieren“; du öffnest es mit der Taste E, über „Erzeugen“ oder mit Rechtsklick auf die Skizze. Es verhält sich wie Fusion. Wo es abweicht, steht es in `docs/superpowers/offene-punkte.md` im Abschnitt „TP 5a – Extrudieren“.

- **Typ:** „Volumenkörper“ ist die Voreinstellung. Mit „Dünne Extrusion“ entsteht nur eine Wand mit der Stärke, die du einträgst („Wandstärke“, vorgegeben 1 mm). Die Wand legst du auf Seite 1, auf Seite 2 oder in die Mitte.
- **Profile, Flächen, Kurven:** Du wählst, was extrudiert wird, durch Anklicken in der Ansicht oder in der Liste. Das können die Flächen einer Skizze sein, ebene Flächen eines Körpers oder, bei „Dünne Extrusion“, auch offene Linien und Bögen einer Skizze. Flächen, die aneinanderstoßen, werden ein Körper; getrennte Flächen werden eigene Körper. Ist die Skizze im Baum gewählt, wenn du E drückst, sind alle ihre Profile gewählt. Gemischt (zum Beispiel ein Profil und eine Fläche zugleich) geht es noch nicht: Wähle erst die Skizzenprofile ab, dann kannst du eine Fläche oder Kurve anklicken.
- **Pfeil:** Ziehst du am Pfeil, rastet er in der Nähe der Höhe eines sichtbaren Körpers genau dort ein; am Zeiger steht dann „Objektfang“ mit dem Wert. Sonst springt er auf runde Werte, die zum Zoom passen: weit weg etwa 10 mm, nah dran 1 mm oder feiner, bei Zoll runde Zollwerte. Das gilt für alle Längenpfeile an Körpern, Ebenen und beim Verschieben. Im Feld kannst du jeden Wert eintippen.
- **Start:** Die Extrusion beginnt in der Ebene der Skizze („Profilebene“), in einem festen Abstand davon („Versatz“) oder an einer Ebene oder ebenen Fläche, die du wählst („Objekt“). Liegt das Objekt schräg, beginnt jede Stelle des Profils auf ihm (dann nur mit „Abstand“ und ohne Konus). Schaltest du später wieder auf „Objekt“, ist die Auswahl leer.
- **Richtung:** „Eine Seite“, „Zwei Seiten“ (je Seite eigene Länge und eigener Winkel) oder „Symmetrisch“ (gleich weit nach beiden Seiten). Mit „Umkehren“ drehst du die Richtung um. Ein negativer Abstand wirkt wie eine umgekehrte Richtung. „Symmetrisch“ geht nur mit dem Grenztyp „Abstand“.
- **Grenztyp:** „Abstand“ (eine Länge), „Auf Objekt“ (bis zu einer Ebene, einer ebenen Fläche oder einem Eckpunkt, mit „Versatz“ zum Ziel) oder „Alle“ (durch alles hindurch). Liegt das Ziel hinter dem Start, dreht die Richtung von selbst um. Körper und gewölbte Flächen als Ziel gehen noch nicht; das Programm sagt es. Das Feld „Dehnen“ ist da, ändert bei ebenen Zielen aber nichts.
- **Konus:** Ein „Konuswinkel“ macht den Körper nach oben breiter oder schmaler. Bei zwei Seiten hat jede Seite ihren eigenen Winkel. Der Winkel liegt zwischen −89° und 89°. Bei einer dünnen Wand neigt sich die ganze Wand; ihre Stärke gilt quer zur geneigten Wand. Bei offenen Kurven geht das mit einer einzelnen Linie.
- **Operation:** „Verbinden“, „Ausschneiden“, „Schnittmenge“ oder „Neuer Körper“. Beim Öffnen schlägt das Programm eine Operation vor: Liegt das Profil auf der Fläche eines Körpers und zeigt nach außen oder trifft die Extrusion einen sichtbaren Körper, ist es „Verbinden“, sonst „Neuer Körper“. Bei „Verbinden“ ohne Körper entsteht ein neuer Körper; das Fenster sagt es dir. „Neue Komponente“ und Extrudieren zu einer Fläche gibt es noch nicht.
- **Körperliste:** Unter der Operation steht die Liste der Körper, auf die sich die Extrusion bezieht. Bei „Automatisch auswählen“ nimmt die Extrusion alle Körper, die sie berührt; du kannst die Körper auch von Hand abhaken. Ein Körper, den die Extrusion mit einem anderen vereint, geht in diesem auf. Schneidet eine Extrusion einen Körper ganz weg, verschwindet er.
- **Griffe in der Ansicht:** Bei „Abstand“ ziehst du die Länge an einem Pfeil in der Mitte der Profile; die Spitze zeigt in die Richtung, in die extrudiert wird; bei zwei Seiten hat jede Seite ihren Pfeil. Beim Ziehen steht der Wert am Mauszeiger. Ein Griff für den Konuswinkel gibt es nur für Seite 1. Zahlen kannst du auch tippen, auch als Formel mit Parametern.
- **Vorschau:** Solange das Fenster offen ist, zeigt die Ansicht das Ergebnis. Körper, die davon verändert werden, sind in dieser Zeit ausgeblendet.
- **Bearbeiten:** Ein Doppelklick auf die Extrusion im Baum öffnet dasselbe Fenster. Ändert sich dabei die Operation oder die Körperliste, nennt das Fenster, wie viele spätere Schritte davon betroffen sind. Ein späterer Schritt, der sich auf einen Körper der Extrusion bezieht, folgt ihm auch dann, wenn sich dessen Platz ändert. Wird eine Extrusion von „Verbinden“ wieder auf „Neuer Körper“ gestellt, beziehen sich spätere Schritte wieder auf den ursprünglichen Körper. Die Ansicht bleibt beim Erzeugen und Bearbeiten, wo sie ist. Jede Extrusion hat einen eigenen Namen, etwa „Extrusion: Skizze 1 (2)“. Dateien, die diese neuen Möglichkeiten nutzen, haben das Dateiformat 35; andere Dateien bleiben unverändert. Verbindet ein neuer Schritt mehrere Körper ohne Linien auf der gemeinsamen Fläche, gilt das Dateiformat 54. Schritte aus älteren Dokumenten ändern sich nicht.

Der frühere Befehl „Boolesche Operation“ heißt jetzt „Kombinieren“ und hat ein neues Fenster, siehe [Teilen und Kombinieren](#teilen-und-kombinieren).

## Drehen

Mit „Drehen“ machst du aus einer Skizze oder einer ebenen Fläche einen Körper, indem du das Profil um eine Achse drehst, oder du arbeitest etwas aus einem vorhandenen Körper heraus. Das Fenster heißt „Drehen“; du öffnest es über „Erzeugen → Drehen …“ oder mit Rechtsklick auf die Skizze. Der Befehl hat keine Vorgabetaste (Fusion hat auch keine); du kannst ihm in den Einstellungen eine geben. Wo es von Fusion abweicht, steht es in `docs/superpowers/offene-punkte.md` im Abschnitt „TP 5b – Drehen“. Liegt in der Skizze eine Linie neben dem Profil, trägt das Fenster sie gleich als Achse ein.

- **Profil:** Du klickst die Profile in der Ansicht an oder wählst sie in der Liste. Auch ebene Flächen eines Körpers gehen. Profile mit Löchern geben einen Körper mit Hohlraum. Offene Linien und Bögen als Profil gehen noch nicht; das Programm sagt es.
- **Achse:** Die Achse klickst du in der Ansicht an oder wählst sie in der Liste. Es gehen eine Skizzenlinie, eine gerade Kante eines Körpers, eine Achse des Ursprungs und eine runde (zylindrische) Fläche; bei ihr dient die Mittellinie als Achse. Auch eine Konstruktionsachse (siehe „Konstruktionsachsen“) geht. Die Achse darf auch außerhalb der Profilebene liegen. Ist „Projektionsachse“ an, wird sie in die Ebene des Profils übertragen. Ist sie aus, dreht das Programm um die Achse im Raum, wie Fusion; das geht für Profile aus Linien, die parallel oder senkrecht zur Achse liegen und ganz auf einer Seite von ihr, und ein Profil, das über die Achse hinausreicht, lehnt das Programm ab. Das Profil muss die Achse nicht berühren: Liegt es mit Abstand daneben, entsteht ein Ring oder ein Rohr.
- **Drehsinn:** Ein positiver Winkel dreht das Profil zuerst zur Seite der Skizzennormalen, wie in Fusion. In welcher Richtung du die Achsenlinie gezeichnet hast, spielt keine Rolle.
- **Typ:** „Vollständig“ dreht einmal rundherum. „Teilweise“ dreht um den Winkel, den du einträgst; an den Enden entstehen zwei ebene Flächen, „Anfang“ und „Ende“. „Auf Objekt“ dreht, bis eine Ebene durch die Achse, eine ebene Fläche oder ein Eckpunkt erreicht ist. Eine gewölbte Fläche, ein Körper oder eine Ebene neben der Achse gehen als Ziel noch nicht.
- **Richtung:** „Eine Seite“, „Zwei Seiten“ (je Seite ein eigener Winkel) oder „Symmetrisch“ (der Winkel gilt für jede Seite, die Drehung ist also insgesamt doppelt so weit; geht nur mit dem Typ „Teilweise“). Ab 360° Gesamtdrehung entsteht ein voller Körper, bei „Symmetrisch“ also schon mit 180° je Seite. Eine Schaltfläche zum Umkehren gibt es nicht: Bei „Eine Seite“ und „Zwei Seiten“ dreht ein negativer Winkel in die andere Richtung, und der Griff lässt sich auch auf die andere Seite ziehen. Bei „Symmetrisch“ zählt nur die Größe des Winkels, der Griff bleibt bei 0° stehen.
- **Operation:** „Verbinden“, „Ausschneiden“, „Schnittmenge“ oder „Neuer Körper“, dazu die Liste der Körper, auf die sich die Drehung bezieht. Beim Öffnen schlägt das Programm eine Operation vor: „Ausschneiden“, wenn das Profil auf der Fläche eines Körpers liegt und die Drehung dort etwas wegnimmt, „Verbinden“, wenn die Drehung einen sichtbaren Körper trifft, sonst „Neuer Körper“. Das ist nur ein Vorschlag, du kannst sie ändern. Das Ergebnis ist ein normaler Körper.
- **Griffe in der Ansicht:** Bei „Teilweise“ ziehst du den Winkel an einem Pfeil am Ende des Bogens, je Seite einer. Beim Ziehen steht der Wert am Mauszeiger. Zahlen kannst du auch tippen, auch als Formel mit Parametern. Die Vorschau zeigt das Ergebnis, solange das Fenster offen ist.
- **Bearbeiten:** Ein Doppelklick auf die Drehung im Baum öffnet dasselbe Fenster. Die Drehung folgt der Skizze, wenn sie sich ändert. Dateien, die die neuen Möglichkeiten nutzen, haben das Dateiformat 35; ältere Programmversionen können sie nicht öffnen. Andere Dateien bleiben unverändert. Das gilt für Windows und Ubuntu gleich. Verbindet ein neuer Schritt mehrere Körper ohne Linien auf der gemeinsamen Fläche, gilt das Dateiformat 54. Schritte aus älteren Dokumenten ändern sich nicht.

## Skizzen

„Skizze erstellen“ (erstes Symbol in der Werkzeugleiste unten, Menü „Erzeugen“ oder eine selbst belegte Taste) legt eine Skizze an, wie in Fusion. Ist schon eine Grundebene, Konstruktionsebene oder ebene Fläche gewählt, entsteht die Skizze sofort darauf. Sonst erscheinen die drei Grundebenen halbdurchsichtig, auch wenn „Ursprung“ ausgeblendet ist; ein Klick auf eine Ebene oder ebene Fläche im Bild oder im Baum legt die Skizze an, Esc oder Rechtsklick brechen ohne Rest ab. XY wird von oben gezeigt, XZ von vorn, YZ von rechts. Im Skizzen-Modus schaut die Kamera senkrecht auf die Ebene; eine neue Skizze öffnet sich mittig und herangezoomt auf der Fläche oder Ebene; die Werkzeuge stehen in einer Leiste links, Abhängigkeiten und deren Liste in einem Feld rechts (siehe „Neues Aussehen“).

**Was geht**
- Zeichnen: Punkt, Linie, Rechteck, Kreis, Bogen, Polygon, Langloch (alle mit mehreren Arten), Ellipse, Ellipsenbogen (entsteht beim Stutzen oder Brechen einer Ellipse), Spline durch Stützpunkte, Spline mit Kontrollpunkten, Kegelschnitt, Text (im Rahmen und auf Pfad); Konstruktionsgeometrie über „Konstruktion umschalten“, Mittellinien; Spiegeln, lineares Muster, rechteckige und kreisförmige Anordnung.
- Abhängigkeiten: deckungsgleich, waagerecht, senkrecht, parallel, rechtwinklig, tangential, gleich, fest, Mittelpunkt, symmetrisch, Punkt auf Kurve, konzentrisch, kollinear, glatt; Maße für Abstand (auch waagerecht und senkrecht), Abstand Punkt–Linie, Radius, Durchmesser (auch zur Mittellinie) und Winkel (Eingabe als Zahl oder Formel).
- Der eigene Solver (keine neue Bibliothek) zeigt die Freiheitsgrade an, färbt bestimmte Geometrie anders ein und meldet überzählige und widersprüchliche Abhängigkeiten. Der Solver arbeitet je zusammenhängender Gruppe: Eine Gruppe mit Widerspruch (oder die sich nicht lösen lässt) bleibt in ihrem letzten Zustand, die übrigen Gruppen werden trotzdem gelöst. Lösungen, bei denen Geometrie entartet (Radius null oder negativ, Linie der Länge null, Bogenanfang auf der Mitte), gelten nicht als Lösung; die Gruppe bleibt dann ebenfalls stehen, und die Ursache wird genannt. Eine neue Abhängigkeit, die eine gelöste Skizze kaputt machen würde, wird abgelehnt; in einer schon fehlerhaften Skizze wird sie mit Warnung behalten. Ziehen startet vom letzten Zustand, mehrdeutige Lagen klappen in der Regel nicht um.
- Körperkanten, Flächen und ganze Körper in die Skizze projizieren, auch verknüpft (siehe „Skizzen 6“ unten); Geraden, Kreise, Bögen und Ellipsen, schräge Bögen als Ellipsenbögen.
- „Skizze fertig stellen“ legt die Skizze als Eintrag im Feature-Baum ab; sie bleibt als dünne Linien in der 3D-Ansicht sichtbar und lässt sich per Doppelklick oder Rechtsklick → „Bearbeiten“ wieder öffnen.
- Körper aus Skizzen: Rechtsklick auf die Skizze → „Extrudieren …“ / „Drehen …“ oder „Erzeugen → Extrudieren … / Drehen …“. Welche Profile in den Körper eingehen, wählt man wie in Fusion durch Anklicken in der Ansicht (siehe unten) oder in der Liste des Dialogs, die Fläche und Löcher nennt. Gibt es in der Skizze genau ein Profil, ist es schon gewählt. Das Ergebnis ist ein normaler Körper, der sich mit den Booleschen Operationen weiterverarbeiten lässt und der Skizze folgt (siehe „Feature-Baum“).
- **Verjüngungswinkel beim Extrudieren:** Wie in Fusion hat der Dialog „Extrudieren“ das Feld „Verjüngungswinkel“ (englisch „Taper Angle“). Ein positiver Winkel macht den Querschnitt entlang der Extrusionsrichtung größer, ein negativer kleiner; Löcher im Profil verhalten sich umgekehrt (bei positivem Winkel werden sie kleiner). 0° ist die gerade Extrusion. Der Betrag muss kleiner als 89° sein; wird die Verjüngung für das Profil zu groß, meldet das Feature „Verjüngung zu groß“. Eine Datei mit einer verjüngten Extrusion hat das Dateiformat 33; Dateien ohne Verjüngung bleiben Byte für Byte unverändert.

**Anzeige in der Skizze (wie in Fusion)**
- **Körper verdecken Skizzen:** Skizzenlinien, Profile, Konstruktionsebenen und das Raster der geöffneten Skizze werden von Körpern verdeckt, wenn der Körper davor liegt. Das gilt für fertige und für geöffnete Skizzen. Punkte der geöffneten Skizze, Zeichen und Maße bleiben dagegen immer obenauf.
- **Slice:** Der Haken „Slice“ schneidet alles weg, was auf der Vorderseite der Skizzenebene liegt, bei einer Skizze auf XY also alles darüber. Das gilt auch, wenn du von hinten schaust. Die Schnittflächen sind hellgelb mit schwarzer Schraffur und dunklem Umriss, Löcher bleiben frei. Raster, Achsenkreuz und Skizzenlinien werden nicht mitgeschnitten. Ab Werk ist der Haken aus.
- **Anzeigeoptionen:** Im Skizzenfeld steht neben dem Namen ein Symbol mit Reglern („Anzeigeoptionen“). Es öffnet ein Feld mit neun Haken: Skizzenraster, Fang, Slice, Profil anzeigen, Punkte anzeigen, Maße anzeigen, Abhängigkeiten anzeigen, Konstruktionsgeometrie anzeigen und Projizierte Geometrie anzeigen. Das Feld bleibt beim Anhaken offen und schließt mit einem Klick daneben, mit Esc oder beim Beenden der Skizze.
- **Je Skizze gespeichert:** Die Haken (außer Skizzenraster und Fang) gelten für die einzelne Skizze und werden mit der Datei gespeichert. Ab Werk ist alles an außer Slice; fertige Skizzen zeigen ihre Maße ab Werk nicht. Jedes Umschalten steht im Verlauf des Dokuments. Bei offener Skizze nimmt Strg+Z die Zeichenschritte zurück, die Haken erst nach dem Beenden der Skizze. Eine Datei bekommt das neue Dateiformat 23 nur, wenn bei mindestens einer Skizze ein Haken vom Werkswert abweicht; alle anderen Dateien bleiben unverändert und lassen sich auch in älteren Versionen öffnen. Für jeden Haken gibt es einen Befehl, den du in den Einstellungen mit einer Taste belegen kannst (ab Werk ohne Taste).
- **Einzelne Punkte:** Punkte, die zu keiner Linie oder Kurve gehören, bleiben auch nach dem Beenden der Skizze sichtbar, zum Beispiel als Stellen für Bohrungen. Körper verdecken sie. „Punkte anzeigen“ und das Auge der Skizze blenden sie aus.
- **Ausgeblendetes:** Was ausgeblendet ist, lässt sich nicht zeichnen und nicht anklicken. Sind „Punkte anzeigen“ aus, fängt der Zeiger aber weiter an den Punkten.
- **Fertige Skizze anklicken:** In der 3D-Ansicht kannst du die Kurven und Punkte einer fertigen Skizze anklicken und wählen. Ein Rechtsklick öffnet ein Menü mit „Skizze bearbeiten“, „Maße anzeigen“ und „Ausblenden“. Liegt ein Körper davor, gewinnt bei gleichem Abstand die Körperkante.
- **Maße anzeigen an fertigen Skizzen:** Der Haken „Maße anzeigen“ steht auch im Rechtsklickmenü einer fertigen Skizze (im Baum und in der 3D-Ansicht). Er zeigt nur den Maßtext, keine Hilfslinien, und wirkt nur, wenn auch „Maße anzeigen“ der Skizze an ist.
- **Skizzenlinien und -punkte in Ebenen-Fenstern:** Bei „Ebene an Winkel“ kannst du als Achse eine gerade Skizzenlinie anklicken, bei „Ebene durch drei Punkte“ Skizzenpunkte. Bögen, Kreise und Splines gelten nicht als Achse.
- **Winkel am Drehgriff:** Ziehst du an einem Drehgriff (Text, Drehring der Triade, Drehbögen der 3D-Triade), steht der Winkel als Feld neben dem Zeiger. Wechselst du mitten im Ziehen das Werkzeug, wird das Ziehen ganz zurückgenommen.
- **Schneller:** Fertige Skizzen mit sehr vielen Kurven werden nicht mehr in jedem Bild neu berechnet; die Ansicht bleibt flüssig. Auch große Skizzen mit Mustern und viele Abhängigkeiten gehen deutlich schneller, und mehrere Muster, die sich gegenseitig lesen, werden als Schleife erkannt.

**Profile, Stutzen, Dehnen, Brechen (wie in Fusion)**
- **Profile:** Jede Fläche, die ringsum von Linien und Kurven umschlossen ist, ist ein eigenes Profil. Kreuzungen, T-Stöße, sich überlappende Kreise oder eine Linie quer durch ein Rechteck teilen die Fläche in mehrere Profile. Ein Kreis im Rechteck ergibt zwei Profile: den Ring (Rechteck mit Loch) und die Kreisfläche. Stücke, die nichts umschließen (lose Linien, Stummel), werden einfach übergangen; es gibt keine Fehlermeldung. Konstruktionsgeometrie begrenzt keine Profile.
- **Sichtbar:** Im Skizzenmodus sind die Profile hell eingefärbt. Der Haken „Profil anzeigen“ in den Anzeigeoptionen des Skizzenfelds (siehe „Anzeige in der Skizze“) blendet das aus oder ein.
- **Anklicken:** Beim Extrudieren und Drehen klickt man die Profile in der Ansicht an. Jeder Klick schaltet ein Profil um, eine Umschalttaste braucht es nicht. Die Liste im Dialog zeigt dieselbe Auswahl und lässt sich ebenfalls bedienen. Profile mit gemeinsamer Kante werden zu einem Körper, getrennte Profile geben mehrere Körper in einem Schritt.
- **Profile bleiben gefunden:** Ein Schritt im Feature-Baum merkt sich sein Profil über dessen Begrenzung. Ändert man die Skizze ein wenig, wird das Profil wiedergefunden. Ist es nicht mehr da, meldet der Schritt das, statt eine andere Fläche zu nehmen; über „Bearbeiten“ wählt man neu. Alte Dateien ergeben nach dem Öffnen dieselben Körper wie vorher.
- **Stutzen** (Taste T): Fährt man mit der Maus über eine Kurve, wird das Stück bis zu den nächsten Schnittpunkten rot. Ein Klick löscht es. Hat die Kurve keinen Schnittpunkt, wird sie ganz gelöscht. Mit gedrückter Maustaste über mehrere Kurven ziehen stutzt alle überfahrenen Stücke; das ist ein einziger Rückgängig-Schritt. Gestutzt werden Linien, Kreise (werden Bögen), Bögen, Ellipsen (werden Ellipsenbögen), Ellipsenbögen, Splines (auch mit Kontrollpunkten) und Kegelschnitte. Schnittpunkte zählen mit allen Kurven der Skizze, auch mit Konstruktionsgeometrie. Am neuen Ende entsteht „Punkt auf Kurve“ zur schneidenden Kurve, oder „deckungsgleich“, wenn der Schnitt an deren Endpunkt liegt. Abhängigkeiten und Maße der übrig bleibenden Stücke bleiben, wenn sie noch passen.
- **Dehnen:** Klick nahe am offenen Ende einer Linie, eines Bogens, eines Ellipsenbogens, eines Splines mit Kontrollpunkten oder eines Kegelschnitts verlängert sie bis zur nächsten Kurve; beim Überfahren sieht man eine Vorschau. Gibt es keinen Schnitt, passiert nichts, und die Statuszeile sagt es. Hängt ein Kontrollpunkt, der mitwandern müsste, oder der Scheitel an einer anderen Kurve, passiert ebenfalls nichts, und die Meldung nennt diesen Grund.
- **Brechen:** Klick auf ein Kurvenstück teilt die Kurve an den beiden Schnittpunkten, die das Stück begrenzen. Die Teile hängen deckungsgleich zusammen. Aus einem Kreis werden Bögen, aus einer Ellipse Ellipsenbögen.
- **Ellipsenbogen:** Ein Stück einer Ellipse, mit Mittelpunkt, den beiden Halbachsen sowie Anfangs- und Endpunkt (gegen den Uhrzeigersinn). Er kann das Gleiche wie eine Ellipse: Maße, Punkt auf Kurve, tangential, Konstruktion, Profile, Extrudieren und STEP-Export.
- Die drei Werkzeuge stehen im Werkzeugfeld unter „Ändern“. Stutzen hat die Taste T, Dehnen und Brechen haben keine Vorgabe. Alle drei lassen sich in den Einstellungen belegen. Esc beendet das Werkzeug.

**Zeichnen mit Feldern, Fang und Raster (wie in Fusion)**
- **Felder am Zeiger:** Beim Zeichnen stehen neben dem Zeiger Felder mit dem aktuellen Wert. Linie: Länge und Winkel. Rechteck: Breite und Höhe. Kreis: Durchmesser. Bogen: erst Radius, dann Öffnungswinkel. Ellipse: erst große, dann kleine Halbachse. Kegelschnitt: Rho. Punkt und Spline haben keine Felder. Einfach lostippen: Die Zeichen gehen ins Feld, Kürzel wie L oder C lösen dabei nichts aus. Der getippte Wert ist festgehalten, die Vorschau folgt dem Zeiger nur noch in der anderen Größe. Ein leeres Feld gibt den Wert wieder frei. Tab wechselt das Feld, Umschalt+Tab geht zurück. Die Felder verstehen Zahlen, Einheiten (auch „1 in“), Parameter und Formeln wie die anderen Eingabefelder; nur Rho nimmt ausschließlich eine Zahl. Ein Tippfehler wird am Feld gemeldet.
- **Enter:** Enter setzt den Punkt an der Stelle, an der die Vorschau steht, mit den getippten Werten. Ein Linienzug endet dadurch nicht mehr; er läuft weiter, bis du Esc drückst oder doppelklickst. Beim Spline bleibt es wie bisher (Enter oder Doppelklick legt ihn an). Esc bricht ab.
- **Spline-Knopf:** Der Knopf in der Leiste hat ein Klappmenü (rechter Klick oder Halten) mit „Spline durch Stützpunkte“, „Spline mit Kontrollpunkten“ und „Kegelschnitt“ und merkt sich die zuletzt gewählte Art. Alle drei lassen sich in den Einstellungen mit einer Taste belegen; ab Werk haben sie keine. Im Menü „Erzeugen“ steht der Kegelschnitt als eigener Eintrag.
- **Spline mit Kontrollpunkten:** Klicks setzen Punkte, die die Kurve nur anziehen; nur der erste und der letzte liegen auf ihr. Enter oder Doppelklick legt sie an. Im Seitenfeld wählst du vorher den Grad, 5 oder 3. Bei wenigen Punkten ist der Grad kleiner, höchstens Punktzahl minus 1. Beim Zeichnen und solange die Kurve gewählt ist, zeigt eine gestrichelte Linie die Reihenfolge der Punkte.
- **Kegelschnitt:** Start, Ende und Scheitel anklicken; der Scheitel darf nicht auf der Geraden durch Start und Ende liegen. Danach steht das Feld „Rho“ am Zeiger, eine Zahl von 0,000001 bis 0,999999, zuerst 0,5. Je größer der Wert, desto näher läuft die Kurve am Scheitel. Enter oder ein Klick legt die Kurve an, Esc bricht ohne Spuren ab. Solange die Kurve gewählt ist, sind die Hilfslinien vom Start zum Scheitel und vom Scheitel zum Ende gestrichelt zu sehen. Am Schulterpunkt der Kurve sitzt ein Griff: Ziehst du ihn auf der Linie von der Mitte der Sehne zum Scheitel, ändert sich Rho zwischen 0,001 und 0,999. Im Skizzenfeld steht Rho auch als Zahlenfeld, dort sind 0,000001 bis 0,999999 erlaubt; Enter oder Tab übernimmt den Wert, wer das Feld anders verlässt, verwirft ihn. Ändert sich Rho, löst sich ein Muster an der Kurve auf, und die Meldung sagt es.
- **Tangentengriff und Krümmungsgriff:** Wählst du einen Stützpunkt eines Splines durch Stützpunkte (oder den Spline oder einen Griff), zeigt die Skizze alle eingeschalteten Griffe. Im Abschnitt „Bearbeiten“ des Skizzenfelds schalten die Knöpfe „Tangentengriff“ und „Krümmungsgriff“ den Griff am gewählten Stützpunkt ein und aus; beide sind auch als Aktionen in den Einstellungen belegbar, ab Werk ohne Taste. Der Tangentengriff ist eine Linie, an deren Spitze du die Tangente der Kurve am Punkt ziehst; auch ein Zug am gedämpft gezeigten Griff schaltet ihn ein. Der Krümmungsgriff ist zusätzlich ein Bogen, dessen Radius und freies Ende die Krümmung festlegen; die Marke daran zieht das freie Ende. Die Griffe sind Konstruktion, bekommen Abhängigkeiten und Maße wie andere Kurven (zum Beispiel „Waagerecht“ an der Linie oder ein Radiusmaß am Bogen) und folgen dem Stützpunkt, wenn du ihn ziehst. Ein Zug am Griff ist ein Rückgängig-Schritt, Esc nimmt ihn ganz zurück. Ein Werkzeugwechsel übernimmt den Zug wie beim Punkt; nur der erste Zug, der den Griff erst einschaltet, geht dabei ganz zurück. Sehr große Sprünge eines Radiusmaßes am Bogen (etwa ab 1 zu 900) lehnt das Programm mit der Meldung „nicht lösbar“ ab; dann in zwei Schritten ändern.
- **Spline-Grad:** Wählst du einen Spline mit Kontrollpunkten, zeigt das Skizzenfeld den Grad und die Knöpfe 5 und 3. Ein Klick ist ein Schritt; ein höherer Grad ändert die Kurve nicht, ein niedrigerer nähert sie an; Abhängigkeiten, die dabei entfallen, nennt die Meldung.
- **Kontrollpunkt einfügen:** Das Werkzeug fügt mit jedem Klick auf einen Spline mit Kontrollpunkten einen Punkt ein, ohne die Form zu ändern. Es bleibt aktiv bis Esc. Der neue Punkt ist ein Kontrollpunkt und liegt meist neben der Kurve, nicht auf ihr.
- **Dateiformat 17:** Eine Skizze mit Spline mit Kontrollpunkten, Kegelschnitt, festem Spline (projizierte Freiformkante), einem Griff oder der Krümmungszeile wird im Format 17 gespeichert; ältere Programmversionen melden dann „zu neu“. Alle anderen Dateien bleiben unverändert.
- **Maße entstehen von selbst:** Jeder getippte Wert wird beim Setzen zu einem Maß der Skizze, ein nicht getippter Wert nicht. Würde ein getipptes Maß einem vorhandenen widersprechen, wird nichts gezeichnet, und die Statuszeile sagt es. Ist es überflüssig, wird es ein nur anzeigendes Maß. Alles zusammen ist ein einziger Rückgängig-Schritt.
- **Fang:** Der Zeiger rastet ein auf Endpunkte, den Mittelpunkt einer Linie oder eines Bogens, die Mitte von Kreis, Bogen und Ellipse, Schnittpunkte zweier Kurven, Punkte auf einer Kurve und den Ursprung. Ein kleines Zeichen am Zeiger zeigt die Art (Quadrat, Kreis, Dreieck, X, Sanduhr, Kreuz im Kreis). Punkte gehen vor Mittelpunkten, Mittelpunkte vor Schnittpunkten, diese vor Kurven. Die passende Abhängigkeit entsteht beim Klick: deckungsgleich, Punkt auf Kurve, Mittelpunkt.
- **Ausrichtungslinien:** Nahe an der waagerechten oder senkrechten Verlängerung eines vorhandenen Punktes erscheint eine gestrichelte Hilfslinie, und der Zeiger rastet darauf ein, auch an zwei Punkten zugleich. Das legt nur die Lage fest und erzeugt keine Abhängigkeit.
- **Automatische Abhängigkeiten:** Trifft die neue Linie fast die Richtung waagerecht, senkrecht, parallel oder rechtwinklig zu einer vorhandenen Linie (bis etwa 3°), oder läuft sie am Ende eines Bogens oder einer Linie tangential los, zeigt ein Zeichen das schon vor dem Klick, und beim Klick entsteht genau diese Abhängigkeit. Das Gleiche gilt für einen Bogen, der tangential an eine Linie anschließt. „Gleich“ bleibt Handarbeit. Ist eine solche Abhängigkeit überflüssig oder würde sie etwas verbiegen, bleibt sie still weg. Im Skizzenfeld lässt sich die Automatik ausschalten („Automatische Abhängigkeiten“).
- **Strg:** Solange Strg gehalten wird, gibt es keinen Fang, keine Ausrichtungslinien, keine automatischen Abhängigkeiten und keinen Rasterfang. Getippte Werte gelten weiter.
- **Raster und Fang:** In den Anzeigeoptionen des Skizzenfelds gibt es die Haken „Skizzenraster“ und „Fang“, beide ab Werk an. Das Raster liegt in der Skizzenebene und folgt dem Zoom. Mit „Fang“ rastet ein freier Punkt am sichtbaren Raster ein, in Zoll auf Zollschritten. Fang an Geometrie geht immer vor. Beide Schalter werden gemerkt; Kürzel dafür („Skizzenraster ein/aus“, „Fang ein/aus“) und für „Blick auf“ lassen sich in den Einstellungen belegen.
- **Ausrichten nach:** Der Knopf im Skizzenfeld dreht die Kamera senkrecht auf die Skizze; der Zoom bleibt.
- **Rahmen:** Im Auswahlwerkzeug auf freier Fläche ziehen. Von links nach rechts (durchgezogener Rahmen) wird gewählt, was ganz im Rahmen liegt, von rechts nach links (gestrichelter Rahmen) auch, was ihn berührt. Umschalt ergänzt die Auswahl, sonst ersetzt der Rahmen sie. Gewählt werden Kurven und freie Punkte. Weil Umschalt+Ziehen hier wählt, schwenkt es im Auswahlwerkzeug auf freier Fläche nicht mehr; geschwenkt wird mit der mittleren Taste.
- **Kette:** Doppelklick auf eine Kurve wählt alle Kurven, die über gemeinsame Endpunkte zusammenhängen.
- **Ganze Kurven ziehen:** Linie, Bogen, Kreis, Ellipse und Spline lassen sich an der Kurve selbst ziehen, nicht nur an ihren Punkten. Es springt nichts: Die Kurve bleibt an der Stelle, an der du sie gegriffen hast. Ist die Kurve mitgewählt, ziehen alle gewählten Kurven und Punkte mit. Ein Kreis am Rand ändert seinen Radius; Bögen und Ellipsen am Rand werden als Ganzes verschoben. Erlauben die Abhängigkeiten die Bewegung nicht, bleibt alles stehen, und die Statuszeile sagt es. Ein Zug ist ein Rückgängig-Schritt.

**Zeichenvarianten (wie in Fusion)**
- **Arten an der Leiste:** Rechteck, Kreis, Bogen, Polygon und Langloch haben mehrere Arten. Rechtsklick auf den Knopf oder Halten der linken Taste (etwa eine halbe Sekunde) öffnet eine Liste; ein Dreieck unten rechts am Knopf zeigt, dass es eine gibt. Ein Klick auf einen Eintrag wählt die Art, ein Klick außerhalb oder Esc schließt die Liste, ohne dass ein Punkt gesetzt wird. Ein einfacher Klick auf den Knopf nimmt die zuletzt benutzte Art. Dieselben Arten stehen im Menü „Erzeugen“ (bei offener Skizze) und lassen sich in den Einstellungen mit Tasten belegen; R und C wählen weiter das 2-Punkt-Rechteck und den Mittelpunkt-Kreis.
- **Rechteck:** 2-Punkt (wie bisher), 3-Punkt (erst die Grundseite, dann die Tiefe, auch schräg) und Mittelpunkt (von der Mitte aus, waagerecht und senkrecht).
- **Kreis:** Mittelpunkt-Durchmesser (wie bisher), 2-Punkt (Durchmesser über zwei Punkte), 3-Punkt (durch drei Punkte), 2-Tangenten (an zwei Linien, dazu der Radius) und 3-Tangenten (an drei Kurven). Bei den Tangentenkreisen klickt man die Kurven an. Gibt es mehrere Kreise, nimmt das Programm den, der dem Zeiger am nächsten liegt; ein sehr großer Kreis wird dabei etwas schlechter bewertet. Gibt es keinen, sagt es die Statuszeile.
- **Bogen:** Mittelpunkt (wie bisher), 3-Punkt (Anfang, Ende, dann ein Punkt auf dem Bogen oder der Radius) und Tangential (beginnt am Ende der letzten Linie oder des letzten Bogens und schließt glatt an). Der Wiederholen-Befehl merkt sich auch den Mittelpunkt-Bogen.
- **Polygon:** umbeschrieben, einbeschrieben oder über eine Kante; Seitenzahl von 3 bis 64, ab Werk 6 oder die zuletzt benutzte. Das Polygon bleibt regelmäßig, auch wenn man Maße ändert. Bei „umbeschrieben“ gibt die Größe den Abstand von der Mitte zur Seite an. Beim Polygon über eine Kante tippst du die Länge, mit Tab den Winkel gegen die Waagerechte und danach die Seitenzahl.
- **Langloch:** Mitte zu Mitte, Gesamt, Mittelpunkt, 3-Punkt-Bogen und Mittelpunkt-Bogen (das gebogene Langloch). Länge und Breite lassen sich tippen. Beim Langloch „Gesamt“ ist die Länge die Gesamtlänge; die Skizze merkt sich daraus den Abstand der Mitten und die Breite.
- **Felder:** Die neuen Arten haben Felder wie die alten (Breite, Tiefe, Durchmesser, Radius, Öffnungswinkel, Länge, Seitenzahl). Tab wechselt das Feld. Die Seitenzahl ist nie ein Maß der Skizze.
- **Maße und Form:** Jede neue Form entsteht ohne überzählige Abhängigkeiten, ist also gleich richtig bestimmt und bewegt sich nicht von selbst. Eine Form ist ein einziger Rückgängig-Schritt, Esc bricht sie ohne Spur ab. Ein Längenmaß, das eine Linie oder einen Bogen umklappen würde (zum Beispiel ein Punkt, der über einen festen Punkt hinausläuft), fährt das Programm in kleinen Schritten an; klappt es trotzdem um, wird es mit einer Meldung abgelehnt und die Skizze bleibt unverändert. Ein Winkelmaß darf im Betrag höchstens 180° haben.
- **Linienwerkzeug, Ziehen:** Wer im Linienwerkzeug auf dem letzten Punkt der Kette die Maus gedrückt hält und zieht, zeichnet einen Bogen, der tangential an die vorige Linie oder den vorigen Bogen anschließt. Loslassen setzt den Bogen, die Kette läuft weiter, und die nächste Linie startet tangential. Ein einfacher Klick oder Doppelklick verhält sich wie bisher. Esc oder Rechtsklick nimmt nur den Zug zurück.
- **Mittellinie:** Eine Linie lässt sich als Mittellinie festlegen (Aktion „Mittellinie“ im Skizzenfeld und in den Einstellungen). Sie wird strichpunktiert gezeichnet, zählt wie eine Konstruktionslinie (begrenzt keine Profile) und lässt sich wieder zurückschalten. Teilstücke, die beim Stutzen oder Brechen entstehen, behalten den Stil der Ausgangslinie, auch bei einer Konstruktionslinie.
- **Datei:** Nur eine Skizze mit einer Mittellinie wird im neuen Format 14 gespeichert und lässt sich von älteren Programmversionen nicht mehr öffnen. Alle anderen Skizzen werden unverändert gespeichert.

**Ändern (Skizzen 4)**

Die Werkzeuge stehen unter der Leiste links und unter „Bearbeiten → Ändern“ (nur bei offener Skizze). Esc beendet sie wie das Stutzen. Jedes Ergebnis ist ein einziger Rückgängig-Schritt, und die Skizze bleibt danach richtig bestimmt, ohne überzählige Abhängigkeiten.

- **Rundung** (Taste F): Zwei Kurven (oder die Ecke, an der genau zwei enden) anklicken, dann steht im Feld am Zeiger ein Startradius aus der kürzeren der beiden Kurven (ein Fünftel ihrer Länge, wie Fusion im Verhältnis zur kleineren Kurve). Den Radius tippst du ins Feld oder ziehst ihn wie in Fusion am Griff in der Mitte des Vorschaubogens (Esc oder Rechtsklick nimmt nur den Zug zurück); der Zeiger allein ändert ihn nicht. Gezogen wird in mm auf 0,01 und in Zoll auf 0,001 gerundet; über die größte passende Rundung hinaus bleibt der Wert stehen, die Vorschau verschwindet nicht. Ein getippter Wert, der nicht passt, zeigt am Feld „Wert zu groß“. Die Felder am Zeiger weichen den schwebenden Leisten aus. Es entsteht ein Bogen, der beide Kurven berührt; die Kurven werden bis dahin gekürzt oder verlängert. Geht es mit Linien, Bögen und Kreisen; Kreise, Ellipsen und Splines bleiben dabei ganz. Jede weitere Rundung in derselben Sitzung nimmt den Radius der letzten und ist mit dem zweiten Klick fertig. Ein späteres Ändern des Radius lässt die anschließenden Linien, wo sie sind, solange er zwischen sie passt. Ist er dafür zu groß oder die Bogenmitte gebunden (zum Beispiel fest), löst das Programm normal: Freie Linien geben nach; geht es nur mit einer umgeklappten Form oder einem Bogen über 180°, wird der Wert abgelehnt.
- **Fase:** Zwischen zwei Linien, in drei Arten: gleicher Abstand, Abstand und Winkel, zwei Abstände. Die Abstände zählen von der Ecke aus. Wie bei der Rundung steht zuerst ein Startabstand (ein Fünftel der kürzeren Linie) im Feld, nicht der Abstand des Zeigers; du tippst ihn oder ziehst ihn am Griff auf der Linie (bei zwei Abständen ein Griff je Linie). Ohne getippten Winkel gilt 45°. Die Ecke bleibt als Punkt erhalten, damit sich Maße darauf halten.
- **Versatz** (Taste O): Eine Kurve oder eine ganze Kette wird im gewählten Abstand kopiert. Der Haken „Kette“ im Seitenfeld entscheidet, ob ein Klick die ganze Kette nimmt: Beim Öffnen der Skizze ist er an, und abgewählt bleibt er aus, auch beim nächsten Start des Werkzeugs; ein Doppelklick im Versatz tut nichts. Eine Kette lässt sich auch vorher im Auswahlwerkzeug per Doppelklick wählen, sie gilt dann gleich. Die Seite folgt dem Zeiger, ein negativer Wert wechselt sie. Der Abstand ist ein Maß der Skizze: Ändert man es, folgt die Kopie, und die Vorlage bleibt stehen. Bewegt man die Vorlage, bewegt sich die Kopie mit. Kreuzt sich die Kopie, entfallen die überstehenden Stücke; bleibt nichts übrig oder sähe die Kopie nicht eindeutig aus, sagt es eine Meldung. Ellipse und Spline ergeben einen Spline, der nur angenähert ist. Eine Kette über 64 Stücke ergibt reine Geometrie, die der Vorlage nicht folgt.
- **Verschieben/Kopieren** (Taste M): Kurven wählen (einzeln, mit Rahmen oder als Kette), dann per Pfeilgriff in X oder Y, mit dem freien Griff in der Mitte oder dem Ring zum Drehen bewegen, oder X, Y und Winkel eintippen. Die Griffe erscheinen, sobald etwas gewählt ist. Mit dem Haken „Kopie erstellen“ bleibt das Original; die Kopie ist frei. Maße und Abhängigkeiten innerhalb der Auswahl bleiben; Abhängigkeiten nach außen, die nicht mehr gelten, entfallen (die Meldung nennt die Zahl). Teilt eine nicht gewählte Kurve einen Punkt mit der Auswahl, wird er getrennt, und die fremde Kurve bleibt stehen. Festgehaltenes lässt sich nicht verschieben. Ein Bezugspunkt kann vor dem Abschluss gesetzt werden. Enter oder „OK“ schließt ab, Esc verwirft.
- **Skizzenmaßstab:** Wie Verschieben, aber mit einem Faktor um einen Bezugspunkt. Längenmaße in der Auswahl werden mit dem Faktor malgenommen, Winkel bleiben. Eine Formel auf einem Maß wird zu „(alt) * Faktor“, damit der Parameter dranbleibt. Ohne Auswahl nimmt Enter die ganze Skizze (feste Kanten bleiben).
- **Grenzen:** Die Hilfskreise und -linien des Versatzes sind sichtbar und schneiden beim Stutzen. Wo das alles von Fusion abweicht, steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 4“.

**Muster, Bemaßen und neue Abhängigkeiten (Skizzen 5)**

*Rechteckige Anordnung* (Leiste „Muster“, Menü „Erzeugen“): Du wählst Kurven in der Skizze und dann „Rechteckige Anordnung“. Das Programm zeigt die Kopien schon vorab. Für jede der zwei Richtungen stellst du Anzahl und Abstand ein, entweder im Feld oder indem du am Pfeil ziehst. Der Abstand gilt von Kopie zu Kopie oder, nach Umschalten, für die ganze Reihe („Gesamtlänge“). „Symmetrisch“ legt Kopien auf beide Seiten der Vorlage. Die Richtung ist ab Werk die Achse der Skizze; du kannst auch eine Linie anklicken, dann folgt die Anordnung der Linie. Richtung 2 steht ab Werk senkrecht zu Richtung 1; hast du dort eine eigene Linie gewählt, bringt der Knopf „Senkrecht zu 1“ sie zurück. Ein Klick auf eine Kopie in der Vorschau nimmt sie heraus, ein zweiter Klick holt sie zurück. Enter legt das Muster an, Esc bricht ab.

*Runde Anordnung:* Kurven wählen, die Mitte anklicken (Fang, Raster und Strg wie beim Zeichnen), dann Anzahl und Winkel. „Voll“ verteilt die Kopien über den ganzen Kreis, „Winkel“ über den eingestellten Winkel, „Symmetrisch“ zu beiden Seiten der Vorlage. Am Ende des Bogens sitzt ein Griff für den Winkel.

*Anordnung auf Pfad:* Kurven wählen, dann den Pfad anklicken. Ein Klick nimmt den ganzen zusammenhängenden Pfad, auch über Ecken; an einer Verzweigung ist Schluss. Danach stellst du Anzahl, Abstand und Startpunkt ein und wählst, ob sich die Kopien mit dem Pfad drehen. Mit „Pfad wählen“ nimmst du weitere Kurven dazu oder heraus. Der Pfad muss in derselben Skizze liegen und darf nicht zur Vorlage gehören. Du kannst ihn später runden, brechen, kürzen oder dehnen, die Kopien folgen. Bekommt der Pfad dabei eine Lücke oder einen anderen Anfang, löst sich die Anordnung mit einem Hinweis auf, und die Kopien bleiben als normale Kurven liegen.

*Muster bleiben änderbar:* Ein Doppelklick auf eine Kopie oder die Vorlage öffnet das Muster wieder; Anzahl und Abstand lassen sich auch in der Liste der Maße oder mit Formeln und Parametern ändern. Ändert man die Vorlage, folgen die Kopien. Maße und Abhängigkeiten, die an Kopien hängen, bleiben bestehen. Ein Maß nur zwischen Kopien zeigt den Wert bloß an, denn Kopien folgen immer der Vorlage; eine andere Abhängigkeit nur an Kopien (etwa „waagerecht“) lehnt das Programm mit einer Meldung ab. Wird die Anzahl kleiner, entfallen die Abhängigkeiten der weggefallenen Kopien, und die Statuszeile nennt die Zahl. Löscht man eine Kopie, wird sie nur abgewählt, das Muster bleibt. Wird die Vorlage gelöscht oder gestutzt, löst sich das Muster auf; die Kopien bleiben als normale Linien liegen, auch das meldet die Statuszeile. Ein Muster hat höchstens 900 Plätze, die Vorlage mitgezählt (also höchstens 899 Kopien), und alle Kopien zusammen höchstens 3600 Kurven (Linien, Bögen, Kreise und so weiter); darüber lehnt das Programm es mit einer Meldung ab. Eine Abhängigkeit oder ein Bogen zwischen der Vorlage und einer eigenen Kopie wird abgelehnt, weil das im Kreis liefe.

*Skizzenbemaßung* (Taste D, Menü „Erzeugen“): Du klickst zwei Dinge an (oder eines) und dann an die Stelle, wo das Maß stehen soll; das Programm sucht sich das passende Maß. Bei zwei Punkten hängt es von der Zeigerlage ab, ob es das direkte, das waagerechte oder das senkrechte Maß wird; eine einzelne Linie macht es genauso. Ein Kreis gibt den Durchmesser, ein Bogen den Radius, eine Ellipse die Halbachse, die dem Zeiger näher liegt. Der Winkel zwischen zwei Linien liegt immer zwischen 0° und 180°; den Gegenwinkel wählt das Programm nicht über den Zeiger (anders als Fusion). Das Feld zeigt den gemessenen Wert; Enter legt das Maß mit diesem oder dem getippten Wert an. Ein Klick in die Zeichnung legt es ebenfalls an. Bemaßt du etwas gegen eine Mittellinie, entsteht ein Durchmessermaß (der doppelte Abstand, mit Ø). Mit Tab oder dem Knopf „Ø/R“ wechselst du zwischen Durchmesser und Radius; eine getippte Zahl bleibt dabei stehen. Ein Maß, das schon aus anderen folgt, wird nur anzeigend. Ein Doppelklick auf den Maßtext in der Zeichnung öffnet sein Feld, wie ein Doppelklick in der Liste.

*Konzentrisch, Kollinear, Glatt:* Drei neue Knöpfe im Skizzenfeld, auch im Menü und in den Einstellungen belegbar.
- **Konzentrisch:** Zwei Kreise, Bögen oder Ellipsen bekommen dieselbe Mitte. Linien gehen nicht.
- **Kollinear:** Zwei Linien liegen auf derselben Geraden, auch mit Abstand dazwischen.
- **Glatt:** Wo ein Spline an eine Linie, einen Bogen, einen Kegelschnitt oder einen anderen Spline stößt, geht die Kurve glatt und ohne Sprung in der Krümmung weiter. Dafür bekommt ein Spline durch Stützpunkte am Ende selbst die nötigen Griffe. Hängen die beiden Kurven schon zusammen, gilt Glatt an dieser Stelle, egal wo du sie anklickst. Liegen die Enden auseinander, zieht das Programm sie zusammen (das Ende, das dem Klick am nächsten liegt). Ein älteres Glatt an einem Bogen bleibt, wie es ist (nur tangential); wer die stetige Krümmung möchte, löscht es und setzt es neu. Zwischen einem festen Spline und einer Linie geht Glatt nicht, weil die Krümmung beider feststeht; die Meldung sagt das, dort bleibt „Tangente“.
Ist so eine Abhängigkeit schon erfüllt und überflüssig, steht das in der Meldung, ohne dass die Skizze widersprüchlich wird. Ist sie nur zum Teil überflüssig, sagt die Meldung das ebenfalls.

*Mitgenommen:* Das Langloch „Gesamt“ hält die Gesamtlänge als eigenes Maß, die Breite ändert sie nicht; die Breite muss ein wenig unter der Gesamtlänge bleiben. Der Rasterfang bindet jetzt an einen Punkt, der schon auf dem Rasterpunkt liegt, statt einen zweiten Punkt daraufzulegen (Strg schaltet das ab).

*Datei:* Nur Skizzen mit einem Muster oder einer der neuen Abhängigkeiten werden im neuen Format 15 gespeichert und lassen sich von älteren Programmversionen nicht mehr öffnen. Alle anderen Skizzen bleiben, wie sie waren.

*Wo es von Fusion abweicht oder wo das Verhalten aus dem Gedächtnis angenommen ist,* steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 5“.

**Projizieren, Schneiden, Silhouette sowie Konstruktionsebenen und -achsen (Skizzen 6, TP 5c)**

*Projizieren* (Taste P, Klappmenü „Projizieren/Einschließen“ in der Leiste): Du klickst eine Kante, eine Fläche oder einen ganzen Körper an, eine Kurve einer früheren Skizze oder eine Achse (Konstruktionsachse, BKS-Achse oder, wo kein Körper liegt, Ursprungsachse); die Strecke der Achse fällt senkrecht in die Skizzenebene. Auch eine Körperecke oder ein Konstruktionspunkt geht: Er wird ein fester Punkt in der Skizze, der seinem Vorbild folgt. Der Filter im Fenster steht auf „Angegebene Elemente“ oder „Körper“; mit „Körper“ genügt ein Klick auf den Körper. Eine Fläche ergibt ihre Randschleifen (außen und Löcher), ein Körper alle Kanten, die sich nicht zu einem Punkt abbilden; Kanten, die schon als projizierte Kurve in der Skizze liegen, kommen nicht doppelt. Die neuen Kurven sind normale, feste Kurven, die in der Skizze lila erscheinen und Profile bilden können. Schräge Bögen werden zu Ellipsenbögen, Kreise senkrecht zur Skizzenebene zu Linien. Freiformkanten werden zu festen Splines: exakt dieselbe Kurve, die dem Körper folgt und Profile bilden kann. Stutzen, Brechen, Dehnen, Kopieren, Spiegeln, Mustern und Bewegen gehen an ihnen nicht; Versetzen, Punkt auf Kurve, Tangente und Glatt gehen, Glatt aber nicht gegen eine Linie. Steht die Kante hochkant zur Skizzenebene, wird sie eine Linie. Nur Kanten, deren Projektion fehlschlägt, werden übersprungen; die Meldung zählt sie.

*Projektionsverknüpfung:* Ist der Schalter im Fenster an (Vorgabe), folgen die Kurven dem Körper, wenn er sich ändert. Ist er aus, entsteht feste Geometrie ohne Bezug. Findet die Skizze eine Kante nicht mehr oder ändert sie ihre Art, bleibt die Kurve an ihrer letzten Lage stehen; die Skizze zeigt im Baum ein kleines Warnzeichen, rechnet aber weiter, auch die Extrusionen darauf. Kommt am Körper später eine Kante hinzu, wird sie nicht von selbst ergänzt.

*Verknüpfung aufheben:* Eine gewählte projizierte Kurve wird mit dem Knopf „Verknüpfung aufheben“ im Abschnitt „Bearbeiten“ des Skizzenfelds zu normaler fester Geometrie; sie folgt dem Körper nicht mehr und ist nicht mehr lila. Ein Rückgängig-Schritt. Der Befehl lässt sich auch in den Einstellungen auf eine Taste legen.

*Schneiden:* Im Klappmenü „Schneiden“, dann eine Fläche oder mit dem Filter „Körper“ einen Körper anklicken. Die Skizzenebene schneidet ihn, und die Schnittkurven erscheinen als verknüpfte, feste, lila Kurven. Es geht mit analytischen Flächen (Ebene, Zylinder, Kegel, Kugel, Torus) in den Lagen, die der Kernel berechnen kann; am schrägen Kegel entstehen Ellipse, Parabel oder Hyperbel (Parabel und Hyperbel als feste Splines, sehr große oder sehr schlanke Ellipsen meist ebenfalls); ein Torus in allgemeiner Lage (etwa schräg geschnitten) ergibt ebenfalls feste Splines. Ändert ein Maß die Zahl der Stücke des Schnitts, folgt die Kurve nur noch einem Teil davon, ohne Warnung. Auch durch Freiformflächen und modellierte Gewindegänge geht der Schnitt; dort entstehen feste Splines. Kann das Programm eine Freiformfläche in einer Lage nicht schneiden, sagt es das.

*Silhouette:* Im Klappmenü „Silhouette“, dann eine gekrümmte Fläche anklicken. Ihr Umriss in Blickrichtung der Skizze (senkrecht zur Ebene) wird als verknüpfte Kurven übernommen: zwei Linien bei Zylinder und Kegel (rund oder oval, auch schräg zur Skizzenebene), ein Kreis bei der Kugel, zwei Kreise beim Torus mit Achse senkrecht zur Ebene. Andere Lagen lehnt der Befehl mit einer Meldung ab.

*Konstruktionsebenen* (Menü „Konstruieren“, ebenso im Fenster „Konstruktionsgeometrie“ mit Typ „Ebene“): Acht Arten, alle als Feature „Ebene 1“, „Ebene 2“ … im Baum, im neuen Ordner „Konstruktion“ (er erscheint erst mit der ersten Ebene).
- **Ebene versetzen:** Abstand zu einer Grundebene, ebenen Fläche oder anderen Ebene; auch negativ, auch als Formel.
- **Ebene an Winkel:** um eine gerade Körperkante oder eine Ursprungsachse (Knopf „Achse“ im Fenster), mit Winkel.
- **Mittelfläche:** zwischen zwei Ebenen oder ebenen Flächen; liegen sie nicht parallel, ist es die Winkelhalbierende.
- **Ebene durch drei Punkte:** Eckpunkte von Körpern oder der Ursprung.
- **Tangentialebene:** an einen Zylinder, Kegel oder eine Kugel, ausgerichtet an einer Ebene, mit Winkel.
- **Lotrechte Ebene:** steht senkrecht auf einer Ebene, einer ebenen Fläche, einem Zylinder oder einem Kegel; die Fläche wird an der gewünschten Stelle angeklickt.
- **Ebene durch zwei Kanten:** Erste und zweite Kante (gerade Kante, Skizzenlinie oder Achse) müssen in einer Ebene liegen, sonst meldet das Programm „Die Kanten liegen nicht in einer Ebene.“
- **Ebene entlang Pfad:** Der Pfad ist eine Kante, eine Skizzenkurve oder eine Achse. Mit dem Häkchen „Tangentenkette“ gehören alle tangential anschließenden Kanten dazu. Die Lage auf dem Pfad gibst du als Anteil oder als Abstand an.
- **Größe, Versatz und Anzeigegröße:** Das Feld „Größe“ bietet bei „Ebene versetzen“ und „Lotrechte Ebene“ „Abstand“ oder „Auf Objekt“, bei „Ebene entlang Pfad“ „Proportional“, „Absolut“ oder „Auf Objekt“. Bei „Lotrechte Ebene“ wählst du außerdem die „Ebenenrichtung“ („U“ oder „V“). Ein „Versatz“ lässt sich als Zahl oder Formel eingeben, und die „Anzeigegröße“ der Ebene ist „Standard“ oder „Erweitert“.
Die Ebene wird halbdurchsichtig orange gezeichnet, ohne dass Körper sie verdecken; die Ebene folgt ihren Bezügen, und ein verlorener Bezug zeigt den Fehler am Feature. Jedes Auswahlfeld im Fenster nimmt nur, was passt. Abstand und Winkel lassen sich tippen (Zahl oder Formel) oder wie in Fusion an der Vorschau ziehen: ein Pfeil entlang der Normale für den Abstand von „Ebene versetzen“, ein Drehpfeil am Rand für den Winkel von „Ebene an Winkel“ (Esc oder Rechtsklick nimmt nur den Zug zurück; der gezogene Wert ersetzt eine Formel). Die Tangentialebene hat einen Drehpfeil am Berührpunkt für ihren Winkel (um die Achse der Fläche). Kontextmenü der Zeile: Bearbeiten, Skizze erstellen, Umbenennen, Unterdrücken, Löschen.

*Skizze auf Konstruktionsebene:* „Skizze erstellen“ im Kontextmenü der Ebene im Baum. Die Skizze folgt der Ebene, wenn sich diese ändert.

*Skizzenebene neu festlegen:* Im Kontextmenü einer Skizze (Baum und Zeitleiste) oder über die belegbare Aktion; danach eine Grundebene (im Ordner „Ursprung“), eine ebene Fläche oder eine Konstruktionsebene anklicken. Die 2D-Zeichnung bleibt, projizierte Kurven werden auf der neuen Ebene nachgeführt. Bezüge auf Features, die im Verlauf nach der Skizze kommen, lehnt das Programm mit einer Meldung ab. Ein Rückgängig-Schritt; Esc hinterlässt nichts.

*Ein- und ausblenden:* Jede Zeile im Baum, die etwas in der 3D-Ansicht zeigt, hat links ein Auge: Körper, Skizzen, Konstruktionsebenen und im Ordner „Ursprung“ der Punkt, die drei Achsen und die drei Grundebenen. Ein Klick blendet das Objekt aus oder ein; es bleibt im Modell, wird aber nicht gezeichnet und lässt sich in der Ansicht nicht anklicken. Die Taste V schaltet das gewählte Objekt um. Die geöffnete Skizze hat kein Auge. Jeder Klick ist ein Rückgängig-Schritt, und die Sichtbarkeit wird mit der Datei gespeichert.

*Auge am Ordner:* Die Ordner „Körper“, „Skizzen“ und „Konstruktion“ haben ein eigenes Auge, das alles darin aus- oder einblendet; die Augen der einzelnen Zeilen bleiben dabei stehen. Das Auge am Ordner „Ursprung“ schaltet alles darin: Ist etwas an, geht alles aus, sonst alles an.

*Ursprungspunkt und Ursprungsachsen:* Sie stehen im Ordner „Ursprung“ über den Ebenen und sind anfangs ausgeblendet. Ein Klick auf die Zeile füllt das Feld eines Fensters oder das Werkzeug der Skizze, das gerade auf einen Punkt oder eine Achse wartet, sonst wählt er sie. „Bohrung“ nimmt den Ursprungspunkt nicht.

*Grundebenen:* Sie sind anfangs ausgeblendet (wie in Fusion). Eingeblendet lassen sie sich in der Ansicht anklicken; im Ordner „Ursprung“ geht das auch ausgeblendet. Mit einer gewählten Grundebene legt „Skizze erstellen“ die Skizze darauf, ebenso „Skizze erstellen“ im Kontextmenü der Zeile. In einem Ebenen-Fenster und bei „Skizzenebene neu festlegen“ übernimmt der Klick die Ebene; bei „Skizze erstellen“ und „Skizzenebene neu festlegen“ sind die Grundebenen dafür auch ausgeblendet im Bild zu sehen.

*Datei:* Nur Dateien mit einer Konstruktionsebene, einer Skizze auf einer Ebene, einer Schnitt- oder Silhouettenprojektion oder etwas Aus- oder Eingeblendetem werden im neuen Format 16 gespeichert und lassen sich von älteren Programmversionen nicht öffnen. Alle anderen Dateien bleiben, wie sie waren. Alte Kantenkopien auf Kurven, die es nicht mehr gibt, werden beim Laden verworfen. Ein eingeblendeter Ursprungspunkt, eine eingeblendete Ursprungsachse oder eine in eine Skizze projizierte Achse führt zum Dateiformat 54.

*Konstruktionsachsen* (Menü „Konstruieren“, unter den Ebenen nach einem Trennstrich sechs eigene Einträge, kein Untermenü): Sechs Arten wie in Fusion, jede mit eigenem Befehl, den du in den Einstellungen belegen kannst (eine Standardtaste gibt es nicht):
- **Achse durch Zylinder/Kegel/Torus:** die Mittellinie einer runden Fläche.
- **Achse lotrecht an Punkt:** Du klickst eine Fläche an; die Achse steht an der Klickstelle senkrecht auf ihr.
- **Achse durch zwei Ebenen:** die Schnittlinie zweier Ebenen (Grundebenen, Konstruktionsebenen oder ebene Flächen); parallele Ebenen gehen nicht.
- **Achse durch zwei Punkte:** eine Gerade durch zwei Punkte (Ecken von Körpern, Skizzenpunkte oder der Ursprung).
- **Achse durch Kante:** eine gerade Kante, eine Skizzenlinie oder eine Kreiskante (dann die Mittelachse senkrecht zum Kreis).
- **Achse lotrecht zur Fläche:** eine ebene Fläche und ein Punkt; die Achse steht an diesem Punkt senkrecht auf der Fläche.

Jede Achse steht als Schritt „Achse 1“, „Achse 2“ … im Ordner „Konstruktion“, hat ein Auge, lässt sich umbenennen, mit Doppelklick bearbeiten und löschen, und im Fenster zeigt die Ansicht eine Vorschau. Du kannst sie in der Ansicht oder im Baum anklicken, überall wo eine Achse gefragt ist: beim Drehen, bei „Ebene an Winkel“, im Drehprofil und bei der Zugrichtung von Entformschräge und Zugänglichkeit. Fehlt etwas, worauf sich die Achse stützt, zeigt der Schritt einen Fehler; das Programm nimmt dann nicht still etwas anderes. Dateien mit einer Konstruktionsachse haben das Dateiformat 36; ältere Programmversionen können sie nicht öffnen, Dateien ohne Achse bleiben wie sie waren. Das gilt für Windows und Ubuntu gleich.

*Fenster „Konstruktionsgeometrie“:* Ebenen, Achsen und Punkte teilen sich ein Fenster. Oben wählst du den „Typ“ („Ebene“, „Achse“ oder „Punkt“) und darunter die „Methode“. Beim Bearbeiten ist der Typ gesperrt: Eine Ebene bleibt eine Ebene. Die Einträge im Menü „Konstruieren“ öffnen das Fenster gleich mit der passenden Methode.

*Konstruktionspunkte* (Menü „Konstruieren“, nach den Achsen): Sechs Arten, jede mit eigenem Befehl und als Feature „Punkt 1“, „Punkt 2“ … im Ordner „Konstruktion“.
- **Punkt an Scheitelpunkt:** an einer Ecke.
- **Punkt durch zwei Kanten:** dort, wo sich zwei Kanten treffen.
- **Punkt durch drei Ebenen:** dort, wo sich drei Ebenen treffen.
- **Punkt in der Mitte des Kreises/der Kugel/des Torus:** Du klickst eine Kreiskante, einen Skizzenkreis, eine Kugel oder einen Torus an.
- **Punkt an Kante und Ebene:** dort, wo die Kante die Ebene trifft.
- **Punkt entlang Pfad:** auf einem Pfad, mit „Tangentenkette“ und der „Größe“ „Proportional“, „Absolut“ oder „Auf Objekt“, wie bei der Ebene entlang Pfad.

Ein Punkt kann nur auf frühere Schritte im Verlauf bauen. Fehlt etwas, worauf er sich stützt, zeigt der Schritt einen Fehler. Dateien mit einem Konstruktionspunkt haben das Dateiformat 39; Dateien mit einer der drei neuen Ebenenarten oder mit Versatz oder „Größe“ an einer Ebene haben das Dateiformat 38. Ältere Programmversionen lehnen sie als „zu neu“ ab, es gehen keine Daten verloren.

*Benutzerkoordinatensystem (BKS):* Der erste Eintrag im Menü „Konstruieren“. Du wählst einen „Fangpunkt“ (Punkt, Kante, Skizzenkurve, Profil oder Fläche) und stellst drei Winkel („X-Winkel“, „Y-Winkel“, „Z-Winkel“) und drei Versätze („Versatz X“, „Versatz Y“, „Versatz Z“) als Zahl oder Formel ein. Die „Achsausrichtung“ mit „Z-Achse“ und „X-Achse“ ist freiwillig. Die Griffe in der Ansicht ziehen Winkel und Versatz. Ursprung, Achsen und Ebenen des BKS lassen sich als Bezug wählen; im Baum hat jedes Teil ein Auge. Ein BKS kann nur auf frühere Schritte bauen; fehlt etwas, zeigt der Schritt einen Fehler. Dateien mit einem BKS haben das Dateiformat 41.

*Objektsichtbarkeit:* In der Navigationsleiste unter „Anzeigeeinstellungen“ (und im Menü „Ansicht“) blendet „Objektsichtbarkeit“ ganze Arten aus oder ein: „Alle Arbeitselemente“, „Ursprungsebenen“, „Konstruktionsebenen“, „Konstruktionsachsen“, „Konstruktionspunkte“, „Skizzen“ und „Benutzerkoordinatensysteme“. „Namen der Ursprungsebenen“ und „Namen der Konstruktionsebenen“ zeigen die Namen an den Ebenen. Jede Umschaltung ist ein Rückgängig-Schritt.

*Konstruktionsgeometrie in 3D-Skizzen:* Konstruktionsachsen und Konstruktionspunkte lassen sich in eine 3D-Skizze einbeziehen und auf Flächen projizieren; auch Ursprungs- und BKS-Achsen lassen sich auf Flächen projizieren. Ursprungsachsen, die in eine 3D-Skizze einbezogen sind, sind jetzt kürzer und gehen nicht mehr durch den Ursprung; in alten Dokumenten können sich Maße und Abhängigkeiten an ihren Enden dadurch verschieben. Prüfe solche Skizzen nach dem Öffnen. Eine Achse als neue Quelle beim Einbeziehen oder Projizieren führt zum Dateiformat 42.

*Wo es von Fusion abweicht oder wo das Verhalten aus dem Gedächtnis angenommen ist,* steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 6“, bei den Achsen im Abschnitt „TP 5c – Restpunkte und Konstruktionsachsen“.

**Text (Skizzen 8)**

Schrift in die Skizze schreiben, extrudieren und später ändern, wie in Fusion. Der Befehl „Text“ steht im Menü „Erzeugen“ (nicht in der Leiste) und lässt sich in den Einstellungen auf eine Taste legen; ab Werk hat er keine.

- **Text im Rahmen:** Zwei Klicks ziehen den Rahmen auf, dann öffnet sich im Skizzenfeld der Abschnitt „Text“. Dort tippst du den Text, auch über mehrere Zeilen (Eingabe macht eine neue Zeile, Strg+Eingabe ist OK). Der Rahmen besteht aus vier Konstruktionslinien. An ihnen gehen Maße und Abhängigkeiten wie an anderen Linien, so legst du Lage, Größe und Winkel fest. An die Buchstaben selbst gehen keine Maße. Der Text darf über den Rahmen hinausragen.
- **Text auf Pfad:** Im Abschnitt die Art auf „Text auf Pfad“ stellen und eine Kurve anklicken, etwa einen Kreis, einen Bogen oder einen Spline, auch Konstruktion oder projizierte Kurven. Die Buchstaben stehen einzeln auf der Kurve und drehen sich mit ihr, verbogen werden sie nicht. Oben auf einem Kreis steht der Text aufrecht und außen. „oberhalb“ und „unterhalb“ legen die Seite fest. Ändert sich die Kurve, folgt der Text.
- **An Pfad anpassen:** Ein Häkchen bei „Text auf Pfad“. Der Text verteilt sich dann über die ganze Länge der Kurve, die Höhe bleibt. Ausrichtung und Zeichenabstand sind dabei gesperrt.
- **Felder:** Schriftart (Liste mit Suche, alle Schriften des Rechners und dazu Montserrat und Roboto aus dem Programm), Fett und Kursiv, Höhe (Zahl, Einheit oder Formel), Zeichenabstand in Prozent (0 bis 1000), Winkel (nur im Rahmen), Umkehren waagerecht und senkrecht, Ausrichtung links, zentriert, rechts und im Rahmen oben, Mitte, unten. Jede Änderung zeigt sofort eine Vorschau. Hat eine Schrift keinen fetten oder kursiven Schnitt, wird er nachgebildet, und eine Zeile sagt es. Vorgabe ist Arial (sonst Montserrat), 5 mm hoch; das Werkzeug merkt sich die zuletzt benutzten Werte, solange das Programm läuft.
- **OK und Abbrechen:** OK legt den Text in einem Rückgängig-Schritt an. Esc, Rechtsklick, Werkzeugwechsel und „Abbrechen“ hinterlassen nichts, auch keinen Rahmen. Ein leerer Text wird abgelehnt. Ein Text hat höchstens 500 Zeichen.
- **Bearbeiten:** Ein Doppelklick auf den Text oder der Knopf „Text bearbeiten“ im Abschnitt „Bearbeiten“ öffnet ihn wieder mit seinen Werten. Auch der Wechsel zwischen „Text“ und „Text auf Pfad“ geht dort.
- **Auswählen und Löschen:** Ein Klick auf einen Buchstaben wählt den ganzen Text. Gelöscht wird nur der ganze Text. Eine Kurve, an der Text hängt, lässt sich erst löschen, wenn der Text gelöscht oder aufgelöst ist. Verschieben, Kopieren, Drehen und Skalieren nehmen den ganzen Text mit. Spiegeln, Muster, Versatz, Stutzen, Dehnen, Brechen, Abrunden und Fase gehen nicht an Buchstaben, Stutzen, Dehnen, Brechen, Abrunden und Fase auch nicht an den Rahmenlinien; die Meldung sagt dann, dass du den Text zuerst auflösen musst.
- **Text auflösen:** Im Menü „Ändern“ oder mit dem Knopf im Abschnitt „Bearbeiten“. Aus dem Text werden feste, einzelne Kurven, der Rahmen verschwindet. Zurück geht es nur mit Rückgängig. Feste Kurven erkennst du wie in Fusion an ihrer Farbe; ein Schild „fix“ erscheint nur, wenn du die Fixierung in der Liste „Abhängigkeiten der Skizze“ wählst. Dort lässt sich jede Fixierung auch einzeln löschen. Das gilt für alle Fixierungen, nicht nur für aufgelösten Text.
- **Profile mit Löchern:** Die Buchstaben sind Profile zum Extrudieren und Drehen. Das Innere von „o“, „a“ oder „B“ bleibt offen und wird zum Loch.
- **Ganzer Text als Profil:** Ein Klick auf einen Buchstaben wählt beim Extrudieren alle Buchstaben des Textes, Strg+Klick nur einen. In der Liste steht je Text eine Zeile „Text „…““, die alle seine Profile umschaltet. Ändert sich später nur Lage, Höhe oder Winkel des Textes, bleibt die Extrusion an ihren Buchstaben.
- **Fehlende Schrift:** Öffnest du eine Datei auf einem Rechner ohne die Schrift, setzt das Programm den Text mit Montserrat. Der Abschnitt „Text“ sagt es, und die Skizze zeigt im Baum ein Warnzeichen. Der Name der Schrift bleibt in der Datei; auf einem Rechner mit der Schrift sieht der Text wieder aus wie vorher. Zeichen, die die Schrift nicht hat, kommen aus Roboto; fehlen sie auch dort, bleibt ihr Platz leer, mit Hinweis.
- **Datei:** Eine Skizze mit Text wird im neuen Format 18 gespeichert; ältere Programmversionen melden dann „zu neu“. In der Datei stehen nur der Name der Schrift und die Kurven, nie die Schriftdatei. Alle anderen Dateien bleiben unverändert.

*Wo es von Fusion abweicht oder wo das Verhalten aus dem Gedächtnis angenommen ist,* steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 8“.

**DXF, SVG und Leinwand (Skizzen 9)**

Zeichnungen aus anderen Programmen holen und ein Foto oder Bild als Vorlage auf eine Ebene legen, wie in Fusion. Alles steht im neuen Menü „Einfügen“ (zwischen „Erzeugen“ und „Zeichnung“): „DXF einfügen …“, „SVG einfügen …“ und „Leinwand …“. Alle drei lassen sich in den Einstellungen auf eine Taste legen; ab Werk haben sie keine.

- **DXF einfügen:** Du wählst die Datei, die Ebene (oder ebene Fläche), die Einheit und den X-Abstand und Y-Abstand. Die Einheit nimmt das Programm aus der Datei, auch seltene wie Mil, Yard, Dezimeter oder Mikrometer; steht sie nicht in der Liste (Millimeter, Zentimeter, Meter, Zoll, Fuß), kommt sie als eigener Eintrag „… (aus der Datei)“ dazu. Nennt die Datei keine, steht die Anzeigeeinheit aus den Einstellungen da, mit einem Hinweis. Eine Vorschau zeigt alles in der Ansicht, bevor du OK drückst. Eingelesen werden Linien, Kreise, Bögen, Ellipsen, Polylinien (auch mit Rundungen), Splines, Punkte, Texte und Blöcke samt Reihen. Die Geometrie bleibt frei: Du kannst sie bemaßen und ändern. Berühren sich Endpunkte, werden sie ein gemeinsamer Punkt, damit aus geschlossenen Konturen Profile werden.
- **Eine Skizze oder eine je Layer:** Die Layer der Datei stehen mit Häkchen in einer Liste. „Eine Skizze“ legt alles in eine neue Skizze, „Eine Skizze pro Layer“ macht aus jedem angehakten Layer eine Skizze mit dem Layernamen. Ist schon eine Skizze offen, kommt alles dort hinein; die Auswahl der Ebene und „pro Layer“ entfallen.
- **SVG einfügen:** Gleiche Felder, dazu Z-Winkel, Horizontal und Vertikal spiegeln und Skalierung. Ein Bildpunkt (px) zählt 25,4 / 96 mm, also 96 Punkte je Zoll. Das Bild steht in der Skizze aufrecht. In der Ansicht ziehst du es an Griffen: frei verschieben, entlang einer Achse, drehen und skalieren; Felder und Griffe zeigen dasselbe. Die Vorschau startet mit ihrer Mitte auf dem Ursprung. SVG-Kurven werden fest eingefügt (wie in Fusion) und lassen sich danach mit „Fixierung aufheben“ bearbeitbar machen.
- **Kontrollpunktrahmen:** Ein Häkchen zeigt für alle eingefügten Splines dauerhaft das Kontrollpolygon. Der Rahmen wird mitgespeichert; eine Datei mit Rahmen braucht darum das neue Format 19 (siehe „Datei“).
- **Was übersprungen wird:** DXF: Bemaßungen, Schraffuren, Flächenfüllungen, 3D-Elemente, Bilder und alles, was nicht in der XY-Ebene liegt. SVG: Text (Hinweis: Text vorher in Pfade umwandeln), Bilder, Masken, Clip-Pfade, Muster, Filter und Pfeilspitzen; Formen mit Muster oder Filter kommen trotzdem mit ihrem Umriss. Auch ein einzelnes Element, das die Skizze nicht nimmt (etwa ein Text mit mehr als 500 Zeichen oder in einer Schrift ohne passende Zeichen), wird ausgelassen und gezählt; der Rest kommt trotzdem. Nach dem Einfügen sagt eine Meldung, was ausgelassen wurde, zum Beispiel „12 Bemaßungen und 3 Schraffuren übersprungen“. Enthält eine Datei gar nichts Brauchbares, sagt der Dialog das gleich nach dem Lesen.
- **Große und kaputte Dateien:** Gelesen wird im Hintergrund mit Fortschrittsbalken und „Abbrechen“. Eine kaputte oder zu große Datei ergibt eine verständliche Meldung im Dialog, der Dialog bleibt offen und nichts wird angelegt. Es gelten Grenzen: höchstens 100 000 Elemente, Blöcke höchstens 16 Ebenen tief, DXF und SVG höchstens 256 MiB, Bilder höchstens 64 MiB und 16 384 Bildpunkte je Kante, alle Bilder eines Dokuments zusammen höchstens 1 GiB (das prüft schon das Einfügen einer Leinwand). Liegt die eingefügte Geometrie außerhalb des Rechenbereichs (über 1000 km), bricht das Einfügen mit einer Meldung ab.
- **Rückgängig:** Einfügen ist ein einziger Rückgängig-Schritt, auch mit mehreren Skizzen. Esc, „Abbrechen“ und Werkzeugwechsel hinterlassen nichts. Während du einen Griff ziehst, bricht Esc (oder ein Rechtsklick) nur das Ziehen ab, nicht den ganzen Dialog. In einer offenen Skizze schließt Esc nur den Dialog; das Skizzenwerkzeug bleibt.
- **Leinwand:** Ein Bild (PNG, JPG oder TIFF; der Inhalt muss zur Endung passen) wird auf eine Ebene oder ebene Körperfläche gelegt. Felder: Bild, Ebene (oder ebene Fläche), Deckkraft (ab Werk 50), „Durch Objekte anzeigen“ (an), „Auswählbar“ (an), X-Abstand und Y-Abstand, Z-Winkel, Skalierung, Horizontal und Vertikal spiegeln. Die Skalierung geht mit dem Häkchen „Seitenverhältnis beibehalten“ als „Skalierung XY“ oder getrennt als „Skalierung X“ und „Skalierung Y“. Ab Werk ist ein Bildpunkt ein Millimeter. Skizzenkurven liegen immer über der Leinwand. Eine Leinwand lässt sich nicht einfügen, solange eine Skizze offen ist; zuerst „Skizze fertig stellen“.
- **Auswählen:** Eine „auswählbare“ Leinwand lässt sich in der Ansicht anklicken; durchsichtige Stellen des Bildes zählen nicht. Eine nicht auswählbare wird durchklickt.
- **Baum und Auge:** Im Baum gibt es den Ordner „Leinwände“ mit einem Auge für den Ordner und für jede Leinwand. Ein Doppelklick oder Rechtsklick → „Leinwand bearbeiten“ öffnet die Felder wieder (das Bild selbst lässt sich dabei nicht tauschen); außerdem gibt es „Löschen“ und „Umbenennen“.
- **Kalibrieren:** Rechtsklick auf die Leinwand im Baum → „Kalibrieren“ (lässt sich in den Einstellungen auch auf eine Taste legen, ab Werk ohne). Wie alle Leinwand-Befehle geht es nicht, solange eine Skizze offen ist. Zwei Punkte auf dem Bild anklicken, den echten Abstand ins Feld am Zeiger tippen (Einheiten und Formeln gehen) und Enter drücken. Die Leinwand wird um den ersten Punkt so skaliert, dass der Abstand stimmt; das Seitenverhältnis bleibt. Esc bricht ohne Spur ab. Eine ausgeblendete Leinwand lässt sich nicht kalibrieren.
- **Leinwand auf einer Körperfläche:** Sie steht im Verlauf und folgt der Fläche, wenn sich der Körper ändert. Ist die Fläche nicht mehr da oder nicht mehr eben, bleibt die Leinwand an ihrer letzten Stelle, und das Feature zeigt eine Warnung.
- **Datei:** Nur ein Dokument mit einer Leinwand oder mit einer Kurve, deren Kontrollpunktrahmen an ist, wird im neuen Format 19 gespeichert; ältere Programmversionen melden dann „zu neu“. Das Bild steckt in der Datei, jedes Bild nur einmal, auch wenn mehrere Leinwände es nutzen. Rückgängig hält das Bild nicht mehrfach vor. DXF und SVG ohne Kontrollpunktrahmen brauchen kein neues Format. Alle anderen Dateien bleiben unverändert.
- **Wirkung auf anderes:** Leinwände sind nur eine Zeichenhilfe. Zeichnungen, STEP-, STL- und 3MF-Export und Vorschaubilder enthalten sie nicht.
- **Zahlen:** 10 000 Linien einfügen dauert gemessen 0,015 s, die Profile aus 2500 Flächen brauchen 0,259 s (Release-Build). An der Grenze von 100 000 Linien geht das Einfügen in 0,07 s, die Profilsuche danach braucht aber etwa 23 s. Langsam sind lange Ketten aus Bögen (gerundete Polylinien): 500 Bögen etwa 11 s, 1000 Bögen über eine Minute, und ebenso lange jeder Zugschritt daran. Sehr viele SVG-Kurven (100 000) machen das Ziehen der Griffe zäh (knapp 1 s je Bild).

*Wo es von Fusion abweicht oder wo das Verhalten aus dem Gedächtnis angenommen ist,* steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 9“.

**3D-Skizze (Skizzen 10)**

Kurven frei im Raum zeichnen, etwa einen Rohrverlauf oder einen Kabelweg, und Kurven auf vorhandene Körper legen, wie in Fusion. Später sollen solche Kurven als Pfad für Sweep und Rohr dienen; das gibt es noch nicht. Bis dahin sind sie Bezug, Hilfe beim Konstruieren und Quelle für „Projizieren“ in andere Skizzen.

- **Einschalten:** In der Skizzenpalette steht neben dem Namen der Haken **3D-Skizze**. Er gehört zur Skizze und wird mit ihr gespeichert; das Umschalten ist ein Rückgängig-Schritt. Nimmst du den Haken weg, bleibt schon Gezeichnetes stehen.
- **Triade:** Ist der Haken gesetzt und ein Zeichenwerkzeug aktiv, erscheint die Triade: drei farbige Ebenen (XY, YZ, ZX), drei Achsen und drei Drehbögen. Sie beginnt am Ursprung mit der Ebene XY und springt nach jedem gesetzten Punkt auf diesen Punkt. Ein Klick auf ein Ebenenquadrat macht diese Ebene aktiv. **Alt** (allein gedrückt) schaltet die Ebene weiter, **Tab** schaltet reihum einen Drehgriff aktiv, dessen Winkel du dann tippen kannst. Ziehen an einem Drehbogen dreht die Ebene, mit Winkelfang alle 15°. Das Rechtsklickmenü hat „Triadenausrichtung zurücksetzen“, „Drehgriffe anzeigen“ und „Ebenen anzeigen“. Alle Tasten der Triade lassen sich in den Einstellungen ändern.
- **Punkte setzen:** Ein Klick setzt den Punkt auf die aktive Ebene. Fährst du an einer Achse der Triade entlang, erscheint eine gestrichelte Verlängerung, und der Punkt rastet dort ein; liegt die Achse auf einer Skizzenachse, entsteht dabei „Horizontal“, „Vertikal“ oder „Parallel zu Z“. Mit gehaltenem **Pfeil hoch** bleibt der Punkt an seiner Stelle in der Ebene und geht nur noch in die Höhe. Linie und Spline zeigen die Felder Länge und Winkel. Schaust du fast flach auf die aktive Ebene, setzt ein Klick nichts, und ein Hinweis bittet, die Ansicht zu drehen.
- **Welche Werkzeuge:** Linie, Bogen, Spline, Rechteck, Kreis, Ellipse, Punkt, Text, Kegelschnitt, Polygon und Langloch, jeweils in allen Arten. Kreise, Bögen, Rechtecke und die anderen ebenen Formen entstehen in der aktiven Triadenebene. Kreis, Polygon und Rechteck zeigen dort dieselben Felder am Zeiger wie in 2D; bei den übrigen Formen setzt du die Maße danach. Zeichnest du in der Skizzenebene selbst, entsteht ganz normale 2D-Geometrie, die Profile bildet.
- **Abhängigkeiten und Maße:** Deckungsgleich, Horizontal/Vertikal, Tangential, Gleich, Parallel, Senkrecht, Fest, Mittelpunkt, Konzentrisch und Kollinear wirken auch auf 3D-Kurven. Horizontal und Vertikal heißen in 3D „parallel zur X- bzw. Y-Achse“; für die Z-Achse gibt es „Parallel zu Z“. Bemaßen geht mit Abstand, Länge, Radius, Durchmesser und Winkel; waagerechte und senkrechte Maße gibt es an 3D-Kurven nicht. Andere Abhängigkeiten (etwa Symmetrisch) sind an 3D-Kurven gesperrt, ein Hinweis sagt warum.
- **Was mit 3D-Kurven nicht geht:** Sie bilden keine Profile. Stutzen, Dehnen, Brechen, Rundung, Fase, Versatz, Muster, Spiegeln und Skalieren lassen sie bei der Auswahl aus.
- **3D-Geometrie einbeziehen:** In der Klappliste „Projizieren/Einbeziehen“. Du wählst Kanten, Flächen (alle Randkanten), Körperecken, Konstruktionsebenen (die vier Randlinien), Konstruktionsachsen, den Ursprung oder Kurven früherer Skizzen. Sie kommen in Raumlage, lila und verknüpft in die Skizze und folgen dem Körper, wenn er sich ändert. Das geht auch ohne den Haken „3D-Skizze“.
- **Auf Fläche projizieren:** Der Dialog hat die Felder Flächen, Kurven und Projektionsart: „Nächster Punkt“ legt jeden Punkt der Kurve auf den nächsten Punkt der Fläche, „Entlang Vektor“ schiebt die Kurve in einer gewählten Richtung auf die Fläche. Läuft die Kurve über den Rand der Fläche, wird sie dort geteilt. Kurven der offenen Skizze sind als Quelle nicht wählbar; nimm Kurven einer anderen, früheren Skizze. Trifft nichts, sagt eine Meldung „Die Kurven treffen die Flächen nicht“.
- **Schnittkurve:** Der Dialog hat die Felder Kurve und Kurven/Flächen. Die Kurve wird in Richtung ihrer Skizzenebene gedacht verlängert und mit Flächen, Ebenen oder einer Kurve aus einer anderen Skizze geschnitten. Trifft sie mehrmals, entstehen alle Schnittkurven auf einmal, bei zwei sich kreuzenden Kreisen etwa die obere und die untere Schlaufe. Als Kurven zählen nur 2D-Skizzenkurven.
- **Verschieben aus der Ebene:** In einer 3D-Skizze hat „Verschieben/Kopieren“ zusätzlich Z-Abstand, X-Winkel und Y-Winkel, dazu einen Z-Pfeil und zwei Drehbögen am Griff. Was so bewegt wird, wird 3D-Geometrie. Abhängigkeiten, die es in 3D nicht gibt, entfallen dabei, eine Meldung nennt ihre Zahl; Rückgängig holt alles zurück.
- **Bezug verloren:** Ändert sich eine Quelle so, dass sie mehr oder weniger Stücke ergibt, oder fehlt sie, bleiben die Kurven an ihrer letzten Stelle, und die Skizze zeigt eine Warnung. Dauert die Neuberechnung zu lange (über 2 s), bleibt die gespeicherte Lage, ebenfalls mit Warnung.
- **Rückgängig:** Jeder Befehl ist ein Schritt; Esc, Rechtsklick und Werkzeugwechsel hinterlassen nichts. Die Lage der Triade gehört nicht zum Dokument.
- **Datei:** Nur Skizzen mit 3D-Inhalt oder gesetztem Haken werden im neuen Format 20 gespeichert; ältere Programmversionen melden dann „zu neu“. Alle anderen Dateien bleiben unverändert, und 2D-Skizzen rechnen so schnell wie vorher.

*Wo es von Fusion abweicht oder wo das Verhalten aus dem Gedächtnis angenommen ist,* steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 10 (3D-Skizze)“.

**Zeichnen und Prüfen (Skizzen 11a)**

Neue Zeichenwerkzeuge, ein Blick auf die Krümmung und Hilfen, um zu sehen, was in einer Skizze noch nicht festgelegt ist. Bedienung wie in Fusion.

- **Mittelpunktlinie:** Im Skizzenfeld schaltest du zwischen „Linie“ und „Mittelpunktlinie“ um. Der erste Klick ist die Mitte, der zweite ein Ende; die Linie entsteht gleich lang in beide Richtungen. Die Länge, die du tippst, gilt für die ganze Linie. Klickst du zuerst auf einen vorhandenen Punkt, wird er die Mitte. Danach beginnt die nächste Linie von vorn. Enter, Esc und Rechtsklick beenden.
- **Übergangskurve:** Unter „Bearbeiten → Ändern“. Du klickst zwei Enden an, und eine glatte Kurve verbindet sie. „Tangential“ lässt die Richtungen an den Enden gleich, „Krümmung“ gleicht zusätzlich die Rundung an (ab Werk). Die Kurve ist ein Spline mit Kontrollpunkten und lässt sich danach wie jeder andere bearbeiten; ein Schritt in „Rückgängig“ nimmt sie samt Abhängigkeiten zurück. Als Quelle gehen Linie, Bogen, Ellipsenbogen, beide Splinearten und Kegelschnitt. In einer 3D-Skizze gibt es sie nicht. Bei manchen Lagen schwingt die Kurve weit aus.
- **Krümmungskamm:** Ein Rechtsklick auf eine gewählte Kurve zeigt den Menüpunkt „Krümmungsanzeige ein/aus“. Ist der Kamm aus, öffnet er den Dialog „Krümmungsanzeige einrichten“ (Dichte und Maßstab, mit Vorschau); ist er an, schaltet er ihn aus. Die Zähne stehen auf der Außenseite der Rundung, eine Linie verbindet die Spitzen. Der Kamm gilt für Bogen, Kreis, Ellipse, Splines und Kegelschnitt, nicht für Linien. Er bleibt in der Datei und ist auch nach „Skizze fertig stellen“ zu sehen. Ein Rechtsklick auf eine noch nicht gewählte Kurve wählt sie nicht; wähle sie zuerst.
- **Bogen „Mittelpunkt“:** Er folgt jetzt der Richtung, in die du die Maus bewegst, im und gegen den Uhrzeigersinn, auch über 180° hinaus. Zurück über den Start dreht die Richtung um. Das Feld „Öffnungswinkel“ zeigt die wirkliche Öffnung.
- **Winkelmaß:** Bei zwei Linien entscheidet die Lage des Zeigers, ob du den Winkel oder den Gegenwinkel (180° minus Winkel) bemaßt, in den vier Feldern zwischen den Linien. Du siehst den Wert schon vor dem Klick.
- **Felder am Zeiger:** Sie folgen dem Zeiger und nehmen keinen Mausklick an; ein Klick setzt den Punkt wie sonst. Tab wechselt das Feld. In der 3D-Skizze haben jetzt auch Kreis („2 Punkte“ und „Mittelpunkt-Durchmesser“), Polygon und Rechteck ihre Felder, in der Ebene der Triade; die Seitenzahl des Polygons kommt per Tab. Der Kreis „2 Tangenten“ fragt den Radius, das Polygon über eine Kante erst Länge und Winkel, dann die Seitenzahl.
- **Status und Schloss:** Oben im Skizzenfeld steht „Status: Unterbestimmt“, „Bestimmt“, „Widerspruch“ (rot) oder „nicht gelöst“ (orange). Ist alles bestimmt, zeigt der Eintrag der Skizze im Baum ein rotes Schloss. „Skizze berechnen“ rechnet die ganze Skizze neu.
- **Unterbestimmte finden:** Im Skizzenfeld listet der Knopf alle Elemente, die sich noch bewegen lassen („Linie 3“, „Punkt 2“). Ein Klick auf eine Zeile wählt das Element und holt es ins Bild. Bei Kurven löscht das X sie samt Endpunkten und Maßen (ein Schritt in „Rückgängig“); Zeilen für einzelne Punkte haben kein X. „Bestimmte ausblenden“ dämpft alles, was schon feststeht. Die Liste bleibt beim Bemaßen offen und zeigt am Ende „Keine unterbestimmten Elemente“.
- **Verlorene Projektionen:** Löschst du einen Körper, auf den sich projizierte Kurven beziehen, bleibt die Skizze jetzt stehen und zeigt eine Warnung; die Kurven bleiben gelb an ihrer letzten Stelle. Der Dialog „Verlorene Projektionen“ (Rechtsklick auf die Skizze im Baum oder auf den Schritt in der Zeitleiste) bietet „Neu verknüpfen“ (du wählst eine neue Quelle), „Verknüpfung aufheben“, „Geometrie löschen“ und „Übrige Geometrie abblenden“. „Neu verknüpfen“ geht nicht für „Auf Fläche projizieren“ und „Schnittkurve“; dort hebst du die Verknüpfung auf und projizierst neu. Nach dem Laden einer Datei steht eine verlorene Kurve an der gespeicherten Lage, nicht an der letzten.
- **Große Skizzen rechnen schneller:** Lange Ketten, etwa aus einer DXF-Datei mit vielen Bögen, lassen sich flüssig ziehen: 200 Kurven in 3D brauchen etwa 0,03 s, wenn du einen Punkt mit der Maus ein Stück ziehst, statt vorher gut 30 s, 1000 Bögen aus einer DXF-Datei etwa 0,01 s. Beim Ziehen großer Gruppen können Färbung und Status kurz anders sein als im Ruhezustand; nach dem Loslassen stimmen sie.
- **Löschen:** Löschst du eine Kurve mit Entf oder dem X der Liste, gehen ihre freien Endpunkte samt Maßen mit. Punkte, die noch eine andere Kurve benutzt, eingezogene Punkte (Ziele von „3D-Geometrie einbeziehen“, mit ihrer Fixierung und Verknüpfung) und die Mitte eines Kreismusters bleiben stehen. Einen mit dem Punktwerkzeug gesetzten Punkt, an dem du eine Linie begonnen hast, kann das Programm nicht von einem Linienende unterscheiden: Er geht mit der Linie.
- **Datei:** Eine Skizze mit Krümmungskamm, Übergangskurve (Tangente am Ende, das heißt: Die Kurve verläuft am Ende in derselben Richtung wie die Linie oder der Bogen, an den sie anschließt), glattem Ellipsenbogen oder einem Gegenwinkel wird im neuen Dateiformat 21 gespeichert, ebenso eine Skizze mit einer projizierten Kurve, deren Quelle fehlt oder hinter der Skizze steht; ältere Programmversionen melden dann „zu neu“. Alle anderen Dateien bleiben unverändert.

*Wo es von Fusion abweicht oder wo das Verhalten aus dem Gedächtnis angenommen ist,* steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 11a (Zeichnen und Prüfen)“.

**Übernehmen und Ordnen (Skizzen 11b)**

Skizzen kopieren, als DXF speichern, im Baum ordnen und Texte und Kurven aus Körpern übernehmen. Bedienung und Namen wie in Fusion.

- **Kopieren, Ausschneiden, Einfügen:** In der Skizze wählst du Kurven oder Punkte und drückst Strg+C, Strg+X oder Strg+V (auch im Rechtsklickmenü und im Menü „Bearbeiten“; die Tasten lassen sich in den Einstellungen ändern). Eingefügt wird in dieselbe Skizze, in eine andere Skizze oder in ein anderes Dokument. Nach Strg+V hängt die Kopie am Zeiger und lässt sich verschieben; ein Klick, Enter oder OK setzt sie, Esc lässt sie an der Stelle der Quelle. Einfügen und Verschieben sind zusammen ein Schritt in „Rückgängig“. Abhängigkeiten und Maße, die ganz innerhalb der Auswahl liegen, kommen mit. Ein fester Spline bleibt in der Kopie fest und an der Quelllage. Die Zwischenablage gilt nur innerhalb von PlanoraCAD.
- **Skizze als DXF speichern:** Rechtsklick auf eine Skizze im Baum, „Als DXF speichern“. Im Fenster stellst du die Einheit ein (vorgewählt ist die Anzeigeeinheit des Dokuments) und ob projizierte Geometrie und Konstruktionsgeometrie mitkommen. Danach wählst du die Datei; der Skizzenname ist der Dateiname. Das Dokument ändert sich dabei nicht. So lässt sich eine Skizze für Laser oder Fräse weitergeben. Es gehen nur ebene Skizzen („Nur ebene Skizzen lassen sich als DXF speichern.“).
- **Skizzengruppen:** Im Baum, Ordner „Skizzen“, wählst du mit Strg-Klick mehrere Skizzen und legst im Rechtsklickmenü „Gruppe erstellen“ an. Eine Gruppe hat Pfeil, Auge und Namen; das Auge blendet alle Skizzen darin aus. Skizzen und Gruppen ziehst du auf eine Gruppe oder zurück auf den Ordner; „Umbenennen“, „Gruppe auflösen“ und „Löschen“ (löst auf) stehen im Menü der Gruppe. Jede Änderung ist ein Schritt in „Rückgängig“.
- **Texthöhe als Formel:** Das Feld „Höhe“ eines Textes nimmt eine Formel mit Parametern (zum Beispiel `Breite / 4`). Ändert sich der Parameter, wächst oder schrumpft der Text mit.
- **Parameter im Text:** In einem Text steht `{Name}` für den Wert eines Parameters; `{Breite} mm` zeigt „20,00 mm“. Das Gespeicherte bleibt, wie du es getippt hast. Löschst du einen Parameter, der nur in einem Text vorkommt, fragt das Programm „<Name> wird in <Skizze> benutzt.“; bei „Durch den Wert ersetzen“ bleibt `{Name}` im Text wörtlich stehen und die Skizze warnt.
- **Drehgriff am Text:** Ein einzelner Text im Rahmen hat im Auswahlwerkzeug einen Griff 20 Pixel über der oberen Linie. Du drehst den Text um die Ecke 0 des Rahmens; Esc und Rechtsklick brechen ab, ein Werkzeugwechsel mitten im Zug ebenfalls. Hält eine Abhängigkeit den Winkel, bleibt der Text stehen und die Statuszeile sagt es. Beim Ziehen steht der Winkel wie in Fusion als Feld neben dem Zeiger. Passt ein Text nicht mehr in seinen Rahmen, wächst der Rahmen mit (er schrumpft nicht von selbst).
- **Drehprofil:** Im Klappmenü „Projizieren/Einschließen“. Du wählst Körper (oder bestimmte Elemente) und eine Achse; der Umriss wird um die Achse in die Skizzenebene gedreht und kommt als Kurven in die Skizze. „Achse projizieren“ legt die Achse gleich in die Skizze, „Umkehren“ wechselt die Seite, „Toleranz“ bestimmt die Genauigkeit. Mit „Projektionsverknüpfung“ folgt der Umriss den Körpern; ohne sie sind die Kurven frei beweglich (feste Splines bleiben fest). Es gehen nur Drehkörper um die gewählte Achse (Ebenen senkrecht zur Achse, Zylinder, Kegel, Kugel, Torus um dieselbe Achse), sonst meldet das Programm das und legt nichts an. „Neu verknüpfen“ gibt es für das Drehprofil nicht.
- **Isoparametrische Kurve:** Im Klappmenü „Projizieren/Einschließen“. Du wählst eine Körperfläche und optional einen Punkt darauf. Die U- oder V-Linien der Fläche kommen als 3D-Kurven in die Skizze, die dabei zur 3D-Skizze wird. „Einzeln“ legt eine Kurve durch den Punkt oder bei einem getippten Wert „Entfernung“ (0 bis 1), „Verteilt“ legt bis zu 50 Kurven gleichmäßig über die Fläche. Mit „Projektionsverknüpfung“ folgen die Kurven der Fläche. „Neu verknüpfen“ geht je Gruppe einzeln.
- **Datei:** Eine Skizze mit Gruppen, einer Höhenformel, einem Drehprofil oder einer Isokurve wird im neuen Dateiformat 22 gespeichert; ältere Programmversionen melden dann „zu neu“. Alle anderen Dateien bleiben unverändert, auch beim Laden und wieder Speichern. Gilt für Windows und Ubuntu gleich.

*Wo es von Fusion abweicht oder wo das Verhalten aus dem Gedächtnis angenommen ist,* steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Skizzen 11b (Übernehmen und Ordnen)“, am Ende die Liste „Mit Fusion abgleichen“.

**Was (noch) nicht geht**
- Eine Fläche, die sich selbst in einem Punkt berührt (zum Beispiel ein Kreis, der innen den Rand berührt, oder zwei Kreise, die sich innen berühren), erscheint als Profil, lässt sich aber nicht zu einem Körper machen. Fusion kann das.
- Ellipsen- und Splineprofile werden seit Teilprojekt 7 zu Körpern (siehe „Freiformflächen“). Splines durch Stützpunkte lassen sich stutzen, aber nicht dehnen; Splines mit Kontrollpunkten und Kegelschnitte gehen beides.
- Drehen (Körper): Teilwinkel, Löcher im Profil und Profile ohne Kante auf der Achse gehen jetzt (siehe „Drehen“). Ein Profil, das auf beiden Seiten der Achse liegt, lehnt das Programm ab.
- Skizzen auf den Grundebenen, auf ebenen Körperflächen und auf Konstruktionsebenen.
- Die Silhouette geht nicht mit Freiformflächen, zum Beispiel Gewindeflanken. Die Booleschen Operationen kennen den schrägen Kegel weiter nicht.
- Fang und Ausrichtungslinien gibt es nur in den Zeichenwerkzeugen, nicht beim Ziehen im Auswahlwerkzeug. Für die Richtung zählen alle Linien als Vorbild, nicht nur die zuletzt überfahrenen.
- Mehrdeutige Lagen (z. B. ein Winkel um 180° gedreht) entscheidet der nächstgelegene Zustand; es gibt keine Auswahl der Lösung.
- Der Solver rechnet je zusammenhängender Gruppe; ab 30 Variablen mit dünnen Matrizen (siehe „Zeichnen und Prüfen“), darunter mit dichten. Unveränderte Gruppen werden nicht neu gerechnet (auch beim Ziehen nicht); große Gruppen ziehen sich flüssig (500 Bögen aus einer DXF-Datei: etwa 0,015 s je Zugschritt im Release-Build). Widersprüchliche Gruppen sind langsamer: Beim Ziehen sucht der Solver dort nicht nach der Ursache, das holt er am Ende des Ziehens nach; hat eine Gruppe mehr als 48 Abhängigkeiten, meldet er statt der genauen Ursache „nicht lösbar“ mit den verletzten Abhängigkeiten.
- Die Linien fertiger Skizzen werden von Körpern verdeckt, die davor liegen. Sichtbare Linien und Punkte lassen sich anklicken, auch wenn die Skizze fertig ist.
- Text: keine einlinigen Schriften (SHX), keine Text-Parameter (ein Parameter lässt sich nur als `{Name}` in den Text einsetzen, siehe „Übernehmen und Ordnen“), kein einstellbarer Zeilenabstand, kein automatischer Umbruch am Rahmen, keine Winkelanzeige am Drehgriff des Rahmens, keine senkrechte Schreibrichtung, kein Unterstreichen, keine Farb- und Bitmap-Schriften, kein Text als Beschriftung in Zeichnungen. Gravieren und Prägen auf gekrümmte Flächen gibt es nicht (DXF/SVG einfügen und Bilder als Vorlage siehe Skizzen 9).
- Text: Solange der Text nicht aufgelöst ist, sind die Innenflächen der Buchstaben keine eigenen Profile, auch nicht in einer Platte um den Text. Umkehren waagerecht und senkrecht zugleich auf einem Pfad ergibt spiegelverkehrte Schrift. Hat das Textfeld die Tastatur, nimmt das erste Strg+Z das Getippte zurück, nicht den ganzen Abschnitt.
- DXF, SVG und Leinwand: kein DWG, kein Schreiben von SVG, kein Schreiben von DXF mit 3D-Inhalt, keine 3D-DXF (Netze, Körper), keine Bemaßungen und Schraffuren aus DXF, kein SVG-Text (erst in Pfade umwandeln), keine Pfeilspitzen aus SVG, keine Leinwand auf gekrümmten Flächen, kein „Renderfähig“, kein Nachzeichnen von Bildern, kein Bildtausch beim Bearbeiten einer Leinwand. Überlappen sich mehrere Leinwände, ist ihre Reihenfolge nicht festgelegt. Verkleinerte große Bilder können flimmern.
- 3D-Skizze: Sweep, Rohr und Loft entlang von 3D-Kurven gibt es noch nicht, ebenso keine Konstruktionsachsen als Achse für das Drehprofil. Kreis, Polygon und Rechteck haben in 3D dieselben Felder am Zeiger wie in 2D (in der Ebene der Triade, die Seitenzahl per Tab); die übrigen ebenen Formen (Kreis „2 Tangenten“, Bogen, Langloch) haben dort keine. Ein getippter Winkel wird in 3D nur dann zum Maß, wenn die Achse der Ebene eine Achse der Skizze ist. Konstruktionspunkte und Konstruktionsachsen lassen sich dagegen einbeziehen (siehe „Konstruktionsgeometrie in 3D-Skizzen“); Ursprung, Grundebenen und Achsen lassen sich zum Einbeziehen nur in der Ansicht wählen, nicht im Baum.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitte „Nach Teilprojekt 4 (Skizzen)“, „Teilprojekt Skizzen 2“, „Teilprojekt Skizzen 3“, „Teilprojekt Skizzen 4“, „Teilprojekt Skizzen 5“, „Teilprojekt Skizzen 8“, „Teilprojekt Skizzen 9“ und „Teilprojekt Skizzen 10 (3D-Skizze)“ (dort steht auch, wo es von Fusion abweicht).

## Freiformflächen

Ellipsen und Splines aus Skizzen werden jetzt zu Körpern. Für ihre Wände baut das Programm Freiformflächen (in der Fachsprache NURBS): Flächen, die der gezeichneten Kurve genau folgen, statt sie aus Ebenen und Zylindern zusammenzusetzen.

**Was geht**
- Extrudieren: eine Ellipse, ein geschlossener Spline oder eine geschlossene Kette aus Linien, Bögen und Splines. Eine Ellipse in einem Rechteck wird zum Loch in der Platte.
- Drehen: auch Profile mit Splines, auch geschlossene Freiform-Schleifen. Löcher, Teilwinkel und Profile ohne Linie auf der Achse gehen wie bei allen Profilen (siehe „Drehen“).
- Vereinigen, Abziehen und Schneiden funktionieren auch mit solchen Körpern und auch zwischen zwei Freiformkörpern (zum Beispiel zwei sich kreuzende Walzen verschiedener Dicke). Durch Tests geprüft ist das vor allem zusammen mit Quadern und Zylindern; mit Kugeln und Kegeln ist bisher nur das Berechnen der Schnittlinien geprüft.
- Änderst du ein Maß der Ellipse oder einen Punkt des Splines, rechnen sich Extrusion, Drehung und alle Booleschen Operationen danach neu.
- Speichern und Öffnen wie bisher. Das Dateiformat hat sich nicht geändert.
- Im Eigenschaftenfenster heißt eine solche Fläche „Freiformfläche“ und eine solche Kante „Freiformkurve“.

**Grenzen**
- Manche Lagen kann das Programm mit Freiformflächen nicht sicher berechnen. Dann steht am Schritt im Feature-Baum eine Meldung, die den Hinweis „Bei Körpern mit Freiformflächen:“ enthält; die Körper davor bleiben, wie sie waren, und Schritte, die darauf aufbauen, werden übersprungen. Oft hilft es, einen Körper ein wenig zu verschieben oder ein Maß leicht zu ändern. Typische Fälle:
  - Flächen, die sich nur berühren oder sehr flach schneiden (Meldung „nahezu tangential“ oder „berühren sich“),
  - zwei gleich dicke Walzen aus Freiformflächen, die sich kreuzen (an der Stelle, wo sich beide Schnittlinien treffen, kann das Programm nicht rechnen),
  - sehr dünne Stellen im Ergebnis, dünner als etwa 0,0001 mm (ein zehntausendstel Millimeter),
  - Freiformkörper, die winzig klein sind (unter etwa 0,00002 mm),
  - zwei Freiformflächen, die nur teilweise genau aufeinanderliegen.
- Selten fehlt beim Verschneiden ein ganz kurzes Stück einer Schnittlinie, ohne dass eine Meldung kommt. Meist merkt die Prüfung des fertigen Körpers das und meldet einen Fehler, aber nicht immer: In seltenen Fällen kann das Ergebnis einer Booleschen Operation mit Freiformflächen falsch sein.
- Schnittlinien mit Freiformflächen sind Näherungen. Sie weichen höchstens 0,00001 mm (ein hunderttausendstel Millimeter) von den Flächen ab; das ist für die Darstellung und für Maße ohne Bedeutung.
- Boolesche Operationen mit Freiformflächen dauern länger als mit einfachen Flächen: im Release-Build meist eine halbe bis eine Sekunde. Körper aus Splines mit vielen Punkten (etwa ein gedrehter Spline mit 39 Punkten, mit einem Zylinder verschnitten) brauchen oft mehrere Sekunden, in Tests bis etwa 16 Sekunden. Damit das nicht beliebig lange dauert, hat jede solche Operation eine feste Arbeitsgrenze; wird sie erreicht, kommt die Meldung „Die Berechnung ist zu aufwendig“, und das Dokument bleibt, wie es war. Das kann auch Lagen treffen, die eigentlich lösbar wären. Während der Rechnung reagiert das Fenster nicht, auch beim Öffnen eines Dokuments mit solchen Schritten.
- Das Bildschirmnetz kann bei seltenen Ergebnissen winzige Lücken haben, vor allem an sehr schmalen Streifen bei grober Netzgenauigkeit. Zwei Ursachen sind behoben (Quader auf der Stirnfläche eines Zylinders; doppelt belegte Stücke an Freiformflächen). In den Testreihen mit gedrehten Quadern gegen einen Freiformzylinder (über 6000 Ergebnisse) gab es danach keine Lücken mehr. Ohne Freiformflächen bleiben seltene Fälle bei grober Netzgenauigkeit: In einer Stichprobe von 200 Ergebnissen ließen sich zwei bei 0,05 gar nicht vernetzen (mit Meldung), eines hatte bei 0,1 bis 0,01 eine kleine Lücke. Ältere Prüfungen hatten 0,5 bis 2 von 100 Ergebnissen gemeldet; deren Testreihen lagen nicht mehr vor. Der Körper selbst ist davon nicht betroffen. Erkennt das Programm, dass das Netz eines Körpers an einzelnen Stellen ungenau ist, zeigt die Statuszeile einen Hinweis (wenn dort keine andere Meldung steht).
- **Alte Dokumente:** Ellipsen und Splines bekommen jetzt eine Profilnummer, vorher wurden sie übergangen. Eine Extrusion oder Drehung merkt sich ihr Profil nur als Nummer. Deshalb kann ein altes Dokument mit Ellipsen oder Splines in der Skizze beim Öffnen ein anderes Profil verwenden als früher, eine Platte kann ein Loch bekommen, oder es erscheint ein Fehler „Profil 0 gibt es nicht“.
- Kontrollpunkte von Freiformflächen lassen sich nicht direkt bearbeiten; Loft und Sweep gibt es noch nicht.

**Handprüfung:** Am 12.10.2026 von Hand im echten Fenster geprüft (Release-Build): Ellipse auf der XY-Ebene skizzieren und extrudieren (Profilfläche 633,30 mm², Volumen etwa 6327 mm³, die Fläche heißt im Eigenschaftenfenster „Freiformfläche“), Zylinder anlegen und über „Position“ verschieben, Abziehen (Zylinder minus Ellipsenkörper: 7 Flächen, 15 Kanten, 16 110 mm³), Mittelpunkt der Ellipse in der Skizze ziehen (der Körper rechnet sich neu: 16 341,67 mm³), in ein Projekt speichern, Programm hart beenden, neu starten, die zurückgebliebene Sperre mit „Sperre übernehmen“ übernehmen und das Dokument öffnen (gleiche Form, gleiches Volumen, gleiche 7 Flächen). Ein Spline in einer Skizze auf der XZ-Ebene, mit einer Linie geschlossen, die den Spline kreuzt: Die Oberfläche meldet richtig „Nicht verwendbar: Das Profil schneidet oder berührt sich selbst oder ein anderes Profil“. Nicht von Hand geprüft (nur durch automatische Tests ohne Fenster): Extrusion oder Drehung eines gültigen Splines im Fenster, Skizze auf einer Körperfläche, Ändern der Halbachsen-Maße, Arbeitsgrenze und Einfrieren des Fensters, der Netz-Hinweis in der Statuszeile. Dabei aufgefallen: Für eine Ellipse gibt es in der Skizzen-Oberfläche noch keine Maß-Eingabe (Radius, Durchmesser und Abstand sind ausgegraut).

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 7 – NURBS (Freiformkurven)“.

## Bohrung

Mit „Bohrung“ setzt du Löcher in vorhandene Körper: einfach, mit Senkung, als Durchgangsloch für eine Schraube oder mit Gewinde. Du startest den Befehl mit H, über „Erzeugen → Bohrung …“, im Markierungsmenü oder über die Befehlsbox (S). Vorher gewählte Skizzenpunkte übernimmt das Fenster, ebenso eine ebene Fläche: Hast du sie angeklickt, sitzt das Loch an dieser Stelle; hast du sie anders gewählt (etwa mit dem Auswahlfenster), klickst du den Punkt danach an. Alle Löcher aus einem Fenster sind ein Schritt in der Zeitleiste.

- **Platzierung:** „An Punkt (einzelne Bohrung)“ setzt ein Loch auf eine Fläche oder Ebene. Der Klick rastet auf Ecken, Mitten gerader Kanten und Mittelpunkten runder Kanten ein; wandert die Kante, wandert das Loch mit. Sonst gilt die Stelle, die du angeklickt hast. „Aus Skizze (mehrere Bohrungen)“ bohrt an jedem gewählten Skizzenpunkt. Die Punkte dürfen aus mehreren Skizzen kommen, wenn diese parallel liegen. Ein Punkt neben dem Körper stört nicht, solange ein anderer trifft. Das Fenster stellt selbst um: Klickst du zuerst einen Skizzenpunkt an, gilt „Aus Skizze“. Klickst du bei „Aus Skizze“ zuerst eine Körperfläche an, gilt „An Punkt“. War beim Start schon eine Fläche gewählt, sitzt das Loch sofort dort, wo du sie angeklickt hast; sonst beginnt das Fenster leer mit „Aus Skizze“. Neben der Zahl der Skizzenpunkte leert ein Kreuz die Auswahl, ein zweiter Klick auf einen Punkt nimmt ihn wieder heraus. Löschst du einen Skizzenpunkt später, bleibt seine Bohrung stehen und der Schritt zeigt eine Warnung.
- **Bezugskanten:** „An Punkt“ nimmt bis zu zwei gerade Kanten mit Abstand. Das Loch hält diesen Abstand, auch wenn der Körper größer oder kleiner wird. Klickst du danach auf eine andere Stelle, misst das Programm die Abstände neu. Es rundet sie auf mindestens 0,001 mm genau und rechnet mit dem Wert, den du siehst. In der Ansicht zeigt je eine Maßlinie den Abstand zur Kante.
- **Grenzen:** „Abstand“ bohrt auf die eingetragene Tiefe. „Bis“ geht bis zu einer ebenen, zylindrischen, konischen oder kugeligen Fläche, einer Ebene, einer Ecke oder einem Konstruktionspunkt. Liegt das Ziel schräg zum Loch oder ist es rund, endet das Loch genau an dieser Fläche und hat keine Spitze; die Senkung bleibt immer ganz. Das ganze Loch muss dabei über der Zielfläche liegen. Ebene Ziele gelten als unbegrenzt, runde Flächen nur so weit, wie es sie am Körper gibt. „Alle“ geht ganz durch. „Richtung umkehren“ bohrt bei „Abstand“ und „Alle“ zur anderen Seite; bei „Bis“ fehlt das Feld, dort bestimmt das Ziel die Richtung. Die Tiefe zählt ab der Fläche oder Ebene bis zum Ende der Wand; die Spitze kommt dazu.
- **Bohrungstyp:** „Einfach“, „Zylindrische Senkung“ (Durchmesser und Tiefe) oder „Konische Senkung“ (Durchmesser und Winkel). Die Senkung beginnt mit dem 1,1-fachen Durchmesser des Lochs, zylindrisch 1 mm tief, konisch mit 90°. Ihr Durchmesser folgt dem Loch, bis du ihn selbst änderst.
- **Bohrungspunkt:** „Winkel“ gibt eine Spitze, ab Werk mit 118°, „Flach“ einen ebenen Boden. Bei „Alle“ geht das Loch ganz durch, dort fehlen diese Felder.
- **Gewindetyp „Einfach“:** Du trägst den Durchmesser selbst ein.
- **Gewindetyp „Durchgang“:** Du wählst Norm, Schraube, Größe und Passung (Fein, Mittel oder Grob). Es beginnt mit der kleinsten Größe. Durchmesser und Senkung kommen aus der Norm und sind deshalb grau. Kennt das Programm für eine Schraube keine Senkmaße, trägst du sie selbst ein. Die Schraube passt zur Senkung: zur konischen gehört die Senkschraube, zur zylindrischen jede andere.
- **Gewindetyp „Gewinde“:** metrisches ISO-Gewinde M1 bis M64, Zollgewinde UNC, UNF und UNEF oder Rohrgewinde G, rechts oder links. Der Durchmesser des Lochs kommt aus dem Gewinde. Wechselst du von „Einfach“ hierher, schlägt das Programm die Größe vor, deren Kernloch am besten zu deinem Durchmesser passt (aus 10 mm wird M12). Zurück auf „Einfach“ bleibt das Kernloch als Durchmesser. Das Gewinde gilt ab Werk für die volle Länge; du kannst auch eine eigene Länge mit Versatz angeben.
- **Gewindetyp „Gewinde mit Verjüngung“:** kegelige Rohrgewinde NPT und Rc. Sie gehen nur bei einfacher Bohrung und konischer Senkung.
- **Gewinde gezeichnet oder modelliert:** Ab Werk liegt nur eine dünne Schraubenlinie auf der Wand, der Körper selbst bleibt dort glatt, auch in STEP- und STL-Dateien. Mit dem Haken „Modelliert“ schneidet das Programm echte Gänge in den Körper, etwa für den 3D-Druck; mehr dazu im Abschnitt „Modellierte Gewinde“. Den Haken gibt es nur beim Gewindetyp „Gewinde“, und die nächste Bohrung beginnt wieder mit ihm. Unter „Objektsichtbarkeit“ blendest du die gezeichneten Gewinde aus und ein. Bei sehr vielen oder sehr langen Gewinden wird die Linie gröber gezeichnet; die Maße ändern sich dadurch nicht.
- **Körper:** Ausgeschnitten wird aus den sichtbaren Körpern, die das Loch trifft. In der Liste nimmst du einzelne heraus.
- **Vorschau und Griffe:** Solange das Fenster offen ist, zeigt die Ansicht das Ergebnis samt Gewindelinien. An Pfeilen ziehst du die Tiefe (bei „Abstand“) und den Durchmesser (bei „Einfach“). In die Felder kannst du auch Formeln mit Parametern schreiben.
- **Startwerte:** Beim ersten Mal richten sich Tiefe und Durchmesser nach dem Ausschnitt, den du siehst. Danach beginnt das Fenster mit den Werten der letzten angelegten Bohrung, in allen Tabs und bis du das Programm beendest. „Abbrechen“ merkt sich nichts.
- **Bearbeiten:** Ein Doppelklick in der Zeitleiste oder im Baum öffnet dasselbe Fenster. Fehlt später ein Skizzenpunkt oder lässt sich ein Loch nicht schneiden, bleiben die anderen Löcher stehen, und der Schritt zeigt eine Warnung. Bleibt kein Loch übrig, ist es ein Fehler.
- **Mit den Körperbefehlen:** Verschiebst, kopierst, ausrichtest oder skalierst du einen gebohrten Körper, geht die Bohrung mit, und auch die Gewindelinie folgt ihm. Streckst du ihn ungleich, wird sie mitgestreckt; die Bezeichnung des Gewindes im Schritt „Bohrung“ bleibt. Bohren geht auch in einen ovalen Körper hinein und bis zu einer ovalen Fläche („Bis“).
- **Datei:** Ein Dokument mit einer Bohrung hat das Dateiformat 46; ältere Programmversionen können es nicht öffnen. Enthält es auch einen Schritt zum Verschieben/Kopieren, Ausrichten, Skalieren oder Entfernen von Körpern, gilt das Dateiformat 47, mit und ohne Bohrung; mit einem Schritt zum Teilen oder dem neuen „Kombinieren“ das Dateiformat 48. Mit einem Schritt „Gewinde“ oder einem eigenen Gewinde gilt das Dateiformat 49, mit verschobenen Flächen das Dateiformat 50, mit einem modellierten Gewinde das Dateiformat 53. Hängt eine Bohrung an einem gelöschten Skizzenpunkt, gilt das Dateiformat 54. Dokumente ohne diese Schritte bleiben im alten Format. Das gilt für Windows und Ubuntu gleich.

**Grenzen**
- Für Bolzen und schon vorhandene Löcher gibt es den Befehl „Gewinde“ (nächster Abschnitt). Kegelige Gewinde werden nur gezeichnet.
- „Bis“ geht zu allen Flächen, auch zu Ringflächen (Torus), ovalen und freien Flächen. Die Zielfläche muss den ganzen Querschnitt des Lochs abdecken. Es geht nicht zu Ebenen, die fast in Richtung des Lochs liegen (unter 1°).
- Endet eine Senkung fast genau dort, wo das schräge oder runde Ziel von „Bis“ beginnt, kann die Bohrung mit einer Meldung scheitern. Dann hilft eine etwas flachere Senkung: meist genügen 0,001 mm, bei einer konischen Senkung können es einige Hundertstel sein.
- Die Wand eines Lochs darf eine vorhandene Fläche genau berühren. Bliebe dabei nur ein hauchdünner Rest stehen, fehlt dieses Loch, und der Schritt zeigt eine Warnung.
- Nicht jede Schraube hat Senkmaße: Was sich nicht belegen ließ, fehlt, zum Beispiel die konische Senkung für metrische Größen über M10.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „TP 11 Bohrung“.

## Gewinde

Mit „Gewinde“ versiehst du Bolzen und schon vorhandene Löcher mit einem Gewinde. Du startest den Befehl über „Erzeugen → Gewinde …“, in der Werkzeugleiste neben „Bohrung“ oder über die Befehlsbox (S). Eine Taste hat er ab Werk nicht, in den Einstellungen kannst du eine vergeben. Ein Gewinde ist ein Schritt in der Zeitleiste.

- **Flächen:** Du klickst eine oder mehrere zylindrische Flächen an, entweder lauter Außenflächen oder lauter Lochwände. Alle bekommen dasselbe Gewinde.
- **Der Durchmesser passt sich an:** Der Zylinder bekommt das mittlere Maß des Gewindes, ein Bolzen Ø 10 mit M10x1.5 in Klasse 6g also 9,85 mm. Das gilt immer für die ganze Fläche, auch wenn das Gewinde nur einen Teil bedeckt. Fasen und Rundungen am Rand und glatt anschließende Flächen wandern mit.
- **Vorschlag und Warnung:** Das Fenster beginnt mit der Größe, deren Nennmaß am besten zur Fläche passt. Weicht der Durchmesser um mehr als eine Steigung vom Gewinde ab, steht eine Warnung im Fenster; anlegen kannst du es trotzdem.
- **Länge:** Ab Werk gilt „Volle Länge“. Ohne den Haken gibst du Länge und Versatz ab einem Ende an. Es gilt das Ende, das deinem Klick näher liegt; „Ende umkehren“ nimmt das andere. Länge und Versatz dürfen zusammen nicht länger sein als die Fläche. Formeln mit Parametern gehen auch hier.
- **Gewindetyp:** metrisch ISO, UNC, UNF und UNEF oder Rohrgewinde G, dazu Größe, Bezeichnung, Klasse und Richtung (rechts oder links). Außen und innen gibt es jeweils die passenden Klassen.
- **Größe speichern:** Mit diesem Haken beginnt das nächste Gewinde mit derselben Größe, in allen Tabs und bis du das Programm beendest.
- **Gezeichnet oder modelliert:** Wie bei der Bohrung liegt ab Werk eine dünne Schraubenlinie auf der Fläche, und der Körper bleibt glatt, auch in STEP und STL. „Objektsichtbarkeit“ blendet die Linien aus und ein. Mit „Modelliert“ bekommt der Körper echte Gänge. Das Fenster merkt sich den Haken bis zum Beenden des Programms.
- **Bearbeiten:** Ein Doppelklick in der Zeitleiste oder im Baum öffnet dasselbe Fenster. Wird der Bolzen später zu kurz für Länge und Versatz, zeigt der Schritt einen Fehler. Wird er wieder länger, ist alles in Ordnung.
- **Zwei Gewinde auf einer Fläche:** Wo sie sich überdecken, siehst du nur das spätere in der Zeitleiste.
- **Mit den Körperbefehlen:** Verschiebst, kopierst, ausrichtest oder skalierst du einen Körper mit Gewinde, geht die Linie mit. Streckst du ihn ungleich, wird sie mitgestreckt; die Bezeichnung im Schritt „Gewinde“ bleibt. An einer ovalen Fläche lässt sich kein Gewinde anlegen.
- **Datei:** Ein Dokument mit einem Schritt „Gewinde“ oder mit einem eigenen Gewinde hat das Dateiformat 49 (mit verschobenen Flächen 50, mit einem modellierten Gewinde 53); ältere Programmversionen können es nicht öffnen. Alle anderen Dokumente bleiben im alten Format.

### Modellierte Gewinde

Mit dem Haken „Modelliert“ in „Gewinde“ oder „Bohrung“ entstehen echte Gänge im Körper statt einer gezeichneten Linie, außen und innen, rechts und links.

- **Wofür:** Die Gänge gehören zum Körper. Sie stehen in STEP, STL und 3MF und in den Ansichten und Schnitten der Zeichnung. Zum Konstruieren und für Zeichnungen genügt meist das gezeichnete Gewinde, es rechnet viel schneller.
- **Maße:** Zuerst kommt die Wand auf das Maß des Gewindes, dann entstehen die Gänge. Die Flanken haben 60°, beim Rohrgewinde G 55°. In eine Fase, einen Kopf oder den Bohrgrund läuft das Gewinde nicht hinein.
- **Danach weiterarbeiten:** Bohren, Schneiden, Kopieren, Anordnen und Spiegeln gehen auch mit Gängen.
- **Erst das Gewinde, dann die Nut:** Querloch oder Nut dürfen schon da sein. Meldet das Programm dort einen Fehler, lege zuerst das Gewinde an und schneide Nut oder Loch danach.
- **Quer in eine Bohrung (Madenschraube im Stellring):** Beide Reihenfolgen gehen. Kommt das Gewinde nach der Querbohrung, endet der Gang wie in Fusion genau dort, wo die Lochwand endet; kommt die Querbohrung danach, läuft er ganz hinein.
- **Fase oder Rundung am Gewindeende:** Beide Reihenfolgen gehen. Kommt „Fase“ oder „Abrunden“ nach dem Gewinde, wähle alle vier Kanten der Stirnfläche. Das Maß muss kleiner als die Gangtiefe sein (M10x1,5: bis 0,85 mm), sonst nennt das Programm die Grenze. Für eine größere Fase lege sie vor dem Gewinde an. Danach gehen nur Fasen mit Abständen und Rundungen mit festem Radius. Kegelige Gewinde (NPT, Rc) sind im Körper glatte Löcher, an ihrer Mündung gehen Fase und Rundung wie an jedem anderen Loch.
- **Ein- und ausschalten:** Der Haken lässt sich beim Bearbeiten jederzeit ändern.

Grenzen:
- Höchstens 200 Gänge je Fläche, Steigung ab 0,05 mm, Radius bis 400 mm. Darüber oder darunter nennt das Programm den Grund.
- Auch an Langlöchern, Langbolzen, gerundeten Quaderkanten und an ovalen Zapfen und Löchern geht es, wenn das Oval aus glatt verbundenen Bögen besteht. An einer echten Ellipse geht es nicht. Die glatt anschließenden Flächen rücken dabei mit auf das Maß des Gewindes.
- Steht im Bereich des Gewindes Material vor der Wand (Feder, Nase, D-Loch, schmaler Kopf), laufen die Gänge wie in Fusion unsichtbar darunter durch. Hat dieselbe Wand auch eine Nut oder ein Querloch, meldet das Programm einen Fehler.
- „Fläche versetzen“, „Fläche ersetzen“, „Flächen verschieben“ und „Schale“ gehen an einem Körper mit Gängen nicht. Ändere die Fläche oder höhle den Körper vor dem Gewinde aus.
- Die Vorschau rechnet im Hintergrund. Auch nach dem Bestätigen rechnet sie im Hintergrund weiter; unten steht „Wird berechnet …“ mit „Abbrechen“. Zeichnungsansichten mit modellierten Gängen brauchen einen Moment: bei vier Gängen etwa eine Sekunde (mit Querloch bis drei), bei zwanzig etwa 2 bis 6 Sekunden, bei 200 Gängen von oben rund eine Minute.
- Liegt die Gewindeachse schräg zum Blatt, dauert die Ansicht länger, bei vier Gängen meist 1 bis 7 Sekunden, bei zwanzig bis etwa eine halbe Minute. Am längsten rechnet der Blick genau längs der Gewindeflanke (M-Gewinde um 30° gekippt, Rohrgewinde G um 27,5°): bei vier Gängen etwa 15 Sekunden. Solange die Ansicht rechnet, steht mitten in ihr auf dem Blatt „Abbrechen“, danach dort „Neu berechnen“. Ist der Körper mit dem Gewinde quer zur Achse ungleich skaliert, kann so eine Ansicht nach etwa einer Minute mit einer Meldung enden.
- Viele feine Gänge laufen auf dem Blatt schnell zu einer dunklen Fläche zusammen: Bei M10x1,5 im Maßstab 1:1 liegen je 1,5 mm Steigung mehrere Linien von 0,5 mm Breite nebeneinander. Besser lesbar wird es mit einem größeren Maßstab (etwa 2:1) und ausgeschalteten verdeckten Kanten.

### Eigene Gewinde

Fehlt dir ein Gewinde, trägst du es selbst in die Datei `threads.json` ein. Die Einträge erscheinen unter „Eigene Gewinde“, im Fenster „Gewinde“ und bei der Bohrung.

1. Klicke im Fenster „Gewinde“ auf „Eigene Gewinde …“. Das Programm öffnet den Ordner und legt die Datei mit einem Beispiel an, falls sie fehlt.
2. Ändere die Datei in einem Texteditor und speichere sie als UTF-8.
3. Öffne das Fenster neu. Fehler in der Datei stehen dort mit dem betroffenen Eintrag; die anderen Einträge gelten trotzdem.

Die Datei liegt unter Windows in `%APPDATA%\PlanoraCAD\threads.json`, unter Ubuntu in `~/.config/planora-cad/threads.json`. Ist unter Ubuntu `XDG_CONFIG_HOME` gesetzt, gilt statt `~/.config` dieser Ordner, die Datei liegt dann in `$XDG_CONFIG_HOME/planora-cad/threads.json`.

```json
{
  "version": 1,
  "threads": [
    { "size": "20", "designation": "Beispiel 20x2", "nominal": 20.0, "pitch": 2.0,
      "external": [{ "class": "a", "major": 19.9, "pitch_diameter": 18.6, "minor": 17.4 }],
      "internal": [{ "class": "A", "major": 20.1, "pitch_diameter": 18.8, "minor": 17.8 }] }
  ]
}
```

- Alle Maße sind Millimeter mit Dezimalpunkt. `size` ist die Größe in der Liste, `designation` die Bezeichnung, `nominal` das Nennmaß und `pitch` die Steigung.
- `external` sind die Klassen für Bolzen, `internal` die für Löcher; mindestens eine Klasse muss es geben. `major` ist der Außen-, `pitch_diameter` der Flanken- und `minor` der Kerndurchmesser. Es gilt `minor` < `pitch_diameter` < `major`, und `pitch` muss kleiner sein als `nominal`.
- Eine Bezeichnung darf nur einmal vorkommen. Haben zwei Einträge dieselbe Größe, aber verschiedene Nennmaße, gilt für die Größe das erste.
- Höchstens 2000 Einträge und 1 MiB.
- Das Dokument speichert die Maße mit. Es sieht also auch auf einem Rechner ohne deine `threads.json` gleich aus und lässt sich dort bearbeiten.
- Änderst du Maße in `threads.json`, wirken sie nur auf neue Schritte. Schon angelegte Schritte „Gewinde“ und Bohrungen behalten die gespeicherten Maße, solange du im Fenster dieselbe Bezeichnung und Klasse gewählt lässt. Willst du einen Schritt auf die neuen Maße bringen, öffne ihn mit einem Doppelklick, wähle eine andere Größe oder Klasse und bestätige. Öffne ihn dann noch einmal, wähle wieder die ursprüngliche Größe und Klasse und bestätige: Jetzt gelten die neuen Maße. Oder lege den Schritt neu an.

**Grenzen**
- Kegelige Gewinde gehen nur mit „Bohrung“.
- Bekommen zwei Stufen eines Bolzens nacheinander in zwei Schritten dasselbe Gewinde, fehlt an der ersten die Linie. Wähle beide Stufen in einem Schritt.

## Rundungen und Fasen

Kanten eines Körpers lassen sich runden oder abschrägen (Menü „Bearbeiten“ → „Verrunden …“ bzw. „Fase …“). Bei offenem Fenster klickst du die Kanten in der Ansicht an: Jeder Klick nimmt eine Kante dazu, ein zweiter Klick nimmt sie wieder heraus, ein Klick ins Leere ändert nichts. Hast du vorher schon Kanten oder Flächen gewählt, übernimmt das Fenster sie; bei einer Fläche zählen alle ihre Kanten. Ist „Tangentenkette“ eingeschaltet, werden Kanten, die glatt anschließen (etwa rund um ein Langloch), automatisch mitgenommen.

- **Rundung:** fester Radius oder variabler Radius über Punkte entlang der Kante (Position in Prozent, Radius); dazwischen ändert sich der Radius glatt und ohne Überschwingen.
- **Fase:** gleicher Abstand auf beiden Flächen, zwei Abstände (Fläche 1 und Fläche 2) oder Abstand und Winkel.
- Treffen zwei gerundete Kanten an einer Ecke zusammen, laufen die Rundungen schräg ineinander; drei gerundete Kanten mit gleichem Radius an einer Ecke aus drei ebenen Flächen bekommen ein Kugelstück.
- Fälle, die das Programm nicht sicher rechnen kann, werden mit einer Meldung abgelehnt, zum Beispiel ein Radius, der größer ist als die Fläche daneben, oder Flächen, die fast glatt ineinander übergehen. Im Zweifel lehnt das Programm lieber ab, als einen falschen Körper zu liefern.
- Vor der Ausgabe wird das Ergebnis geprüft: Der Körper muss geschlossen und gültig sein, keine Kante einer anderen Fläche darf durch die neue Fläche laufen, Löcher in den Nachbarflächen werden berücksichtigt, und jede Fläche, die der neuen Fläche nahekommt, wird mit ihr geschnitten. Lässt sich dieser Schnitt nicht genau rechnen (etwa bei einer Kugel und einem Zylinder mit verschiedenen Achsen), kommt eine Meldung. Ganz ausgeschlossen ist ein falscher Körper damit nicht; die bekannten Lücken stehen unten unter „Grenzen“.

Rundungen stehen wie alle Schritte in der Zeitleiste, lassen sich nachträglich ändern, unterdrücken und löschen. Dokumente mit Rundungen oder Fasen speichert das Programm im Dateiformat 2; ältere Programmversionen melden dann „zu neu“. Dokumente ohne Rundung bleiben im Format 1.

**Grenzen**
- Körper mit Hohlräumen oder mehreren getrennten Teilen lassen sich noch nicht runden oder fasen.
- An Ecken geht noch nicht alles. Zwei gerundete Kanten laufen jetzt auch an schrägen und an nach innen springenden Ecken ineinander. Drei Rundungen mit gleichem Radius bekommen ein Kugelstück. Nicht möglich sind Ecken mit variablem Radius oder an Freiformflächen, drei Rundungen mit verschiedenen Radien, drei Fasen an einer Ecke und Ecken, an denen eine Außenkante auf eine Innenkante trifft. Die Ecken-Stile „Setback“ und „glatte Ecke“ gibt es noch nicht.
- Sehr kleine Maße lehnt das Programm ab: unter 0,0001 mm, bei Freiformflächen oder variablem Radius unter 0,002 mm. Fasenwinkel gehen von 1° bis 179°.
- Ein Teil der Anfragen wird abgelehnt, auch wenn er sich theoretisch rechnen ließe. Es steht immer eine Meldung dabei. An ovalen Flächen darf der Radius nicht größer sein als die engste Krümmung des Ovals; die Meldung nennt den größten möglichen Radius.
- Boolesche Operationen (Vereinigen, Abziehen, Schneiden) mit einem gerundeten Körper werden oft abgelehnt, vor allem, wenn dabei Kegel- oder Ringflächen aus einer Rundung getroffen werden.
- Bei steil verlaufenden variablen Radien kann das Bildschirmnetz sehr kleine Lücken haben (in etwa 1 von 100 Fällen); der Körper selbst ist in Ordnung, die Statuszeile zeigt dann „Netz ungenau“. Bei Rundungen an Freiformflächen ist das Netz bei grober Einstellung bis zu einigen Prozent im Volumen ungenau.
- Eine kleine Rundung, die ein Teil des Körpers wegnimmt oder hinzufügt, prüft das Programm auf Plausibilität. Fehlt dabei nur die kleinere Art (bis etwa ein Fünftel), fällt das nicht auf; das Ergebnis ist dann geometrisch geprüft, aber nicht zusätzlich über das Volumen.
- Was die Prüfung nicht abdeckt: Bei zwei Flächen, die schon eine Ecke oder Kante gemeinsam haben, sucht das Programm keinen weiteren Schnitt, wenn es ihn nicht genau rechnen kann. Bei den beiden Flächen direkt an der gerundeten Kante verlässt es sich auf die Bauweise und die Krümmungsprüfung. Eine solche Lücke ist in den Tests bisher nicht aufgefallen, aber auch nicht ausgeschlossen. Bis Oktober 2026 gab es eine weitere: Eine Kugeltasche, die sich von innen bis in die Rundung wölbte, ohne dass ihre Kanten die Rundung trafen, wurde übersehen und ergab einen falschen Körper. Das ist behoben; solche Fälle werden jetzt abgelehnt.
- Die Kantenverweise im Schritt werden nach einer Neuberechnung nicht aktualisiert; „Fläche 1“ wird über den Flächennamen gewählt und wirkt bei zwei gleich benannten Flächen nicht. Der Hinweis zum Mindestmaß erscheint erst, nachdem eine Kante gewählt ist.

Einzelheiten und Messwerte: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 8 – Rundungen und Fasen“.

## Schale (Wandstärke)

Eine Schale macht aus einem vollen Körper ein Gehäuse mit gleichmäßiger Wand, zum Beispiel für den 3D-Druck (Menü „Bearbeiten“ → „Schale …“, Werkzeugleiste oder Rechtsklick auf eine Fläche; in der Befehlsbox auch unter „Wandstärke“ und „Aushöhlen“). Im Fenster:

- **Flächen/Körper:** Angeklickte Flächen werden geöffnet. Ein ganzer Körper wird hohl, ohne Öffnung. Mehrere Körper gehen in einem Schritt. Ein zweiter Klick nimmt die Auswahl zurück.
- **Tangentenkette:** nimmt alle Flächen mit, die glatt an die gewählte anschließen.
- **Wandungstyp:** „Scharfkantig“ verlängert die Wände bis zur Ecke. „Abgerundet“ rundet die Ecken, die sich beim Versetzen öffnen: außen an Außenkanten, innen an einspringenden Kanten.
- **Richtung und Dicke:** „Innen“, „Außen“ oder „Beide“ mit eigener Dicke je Seite. Die Dicke lässt sich eintippen (auch als Formel) oder am Pfeil in der Ansicht ziehen. Die Vorschau zeigt das Ergebnis.

Die Schale steht in der Zeitleiste und lässt sich dort bearbeiten, unterdrücken und löschen. Beim Bearbeiten zeigt die Ansicht den Körper vor der Schale, damit die geöffneten Flächen wieder wählbar sind. Eine Schale kann einen Körper in mehrere Stücke trennen; dann werden es mehrere Körper. STL-, 3MF- und STEP-Ausgabe, Schnittansicht, Masse und Zeichnung berücksichtigen den Hohlraum. Dokumente mit einer Schale speichert das Programm im Dateiformat 44, mit einer Bohrung dazu im Format 46. Dokumente ohne beides bleiben im bisherigen Format.

**Grenzen**

- Ist die Wand so dick, dass kein Hohlraum bleibt, meldet das Programm das und ändert keinen Körper.
- Auch ovale und freie Flächen lassen sich aushöhlen. Die Wand muss dann so dünn sein, dass innen keine Fläche und keine Kante verschwindet; sonst kommt eine Meldung. Die Spitze eines ovalen Kegels geht nicht.
- „Abgerundet“ geht auch an Ellipsen und freien Kurven. Nur an manchen verwinkelten Körpern mit freien Kanten kommt eine Meldung; dann „Scharfkantig“ wählen.
- Ein Körper, der schon einen geschlossenen Hohlraum hat, wird abgelehnt. Ein offener lässt sich nochmals aushöhlen.

## Körper verschieben, skalieren, kopieren und entfernen

**Verschieben/Kopieren (Taste M).** Der Befehl steht auch im Menü „Bearbeiten“, im Markierungsmenü und im Browser per Rechtsklick auf den Körper. Wähle einen oder mehrere Körper; was schon gewählt ist, nimmt das Fenster gleich mit. Die Ansicht zeigt die neue Lage sofort, das Dokument ändert erst „OK“. Mit dem „Typ“ legst du fest, wie du bewegst:
- **Freie Verschiebung:** Pfeile, Ebenen und Drehringe an der Triade ziehen oder Abstände und Winkel in die Felder tippen. Der Drehpunkt sitzt zuerst am ersten Körper; du kannst ihn mit „Drehpunkt festlegen“ auf eine andere Stelle setzen.
- **Maßlich:** Abstände in X, Y und Z eintippen, oder mit „Richtung auswählen“ entlang einer Kante oder Achse verschieben.
- **Drehen:** eine Achse, eine gerade Kante oder eine runde Fläche (deren Achse zählt) wählen und den Winkel angeben.
- **Punkt zu Punkt:** Der Ursprungspunkt wandert genau auf den Zielpunkt.
- **Punkt zu Position:** Für einen gewählten Punkt gibst du die Koordinaten an, an denen er liegen soll.

In den Zahlenfeldern gehen auch Formeln und Parameter; nur die freie Verschiebung merkt sich das Ergebnis statt der Formel. Mit dem Haken „Kopie erstellen“ bleibt der alte Körper stehen, und eine Kopie wird bewegt. Bei der freien Verschiebung setzt du den Haken, bevor du etwas bewegst; danach ist er gesperrt.

Mit „Objekt verschieben“ wählst du, ob du ganze Körper oder einzelne Flächen bewegst. Was bei „Flächen“ anders ist, steht unter „Fläche versetzen“ im Absatz „Flächen verschieben“.

**Ausrichten.** Legt einen Körper mit einer Stelle genau an einen anderen. Der Befehl steht im Menü „Bearbeiten“, in der Befehlsbox und im Browser per Rechtsklick auf den Körper; er hat keine Taste, du kannst ihm aber in den Einstellungen eine geben. Er bewegt einen Körper auf einmal.
- **Von:** eine Stelle an dem Körper, der sich bewegen soll. Ist beim Start genau eine Fläche, Kante oder Ecke gewählt, steht sie schon im Feld.
- **Nach:** das Ziel. Es liegt an einem anderen Körper; möglich sind auch der Ursprung, Skizzenpunkte, Konstruktionspunkte und der Ursprung eines Benutzerkoordinatensystems.

Ein Klick nimmt eine Ecke, wenn eine höchstens 8 Bildpunkte entfernt ist, sonst eine Kante, sonst einen angezeigten Fangpunkt der Fläche, sonst die Fläche selbst. Was gerade leuchtet, nimmt der Klick. Eine runde Kante zählt als Kreis, eine Zylinder- oder Kegelfläche mit ihrer Achse. Der Körper wird so gedreht, dass beide Stellen in dieselbe Richtung zeigen, und dann auf kürzestem Weg angelegt. Zwei Flächen zeigen danach also in dieselbe Richtung, sie liegen nicht gegeneinander.

Sind beide Felder gefüllt, zeigt die Ansicht das Ergebnis sofort; das Dokument ändert erst „OK“. Klicks treffen den Körper weiter dort, wo er vorher war. Willst du eine Stelle ändern, klicke das Feld an und wähle neu. Wählst du für „Von“ den Körper, an dem „Nach“ liegt, wird „Nach“ geleert.
- **Umkehren** dreht den Körper um 180°. Das hilft, wenn er verkehrt herum ankommt, zum Beispiel wenn zwei Flächen aufeinanderliegen sollen. Auch wenn sich die Richtung einer Kante durch einen späteren Umbau umdreht und der Körper deshalb um 180° gedreht ankommt, stellst du ihn damit wieder richtig.
- **Winkel** dreht je Klick um 90° weiter. Den Knopf gibt es nur, wenn du eine Ecke oder einen Punkt auf eine Ecke oder einen Punkt legst oder einen Fangpunkt auf einen Fangpunkt.

Der Schritt merkt sich beide Stellen: Ändert sich das Ziel, wandert der Körper mit. Darum geht „OK“ auch, wenn der Körper schon richtig liegt. Ein Doppelklick auf den Schritt in der Zeitleiste öffnet das Fenster wieder mit deinen Werten.

Kugeln, Ringe und ovale Kanten nehmen ihren Mittelpunkt, ein ovaler Mantel die Mitte seiner Achse. Nicht möglich ist das Ausrichten an Freiformflächen und Freiformkanten: Sie leuchten zwar auf, haben aber keinen Fangpunkt, und das Fenster sagt es dir beim Klick. Ebenen, Achsen und Skizzenlinien lassen sich nicht als Ziel wählen; bei einer Skizzenlinie in der Ansicht passiert beim Klick nichts. Netz-Körper lassen sich weder bewegen noch als Ziel nehmen.

**Maßstab.** Macht Körper größer oder kleiner. Der Befehl steht im Menü „Bearbeiten“, in der Befehlsbox und im Browser per Rechtsklick auf den Körper; er hat keine Taste, du kannst ihm aber in den Einstellungen eine geben.
- **Objekte:** ein oder mehrere Körper. Was schon gewählt ist, nimmt das Fenster gleich mit; ein Klick auf einen gewählten Körper nimmt ihn wieder heraus.
- **Punkt:** die Stelle, die liegen bleibt. Das Fenster belegt sie mit der Ecke der angeklickten Fläche, die deinem Klick am nächsten liegt. Wählst du den Körper im Browser oder schon vor dem Befehl, ist es seine erste Ecke. Für einen anderen Punkt klicke das Feld an und dann eine Ecke, einen Skizzenpunkt, einen Konstruktionspunkt oder den Ursprung eines Benutzerkoordinatensystems. Eine Kugel hat keine Ecke; dort wählst du den Punkt selbst.
- **Skalierungstyp:** „Einheitlich“ streckt überall mit demselben „Skalierungsfaktor“. „Nicht einheitlich“ hat je einen Maßstab für X, Y und Z, immer entlang der Weltachsen. Wechselst du den Typ, stehen alle Faktoren wieder auf 1.

Ein Faktor muss größer als 0 sein; Formeln und Parameter gehen auch. Du kannst ihn auch in der Ansicht ziehen: bei „Einheitlich“ an einem Pfeil, sonst an drei Pfeilen entlang der Achsen. Das Ziehen rastet nicht ein und zeigt höchstens drei Nachkommastellen. Eine Formel im Feld ersetzt es durch die Zahl. Stehen alle Faktoren auf 1, ist „OK“ gesperrt.

Die Ansicht zeigt das Ergebnis sofort, das Dokument ändert erst „OK“. Lässt sich ein Körper nicht so strecken, bleibt das Fenster offen und nennt den Grund. Ein Doppelklick auf den Schritt in der Zeitleiste öffnet das Fenster wieder: Körper, Punkt, Typ und Faktoren sind änderbar, spätere Schritte bleiben an ihrem Körper.

Streckst du runde Körper je Achse verschieden, werden aus Zylindern und Kegeln ovale. Damit kannst du weiterarbeiten wie mit runden, zum Beispiel bohren, vereinigen, runden, fasen, messen, zeichnen und als STEP speichern. Ist der Radius größer als die engste Stelle des Ovals, nennt die Meldung den größten möglichen. Ovale Flächen lassen sich verschieben und durch Ebenen ersetzen, und ihre Nachbarn kannst du versetzen; sie bleiben dabei genau oval. Versetzt du eine ovale Fläche selbst oder höhlst du den Körper aus, wird die neue Fläche eine freie. Eine Verjüngung geht nicht; die Meldung nennt die Fläche. Netz-Körper lassen sich nicht skalieren.

**Kopieren und Einfügen (Strg+C, Strg+V).** Strg+C merkt sich die gewählten Körper. Strg+V legt Kopien davon an derselben Stelle an und öffnet „Verschieben/Kopieren“, damit du sie gleich wegziehen kannst. Brichst du das Fenster ab, bleiben die Kopien an ihrem Platz; Strg+Z nimmt sie zurück. Eine Kopie hängt am Original: Ändert sich das Original vor dem Kopieren im Verlauf, ändert sie sich mit. Kopierte Körper lassen sich nur in ihrem eigenen Dokument einfügen, nicht in einem anderen Tab (anders als Kurven einer Skizze).

**Entfernen** (Menü „Bearbeiten“ oder Kontextmenü eines Körpers) nimmt einen Körper ab dieser Stelle im Verlauf weg. Schritte davor bleiben erhalten und benutzen ihn weiter. Schritte danach können ihn nicht mehr benutzen; brauchen sie ihn doch, zeigen sie einen Fehler. „Löschen“ (Entf) löscht dagegen den Schritt, der den Körper erzeugt hat. Löschst du eine von mehreren Kopien aus demselben Schritt, setzt das Programm dafür „Körper entfernen“ ein, damit die anderen Kopien bleiben.

**Tasten in den drei Fenstern.** Enter bestätigt „Verschieben/Kopieren“, „Ausrichten“ und „Maßstab“, sobald „OK“ frei ist, auch wenn gerade ein Kästchen, ein Symbol oder ein Auswahlfeld markiert ist. Umschalten kannst du diese mit der Leertaste. Ist „Abbrechen“ markiert, bricht Enter ab; in einer offenen Liste wählt Enter den Eintrag.

**Nachträglich ändern.** Ein Doppelklick auf den Schritt in der Zeitleiste (oder Rechtsklick → „Bearbeiten“) öffnet dasselbe Fenster mit seinen Werten. Die Ansicht geht so lange zum Stand vor diesem Schritt zurück: Spätere Schritte sind ausgeblendet, und die Bewegung siehst du als Vorschau. Typ, Körper und Werte lassen sich ändern.
- Bei der freien Verschiebung stehen die Felder auf 0: Was du eingibst, kommt zur alten Bewegung dazu.
- „Kopie erstellen“ gibt es beim Bearbeiten nicht.
- Nimmst du einen Körper heraus oder dazu, arbeiten spätere Schritte weiter am selben Körper: Eine Rundung an Körper B bleibt an B.
- Gibt es die gewählte Achse, Kante oder den Punkt nicht mehr, nennt das Fenster, was fehlt. „OK“ geht erst, wenn du neu gewählt oder den Typ geändert hast.
- Fehlt ein Körper, hilft nur eine neue Auswahl: Klick einen anderen Körper an, dann fällt der fehlende heraus.
- „Abbrechen“ lässt alles, wie es war. Eine Änderung ist ein einziger Rückgängig-Schritt.

**Grenzen:** Netz-Körper (etwa aus STL) lassen sich mit diesen Befehlen nicht bewegen; ihre Lage änderst du im Eigenschaftenfenster. Analysen wie Zebra sind während der Vorschau ausgeblendet. Dokumente mit diesen neuen Schritten haben das Dateiformat 47; ältere Programmversionen können sie nicht öffnen.

## Flächen direkt ändern

Diese Befehle ändern einen fertigen Körper an seinen Flächen, ohne dass du die Skizze brauchst. Sie stehen im Menü „Bearbeiten“ und in der Befehlsbox.

**Drücken/Ziehen (Q)** steht auch im Markierungsmenü oben rechts. Die Auswahl entscheidet, was passiert:

- **Skizze:** öffnet „Extrudieren“.
- **Kante:** öffnet „Abrunden“.
- **Fläche:** öffnet „Fläche versetzen“ mit dem Feld „Versatztyp“. „Automatisch“ ändert den Schritt, aus dem die Fläche stammt: an der Endfläche einer Extrusion den Abstand, an einer Rundung den Radius. Dabei entsteht kein neuer Schritt in der Zeitleiste. Gibt es keinen passenden Wert, wird die Fläche neu versetzt. „Neuer Versatz“ legt immer einen eigenen Schritt an, „Vorhandenes Element ändern“ nie. „Automatisch“ ändert auch eine Fase, eine schon versetzte Fläche und eine schräge Wand, deren Skizzenlinie kein Maß hat. Der Wert lässt sich am Pfeil ziehen; an Rundungen und Fasen sitzt er in der Mitte der Fläche und zeigt dorthin, wohin sie mit wachsendem Wert wandert. Bei „Symmetrisch“ zählt die ganze Länge, bei „Zwei Seiten“ nur Seite 1. Hast du „Neuer Versatz“ gewählt, bleibt es beim nächsten Mal dabei.
- **Nichts oder Verschiedenes gewählt:** Ein kleines Fenster fragt nach der Auswahl. Der erste Klick auf eine Fläche, eine Kante, ein Skizzenprofil oder eine Skizzenkurve entscheidet; eine Skizze lässt sich auch im Browser wählen.

**Fläche versetzen** verschiebt Flächen um einen Abstand, positiv aus dem Körper heraus, negativ hinein. Die Nachbarn werden verlängert oder gekürzt. Bohrungen und Zapfen ändern dabei ihren Radius. Rundungen und Fasen am Rand wandern mit und behalten ihre Größe. Der Abstand lässt sich eintippen (auch als Formel) oder am Pfeil ziehen.

**Fläche ersetzen** setzt die gewählten Quellflächen auf eine andere Fläche oder Ebene. Das Ziel muss den Bereich ganz überdecken. „Tangentenkette“ nimmt glatt anschließende Flächen mit.

**Flächen verschieben** ist ein Teil von „Verschieben/Kopieren“ (Taste M): Stelle „Objekt verschieben“ auf „Flächen“ und klicke eine oder mehrere Flächen an, auch an verschiedenen Körpern. Ein zweiter Klick nimmt eine Fläche wieder heraus. Alle Typen gehen wie bei Körpern, also ziehen, Abstände eintippen, um eine Achse drehen oder Punkt zu Punkt.
- Die Nachbarn werden verlängert oder gekürzt; der Körper bleibt geschlossen. Eine Bohrung oder ein Zapfen wandert oder kippt als Ganzes und behält den Radius.
- Rundungen an der gewählten Fläche wandern mit. Wählst du nur eine Rundung, bewegen sich die Flächen mit, an die sie glatt anschließt. Eine Fase allein bewegt sich ohne ihre Nachbarn.
- Eine Bewegung in der Ebene der Fläche selbst ändert nichts am Körper.
- „Kopie erstellen“ gibt es nur für Körper. Beim Bearbeiten steht „Objekt verschieben“ fest.
- Geht die Bewegung nicht, sagt das Fenster warum und sperrt „OK“. Bei Flächen an mehreren Körpern ändert sich dann keiner.

Dokumente mit diesem Schritt speichert das Programm im Dateiformat 50.

**Verjüngung** stellt Wände schräg, zum Beispiel damit ein Teil aus seiner Gussform geht. Du findest den Befehl im Menü „Bearbeiten“ und mit der Taste S; eine eigene Taste kannst du in den Einstellungen vergeben. So geht es:

1. Klicke eine Ebene oder eine ebene Fläche als **Zugrichtung** an. Ein Pfeil zeigt die Richtung.
2. Klicke die **Flächen** an, die geneigt werden. Mit „Tangentenkette“ kommen glatt anschließende Flächen mit; Flächen quer zur Zugrichtung wie der Deckel bleiben dabei stehen.
3. Gib den **Winkel** ein oder zieh am Drehpfeil. Bei einem positiven Winkel wird der Körper in Zugrichtung schmaler. „Umkehren“ oder ein Klick auf den Pfeil neigt zur anderen Seite.

Der **Typ** bestimmt, wo die Flächen kippen:

- **Feste Ebene:** Die Flächen kippen dort, wo sie die Ebene der Zugrichtung schneiden. „Relativ“ misst den Winkel ab der jetzigen Neigung, „Absolut“ ab der Zugrichtung.
- **Trennfuge:** Ein Trennwerkzeug (Ebene, Fläche, Kante oder Skizzenkurve) teilt die Flächen, und sie kippen an dieser Linie. „Trennfuge fixieren“ lässt die Linie stehen. „Trennfuge verschieben“ hält die Außenkante fest, und die Linie wandert. Mit „Richtung“ wählst du dann, welche Seite den Winkel bekommt; unter „Feste Kanten“ legst du fest, welche Außenkanten stehen bleiben.

Unter **Verjüngungsseiten** wählst du „Eine Seite“, „Zwei Seiten“ mit eigenen Winkeln oder „Symmetrisch“ mit demselben Winkel. Bei „Eine Seite“ kippt an der festen Ebene die ganze Fläche in einem Stück, an einer Trennfuge nur der Teil in Zugrichtung.

Was nicht geht, meldet das Fenster und ändert nichts: Kugeln, Ringe, ovale Flächen und Freiform sowie Trennfugen mit Bogen oder Knick. Rundungen und Fasen behalten beim Neigen ihr Maß: Sie entstehen an den neuen Kanten neu. Passt eine Rundung nicht mehr, setz die Verjüngung in der Zeitleiste davor. Dokumente mit diesem Schritt speichert das Programm im Dateiformat 51.

„Fläche versetzen“ und „Fläche ersetzen“ stehen in der Zeitleiste und lassen sich dort bearbeiten, unterdrücken und löschen. Dokumente mit einem dieser Schritte speichert das Programm im Dateiformat 45, alle anderen bleiben im bisherigen Format.

**Grenzen**

- „Fläche versetzen“ geht auch an ovalen und freien Flächen; die neue Fläche ist dann eine freie. Der Körper behält dabei alle seine Flächen und Kanten: Würde eine davon verschwinden, kommt eine Meldung. „Fläche ersetzen“ und „Flächen verschieben“ gehen an Körpern mit freien Flächen (etwa aus STEP-Dateien) noch nicht. Ausnahme sind Rundungen und Fasen, die du hier im Programm gesetzt hast.
- Passt eine Rundung nach dem Versetzen nicht mehr, meldet das Programm das und ändert nichts.
- An skalierten Körpern ändert „Automatisch“ nicht den vorhandenen Schritt, sondern versetzt die Fläche neu. Das gilt auch, wenn ein späteres Verschieben seinen Bezug auf der gezogenen Fläche hat. Nach „Ausrichten“ ändert sich dagegen die Extrusion: Die ausgerichtete Stelle bleibt am Ziel, die Gegenseite wandert.

## Teilen und Kombinieren

Diese Befehle zerlegen und verrechnen fertige Körper, wie in Fusion. Sie stehen im Menü „Bearbeiten“ und in der Befehlsbox (S). Eine Taste kannst du ihnen in den Einstellungen geben. Solange ein Fenster offen ist, zeigt die Ansicht das Ergebnis.

**Kombinieren** verrechnet einen Zielkörper mit einem oder mehreren Werkzeugkörpern: „Verbinden“, „Ausschneiden“ oder „Schnittmenge“. Mit „Werkzeuge beibehalten“ bleiben die Werkzeugkörper stehen. Der erste Klick wählt das Ziel, die weiteren wählen die Werkzeuge. In der Befehlsbox (Taste S) findest du den Befehl auch unter „Kombinieren“.

**Körper teilen** zerlegt Körper in Stücke. Als Werkzeug dienen Ebenen, Flächen, Skizzenkurven und ganze Körper, auch mehrere zugleich. Eine Skizzenkurve bringt ihren ganzen Linienzug mit. „Teilungswerkzeug(e) erweitern“ verlängert ein zu kurzes Werkzeug, bis es ganz durchgeht. In der Vorschau hat jedes Stück eine eigene Farbe. Auch ovale Zylinder, ovale Kegel und Freiformflächen gehen als Werkzeug. Das Werkzeug (Ebene, Fläche, Körper oder Skizzenkurve) ist rot, damit du es vom Körper unterscheiden kannst; ebenso bei „Kombinieren“ mit „Ausschneiden“. Klickst du eine Körperkante an, gilt ihre Fläche.

**Fläche teilen** zieht neue Kanten auf Flächen, der Körper behält seine Form. Die zu teilende Fläche ist blau, das Werkzeug hell violett. Der „Teilungstyp“ bestimmt, wie das Werkzeug auf die Fläche trifft:

- **Mit Fläche trennen:** Das Werkzeug schneidet die Fläche. „Teilungswerkzeug dehnen“ verlängert es bei Bedarf.
- **Entlang eines Vektors:** Eine Skizzenkurve wird in einer gewählten Richtung auf die Fläche projiziert.
- **Nächstgelegener Punkt:** Die Kurve landet auf dem kürzesten Weg auf der Fläche, an einem Zylinder also nur auf der zugewandten Seite.

„Kette auswählen“ gilt für die nächsten Klicks auf Skizzenkurven: an für den ganzen Linienzug, aus für eine einzelne Kurve.

**Silhouette geteilt** teilt einen Körper dort, wo aus einer Ansichtsrichtung gesehen sein Umriss liegt, etwa für eine Gussform. Die Richtung kommt aus einer Achse, einer Kante, einer Fläche oder einer Ebene. „Nur Flächen teilen“ zieht nur Kanten. „Körper mit Wandung teilen“ braucht einen hohlen Körper, „Volumenkörper teilen“ einen vollen. Ovale und freie Flächen gehen auch.

Alle vier Schritte stehen in der Zeitleiste und lassen sich dort bearbeiten, unterdrücken und löschen. Dokumente mit einem dieser Schritte speichert das Programm im Dateiformat 48 (mit „Gewinde“ oder eigenen Gewinden im Format 49, mit verschobenen Flächen im Format 50, mit „Verjüngung“ im Format 51), alle anderen bleiben im bisherigen Format. Gewindelinien bleiben an jedem Stück stehen, soweit dort noch Gewindewand ist. Ein „Kombinieren“ aus einer älteren Datei bleibt darin unverändert.

**Grenzen**

- Eine Freiformfläche als Werkzeug verlängert „Erweitern“ in ihrer geraden Richtung beliebig weit, in der gebogenen nur ein kurzes Stück. Reicht das nicht durch den Körper, kommt eine Meldung. Nimm dann eine größere Fläche oder eine Skizzenkurve.
- Kreuzen sich die Umrisslinien auf einer Freiformfläche, etwa an einem Sattel, geht „Silhouette geteilt“ dort nicht.
- „Körper mit Wandung teilen“ geht nur an geschlossenen Hohlkörpern, nicht an offenen Kisten.
- Liegt die Trennlinie einer Silhouette in keiner Ebene, meldet das Programm das und ändert nichts.
- „Neue Komponente“ beim Kombinieren gibt es noch nicht.
- Netz-Körper lassen sich nicht teilen oder kombinieren.

## Anordnen und Spiegeln

Mit diesen Befehlen machst du aus einem Körper viele, wie in Fusion. Auch Ebenen, Achsen und Punkte lassen sich so vervielfältigen. Du findest sie im Menü „Erzeugen“ und in der Befehlsbox (S). Eine Taste kannst du ihnen in den Einstellungen geben. Solange ein Fenster offen ist, zeigt die Ansicht das Ergebnis.

**Rechteckige Anordnung** legt Kopien in einer oder zwei Richtungen an. Wähle unter „Objekte“ die Körper und unter „Achsen“ eine gerade Kante, eine Skizzenlinie oder eine Achse. Ohne zweite Achse steht Richtung 2 senkrecht auf Richtung 1 und liegt waagerecht. Die Anzahl zählt das Original mit.

- **Verteilung:** Bei „Abstand“ gilt der Wert von Exemplar zu Exemplar, bei „Ausdehnung“ für die ganze Reihe.
- **Richtung:** „Eine Richtung“ oder „Symmetrisch“ zu beiden Seiten des Originals. Ein negativer Abstand dreht die Richtung um.

**Runde Anordnung** verteilt Kopien um eine Achse. Als Achse gehen auch Kreiskanten und runde Flächen. „Voll“ nimmt den ganzen Kreis, „Winkel“ den eingestellten Winkel, „Symmetrisch“ den Winkel zu beiden Seiten des Originals. Unter „Typ“ wechselst du zwischen den Anordnungen.

**Anordnung auf Pfad** reiht Kopien entlang eines Wegs auf. Als „Pfad“ wählst du Kanten oder Skizzenkurven, die zusammenhängen. Bei einer Skizzenkurve nimmt ein Klick den ganzen Pfad, auch über Ecken. Bei einer Körperkante kommen nur glatt anschließende Kanten mit. Ein Klick auf eine gewählte Kurve nimmt sie heraus. Kopien siehst du, sobald ein Abstand eingetragen ist. Die Reihe beginnt an dem Ende, das dem Original näher liegt; „Umkehren“ dreht sie um. Am Ende eines offenen Pfads geht es geradeaus weiter, auf einem geschlossenen Pfad im Kreis.

- **Startpunkt:** ein Wert von 0 bis 1. Er sagt, an welcher Stelle des Pfads das Original sitzt. Von dort aus folgen die Kopien dem Pfad. Der Abstand zählt trotzdem ab dem Anfang des Pfads: Ist der Pfad 100 mm lang und der Startpunkt 0,5, ergibt ein Abstand von 70 mm eine Strecke von 20 mm. Er muss hinter dem Startpunkt liegen. Ziehst du den Pfeil hinter den Startpunkt zurück, läuft die Reihe andersherum. Vorbelegt ist die Stelle, die dem Original am nächsten liegt.
- **Ausrichtung:** Bei „Pfadrichtung“ drehen sich die Kopien mit dem Pfad, bei „Identisch“ bleiben sie so gedreht wie das Original.

In der Ansicht ziehst du am Pfeil den Abstand oder Winkel und am Schild die Anzahl. Mit „Unterdrückung“ erscheint an jeder Kopie ein Kästchen: Ohne Haken entfällt sie. Schaltest du „Unterdrückung“ wieder aus, verschwinden nur die Kästchen, abgewählte Kopien bleiben weg.

**Spiegeln** legt von jedem Körper ein Spiegelbild an. Als „Spiegelebene“ dient eine ebene Fläche, eine Grundebene oder eine Konstruktionsebene. „Neuer Körper“ lässt das Spiegelbild für sich stehen, „Verbinden“ vereinigt es mit dem Original. Berühren sich die beiden nicht, bleiben es zwei Körper, und der Schritt zeigt einen Hinweis.

**Ebenen, Achsen und Punkte:** Stell „Objekttyp“ auf „Konstruktion“ und wähle ein Objekt, auch aus dem Ursprung. Ohne Körper im Dokument steht „Konstruktion“ schon bereit. Danach wartet das Fenster gleich auf die Richtung, den Pfad oder die Spiegelebene. Je Schritt geht genau eines. Die Kopien stehen im Browser unter „Konstruktion“ und heißen zum Beispiel „Ebene 2“. Du kannst sie umbenennen, ausblenden und darauf zeichnen. Einzelne Kopien entfernst du über ihr Kästchen im Fenster.

**Arbeitsschritte:** Mit dem Objekttyp „Arbeitsschritte“ wiederholt die Anordnung oder das Spiegeln einzelne Schritte, zum Beispiel ein Loch oder einen Zapfen mit seiner Rundung. Gewählt wird in der Zeitleiste, im Browser oder über eine Fläche des Schritts. Es gehen Grundkörper, Extrusion, Drehen, Bohrung, Gewinde, Runden, Fasen, Schale und andere Anordnungen und Spiegelungen. Eine Rundung oder Fase geht nur zusammen mit dem Schritt, dessen Kante sie bearbeitet, eine Schale nur mit dem Schritt, der den Körper erzeugt.

- Eine Kopie, die den Körper nicht trifft, fällt beim Ausschneiden weg. Beim Verbinden wird sie ein eigener Körper.
- „Berechnen“ legt fest, wie die Kopien entstehen. „Optimiert“ nimmt nur die Flächen der Schritte und setzt sie am neuen Ort ein. Eine Kopie, die nur halb auf dem Körper liegt, entfällt dabei. „Identisch“ kopiert die fertige Form. „Angepasst“ rechnet jede Kopie an ihrem Ort neu: Ein Zapfen bis zu einer schrägen Ebene wird dort so lang, wie er sein muss.

**Bohrungen und Gewinde:** Eine Bohrung bringt ihre Senkung und ihr Gewinde an jede Kopie mit. Den Schritt „Gewinde“ wählst du zusammen mit dem Loch oder Bolzen, auf dem er sitzt. Gezeichnete Gewinde zeigen ihre Linien auch an den Kopien, schon in der Vorschau.

- Beim Spiegeln bleibt ein Rechtsgewinde mit „Angepasst“ und „Identisch“ ein Rechtsgewinde. „Optimiert“ kopiert die Flächen, dort wird es wie in Fusion ein Linksgewinde.
- Ist das Teil an der Kopie dünner, passt ein Gewinde über die ganze Bohrung bei „Angepasst“ und „Identisch“ nicht mehr hinein, und der Schritt meldet das. Gib dann eine Gewindelänge an oder nimm „Optimiert“.
- Liegt eine Kopie genau auf demselben modellierten Gewinde, zum Beispiel bei einer Bohrung auf der Spiegelebene, bleibt es dort, wie es ist. „Optimiert“ meldet in diesem Fall einen Fehler. Trifft eine Kopie nur teilweise auf ein anderes modelliertes Gewinde, nennt der Schritt das als Fehler.

**Flächen:** Mit dem Objekttyp „Flächen“ wiederholst du einzelne Flächen, zum Beispiel die Wand eines Lochs oder alle Flächen eines Zapfens. Das geht auch an eingelesenen STEP-Körpern, die keine Arbeitsschritte haben. Zusammen müssen die Flächen eine geschlossene Form ergeben, also ein Loch, eine Tasche oder einen Zapfen. Wählst du alle Flächen eines Körpers, entsteht ein neuer Körper. Jede Kopie landet nur an dem Körper, von dem die Flächen stammen.

Die Schritte stehen in der Zeitleiste und lassen sich dort bearbeiten, unterdrücken und löschen. Änderst du das Original vorher, folgen die Kopien. Anzahl, Abstand und Winkel nehmen auch Formeln und Parameter. Dokumente mit einem dieser Schritte speichert das Programm im Dateiformat 52 (mit einer Anordnung auf einem geschlossenen Pfad im Format 54), alle anderen bleiben im bisherigen Format.

**Grenzen**

- Ein Loch mit gerundetem Rand lässt sich als Fläche oder mit „Optimiert“ auch halb über die Körperkante kopieren.
- Eine Konstruktionsachse geht wie in Fusion nicht als Pfad.
- Das Original lässt sich nicht abwählen.
- Eine Anordnung hat höchstens 10 000 Exemplare je Körper oder Konstruktionselement und höchstens 1024 bei Flächen und Arbeitsschritten. Bei Körpern mit vielen Flächen ist früher Schluss: Alle Kopien zusammen dürfen höchstens eine Million Flächen haben.
- Ordnest du nur den Schritt „Gewinde“ ohne seine Bohrung an oder spiegelst ihn, fehlt an der neuen Stelle die Wand für das Gewinde. Der Schritt ändert dann nichts und sagt das mit einem Hinweis. Wähle die Bohrung mit aus.

## Netz-Austausch (Export und Import)

Körper lassen sich als Dreiecksnetz speichern, etwa für den 3D-Druck oder um sie in einem anderen Programm anzusehen: Menü „Datei“ → „Exportieren …“ (Strg+Umschalt+E).

- **Formate:** STL (für den 3D-Druck), OBJ (für viele 3D-Programme), 3MF (für den 3D-Druck, mit dem Namen jedes Körpers) und glTF als .glb (zum Ansehen und Zeigen).
- **Qualität:** Grob, Normal oder Fein. Gewölbte Flächen werden aus kleinen Dreiecken zusammengesetzt. Bei „Fein“ weicht das Netz höchstens ein tausendstel Millimeter von der echten Fläche ab; die Datei wird dafür größer. Das Fenster zeigt vorher, wie viele Dreiecke es werden und wie groß die Datei ungefähr wird.
- **Umfang:** Ist ein Körper gewählt, nur dieser; sonst alle sichtbaren Körper. Mit dem Auge oder durch „Isolieren“ ausgeblendete kommen nicht in die Datei; das Fenster nennt ihre Zahl. Unterdrückte Schritte zählen nicht.
- **Prüfung:** Ist das Netz nicht ganz geschlossen (das kann bei Körpern mit Freiformflächen und bei eingelesenen Netzen mit Rundungsresten vorkommen), warnt das Fenster. Die Datei wird trotzdem geschrieben.
- Das Programm schreibt zuerst in eine Hilfsdatei. Eine vorhandene Datei wird erst ersetzt, wenn alles geklappt hat.

Netze aus anderen Programmen lassen sich einlesen: „Datei“ → „Netz importieren …“ (STL und OBJ). Das Fenster zeigt vorher, wie viele Dreiecke die Datei hat und ob das Netz geschlossen ist. Die Einheit der Datei lässt sich wählen (Millimeter, Zentimeter, Meter, Zoll). Das Ergebnis ist ein **Netz-Körper**: Er lässt sich anzeigen, verschieben, drehen, vergrößern oder verkleinern, messen und wieder exportieren. Mit anderen Körpern verrechnen, runden oder als Fläche für eine Skizze nutzen lässt er sich nicht; diese Menüpunkte sind dann ausgegraut.

Die Dateiauswahl (beim Importieren und Exportieren) zeigt Ordner mit einem Ordnersymbol (Doppelklick öffnet sie) und hat über der Liste Knöpfe für Dokumente, Downloads, Desktop, Bilder, das Projektverzeichnis, die Laufwerke und eigene Favoriten; einen Ordner macht man mit einem Rechtsklick zum Favoriten und entfernt ihn ebenso wieder. Dieselbe Auswahl gibt es in den Einstellungen, um das Projektverzeichnis zu wählen; dort zeigt sie nur Ordner.

Dokumente mit Netz-Körpern speichert das Programm im Dateiformat 3; das Netz steckt im Dokument selbst. Ältere Programmversionen melden dann „zu neu“. Dokumente ohne Netz-Körper bleiben im Format 1 oder 2.

**Grenzen**
- Höchstens 50 Millionen Dreiecke und 8 GB je Datei. Das schützt nicht vor Speichermangel: Zum Laden braucht das Programm ungefähr das Dreifache der Dokumentgröße an Arbeitsspeicher; ein einzelnes Netz hat höchstens etwa 2,4 GB Netzdaten und braucht beim Laden rund 13 GB Spitze; bei 8 GB Netzdaten im Dokument sind es bis etwa 35 GB. Ab 5 Millionen Dreiecken zeigt die Ansicht nur einen Teil der Dreiecke; gespeichert und exportiert wird alles.
- Das Netz steckt als Text im Dokument; das Dokument wird dadurch etwa ein Drittel größer als die reinen Netzdaten und lädt bei großen Netzen langsamer. Bei Netzen um 5 Millionen Dreiecke wird auch die Ansicht spürbar langsam, weil sie nach jeder Änderung am Dokument neu aufgebaut wird.
- Farben, Materialien und Texturen werden nicht übernommen. 3MF-Dateien über 4 GB kann das Programm nicht schreiben (dann STL wählen); bei glTF gilt dieselbe Grenze.
- In OBJ-Dateien führen Vielecke, die sich nicht sauber in Dreiecke zerlegen lassen, und Flächen, die auf später stehende Punkte verweisen, zu einer Meldung mit Zeilennummer. Ein Vieleck, das nicht gewölbt nach außen liegt, darf höchstens 5000 Ecken haben. Sehr fein gerundete Einzel-Vielecke mit mehr Ecken werden deshalb abgelehnt.
- Eine Binärdatei, die mit dem Wort „solid“ beginnt, aber eine falsche Größe hat, wird als Text gelesen; die Meldung dazu ist dann irreführend.
- Wird das Dokument geändert, während das Fenster „Netz importieren“ offen ist, verwirft es die gelesene Datei; sie muss dann neu gewählt werden.
- Hast du die Datei auf der Platte geändert, wählst du sie im Fenster einfach erneut: Das Programm liest und prüft sie neu und zeigt den neuen Stand. Ein Klick markiert die Datei nur; gelesen wird erst beim Wählen. Markierst du eine andere Datei, verschwindet die alte Prüfung, bis die neue gelesen ist.
- Zum Wählen der Datei hat das Programm ein eigenes Fenster mit Ordnerliste und Dateiname; der Dateidialog des Betriebssystems wird nicht benutzt, weil dafür ein zusätzliches Programmpaket nötig wäre. Unter Windows wechselt man das Laufwerk, indem man den Pfad eintippt. Sehr große Ordner und Netzlaufwerke können das Fenster kurz hakeln lassen.
- Während das Netz berechnet oder eine Datei gelesen wird, bleibt das Fenster bedienbar. „Abbrechen“ wirkt beim Export zwischen zwei Körpern; ein einzelner großer Körper wird noch zu Ende gerechnet.
- Nicht dabei: das Einlesen von 3MF und glTF. STEP-Dateien liest der STEP-Import (siehe „STEP-Import“). (Zeichnungen als SVG/DXF gibt es seit Teilprojekt 11, siehe „Zeichnungen“.)
- Von Hand im echten Fenster ist der Netz-Austausch teilweise geprüft (Export, Import, Speichern und Laden); Abbrechen, sehr große Netze und das Öffnen der Dateien in fremden Programmen nicht. Siehe „Handprüfung“ in den offenen Punkten.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 9 – Netz-Austausch“.

## STEP-Export (exakte Körper)

Körper lassen sich als STEP-Datei speichern. Andere CAD-Programme öffnen sie als echte Volumenkörper, nicht als Dreiecksnetz: Menü „Datei“ → „Exportieren …“ (Strg+Umschalt+E), Format „STEP – für andere CAD-Programme (exakt)“.

- Rundungen, Bohrungen und Freiformflächen bleiben exakt. Deshalb gibt es bei STEP keine Auswahl der Qualität.
- Mehrere Körper kommen in eine Datei, jeder als eigenes Teil mit seinem Namen aus dem Feature-Baum. Ein Körper mit Hohlraum bleibt ein Körper mit Hohlraum; getrennte Stücke eines Körpers bleiben ein Teil. Ein Körper, dessen Teile sich nur an einer Kante oder Ecke berühren, wird je Teil als eigener Volumenkörper geschrieben, damit andere Programme ihn lesen können.
- Eingelesene Netz-Körper kann STEP nicht aufnehmen. Das Fenster nennt sie mit Namen; für sie STL, OBJ, 3MF oder glTF wählen.
- Vor dem Schreiben prüft das Programm jeden Körper. Wer die Prüfung nicht besteht, wird ausgelassen und mit Grund genannt; die anderen werden geschrieben.
- Das Fenster zeigt vorher, wie viele Körper und Flächen es werden. Das Schreiben läuft im Hintergrund mit Fortschrittsbalken und lässt sich abbrechen. Eine vorhandene Datei wird erst ersetzt, wenn alles geklappt hat.

**Grenzen**
- In der Datei stehen nur Form, Namen und die Einheit Millimeter; keine Farben, Materialien oder Baugruppen. STEP-Dateien einlesen geht seit dem STEP-Import (nächster Abschnitt).
- **In einem anderen CAD-Programm geprüft:** Alle Beispieldateien lassen sich dort ohne Fehler öffnen; bei Kugel und Hohlkörper stimmen Volumen und Oberfläche mit den erwarteten Werten überein. Bei den übrigen wurden sie dort noch nicht verglichen. Beim Bauen prüft das Programm seine Dateien nur mit einem eigenen Leser und eigenen Formeln. Andere Programme können strenger sein.
- Beendet man das Programm oder schließt man den Tab, während eine STEP-Datei geschrieben wird, wird das Schreiben abgebrochen und die alte Datei bleibt unverändert (ohne Meldung).
- Ringe aus einer Drehung, bei denen der Bogen die Drehachse berührt oder überschreitet (sogenannte Spindelringe), kann das Programm noch nicht als STEP ausgeben. Solche Körper werden ausgelassen und mit Grund genannt.
- Kugeln und Kegelspitzen werden so geschrieben, wie es viele Programme tun: Der Pol ist ein Eckpunkt, die Naht läuft hin und zurück. Falls ein Programm das nicht mag, wird die Kugel später in zwei Hälften geteilt.
- Körper mit mehreren Schalen braucht das Programm zum Unterscheiden von Hohlraum und Stück ein grobes Netz; lässt es sich nicht berechnen, wird der Körper mit Grund ausgelassen. Bei verschachtelten Hohlräumen kann ein Hohlraum, der sehr nah (unter 0,05 mm) an einer gekrümmten Fläche der inneren Insel beginnt, falsch zugeordnet werden; das ist sehr unwahrscheinlich.
- Namen über 256 Zeichen werden in der Datei gekürzt; das Fenster nennt sie nach dem Schreiben. Gibt man „.stp“ ein, wird daraus „.step“; Dateien mit „.stp“ stehen aber nicht in der Liste. Zwei Körper mit gleichem Namen werden zwei Teile mit demselben Namen. Bei Körpern mit vielen Hohlräumen dauert die Zuordnung länger.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 10 – STEP-Export“.

## STEP-Import (exakte Körper)

Teile aus anderen CAD-Programmen lassen sich als echte Volumenkörper einlesen: Menü „Datei“ → „STEP importieren …“ (direkt unter „Netz importieren …“). Das Ergebnis ist ein ganz normaler exakter Körper, benannt nach der Datei oder „STEP-Körper n“. Man kann ihn abziehen, vereinigen, verrunden, verschieben, als Fläche für eine Skizze nutzen, in Zeichnungen und in der Stückliste zeigen und wieder als STEP ausgeben. Seine eigene Form lässt sich nicht über Maße ändern; „Bearbeiten …“ tut bei ihm nichts. Umbenennen geht im Feature-Baum.

**Das Fenster**
- Oben steht „Datei wählen (STEP)“ mit dem Dateinamen und dem Knopf „Andere Datei wählen …“. Das Programm liest die Datei im Hintergrund („Die Datei wird gelesen …“) und prüft dann jeden Körper („Die Körper werden geprüft …“). Beides zeigt einen Fortschrittsbalken und lässt sich mit „Abbrechen“ beenden. Eine offene Skizze beendet das Programm, bevor das Fenster aufgeht.
- Darunter steht die Liste „Körper“ über die ganze Breite: Name, Flächen, Größe (Maße der Hülle), Einheit und Status. Der Status ist „wird übernommen“, „wird übernommen – {Warnung}“ oder „wird ausgelassen: {Grund}“. Jeder Körper hat ein Häkchen; ausgelassene sind gesperrt.
- „Einheit der Datei“: Millimeter, Zentimeter, Meter oder Zoll. Vorgabe ist die Einheit, die in der Datei steht. Wählt man eine andere, werden alle Körper neu berechnet, und die Größen in der Liste ändern sich. Nennt die Datei keine oder verschiedene Einheiten, steht ein Hinweis im Fenster.
- „Importieren“ legt die angehakten Körper an. Das ist **ein** Schritt; Strg+Z nimmt alle zusammen zurück. Danach passt die Kamera auf die neuen Körper, der erste ist gewählt, und die Meldung nennt, wie viele Körper importiert und wie viele ausgelassen wurden. Warnungen zu einzelnen Körpern stehen nur vor dem Import in der Liste.
- Hat sich das Dokument zwischen Dateiwahl und „Importieren“ geändert, wird nichts angelegt. Das Fenster bittet dann, die Datei noch einmal zu wählen.

**Was gelesen wird**
- STEP-Textdateien (`.step`, `.stp`) nach AP203, AP214 und AP242. Aus AP242 zählt nur die Form.
- Körper und Körper mit Hohlräumen. Besteht ein Körper aus zwei getrennten Stücken, bleibt er ein Körper. Jeder Volumenkörper der Datei wird ein eigener Körper, auch wenn sich zwei an einer Kante oder Ecke berühren (wie Fusion).
- Flächen: Ebenen, Zylinder, Kegel, Kugeln, Ringflächen (Torus), Freiformflächen (auch mit Gewichten, mit und ohne Knotenliste) sowie Dreh- und Strangflächen. Eine Dreh- oder Strangfläche wird, wo es genau geht, zu Ebene, Zylinder, Kegel, Kugel oder Torus, sonst zu einer Freiformfläche.
- Kanten: Geraden, Kreise, Ellipsen und Freiformkurven.
- Jeder gelesene Körper wird einmal mit dem eigenen STEP-Schreiber des Programms geschrieben und wieder gelesen; benutzt wird genau dieses Ergebnis. Körper, die der Schreiber nicht ausgeben kann (zum Beispiel Kegel, die über ihre Spitze hinausreichen), werden mit Grund ausgelassen.
- Jede Fläche bekommt eine Marke „STEP-Fläche 1“, „STEP-Fläche 2“ … in der Reihenfolge des eigenen, geprüften STEP-Texts des Körpers (nicht unbedingt in der Reihenfolge der Originaldatei). Damit gehören Skizzen und Rundungen auch nach dem Speichern und Öffnen zur selben Fläche.
- Der Name ist der Produktname aus der Datei, sonst der Name der Darstellung. Hat ein Teil mehrere Körper mit eigenen, verschiedenen Namen (so exportiert Fusion), behält jeder Körper seinen Namen. Gleiche Namen werden zu „Name (2)“, „Name (3)“ …; fehlt ein Name, heißt der Körper „STEP-Körper 1“, „STEP-Körper 2“ …

**Baugruppen**
- Jeder Körper einer Baugruppe wird einzeln übernommen, und zwar an der Stelle (Lage und Drehung), die in der Datei steht. Die Gliederung der Baugruppe (Unterbaugruppen, Stücklistenstruktur) wird nicht übernommen.
- Ein Teil, das die Baugruppe mehrmals benutzt, ergibt mehrere Körper, jeder an seiner Stelle.
- Lässt sich die Lage eines Körpers nicht sicher bestimmen, bleibt er am Ursprung, und die Liste nennt den Grund. Das gilt bei Spiegelung, bei Maßstab ungleich 1, bei deutlich schiefen Achsen (leicht schiefe, wie sie durch gerundete Zahlen entstehen, richtet das Programm wie die Norm gerade), bei Verweisen im Kreis und bei mehr als 32 Ebenen Verschachtelung. Die Regeln für die Achsen folgen der veröffentlichten Fassung der Norm (ISO 10303-42); wo das Programm abweicht, meldet es das und legt den Körper an den Ursprung, statt zu raten. Sagt die Datei nicht, welches Teil das übergeordnete ist, wird die wahrscheinliche Lage angewandt und das gemeldet.
- Ist eine Lagenangabe so beschädigt, dass nicht zu erkennen ist, welcher Körper sich bewegt, wird die ganze Datei abgelehnt; das Programm rät dann nicht.

**Einheiten**
- Die Einheit steht in der Datei (Millimeter, Zentimeter, Meter, Zoll, auch selbst definierte Einheiten, die darauf beruhen) und wird in Millimeter umgerechnet. Winkel in Grad oder Bogenmaß werden richtig gelesen.
- Die im Fenster gewählte Einheit ersetzt die der Datei für **alle** Körper. Das hilft, wenn die Datei falsch beschriftet ist.

**Genauigkeit der Datei**
- STEP-Dateien tragen eine Genauigkeit, oft 0,001 mm. Das Programm selbst rechnet mit 0,000001 mm. Ecken und Kanten, die innerhalb der Genauigkeit der Datei zusammentreffen, werden zusammengezogen. Liegen Kanten ein wenig neben ihren Flächen, passt das Programm sie an, bis zur Genauigkeit der Datei und höchstens 0,01 mm. Bis 0,001 mm geht das auch, wenn die Datei eine feinere Genauigkeit nennt, als sie einhält; das kann bei FreeCAD vorkommen. Kleine Teile und kurze Kanten behalten dabei ihre Form. Steht keine Genauigkeit in der Datei, gelten 0,001 mm. Lücken, die größer sind als die Genauigkeit der Datei, schließt das Programm **nicht**; der Körper wird ausgelassen („Lücke von … mm …“).
- Ist die Genauigkeit gröber als 0,00001 mm oder steht keine in der Datei, wird der Körper übernommen, aber mit der Warnung „Rechnen mit diesem Körper kann scheitern“. Steht keine in der Datei, heißt es „Genauigkeit der Datei unbekannt (angenommen 0,001 mm)“, und gerechnet wird mit 0,001 mm. Sie steht in der Liste und im Eigenschaftenfeld des Körpers. In den Tests der Entwicklung gelangen Abziehen, Verrunden und Schnitte auch mit grober Genauigkeit; wo der Kernel einen Körper nicht rechnen kann, nennt er den Grund und rechnet nichts Falsches aus.

**Was ausgelassen wird und warum**
- **Flächenmodelle, offene Schalen, einzelne Flächen und Körper aus Dreiecken** (`OPEN_SHELL`, `SHELL_BASED_SURFACE_MODEL`, `FACETED_BREP`): Sie schließen kein Volumen ein, mit dem sich rechnen ließe. Die Meldung sagt, welche Art die Datei enthält.
- **Farben, Materialien, Ebenen, Toleranzen und Bemaßung (PMI):** Das Programm liest nur die Form.
- **Flächenarten und Kurven, die es noch nicht kann** (`OFFSET_SURFACE`, `DEGENERATE_TOROIDAL_SURFACE`, Polylinien, Parabeln, Hyperbeln): Der Körper wird mit „… wird noch nicht unterstützt“ ausgelassen.
- **Ringflächen ohne Naht:** Zylinder, Kegel, Kugel und Ringflächen (Torus) ohne Naht ergänzt das Programm selbst. Beim Torus geht das für drei Formen: eine Rundung zwischen zwei Kreisen (etwa eine gerundete Kante an einer Welle oder Bohrung), einen Rohrbogen zwischen zwei Rohrkreisen und einen vollen Ring ohne Kanten. Andere Ringflächen ohne Naht (etwa ein Rand, der sich schräg um den Ring windet) und andere Flächenarten, die rundum gehen und keine Naht haben, lassen sich nicht verarbeiten; der Körper wird dann ausgelassen.
- **Drehflächen aus einer schrägen Geraden** (die Gerade liegt weder parallel noch senkrecht zur Achse und schneidet sie nicht): „Eine Drehfläche aus einer schrägen Geraden wird noch nicht unterstützt.“
- **Verdreht oder nicht eindeutig:** Findet das Programm in einem Körper eine Fläche, deren Seite nicht zum Rest passt, wird er ausgelassen, statt still anders zu erscheinen. Das ist Absicht: Lieber fehlt ein Körper mit Begründung, als dass ein falscher im Modell steht.
- Gepackte Dateien (`.stpz`) und die XML-Form von AP242.

**Speichern in der Projektdatei**
- Die Form jedes STEP-Körpers steht in der Projektdatei selbst, nicht als Verweis auf die Originaldatei. Das Programm speichert dafür den eigenen, geprüften STEP-Text des Körpers und liest ihn beim Öffnen wieder.
- Dokumente mit STEP-Körpern speichert das Programm im Dateiformat 10. Ältere Programmversionen lehnen sie als „zu neu“ ab. Dokumente ohne STEP-Körper bleiben unverändert und lassen sich weiter mit älteren Versionen öffnen.
- Der Text steht in **jeder** gespeicherten Version noch einmal; er braucht grob 1 KB je Fläche. Alle STEP-Formen eines Dokuments zusammen dürfen höchstens 200 MB groß sein. Passt ein Import nicht mehr hinein, lehnt das Programm ihn ganz ab („Die STEP-Formen im Projekt sind zusammen zu groß …“); beim Speichern gibt es eine eigene, ähnliche Meldung.
- Lässt sich der gespeicherte Text einer Form beim Öffnen nicht mehr lesen, lädt das Dokument trotzdem; nur dieser Körper steht mit Fehlermeldung im Baum. Ist der Kopf des Textes beschädigt, gilt die ganze Version als beschädigt, und das Programm fällt auf die nächstältere lesbare zurück.

**Grenzen**
- Die Datei darf höchstens 200 MB groß sein, höchstens 5 Millionen Einträge haben und höchstens 50 Körper enthalten (gezählt wird jedes Vorkommen). Bei mehr als 50 Körpern wird die ganze Datei abgelehnt („Die Datei enthält mehr als 50 Körper.“). Ein Körper darf höchstens 20 000 Flächen haben; hat einer mehr, wird nur dieser ausgelassen. Namen werden auf 64 Zeichen gekürzt.
- Dateien, die kein STEP sind, abgeschnitten sind, Verweise im Kreis oder doppelte Nummern haben, ergeben eine Meldung mit Zeilennummer. Das Programm stürzt dabei nicht ab.
- **Die Prüfung der Körper ist eine Stichprobe.** Das Programm prüft an Probepunkten, ob jede Fläche zum Körper passt. Wände, die dünner als etwa 0,1 mm sind, und Überlappungen unter etwa 0,1 mm bleiben ungeprüft oder fallen nur zufällig auf. Manche Fehler in der Datei beschreiben außerdem einen anderen, aber gültigen Körper, etwa eine Kugelmulde mit umgekehrter Seite; das lässt sich nicht erkennen. Nach innen gekehrte Dateien mit Kugelstücken, die genau einen Pol berühren, lehnt das Programm als „nicht eindeutig“ ab.
- **Laden dauert bei gekrümmten Körpern bis etwa eine halbe Sekunde je Körper** (gemessen: Freiform-Vase 0,07 s, dieselbe Vase 100- und 1000-mal so groß je 0,12 s) und läuft in der Oberfläche; das Programm steht dann kurz. Große Körper prüft das Programm mit einem Netz, dessen Feinheit mit der Größe wächst; bei sehr großen Körpern bleiben darum auch etwas dickere Wände als 0,1 mm ungeprüft (bei 10 m Größe etwa 10 mm). Ungünstige, aber gültige Freiformkörper können auch einige Sekunden brauchen. Das Importieren selbst läuft im Hintergrund.
- **Rechnen mit Freiformflächen** kann langsam sein oder vom Kernel abgelehnt werden (wie bei selbst gebauten Freiformflächen).
- Besteht eine Datei aus Körpern mit verschiedenen Einheiten, steht in der Spalte „Einheit“ die Einheit der Datei oder „gemischt“. Jeder Körper wird trotzdem in seiner eigenen Einheit gelesen.
- Für Projektdateien gibt es Größengrenzen: höchstens 256 MB für die Versionsliste (`dokument.json`) und höchstens 4 GB für eine einzelne Version oder Autosicherung. Darüber kommt eine Meldung. Auch darunter kann eine sehr große Datei viel Speicher brauchen.
- Mit echten Dateien aus anderen Programmen ist der STEP-Import erst an wenigen Beispielen ausprobiert. Klappt eine Datei nicht, melde es bitte.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt: STEP-Import“.

## Zeichnungen (Ansichten)

Aus den Körpern eines Dokuments entsteht eine technische Zeichnung: Menü „Zeichnung“ → „Neue Zeichnung …“. Die Zeichnung gehört zum Dokument, wird mit gespeichert und rechnet sich neu, wenn man das Modell ändert. Ausgeben lässt sie sich als SVG (zum Drucken und für Dokumente), als DXF (für Laser, Fräse und andere CAD-Programme) oder als PDF (zum Drucken, Weitergeben und Aufbewahren): „Datei“ → „Exportieren …“, Format „Zeichnung als SVG“, „Zeichnung als DXF“ oder „Zeichnung als PDF“ (siehe „Zeichnung als PDF“).

**Was geht**
- Ansichten: Vorne, Hinten, Links, Rechts, Oben, Unten und Isometrisch. Die Normansichten legen sich selbst an die richtige Stelle, wahlweise im Erstwinkel (Europa) oder im Dritten Winkel (USA); sie lassen sich nur entlang ihrer Richtung verschieben. Die isometrische Ansicht steht frei auf dem Blatt.
- Werkzeug „Projizierte Ansicht“ (Taste P): Klick auf eine Ansicht, dann daneben. Rechts, links, oben und unten davon entsteht die passende Seitenansicht, schräg daneben eine Isometrie aus dieser Ecke. Mehrere hintereinander gehen auch; bis zum Übernehmen stehen sie als Rahmen da. Enter übernimmt alle in einem Schritt, Esc verwirft sie. Die neuen Ansichten übernehmen den Maßstab und folgen ihm, bis sie einen eigenen bekommen. Von einer Isometrie lässt sich nichts ableiten.
- Blatt von A4 bis A0, hoch oder quer, mit Rahmen, Schriftfeld und weiteren Angaben (siehe „Zeichnungsblatt“ unten). Jede Ansicht hat ihren eigenen Maßstab (1:1, 1:2, 1:5, 1:10, 1:20, 1:50, 1:100, 2:1, 5:1, 10:1). Beim Anlegen schlägt das Programm den größten Maßstab vor, bei dem die drei Hauptansichten aufs Blatt passen. Änderst du den Maßstab einer Ansicht, ändern sich die davon abgeleiteten Ansichten mit, solange sie denselben Maßstab haben. Schnitte haben immer den Maßstab ihrer Ausgangsansicht.
- Die Ansichten zeigen nur Körper, die im Baum eingeblendet sind (wie Fusion). Ein Klick auf ein Auge rechnet sie neu; auch das Vorschaubild im Fenster „Projekte“ und der Export (PDF, DXF, SVG) lassen ausgeblendete Körper weg. Maße und Positionsnummern an einem ausgeblendeten Körper ruhen: Sie sind nicht zu sehen und gelten nicht als verloren; eingeblendet sind sie wieder da. Erst ein gelöschter Körper macht sie rot. Auch die Stückliste zählt nur eingeblendete Körper; fehlen welche, steht unter der Zeichnung und im Fenster „Blattangaben“ ein Hinweis (nicht auf dem Blatt selbst).
- Sichtbare Kanten sind durchgezogen, verdeckte gestrichelt. Das Zeigen der verdeckten Kanten lässt sich je Ansicht ausschalten (Vorgabe: an für die Normansichten, aus für Isometrisch).
- Kreise bleiben Kreise, Bögen bleiben Bögen, Freiformlinien bleiben glatte Kurven; es werden keine Streckenzüge daraus. Nur die Umrisse von Ringen (Torus) und Freiformflächen sind angenähert (auf 0,0001 mm genau).
- Im Fenster: Umschalter zwischen 3D-Modell und Zeichnung (im Werkzeugfeld oben), Zoomen mit dem Mausrad, Verschieben mit der mittleren Maustaste, Ansichten anklicken und ziehen. Im Browser stehen die Zeichnungen mit ihren Ansichten. Die Berechnung läuft im Hintergrund mit Fortschrittsbalken; scheitert eine Ansicht, steht der Grund an ihr, und die Zeichnung bleibt erhalten.
- Schnittansichten (Vollschnitt mit Schraffur, Schnittlinie mit Pfeilen und Buchstaben) legt man mit dem Werkzeug „Schnitt“ an, siehe „Schnittansichten“ weiter unten.
- Gespeichert wird nur die Beschreibung (Blatt, Ansichten, Maßstab, Lage), nicht die berechneten Linien. Ein Dokument mit Zeichnung bekommt das Dateiformat 4 (mit Maßen oder Mittellinien das Dateiformat 5, mit Blattangaben das Dateiformat 6, mit Stückliste oder Positionsnummern das Dateiformat 7, mit Schnittansichten das Dateiformat 8, mit Mittelpunktmarken, freien Texten oder projizierten Isometrien das Dateiformat 54, siehe „Zeichnungsblatt“, „Stückliste und Positionsnummern“ und „Schnittansichten“); ältere Programmversionen melden dann „zu neu“. Dokumente ohne Zeichnung bleiben unverändert.

**Grenzen**
- Nicht dabei: Halbschnitt, Teilschnitt, Stufen- und Winkelschnitt, Detailansichten und das Einlesen von SVG oder DXF. Vollschnitte gibt es, siehe „Schnittansichten“. Es gibt nur die sechs Normansichten und die acht Isometrien aus den Ecken. Maße und Mittellinien stehen im nächsten Abschnitt.
- Netz-Körper (eingelesene Netze) werden nicht gezeichnet; das Programm nennt sie mit Namen.
- Glatte Übergänge, etwa zwischen einer Rundung und der Fläche daneben, werden nicht als Linie gezeichnet. Der Umriss der Rundung selbst schon.
- Kann das Programm bei einer Linie nicht sicher sagen, ob sie sichtbar oder verdeckt ist, steht an der Ansicht eine Meldung statt einer Zeichnung; es wird nichts geraten. Bei sehr vielen Flächen meldet es „zu aufwendig“ (höchstens 20 000 Linien je Ansicht).
- An runden Teilen kann eine sehr knapp angeschnittene Abflachung oder Bohrung eine Doppellinie ergeben; auf Papier fällt das nicht auf, in einer DXF-Datei liegen dann zwei Linien übereinander.
- Freiformflächen: Ein sehr kleiner, in sich geschlossener Umriss (kleiner als ein Bruchteil der Körpergröße) kann fehlen, ohne dass es gemeldet wird. Eine Freiform mit einem Pol (die Wand läuft in einer Spitze auf der Achse zusammen) wird in Seitenansichten abgelehnt. Ein ausgezogenes Spline-Profil, das man genau von der Seite sieht, kann eine Linie doppelt zeichnen. Bei einem schräg liegenden Ring, den man fast genau von der Seite seiner Ringebene sieht, meldet das Programm „Umriss zu stark gekrümmt“.
- In Inkscape ist das Öffnen noch nicht von Hand geprüft (siehe „Handtest“ in den offenen Punkten). Beim Bauen prüft das Programm seine Dateien nur mit eigenen Lesern. In einem anderen CAD-Programm haben SVG-Dateien und DXF-Dateien mit Linien, Kreisen, Bögen und Ellipsen gut funktioniert. Geschlossene Freiformkurven zeigt es an, erkennt sie aber nicht als Fläche; das betrifft nur das Weiterverarbeiten dort, nicht das Ansehen oder Schneiden. Die neu erzeugten DXF-Proben Freiform, Zylinder, Torus und Rundung wurden dort erneut geprüft und lassen sich richtig einfügen; die übrigen Proben wurden nach den letzten Korrekturen nicht einzeln neu geprüft. In der DXF-Datei stehen die Ansichten als Blöcke; falls ein Programm sie nicht anzeigt, hilft es, die Blöcke aufzulösen.
- Das Schreiben der Datei lässt sich abbrechen; die alte Datei bleibt dann unverändert. Unter Windows reservierte Dateinamen (zum Beispiel „CON“) werden im Namensvorschlag nicht abgefangen.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 11 – Zeichnungen (Ansichten)“.

## Zeichnungsblatt

Jede Zeichnung bekommt ein vollständiges Blatt, wie man es von technischen Zeichnungen kennt. Das Programm legt alles selbst an; du musst nur noch eintragen, was nur du weißt.

**Was auf dem Blatt steht**
- Ein Rahmen mit breitem Heftrand links (20 mm auf A3) und schmalem Rand sonst (10 mm), Markierungen in der Mitte jeder Kante und ein Raster aus Zahlen und Buchstaben am Rand, damit man sich auf dem Blatt verständigen kann („Feld C 4“).
- Unten rechts das Schriftfeld: Zeichnungsnummer, Titel, Eigentümer, Ersteller, Datum, Werkstoff, Maßstab, Format, Blatt „1 von 3“ und das Zeichen für die Projektionsmethode (Erstwinkel oder Dritter Winkel).
- Oben rechts eine Tabelle für Änderungen (die drei neuesten sind zu sehen, im Fenster stehen alle; neue Ansichten lassen dafür immer Platz, auch wenn noch keine Änderung eingetragen ist) und ein Feld mit Hinweisen, zum Beispiel zu Toleranzen und Oberflächen. Im Querformat steht es links neben dem Schriftfeld, im Hochformat darüber.
- Neue Ansichten legen sich in den freien Bereich des Blatts und nicht auf Schriftfeld oder Tabelle. Eine neue Zeichnung zeigt zuerst nur die Grundansicht, mitten im freien Bereich; kommt die nächste Ansicht dazu, rückt sie ein Stück, damit alle drei Hauptansichten zusammen mittig stehen. Hast du sie vorher selbst verschoben, bleibt sie, wo du sie hingelegt hast. Die isometrische Ansicht kommt in die freie Ecke neben den drei Hauptansichten; ist dort zu wenig Platz, wird sie eine Maßstabsstufe kleiner gezeichnet als die Hauptansichten (zum Beispiel 1:2 statt 1:1).

**Gleiches Aussehen auf jeder Papiergröße:** Das Blatt ist für A3 gemacht. Auf den anderen Größen wird alles im selben Verhältnis kleiner oder größer, so als würde man ein A3-Blatt verkleinert auf A4 oder vergrößert auf A0 drucken: Ränder, Raster, Schriftfeld, Tabellen, Schrift und Linien. Die Maße oben (20 mm, 10 mm …) gelten also für A3. Auf A4 ist das Schriftfeld deshalb nur etwa 13 cm breit und die Schrift recht klein (Inhalte gut 2,5 mm, Feldnamen etwa 1,6 mm). Linien werden dabei nie dünner als 0,18 mm. Üblich ist sonst ein gleich großes Schriftfeld auf allen Größen; hier wurde bewusst anders entschieden, damit eine A4-Zeichnung nicht vom Schriftfeld erdrückt wird.

**Was automatisch ausgefüllt wird:** Zeichnungsnummer (Dokumentname und laufende Nummer), Titel (Name der Zeichnung), Datum von heute, Ersteller (der Name für Zeichnungen aus „Datei → Einstellungen …“, ab Werk leer), Blattnummer und Blattzahl, Format, Maßstab (der Maßstab der ersten Ansicht, also der Grundansicht), Dokumentart „Fertigungszeichnung“, Status „in Arbeit“, die Buchstaben der Änderungen und drei übliche Hinweiszeilen.

**Blattangaben ändern:** Knopf „Blattangaben“ am Ende der ersten Zeile im Werkzeugfeld der Zeichnung, oder Menü „Zeichnung“ → „Blattangaben …“. Im Fenster gibt es vier Abschnitte: „Projekt“ (gilt für alle Blätter), „Dieses Blatt“, „Änderungen“ und „Stückliste“ (siehe den nächsten Abschnitt). Ein leeres Feld bleibt automatisch und zeigt grau, was das Programm einträgt. Schreibst du etwas hinein, gilt dein Text; „Zurücksetzen“ stellt den automatischen Wert wieder her. Mit „Übernehmen“ wird gespeichert, mit „Abbrechen“ oder dem Kreuz bleibt alles, wie es war. Ein Feld lässt sich nicht ganz leer erzwingen, weil „leer“ hier „automatisch“ bedeutet; wer ein Feld sichtbar leer haben will, trägt einen Strich „-“ ein.

**Grenzen der Felder:** Die meisten Felder nehmen 80 Zeichen, der Titel 60, eine Hinweiszeile 100, die Beschreibung einer Änderung 120. Es gibt höchstens 6 Hinweiszeilen und 23 Änderungen (Buchstaben A bis Z ohne I, O und Q). Ist ein Text für sein Feld zu lang, macht das Programm ihn zuerst kleiner und kürzt ihn danach mit „…“. Im Fenster steht dann eine Warnung beim Feld.

**Ausgeben:** Im Fenster „Exportieren“ gibt es den Schalter „Blattrahmen mit ausgeben“ (Vorgabe: an). Ist er aus, kommen nur Ansichten, Maße und Mittellinien heraus, ganz ohne Rahmen.

**Datei und alte Zeichnungen:** Eine Zeichnung mit Blattangaben macht das Dokument zum Dateiformat 6; ältere Programmversionen lehnen es dann ab. Das gilt für jede neu angelegte Zeichnung. Alte Dateien öffnen sich wie vorher und bleiben beim bloßen Ansehen unverändert; erst „Übernehmen“ im Fenster speichert Angaben. Löscht man später die letzte Zeichnung, bleiben die Projektangaben im Dokument und das Format bleibt 6.

**Grenzen**
- Das Datum ist der Tag nach Weltzeit (UTC). Kurz nach Mitternacht kann es deshalb der Vortag sein; es lässt sich ändern.
- Wie breit ein Text auf dem Blatt wird, schätzt das Programm vorsichtig. Echte Schriften in anderen Programmen können etwas breiter laufen. Sehr breite Zeichen (zum Beispiel chinesische) werden unterschätzt. CAD-Programme schreiben Texte aus DXF-Dateien meist breiter; dort lässt das Programm deshalb mehr Luft, und ein langer Text kann in der DXF-Datei etwas kleiner oder früher gekürzt sein als im SVG.
- In DXF-Dateien sind nur Zeichen aus dem üblichen Zeichensatz erlaubt; sonst nennt das Programm das Feld und die Nummer des Zeichens (zum Beispiel „U+1F600“ für ein Gesicht) und bricht den DXF-Export ab. SVG nimmt alles. Das andere CAD-Programm zeigt Texte aus DXF-Dateien nicht an (bekannt von den Maßen).
- Auf A4 ist die Schrift im Schriftfeld klein (siehe oben); gedruckt ist sie lesbar, liegt aber unter dem, was für technische Zeichnungen sonst üblich ist.
- Zentriermarken und Raster folgen den Entwurfswerten (Marken 0,5 mm stark und 5 mm in den Rahmen hinein); ein öffentlich zugänglicher Auszug der Norm nennt 0,7 mm und 10 mm. Die Normtexte sind kostenpflichtig und lagen nicht vor, die Zahlen sind deshalb nicht endgültig bestätigt.
- Das Projektionszeichen liegt in der DXF-Datei zusammen mit den Zentriermarken auf der Ebene „BLATT_MITTE“.
- Alte Zeichnungen können Ansichten haben, die nun mit Schriftfeld oder Tabelle zusammenstoßen; das Programm verschiebt sie nicht von selbst.
- Die isometrische Ansicht bleibt bei Teilen, die fast das ganze Blatt füllen, nicht immer im freien Bereich und kann dann die anderen Ansichten berühren.
- Auf sehr kleiner Darstellung (A0 in einem kleinen Fenster) sind die Blatttexte nie kleiner als ein Bildpunkt und deshalb nur ein Strich.
- Das Werkzeugfeld der Zeichnung ist durch den neuen Knopf breiter; in sehr kleinen Fenstern rollt es.
- Die Reihenfolge der Blätter ist die Reihenfolge, in der sie angelegt wurden (kein Umordnen).

Einzelheiten und die Handliste: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 3c-1 – Zeichnungsblatt“.

## Stückliste und Positionsnummern

Eine Zeichnung mit mehreren Teilen bekommt eine Stückliste, und an den Teilen in den Ansichten stehen Nummern, die zur Stückliste passen. Die Stückliste rechnet das Programm aus den Körpern des Projekts selbst; du trägst nur ein, was nur du weißt.

**Die Stückliste**
- Jeder Körper des Projekts ist eine Zeile. Körper mit gleichem Namen werden zu einer Zeile zusammengefasst; die Menge zählt, wie viele es sind. Unterdrückte Körper stehen nicht in der Liste. Die Spalten heißen „Pos.“, „Benennung“, „Menge“, „Werkstoff“ und „Bemerkung“. Die Benennung ist der Name des Körpers, der Werkstoff der Name des physischen Materials der Körper (bei verschiedenen Materialien alle, durch Komma getrennt; ohne Material „–“). Ist in den Projektangaben ein „Werkstoff“ von Hand eingetragen, gilt er für alle Zeilen. Die Bemerkung ist leer, bei Körpern aus einem Plug-in steht dort dessen Bemerkung.
- Auf dem Zeichnungsblatt steht die Tabelle direkt über dem Schriftfeld, die Kopfzeile unten, Position 1 gleich darüber und weiter nach oben. Es passen 10 Zeilen aufs Blatt; bei mehr Teilen zeigt das Blatt die ersten 10, und das Fenster sagt, dass die übrigen auf das Stücklistenblatt gehören. Der Platz für 10 Zeilen bleibt frei, solange die Stückliste auf dem Blatt eingeschaltet ist, auch wenn es erst drei Teile gibt. Neue Ansichten legen sich also nie darunter.
- Der Schalter „Stückliste auf diesem Blatt“ steht im Fenster „Blattangaben“. Eine neue Zeichnung hat ihn an, wenn das Projekt mehr als einen Körper hat, sonst aus. Das wird nur beim Anlegen so entschieden; kommen später Körper dazu oder fallen weg, bleibt der Schalter, wie er ist. Du kannst ihn jederzeit selbst umlegen. Alte Zeichnungen haben die Stückliste aus.

**Texte ändern:** Im Fenster „Blattangaben“ gibt es den Abschnitt „Stückliste“ mit einer Zeile je Teil. „Pos.“ ist nur zum Lesen; Benennung, Menge, Werkstoff und Bemerkung kannst du überschreiben. Ein leeres Feld bleibt automatisch und zeigt grau, was das Programm einträgt. Das Kreuz-Symbol am Ende einer Zeile (es erscheint nur, wenn die Zeile eigene Texte hat) stellt die ganze Zeile wieder auf automatisch. Die Texte gelten für das ganze Dokument, nicht nur für ein Blatt, und gehören zum Teil, nicht zur Zeilennummer: Benennst du Teile um oder löschst ein früheres Teil, bleibt ein eigener Text beim richtigen Teil. Benennung, Menge und Werkstoff haben höchstens 60 Zeichen, die Bemerkung 80. Ist ein Text für seine Spalte zu lang, macht das Programm ihn kleiner und kürzt ihn zuletzt mit „…“; unter der Zeile steht dann eine Warnung. Mehr als 1000 eigene Texte nimmt das Dokument nicht an. Wie beim übrigen Fenster gilt: Erst „Übernehmen“ speichert, „Abbrechen“ und das Kreuz verwerfen alles.

**Stücklistenblatt:** Der Knopf „Stücklistenblatt erzeugen“ im selben Abschnitt legt ein eigenes Blatt an, auf dem nur die Stückliste steht: Rahmen, Schriftfeld, eine große Tabelle (Kopfzeile oben, Positionen von oben nach unten). Das Papier wählst du dabei (Vorgabe A4 hoch). Es passen 44 Zeilen auf ein Blatt im Hochformat und 26 im Querformat, auf jedem Papier gleich viele. Sind es mehr Teile, entstehen von selbst Folgeblätter („Stückliste (2)“ und so weiter, insgesamt höchstens 200 Zeilen), und sie verschwinden von selbst, wenn die Teile weniger werden. Das Blatt zählt wie jedes andere bei „Blatt n von N“ mit. Gibt es das Stücklistenblatt schon, heißt der Knopf „Stücklistenblatt öffnen“. Stücklistenblätter lassen sich nicht umbenennen, und Folgeblätter nicht einzeln löschen. Löscht man das erste Blatt, fragt das Programm („Stückliste mit 2 Blättern löschen?“), und alle Blätter verschwinden zusammen. Auf dem Stücklistenblatt gibt es keine Ansichten, keine Maße und keine Positionsnummern; die freie Fläche ist nur die Tabelle.

**Positionsnummern setzen:** Das Werkzeug „Position“ steht im Werkzeugfeld der Zeichnung in der zweiten Zeile, gleich hinter dem Auswahlfeld für die Maße. Du klickst auf eine Linie eines Teils in einer Ansicht (sichtbare oder verdeckte Kante, Umriss, Bogen). Dort endet die Hinweislinie mit einem kleinen Punkt; der Kreis mit der Nummer sitzt ein Stück schräg oberhalb und lässt sich mit der Maus ziehen, die Hinweislinie bleibt am Teil. Auch ohne Werkzeug lässt sich ein Kreis anklicken und ziehen. Ein angeklickter Kreis ist gewählt; die Taste Entf löscht ihn (nicht, solange du in ein Textfeld tippst), Esc hebt die Wahl auf oder beendet das Werkzeug. Die Werkzeuge „Maß“ und „Position“ schließen sich gegenseitig aus. Ein Teil darf mehrere Kreise haben, zum Beispiel einen je Ansicht; höchstens 200 je Zeichnung. Im Browser links steht unter der Zeichnung der Abschnitt „Positionen“ mit allen Kreisen je Ansicht (auswählen, mit der rechten Maustaste löschen).

**Wie die Nummer zum Teil kommt:** Die Nummer im Kreis ist die Position der Zeile in der Stückliste; du kannst sie nicht von Hand ändern, sie folgt der Liste. Kreise von Teilen mit gleichem Namen zeigen dieselbe Nummer. Der Kreis hängt am Teil, nicht an einer einzelnen Kante und nicht an einer Nummer. Verschiebst du das Teil, rundest oder fasst es ab, oder benennst du es um, bleibt der Kreis daran, und die Nummer richtet sich nach der Stückliste. Der Kreis sitzt dabei immer an der gleichen Stelle der Ansicht (bezogen auf deren Größe); er wandert nicht mit einzelnen Kanten, wenn sich das Modell ändert. Bei einer Booleschen Operation gehört das Ergebnis zum Ziel-Körper: Kreise am Ziel bleiben, Kreise am Werkzeug-Körper, der im Ergebnis aufgeht, sind danach verloren.

**Verlorene Positionsnummern:** Gibt es das Teil nicht mehr (gelöscht, unterdrückt oder in eine andere Form eingegangen), bleibt der Kreis sichtbar, wird rot und zeigt „?“. Im Hinweisfeld steht, wie viele Kreise verloren sind. Solange es einen verlorenen Kreis gibt, schreibt das Programm die Zeichnung nicht in eine Datei; die Meldung nennt die Ansicht. Man löscht den Kreis und setzt ihn bei Bedarf neu.

**Ausgeben:** Die Kreise gehören zu den Ansichten und kommen immer in die SVG- und DXF-Datei. Die Tabelle auf dem Zeichnungsblatt gehört zum Blattrahmen (Schalter „Blattrahmen mit ausgeben“ im Export-Fenster); ohne Rahmen fehlt sie dort. Ein Stücklistenblatt ist die Tabelle selbst: ohne Rahmen kommt nur die Tabelle heraus (in der SVG-Datei in derselben Gruppe „Blattrahmen“, in der DXF-Datei auf der Ebene „BLATT“), mit Rahmen die ganze Seite. Im Export-Fenster wählt man jedes Stücklistenblatt wie jede andere Zeichnung einzeln. In DXF-Dateien liegen die Kreise auf den Ebenen „POSITIONEN“ und „POSITIONEN_LINIE“, die Tabelle auf den Blattebenen. Wie bei den Blattangaben gilt für DXF: Ein Zeichen außerhalb des üblichen Zeichensatzes in einer Zelle wird mit Zeile und Spalte gemeldet, und ein Text über 255 Zeichen sperrt den DXF-Export.

**Datei und alte Zeichnungen:** Eigene Texte der Stückliste, ein Stücklistenblatt, der eingeschaltete Schalter und Positionsnummern machen das Dokument zum Dateiformat 7; ältere Programmversionen lehnen es mit einer Meldung ab. Ohne diese Daten bleibt die Datei im bisherigen Format, Byte für Byte, und Öffnen oder Ansehen ändert nichts. Das Öffnen gleicht die Stücklistenblätter nicht mit den Körpern ab; erst die nächste Änderung am Modell tut das.

**Grenzen**
- Netz-Körper (eingelesene Netze) stehen nicht in der Stückliste und bekommen keinen Kreis, weil sie in Zeichnungen nicht erscheinen.
- Gleich heißt hier: gleicher Name. Zwei gleich benannte Körper mit verschiedener Form bleiben eine Zeile; wer sie trennen will, benennt sie verschieden.
- Das Ergebnis einer Booleschen Operation behält den Namen der Operation („Vereinigung 1“), nicht den des Ziel-Körpers („Platte“). Ein eigener Text, den du bei „Platte“ eingetragen hattest, bleibt an der Zeile, die jetzt „Vereinigung 1“ heißt.
- Höchstens 10 Zeilen auf dem Zeichnungsblatt, 200 Zeilen auf den Stücklistenblättern, 200 Kreise je Zeichnung.
- Die Kreise sitzen an einer festen Stelle der Ansicht. Ändert sich ein Teil stark, kann der Punkt der Hinweislinie neben der Linie liegen, die du angeklickt hattest; er bleibt aber beim richtigen Teil. Während sich eine Ansicht neu rechnet, verschwinden die Kreise kurz und erscheinen dann wieder.
- In der isometrischen Ansicht lassen sich Positionsnummern setzen; ihre Lage ist dort, wie die ganze Isometrie, nur bestmöglich.
- Die Maße der Tabelle (Zeilenhöhe 7 mm, Schrift 3,5 mm, Spalten 12 / 78 / 15 / 45 / 30 mm) und des Kreises (Durchmesser 8 mm, Zahl 3,5 mm, Kreislinie 0,35 mm, Hinweislinie 0,25 mm, Punkt 1 mm) sind auf A3 bezogen und wachsen oder schrumpfen mit dem Papier wie das übrige Blatt, Linien nie unter 0,18 mm. Sie folgen der Praxis und sind nicht aus der Norm belegt (die Normen waren nicht verfügbar). Wer die Norm prüft, sagt, was abweicht.
- Die Zahl im Kreis wird verkleinert, wenn sie nicht hineinpasst („200“ ist deutlich kleiner als „7“); in DXF mit dem Zuschlag für CAD-Schriften noch etwas mehr.
- Das andere CAD-Programm zeigt DXF-Texte nicht an (Tabelle und Zahlen sind dort nur als Linien zu sehen); LibreCAD oder QCAD zeigen sie.
- Die Folgeblätter übernehmen Papier und Ausrichtung des ersten Stücklistenblatts; ein eigenes Papier für ein Folgeblatt gibt es nicht. Eigene Blattangaben eines Folgeblatts (zum Beispiel ein eigener Titel bei „Stückliste (2)“) gehen verloren, wenn das Blatt verschwindet, weil es weniger Zeilen gibt; kommt es wieder, hat es neue, automatische Texte.
- In DXF-Dateien kann ein Tabellentext mit „…“ gekürzt sein, ohne dass das Fenster davor warnt (die Warnung richtet sich nach SVG). Eine sehr lange Benennung mit vielen Umlauten (etwa ab 30 Zeichen) sperrt den DXF-Export mit einer Meldung, die das Feld nennt; dann die Benennung kürzen.
- Ein Stücklistenblatt lässt sich in einem Dokument ohne feste Körper nicht ausgeben.
- Es gibt eine Stückliste je Dokument, nicht je Blatt. Zeilen von Hand umordnen und alle Kreise automatisch setzen lassen geht nicht.

Einzelheiten und die Handliste: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 3c-2 – Stückliste und Positionsnummern“.

## Maße und Mittellinien

In einer Zeichnung lassen sich Maße setzen und Mittellinien zeigen. Die Maße hängen am Körper: Ändert man den Körper, ändert sich das Maß mit. Alles kommt in die SVG- und DXF-Dateien.

**Was geht**
- Mittellinien: Bohrungen, Zylinder, Kugeln und Ringe bekommen strichpunktierte Mittellinien. In den Normansichten sind sie von Anfang an an, je Ansicht lassen sie sich ausschalten (im Feld „Ansicht“ rechts, wenn eine Ansicht gewählt ist). In der Isometrie gibt es keine Mittellinien; der Schalter ist dort gesperrt.
- Werkzeug „Mittelpunktmarke“ (Taste C): Ein Klick auf den Rand eines Kreises, einer Bohrung oder einer Rundung setzt ein Achsenkreuz in die Mitte. Am vollen Kreis ragt es 3 mm über den Rand, an Bögen ist es ein kleines Kreuz. Klick auf die Marke, dann ziehst du jedes Ende einzeln; Entf löscht sie. Sie folgt dem Kreis, wenn sich das Teil ändert, und ersetzt das automatische Kreuz an ihrer Stelle. An Ovalen und in der Isometrie geht sie nicht.
- Werkzeug „Text“ (Taste T): Zieh ein Feld auf oder klick auf zwei Ecken und schreib los. Höhe (1 bis 100 mm, Vorgabe 3,5) und Ausrichtung stehen im Fenster, der Text bricht an der Breite des Felds um. Ein Klick daneben übernimmt, Esc verwirft. Ein fertiger Text lässt sich ziehen, am rechten Rand breiter machen, mit einem Doppelklick ändern und mit Entf löschen. Er kommt mit in PDF, SVG und DXF (dort auf der eigenen Ebene TEXTE).
- Werkzeug „Verschieben“ (Taste M): Klick alles an, was wandern soll (Ansichten, Maße, Positionsnummern, Texte), oder zieh ein Fenster darum; es nimmt nur, was ganz darin liegt. Danach „Punkt zu Punkt“ oder Enter, Klick auf den Ausgangspunkt und auf den Zielpunkt. Alles zusammen ist ein Schritt für „Rückgängig“. Eine Ansicht nimmt ihre Maße, Marken und ausgerichteten Ansichten mit; ausgerichtete Ansichten gehen nur längs ihrer Achse.
- „Maße vorschlagen“: Ein Knopf setzt die wichtigsten Maße selbst: Breite, Höhe und Tiefe, Durchmesser und Radien sowie den Abstand der Bohrungsmitten von der Kante. Jedes Maß kommt nur einmal aufs Blatt, ein zweiter Druck setzt nichts doppelt. Danach lässt sich alles ändern.
- Werkzeug „Maß“: Man wählt die Art (waagerecht, senkrecht, schräg, Durchmesser, Radius, Winkel, Maßkette oder Bezugsmaße), klickt die Linien an und klickt dann dorthin, wo die Maßlinie stehen soll. Mit der Esc-Taste bricht man ab. Gesetzte Maße lassen sich anklicken und ziehen (bei einer Maßkette oder Bezugsmaßen wandert die ganze Gruppe mit); ein Doppelklick öffnet das Fenster „Maß bearbeiten“. Im Browser steht unter der Zeichnung der Abschnitt „Maße“.
- Wer eine Ansicht löscht, an der Maße hängen, wird vorher gefragt; die Frage nennt die Zahl der Maße.
- Toleranzen: plus/minus, oben und unten, Grenzmaße, und eine Passung (zum Beispiel H7) als Text hinter dem Wert. Dazu Nachkommastellen und ein eigener Text.
- Geht der Bezug eines Maßes verloren (zum Beispiel weil man die Kante gelöscht hat), bleibt das Maß erhalten und wird rot, mit dem Grund. Ein falscher Wert wird nie gezeigt. Solange ein rotes Maß da ist, schreibt das Programm die Zeichnung nicht in eine Datei; man löscht das rote Maß (und setzt es bei Bedarf neu) und exportiert dann. „Maße vorschlagen“ setzt neben einem roten Maß nicht dasselbe Maß noch einmal.

**Grenzen**
- Maße gibt es nur in den sechs Normansichten, nicht in der Isometrie. Steht eine Kante oder ein Kreis schräg zur Ansicht, lehnt das Programm das Maß ab, statt einen verzerrten Wert zu zeigen.
- Bemaßen lassen sich gerade Kanten, Kreise und Bögen, Zylinder, Kugeln und Eckpunkte. Ellipsen, Freiformkurven und ebene Flächen nicht.
- Der Vorschlag setzt nur Grundmaße, keine vollständige Fertigungsbemaßung.
- Passungen sind nur ein Text; es gibt keine Passungstabellen. In der DXF-Datei sind die Maße einfache Linien, Pfeile und Texte, keine echten CAD-Maße.
- Wie breit ein Text wird, schätzt das Programm nur. Mit einer anderen Schrift kann er etwas breiter ausfallen.
- Ob das andere CAD-Programm die Maßtexte und Pfeile der DXF-Dateien richtig anzeigt, ist noch nicht von Hand geprüft.
- Nicht dabei: andere Schriften, Fett, Kursiv, Unterstrichen und Listen in freien Texten. Schnitte, Schriftfeld, Stückliste und Positionsnummern gibt es inzwischen, siehe die Abschnitte davor und danach. Maße in Zeichnungen messen das Modell und rechnen nicht mit Parametern; Formeln gibt es nur im Modell und in den Maßen der Skizze (siehe „Parameter und Formeln“).

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 12 – Maße und Mittellinien“.

## Zeichnung als PDF

Eine Zeichnung lässt sich auch als PDF ausgeben, zum Drucken, Weitergeben und Aufbewahren: „Datei“ → „Exportieren …“, Format „Zeichnung als PDF“. Die PDF zeigt dasselbe wie die SVG-Datei: Ansichten, Maße, Mittellinien, Positionsnummern und, wenn gewünscht, Rahmen, Schriftfeld, Tabellen und Stückliste.

**Gewähltes Blatt oder alle Blätter:** Bei diesem Format erscheint im Fenster eine Wahl. „Gewähltes Blatt“ (Vorgabe) schreibt die Zeichnung, die oben ausgewählt ist, auf eine Seite. „Alle Blätter“ schreibt alle Zeichnungen des Dokuments in einer Datei, eine Seite je Blatt, in der Reihenfolge des Browsers; Stücklistenblätter und ihre Folgeblätter sind dabei. Dann ist die Auswahl der Zeichnung gesperrt, das Fenster nennt die Zahl der Blätter, und beim Rechnen steht „Blatt 2 von 5 wird berechnet …“. Der Dateiname ist der Name der Zeichnung, bei allen Blättern der Name des Dokuments; die Endung „.pdf“ ergänzt das Programm.

**Rahmen:** Der Schalter „Blattrahmen mit ausgeben“ gilt auch hier, für jede Seite. Ohne Rahmen fehlen Rahmen, Schriftfeld und Tabellen; ein Stücklistenblatt gibt dann nur seine Tabelle aus.

**Seitengröße:** Jede Seite hat genau die Größe ihres Blatts (A4 bis A0, hoch oder quer). Ein A2-Blatt kann man im PDF-Betrachter beim Drucken auf A4 verkleinern; alles wird im selben Verhältnis kleiner.

**Wenn etwas nicht ausgegeben werden kann:** Ein verlorenes Maß, eine verlorene Positionsnummer oder ein Zeichen, das die PDF nicht kennt, sperrt den Export, wie bei SVG und DXF. Bei „Alle Blätter“ nennt die Meldung das erste Blatt mit dem Problem. Das Programm lässt nie stillschweigend ein Blatt weg und schreibt nie eine halbe PDF. Eine vorhandene Zieldatei bleibt unverändert, wenn das Schreiben scheitert oder abgebrochen wird.

**Schrift:** Die PDF benutzt die Standardschrift Helvetica und bettet sie nicht ein. Jeder Betrachter nimmt dafür seine eigene, meist Arial oder eine ähnliche Schrift. Die Buchstaben können deshalb von Betrachter zu Betrachter ein wenig anders aussehen; die Breiten stimmen, die Texte bleiben in ihren Zellen. Erlaubt ist der westeuropäische Zeichensatz mit Umlauten, ß, Ø, °, ±, µ, €, typografischen Anführungszeichen und Gedankenstrich. Das Minuszeichen „−“ (zum Beispiel in „−0,1“) schreibt die PDF als gewöhnlichen Strich „-“. Ein Gesichtszeichen (Emoji), chinesische oder kyrillische Buchstaben kann die PDF nicht ausgeben; dann bricht das Programm ab und nennt das Zeichen und das Feld, in dem es steht.

**Dokumenteigenschaften:** Titel ist der Name der Zeichnung (bei allen Blättern der des Dokuments), Programm „PlanoraCAD“, Datum das Ausgabedatum des Blatts oder, wenn keines gültig ist, das heutige Datum (nach Weltzeit). Einen Ersteller trägt die PDF nur ein, wenn du ihn in den Projektangaben selbst eingegeben hast, nie den Namen für Zeichnungen aus den Einstellungen.

**Grenzen**
- Die Schrift ist nicht eingebettet (siehe oben). Der Zeichensatz ist auf westeuropäische Zeichen begrenzt.
- Sehr breite Zeichen (zum Beispiel „@“, „—“, „…“ oder lange Folgen von „W“) werden in einer Zelle von Schriftfeld, Stückliste oder Positionskreis waagerecht gestaucht, wenn sie sonst über die Zelle hinausragen. Der Text bleibt derselbe.
- Höchstens 200 Seiten je PDF und höchstens 14 400 Punkt (etwa 5 m) je Seitenkante; mit A4 bis A0 ist die zweite Grenze nicht erreichbar.
- Die Dateien sind nicht komprimiert und deshalb größer als nötig (eine A0-Seite mit 12 Stücklistenzeilen etwa 23 KB, sechs gemischte Seiten etwa 100 KB).
- „Alle Blätter“ rechnet jedes Blatt von Grund auf neu, auch wenn mehrere Blätter dieselben Körper zeigen. Bei vielen Blättern dauert das entsprechend lange.
- Linienenden und -ecken sind wie in der SVG-Datei; nur sehr spitze Ecken unter etwa 29° innerhalb eines Linienzugs können in der PDF etwas anders abgeschnitten sein.
- Nicht dabei: eingebettete Schriften, Lesezeichen, Verknüpfungen, Formularfelder, PDF/A, Verschlüsselung, Farben (alles schwarz, verlorene Maße rot) und Drucken aus dem Programm. Die PDF öffnest und druckst du im Betrachter deiner Wahl.

Einzelheiten und die Handliste: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 3c-3 – PDF-Ausgabe“.

## Schnittansichten

Ein Teil mit Bohrungen, Taschen oder einem Hohlraum zeigt in den normalen Ansichten nur gestrichelte Linien für das, was innen liegt. Eine Schnittansicht schneidet das Teil an einer Ebene auf und zeigt die Schnittfläche schraffiert. Löcher und Hohlräume bleiben frei, alles dahinter ist als ganz normale Kante zu sehen. Es gibt den Vollschnitt: Die Ebene geht durch das ganze Teil.

**Schnitt anlegen:** In der Zeichnung auf „Schnitt“ klicken (im Werkzeugfeld der Zeichnung), dann in einer geraden Ansicht (zum Beispiel „Vorne“) zwei Punkte anklicken. Die Linie rastet waagerecht oder senkrecht ein und rastet auf Mittelpunkte von Kreisen, auf Endpunkte von Linien und auf die Mitte des Teils ein, wenn man in deren Nähe klickt. Schon vor dem zweiten Klick zeigt eine Vorschau die Linie mit den Pfeilen. Esc bricht ab. Die Pfeile zeigen in Blickrichtung, und dorthin legt das Programm die neue Schnittansicht, hinter Ansichten, die dort schon liegen. Käme sie so samt Titel auf Schriftfeld, Änderungstabelle, Hinweisfeld oder Stückliste oder an den Rahmen (mindestens 5 mm Abstand), legt das Programm sie auf die andere Seite der Ausgangsansicht; ist es eng, rücken die Ansichten dafür auch auf 10 statt 20 mm zusammen. Reicht das nicht, schiebt es die Ausgangsansicht samt ihren Ansichten ein Stück zur Seite, so dass alles Platz hat (ein Schritt; „Rückgängig“ nimmt beides zurück). Ist das Blatt so voll, dass der Schnitt nirgends ganz Platz hat, liegt er dort, wo er am wenigsten verdeckt; dann hilft ein kleinerer Maßstab oder ein größeres Blatt. In der Ausgangsansicht steht die Schnittlinie (Strich-Punkt, an den Enden dick, mit Pfeilen und dem Buchstaben), unter der Schnittansicht steht ihr Titel, zum Beispiel „A–A (1:2)“. Die Buchstaben vergibt das Programm der Reihe nach (A, B, C …; I, O und Q werden übersprungen). Frei gewordene Buchstaben werden wieder benutzt. Höchstens 12 Schnitte je Blatt.

**Schnitt ändern:** Wählt man die Schnittansicht an, stehen im Ansichtsfeld „Schnittposition (mm)“ zum Eintippen, „Blickrichtung umdrehen“, der Schalter „Schraffur“ und „Schraffurabstand (mm)“. Der Maßstab ist gesperrt, weil er dem der Ausgangsansicht folgt. Ändert man den Maßstab der Ausgangsansicht, ziehen ihre Schnittansichten mit. Einen Winkel für die Schraffur gibt es nicht; das Programm wählt ihn selbst (siehe unten).

**Wenn sich das Modell ändert:** Schnittlinie und Schnittansicht rechnen sich mit neu. Liegt die Ebene danach neben dem Teil, steht an der Ansicht „Die Schnittebene trifft den Körper nicht.“, und die Ausgabe ist gesperrt, bis man die Ebene zurückschiebt oder den Schnitt löscht. Liegt die Ebene genau auf einer Fläche oder Kante, schiebt das Programm sie um 0,001 mm und schreibt das ins Ansichtsfeld. Kann ein Körper gar nicht geschnitten werden, steht „Bei „…“ lässt sich der Schnitt nicht berechnen.“; auch dann wird nichts Falsches gezeigt, und die Ausgabe bleibt gesperrt.

**Löschen:** Löscht man die Schnittansicht, verschwindet auch die Schnittlinie in der Ausgangsansicht, und umgekehrt. Vorher fragt das Programm nach; die Rückfrage nennt auch Maße, die mit verschwinden.

**Schraffur:** dünne Linien im Winkel von 45 Grad. Bei mehreren Körpern in einer Ansicht wechselt der Winkel (45 und 135 Grad), damit man benachbarte Teile auseinanderhält; sie bleiben auch dann getrennt, wenn sie sich berühren. Der Abstand ist auf einem A3-Blatt 3 mm und wächst oder schrumpft mit dem Blatt wie das Schriftfeld; der Maßstab ändert ihn nicht. Auf A4 sind es also etwa 2,1 mm. Ein Abstand, der auf dem Blatt unter 0,5 mm käme, wird abgelehnt; wechselt man zu einem Blatt, auf dem das passieren würde, lehnt das Programm den Wechsel mit einer Meldung ab. Wird die Schraffur zu fein (mehr als 20 000 Striche in einer Ansicht), steht „Die Schraffur von „Schnitt A–A“ ist zu fein.“ und die Ausgabe ist gesperrt.

**Maße und Positionsnummern:** In einer Schnittansicht lassen sich Maße setzen und Positionsnummern anlegen wie in jeder Ansicht; „Maße vorschlagen“ arbeitet mit. Der Vorschlag setzt kein Maß, das eine andere Ansicht der Zeichnung schon trägt (zum Beispiel die Gesamtbreite). Ein Maß an einer Schnittkante hängt an der Reihenfolge der Körper: Löscht man einen früheren Körper, wird so ein Maß rot, und die Ausgabe ist gesperrt, bis man es neu setzt. Ein falscher Wert wird nie gezeigt.

**Ausgabe:** SVG, DXF und PDF zeigen dasselbe. Die Schraffur besteht aus einzelnen Linien, nicht aus einem Füllmuster. In der DXF-Datei liegt sie auf der Ebene „SCHRAFFUR“, die Schnittlinie auf „SCHNITTLINIE“ (dünn) und „SCHNITTLINIE_DICK“ (die Enden). Maße in Schnittansichten stehen mit einer Nachkommastelle („8,0“).

**Datei und alte Zeichnungen:** Erst eine Zeichnung mit Schnittansicht macht das Dokument zum Dateiformat 8; ältere Programmversionen melden dann „zu neu“. Ohne Schnitte bleibt die Datei im bisherigen Format, Byte für Byte. Die Schraffur wird nicht gespeichert, sie wird bei jedem Blatt neu gerechnet.

**Grenzen**
- Nicht dabei: Halbschnitt, Teilschnitt (Ausbruch), Stufenschnitt und Winkelschnitt (schräge Ebene), Detailansichten. Die Ebene liegt immer parallel zu einer Hauptebene (Vorne, Oben, Links …), und der Schnitt geht nur aus einer geraden Ansicht, nicht aus einer Schnittansicht und nicht aus der Isometrie.
- Netz-Körper (eingelesene Netze) werden nicht geschnitten und nicht gezeichnet; das Programm nennt sie mit Namen.
- Rippen, Wellen und ähnliche Teile, die nach Norm nicht schraffiert werden sollten, werden trotzdem schraffiert. Es gibt keine Schraffur nach Werkstoff.
- Schnittlinie, Schraffur und Beschriftung folgen gängiger Praxis. Die Normen (ISO 128-40, -44, -50 und DIN 6) liegen nicht vor; die Werte sind nicht an der Norm geprüft.
- Eine Positionsnummer in einer Schnittansicht behält ihre Nummer, auch wenn ihr Teil durch eine verschobene Ebene gar nicht mehr im Schnitt vorkommt; der Kreis zeigt dann ins Leere, und die Ausgabe läuft trotzdem.
- Ein Schnitt genau durch die Mitte einer Bohrung oder daneben gelingt. Liegt die Ebene nur einen winzigen Hauch (unter einem Tausendstel Millimeter) neben der Mitte, schiebt das Programm sie um 0,001 mm weiter und schreibt das ins Ansichtsfeld; auf der Zeichnung sieht man davon nichts. (Früher scheiterten solche Schnitte bei manchen Bohrungen; das ist behoben.)
- Bohrungen mit gerundeter Kante lassen sich noch nicht der Länge nach schneiden: Geht die Ebene durch die Rundung, steht „Bei „…“ lässt sich der Schnitt nicht berechnen.“ Ein Schnitt quer dazu (zum Beispiel waagerecht durch die Bohrung) geht.
- Streift die Ebene einen großen runden Körper nur um wenige Tausendstel Millimeter, kann die Meldung „… lässt sich nicht sicher sagen, ob die Linie verdeckt ist“ kommen; dann die Ebene ein Stück verschieben.
- In allen diesen Fällen gilt: Es wird nie etwas Falsches gezeichnet, ein Teil verschwindet nie stillschweigend aus dem Schnitt, und die Ausgabe bleibt gesperrt, bis der Schnitt geht.
- Bei extrem großen Kreisen oder extrem welligen Kanten zeichnet das Programm die Kante der Schnittfläche etwas gröber als sonst. Das tritt in der Praxis nicht auf.
- Die Schnittbuchstaben haben die Höhe des Maßtexts (3,5 mm) auf jedem Blatt; auf A0 wirken sie neben dem größeren Titel klein.
- Der Knopf „Blattangaben“ im Werkzeugfeld der Zeichnung zeigt jetzt nur sein Symbol (der Name steht im Hinweis beim Darüberfahren und im Menü „Zeichnung“), damit „Schnitt“ bei 1100 × 700 noch in die Zeile passt.
- Ob Inkscape, ein anderes CAD-Programm (DXF) und zwei PDF-Betrachter die Proben richtig zeigen, ist noch nicht von Hand geprüft.

Einzelheiten und die Handliste: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 3d – Schnittansichten“.

## Zebra-Analyse

Die Zebra-Analyse (Menü „Prüfen“ → „Zebra-Analyse …“) legt schwarz-weiße Streifen über die Körper, als spiegelten sie ein gestreiftes Fenster. Du erkennst daran, wie glatt die Flächen ineinander übergehen:

- **Knick:** Die Streifen springen an der Kante zur Seite.
- **Tangential:** Die Streifen treffen sich an der Kante ohne Sprung, laufen aber mit einem Knick weiter.
- **Krümmungsstetig:** Die Streifen laufen ohne Sprung und ohne Knick durch.

Im Fenster wählst du die Körper (in der Liste oder in der Ansicht), die Richtung der Streifen (senkrecht oder waagerecht), die Wiederholungen (1 bis 100, vorgegeben 20) und die Deckkraft (0 bis 100 %). „Streifen fixieren“ merkt sich die Blickrichtung, damit die Streifen beim Drehen der Ansicht stehen bleiben. „Hohe Qualität“ rechnet jeden Bildpunkt mehrfach und glättet die Ränder der Streifen. Die Ansicht zeigt jede Änderung sofort; „Abbrechen“ lässt alles beim Alten.

Jede Analyse steht im Modellbrowser im Ordner „Analyse“ als „Zebra1 …“. Du kannst sie ein- und ausblenden (Auge), umbenennen, bearbeiten und löschen, jeweils mit einem Schritt für Rückgängig. Sind mehrere sichtbar und decken sie denselben Körper, gilt die zuletzt angelegte. Der Befehl hat keine Standardtaste; in den Einstellungen kannst du ihm eine geben. In Zeichnungen, Exporten und Vorschaubildern erscheinen keine Streifen. Dateien, die nur Zebra-Analysen enthalten, haben das Dateiformat 30. Sind Krümmungskarten oder Minimalradius-Analysen dabei, auch zusammen mit Zebra, ist es das Format 31. Kommt eine Entformschräge oder Zugänglichkeit dazu, ist es das Format 32. Ältere Programmversionen können solche Dateien nicht öffnen, ältere Dateien lädt das Programm unverändert.

Die Streifen folgen der echten Fläche, auch bei Freiformflächen, und nicht den Dreiecken, mit denen das Programm den Körper zeichnet. Dadurch entstehen keine falschen Wellen. Bei sehr aufwendigen oder sehr schmalen Freiformflächen rechnet das Programm mit dem Netz; das steht dann im Protokoll. Netzkörper haben keine echte Fläche; dort folgen die Streifen dem Netz. An Polen und Spitzen, zum Beispiel am Pol einer Kugel oder an der Spitze eines Kegels, rechnet das Programm die Normale aus der Umgebung des Punkts; dort bleibt keine graue Stelle. Auch dort, wo die Spiegelung genau nach oben zeigt, laufen die Streifen ohne Lücke durch.

Ältere Grafikkarten: Kann die Grafikkarte die genaue Rechnung nicht, zeigt das Programm einen Hinweis und rechnet mit dem Netz. Die Streifen sind dann an gekrümmten Flächen etwas weniger genau; die Normale kommt dabei an den Ecken des Netzes aus der echten Fläche, auch an Polen. Es werden höchstens 32 Flächenanalysen (Zebra, Krümmungskarte, Minimalradius, Entformschräge und Zugänglichkeit gemeinsam) zugleich gezeichnet; die ältesten zeigen dann ihre Körper normal. Ist eine Analyse für die Grafikkarte zu groß, lädt das Programm so viele Körper hoch, wie hineinpassen; die übrigen erscheinen normal gezeichnet, nie unsichtbar. Das Fenster und das Protokoll nennen den Grund. Freiformflächen mit sehr hohem Grad oder sehr vielen Steuerpunkten rechnen, wo die Grafikkarte es zulässt, mit der echten Fläche; darüber fallen sie auf das Netz zurück, und das Protokoll sagt es. Die Analyse bereitet das Programm bei jedem Start im Hintergrund vor; merklich dauert das nur beim ersten Start nach einer Grafiktreiber-Aktualisierung. Bis dahin steht „Analyse wird vorbereitet …“ in der Statuszeile und im Analysefenster, und die Körper werden normal gezeichnet. Kann die Grafikkarte die Analyse gar nicht darstellen, steht dort „Analyse auf dieser Grafikkarte nicht verfügbar“.

Öffnest du eine ältere Zebra-Analyse zum Bearbeiten, zeigt die Vorschau ihre Streifen auch dann, wenn eine neuere sichtbare Analyse denselben Körper deckt; nach dem Schließen gilt wieder die zuletzt angelegte. Verschwindet die Analyse, die du gerade bearbeitest, zum Beispiel durch Rückgängig im Hauptfenster, bleibt das Fenster offen und weist darauf hin; „OK“ legt dann eine neue Analyse an. Das gilt für alle Analysefenster. Die sieben Prüfbefehle für Flächen (Zebra, Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit, Isokurven und Krümmungskamm) haben im Menü „Prüfen“ je ein eigenes Symbol, dasselbe wie im Browser.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Zebra (10e)“.

## Krümmungskarte

Die Krümmungskarte (Menü „Prüfen“ → „Krümmungskarte …“) färbt die Körper nach der Wölbung ihrer Flächen. So siehst du, wo ein Körper flach ist, wo er rund ist und wo er sich wie ein Sattel nach zwei Seiten verschieden krümmt.

Bei der Art „Gauß“ bedeuten die Farben:

- **Grün:** Die Fläche ist flach oder nur in eine Richtung gebogen, zum Beispiel eine Ebene, ein Zylinder, eine Bohrung oder ein Kegel.
- **Gelb bis Rot:** Die Fläche ist in beide Richtungen gleich herum gewölbt, also wie eine Kuppel oder eine Mulde. Eine Kugel von außen und von innen sieht gleich aus. Rot ist stärker gewölbt.
- **Blau bis Violett:** Die Fläche ist sattelförmig: In einer Richtung wölbt sie sich nach außen, in der anderen nach innen.

Bei „Hauptkrümmung Minimum“ und „Hauptkrümmung Maximum“ gibt es nur Grün, Gelb und Rot: je stärker die Fläche gebogen ist, desto roter, bis zur eingestellten Grenze.

- **Grau:** Hier gibt es keinen sinnvollen Wert, zum Beispiel an der Spitze eines Kegels.

Im Fenster wählst du die Körper (in der Liste oder in der Ansicht) und die „Art“: „Gauß“, „Hauptkrümmung Minimum“ oder „Hauptkrümmung Maximum“. Die Hauptkrümmungen sind die schwächste und die stärkste Krümmung an einer Stelle. Die „Darstellung“ ist „Glatt“ (ein weicher Farbverlauf) oder „Bänder“ (sieben Farbstufen mit harten Kanten). Bei „Gauß“ stellst du mit der „Skala“ (0 bis 100, vorgegeben 50) ein, wie schnell die Farben sich ändern; bei den Hauptkrümmungen steht stattdessen ein Grenzwert („Höchstgrenze“ bei „Hauptkrümmung Minimum“, „Mindestgrenze“ bei „Hauptkrümmung Maximum“), ab dem die Farbe volles Rot erreicht (vorgegeben je 0,1 1/mm; im Zoll-Modus 1/in). Dazu kommen die Deckkraft (vorgegeben 100 %) und „Hohe Qualität“ (vorgegeben aus), das jeden Bildpunkt mehrfach rechnet und die Ränder glättet. Die Ansicht zeigt jede Änderung sofort; „Abbrechen“ lässt alles beim Alten.

Jede Krümmungskarte steht im Modellbrowser im Ordner „Analyse“ als „Krümmung1 …“. Du kannst sie ein- und ausblenden (Auge), umbenennen, bearbeiten und löschen, jeweils mit einem Schritt für Rückgängig. Sind mehrere sichtbar und decken sie denselben Körper, gilt die zuletzt angelegte, auch wenn die andere eine Zebra-Analyse oder ein Minimalradius ist. Der Befehl hat keine Standardtaste; in den Einstellungen kannst du ihm eine geben. In Zeichnungen, Exporten und Vorschaubildern erscheint keine Färbung. Dateien mit Krümmungskarten haben das Dateiformat 31; ältere Programmversionen können sie nicht öffnen, ältere Dateien lädt das Programm unverändert.

Die Farben folgen der echten Fläche, auch bei Freiformflächen, und nicht den Dreiecken, mit denen das Programm den Körper zeichnet. Netzkörper haben keine echte Fläche; ihre Krümmung schätzt das Programm Ecke für Ecke aus den Dreiecken und färbt danach. An offenen Rändern und an Ecken ohne sinnvollen Wert bleibt es grau. Auf sehr alten Grafikkarten, die die genaue Rechnung nicht können, nimmt das Programm die Krümmung an den Ecken des Netzes aus der echten Fläche und verläuft sie über die Dreiecke; das Fenster nennt den Grund, das Bild ist etwas gröber. Es werden höchstens 32 Flächenanalysen (Zebra, Krümmungskarte, Minimalradius, Entformschräge und Zugänglichkeit gemeinsam) zugleich gezeichnet.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Krümmung (10f)“.

## Minimalradius

Der Minimalradius (Menü „Prüfen“ → „Minimalradius …“) zeigt, an welchen Stellen ein Körper zu eng gekrümmt ist, damit ein Fräser hineinpasst. Je enger eine Fläche gekrümmt ist, desto kleiner ist ihr Radius:

- **Rot:** Der Radius ist kleiner als der „Minimalradius“, den du eingestellt hast (vorgegeben 1 mm). Hier passt kein Fräser dieser Größe hin.
- **Gelb:** Der Radius liegt zwischen dem „Minimalradius“ und dem „Größten Werkzeugradius“ (vorgegeben 25 mm). Ein Fräser dieser Größe passt nicht, ein kleinerer schon.
- **Grün:** Der Radius ist größer als der „Größte Werkzeugradius“, oder die Fläche ist eben.

Ob eine Stelle nach außen oder nach innen gewölbt ist, spielt keine Rolle. Der Minimalradius darf nicht größer sein als der Werkzeugradius; das Fenster stellt das selbst richtig. Die Radien gibst du in der Einheit des Dokuments an (Millimeter oder Zoll). Dazu kommen die Deckkraft (vorgegeben 100 %) und „Scharfe Kanten“ (vorgegeben aus): Das zeichnet Kanten, an denen zwei Flächen mit einem Knick aufeinandertreffen, rot nach, weil dort ein Fräser nie einen Radius hinbekommt.

Das Fenster zeigt außerdem den „Kleinsten Radius“ der gewählten Körper, zum Beispiel „0,8 mm“. Das Feld lässt sich nur lesen; bei lauter ebenen Flächen steht dort „–“, solange noch gerechnet wird „wird berechnet …“. Klappt die Rechnung nicht, steht dort „Berechnung fehlgeschlagen“; nach der nächsten Änderung am Körper versucht das Programm es erneut; sofort geht es mit dem Knopf „Erneut versuchen“ neben dem Wert und in den Eigenschaften der Analyse. Der Wert steht auch in den Eigenschaften der Analyse und erscheint auch dann, wenn du die Analyse ausgeblendet hast. Ein spitzer Kegel meldet „scharf“ statt eines Radius, weil seine Spitze unendlich eng ist. Bei einem Spindeltorus (kleiner Radius mindestens so groß wie der große) zählt der Punkt auf der Achse nicht. Knicke zählen nicht als Radius, sie zeigt „Scharfe Kanten“.

Jede Minimalradius-Analyse steht im Ordner „Analyse“ als „Minimalradius1 …“ und lässt sich ein- und ausblenden, umbenennen, bearbeiten und löschen, jeweils mit einem Schritt für Rückgängig. Mehrere Analysen auf demselben Körper, Standardtaste, Zeichnungen, Exporte, Vorschaubilder, Dateiformat 31, Netzkörper und ältere Grafikkarten verhalten sich wie bei der Krümmungskarte. Bei Freiformflächen sucht das Programm den engsten Punkt erst durch Probieren und prüft dann mit einer Schranke, dass keine Stelle um mehr als etwa 1 % enger ist; schafft es die Prüfung nicht, bleibt es beim Probierwert, und das Protokoll sagt es. Die Rechnung läuft im Hintergrund, die Ansicht bleibt bedienbar.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Krümmung (10f)“.

## Entformschräge

Die Entformschräge (Menü „Prüfen“ → „Entformschräge …“) zeigt, ob die Wände eines Teils schräg genug stehen, damit man es aus einer Form ziehen kann, zum Beispiel ein Spritzgussteil. Eine Wand, die genau in Zugrichtung steht, klemmt; eine leicht geneigte Wand löst sich.

Im Fenster gibst du der Reihe nach an:

- **Körper:** mindestens einer, in der Liste oder in der Ansicht.
- **Richtung:** die Zugrichtung, in der das Teil aus der Form kommt. Du wählst eine gerade Körperkante, eine ebene, zylindrische oder kegelige Fläche, eine Konstruktionsebene, eine Ursprungsebene oder eine Ursprungsachse. Eine Ebene gibt ihre Senkrechte vor, ein Zylinder oder Kegel seine Achse, eine Kante ihre Richtung. Ursprungsebenen klickst du in der Ansicht an (alle drei erscheinen, solange das Richtungsfeld aktiv ist) oder wählst sie im Modellbrowser; Ursprungsachsen wählst du nur im Modellbrowser im Ordner „Ursprung“. Ein Pfeil an den gewählten Körpern zeigt die Richtung, solange das Fenster offen ist. „Richtung umkehren“ dreht sie um. Wählst du die Oberseite eines Quaders, zeigt die Zugrichtung nach oben.
- **Entformschräge:** zwei Winkel, „Start“ (kleiner oder gleich 0°, vorgegeben −2°) und „Stopp“ (größer oder gleich 0°, vorgegeben +2°). Eingeben kannst du Werte zwischen −15° und +15°, wie in Fusion. Ältere Analysen mit größeren Winkeln behalten ihre Werte, bis du das Feld änderst.
- **Toleranzzone:** ein Schalter, vorgegeben an (wie Fusion). Ist er an, kommen zwei weitere Felder dazu: um wie viel die Toleranz über den Start bzw. den Stopp hinausgeht, je 0° bis 5°, vorgegeben −0,5° und +0,5°. Änderst du Start oder Stopp, wandert die Toleranz mit. Die Werte bleiben gespeichert, auch wenn der Schalter aus ist. Ältere Analysen behalten ihre gespeicherte Toleranz.
- **Deckkraft** (vorgegeben 100 %) und **Hohe Qualität** (vorgegeben aus), das jeden Bildpunkt mehrfach rechnet und die Ränder glättet.

Maßgeblich ist der Winkel zwischen der Wand und der Zugrichtung. 0° heißt: Die Wand liegt parallel zur Zugrichtung. +90° heißt: Die Fläche schaut genau in Zugrichtung. Die Farben:

- **Grün:** genug Schräge in Zugrichtung (Winkel ab „Stopp“).
- **Blau:** genug Schräge gegen die Zugrichtung (Winkel bis „Start“). Das ist die Seite des Gegenstücks.
- **Rot:** zu wenig Schräge, also zwischen „Start“ und „Stopp“.
- **Gelb und Türkis:** nur mit Toleranzzone. Gelb liegt zwischen „Stopp“ und „Toleranz-Stopp“, Türkis zwischen „Toleranz-Start“ und „Start“. Was jenseits der Toleranz liegt, bleibt grün beziehungsweise blau.

Vorzeichen: Der Winkel ist positiv, wenn die Außennormale der Fläche in die Zugrichtung zeigt, und negativ, wenn sie entgegen der Zugrichtung zeigt. Bei Zugrichtung nach oben hat die Oberseite eines Quaders +90°, seine Unterseite −90° und eine senkrechte Wand 0°; eine Wand, deren Außenseite etwas nach oben zeigt, hat einen kleinen positiven Winkel und ist ab „Stopp“ grün, eine mit Außenseite etwas nach unten ist ab „Start“ blau. „Richtung umkehren“ dreht die Zugrichtung um und damit alle Vorzeichen, Grün und Blau tauschen die Plätze. Beleg im Code: `draft_angle` in `crates/planora-render/src/draft.wgsl` rechnet `asin(n · d)` mit der Zugrichtung `d`, und `draft_direction` in `crates/planora-app/src/curvature_map.rs` dreht `d` bei „Umkehren“. Die Fusion-Hilfeseite zur Entformschräge war beim Prüfen nicht lesbar, ein Fusion-Beleg fehlt darum.

Die Farbtöne ändern sich innerhalb eines Bereichs leicht, an den Grenzen springen sie. Die genauen Farbwerte hat PlanoraCAD selbst festgelegt. Eine Legende mit Zahlen gibt es nicht.

Jede Analyse steht im Modellbrowser im Ordner „Analyse“ als „Entformschräge1 …“. Du kannst sie ein- und ausblenden (Auge), umbenennen, bearbeiten (Doppelklick oder Rechtsklick) und löschen, jeweils mit einem Schritt für Rückgängig. Sind mehrere sichtbar und decken sie denselben Körper, gilt die zuletzt angelegte, auch wenn die andere eine andere Art von Analyse ist. Fehlt der Körper oder die Richtung (gelöscht, zurückgerollt oder die Fläche ist nicht mehr eben, zylindrisch oder kegelig), ist die Zeile rot mit Warnzeichen und nichts wird gefärbt. Der Befehl hat keine Standardtaste; in den Einstellungen kannst du ihm eine geben. In Zeichnungen, Exporten und Vorschaubildern erscheint keine Färbung. Dateien mit dieser Analyse haben das Dateiformat 32; ältere Programmversionen können sie nicht öffnen, ältere Dateien lädt das Programm unverändert.

Die Farben folgen der echten Fläche, auch bei Freiformflächen. Netzkörper und sehr alte Grafikkarten rechnen mit der Neigung der Dreiecke, das ist an gekrümmten Flächen etwas gröber.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Entformung (10g)“.

## Zugänglichkeit

Die Zugänglichkeit (Menü „Prüfen“ → „Zugänglichkeit …“) zeigt, welche Stellen eines Teils man aus einer Richtung geradlinig erreicht, zum Beispiel mit einem Fräser von oben:

- **Grün:** Die Stelle ist erreichbar. Wände, die genau in der Blickrichtung stehen, gelten auch als erreichbar, weil ein Werkzeug an ihnen entlangfahren kann.
- **Rot:** Die Stelle ist verdeckt, weil davor Material liegt. Flächen, die von der Richtung abgewandt sind, sind deshalb rot.

Im Fenster wählst du die Körper, die Richtung (dieselben Arten, dieselbe Wahl von Ursprungsebenen und -achsen und derselbe Pfeil wie bei der Entformschräge) und bei „Richtung ändern“ eines von drei: „Richtung 1“ (vorgegeben), „Richtung 2 (umgekehrt)“ oder „Beide“. Bei „Beide“ ist eine Stelle grün, wenn sie aus mindestens einer der beiden Richtungen erreichbar ist. Dazu kommt die Deckkraft (vorgegeben 100 %).

Es zählt nur die Sichtlinie. Die Größe des Werkzeugs spielt keine Rolle. Verdecken können alle Körper, die gerade sichtbar sind, auch solche, die du in dieser Analyse nicht gewählt hast; ein ausgeblendeter Körper verdeckt nichts. Ob Fusion nicht gewählte Körper ebenso behandelt, ist nicht belegt. Netzkörper verdecken und werden selbst geprüft. Eine Schnittanalyse ändert nichts daran: Ein angeschnittener Körper verdeckt weiter mit seiner ganzen Form.

Das Programm zeichnet dafür für jede Analyse und Richtung eine Tiefenkarte (4096 × 4096 Punkte, bei einem 200 mm großen Teil rund 0,05 mm je Punkt). Sie wird neu gezeichnet, wenn sich ein Körper bewegt oder ändert, die Wahl, die Richtung oder die Sichtbarkeit wechselt; Drehen der Ansicht rechnet nichts neu. Weil die Karten viel Speicher brauchen, gibt es höchstens 8 gleichzeitig. Das sind zum Beispiel acht Analysen mit einer Richtung oder vier mit „Beide“. Reicht der Grafikspeicher nicht, macht das Programm die Karten kleiner (bis 1024 × 1024 Punkte) und fällt sonst auf höchstens 4 gleichzeitig zurück. Klappt auch das nicht, versucht es einmal nach einigen Sekunden neu, und danach erscheint der Knopf „Erneut versuchen“ im Fenster und im Kontextmenü der Zeile. Jede weitere sichtbare Analyse bleibt grau, und ihre Zeile im Browser sagt „Zu viele Zugänglichkeitsanalysen sichtbar“. Bevorzugt werden die zuletzt angelegten. Wird ein Platz frei, etwa durch Löschen oder Ausblenden, wird eine graue Analyse wieder farbig. Eine „Beide“-Analyse braucht zwei Plätze und bleibt ganz grau, wenn nur einer frei ist.

Die Analyse steht im Ordner „Analyse“ als „Zugänglichkeit1 …“ und verhält sich sonst wie die Entformschräge: ein- und ausblenden, umbenennen, bearbeiten, löschen, Rückgängig, rote Zeile bei fehlendem Bezug, keine Standardtaste, keine Färbung in Zeichnungen, Exporten und Vorschaubildern, Dateiformat 32. Auf Grafikkarten ohne die genaue Rechnung arbeitet sie mit dem Netz und der Normale aus der Eckentextur; die Grenze zwischen grün und rot ist dann etwas gröber.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Entformung (10g)“.

## Isokurvenanalyse

Isokurven sind Linien, die in einer Fläche in einer Richtung gleich bleiben. Die Isokurvenanalyse (Prüfen → Isokurvenanalyse …) zeichnet sie auf gewählte Flächen oder ganze Körper. So sieht man, wie eine Fläche verläuft und wo sich ihre Krümmung ändert. Die Analyse hat keine Standardtaste; in den Einstellungen lässt sich eine belegen.

Die Ziele wählst du im Fenster:

- Ein Klick auf eine Fläche wählt sie. Ein Doppelklick auf eine Fläche oder ein Klick auf einen Körper im Browser wählt den ganzen Körper.
- Flächen und Körper lassen sich mischen. Die Liste zeigt „Fläche von Kegel 1“ oder „Kegel 1“; „Entfernen“ nimmt einen Eintrag wieder heraus. Eine Fläche, deren Körper schon ganz gewählt ist, kommt nicht zusätzlich in die Liste.
- Netzkörper (STL ohne echte Flächen) werden abgelehnt, mit dem Hinweis „Nur für Körper mit Flächen“.

Dann stellst du ein:

- Typ: „U und V“ (Vorgabe), „U“ oder „V“. U-Linien haben einen gleichbleibenden U-Wert und laufen in V; V-Linien sind umgekehrt.
- Isokurven: Anzahl je Richtung, 1 bis 20, Vorgabe 5.
- Krümmungskämme: Schalter, Vorgabe aus. Ist er an, stellst du die Dichte (2 bis 100, Vorgabe 50) und den Maßstab (0 bis 100, Vorgabe 1) ein.

Die Vorgaben gelten nur für neu angelegte Analysen. Eine gespeicherte Analyse behält beim Laden ihre Werte.

Die Vorschau zeigt sich live, solange das Fenster offen ist. OK übernimmt, Abbrechen verwirft alles.

Die Linien verteilen sich gleichmäßig über den Bereich der Fläche. Bei offenen Richtungen liegt keine Linie auf dem Rand, weil der Rand ohnehin als Kante zu sehen ist. Bei geschlossenen Richtungen, zum Beispiel um einen Zylinder, liegt eine Linie an der Naht. Eine Linie kann in mehrere Stücke zerfallen, wenn die Fläche beschnitten ist. Endet eine Linie an einem Pol, etwa der Spitze eines Kegels, endet sie dort. Liegt der gespeicherte Bereich einer Fläche ganz neben ihrem Rand, zeichnet sie keine Linie.

Wie die Linien am Rand abgeschnitten werden: PlanoraCAD nimmt dafür denselben Weg wie bei der isoparametrischen Kurve in Skizzen. Er sucht die Stellen, an denen die Linie den Umriss der Fläche kreuzt, und prüft jedes Stück dazwischen, ob es in der Fläche liegt. Die Planung beschrieb einen anderen Weg: die Linie fein abtasten, jede Stelle prüfen und die Wechsel halbieren. Beide Wege fragen denselben Umriss, sie sind also gleichwertig. Ein Test vergleicht beide an 1000 zufälligen Linien auf einer Platte mit eckigem Loch: Die Stücke stimmen auf ein Millionstel der Linienlänge überein. An runden Rändern ist der Skizzen-Weg sogar genauer, weil er die Schnittstelle auf die echte Kante nachschärft; das Abtasten bleibt am angenäherten Umriss. Beim Vergleich fiel ein Fehler im Nachschärfen auf, der an einer Ecke den Schnitt um einige Hundertstel Millimeter verschob; er ist behoben.

Die Linie folgt der Fläche auf mindestens 0,01 mm genau. Geprüft wird dafür nicht nur die Mitte jedes Abschnitts, sondern auch die Stellen bei einem Viertel und drei Vierteln. Die Länge einer Linie für den Kamm wird genau gerechnet (Gauß-Verfahren), nicht aus den geraden Teilstücken zusammengezählt. Gerade Kanten und Linien bekommen keine Zähne, auch wenn ihre Form durch Rundung minimal schwankt.

Darstellung: U-Linien sind grün, V-Linien gelb-orange, beide 1,5 Pixel dick. Körper verdecken die Linien, ausgeblendete Körper zeigen keine. Mehrere Isokurvenanalysen auf derselben Fläche werden alle gezeichnet. Die Linien verdrängen keine Zebra- oder Krümmungsfärbung.

Ist ein Ziel nach einer Änderung am Modell nicht mehr zu finden, wird es übersprungen; die übrigen Ziele werden gezeichnet. Im Browser zeigt die Analyse dann ein Warnzeichen mit dem Hinweis „Ziel nicht gefunden“. Findet sie gar kein Ziel mehr, zeichnet sie nichts.

Ist eine Querschnittanalyse sichtbar, enden Linien und Hüllen an der Ebene des Schnitts: Was auf der weggeschnittenen Seite liegt, fehlt, und die Linien enden an der Schnittfläche. Zähne, deren Fuß auf der weggeschnittenen Seite liegt, fallen weg; Skizzen bleiben ganz. Das ist eine eigene Festlegung von PlanoraCAD, bei Fusion ist es nicht belegt. Das Warnzeichen bei einem verlorenen Ziel erscheint auch bei einer ausgeblendeten Analyse.

Die Vorgaben 5 Linien, Kamm-Dichte 50, Kämme aus und Typ „U und V“ folgen Fusion. Fusion gibt als Maßstab 10 vor, misst ihn aber anders als PlanoraCAD; deshalb bleibt die eigene Vorgabe 1. Fusion hat nur eine Anzahl für beide Richtungen, PlanoraCAD behält die Anzahl je Richtung, beide mit Vorgabe 5. Die Farben, die Richtung der Zähne und die fehlende Mindestlänge der Zähne beim Herauszoomen sind eigene Festlegungen von PlanoraCAD; Fusion hat sie nicht bestätigt. Details stehen in [offene-punkte.md](superpowers/offene-punkte.md) unter „Isokurven (10h)“. Dateien mit Isokurvenanalysen haben das Dateiformat 34; ältere Programmversionen können sie nicht öffnen.

## Krümmungskammanalyse

Der Krümmungskamm zeigt, wie stark eine Kante gekrümmt ist. Die Krümmungskammanalyse (Prüfen → Krümmungskammanalyse …) zeichnet ihn an gewählten Körperkanten. Ein Klick wählt eine Kante, ein weiterer Klick nimmt sie wieder weg. Bis zu 1000 Kanten sind möglich. Die Kanten können gerade Linien, Kreise, Ellipsen oder NURBS-Kurven sein. Auch sie hat keine Standardtaste.

Die Dichte (2 bis 100, Vorgabe 50) bestimmt, wie viele Zähne der Kamm hat. Der Maßstab (0 bis 100, Vorgabe 1) bestimmt, wie lang die Zähne werden. Die Vorgaben sind dieselben wie bei der Isokurvenanalyse; der Kamm an Skizzenkurven behält Dichte 20 und Maßstab 1. Die Zähne zeigen von der Mitte der Krümmung weg: Stark gekrümmte Stellen haben lange Zähne, gerade Stellen gar keine. Bei Maßstab 1 ist der längste Zahn etwa 15 % der Länge der längsten gewählten Kante. Ein Maßstab gilt für alle gewählten Kanten gemeinsam, damit Übergänge an Stoßstellen vergleichbar sind (eigene Festlegung).

Die Zähne skalieren mit dem Modell, nicht mit dem Zoom. Bei starkem Herauszoomen werden sie deshalb sehr klein. Die Spitzen der Zähne bilden zusammen eine Hüllkurve. Zähne sind 1 Pixel dick, die Hüllkurve 1,5 Pixel; die Farbe ist die des Skizzenkamms.

Eine sichtbare Querschnittanalyse schneidet den Kamm wie bei den Isokurven: Zähne mit Fuß auf der weggeschnittenen Seite fallen weg.

Dateien mit Krümmungskammanalysen haben ebenfalls das Dateiformat 34.

## Querschnittanalyse

**Status:** fertig als Teilprojekt 10c, mit den Nacharbeiten aus „TP 10 Abschluss, Paket 2“. Ubuntu wird unterstützt. Der Handtest steht noch aus.

**Bedienung:** „Prüfen → Querschnittanalyse …“ öffnet das Fenster. Du wählst eine ebene Fläche, eine Grundebene oder eine Konstruktionsebene, stellst Abstand und Winkel ein (auch mit den Griffen in der Ansicht: Pfeil für den Abstand, Bogen für den Winkel, beide gleichzeitig sichtbar; der Griff unter der Maus ist deutlich dicker, größer und hat einen hellen Schein, damit du siehst, welchen du packst), kehrst bei Bedarf die Seite um und wählst Schnittfarbe und Schraffur. Die Vorschau folgt sofort, auch beim Ziehen. Mit OK legst du die Analyse im Ordner „Analyse“ an. Das Auge am Ordner blendet genau einen Querschnitt ein. Mit „Messen“ misst du an den Schnittkanten, mit Strg rastest du auf Fangpunkte der Kante unter dem Zeiger ein: Strg-Klick auf eine Kreiskante nimmt die Mitte des Kreises. Ein Klick ins Innere des Kreises trifft die Fläche dahinter. So misst du etwa die Wandstärke eines Rohrs. Geschlossene Netzkörper werden im Schnitt gefüllt, offene nicht. Beim Speichern und Laden bleiben alle sichtbaren Querschnitte sichtbar, es schneidet der erste.

**Grenzen:**
- Die Drehachse des Winkels ist die Welt-X-Achse (sonst Welt-Y), nach der Rechte-Hand-Regel. Das ist eine eigene Festlegung.
- Es schneidet immer nur ein Querschnitt gleichzeitig. Er steht nicht in der Zeitleiste, die Ebene wird am Stand des Markers berechnet.
- Liegt die Ebene bei Abstand 0 genau auf einer Fläche, siehst du nur Luft.
- Ausgeblendet wird auf Körpern, Kanten und Netzkörpern. Skizzen und Hilfsgeometrie werden nicht geschnitten.
- Die Schraffur steht fest unter 45°. Ein sichtbarer Querschnitt wirkt überall, auch auf Vorschau-Körpern.
- Bei Freiformflächen, die der Kernel nicht schneiden kann, bleibt die Kontur ohne diese Flächen, mit Hinweis. Ein Hinweis nennt, für wie viele Flächen die genaue Kontur fehlt.
- Schraffurabstand in Pixeln ohne Anzeige-Skalierung, eine Füllung, die an der Nahebene der Kamera fehlen kann, und der Tiefenpuffer mit 24 Bit sind verschoben nach Teilprojekt 29.
- Eine Schnittfarbe „aus Komponente“ kommt mit den Komponenten (Teilprojekt 17). Schnitte in Zeichnungen und Exporten kommen mit den Zeichnungen Stufe 2.
- Offen für den Fusion-Vergleich: Ob Fusion beide Griffe gleichzeitig zeigt und ob es Netzkörper füllt (Einträge F1 bis F12 in `docs/superpowers/tp10-abschluss-paket2.md`).

Mehr dazu in `docs/superpowers/offene-punkte.md` (Abschnitt 10c).

## Interferenz

**Status:** fertig als Teilprojekt 10d, mit den Nacharbeiten aus „TP 10 Abschluss, Paket 2“. Ubuntu wird unterstützt.

**Bedienung:** „Prüfen → Interferenz …“ öffnet das Fenster. Du wählst mindestens zwei Körper in der Ansicht oder im Browser und startest „Berechnen“. Das Ergebnisfenster listet jedes überschneidende Paar mit Volumen und zeigt die Überschneidungen halbdurchsichtig in der Ansicht. Berührende Flächen zählst du auf Wunsch mit. Nichts davon wird gespeichert. Berührungen an Rundungen (Torus) und an Freiformflächen werden jetzt erkannt. Netzkörper und ausgeblendete Körper werden mitgeprüft. Kann der Kernel kein Volumen berechnen, rechnet das Programm über die Differenz oder die Vereinigung nach. Überlappungen, die dünner sind als eine Schicht von zehn Standardtoleranzen (1e-5 mm) über der gemeinsamen Fläche, zählen als Berührung; in jedem Fall zählen alle Überlappungen unter 1e-6 mm³ als Berührung.

**Grenzen:**
- Der Knopf „Zurück“ im Ergebnisfenster ist eine eigene Festlegung; ob Fusion ihn hat, ist nicht belegt (F3).
- Bei Netzkörpern zeigt die Zeile nur „Netzüberschneidung“ ohne Volumen. Eine reine Berührung zweier Netzkörper zählt nicht als Überschneidung. Ob Fusion Netzkörper und ausgeblendete Körper prüft, ist nicht belegt (F4, F5).
- Körper, die sich nur an einer Kante oder Ecke berühren, überschneiden sich nicht und haben keine Berührfläche; das Paar gilt als frei.
- Berührungen an gekippten Rundungen gegeneinander werden nur mit einem Hinweis gemeldet. Beim Hinweis für Freiformflächen prüft das Programm ein Raster von 9 mal 9 Punkten; eine Freiformfläche, die nur in einem Bruchteil unter einem Achtel je Richtung an einer anderen Fläche anliegt, kann übersehen werden.
- Der Ersatzweg über Differenz oder Vereinigung ist nur durch einen Einzeltest belegt; ein echtes Paar, das ihn braucht, ist nicht bekannt.
- Paare aus einem exakten Körper und einem Netzkörper rechnen mit dem Anzeigenetz des exakten Körpers und sind deshalb leicht ungenau. Netzkörper werden mit ihrem vollen Netz geprüft, auch wenn die Anzeige gekürzt ist.
- Die halbdurchsichtige Darstellung und ihre Farben sind eigene Lösungen und wandern nach Teilprojekt 29.
- Die Komponentenwahl kommt mit den Komponenten (Teilprojekt 17).
- Der Plug-in-Befehl `model.interference` rechnet noch mit dem einfachen `boolean`; die Umstellung kommt mit der Plug-in-Schnittstelle nach Version 1.1.

Mehr dazu in `docs/superpowers/offene-punkte.md` (Abschnitt 10d).

## Messen

**Status:** fertig als Teilprojekt 10a, mit den Nacharbeiten aus „TP 10 Abschluss, Paket 1“. Es läuft unter Windows und Ubuntu gleich.

**Bedienung:** „Prüfen → Messen“ (Taste I) öffnet das Messen-Fenster. Du wählst in der Ansicht oder im Browser zwei Dinge aus: Punkte, Kanten, Flächen, Ebenen, Körper, Profile und Skizzenkurven. Den Schwerpunkt einer Analyse kannst du als Punkt wählen. Das Fenster zeigt je nach Auswahl Abstand, kürzesten Abstand, Winkel, Länge, Fläche, Radius und Durchmesser, dazu die Unterschiede in X, Y und Z. In der Ansicht erscheinen die Messlinie und kleine Schilder mit den Werten.

- **Fangen:** Mit gehaltener Strg-Taste rastet der Zeiger auf den nächsten Fangpunkt (nach Abstand im Bild, nicht im Raum; in Frage kommen Punkte bis 12 Bildpunkte neben dem Zeiger); liegen mehrere nahe beieinander (höchstens 4 Bildpunkte Unterschied), gewinnt der Punkt, den du siehst, vor einem, der verdeckt ist; liegen Punkte im Bild fast übereinander (bis 3 Bildpunkte Unterschied), gewinnt der, der näher an dir liegt (Handtest 2026-12-13: Mitte von Boden und Schnitt eines Rohrs in der Draufsicht). Liegt nur ein verdeckter Punkt in der Nähe, rastet der Zeiger trotzdem darauf ein. Umschalt blendet die Fangsymbole aus und wählt das ganze Element. Ein Symbol gewinnt vor dem, was dahinter liegt. Eine Kante, Ecke oder Skizzenkurve hinter einem Profil gewinnt nicht gegen das Profil. Ein Profil ohne Tiefe zeigt den Hinweis „Das Profil hat keine Tiefe.“, ein nicht ebenes „Das Profil ist nicht eben.“.
- **Auswahl 1 und 2:** „Auswahl neu“ (eigenes Symbol) beginnt von vorn. Ein neuer Klick leert die alten Werte sofort. Wird dieselbe Auswahl gezogen oder neu berechnet, bleiben die alten Werte stehen, bis die neuen da sind. Nach einer Neuberechnung des Modells findet Messen Flächen und Kanten wieder (über Kennung und Flächenmarke, sonst über Art und Lage); ist das nicht eindeutig, wird die Auswahl mit einem Hinweis geleert.
- **Filter und Werte:** Im Fenster stellst du den Filter (Fläche/Kante/Punkt, Körper, Komponente), die Genauigkeit (Nachkommastellen) und eine zweite Einheit ein. Die Maßeinheit selbst (mm, cm, m oder Zoll) gilt für das ganze Programm, siehe [Maßeinheit Zoll](#maßeinheit-zoll). Werte lassen sich kopieren; während einer Rechnung ist das gesperrt. Misslingt das Speichern der Messen-Einstellungen, steht das in der Statuszeile.
- **Genauigkeit und Tempo:** Abstände, Winkel und Flächen sind exakt gerechnet, auch bei Freiformflächen und NURBS-Kreisen aus STEP-Dateien. Die erste Messung großer Körper dauert kalt wenige Millisekunden bis rund 25 ms (gemessen mit 490 Flächen), jede weitere weniger. Körper ändern sich im Hintergrund, die Ansicht bleibt bedienbar.
- **Messen endet,** wenn du einen anderen Befehl, einen Wahlmodus oder ein anderes Werkzeug beginnst.

**Grenzen:**

- **Eigene Festlegungen** (in Fusion nicht belegt, im Handtest zu vergleichen, siehe `docs/superpowers/tp10-abschluss-paket1.md`): Strg rastet nach Bildschirmabstand; liegt ein Körper ganz in einem anderen, zeigt Messen den Abstand der Oberflächen; angezeigte Werte werden bei genau .5 halb-gerade gerundet (12,5 wird 12); Winkelbereiche und die Vorzeichen von ΔX, ΔY, ΔZ folgen der Spec; Messen endet bei anderem Befehl.
- **Komponenten:** Der Filter „Komponente“ ist erst mit echten Komponenten nutzbar (Teilprojekt 17).
- **Darstellung der Auswahl:** Auswahl 2 ist nur im Umriss heller, die Szene bleibt gleich; Punkte, Ebenen und Körper haben keinen Umriss, nur eine Markierung (Teilprojekt 29).
- **Zeichnungen:** Messen in der Zeichnung gibt es noch nicht (Zeichnungen Stufe 2).
- Zeichnungen zeigen nur Millimeter oder Zoll, auch wenn die Maßeinheit cm oder m ist.

Offene Punkte stehen in `docs/superpowers/offene-punkte.md` (Abschnitte „Messen 10a“ und „Vorgemerkt für andere Teilprojekte“).

## Material und physikalische Eigenschaften

**Status:** fertig als Teilprojekt 10b, mit den Nacharbeiten aus „TP 10 Abschluss, Paket 1“. Es läuft unter Windows und Ubuntu gleich. Dateien mit Materialien haben das Dateiformat 25.

**Bedienung:** „Bearbeiten → Physisches Material …“ öffnet die Bibliothek mit 52 Werkstoffen (Metalle, Kunststoffe und 3D-Druck, Holz, Sonstiges). Ein Material ziehst du auf einen Körper; ein Rechtsklick am Körper bietet „Physisches Material …“ auch als Menüeintrag. Der Körper zeigt dann die Farbe des Materials, wenn er kein eigenes Erscheinungsbild hat.

- **Standardmaterial:** Ab Werk gibt es keines; ein Körper ohne Material hat keine Masse. Ein Standardmaterial für neue Dokumente stellst du unter „Datei → Einstellungen …“ → „Darstellung“ ein, für das offene Dokument ziehst du es auf den obersten Eintrag im Browser.
- **Eigene Materialien:** Sie entstehen als Kopie mit eigener Dichte und stehen in `config.json`. Die Dichte versteht auch Schreibweisen mit Exponent („7,85e3 kg/m^3“, „1e-3 g/mm^3“). Eine handbearbeitete Datei mit doppelten Namen bekommt „ (2)“, „ (3)“ usw.
- **Aus Bibliothek aktualisieren:** Rechtsklick auf ein Material unter „In diesem Entwurf“, nur wenn es das Material in der Bibliothek oder unter deinen eigenen gibt. Ein Rückgängig-Schritt.
- **Mehrfachauswahl:** Mit Strg wählst du mehrere Körper; die Szene färbt dann jede Fläche der gewählten Körper in der Auswahlfarbe, und auch beim Ziehen leuchtet der Körper unter dem Zeiger mit allen Flächen. Netzkörper ohne Flächen behalten den Umriss. Ein Material für alle gewählten Körper ist ein Schritt. Entf löscht alle gewählten Körper (auch ausgeblendete und Netzkörper) nach einer Rückfrage in einem Rückgängig-Schritt.
- **Eigenschaften:** Rechtsklick auf einen Körper → „Eigenschaften“ zeigt unter „Physikalisch“ Material, Dichte, Masse, Volumen, Fläche, Schwerpunkt und Trägheit, mit drei Nachkommastellen (Fläche und Volumen in allen Einheiten mit mindestens drei gültigen Ziffern). Die Genauigkeit wählst du im selben Fenster (Niedrig, Mittel, Hoch, Sehr hoch); neue Einstellungen beginnen mit „Niedrig“ (ob Fusion das ebenso vorgibt, ist nicht belegt), eine vorhandene ältere Einstellungsdatei behält „Hoch“. Netzkörper zeigen Masse, Volumen und Fläche mit „≈“, dazu die Zahl der Punkte und ob das Netz geschlossen und ausgerichtet ist. Abmessungen und Position eines Körpers kommen aus seiner genauen Form: Ein Zylinder mit Radius 15 zeigt 30 mal 30, nicht 29,95. Setzt du die Position auf 5, beginnt der Körper genau bei 5. Bei Freiformflächen lässt sich die Größe nicht ganz genau bestimmen; dann steht „≈“ vor den Abmessungen. Die Positionsfelder zeigen kein „≈“ und lassen sich wie immer eingeben.
- **Schwerpunkt:** „Prüfen → Schwerpunkt“ markiert den Schwerpunkt, legt ihn im Ordner „Analyse“ ab (Auge, Name und Kennung wie bei anderen Analysen) und folgt dem Körper bei Änderungen. Ein ausgeblendeter Schwerpunkt ist beim Messen nicht wählbar. An der Obergrenze der Analysen meldet das Fenster das mit einem eigenen Text.
- **Stückliste:** Der Werkstoff jeder Zeile kommt aus dem Material der Körper.
- **STEP-Import:** Eine nach innen gekehrte Schale wird gedreht und mit einer Warnung gemeldet.
- **Tempo:** Masse und Schwerpunkt von Körpern mit vielen gekrümmten Flächen rechnen auf mehreren Kernen.
- **Einheiten:** Mit „Maßeinheit“ mm, cm, m oder Zoll folgen alle Werte; Masse bleibt in kg. Masse, Dichte und Schwerpunkt behalten drei Nachkommastellen; kleine Massen zeigen in Metern deshalb wenige Ziffern.

**Grenzen:**

- **Eigene Festlegungen** (zum Vergleich in Fusion, siehe `docs/superpowers/tp10-abschluss-paket1.md`): Menüeintrag „Physisches Material …“ am Körper, die Rundung kleiner Massen in kg, die Mindestziffern von Fläche und Volumen, die Vorgabe „Niedrig“ für die Genauigkeit, die Auswahlfarbe ganzer Körper, „Aus Bibliothek aktualisieren“, der Umgang mit der Strg-Liste bei Direktzuweisung und das Löschen aller gewählten Körper mit Entf. Ob unsere Dichten mit der Fusion-Bibliothek übereinstimmen, ist nicht prüfbar; jede Dichte hat eine öffentliche Quelle.
- **Netzkörper:** Die Netzprüfung „positives Volumen“ fehlt; ein innen gekehrtes Netz zählt wie ein Körper, ein offenes Netz ist nur eine Näherung.
- **Komponenten:** Material gibt es nur je Körper; ein Standardmaterial an der Stammkomponente, Vererbung an Komponenten, eine Stückliste je Komponente, Schnittfarbe und Komponentenfarben kommen mit Teilprojekt 17. Bis dahin ergeben gemischte Materialien eine Stücklistenzeile wie „Stahl, PLA“.
- **Zeichnungen:** Ältere PDFs und Zeichnungen zeigen noch „Stahl“; die Zeichnungsansicht aktualisiert Schwerpunkt-Werte im Eigenschaftenfeld nicht (Zeichnungen Stufe 2).
- **Einheiten und Plug-ins:** Zeichnungen bleiben bei Millimeter oder Zoll; Plug-ins sehen in cm und m Millimeter.
- **Farben und Materialien** gehen beim Austausch mit anderen Programmen nicht mit.

Offene Punkte stehen in `docs/superpowers/offene-punkte.md` (Abschnitte „Material 10b“ und „Vorgemerkt für andere Teilprojekte“).

## 3D-Auswahl

In der 3D-Ansicht wählst du wie in Fusion mit der linken Taste.

- **Klick:** wählt, was unter dem Zeiger liegt. Mit Umschalt kommt es zur Auswahl dazu, mit Strg wird es hinzugefügt oder wieder herausgenommen. Ein Klick ins Leere ohne Strg und Umschalt hebt die Auswahl auf, ebenso Esc.
- **Klicken und Halten:** Hältst du die linke Taste etwa eine Sekunde still, öffnet sich eine kleine Liste. „Tiefe“ nennt alle Flächen unter dem Zeiger von vorn nach hinten, „Übergeordnete Objekte“ den Körper dazu. Zeigst du auf eine Zeile, leuchtet ihre Fläche, und ihr Umriss liegt über dem Modell, auch wenn der Körper sie verdeckt. Ein Klick wählt sie. Das geht auch, während ein Fenster auf eine Fläche wartet. Esc schließt nur die Liste.
- **Gemischt löschen:** Mit Strg sammelst du in der Ansicht und im Browser Körper, Skizzen und Ebenen zusammen. Entf löscht alles auf einmal, ein Strg+Z holt alles zurück. Gefragt wird nur, wenn dabei Schritte verschwinden würden, die du nicht gewählt hast.
- **Ziehen:** Linksziehen zieht eine Auswahl auf (ab 4 Bildpunkten), egal ob auf leerem Grund oder auf einem Körper. Welches Werkzeug gilt, stellst du im Menü „Auswählen“ oder mit den Tasten ein:
  - **Fensterauswahl (1):** ein Rechteck. Von links nach rechts (durchgezogener Rahmen) zählt nur, was ganz drin liegt; von rechts nach links (gestrichelt) alles, was das Rechteck berührt.
  - **Freihandauswahl (2):** ein frei gezeichneter Linienzug, der beim Loslassen geschlossen wird. Endet er rechts vom Anfang, zählt nur Umschlossenes, sonst alles Berührte.
  - **Malauswahl (3):** alles, worüber der Zeiger fährt, kommt dazu (wie lauter einzelne Klicks).
- Beim Ziehen gilt wieder: ohne Taste ersetzt das Ergebnis die Auswahl, Umschalt fügt hinzu, Strg schaltet um. Maßgeblich sind die Tasten beim Beginn des Ziehens.
- Während des Ziehens leuchtet in der Hover-Farbe, was gewählt würde. Bei sehr großen Modellen (wenn die Rechnung länger als 8 ms braucht) zeigt PlanoraCAD für den Rest des Ziehens nur den Rahmen; gewählt wird beim Loslassen trotzdem.
- **Abbrechen:** Esc oder ein Rechtsklick während des Ziehens; die Auswahl bleibt dann, wie sie war.
- Fenster und Freihand wählen ganze Körper, wenn sie ganz (bzw. bei Kreuzung teilweise) im Bereich liegen, dazu Skizzenkurven und -punkte, Konstruktionsebenen und -achsen, Netzkörper und Leinwände. Flächen, Kanten und Ecken wählen sie, wenn der Filter „Körper“ aus ist (etwa über eine Priorität).
- **Auswählen → Auswahlpriorität:** Körper-, Flächen- oder Kantenpriorität. Dann wird nur diese Art gewählt; noch einmal gewählt, gilt wieder der vorige Filter.
- **Auswählen → Auswahlfilter:** je Art ein Häkchen (Körper, Körperkanten, Körperflächen, Körperecken, Leinwand, Netzkörper, Skizzenkurven, Skizzenpunkte, Konstruktionsgeometrie); „Alles auswählen“ schaltet alle Arten ein. „Durch alles wählen“ nimmt bei Fenster und Freihand auch Verdecktes mit; Klick und Malen wählen immer das Vorderste.
- Werkzeug, Priorität und Filter gelten für alle Tabs, bis du PlanoraCAD schließt; sie werden nicht gespeichert und stehen nicht im Rückgängig.
- Solange ein Fenster etwas im Modell auswählen lässt (etwa „Messen“ oder eine Ebene), zieht Linksziehen keine Auswahl auf.
- **Fenster in Dialogfeldern:** Steht ein Auswahlfeld für Modellelemente offen (etwa Verrunden, Fase, Profile), zieht Linksziehen im Modell ein Fenster für dieses Feld auf. Es gilt die Art, die das Feld zulässt (bei mehreren die gröbste erlaubte); Umschalt und Strg wirken wie beim Klick.
- **Auswahlsätze:** Bei nichtleerer Auswahl legt „Auswahlsatz erstellen“ im Rechtsklickmenü der 3D-Ansicht oder des Baums einen Satz an (Vorgabename „Auswahlsatz1“, „Auswahlsatz2“ …, in der Baumzeile änderbar). Die Sätze stehen im Baum im Ordner „Auswahlsätze“, der nur erscheint, wenn es Sätze gibt. Ein Klick auf einen Satz wählt seinen Inhalt; im Kontextmenü stehen Auswählen, Aktualisieren (ersetzt den Inhalt durch die aktuelle Auswahl), Umbenennen und Löschen. Was nicht mehr gefunden wird, bleibt im Satz gespeichert und erscheint als Warnung „n Elemente nicht gefunden“. Erstellen, Aktualisieren, Umbenennen und Löschen sind je ein Rückgängig-Schritt, Auswählen nicht.
- **Datei:** Die Sätze werden mit dem Dokument gespeichert, und zwar im Dateiformat 37, aber nur, wenn es Sätze gibt; Dateien ohne Sätze bleiben unverändert im alten Format.
- **Drehen und Schwenken:** Umschalt und mittlere Taste drehen, die mittlere Taste schwenkt. Am Navigationswürfel dreht weiter die linke Taste.

## Bedienung: Markierungsmenü, Befehlsbox und Auswahlwerkzeuge

**Markierungsmenü.** Ein Rechtsklick (drücken und loslassen ohne Zug) in der 3D-Ansicht oder in der offenen Skizze öffnet ein Rad mit acht Plätzen; darunter steht die Liste mit den Einträgen zum Element unter dem Zeiger. Das Rad zeigt oben „Wiederholen <Befehl>“ (wiederholt den letzten Befehl), „Drücken/Ziehen“, „Wiederherstellen“ (nach Rückgängig), „Bohrung“, „Skizze ▾“, „Verschieben/Kopieren“, „Rückgängig“ und „Löschen“. Läuft gerade ein Befehl (ein Fenster zum Erzeugen oder Bearbeiten, ein Auswahlwerkzeug, Messen, ein Skizzenwerkzeug, ein Navigationswerkzeug), ersetzt „OK“ den Platz „Wiederherstellen“ (rechts) und „Abbrechen“ den Platz „Rückgängig“ (links); „Wiederholen <Befehl>“ oben bleibt.
- **Rad schließen:** Esc, ein Klick daneben oder die mittlere Taste. Das Schließen ändert nichts.
- **Auswahl:** Liegt der Zeiger auf einem Element, das schon gewählt ist, bleibt die ganze Auswahl; sonst wird das Element gewählt. Auf leerem Grund bleibt die Auswahl stehen.
- **Rechts ziehen:** Wer die rechte Taste drückt, zieht und loslässt, wählt den Befehl der Richtung, ohne zweiten Klick. Bei schnellem Zug erscheint kein Rad; hältst du länger als eine Viertelsekunde, kommt es. Nach unten ziehen ist die Linie; unten und dann weiter nach links ist „Versatz“, unten und wieder hoch ist „Skizze fertig stellen“. Ein Zug ändert die Auswahl nie.
- **„Skizze ▾“:** Der Zeiger auf dem Platz (kurz verweilen) oder ein Klick darauf (im Zug: das Erreichen des Platzes unten) öffnet das Skizzenrad, das das erste ersetzt. Ohne offene Skizze wird zuerst „Skizze erstellen“ gestartet.
- **Graue Plätze:** Was in der Lage nicht geht, bleibt am Platz, ist aber gedämpft; der Mauszeiger nennt den Grund. „Verschieben/Kopieren“ zum Beispiel ist im Modell grau, solange es keinen Körper gibt; es bewegt im Modell Körper, in der Skizze Kurven.
- **Liste:** Sie bietet je nach Element (Körper, Fläche, Kante, Ecke, Skizze, Skizzenkurve, Konstruktionsgeometrie, leerer Grund) die bisherigen Einträge des Rechtsklickmenüs; es fällt keiner weg. Neu sind „In Browser suchen“, „In Fenster suchen“ und „In Zeitachse suchen“ (siehe unten), bei einer Fläche zudem „Element bearbeiten“: Es öffnet das Feature, das die Fläche angelegt hat, wie „Bearbeiten“ im Browser. OK und Abbrechen heißen in der Liste kurz „OK“ und „Abbrechen“.
- Über dem Navigationswürfel, dem Home-Knopf und der Triade der 3D-Skizze öffnet der Rechtsklick weiter deren eigenes Menü.

**Befehlsbox (Taste S).** Die Taste S öffnet am Zeiger eine kleine Box mit dem Titel „Konstruktion-Verknüpfungen“ (im Modell) bzw. „Skizze-Verknüpfungen“ (in der Skizze). Sie zeigt angeheftete Befehle; im Modell sind das anfangs „Extrudieren“ und „Abrunden“, in der Skizze Linie, Rechteck mit zwei Punkten und Kreis. Tippst du, sucht sie in allen Befehlen: Teile von Wörtern genügen, Groß und Klein sind gleich, alle getippten Wörter müssen passen. Zuerst stehen Namen, die so beginnen, dann Namen mit einem Wort, das so beginnt, dann der Rest; es gibt höchstens 12 Treffer. Ein Klick oder Enter führt den Befehl aus. Befehle lassen sich anheften und wieder lösen. Die Box öffnet nicht, solange ein Befehl läuft oder du in einem Eingabefeld tippst. Ausnahme: Ein Skizzenwerkzeug, mit dem noch nichts begonnen ist, lässt die Box zu. Die Taste ist wie alle anderen in den Einstellungen belegbar; eine eigene Belegung von S bleibt unangetastet.

**Auswahlwerkzeuge.** Im Menü „Auswählen“ gibt es das Untermenü „Auswahlwerkzeuge“. Abbrechen stellt die frühere Auswahl wieder her; nur „Auswahl invertieren“ ist ein Rückgängig-Schritt.
- **„Nach Name wählen“:** Du tippst einen Namen (Teilwort genügt) und lässt mit „Körper“ festlegen, was gesucht wird. „Suchen“ oder Enter wählt die Treffer; der Browser klappt zu ihnen auf. Die Treffer stehen unter „Ausgewählte Elemente“; OK übernimmt sie.
- **„Nach Begrenzung auswählen“:** Du legst mit „Schwerpunkt“ (ein Körper), „Begrenzungsform“ (Quader, Zylinder oder Kugel, mit Griffen) und „Auswahltyp“ eine Form fest. Die Maße stehen in Feldern: beim Quader „X“, „Y“, „Z“, beim Zylinder „X-Achse“ und „Radius“, bei der Kugel „Radius“. Der „Auswahltyp“ ist „Innere Begrenzung“ (nur, was ganz in der Form liegt) oder „Äußere Begrenzung“ (nur, was ganz außerhalb der Form liegt). Der Haken „Geschnitten“ nimmt zusätzlich Körper mit, die die Form nur schneiden. Die Auswahl folgt der Form.
- **„Auswahl nach Größe“:** wählt Körper, deren Größe zwischen „Min“ und „Max“ liegt (Felder „Min“ und „Max“).
- **„Auswahl invertieren“:** wählt statt der gewählten Elemente alle anderen der gleichen Art. Ist nichts gewählt, wird alles Sichtbare gewählt: Körper und Skizzen mit Inhalt, keine Konstruktionsgeometrie und keine Leinwände.
- **„Anfangsknoten und Umgrenzung“:** Mit den Feldern „Umgrenzung“ und „Ausgangsfläche“ und dem Knopf „Aktualisieren“ wählst du von einer Fläche aus alle zusammenhängenden Flächen bis zur Umgrenzung. OK legt daraus einen Auswahlsatz an.

**Suchen aus dem Menü.** Im Markierungsmenü und im Kontextmenü der Browserzeilen und der Zeitleiste stehen drei Befehle, die ein Element in den drei Bereichen zeigen:
- **„In Browser suchen“:** klappt den Browser bis zur Zeile auf und rollt hin; die Auswahl bleibt.
- **„In Fenster suchen“:** wählt das Element und passt die Ansicht darauf ein (ohne Animation).
- **„In Zeitachse suchen“:** wählt in der Zeitleiste den Schritt des Elements; bei Körpern die Kette bis zu ihrer Spitze. Grundebenen haben keinen Schritt.
Ohne Auswahl sind sie grau („Nichts ausgewählt“).

**Isolieren und Auswählbar.** „Isolieren“ (Körper) blendet alles andere aus: Körper, Skizzen, Konstruktionsgeometrie samt Benutzerkoordinatensystemen (BKS) und ihren Kindern, Leinwände und Grundebenen. „Isolierung aufheben“ stellt den alten Stand her, „Alle anzeigen“ schaltet alle Körper ein. „Auswählbar/Nicht auswählbar“ sperrt Körper, Skizzen, Konstruktionsobjekte und BKS gegen die Wahl in der Ansicht; die Kinder eines BKS (Ursprung, Achsen, Ebenen) folgen ihrem BKS. Im Browser bleibt alles wählbar. Beides ist ein Rückgängig-Schritt und wird mit dem Dokument gespeichert, im Dateiformat 43, aber nur, solange etwas gesperrt oder isoliert ist; sonst bleibt die Datei im alten Format (ein Dokument mit BKS also bei 41, eines mit einer Achse als Quelle bei 42).

## Ansicht und Navigation

Die 3D-Ansicht lässt sich bedienen wie in Fusion: mit Navigationsleiste, Ansichtswürfel, visuellen Stilen, benannten Ansichten und bis zu vier Ansichtsfenstern. Alles hier wirkt auf das **aktive Fenster**. Kamera, Stil und Fenster sind Sitzungszustand je Tab: Sie stehen nicht im Rückgängig und ändern das Dokument nicht. Ausnahmen stehen bei den benannten Ansichten.

- **Navigationsleiste:** Sie steht unten mittig im aktiven Fenster, auch in der offenen Skizze. Die Knöpfe in Fusion-Reihenfolge: Orbit (frei oder abhängig), Ausrichten nach, Pan, Zoom (Zoom oder Zoom-Fenster), Anpassen, Anzeigeeinstellungen (Visueller Stil, Kamera, Objektsichtbarkeit) und Ansichtsfenster. Dieselben Einträge stehen im Menü „Ansicht“.
- **Navigationswerkzeuge:** Orbit, Pan, Zoom, Zoom-Fenster und Ausrichten nach sind Werkzeuge der linken Maustaste. Solange eins aktiv ist, navigiert Linksziehen im Fenster, in dem du ziehst. Esc oder Rechtsklick beendet das Werkzeug. Ein offener Befehl mit Fenster bleibt dabei offen; Navigieren bricht keinen Befehl ab. In der offenen Skizze gilt das auch: Linksziehen navigiert, Esc oder Rechtsklick beendet nur das Werkzeug.
  - **Freier Orbit:** dreht wie ein Trackball um den Drehpunkt; „oben“ darf kippen. Umschalt und mittlere Taste drehen so, wie du es zuletzt im Orbit-Ausklapper gewählt hast. Ab Werk ist „frei“ gewählt.
  - **Abhängiger Orbit:** dreht um die Welt-Z-Achse und die waagerechte Bildachse; „oben“ bleibt Z. So drehte die Ansicht vor Etappe 2.
  - **Um Punkt drehen:** Bei aktivem Orbit-Werkzeug setzt ein Klick auf Körper, Skizze oder Ebene den Drehpunkt (kleine Markierung). Ein Klick ins Leere setzt ihn zurück auf die Bildmitte. Er gilt auch für Umschalt und Mitte, bis er zurückgesetzt wird oder das Fenster eine Standardansicht anspringt. Der Punkt bleibt beim Drehen am Bildschirm stehen. Der Ansichtswürfel dreht immer um das Ziel.
  - **Orbitmittelpunkt festlegen und zurücksetzen:** setzt und entfernt denselben Drehpunkt ohne Orbit-Werkzeug. Beide stehen im Rechtsklickmenü der Ansicht, wenn nichts gewählt ist, und in der Befehlsbox; Tasten gibt es ab Werk keine, in den Einstellungen sind sie belegbar. Nach „festlegen“ setzt der nächste Klick auf Körper, Skizze oder Ebene den Punkt. Ein Klick ins Leere wartet weiter, Esc bricht ab; in beiden Fällen bleibt der bisherige Punkt. „Zurücksetzen“ ist grau, solange keiner gesetzt ist.
  - **Pan und Zoom:** wie mittlere Taste und Rad, nur mit links gezogen (Zoom: nach oben ziehen = näher).
  - **Mausrad:** Es zoomt auf den Zeiger: Was darunter liegt, bleibt dort. Nach vorn drehen zoomt heraus, nach hinten hinein, wie in Fusion. In „Datei → Einstellungen …“ dreht „Zoomrichtung umkehren“ das um; der Haken gilt auch für Zeichnungen und Plug-in-Flächen. Strg und Rad (so kommt das Spreizen auf dem Touchpad an) vergrößert immer beim Drehen nach vorn.
  - **Zoom-Fenster:** Du ziehst ein Rechteck auf; der Ausschnitt füllt danach das Fenster. Das Werkzeug bleibt aktiv bis Esc oder Rechtsklick.
  - **Ausrichten nach:** Wähle eine ebene Fläche, Konstruktionsebene oder Skizze; die Kamera blickt senkrecht darauf und passt auf die Auswahl ein. „Oben“ ist die nächstliegende Bildachse. Ist schon etwas Passendes gewählt, wirkt der Befehl sofort. In der offenen Skizze richtet er auf die Skizze aus.
  - **Anpassen:** Taste **F6**, Doppelklick mit der mittleren Taste oder der Knopf in der Leiste. In der offenen Skizze gilt dieselbe Belegung für die Aktion „Anpassen (Skizze)“, auf dem Zeichnungsblatt für „Anpassen (Zeichnung)“. In einem Plug-in-Flächen-Tab gilt F6 nicht.
- **Kameraart (je Fenster):** Orthogonal (parallel), Perspektive und Perspektive mit orthogonalen Flächen. Bei der letzten ist die Kamera parallel, solange du genau auf eine Würfelfläche blickst (die sechs Normalansichten, auch über Ausrichten nach oder Würfelklick), sonst perspektivisch. Neue Dokumente beginnen orthogonal, wie in Fusion. Die Auswahl und die Linien (Skizzen, Kanten) folgen der Kameraart.
- **Visueller Stil (je Fenster):** sechs Stile wie in Fusion. Ab Werk gilt „Nur schattiert mit sichtbaren Kanten“.
  - Schattiert: Flächen ohne Kanten.
  - Schattiert mit verdeckten Kanten: Flächen und Kanten; verdeckte Kanten gestrichelt und gedämpft.
  - Nur schattiert mit sichtbaren Kanten: Flächen und sichtbare Kanten.
  - Drahtkörper: nur Kanten, auch verdeckte durchgezogen.
  - Drahtkörper mit verdeckten Kanten und Drahtkörper nur aus sichtbaren Kanten: verdeckte Kanten gestrichelt oder weggelassen.
  - In allen drei Drahtkörper-Stilen sind die Kanten im dunklen Design hell. Zylinder, Kugel und Torus zeigen ihren Umriss. Skizzen, Raster und Ebenen hinter einem Körper bleiben sichtbar.
  - Im Drahtkörper färben Analysen (Zebra, Krümmung und so weiter) nichts; der Analysedialog weist darauf hin. Hover und Auswahl einer Fläche heben ihre Kanten hervor. Gewählt wird weiter über die Tiefe der unsichtbaren Flächen.
  - Skizzen, Ebenen, Achsen, Raster, Profile und Messanzeigen bleiben in allen Stilen, wie sie sind.
- **Würfelmenü (Rechtsklick auf den Würfel):** „Zurück zur Startseite“; die drei Kameraarten; „Aktuelle Ansicht als Ausgangsansicht festlegen“ mit Anpassen oder Fester Abstand; „Ausgangsansicht zurücksetzen“ (Werkseinstellung: isometrisch, Anpassen); „Aktuelle Ansicht festlegen als Vorderseite“ und „… als Oberseite“; „Vorderseite zurücksetzen“. Beim Festlegen der Vorderseite wird die Blickrichtung auf die nächste Weltachse gerundet. Die Würfelflächen, die sechs Standardansichten und die benannten Ansichten Oben, Vorne und Rechts folgen der neuen Orientierung; Modell und Welt-Achsen ändern sich nicht. Das Fenster, auf dem du klickst, wird aktiv.
- **Benannte Ansichten:** Im Baum steht der Ordner „Benannte Ansichten“ vor „Ursprung“ (er startet eingeklappt). Er enthält Oben, Vorne, Rechts und die Ausgangsansicht (fest, nicht löschbar) und deine eigenen Ansichten.
  - Rechtsklick auf den Ordner: „Neue benannte Ansicht“ speichert die Kamera des aktiven Fensters samt Kameraart als „Benannte Ansicht1“, „Benannte Ansicht2“ … (kleinste freie Zahl).
  - Rechtsklick auf eine Ansicht oder Doppelklick: „Anwenden“. Bei eigenen Ansichten auch „Umbenennen“ und „Löschen“, bei der Ausgangsansicht „Aktuelle Ansicht als Ausgangsansicht festlegen“. Leere, doppelte oder zu lange Namen lehnt das Programm ab. Bei einer schreibgeschützten Version sind die ändernden Einträge gesperrt.
  - Jeder dieser Befehle und das Festlegen oder Zurücksetzen von Ausgangsansicht und Vorderseite ist ein eigener Rückgängig-Schritt.
  - **Datei:** Benannte Ansichten, die Ausgangsansicht und die Vorderseite werden mit dem Dokument gespeichert, und zwar im Dateiformat 40, aber nur, wenn sie von der Vorgabe abweichen. Sonst bleibt die Datei im alten Format. Ältere Programme lehnen Dateien im neuen Format mit der bekannten Meldung ab.
  - Die Vorschau eines Projekts nutzt die Ausgangsansicht des Dokuments, wenn eine festgelegt ist.
- **Ansichtsfenster:** Unter „Ansichtsfenster“ (Leiste und Menü „Ansicht“) wechselst du zwischen **Einzelne Ansicht** und **Mehrere Ansichten** (2×2, vier gleich große Fenster mit 1 Pixel Trennlinie). Umschalt+1 wechselt hin und her.
  - Die Startbelegung: links oben Oben, rechts oben die Kamera der einzelnen Ansicht (sie bleibt aktiv), links unten Vorne, rechts unten Rechts (die drei Standardansichten orthogonal, im selben Maßstab und auf dieselbe Mitte ausgerichtet). Alle Fenster haben zuerst den Stil der einzelnen Ansicht. Ziehbare Trenner gibt es nicht.
  - Jeder Druck einer Maustaste in ein Fenster macht es aktiv. Das aktive Fenster hat bei vier Fenstern einen Rahmen in Akzentfarbe. Der erste Druck in ein inaktives Fenster aktiviert es nur; Griffe und Eingabefelder (Skizze, Extrusion) zeichnen und greifen nur im aktiven Fenster.
  - Jedes Fenster hat seine eigene Kameraart, seinen Stil und Drehpunkt. Ansichtswürfel, Home-Knopf und Navigationsleiste stehen nur im aktiven Fenster. Auswahl, Hervorhebung, Dialoge und Vorschauen gelten für alle; Fenster-, Freihand- und Malauswahl bleiben im Fenster, in dem sie begonnen haben. Das Messoverlay zeichnet in allen Fenstern.
  - **Ansichten synchronisieren** (ab Werk an): Pan und Zoom in einer der drei Standardansichten wirken auch auf die beiden anderen (gleicher Weltvektor, gleicher Maßstabsfaktor). Das Fenster der einzelnen Ansicht bleibt frei. Drehen, Anpassen, Ausgangsansicht, Ausrichten nach und Würfelklicks bleiben je Fenster.
  - **Ansichten zurücksetzen:** stellt die vier Fenster auf die Startbelegung und passt ein.
  - Die Fensteranordnung wird nicht gespeichert. Beim Öffnen einer Skizze gilt die Einpassung im aktiven Fenster; die anderen Fenster zeigen die Skizze mit. „Slice“ schneidet in allen Fenstern dieselbe Seite weg.
- **Tasten:** Ab Werk belegt sind Anpassen (F6 und Doppelklick Mitte) und der Wechsel zwischen einer und mehreren Ansichten (Umschalt+1) sowie die Mausgesten Mitte, Umschalt und Mitte und Rad. Alle anderen Ansichtsbefehle haben keine Vorgabetaste, wie in Fusion; du kannst sie in „Datei → Einstellungen …“ belegen. Neu ist die Bindungsart **Doppelklick**, die ein Mausknopf-Doppelklick belegt.

## Feature-Baum

Alles, was du baust, steht als Liste von Schritten im Dokument: Quader, Skizze, Extrusion, Drehung, Kombinieren, Verschiebung. Die Reihenfolge ist die Reihenfolge der Entstehung. Der Feature-Baum links zeigt eine Zeile je Körper (mit Auge und Farbquadrat), dazu die Ordner Skizzen, Zeichnungen und Ursprung; alle Schritte stehen in der Zeitleiste unten.

**Was geht**
- Zeitleiste: Jeder Schritt baut auf den früheren auf. Ein Schritt kann mit Rechtsklick umbenannt, bearbeitet oder gelöscht werden.
- Neuberechnung: Änderst du ein Maß (z. B. in einer Skizze oder die Höhe einer Extrusion), rechnen sich alle Schritte danach neu. Nur das, was sich wirklich ändert, wird neu gebaut.
- Feste Verweise: Eine Skizze auf einer Körperfläche oder eine projizierte Kante merkt sich die Fläche bzw. Kante und findet sie nach einer Änderung wieder; sonst bleibt die Kurve stehen und die Skizze zeigt eine Warnung.
- Unterdrücken: Ein Schritt lässt sich abschalten. Schritte, die von ihm abhängen, werden dann übersprungen.
- Zurückrollen: Die Zeitleiste hat einen Marker für das ganze Dokument (siehe „Zeitleiste“); „Zum Ende der Zeitleiste“ im Menü „Bearbeiten“ holt alles zurück.
- Löschen mit Folgen: Beim Löschen zeigt das Programm, welche weiteren Schritte davon betroffen sind, und fragt nach.
- Fehler stehen an dem Schritt, der sie auslöst. Alles davor bleibt benutzbar; Schritte, die davon abhängen, werden übersprungen.

- Beim Skizzieren: Der Baum bleibt bedienbar. Ein Klick auf eine Achse, einen Punkt oder eine Skizze projiziert sie, wenn „Projizieren“ gewählt ist. Ändert eine Aktion die Körper (Entfernen, Verschieben, Skalieren, Ausrichten) oder legt sie eine neue Skizze an, stellt das Programm die offene Skizze vorher fertig.

**Was (noch) nicht geht**
- Die Ebene einer Skizze lässt sich mit „Skizzenebene neu festlegen“ ändern (nicht auf Features nach der Skizze).
- Ein Körper lässt sich nicht nachträglich vor eine Skizze setzen, die ihn braucht.
- Verschiebst du einen Körper im Eigenschaftenfenster, kommt ein neuer Schritt ans Ende; Skizzen und Extrusionen davor ziehen nicht mit. Änderst du dagegen die Maße des Quaders selbst, folgen sie.
- Die Oberfläche des Feature-Baums wurde zuletzt von Hand durchgespielt (mit `tools/gui-drive.ps1`): Quader anlegen und ändern, Skizze auf einer Fläche, Extrusion, Vereinigen, Unterdrücken, Zurückrollen, Löschen mit Rückfrage und Position ziehen liefen ohne Absturz. Rotation und Fehlerfälle wurden nur durch automatische Tests geprüft.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Nach Teilprojekt 5 (Feature-Baum)“.

## Zeitleiste

Unten im Fenster, über dem Befehlsfeld, steht die Zeitleiste: ein Eintrag je Schritt des Dokuments, links alt, rechts neu. Es gibt eine Leiste und einen Marker für das ganze Dokument. Schritte, die Körper erzeugen oder ändern, tragen die Farbe ihres Körpers (wie das Farbquadrat in der Baumzeile); Skizzen, Ebenen und Leinwände sind grau. Der Text „Schritt n von m“ zeigt, wo der Marker steht. Das Programm läuft unter Windows und Ubuntu; die Zeitleiste verhält sich auf beiden gleich.

- **Marker:** Die senkrechte Linie mit dem Griff zeigt, bis wohin gerechnet wird. Zieh sie mit der Maus (sie rastet an jeder Lücke ein, bis ganz ans Ende), nimm die Knöpfe (Anfang, einen Schritt zurück, Abspielen, einen Schritt vor, Ende) oder die Pfeiltasten. Rechtsklick auf einen Schritt → „Marker hierhin“ setzt den Marker direkt hinter ihn. Schritte hinter dem Marker sind abgeblendet und werden nicht berechnet; im Baum steht ein solcher Körper als „nicht berechnet“. Jede Bewegung ist ein Rückgängig-Schritt.
- **Einfügen:** Ein neuer Schritt (Werkzeug, Import, Plug-in) entsteht direkt vor dem Marker; der Marker rückt dahinter. Steht der Marker mitten im Verlauf und der neue Schritt ändert einen Körper (Verschieben, Verrunden, Vereinigen), arbeiten die späteren Schritte, die diesen Körper brauchten, mit dem neuen Stand weiter, wie in Fusion. Das ist ein Rückgängig-Schritt. Es gibt keine Sperre mehr: Auf jedem sichtbaren Körper kannst du aufbauen. Scheitert ein späterer Schritt, steht er rot mit Meldung da; Rückgängig hilft. Startest du einen neuen Befehl, während du einen Schritt bearbeitest, endet die Bearbeitung: Ein offenes Fenster schließt wie mit „Abbrechen“, eine bearbeitete Skizze wird fertig gestellt und behält ihre Änderungen. Der neue Schritt kommt dorthin, wo der Marker vorher stand. Gewählte Körper gelten in ihrem Stand dort; gibt es einen davon nicht mehr, nennt ihn ein Hinweis.
- **Bearbeiten:** Doppelklick auf einen Schritt (oder Rechtsklick → „Bearbeiten“) öffnet seine Einstellungen; eine Skizze öffnet sich zum Bearbeiten. Der Marker springt dabei vorübergehend hinter den Schritt (bei „Verschieben/Kopieren“, „Ausrichten“, „Maßstab“ und „Schale“ davor, denn dort zählt der Körper vor dem Schritt) und kehrt mit OK oder Abbrechen zurück. Strg+Z bricht zuerst Laufendes ab (offenes Bearbeiten, einen Plug-in-Dialog, ein Ziehen) und macht erst dann Rückgängig.
- **Umordnen:** Zieh einen Schritt an eine andere Lücke. Das geht nur, wenn der Marker am Ende steht (sonst sagt die Statuszeile, was zu tun ist), keine Skizze und kein Dialog offen ist und die Version nicht schreibgeschützt ist. Eine Einfügelinie zeigt das Ziel: in der Akzentfarbe, wenn es erlaubt ist; rot mit Mauszeiger „verboten“ und einem Tooltip mit dem Grund, wenn nicht. Verboten ist: ein Schritt vor einen Schritt, von dem er abhängt (auch eine Projektion vor ihre Quelle), ein Schritt hinter einen, der von ihm abhängt, und ein Schritt, der einen Körper liest, hinter den Schritt, der diesen Körper verbraucht (und umgekehrt). Ist der Schritt Teil der Auswahl, wandert die ganze Auswahl zusammenhängend mit. Loslassen auf erlaubtem Ziel ist ein Rückgängig-Schritt; auf verbotenem Ziel, mit Esc oder Rechtsklick geschieht nichts. Schritte, die danach scheitern, werden rot.
- **Mehrfachauswahl:** Strg-Klick und Umschalt-Klick. Löschen und Unterdrücken wirken auf alle gewählten Schritte in einem Rückgängig-Schritt; das Programm fragt vorher nach Abhängigen.
- **Gruppen:** Rechtsklick auf zusammenhängend gewählte Schritte → „Gruppe erstellen“ (Name „Gruppe1“, „Gruppe2“ …, sofort umbenennbar). Plus und Minus klappen die Gruppe auf und zu; zugeklappt ist sie ein Eintrag, der den schlimmsten Fehler ihrer Mitglieder anzeigt und beim Überfahren die Mitglieder nennt. Der Marker steht nie in einer zugeklappten Gruppe: Landet er in einer, klappt sie auf (auch nach Rückgängig und Wiederherstellen); solange er innen steht, lässt sie sich nicht zuklappen. Schritt vor, zurück und Abspielen springen über eine zugeklappte Gruppe. Steht der Marker zwischen zwei Mitgliedern, wird ein neuer Schritt Mitglied; am Rand bleibt er außerhalb. Eine Gruppe lässt sich nicht in eine andere stecken. „Löschen“ an der Gruppe fragt: „Nur Gruppe löschen“ (die Schritte bleiben), „Gruppe und Inhalt löschen“ oder „Abbrechen“. „Unterdrücken“ an der Gruppe wirkt auf alle Mitglieder in einem Schritt. Eine Gruppe wandert beim Ziehen als Einheit mit, wenn alle ihre Mitglieder gewählt sind; lose Schritte daneben bleiben lose, und der Kopf einer aufgeklappten Gruppe zieht alle Mitglieder. Ein Schritt in der Klammer wird Mitglied; ein Randmitglied lässt sich nach außen ziehen und verlässt damit die Gruppe. Eine Gruppe wird nur durch Löschen leer, nie durch Ziehen. Der Klappzustand gilt je Tab und wird nicht gespeichert.
- **Tasten:** Marker zum Anfang, einen Schritt zurück, einen Schritt vor, Marker zum Ende, Abspielen oder Anhalten, Marker hinter den gewählten Schritt und Gruppe erstellen lassen sich in den Einstellungen belegen; sie haben keine Vorgabetaste (Fusion hat auch keine). Fest sind nur die Pfeiltasten am Marker.
- **Dateiformat:** Dokumente mit mindestens einer Gruppe speichert das Programm im Format 28; ältere Programmversionen melden dann „zu neu“. Alle anderen bleiben bei ihrer bisherigen Nummer, Byte für Byte wie vorher. Dateien aus älteren Versionen mit Rückrollstellen (Format 11) lassen sich öffnen: Alle Körper werden ganz berechnet, ein Hinweis sagt das, und beim nächsten Speichern verschwinden die Rückrollstellen auch in der Datei.
- **Durchsichtigkeit:** Unter „Datei → Einstellungen …“ stellst du die „Durchsichtigkeit der Panels“ ein (0 bis 80 %). Der Feature-Baum bleibt dabei lesbar, die Schrift wird bei hoher Durchsichtigkeit kräftiger.

Einzelheiten und offene Punkte: `docs/superpowers/offene-punkte.md`, Abschnitt „Zeitleiste“.

## Speichern, Projekte und Versionen

Deine Arbeit bleibt jetzt erhalten. Gespeichert wird die Liste der Schritte aus dem Feature-Baum; beim Öffnen rechnet das Programm daraus alles neu.

**Wo die Dateien liegen**
- Alles liegt in einem normalen Ordner auf deiner Festplatte, dem **Projektverzeichnis**. Vorgegeben ist `Dokumente\PlanoraCAD`. Ändern kannst du es mit „Datei → Einstellungen …“ und „Projektverzeichnis ändern …“: Du wählst einen Ordner (mit „Diesen Ordner wählen“), „Abbrechen“ ändert nichts. Das Programm merkt sich die Wahl. Dabei wird nichts verschoben oder kopiert: Die Projekte im alten Verzeichnis bleiben dort liegen und sind wieder da, wenn du zurückwechselst. Der Wechsel geht nur, solange kein gespeichertes Dokument offen ist (sonst erscheint ein Hinweis) und keine Rückfrage auf dem Bildschirm steht.
- Neben dem Knopf steht **„Name für Zeichnungen“**: Dieser Name steht in neuen Zeichnungen unter „Erstellt“. Ab Werk ist das Feld leer, und das Programm liest nie deinen Windows-Benutzernamen. Gespeichert wird, sobald du das Feld verlässt (etwa mit Enter) oder das Fenster schließt. Zeichnungen, die es schon gibt, behalten ihren Eintrag.
- Ein **Projekt** ist ein Ordner direkt darin. Darin kannst du beliebig viele **Ordner** anlegen und verschachteln. Ein **Dokument** ist ein Ordner mit der Endung `.pcad`; darin liegen die Versionen als einzelne Textdateien. Du kannst das ganze Projektverzeichnis also einfach kopieren oder sichern.
- Gelöschte Projekte, Ordner und Dokumente landen im Ordner `.papierkorb` im Projektverzeichnis und werden vom Programm nie endgültig gelöscht. Gelöschte Versionen und Zweige im Reiter „Versionen“ sind dagegen nach der Rückfrage endgültig weg.

**Speichern und Versionen**
- Mit „Datei → Speichern“ (Strg+S) legst du eine **neue Version** an; dabei kannst du einen Kommentar eintragen. Frühere Versionen bleiben unverändert erhalten.
- Ein neues Dokument heißt „Unbenannt 1“. Beim ersten Speichern wählst du Projekt, Ordner und Namen. „Speichern unter …“ legt ein eigenes neues Dokument an.
- Ein „●“ am Tab zeigt, dass es ungespeicherte Änderungen gibt. Beim Schließen eines Tabs oder des Programms fragt PlanoraCAD nach (Speichern, Verwerfen, Abbrechen). Eine gerade offene Skizze wird beim Speichern mitgenommen.
- Der Reiter „Versionen“ im rechten Feld (neben „Eigenschaften“; ein- und ausblenden mit „Ansicht → Versionen“) listet alle Versionen des Dokuments mit Nummer, Zweig, Zeit (deine Ortszeit, mit Sommerzeit) und Kommentar. Ein Doppelklick öffnet eine alte Version **nur zum Ansehen** in einem eigenen Tab („Name · v1“); dort lässt sich nichts ändern.
- Per Rechtsklick auf eine Version kannst du sie **wiederherstellen** (sie wird als neueste Version noch einmal gespeichert, nichts geht verloren), von ihr aus einen **Zweig abzweigen** (eine Variante mit eigenem Namen), den Kommentar ändern oder eine Version bzw. einen Zweig löschen, solange keine andere Version darauf aufbaut.
- Speicherst du ein Dokument, das auf einer älteren Version beruht, fragt das Programm nach dem Namen eines neuen Zweigs, damit nichts überschrieben wird.
- Zusammenführen von Zweigen gibt es noch nicht.

**Mehrere Dokumente und Absicherung**
- Mehrere Dokumente können gleichzeitig in Tabs offen sein. Zum Öffnen und Verwalten gibt es das Fenster „Projekte“ (Menü „Datei → Projekte …“ oder Strg+O). Das Feld „Projekte“ links im Hauptfenster gibt es nicht mehr; links bleibt der Feature-Baum.
- **Das Fenster „Projekte“** öffnet in der Mitte, ist etwa halb so breit wie das Programmfenster und bleibt offen, solange du es nicht schließt. Du kannst dabei weiterarbeiten. Es hat zwei Ebenen: zuerst eine Kachel je Projekt, nach einem Doppelklick auf ein Projekt dessen Ordner und Dokumente. Der Pfad oben („Projekte“, dann der Name, getrennt durch kleine Pfeile) und der Pfeil nach links davor führen zurück; ein Doppelklick auf einen Ordner geht hinein. Speicherst du ein Dokument, während das Fenster offen ist, zeigt seine Kachel gleich die neue Version.
- Jede Kachel zeigt eine Miniatur der Körper, den Namen, „Geändert“ mit Datum und Uhrzeit in deiner Ortszeit und „Version n“. Bei Projekten steht dahinter die Zahl der Dokumente. Datum und Version eines Projekts kommen von dem Dokument darin, das zuletzt gespeichert wurde, und zwar vom aktuellen Stand des Zweigs, an dem du arbeitest. Dokumente, die sich nicht lesen lassen, werden mitgezählt, geben aber kein Datum.
- Ein Doppelklick auf ein Dokument öffnet es in einem Tab; das Fenster bleibt offen. Ist es schon offen, wird sein Tab nur nach vorn geholt. Mit der Tab-Taste kommst du auf jede Kachel (ein Rahmen zeigt, wo du bist), Enter öffnet. Ein Rechtsklick auf eine Kachel bietet Umbenennen, Verschieben (nicht bei Projekten) und Löschen, mit den gewohnten Rückfragen.
- „Neues Projekt“ legt ein Projekt an. Innerhalb eines Projekts oder Ordners gibt es „Neuer Ordner“ und „Neues Dokument“. Ein neues Dokument ist sofort da: Es wird als Version 1 gespeichert und in einem Tab geöffnet. „Aktualisieren“ unten liest alles noch einmal ein. „Projektverzeichnis …“ führt zu den Einstellungen.
- **Miniaturen:** Das Programm malt sie im Hintergrund, die sichtbaren zuerst. Bis eine fertig ist, steht „Wird gerade erzeugt …“, das Fenster bleibt dabei bedienbar. Dafür legt es neben `dokument.json` zwei Zusatzdateien an: `vorschau.png` und `vorschau.json`. Es gibt nur eine Miniatur je Dokument, für die aktuelle Version und das aktuelle Design (hell oder dunkel). Die beiden Dateien gehören nicht zu den Versionen. Du kannst sie jederzeit löschen oder beim Sichern weglassen; das Programm macht sie wieder neu. Ist ein Dokument zu groß für eine Miniatur, steht „Miniatur zu aufwendig“. Ist das Malen früher einmal abgestürzt, steht „Miniatur nicht möglich“, bis es eine neue Version gibt.
- Ein Dokument kann nur von einem Programm zur gleichen Zeit geändert werden. Ist es schon gesperrt, fragt PlanoraCAD sofort, noch vor dem Rechnen, ob du die Sperre übernehmen willst.
- Alle zwei Minuten sichert das Programm geänderte, schon gespeicherte Dokumente automatisch (das ist keine neue Version). Nach einem Absturz bietet es beim nächsten Öffnen an, diesen Stand zurückzuholen oder zu verwerfen. Wählst du beim Schließen oder Beenden in der Frage „Änderungen speichern?“ „Verwerfen“, löscht das Programm auch diese Sicherung; beim nächsten Öffnen wird dann nichts angeboten.
- Beschädigte oder zu neue Dateien werden mit einer Meldung abgelehnt; das geöffnete Dokument bleibt dabei unverändert.

**Was (noch) nicht geht**
- Kein Zusammenführen von Zweigen, kein Teilen über das Internet, die Kameraansicht wird nicht gespeichert.
- Im Fenster „Projekte“ gibt es keine Suche, keine Sortierung, keine Mehrfachauswahl und kein Ziehen mit der Maus; Pfeiltasten gehen nicht (Tab und Enter schon). Pro Ebene zeigt es höchstens 500 Kacheln. Große Dokumente brauchen für ihre Miniatur etwas länger oder bekommen keine. Das Datum auf Zeichnungsblättern und in der PDF ist weiter der Tag nach Weltzeit (UTC), nicht der nach Ortszeit.
- Unbenannte Dokumente (noch nie gespeichert) haben keine Autosicherung.
- Umbenennen, Verschieben und Löschen im Fenster „Projekte“ geht nur, wenn die betroffenen Dokumente geschlossen sind („Bitte zuerst die betroffenen Dokumente schließen.“). Verschoben wird über ein Auswahlfenster, nicht durch Ziehen.

**Handprüfung:** Am 11.10.2026 von Hand im echten Fenster geprüft (mit `tools/gui-drive.ps1`): Projekt anlegen, Quader anlegen, Strg+S und „Speichern unter“, zweite Version mit Kommentar, Versionen-Panel, alte Version öffnen (schreibgeschützt, Menüs ausgegraut), Wiederherstellen, Fenster-× mit ungespeicherten Änderungen (Rückfrage, das Programm bleibt offen), „Speichern“ in der Rückfrage beendet das Programm und gibt die Sperre frei, Neustart und Öffnen aus dem Projekt-Panel (der Stand ist vollständig da), × ohne Änderungen schließt sofort. Nicht von Hand geprüft (nur durch automatische Tests ohne Fenster): Abzweigen mit Zweignamen-Fenster, Zweig oder Version löschen, Kommentar ändern, Ordner anlegen, umbenennen, verschieben und löschen im Projekt-Panel, Autosicherungs-Angebot nach einem Absturz, Sperre übernehmen, Schließen bei minimiertem Fenster, mehrere Tabs mit mehreren Dokumenten.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 6 – Speichern und Projekte“.

## Rückgängig und Wiederherstellen

Jede Änderung am Dokument lässt sich zurücknehmen und wieder herstellen: Körper anlegen, verschieben, verrunden, löschen, umbenennen, unterdrücken, Skizzen, Zeichnungen mit Ansichten, Maßen, Positionsnummern, Schnitten und Blattangaben.

**Bedienung**
- **Tasten:** Strg+Z nimmt den letzten Schritt zurück. Strg+Umschalt+Z oder Strg+Y holt ihn wieder.
- **Menü „Bearbeiten“:** ganz oben „Rückgängig: …“ und „Wiederherstellen: …“, mit dem Namen der Aktion, zum Beispiel „Rückgängig: Quader anlegen“. Gibt es nichts zu tun, ist der Eintrag grau, und der Hinweis sagt es.
- **Zwei Knöpfe** im oberen Feld, gleich neben den Menüs. Sie gehen in jeder Ansicht: 3D, Zeichnung und Skizze.
- Nach dem Klick oder der Taste steht unten in der Statuszeile, was zurückgenommen wurde. Der Hinweis bleibt, bis du den nächsten Schritt machst.

**Was ein Schritt ist**
- Eine Aktion ist ein Schritt, auch wenn das Programm dabei mehrere Dinge ändert. „Löschen mit Folgen“ zum Beispiel nimmt ein einziges Rückgängig wieder ganz zurück.
- Ziehen mit der Maus ist ein Schritt, vom Anfassen bis zum Loslassen. Das gilt für das Feld „Position“, für Ansichten, Maßlinien und Positionsnummern im Blatt und für Punkte in der Skizze. Eine Zahl in ein Feld zu tippen ist ein Schritt, auch wenn man Zeichen für Zeichen tippt.
- Nach einem Rückgängig löscht jede neue Aktion die Liste der Schritte zum Wiederherstellen.
- Jeder Tab hat seinen eigenen Verlauf. Es bleiben die letzten 100 Schritte (oder weniger, wenn der Speicher dafür nicht reicht: etwa 200 MB). Die ältesten fallen ohne Meldung heraus.

**Skizze**
- Solange eine Skizze offen ist, gilt Rückgängig nur für die Skizze, und das Dokument bleibt, wie es ist. Jedes gezeichnete Element, jede Abhängigkeit und jedes Ziehen eines Punktes ist ein Schritt.
- Der erste Klick einer Linie ist noch kein Schritt, er gehört zur Linie. Ist ein Klick offen, nimmt das erste Rückgängig nur diesen Klick zurück.
- „Skizze fertig stellen“ ist danach ein Schritt im Dokument. Rückgängig nimmt die ganze Skizze auf einmal zurück.

**Der Punkt „ungespeichert“**
- Der Punkt am Tab folgt dem Verlauf. Gehst du nach dem Speichern zurück, erscheint er. Gehst du zurück bis zum gespeicherten Stand, verschwindet er wieder.
- Eine Skizze nur zu öffnen setzt den Punkt nicht (wie Fusion). Er erscheint erst, wenn du in ihr etwas änderst.
- Rückgängig geht auch nach dem Speichern noch. Der Verlauf wird aber nicht mit der Datei gespeichert; nach einem Neustart ist er leer.
- Ist ein Tab nach Rückgängig wieder so wie gespeichert, löscht das Programm seine Sicherung zwischendurch, damit beim Öffnen nichts Überholtes angeboten wird.

**Was dabei passiert**
- Kamera und Hell oder Dunkel bleiben. Ein gewählter Körper bleibt gewählt, solange es ihn gibt. Eine gewählte Fläche oder Kante wird abgewählt, wenn sich das Modell ändert. Bei Schritten, die nur die Zeichnung betreffen, bleibt auch sie.
- Offene Fenster (zum Beispiel „Quader erzeugen“ oder „Ändern“) werden geschlossen, wenn du Rückgängig über das Menü oder die Knöpfe benutzt. Was du darin noch nicht übernommen hattest, ist weg.
- Die Tasten sind gesperrt, solange du in ein Feld tippst (dort gilt das Rückgängig des Feldes), ein Fenster oder eine Rückfrage offen ist, die Maustaste gedrückt ist oder eine Datei exportiert wird. Menü und Knöpfe gehen auch bei offenem Fenster und schließen es. Beim Export sind sie gesperrt.
- Während „Skizze erstellen“ oder „Skizzenebene neu festlegen“ auf eine Ebene oder Fläche wartet, ruhen Rückgängig und Wiederherstellen ganz (Tasten, Menü und Knöpfe), wie in Fusion während eines Befehls. Erst wählen oder mit Esc abbrechen.
- Die Umschalttasten zählen genau: Strg+Alt+Z oder Strg+Umschalt+N lösen nichts aus.
- Die Namen der Aktionen erkennt das Programm am Unterschied zwischen vorher und nachher. Sie stimmen fast immer. Wenn mehrere Dinge in einem Schritt zusammenfallen, gilt eine feste Reihenfolge; ist nichts Passendes dabei, heißt der Schritt „Ändern“. Zwei Eigenheiten: Ändert man einen Maßwert in einer Skizze, heißt der Schritt „Skizze ändern“ (nicht „Maß ändern“). Spiegelt man eine einzelne Kurve, heißt der Schritt nach der Kurve (zum Beispiel „Kreis zeichnen“).
- Ist das Zurückholen eines Schrittes einmal nicht möglich, bleibt das Dokument unverändert, es kommt die Meldung „Rückgängig ist nicht möglich.“ (bzw. „Wiederherstellen ist nicht möglich.“), und nur dieser Schritt fällt aus dem Verlauf. Das sollte nicht vorkommen.
- Wie lange es dauert: Ein Schritt im Modell rechnet das Dokument neu, wie beim Öffnen. Bei einem schweren Beispielmodell (37 Einträge im Baum, Netz-Körper mit 200 000 Dreiecken, Zeichnung mit sechs Ansichten) dauerte das im Release-Build etwa 0,23 bis 0,29 Sekunden. Ein Schritt, der nur die Zeichnung betrifft, rechnet nichts neu.

**Grenzen**
- Der Verlauf liegt nur im Arbeitsspeicher: nicht in der Datei, nicht über einen Neustart, nicht zwischen Tabs.
- Nicht zurückgenommen werden Kamera, Auswahl, Ansichtseinstellungen, Export, Speichern, und das Öffnen, Neu-Anlegen oder Schließen von Tabs.
- Die Tab-Leiste rollt bei 1100 Pixel Fensterbreite, weil die zwei Knöpfe Platz brauchen: Das Symbol „Neu“ (+) steht dafür fest rechts neben der Leiste und bleibt immer sichtbar. Name und Schließkreuz des aktiven Tabs sind ab 1150 Pixel Breite immer ganz zu sehen (geprüft mit 1 bis 9 Tabs); darunter schließt Strg+W den aktiven Tab.
- Eine Skizze mit gleichem Inhalt, aber neuem Stand gilt als geändert; das kann einen überflüssigen Schritt ergeben.
- Fällt ein Schritt nach einem Fehler aus dem Verlauf, fasst der nächste Schritt danach zwei Änderungen zusammen.
- Die Grenze von etwa 200 MB ist geschätzt und zählt Netz-Körper nicht mit. Netze, die nur noch der Verlauf festhält (etwa nach mehrmaligem Importieren und Löschen großer Netze), können deutlich mehr Speicher belegen.
- Der Hinweis „Rückgängig: …“ in der Statuszeile gehört zum Tab: Wechselst du weg und zurück, steht er dort noch, bis du in diesem Tab den nächsten Schritt machst. Landet Rückgängig auf einem Stand mit einem fehlerhaften Eintrag im Baum, zeigt die Statuszeile statt des Hinweises dessen Fehler.

Einzelheiten und die Handliste: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt: Rückgängig und Wiederholen“.

## Parameter und Formeln

Statt jede Zahl einzeln einzutippen, gibst du einem Maß einen Namen und rechnest damit. Zum Beispiel „Breite = 40“, und das Loch ist immer „Breite / 4“ groß. Änderst du später die Breite, folgen alle Körper und Skizzen, die den Namen benutzen, in einem Zug.

**Das Fenster „Parameter“:** im Menü „Bearbeiten → Parameter …“. Jede Zeile hat Name, Formel, Wert (wird ausgerechnet), Art und Kommentar. „Zeile hinzufügen“ legt einen neuen Parameter an („Parameter1“, Formel „10“, Länge); „Zeile löschen“ entfernt ihn. Eine Änderung gilt, sobald du Enter drückst oder die Zeile verlässt, nicht bei jeder Taste.

**Arten:** „Länge“ (in mm), „Winkel“ (in Grad) und „Zahl“ (ohne Einheit, zum Beispiel ein Faktor). Ein Winkel passt nicht in ein Längenfeld und eine Länge nicht in ein Winkelfeld; das Programm sagt es dir. Eine reine Zahl passt überall hin. Namen beginnen mit einem Buchstaben oder „_“, danach Buchstaben, Ziffern und „_“ (Umlaute gehen), höchstens 64 Zeichen. Groß- und Kleinschreibung zählt beim Namen nicht: „Breite“ und „breite“ sind derselbe Name. Namen wie „sin“ oder „pi“ sind belegt.

**Was in eine Formel darf:** Zahlen, Namen anderer Parameter, die Zeichen `+ - * / ^` (hoch), Klammern, die Funktionen `sqrt` (Wurzel), `sin`, `cos`, `tan` (Winkel in Grad), `abs`, `min`, `max`, `round` und die Zahl `pi`. Beispiele:
- `Breite / 4`
- `sqrt(a^2 + b^2)` (Länge der Diagonale)
- `min(Breite; Tiefe) - 2*Wand`
- `Durchmesser / 2`
- `50 * sin(Winkel)`

**Komma:** Als Dezimalzeichen geht Komma oder Punkt (`2,5` und `2.5`). Ein Komma zwischen zwei Ziffern ist deshalb immer ein Dezimalkomma. Werte in einer Funktion trennst du mit Semikolon oder mit Komma und Leerzeichen: `min(1; 5)` oder `min(a, b)`. `min(1,5)` ist **ein** Wert (1,5), und das Programm meldet, dass „min“ mindestens zwei Werte braucht.

**Wo Formeln gehen:** in den Zahlenfeldern von Quader, Zylinder, Kugel und Kegel (Größe und Lage), bei der Extrusion in der Höhe, im Fenster „Verschieben/Kopieren“ in „Abstand X/Y/Z“, „X-/Y-/Z-Winkel“, „Abstand“, „Winkel“ und „Position X/Y/Z“, im Fenster „Maßstab“ in „Skalierungsfaktor“ und „X-/Y-/Z-Maßstab“, bei Rundung und Fase im Radius, in den Abständen und im Winkel, bei Netz-Körpern in Position und Maßstab (im Eigenschaftenfeld als Zeilen zum Tippen; die Drehung bleibt ein Ziehfeld) und in den Maßen der Skizze (Abstand, Radius, Durchmesser, Winkel, Achsen der Ellipse). Nicht dabei: die variable Rundung, das Feld „Position“ des gewählten Körpers (es zeigt die Ecke und legt Verschiebungen an; Formeln gehören in das Fenster „Verschieben/Kopieren“) und anzeigende Maße der Skizze (sie bestimmen nichts).

**Im Feld:** Tippst du eine Zahl, bleibt es eine Zahl. Tippst du einen Namen oder ein Rechenzeichen, wird es eine Formel. Das Feld zeigt dann „fx“ und daneben den berechneten Wert, zum Beispiel „= 10,00 mm“. Ein Mausklick auf „fx“ ersetzt die Formel durch ihren Wert. Mit der Tastatur ist „fx“ kein Halt: Tab springt vom einen Feld direkt ins nächste, Enter und Leertaste ändern eine Formel also nie aus Versehen. In Fenstern mit „Erzeugen“, „Übernehmen“ oder „OK“ gilt die Formel erst mit dem Knopf (oder Enter); der Wert daneben rechnet schon beim Tippen mit. In den Fenstern steht ein Hinweis mit den vorhandenen Namen („Namen: Breite, Tiefe …“). In der Liste der Skizzenmaße steht unter einem Maß mit Formel eine Zeile mit „fx“ und der Formel; die Zeichnung der Skizze zeigt den Wert. Tippst du in einem Feld mit Formel eine neue Zahl, entfällt nur diese Formel. Die anderen Felder behalten ihre.

**Wenn etwas nicht stimmt**
- Eine **ungültige Formel** (Tippfehler, unbekannter Name, ein Name, der im Kreis auf sich selbst zurückführt, Länge in einem Winkelfeld, Teilen durch null) wird abgelehnt. Es ändert sich nichts, die Meldung steht rot am Feld oder unter der Tabelle („Den Namen „Breit“ gibt es nicht.“).
- Eine **gültige Formel, die das Modell scheitern lässt** (zum Beispiel Breite 0, eine Rundung, die nicht mehr passt, eine Skizze ohne Lösung), wird übernommen. Der Eintrag im Baum zeigt dann seinen Fehler mit Meldung, abhängige Einträge werden übersprungen, und nichts Falsches wird gezeichnet. Rückgängig stellt alles wieder her.
- Eine Änderung an den Parametern ist **ein** Schritt im Verlauf („Parameter ändern“, „Parameter anlegen“, „Parameter löschen“). Strg+Z geht auch, solange das Fenster „Parameter“ offen ist und du nicht gerade in einem Feld tippst; das Fenster bleibt dabei offen und zeigt den alten Stand.

**Löschen, Ersetzen, Umbenennen**
- Ein Parameter, der irgendwo benutzt wird, lässt sich nicht löschen. Die Meldung nennt, wo: „Breite wird in Quader 1, Skizze 2 benutzt.“ Dazu gibt es „Durch den Wert ersetzen“: Alle Formeln, die den Namen nennen, bekommen seinen aktuellen Wert, dann wird der Parameter gelöscht. Das Modell bleibt dabei gleich, und es ist ein Schritt.
- „Durch den Wert ersetzen“ wird abgelehnt, wenn dadurch still ein anderes Modell entstünde. Skizzen sind streng: Hat eine Skizze, die den Parameter nennt, gerade einen Fehler, oder ließe sie sich ohne die letzte Formel nicht lösen, geht es nicht. Bei Körperfeldern lehnt das Programm nur ab, wenn die Formel selbst oder ihr Wert den Fehler macht. Die Meldung sagt, welcher Eintrag zuerst repariert werden muss.
- Beim **Umbenennen** ändert das Programm den Namen in allen Formeln mit. Rückgängig bringt Name und Formeln zusammen zurück.
- Solange eine **Skizze offen** ist, ist das Fenster „Parameter“ gesperrt („Beenden Sie zuerst die Skizze.“).
- Ändert sich ein Parameter, schließt ein offenes Fenster „… bearbeiten“ mit dem Hinweis „Der Dialog wurde geschlossen, weil sich Parameter geändert haben.“ Es hielte sonst alte Zahlen und würde beim Übernehmen Formeln verlieren. Die Fenster zum Erzeugen und für Rundungen bleiben offen.

**Datei:** Erst wenn ein Dokument Parameter oder Formeln enthält, wird es im Dateiformat 9 gespeichert; ältere Programmversionen melden dann „zu neu“. Dokumente ohne Parameter und Formeln bleiben im bisherigen Format, Byte für Byte. Ältere Dateien öffnen unverändert. Ist die Parametertabelle in einer Datei selbst kaputt (zum Beispiel zwei gleiche Namen oder ein Kreis), lehnt das Programm die Datei mit einer deutschen Meldung ab. Ist nur eine einzelne Formel an einem Körper kaputt, lädt die Datei, der Eintrag zeigt den Fehler, und das Feld behält den zuletzt gespeicherten Wert.

**Grenzen**
- Höchstens 500 Parameter; Namen bis 64 Zeichen, Kommentare bis 200 Zeichen, Formeln bis 200 Zeichen, Klammern höchstens 64 Ebenen tief.
- Eine Extrusion wählt ihr Profil über die Nummer. Ändert eine Parameteränderung die Reihenfolge der Profile in der Skizze, kann ein anderes Profil gewählt sein.
- Der Löser der Skizze startet von der gespeicherten Lösung. Ein großer Sprung eines Maßes kann eine andere Lösung wählen oder nicht zu einer Lösung kommen; dann zeigt die Skizze einen Fehler statt einer falschen Form. Flächen, die ein Feature an Punkten festmacht, können bei sehr großen Sprüngen verloren gehen.
- Eine Fase mit 179° ist als Zahl erlaubt, scheitert aber an einer rechtwinkligen Kante im Kernel (mit dessen Meldung).
- Zieht man einen Netz-Körper mit dem 3D-Griff entlang einer Achse, deren Position eine Formel hat, entfällt die Formel dieser Achse (der gezogene Wert gilt); die Formeln der anderen Achsen bleiben.
- Das Fenster „Parameter“ zeichnet bis 60 Zeilen alle Zeilen (mit Tab erreichst du jede). Darüber zeichnet es nur die sichtbaren, damit es flott bleibt; Tab führt trotzdem in die Nachbarzeile.
- Bei Winkeln, die keine runden Vielfachen sind (30°, 45°, 60°, 90° rechnen genau), und bei Potenzen rechnen sin, cos, tan und „^“ mit der Mathematikbibliothek des Betriebssystems; die letzte Stelle des Ergebnisses kann deshalb zwischen Betriebssystemen abweichen (auf demselben Rechner kommt immer genau dasselbe heraus).
- Nicht dabei: Formeln in Zeichnungsmaßen, Text-Parameter, Wenn-dann, eigene Funktionen, Einheiten wie „Zoll“ in der Formel, Parameter über mehrere Dokumente, Import aus Tabellen, Gruppen, eine Auswahlliste der Namen in jedem Feld (es gibt nur den Hinweis unter dem Feld).

Einzelheiten und die Handliste: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt: Parameter und Gleichungen“.

## Neues Aussehen (Graphit)

Das Programm hat ein neues, ruhigeres Aussehen bekommen: dunkelgraue Flächen, dünne Ränder, Farbe nur dort, wo sie etwas bedeutet (eingeschalteter Modus, gewählte Teile, Tastaturfokus).

- Hell oder Dunkel: Du wählst über „Ansicht“ zwischen hellem und dunklem Aussehen; die Wahl gilt für alle Tabs und bleibt nach einem Neustart erhalten. Das Papier der Zeichnung bleibt in beiden Fällen weiß.
- Neue Schrift: Montserrat in drei Stärken, überall im Programm.
- Neue Symbole: einheitliche Linien-Symbole in den Menüs und Werkzeugleisten, dazu passend gezeichnete Symbole für die Skizzenwerkzeuge.
- Einheitliche Abstände, Ränder und Rundungen in allen Fenstern.

**Neuer Aufbau des Fensters (Modell-Ansicht):** Die Felder schweben jetzt frei über dem 3D-Bereich, der das ganze Fenster füllt.

- Oben in der Mitte: das kleine Programmzeichen, das Menü und die Tabs. Unter „Hilfe“ → „Über PlanoraCAD“ stehen Version, Lizenz und die Herkunft der mitgelieferten Schriften und Symbole.
- Links: der Baum mit den Arbeitsschritten (deine Projekte stehen im Fenster „Projekte“, Strg+O). Er bleibt auch beim Skizzieren stehen, die Werkzeugleiste der Skizze steht dann rechts daneben. Ist das Fenster zu schmal für beides, weicht der Baum.
- Rechts: Eigenschaften und Versionen. Ein Umschalter im Feld wechselt zwischen beiden.
- Unten: das Befehlsfeld mit Abkürzungen zu den Menüeinträgen, daneben Meldungen.
- Die Felder lassen sich nicht verschieben oder andocken. Den Reiter Versionen blendest du im Menü Ansicht ein oder aus.
- Klicken, Ziehen und das Mausrad auf einem Feld bewegen das Modell nicht. Dialoge liegen immer über den Feldern.
- Befehlsfenster wie „Extrudieren“ oder „Bohrung“ öffnen rechts unter dem Navigationswürfel, damit sie das Modell nicht verdecken. Alle übrigen Fenster öffnen in der Mitte.
- Kurze Meldungen verschwinden nach etwa zehn Sekunden von selbst, lange etwas später. Liegt der Zeiger darauf, bleiben sie stehen.
- Passen nicht alle Tabs in die Zeile, rollst du sie mit dem Mausrad.
- „Alles anpassen“ zentriert das Modell in dem Bereich, der zwischen den Feldern frei bleibt.
- Das Fenster ist mindestens 800 × 600 groß. Kleiner lässt es sich nicht ziehen.

**Navigationswürfel:** Der Würfel oben rechts im 3D-Bereich ist neu gestaltet.

- Er hat 26 Bereiche zum Anklicken: die 6 Flächen, die 12 Kanten und die 8 Ecken. Eine Fläche zeigt dir das Modell genau von dort, eine Kante von schräg zwischen zwei Flächen, eine Ecke von schräg in die Ecke.
- Der Knopf mit dem Haus („Home“) links neben dem Würfel stellt die Ansicht „Isometrisch“ ein und passt dann alles ins Bild ein.
- Die Ansicht, in die du gerade schaust, ist am Würfel blau hervorgehoben. Drehst du das Modell frei, ist nichts hervorgehoben.
- Unter dem Würfel steht der Name der Ansicht, zum Beispiel „Vorne“ oder „Oben-Rechts“.
- Die Beschriftung steht auf den Flächen und dreht sich mit dem Würfel mit.

**Zeichnungsansicht:** Auch hier schweben jetzt Felder über dem Blatt, und das Blatt füllt das ganze Fenster.

- Das Werkzeugfeld (Umschalter, Ansicht hinzufügen, Blatt einpassen, Zoom, Maße, Position) steht oben in der Mitte unter dem Menü, in zwei festen Zeilen. „Blatt einpassen“ ist dabei nur noch ein Symbol neben den Zoom-Knöpfen (der Name erscheint, wenn du mit der Maus darüber bleibst), damit der Knopf „Position“ in die zweite Zeile passt. In einem schmalen Fenster lässt es sich seitlich rollen.
- Rechts steht das Feld der gewählten Ansicht (Maßstab, verdeckte Kanten, Mittellinien, Ansicht löschen). Ist keine Ansicht gewählt, steht dort „Eine Ansicht auswählen.“
- Unten steht das Hinweisfeld mit den Hinweisen zu Maßen, Meldungen und dem Hinweis zum gewählten Werkzeug.
- „Blatt einpassen“ legt das Blatt in den Bereich, der zwischen den Feldern frei bleibt.

**Skizze:** Das Fenster „Skizze“ gibt es nicht mehr.

- Links steht eine Leiste mit den Skizzenwerkzeugen, nur als Symbole. Der Name erscheint, wenn du mit der Maus darüber bleibst.
- Rechts steht das Feld mit Abhängigkeiten, Maßeingabe, Bearbeiten (Spiegeln, Muster) und der Liste.
- Unten steht das Fußfeld mit dem Stand der Skizze, einem Hinweis zum Werkzeug und dem Knopf „Skizze fertig stellen“.
- Der Schalter „Automatisch waagerecht/senkrecht“ heißt jetzt „Waagerecht/senkrecht erkennen“ und steht in zwei Zeilen.

**Fase:** Die Fase hat ein eigenes Symbol (eine gerade Schräge). Das Symbol für Verrunden ist unverändert.

**Dialoge:** Alle Fenster, die sich öffnen (zum Beispiel Exportieren, Verrunden, Kombinieren, Umbenennen und die Rückfragen), sehen jetzt gleich aus. Befehlsfenster wie „Extrudieren“ öffnen rechts unter dem Navigationswürfel, alle übrigen in der Mitte.

- Es gibt drei Breiten: schmal für Rückfragen und Umbenennen, mittel für Körper anlegen, Verrunden und Kombinieren, breit für Exportieren, Netz importieren, Neue Zeichnung und Maß bearbeiten.
- Oben steht der Titel, rechts ein kleines Kreuz zum Schließen. Kein Kreuz haben die Fragen beim Speichern und Öffnen (zum Beispiel „Änderungen speichern?“, „Speichern unter“, „Dokument gesperrt“), die kleinen Fenster des Fensters „Projekte“ (zum Beispiel „Neuer Ordner“, „Umbenennen“) und im Bereich „Versionen“ („Kommentar ändern“, „Löschen“). Dort schließt du mit den Knöpfen.
- Die meisten Dialoge lassen sich verschieben, zum Beispiel beim Verrunden, damit du Kanten neben dem Dialog anklicken kannst. Auch am Titel kannst du sie greifen. Die eben genannten Fenster ohne Kreuz bleiben fest in der Mitte. Die Rückfrage beim Löschen im Feature-Baum, in der Maßliste und in der Zeichnungsliste hat dagegen ein Kreuz und lässt sich verschieben.
- Ein Dialog ist so hoch wie sein Inhalt. Erst wenn der Inhalt nicht ins Fenster passt, lässt er sich innen nach unten rollen; der Titel mit dem Kreuz bleibt dabei oben stehen, die Knöpfe bleiben unten. Auch bei 800 × 600 bleibt er ganz im Fenster.
- In „Neuer Ordner“, „Umbenennen“ und „Kommentar ändern“ übernimmt die Eingabetaste jetzt die Eingabe.

**Navigationswürfel, Ergänzungen:** Der Würfel ist jetzt etwas größer (100 Punkte), und die Beschriftung ist besser lesbar.

- Du kannst auf dem Würfel mit gedrückter Maustaste ziehen, um das Modell zu drehen. Mit gedrückter Umschalttaste dreht das nicht. Ein einfacher Klick wählt wie bisher einen Bereich, das Mausrad über dem Würfel zoomt.

**Kleinere Verbesserungen:**

- Beim Skizzieren steht unten nur noch „Skizzen-Modus: Name“. Die Tastenhinweise erscheinen, wenn du mit der Maus über das Feld fährst.
- Das Werkzeugfeld der Zeichnung ist so breit wie sein Inhalt und steht in der Mitte.
- Beim Wechsel zwischen Modell, Zeichnung und Skizze blitzen keine Felder des vorherigen Modus mehr auf.

Einzelheiten: `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt 13“ (Etappen A bis D).

## Tastenkürzel und Maus

Die Tasten sind ab Werk wie in gängigen CAD-Programmen: zum Beispiel E extrudiert, H bohrt, F rundet, Q drückt und zieht, M verschiebt oder kopiert Körper, Strg+C und Strg+V kopieren Körper und fügen sie ein, V blendet einen Körper ein oder aus, Entf löscht, die Leertaste wiederholt den letzten Befehl; in der Skizze wählen L, R und C die Werkzeuge Linie, Rechteck und Kreis; in der Zeichnung setzen D ein Maß und B eine Position, C setzt eine Mittelpunktmarke, P leitet eine Ansicht ab, T schreibt einen Text, und M verschiebt. F6 passt Modell oder Blatt ein. Die bisherigen Kürzel für Dateien und Rückgängig gelten weiter. Nicht jeder Befehl hat eine Taste ab Werk: „Drehen“ hat wie in Fusion keine; in den Einstellungen steht er dann „ohne Belegung“, und du kannst ihm eine Taste geben.

- **Ändern:** Menü „Datei → Einstellungen …“, Abschnitt „Tastenkürzel“. In der Zeile „Ändern“ wählen, dann die neue Taste drücken. Ist die Taste schon vergeben, fragt das Programm, ob getauscht werden soll. „Zurücksetzen“ holt die Voreinstellung zurück.
- **Nachschlagen:** „Ansicht → Tastenkürzel …“ öffnet eine Übersicht mit Suchfeld. Man kann nach dem Namen oder nach der Taste suchen. Eine Taste dafür kannst du in den Einstellungen vergeben. Die Taste S öffnet dagegen die Befehlsbox (siehe „Bedienung: Markierungsmenü, Befehlsbox und Auswahlwerkzeuge“).
- **Maus in der 3D-Ansicht:** Die mittlere Taste schwenkt, Umschalt und mittlere Taste drehen, das Rad zoomt. Ein Doppelklick mit der mittleren Taste oder F6 passt ein (siehe [Ansicht und Navigation](#ansicht-und-navigation)). Die linke Taste wählt (Klick, Fenster, Freihand oder Malen, siehe [3D-Auswahl](#3d-auswahl)) und dreht nur noch am Navigationswürfel; auch Umschalt und linke Taste schwenken nicht mehr. In der Skizze mit dem Auswahlwerkzeug zieht Umschalt und linke Taste auf freier Fläche einen Rahmen. Auch die Mausbewegungen lassen sich in den Einstellungen ändern.
- **Esc bei offener Auswahlliste:** schließt nur die Liste. Das Fenster dahinter bleibt offen, erst ein zweites Esc schließt es.
- Während du in ein Feld tippst oder ein Fenster offen ist, lösen die Tasten für Modell, Skizze und Zeichnung nichts aus. Ausnahme ist F6: Einpassen geht auch bei offenem Befehlsfenster.

Welche üblichen Kürzel noch fehlen, weil es die Funktion noch nicht gibt, steht in `docs/superpowers/offene-punkte.md`, Abschnitt „Tastenkürzel“.

## Rückmeldung, Absturzberichte und Protokoll

„Hilfe → Rückmeldung …“ (Strg+Umschalt+R) öffnet das Rückmeldungsfenster. Die Schritte für Anwender stehen in [So meldest du etwas](so-meldest-du-etwas.md), die Lösungen für bekannte Fälle in [Häufige Probleme](haeufige-probleme.md).

**Zwei Wege.** „Im Browser öffnen“ füllt ein Formular auf GitHub aus (mit Konto). „Ohne GitHub-Konto senden“ füllt das Webformular auf dennis-guse.de aus (`/planoracad/rueckmeldung.php`, englisch `/en/planoracad/feedback.php`); die Mail an info@dennis-guse.de ist nur der Notweg, falls sich kein Browser öffnen lässt. In beiden Fällen gehen die Angaben mit dem Öffnen der Adresse an GitHub bzw. dennis-guse.de (sie stehen in der Adresse; Server-Protokolle können sie enthalten); gemeldet wird erst, wenn der Anwender dort absendet. Bild und Dateien kann ein Link nicht mitnehmen; das Programm legt sie in einen Ordner und öffnet ihn.

**Was mitgeht.** Version, System, Grafikkarte, die letzten Schritte, auf Wunsch Protokollzeilen und ein Bild vom Programmfenster. Jede Angabe lässt sich in der Vorschau abwählen. Benutzername, Projektpfade und Mailadressen werden vorher entfernt. Ein Bericht in GitHub ist öffentlich; das Webformular schickt an Dennis.

**Absturzbericht.** Bei einem Rust-Absturz (Panic) schreibt das Programm einen Bericht in den Datenordner (ohne Benutzernamen), beim nächsten Start fragt es nach. Unter Windows gilt das auch für harte Abstürze wie einen Zugriffsfehler oder einen Stapelüberlauf: Dann stehen im Bericht der Code der Windows-Ausnahme, die Stelle und die Adressen, ein Ablauf (Backtrace) fehlt. Wird das Programm von außen beendet (Taskmanager), gibt es keinen Bericht, nur die Frage beim nächsten Start. Das Projekt kommt auf Wunsch als `.pcad.zip` dazu (Formular: höchstens 25 MB je Datei, 30 MB zusammen, 10 Dateien). Endet das Programm ohne Bericht (hart beendet, Stromausfall, Absturz außerhalb von Rust), kann es das nur beim nächsten Start melden. Wie ein Bericht mit der `.pdb` des Releases aufgelöst wird, steht unter „Absturzbericht auflösen“ in „Updates und Versionen“. Protokoll, letzte Schritte, Absturzbericht und die gesammelten Angaben in `rueckmeldung.txt` sind immer englisch, egal welche Sprache das Programm spricht; das Rückmelde-Fenster und die Rückfrage nach einem Absturz folgen der Programmsprache, und der selbst geschriebene Text bleibt, wie er ist.

**Ausführliches Protokoll.** Unter „Datei → Einstellungen …“, Abschnitt „Updates“, schreibt der Schalter „Ausführliches Protokoll“ mehr in `planora.log` (jeder Befehl mit Dauer, keine Projektinhalte). Die Datei dreht bei etwa 1 MB (`planora.log`, `planora.1.log`, `planora.2.log`) und bleibt auf dem Rechner.

**Projekttafel.** Neue Meldungen landen von selbst auf der [Projekttafel](https://github.com/users/KaelanTesseract/projects/1); Dennis sortiert sie in „Geplant“, „In Arbeit“ und „Fertig“. Einrichtung: [Projekttafel einrichten](projekttafel-einrichten.md).

## Updates und Versionen

**Installieren** (Schritt für Schritt steht es auch in der [README](../README.md#herunterladen-und-installieren))
- Du lädst `planoracad-setup-x64.exe` von der Seite der Veröffentlichungen und startest die Datei.
- Im Installer wählst du „Nur für mich“ (ohne Administratorrechte) oder „Für alle Benutzer“ (Windows fragt nach Administratorrechten). Das Programm landet im Startmenü; ein Häkchen legt zusätzlich eine Verknüpfung auf den Desktop.
- Deinstallieren geht über „Einstellungen → Apps“ in Windows. Deine Projekte, Einstellungen und Protokolle bleiben dabei erhalten.

**Aktualisieren**
- Das Programm kann sich selbst aktualisieren (nur unter Windows, nur wenn es mit dem Installer installiert wurde). Beim Start fragt es im Hintergrund bei GitHub nach, ob es eine neuere Version gibt. Dabei wird nichts Persönliches gesendet. Gibt es eine, erscheint ein Fenster mit den Änderungen und drei Knöpfen: „Jetzt aktualisieren“, „Später“ (die Meldung kommt frühestens nach 24 Stunden wieder) und „Diese Version überspringen“. Die Meldung steht unten rechts, andere Fenster verdecken sie nicht.
- Bei „Jetzt aktualisieren“ lädt das Programm den neuen Installer herunter und prüft ihn mit einer Prüfsumme. Dann fragt es nach ungespeicherter Arbeit („Neustart für das Update“), beendet sich und startet den Installer im Hintergrund. Er nimmt dieselbe Installationsart wie bisher. Bei „Für alle Benutzer“ fragt Windows nach Administratorrechten; lehnst du ab, läuft die bisherige Version weiter. Danach öffnet sich die neue Version in derselben Fenstergröße.
- Wurde das Programm nicht installiert, sondern aus dem Bauordner gestartet, zeigt es nur den Knopf „Download-Seite öffnen“.

Unter „Datei → Einstellungen …“, Abschnitt „Updates“, lässt sich die Suche beim Start abschalten oder von Hand starten. Die Suche von Hand zeigt auch eine übersprungene Version wieder. Eine übersprungene Version steht dort mit dem Knopf „Doch wieder anzeigen“.

**Datenschutz**
- Das Programm fragt bei `api.github.com` nach der Liste der Veröffentlichungen. Das passiert beim Start, höchstens einmal am Tag, und nur, solange die Suche in den Einstellungen eingeschaltet ist. Zum Herunterladen verbindet es sich außerdem mit GitHub (`github.com` und die Download-Server von GitHub).
- Eigene Daten schickt das Programm nicht: keine Projekte, keine Namen, keine Kennung des Rechners. Wie bei jeder Internetverbindung sieht GitHub die Internetadresse des Rechners und den Namen des Programms mit seiner Versionsnummer.
- Wer die Suche abschaltet, bekommt keine Meldungen mehr und das Programm verbindet sich nie von selbst. Die Versionen stehen weiter auf der Seite der Veröffentlichungen im Repository.

**Was nicht geht**
- Der Installer ist nicht signiert. Windows kann beim ersten Start eine Warnung zeigen („SmartScreen“). Die Prüfsumme schützt nur vor Fehlern bei der Übertragung, nicht davor, dass jemand die Veröffentlichung selbst austauscht.
- Updates gibt es nur für Windows (64 Bit). Unter Ubuntu (Linux) und macOS fragt das Programm nicht bei GitHub nach und zeigt keine Meldung. Der Knopf „Jetzt nach Updates suchen“ antwortet dort: „Auf diesem System gibt es keine Aktualisierung über das Programm.“
- Es gibt kein Zurück auf eine ältere Version. Das Programm bietet nur neuere Versionen an. Wer eine ältere braucht, lädt deren Installer von der Seite der Veröffentlichungen und führt ihn aus.

**Kanäle**
- **Dev:** Entwicklerversionen, zum Beispiel `0.0.2-dev.1`. Sie sind noch nicht für den Alltag gedacht. Zurzeit gibt es nur diesen Kanal.
- **Beta** (`0.9.0-beta.1`) und **Stabil** (`1.0.0`) kommen später dazu. Wer Dev gewählt hat, bekommt auch Beta- und stabile Versionen, sofern sie neuer sind.

**Wie eine Version entsteht**
1. Neue Versionsnummer setzen: `powershell -File tools\release.ps1 -NewVersion 0.2.0-dev.2` (ändert `Cargo.toml` und `Cargo.lock`).
2. In `CHANGELOG.md` oben einen Abschnitt `## 0.2.0-dev.2` mit `### Neu`, `### Verbessert` und `### Behoben` schreiben, in einfacher Sprache. Dieser Text erscheint später im Update-Fenster und als Beschreibung des Releases.
3. Lokal prüfen und committen (vor jedem Merge gilt dasselbe: ein voller Lauf unter Windows und einer in WSL; die GitHub-Prüfung braucht es nur vor einer Veröffentlichung): `powershell -File tools\pruefung.ps1` (Windows) und `powershell -File tools\pruefung.ps1 -Linux` (WSL). Beide führen fmt, die Prüfung der Testliste, clippy mit `-D warnings`, alle Tests mit cargo-nextest, die Doku-Tests, die Messtests im Release-Build und `cargo deny check` aus.
4. Die volle Prüfung auf GitHub einmal von Hand starten (sie läuft nicht bei jedem Push): `gh workflow run ci.yml --ref <Zweig>`, dann `gh run watch`. Sie muss grün enden.
5. `powershell -File tools\release.ps1` noch einmal starten. Es prüft Version, Changelog und dass es für genau diesen Commit einen grünen Lauf von `ci.yml` gibt. Ist alles in Ordnung, gibt es die zwei Befehle für den Tag aus (`git tag -a v0.2.0-dev.2 …` und `git push origin v0.2.0-dev.2`). Das Skript selbst setzt keinen Tag und pusht nichts.
6. Der Tag startet `.github/workflows/release.yml`. Er prüft, dass die Version in `Cargo.toml` zum Tag passt und der Changelog-Abschnitt da ist, lässt `cargo deny check` laufen (die vollen Tests nicht, die hat `ci.yml` schon gemacht), baut die Windows-Version, packt sie mit Inno Setup 6 (`tools\build-installer.ps1`) zum Installer und legt das Release an. Es enthält `planoracad-setup-x64.exe`, `planoracad-setup-x64.sha256`, `THIRD-PARTY-LICENSES.txt` und die Symboldatei `planoracad-windows-x64.pdb` (nur zum Auflösen von Absturzberichten; die Update-Funktion lädt sie nie). Versionen mit `-dev` oder `-beta` sind als Vorabversion markiert.

**Trockenlauf von `release.yml`:** Auf GitHub unter „Actions → Release → Run workflow“ (oder `gh workflow run release.yml --ref <Zweig>`). Ohne Tag baut der Ablauf alles wie beim echten Release, legt aber kein Release an. Die vier Dateien liegen danach drei Tage lang als Ergebnis des Laufs bereit und lassen sich prüfen.

**Lizenzdatei:** `powershell -File tools\third-party-licenses.ps1` erzeugt `THIRD-PARTY-LICENSES.txt` (alle Bibliotheken der Windows-Version und die Schriften, jeweils mit Lizenztext). Das ist die Datei, die am Release hängt; sie gehört nicht ins Repository.

**Absturzbericht auflösen:** Die Windows-Version enthält keine Zeilenangaben; der „Backtrace“ im Bericht eines Testers zeigt deshalb nur `<unknown>`. Am Ende steht aber der Abschnitt „Addresses (for Dennis)“ (in Berichten vor der englischen Fassung „Adressen (für Dennis)“): die Rücksprungadressen als `PlanoraCAD.exe+0x…` und die Bau-Kennung (PDB-GUID). `powershell -File tools\symbolize.ps1 -Report absturz-….txt -Version 0.2.0-dev.2` lädt die passende `.pdb` des Releases (nur lesen, mit `gh`) und zeigt je Rahmen Funktion, Datei und Zeile; mit `-Pdb <Pfad>` statt `-Version` nimmt es eine vorhandene `.pdb`. Es prüft, dass die PDB-GUID zum Bericht passt. Nötig ist nur Windows (die Auflösung nutzt die mitgelieferte `dbghelp.dll`) und für `-Version` die GitHub-Kommandozeile `gh`. Die geladene `.pdb` bleibt im Temp-Ordner liegen und kann dort gelöscht werden.

**Wenn nach einem Update etwas nicht stimmt:** Führ den Installer der gewünschten Version von der Seite der Veröffentlichungen noch einmal aus; er ersetzt die installierte Version. Das Programm schreibt den Verlauf des Updates in die Datei `planoracad-update.log` im Temp-Ordner (Windows-Taste + R, `%TEMP%` eintippen). Die Projekte und Einstellungen liegen außerhalb des Programmordners und bleiben unberührt.

## Sprache

PlanoraCAD spricht Deutsch und Englisch. Weitere Sprachen kann jeder ohne Programmieren hinzufügen.

- **Erster Start:** Das Programm nimmt die Sprache von Windows (Sprache der Benutzeroberfläche). Gibt es dafür keine Sprachdatei, ist es englisch. Bestehende Installationen ohne gespeicherte Wahl werden genauso behandelt; auf einem deutschen Windows bleibt also alles deutsch.
- **Umstellen:** „Datei → Einstellungen …“, Abschnitt „Darstellung“, Auswahl „Sprache“. Jede Sprache steht dort in ihrem eigenen Namen („Deutsch“, „English“). Alle sichtbaren Texte wechseln sofort; die Wahl wird gespeichert.
- **Zahlen:** Deutsch zeigt ein Komma (38,8), Englisch einen Punkt (38.8). Beim Eintippen gelten in jeder Sprache Komma und Punkt. Selbst eingetippte Formeln bleiben, wie sie getippt wurden.
- **Zeichnung exportieren:** Im Export-Fenster wählt „Sprache der Zeichnung“ eine andere Sprache nur für die Zeichnung (Beschriftungen, Stückliste, Zahlen). Das Programm selbst bleibt in seiner Sprache.
- **Was immer englisch ist:** Protokoll (`planora.log`), letzte Schritte, Absturzbericht und die technischen Angaben in `rueckmeldung.txt`. Das Rückmelde-Fenster, das Formular und die GitHub-Vorlage folgen der Programmsprache.
- **Was nie übersetzt wird:** Namen und Texte, die du selbst eingibst. Rückgängig-Beschriftungen und vorgeschlagene Namen bleiben in der Sprache, in der sie entstanden sind.
- **Eigene Sprache hinzufügen:** Eine Datei `<Sprache>.ftl` (zum Beispiel `fr.ftl`) in den Ordner `%APPDATA%\PlanoraCAD\languages` oder in den Ordner `languages` neben `PlanoraCAD.exe` legen und das Programm neu starten. Fehlende Texte erscheinen englisch; eine fehlerhafte Datei wird übergangen und im Protokoll vermerkt. Die Anleitung für Übersetzer (auf Englisch): [uebersetzen.md](uebersetzen.md).

**Grenzen**
- Datumsangaben bleiben auch im Englischen in der Form TT.MM.JJJJ.
- Millimeter, Zentimeter, Meter und Zoll siehe [Maßeinheit Zoll](#maßeinheit-zoll); als Maßeinheit gibt es keinen Fuß.
- Schrift von rechts nach links (Arabisch, Hebräisch) und Schriften, die die eingebauten Schriftarten nicht abdecken (zum Beispiel Chinesisch, Japanisch), gehen noch nicht.

Mehr dazu in `docs/superpowers/offene-punkte.md`, Abschnitt „Sprachen“.

## Maßeinheit Zoll

PlanoraCAD zeigt Längen in Millimeter, Zentimeter, Meter oder Zoll. Intern rechnet das Programm immer in Millimeter; Dateien und Körper ändern sich durch die Einstellung nicht.

- **Umstellen:** „Datei → Einstellungen …“, Abschnitt „Darstellung“, Auswahl „Maßeinheit“ (unter der Sprache). Die Wahl gilt sofort und wird gespeichert. Offene Fenster mit noch nicht übernommenen Eingaben laden dabei neu; was dort getippt, aber noch nicht bestätigt war, geht verloren.
- **Anzeige:** Längen in `in`, Flächen in `in²`, Volumen in `in³`, mit der Stellenzahl, die zur Einheit gehört (Millimeter zwei, Zentimeter drei, Meter fünf, Zoll drei Nachkommastellen). Das gilt für Eigenschaftsfeld, Skizzenmaße, Formelfelder, Meldungen („höchstens … in“), die Größen im STEP-Import und das Gitter im Ansichtsfenster (Schritte 0,1 in, 1 in, 10 in …).
- **Eingabe:** Eine Zahl ohne Zeichen bedeutet die eingestellte Einheit. Hinter einer Zahl darf ein Zeichen stehen: `mm`, `cm`, `m`, `in` – zum Beispiel „2 in“, „50mm“ oder „breite + 1 in“. So lassen sich beide Einheiten mischen.
- **Formeln bleiben gleich:** Eine gespeicherte Formel behält ihren Wert, egal wie die Einstellung steht. Tippt man in Zoll eine neue Formel, speichert PlanoraCAD die Zahlen mit Zeichen („2“ wird „2 in“, „breite + 1“ wird „breite + 1 in“; Faktoren wie in „breite * 2“ bleiben reine Zahlen). Alte Formeln mit reinen Zahlen (Millimeter) erscheinen in Zoll umgerechnet oder mit sichtbarem „mm“. Ein Feld, das man nur ansieht und unverändert bestätigt, bleibt genau wie es war.
- **Vorgaben:** Vorgabewerte (zum Beispiel 20 mm Musterabstand, 1 mm Rundung) bleiben dieselben und erscheinen umgerechnet; unverändert bestätigt werden sie genau übernommen.
- **Zeichnungen:** Jede Zeichnung hat ihre eigene Maßeinheit, damit sie auf jedem Rechner gleich aussieht. Eine neue Zeichnung übernimmt die Einstellung beim Anlegen; ändern lässt sie sich in den Blattangaben (ein Rückgängig-Schritt). In einer Zeichnung in Zoll sind die Maßzahlen umgerechnet (ohne Einheitenzeichen), neue Maße bekommen zwei Nachkommastellen, Toleranzen gelten in Zoll, und das Schriftfeld trägt den Vermerk „Maße in Zoll“. Zeichnungen in Millimeter bleiben unverändert. Ein Projekt mit einer Zeichnung in Zoll wird im Dateiformat 12 gespeichert; ältere Programmversionen können es dann nicht öffnen.

**Grenzen**
- Keine Brüche in der Anzeige (1/8″), kein Fuß. Eintippen von „1/8 in“ geht, weil Formeln teilen können.
- Was zum Papier gehört, bleibt in Millimeter: Blattgröße, Strichstärken, Schraffurabstand, die Genauigkeit beim Export (STL, OBJ, 3MF, glTF, STEP) und die Blätter in DXF, SVG und PDF. Ebenso die Genauigkeit einer STEP-Datei („Genauigkeit der Datei“) und die kleine Verschiebung beim Schnitt; alle sind mit „mm“ beschriftet.
- Meldungen, die schon angezeigt werden, wechseln beim Umstellen nicht mit; sie behalten Zahl und Zeichen, mit denen sie entstanden sind.
- Eine in Zoll getippte Zahl wird als Formel gespeichert („2 in“). Ein so verschobener Körper bekommt beim nächsten Ziehen deshalb einen neuen Schritt, und ein Skizzenmaß zeigt eine Formelzeile.
- Das Feld „Lage des Schnitts“ in der Zeichnungsansicht folgt der Einstellung, nicht der Einheit der Zeichnung.
- Vorhandene Maße behalten ihre Nachkommastellen, wenn man eine Zeichnung auf Zoll umstellt; eine Stelle ist dann nur etwa 2,5 mm fein. Die Stellen lassen sich im Maß ändern.
- **Zentimeter und Meter:** Dieselbe Auswahl „Maßeinheit“ bietet auch Zentimeter (cm) und Meter (m). Längen zeigen in Zentimeter drei und in Meter fünf Nachkommastellen; Flächen, Volumen und Trägheit zeigen in allen Einheiten mindestens drei gültige Ziffern. Zeichnungen bleiben bei Millimeter oder Zoll, und Zusatzmodule sehen in cm und m Millimeter. Das gilt unter Windows und Ubuntu gleich.

Mehr dazu in `docs/superpowers/offene-punkte.md`, Abschnitt „Teilprojekt Zoll“.
