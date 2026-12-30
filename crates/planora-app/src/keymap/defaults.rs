//! Die Tabelle aller Aktionen mit ihrer Voreinstellung (Windows, wie Fusion; dazu die
//! PlanoraCAD-eigenen Kürzel, die Fusion nicht widersprechen). Eine Zeile je Aktion:
//! Variante, feste Id (Schlüssel in der Konfiguration, nie ändern), Id des Anzeigenamens
//! in den Sprachdateien,
//! Bereich, Voreinstellung. Daraus entstehen [`Action`], [`Action::ALL`] und die
//! Voreinstellung von [`super::Keymap::defaults`].

use super::{Area, Binding, Gesture, KeyChord, ModKey, MouseButton};
use egui::Key;

/// Erzeugt [`Action`] samt Id, Anzeigename, Bereich und Voreinstellung aus einer Tabelle.
macro_rules! action_table {
    ($($(#[$doc:meta])* $variant:ident, $id:literal, $label:literal, $area:ident, [$($bind:expr),* $(,)?];)*) => {
        /// Eine Aktion, die eine Taste oder Mausgeste auslösen kann.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Action {
            $($(#[$doc])* $variant,)*
        }

        impl Action {
            /// Alle Aktionen in der Reihenfolge der Tabelle.
            pub const ALL: &'static [Action] = &[$(Action::$variant),*];

            /// Fester Name (Schlüssel in der Konfiguration), z. B. `"datei.neu"`.
            pub fn id(self) -> &'static str {
                match self {
                    $(Action::$variant => $id,)*
                }
            }

            /// Id des Anzeigenamens in den Sprachdateien (`action-…`).
            fn label_id(self) -> &'static str {
                match self {
                    $(Action::$variant => $label,)*
                }
            }

            /// Anzeigename in der Sprache der Oberfläche.
            pub fn label(self) -> String {
                planora_i18n::t(self.label_id())
            }

            /// Bereich, in dem die Belegung gilt.
            pub fn area(self) -> Area {
                match self {
                    $(Action::$variant => Area::$area,)*
                }
            }

            /// Voreinstellung (kann leer sein).
            pub fn default_bindings(self) -> &'static [Binding] {
                match self {
                    $(Action::$variant => {
                        const B: &[Binding] = &[$($bind),*];
                        B
                    })*
                }
            }
        }
    };
}

action_table! {
    New, "datei.neu", "action-new", All, [ctrl(Key::N)];
    Projects, "datei.projekte", "action-projects", All, [ctrl(Key::O)];
    Save, "datei.speichern", "action-save", All, [ctrl(Key::S)];
    Close, "datei.schliessen", "action-close", All, [ctrl(Key::W)];
    /// PlanoraCAD-eigenes Kürzel (Fusion hat dafür keins).
    Export, "datei.exportieren", "action-export", All, [ctrl_shift(Key::E)];
    /// Öffnet das Fenster „Rückmeldung“ (wie „Hilfe → Rückmeldung …“). PlanoraCAD-eigenes
    /// Kürzel, „R“ wie Rückmeldung; Fusion hat dafür keins.
    FeedbackOpen, "hilfe.rueckmeldung", "action-feedback", All, [ctrl_shift(Key::R)];
    Undo, "bearbeiten.rueckgaengig", "action-undo", All, [ctrl(Key::Z)];
    /// Strg+Y wie Fusion, Strg+Umschalt+Z wie bisher.
    Redo, "bearbeiten.wiederholen", "action-redo", All, [ctrl(Key::Y), ctrl_shift(Key::Z)];
    /// Mitte wie Fusion. Umschalt+links schwenkt nicht mehr (TP 8): Es fügt ein
    /// Auswahlfenster hinzu.
    ViewPan, "ansicht.schwenken", "action-view-pan", All, [drag(MouseButton::Middle, false)];
    /// Umschalt+Mitte wie Fusion. Linksziehen dreht nicht mehr (TP 8): Es zieht ein
    /// Auswahlfenster auf. Der Navigationswürfel dreht weiter mit links (fest).
    ViewOrbit, "ansicht.drehen", "action-view-orbit", All, [drag(MouseButton::Middle, true)];
    /// Strg+Rad zusätzlich: so zoomt auch das Zusammenziehen auf Windows-Touchpads (kommt als
    /// Strg+Rad).
    ViewZoom, "ansicht.zoomen", "action-view-zoom", All, [WHEEL, CTRL_WHEEL];
    /// Einpassen (3D) im aktiven Fenster: F6 wie die Zeichenfläche (Bereich Modell, dort gilt
    /// F6 der Fläche) und Doppelklick Mitte wie Fusion (TP 8 E2, Spec §5.10).
    ViewFit, "ansicht.einpassen", "action-view-fit", Model,
        [key(Key::F6), double_click(MouseButton::Middle)];
    /// „Start“ (Home) im aktiven Fenster. Fusion hat dafür keine Taste: belegbar.
    ViewHome, "ansicht.start", "action-view-home", All, [];
    /// Navigationswerkzeuge der linken Maustaste (TP 8 E2, Navigationsleiste): ohne Vorgabe wie
    /// Fusion, aber belegbar.
    ViewOrbitFree, "ansicht.orbit_frei", "action-view-orbit-free", All, [];
    ViewOrbitConstrained, "ansicht.orbit_eingeschraenkt", "action-view-orbit-constrained", All, [];
    ViewPanTool, "ansicht.schwenken_werkzeug", "action-view-pan-tool", All, [];
    ViewZoomTool, "ansicht.zoom_werkzeug", "action-view-zoom-tool", All, [];
    ViewWindowZoom, "ansicht.fenster_zoom", "action-view-window-zoom", All, [];
    ViewLookAt, "ansicht.blick_auf", "action-view-look-at", All, [];
    /// Drehpunkt des Orbits aus dem Markierungsmenü (O-A8); ohne Vorgabe, belegbar.
    ViewSetOrbitCenter, "ansicht.orbitmittelpunkt_festlegen", "action-view-set-orbit-center",
        All, [];
    ViewResetOrbitCenter, "ansicht.orbitmittelpunkt_zuruecksetzen",
        "action-view-reset-orbit-center", All, [];
    /// Kameraart des aktiven Fensters (Würfelmenü, Menü „Ansicht“); ohne Vorgabe wie Fusion.
    CameraOrthographic, "ansicht.kamera_orthografisch", "camera-orthographic", All, [];
    CameraPerspective, "ansicht.kamera_perspektivisch", "camera-perspective", All, [];
    CameraPerspectiveOrthoFaces, "ansicht.kamera_perspektivisch_orthogonal",
        "camera-perspective-ortho-faces", All, [];
    /// Darstellungsstil des aktiven Fensters; ohne Vorgabe wie Fusion.
    StyleShaded, "ansicht.stil_schattiert", "style-shaded", All, [];
    StyleShadedHidden, "ansicht.stil_schattiert_verdeckt", "style-shaded-hidden", All, [];
    StyleShadedVisible, "ansicht.stil_schattiert_sichtbar", "style-shaded-visible", All, [];
    StyleWireframe, "ansicht.stil_drahtgitter", "style-wireframe", All, [];
    StyleWireframeHidden, "ansicht.stil_drahtgitter_verdeckt", "style-wireframe-hidden", All, [];
    StyleWireframeVisible, "ansicht.stil_drahtgitter_sichtbar", "style-wireframe-visible", All,
        [];
    /// „Mehrere Ansichten“ ein und aus (2×2, Spec §5.8), Umschalt+1 wie Fusion.
    ViewMultiToggle, "ansicht.mehrere_fenster", "action-view-multi-toggle", All,
        [shift(Key::Num1)];
    /// „Ansichten synchronisieren“ ein und aus (Spec §5.8); ohne Vorgabe, belegbar.
    ViewSync, "ansicht.synchronisieren", "action-view-sync", All, [];
    /// „Ansichten zurücksetzen“ (Spec §5.8); ohne Vorgabe, belegbar.
    ViewReset, "ansicht.zuruecksetzen", "action-view-reset", All, [];
    /// Schalter der „Objektsichtbarkeit“ (Navigationsleiste → Anzeigeeinstellungen, TP 7 E3);
    /// ohne Vorgabe wie Fusion, belegbar. „Alle Arbeitselemente“ schaltet alle.
    ObjectVisibilityAll, "ansicht.objekte_alle", "action-object-visibility-all", All, [];
    ObjectVisibilityOriginPlanes, "ansicht.objekte_ursprungsebenen",
        "action-object-visibility-origin-planes", All, [];
    ObjectVisibilityOriginPlaneNames, "ansicht.objekte_namen_ursprungsebenen",
        "action-object-visibility-origin-plane-names", All, [];
    ObjectVisibilityConstructionPlanes, "ansicht.objekte_konstruktionsebenen",
        "action-object-visibility-construction-planes", All, [];
    ObjectVisibilityConstructionPlaneNames, "ansicht.objekte_namen_konstruktionsebenen",
        "action-object-visibility-construction-plane-names", All, [];
    ObjectVisibilityConstructionAxes, "ansicht.objekte_konstruktionsachsen",
        "action-object-visibility-construction-axes", All, [];
    ObjectVisibilityConstructionPoints, "ansicht.objekte_konstruktionspunkte",
        "action-object-visibility-construction-points", All, [];
    ObjectVisibilitySketches, "ansicht.objekte_skizzen", "action-object-visibility-sketches", All, [];
    ObjectVisibilityUcs, "ansicht.objekte_bks", "action-object-visibility-ucs", All, [];
    ObjectVisibilityCosmeticThreads, "ansicht.objekte_gewinde",
        "action-object-visibility-cosmetic-threads", All, [];
    /// Wie „Erzeugen → Skizze extrudieren …“; über die Taste nur mit einer gewählten Skizze,
    /// die ein geschlossenes Profil hat.
    ExtrudeSketch, "modell.extrudieren", "action-extrude-sketch", Model, [key(Key::E)];
    /// Wie „Erzeugen → Skizze drehen …“ (Fenster „Drehen“). Fusion hat dafür keine Taste: ohne
    /// Vorgabetaste, in den Einstellungen belegbar.
    RevolveSketch, "modell.drehen", "action-revolve-sketch", Model, [];
    /// Öffnet das Fenster Verrunden (wie „Bearbeiten → Verrunden …“).
    Fillet, "modell.verrunden", "action-fillet", Model, [key(Key::F)];
    /// Das Auge des gewählten Körpers im Feature-Baum.
    ToggleVisibility, "modell.sichtbarkeit", "action-toggle-visibility", Model, [key(Key::V)];
    /// Wie „Löschen“ im Kontextmenü des Baums (Rückfrage, wenn etwas davon abhängt).
    DeleteSelection, "modell.loeschen", "action-delete", Model, [key(Key::Delete)];
    /// Startet den zuletzt abgeschlossenen wiederholbaren Befehl noch einmal.
    RepeatLast, "modell.befehl_wiederholen", "action-repeat-last", Model, [key(Key::Space)];
    /// Fusion „Verlorene Projektionen verwalten“ (Skizzen 11a) für die gewählte Skizze; ohne
    /// Vorgabetaste wie in Fusion, belegbar.
    ManageLostProjections, "modell.verlorene_projektionen", "action-manage-lost-projections",
        Model, [];
    /// Zeitleiste (Spec §4.9): Marker zum Anfang. Fusion hat dafür keine Taste; belegbar.
    TimelineStart, "zeitleiste.anfang", "action-timeline-start", Model, [];
    /// Zeitleiste: ein Schritt zurück; ohne Vorbelegung, belegbar.
    TimelineBack, "zeitleiste.zurueck", "action-timeline-back", Model, [];
    /// Zeitleiste: ein Schritt vor; ohne Vorbelegung, belegbar.
    TimelineForward, "zeitleiste.vor", "action-timeline-forward", Model, [];
    /// Zeitleiste: Marker zum Ende; ohne Vorbelegung, belegbar.
    TimelineEnd, "zeitleiste.ende", "action-timeline-end", Model, [];
    /// Zeitleiste: Abspielen bzw. Anhalten; ohne Vorbelegung, belegbar.
    TimelinePlay, "zeitleiste.abspielen", "action-timeline-play", Model, [];
    /// Zeitleiste: Marker hinter den gewählten Schritt („Roll History Marker Here“); ohne
    /// Vorbelegung, belegbar.
    TimelineMarkerHere, "zeitleiste.marker_hierhin", "action-timeline-marker-here", Model, [];
    /// Zeitleiste: Gruppe aus den gewählten Schritten erstellen (Spec §4.5); ohne Vorbelegung,
    /// belegbar.
    TimelineGroupCreate, "zeitleiste.gruppe_erstellen", "action-timeline-group-create", Model, [];
    /// Fusion „Als DXF speichern“ (Skizzen 11b) für die gewählte Skizze; ohne Vorbelegung, belegbar.
    SketchSaveAsDxf, "modell.skizze_als_dxf", "action-sketch-save-as-dxf", Model, [];
    /// „Skizze bearbeiten“ im Rechtsklickmenü auf Skizzengeometrie in der 3D-Ansicht
    /// (Skizzen 12) für die gewählte Skizzenkurve oder den gewählten Skizzenpunkt; ohne
    /// Vorbelegung, belegbar.
    SketchEditPicked, "modell.skizze_bearbeiten", "action-sketch-edit-picked", Model, [];
    /// „Ausblenden“ im Rechtsklickmenü auf Skizzengeometrie (Skizzen 12): das Auge der Skizze
    /// der gewählten Skizzengeometrie; ohne Vorbelegung, belegbar.
    SketchHidePicked, "modell.skizze_ausblenden", "action-sketch-hide-picked", Model, [];
    /// „Maße anzeigen“ (Haken im Rechtsklickmenü, Skizzen 12) für die fertige Skizze der Auswahl
    /// (3D-Ansicht oder Baum); ohne Vorbelegung, belegbar.
    SketchShowDimensionFinished, "modell.skizze_masse_fertig", "action-sketch-show-dimension-finished", Model, [];
    /// Fusion „Gruppe erstellen“ (Skizzen 11b) aus den im Ordner „Skizzen“ gewählten Skizzen;
    /// ohne Vorbelegung, belegbar.
    SketchGroupCreate, "modell.gruppe_erstellen", "action-sketch-group-create", Model, [];
    /// Fusion „Gruppe auflösen“ (Skizzen 11b) für die gewählte Skizzengruppe; ohne Vorbelegung,
    /// belegbar.
    SketchGroupUngroup, "modell.gruppe_aufloesen", "action-sketch-group-ungroup", Model, [];
    /// Öffnet das Fenster „Tastenkürzel“ mit aktivem Suchfeld (Fusion „Shortcuts“); wie
    /// „Ansicht → Tastenkürzel …“. In der Skizze gilt [`Action::SketchShowShortcuts`].
    ShowShortcuts, "ansicht.tastenkuerzel", "action-show-shortcuts", Model, [];
    // Menü „Auswählen“ (TP 8): Werkzeug der Ziehauswahl, Priorität und „Durch alles wählen“.
    /// Fusion „Fensterauswahl“ (1).
    SelectWindow, "auswahl.fenster", "action-select-window", Model, [key(Key::Num1)];
    /// Fusion „Freihandauswahl“ (2).
    SelectFreehand, "auswahl.freihand", "action-select-freehand", Model, [key(Key::Num2)];
    /// Fusion „Malauswahl“ (3).
    SelectPaint, "auswahl.malen", "action-select-paint", Model, [key(Key::Num3)];
    /// Fusion „Körperpriorität auswählen“ (ein- und ausschalten); ohne Vorgabetaste, belegbar.
    SelectPriorityBody, "auswahl.prioritaet_koerper", "action-select-priority-body", Model, [];
    /// Fusion „Flächenpriorität auswählen“; ohne Vorgabetaste, belegbar.
    SelectPriorityFace, "auswahl.prioritaet_flaeche", "action-select-priority-face", Model, [];
    /// Fusion „Kantenpriorität auswählen“; ohne Vorgabetaste, belegbar.
    SelectPriorityEdge, "auswahl.prioritaet_kante", "action-select-priority-edge", Model, [];
    /// Fusion „Durch alles wählen“ (umschalten); ohne Vorgabetaste, belegbar.
    SelectThrough, "auswahl.durch_alles", "action-select-through", Model, [];
    // TP 8 E3 (Befehlskatalog): Befehle, die es bisher nur im Menü oder in der Leiste gab, und die
    // Befehle des Markierungsmenüs, der Befehlsbox und der Auswahlwerkzeuge. Ohne Vorgabetaste
    // (außer S), belegbar.
    /// Fusion „Quader“ (Erzeugen).
    CreateBox, "modell.quader", "action-create-box", Model, [];
    /// Fusion „Zylinder“ (Erzeugen).
    CreateCylinder, "modell.zylinder", "action-create-cylinder", Model, [];
    /// Fusion „Kugel“ (Erzeugen).
    CreateSphere, "modell.kugel", "action-create-sphere", Model, [];
    /// „Kegel“ (Erzeugen).
    CreateCone, "modell.kegel", "action-create-cone", Model, [];
    /// Fusion „Fase“ (Ändern), Fenster wie „Bearbeiten → Fase …“.
    Chamfer, "modell.fase", "action-chamfer", Model, [];
    /// Fusion „Schale“ (Ändern, TP 13); in Fusion ohne Vorgabetaste.
    Shell, "modell.schale", "action-shell", Model, [];
    /// Fusion „Verjüngung“ (Ändern, TP 13); in Fusion ohne Vorgabetaste.
    Taper, "modell.verjuengung", "action-taper", Model, [];
    /// Fusion „Fläche versetzen“ (Ändern, TP 13); in Fusion ohne Vorgabetaste.
    OffsetFace, "modell.flaeche_versetzen", "action-offset-face", Model, [];
    /// Fusion „Fläche ersetzen“ (Ändern, TP 13); in Fusion ohne Vorgabetaste.
    ReplaceFace, "modell.flaeche_ersetzen", "action-replace-face", Model, [];
    /// Fusion „Fläche teilen“ (Ändern, TP 13); in Fusion ohne Vorgabetaste.
    SplitFace, "modell.flaeche_teilen", "action-split-face", Model, [];
    /// Fusion „Körper teilen“ (Ändern, TP 13); in Fusion ohne Vorgabetaste.
    SplitBody, "modell.koerper_teilen", "action-split-body", Model, [];
    /// Fusion „Silhouette geteilt“ (Ändern, TP 13); in Fusion ohne Vorgabetaste.
    SilhouetteSplit, "modell.silhouette_teilen", "action-silhouette-split", Model, [];
    /// Fusion „Rechteckige Anordnung“ (Erzeugen, TP 12); in Fusion ohne Vorgabetaste.
    PatternRect, "modell.anordnung_rechteckig", "action-pattern-rect", Model, [];
    /// Fusion „Runde Anordnung“ (Erzeugen, TP 12); in Fusion ohne Vorgabetaste.
    PatternCircle, "modell.anordnung_rund", "action-pattern-circle", Model, [];
    /// Fusion „Anordnung auf Pfad“ (Erzeugen, TP 12); in Fusion ohne Vorgabetaste.
    PatternPath, "modell.anordnung_pfad", "action-pattern-path", Model, [];
    /// Fusion „Spiegeln“ (Erzeugen, TP 12); in Fusion ohne Vorgabetaste.
    MirrorBodies, "modell.spiegeln", "action-mirror-bodies", Model, [];
    /// Boolesche Operation „Vereinigen“ (Fenster wie im Menü).
    BooleanUnion, "modell.vereinigen", "action-boolean-union", Model, [];
    /// Boolesche Operation „Abziehen“.
    BooleanSubtract, "modell.abziehen", "action-boolean-subtract", Model, [];
    /// Boolesche Operation „Schneiden“.
    BooleanIntersect, "modell.schneiden", "action-boolean-intersect", Model, [];
    /// Fenster „Parameter“.
    Parameters, "modell.parameter", "action-parameters", Model, [];
    /// „Netz importieren“ (Datei).
    ImportMesh, "datei.netz_importieren", "action-import-mesh", Model, [];
    /// „STEP importieren“ (Datei).
    ImportStep, "datei.step_importieren", "action-import-step", Model, [];
    /// Fusion „Drücken/Ziehen“ (TP 13).
    PressPull, "modell.druecken_ziehen", "action-press-pull", Model, [key(Key::Q)];
    /// Fenster „Bohrung“ (wie „Erzeugen → Bohrung …“), in Fusion H.
    Hole, "modell.bohrung", "action-hole", Model, [key(Key::H)];
    /// Fenster „Gewinde“ (TP 11 Etappe 2), in Fusion ohne Taste.
    Thread, "modell.gewinde", "action-thread", Model, [];
    /// Fusion „Verschieben/Kopieren“ im Modell (M).
    /// In der Skizze gilt [`Action::SketchMoveCopy`].
    MoveCopy, "modell.verschieben", "action-move-copy", Model, [key(Key::M)];
    /// Fusion „Ausrichten“ (TP 9), ohne Taste wie dort.
    Align, "modell.ausrichten", "action-align", Model, [];
    /// Fusion „Maßstab“ (TP 9), ohne Taste wie dort. In der Skizze gilt [`Action::SketchScale`].
    Scale, "modell.massstab", "action-scale", Model, [];
    /// Merkt sich die gewählten Körper. In der Skizze gilt [`Action::SketchCopy`].
    BodyCopy, "modell.kopieren", "action-body-copy", Model, [ctrl(Key::C)];
    /// Fügt die gemerkten Körper als Kopien ein. In der Skizze gilt [`Action::SketchPaste`].
    BodyPaste, "modell.einfuegen", "action-body-paste", Model, [ctrl(Key::V)];
    /// Fusion „Entfernen“ (Ändern): nimmt die gewählten Körper mit je einem Schritt weg.
    RemoveBody, "modell.entfernen", "action-remove-body", Model, [];
    /// Befehlsbox (Fusion „Konstruktion-Verknüpfungen“), im Modell S.
    CommandBox, "modell.befehlsbox", "action-command-box", Model, [key(Key::S)];
    /// Befehlsbox in der Skizze („Skizze-Verknüpfungen“), S.
    SketchCommandBox, "skizze.befehlsbox", "action-sketch-command-box", Sketch, [key(Key::S)];
    /// Fusion „Nach Name wählen“.
    SelectByName, "auswahl.nach_name", "action-select-by-name", Model, [];
    /// Fusion „Nach Begrenzung auswählen“.
    SelectByBoundary, "auswahl.nach_begrenzung", "action-select-by-boundary", Model, [];
    /// Fusion „Auswahl nach Größe“.
    SelectBySize, "auswahl.nach_groesse", "action-select-by-size", Model, [];
    /// Fusion „Auswahl invertieren“.
    SelectInvert, "auswahl.invertieren", "action-select-invert", Model, [];
    /// Fusion „Anfangsknoten und Umgrenzung“.
    SelectSeedBoundary, "auswahl.anfangsknoten", "action-select-seed-boundary", Model, [];
    /// Fusion „Isolieren“.
    Isolate, "modell.isolieren", "action-isolate", Model, [];
    /// Fusion „Isolierung aufheben“.
    Unisolate, "modell.isolierung_aufheben", "action-unisolate", Model, [];
    /// Fusion „Alle anzeigen“.
    ShowAll, "modell.alle_anzeigen", "action-show-all", Model, [];
    /// Fusion „Auswählbar/Nicht auswählbar“.
    ToggleSelectable, "modell.auswaehlbar", "action-toggle-selectable", Model, [];
    /// Fusion „In Browser suchen“.
    FindInBrowser, "modell.suchen_browser", "action-find-in-browser", Model, [];
    /// Fusion „In Fenster suchen“.
    FindInWindow, "modell.suchen_fenster", "action-find-in-window", Model, [];
    /// Fusion „In Zeitachse suchen“.
    FindInTimeline, "modell.suchen_zeitachse", "action-find-in-timeline", Model, [];
    /// Fusion „Element bearbeiten“: das Feature der gewählten Fläche bearbeiten (wie
    /// „Bearbeiten“ in Browser und Zeitleiste).
    EditFeature, "modell.element_bearbeiten", "action-edit-feature", Model, [];
    /// OK im Markierungsmenü (Mitte des Rads).
    MarkingOk, "menue.markierung_ok", "action-marking-ok", All, [];
    /// Abbrechen im Markierungsmenü.
    MarkingCancel, "menue.markierung_abbrechen", "action-marking-cancel", All, [];
    // Menü „Konstruieren“ (TP 7 E3): zuerst das Benutzerkoordinatensystem; ohne Vorgabetaste
    // wie in Fusion, belegbar.
    /// Fusion „Benutzerkoordinatensystem (BKS)“.
    Ucs, "konstruieren.bks", "action-ucs", Model, [];
    // Menü „Konstruieren“ (Skizzen 6): die Fenster der Konstruktionsebenen; ohne Vorgabetaste
    // wie in Fusion, belegbar.
    /// Fusion „Ebene versetzen“.
    PlaneOffset, "konstruieren.versatzebene", "action-plane-offset", Model, [];
    /// Fusion „Ebene an Winkel“.
    PlaneAngle, "konstruieren.winkelebene", "action-plane-angle", Model, [];
    /// Fusion „Mittelfläche“.
    PlaneMid, "konstruieren.mittelebene", "action-plane-mid", Model, [];
    /// Fusion „Ebene durch drei Punkte“.
    PlaneThreePoints, "konstruieren.drei_punkte", "action-plane-three-points", Model, [];
    /// Fusion „Tangentialebene“.
    PlaneTangent, "konstruieren.tangentialebene", "action-plane-tangent", Model, [];
    // TP 7: die neuen Methoden des Fensters „Konstruktionsgeometrie“ (Namen, Menü und Symbole
    // pflegt Task 7).
    /// Fusion „Lotrechte Ebene“.
    PlanePerpendicular, "konstruieren.senkrechte_ebene", "action-plane-perpendicular", Model, [];
    /// Fusion „Ebene durch zwei Kanten“.
    PlaneEdges, "konstruieren.ebene_zwei_kanten", "action-plane-two-edges", Model, [];
    /// Fusion „Ebene entlang Pfad“.
    PlaneAlongPath, "konstruieren.ebene_entlang_pfad", "action-plane-along-path", Model, [];
    // Konstruktionsachsen (TP 5c): ebenfalls ohne Vorgabetaste (Fusion hat keine), belegbar.
    /// Fusion „Achse durch Zylinder/Kegel/Torus“.
    AxisRevolved, "konstruieren.achse_rotationsflaeche", "action-axis-revolved", Model, [];
    /// Achse lotrecht an einem Punkt einer Fläche.
    AxisPerpAtPoint, "konstruieren.achse_senkrecht_an_punkt", "action-axis-perp-at-point", Model, [];
    /// Fusion „Achse durch zwei Ebenen“.
    AxisTwoPlanes, "konstruieren.achse_zwei_ebenen", "action-axis-two-planes", Model, [];
    /// Fusion „Achse durch zwei Punkte“.
    AxisTwoPoints, "konstruieren.achse_zwei_punkte", "action-axis-two-points", Model, [];
    /// Fusion „Achse durch Kante“.
    AxisEdge, "konstruieren.achse_kante", "action-axis-edge", Model, [];
    /// Fusion „Achse lotrecht zur Fläche“.
    AxisPerpToFace, "konstruieren.achse_senkrecht_zur_flaeche", "action-axis-perp-to-face", Model, [];
    // Konstruktionspunkte (TP 7 E2): ebenfalls ohne Vorgabetaste, belegbar.
    /// Fusion „Punkt an Scheitelpunkt“.
    PointAtPoint, "konstruieren.punkt_scheitelpunkt", "action-point-at-point", Model, [];
    /// Fusion „Punkt durch drei Ebenen“.
    PointThreePlanes, "konstruieren.punkt_drei_ebenen", "action-point-three-planes", Model, [];
    /// Fusion „Punkt an Kante und Ebene“.
    PointEdgePlane, "konstruieren.punkt_kante_ebene", "action-point-edge-plane", Model, [];
    /// Fusion „Punkt durch zwei Kanten“.
    PointTwoEdges, "konstruieren.punkt_zwei_kanten", "action-point-two-edges", Model, [];
    /// Fusion „Punkt entlang Pfad“.
    PointAlongPath, "konstruieren.punkt_entlang_pfad", "action-point-along-path", Model, [];
    /// Fusion „Punkt in der Mitte des Kreises/der Kugel/des Torus“.
    PointCenter, "konstruieren.punkt_mitte", "action-point-center", Model, [];
    // Menü „Prüfen“ (10a).
    /// Fusion „Messen“ (Taste I): im Modell und in der Skizze, in der Zeichnung ohne Wirkung;
    /// auch in schreibgeschützten Versionen (Messen ändert nichts).
    Measure, "pruefen.messen", "action-measure", All, [key(Key::I)];
    // Menü „Bearbeiten“ (Fusion „Ändern“), Material 10b.
    /// Fusion „Physisches Material“: öffnet das Fenster mit der Bibliothek; ohne Vorgabetaste
    /// wie in Fusion, belegbar. Auch in alten Versionen (dort nur zum Ansehen).
    PhysicalMaterial, "bearbeiten.material", "action-physical-material", All, [];
    /// Fusion „Erscheinungsbild“ (Taste A): öffnet das Fenster mit „In diesem Entwurf“ und der
    /// Bibliothek. Auch in alten Versionen (dort nur zum Ansehen, R3).
    Appearance, "bearbeiten.erscheinungsbild", "action-appearance", All, [key(Key::A)];
    // Rechtsklick auf Körper (Fusion „Properties“), Material 10b.
    /// Fusion „Eigenschaften“: Masse, Volumen, Trägheit … der gewählten Körper; ohne
    /// Vorgabetaste wie in Fusion, belegbar. Auch in alten Versionen (ändert nichts).
    Properties, "pruefen.eigenschaften", "action-properties", All, [];
    /// Fusion „Schwerpunkt“ (Prüfen): legt eine Analyse für die gewählten Körper an; ohne
    /// Vorgabetaste wie in Fusion, belegbar. In einer Zeichnung ohne Wirkung.
    CenterOfMass, "pruefen.schwerpunkt", "action-center-of-mass", All, [];
    /// Fusion „Querschnittanalyse“ (Prüfen): Fenster mit Ebene, Abstand und Winkel; ohne
    /// Vorgabetaste wie in Fusion, belegbar. In einer Zeichnung und in alten Versionen ohne Wirkung.
    SectionAnalysis, "pruefen.querschnitt", "action-section-analysis", All, [];
    /// Fusion „Interferenz“ (Prüfen): Fenster mit der Körperauswahl, rechnet alle Paare im
    /// Hintergrund; ohne Vorgabetaste wie in Fusion, belegbar. In einer Zeichnung und in alten
    /// Versionen ohne Wirkung.
    Interference, "pruefen.interferenz", "action-interference", All, [];
    /// Fusion „Zebra-Analyse“ (Prüfen): Fenster mit Körpern, Richtung, Wiederholungen und
    /// Deckkraft; ohne Vorgabetaste wie in Fusion, belegbar. In einer Zeichnung und in alten
    /// Versionen ohne Wirkung.
    ZebraAnalysis, "pruefen.zebra", "action-zebra-analysis", All, [];
    /// Fusion „Entformschräge“ (Draft Analysis, Prüfen): Fenster mit Körpern, Richtung,
    /// Schräge, Toleranzzone und Deckkraft; ohne Vorgabetaste wie in Fusion, belegbar. In einer
    /// Zeichnung und in alten Versionen ohne Wirkung.
    DraftAnalysis, "pruefen.entformschraege", "action-draft-analysis", All, [];
    /// Fusion „Zugänglichkeit“ (Accessibility Analysis, Prüfen): Fenster mit Körpern, Richtung,
    /// „Richtung ändern“ und Deckkraft; ohne Vorgabetaste wie in Fusion, belegbar. In einer
    /// Zeichnung und in alten Versionen ohne Wirkung.
    AccessibilityAnalysis, "pruefen.zugaenglichkeit", "action-accessibility-analysis", All, [];
    /// Fusion „Krümmungskarte“ (Prüfen): Fenster mit Körpern, Art, Darstellung, Skala bzw.
    /// Grenze und Deckkraft; ohne Vorgabetaste wie in Fusion, belegbar. In einer Zeichnung und
    /// in alten Versionen ohne Wirkung.
    CurvatureMap, "pruefen.kruemmung", "action-curvature-map", All, [];
    /// Fusion „Minimalradius“ (Prüfen): Fenster mit Körpern, größtem Werkzeugradius,
    /// Minimalradius, Deckkraft und „Scharfe Kanten“; ohne Vorgabetaste wie in Fusion,
    /// belegbar. In einer Zeichnung und in alten Versionen ohne Wirkung.
    MinimumRadius, "pruefen.minimalradius", "action-minimum-radius", All, [];
    /// Fusion „Isokurven“ (Prüfen): Fenster mit Körpern und Flächen, Typ, Anzahl und
    /// Krümmungskämmen; ohne Vorgabetaste wie in Fusion, belegbar. In einer Zeichnung und in
    /// alten Versionen ohne Wirkung.
    IsocurveAnalysis, "pruefen.isokurven", "action-isocurve-analysis", All, [];
    /// Fusion „Krümmungskamm“ (Prüfen): Fenster mit Körperkanten, Dichte und Maßstab; ohne
    /// Vorgabetaste wie in Fusion, belegbar. In einer Zeichnung und in alten Versionen ohne
    /// Wirkung.
    CurvatureCombAnalysis, "pruefen.kruemmungskamm", "action-comb-analysis", All, [];
    /// „Neu laden“ aller Entwicklungs-Plug-ins (Entwicklermodus im Fenster „Zusatzmodule“); ohne
    /// Vorbelegung (Fusion hat keine), belegbar. Ohne Entwicklermodus tut sie nichts.
    PluginReload, "zusatzmodule.neu-laden", "action-plugin-reload", All, [];
    /// Fusion „Skizzenebene neu festlegen“ für die gewählte Skizze (sonst ein Hinweis); ohne
    /// Vorgabetaste wie in Fusion, belegbar.
    SketchRedefinePlane, "skizze.ebene_neu", "action-sketch-redefine-plane", Model, [];
    /// Fusion „Skizze erstellen“: mit gewählter Ebene oder ebener Fläche sofort, sonst
    /// Wahlmodus im Bild; ohne Vorgabetaste wie in Fusion, belegbar.
    CreateSketch, "modell.skizze_erstellen", "action-create-sketch", All, [];
    // Menü „Einfügen“ (Skizzen 9): ohne Vorgabetaste wie in Fusion, belegbar. DXF und SVG
    // gelten überall (auch in der offenen Skizze, Spec C), die Leinwand nur im Modell.
    /// Fusion „DXF einfügen“.
    InsertDxf, "einfuegen.dxf", "action-insert-dxf", All, [];
    /// Fusion „SVG einfügen“.
    InsertSvg, "einfuegen.svg", "action-insert-svg", All, [];
    /// Fusion „Leinwand“.
    InsertCanvas, "einfuegen.leinwand", "action-insert-canvas", Model, [];
    /// Fusion „Kalibrieren“ für die gewählte Leinwand (sonst ein Hinweis); ohne Vorgabetaste,
    /// belegbar. Gesperrt, solange eine Skizze offen ist.
    CanvasCalibrate, "einfuegen.kalibrieren", "action-canvas-calibrate", Model, [];
    // Skizze: nur Werkzeuge, die es gibt (wie der Klick auf den Knopf der Leiste). Die
    // Esc, Enter und Entf der Skizze sind fest (`sketch_view`), nicht in der Tabelle.
    SketchLine, "skizze.linie", "action-sketch-line", Sketch, [key(Key::L)];
    /// Fusion „Mittelpunktlinie“ (Skizzen 11a): zweite Art des Linienwerkzeugs, ohne Vorgabetaste
    /// wie in Fusion, belegbar.
    SketchMidpointLine, "skizze.mittelpunktlinie", "action-sketch-midpoint-line", Sketch, [];
    // Die Arten der Formen (`sketch_kinds::ToolKind`): Der Name ist der Name der Art, der Knopf
    // der Leiste heißt weiter nach der Form (`sketch_panel::tool_label`). Nur Rechteck und Kreis
    // haben eine Vorgabetaste.
    SketchRectangle, "skizze.rechteck", "action-sketch-rect-2p", Sketch, [key(Key::R)];
    SketchCircle, "skizze.kreis", "action-sketch-circle-center", Sketch, [key(Key::C)];
    SketchRect3P, "skizze.rechteck_3p", "action-sketch-rect-3p", Sketch, [];
    SketchRectCenter, "skizze.rechteck_mitte", "action-sketch-rect-center", Sketch, [];
    SketchCircle2P, "skizze.kreis_2p", "action-sketch-circle-2p", Sketch, [];
    SketchCircle3P, "skizze.kreis_3p", "action-sketch-circle-3p", Sketch, [];
    SketchCircle2T, "skizze.kreis_2t", "action-sketch-circle-2t", Sketch, [];
    SketchCircle3T, "skizze.kreis_3t", "action-sketch-circle-3t", Sketch, [];
    SketchArcCenter, "skizze.bogen_mitte", "action-sketch-arc-center", Sketch, [];
    SketchArc3P, "skizze.bogen_3p", "action-sketch-arc-3p", Sketch, [];
    SketchArcTangent, "skizze.bogen_tangential", "action-sketch-arc-tangent", Sketch, [];
    SketchPolygonCircumscribed, "skizze.polygon_umbeschrieben",
        "action-sketch-polygon-circumscribed", Sketch, [];
    SketchPolygonInscribed, "skizze.polygon_einbeschrieben", "action-sketch-polygon-inscribed",
        Sketch, [];
    SketchPolygonEdge, "skizze.polygon_kante", "action-sketch-polygon-edge", Sketch, [];
    SketchSlotCenterToCenter, "skizze.langloch_mitte_mitte", "action-sketch-slot-center-center",
        Sketch, [];
    SketchSlotOverall, "skizze.langloch_gesamt", "action-sketch-slot-overall", Sketch, [];
    SketchSlotCenterPoint, "skizze.langloch_mittelpunkt", "action-sketch-slot-center-point",
        Sketch, [];
    SketchSlotThreePointArc, "skizze.langloch_bogen_3p", "action-sketch-slot-arc-3p", Sketch, [];
    SketchSlotCenterPointArc, "skizze.langloch_bogen_mitte", "action-sketch-slot-arc-center",
        Sketch, [];
    /// Fusion „Projizieren“.
    SketchProjectEdge, "skizze.projizieren", "action-sketch-project-edge", Sketch, [key(Key::P)];
    /// Fusion „Schneiden“ (Skizzen 6): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchIntersect, "skizze.schneiden", "action-sketch-intersect", Sketch, [];
    /// Fusion „Silhouette“ (Skizzen 6): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchSilhouette, "skizze.silhouette", "action-sketch-silhouette", Sketch, [];
    /// Fusion „3D-Geometrie einbeziehen“ (Skizzen 10): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchInclude3d, "skizze.3d_einbeziehen", "action-sketch-include-3d", Sketch, [];
    /// Fusion „Auf Fläche projizieren“ (Skizzen 10): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchProjectToSurface, "skizze.auf_flaeche_projizieren", "action-sketch-project-to-surface",
        Sketch, [];
    /// Fusion „Schnittkurve“ (Skizzen 10): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchIntersectionCurve, "skizze.schnittkurve", "action-sketch-intersection-curve", Sketch, [];
    /// Fusion „Drehprofil“ (Skizzen 11b): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchSpunProfile, "skizze.drehprofil", "action-sketch-spun-profile", Sketch, [];
    /// Fusion „Isoparametrische Kurve“ (Skizzen 11b): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchIsoparametric, "skizze.isokurve", "action-sketch-isoparametric", Sketch, [];
    // Skizzen 7: die Arten am Spline-Knopf, ohne Vorgabetaste wie in Fusion (Annahme), belegbar.
    /// Fusion „Spline durch Stützpunkte“.
    SketchSplineFit, "skizze.spline_stuetzpunkte", "action-sketch-spline-fit", Sketch, [];
    /// Fusion „Spline mit Kontrollpunkten“.
    SketchSplineControl, "skizze.spline_kontrollpunkte", "action-sketch-spline-control", Sketch, [];
    /// Fusion „Kegelschnitt“.
    SketchConic, "skizze.kegelschnitt", "action-sketch-conic", Sketch, [];
    // Skizzen 7 (D5): Griffe und Änderungen am Spline, ohne Vorgabetaste (Annahme), belegbar.
    /// Fusion „Tangentengriff“: schaltet ihn am gewählten Stützpunkt ein oder aus.
    SketchTangentHandle, "skizze.tangentengriff", "action-sketch-tangent-handle", Sketch, [];
    /// Fusion „Krümmungsgriff“: schaltet ihn am gewählten Stützpunkt ein oder aus.
    SketchCurvatureHandle, "skizze.kruemmungsgriff", "action-sketch-curvature-handle", Sketch, [];
    /// Fügt beim Klick auf einen Spline mit Kontrollpunkten einen Kontrollpunkt ein.
    SketchInsertControlPoint, "skizze.kontrollpunkt_einfuegen",
        "action-sketch-insert-control-point", Sketch, [];
    /// Wechselt den Grad des gewählten Splines mit Kontrollpunkten zwischen 3 und 5.
    SketchSplineDegree, "skizze.spline_grad", "action-sketch-spline-degree", Sketch, [];
    /// Fusion „Stutzen“ (T).
    SketchTrim, "skizze.stutzen", "action-sketch-trim", Sketch, [key(Key::T)];
    /// Fusion „Dehnen“: ohne Vorgabetaste wie in Fusion, belegbar.
    SketchExtend, "skizze.dehnen", "action-sketch-extend", Sketch, [];
    /// Fusion „Brechen“: ohne Vorgabetaste wie in Fusion, belegbar.
    SketchBreak, "skizze.brechen", "action-sketch-break", Sketch, [];
    /// Fusion „Übergangskurve“ (Skizzen 11a): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchBlendCurve, "skizze.uebergangskurve", "action-sketch-blend-curve", Sketch, [];
    // Skizzen 4 (Ändern). F, O und M sind Annahmen nach Fusion; `F` kollidiert nicht mit dem
    // Verrunden des Modells, weil der Bereich ein anderer ist.
    /// Fusion „Skizzenrundung“ (Art Rundung der Liste).
    SketchFillet, "skizze.rundung", "action-sketch-fillet", Sketch, [key(Key::F)];
    /// Art „Gleicher Abstand“ der Skizzenfase.
    SketchChamferEqual, "skizze.fase_gleich", "action-sketch-chamfer-equal", Sketch, [];
    /// Art „Abstand und Winkel“ der Skizzenfase.
    SketchChamferDistanceAngle, "skizze.fase_winkel", "action-sketch-chamfer-distance-angle",
        Sketch, [];
    /// Art „Zwei Abstände“ der Skizzenfase.
    SketchChamferTwoDistances, "skizze.fase_zwei", "action-sketch-chamfer-two-distances",
        Sketch, [];
    /// Fusion „Versatz“ (O).
    SketchOffset, "skizze.versatz", "action-sketch-offset", Sketch, [key(Key::O)];
    /// Fusion „Verschieben/Kopieren“ (M).
    SketchMoveCopy, "skizze.verschieben", "action-sketch-move-copy", Sketch, [key(Key::M)];
    /// Fusion „Skizzenmaßstab“: ohne Vorgabetaste, belegbar.
    SketchScale, "skizze.massstab", "action-sketch-scale", Sketch, [];
    /// Fusion „Skizzenbemaßung“ (D, Skizzen 5). Das D der Zeichnung gilt in einem anderen
    /// Bereich, die beiden stoßen sich nicht.
    SketchDimension, "skizze.bemassen", "action-sketch-dimension", Sketch, [key(Key::D)];
    /// Fusion „Rechteckige Anordnung“ (Skizzen 5): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchPatternRect, "skizze.muster_rechteck", "action-sketch-pattern-rect", Sketch, [];
    /// Fusion „Runde Anordnung“ (Skizzen 5): ohne Vorgabetaste wie in Fusion, belegbar.
    SketchPatternCircular, "skizze.muster_kreis", "action-sketch-pattern-circular", Sketch, [];
    /// „Anordnung auf Pfad“ in der Skizze (TP 12): ohne Vorgabetaste, belegbar.
    SketchPatternPath, "skizze.muster_pfad", "action-sketch-pattern-path", Sketch, [];
    /// Fusion „Text“ (Skizzen 8): im Menü „Erzeugen“, nicht in der Leiste; ohne Vorgabetaste
    /// (**Annahme**: Fusion hat keine), belegbar.
    SketchText, "skizze.text", "action-sketch-text", Sketch, [];
    /// Öffnet den gewählten Text zum Ändern wie der Doppelklick (Skizzen 8, Spec C8); ohne
    /// Vorgabetaste (**Annahme**), belegbar.
    SketchTextEdit, "skizze.text_bearbeiten", "action-sketch-text-edit", Sketch, [];
    /// Fusion „Text auflösen“ (Skizzen 8, Spec C9): alle gewählten Texte in einem Schritt; ohne
    /// Vorgabetaste (**Annahme**), belegbar.
    SketchTextExplode, "skizze.text_aufloesen", "action-sketch-text-explode", Sketch, [];
    /// Fusion „Blick auf“ (Look At): wie der Knopf in der Skizzenpalette; ohne Vorgabetaste.
    SketchLookAt, "skizze.blick_auf", "action-sketch-look-at", Sketch, [];
    /// Schalter „Skizzenraster“ der Skizzenpalette; ohne Vorgabetaste.
    SketchToggleGrid, "skizze.raster", "action-sketch-toggle-grid", Sketch, [];
    /// Schalter „Fang“ der Skizzenpalette; ohne Vorgabetaste.
    SketchToggleSnap, "skizze.fang", "action-sketch-toggle-snap", Sketch, [];
    /// Fusion „Slice“ (Skizzen 12): Haken im Skizzenfeld, gehört zur Skizze; ohne Vorgabetaste.
    SketchSlice, "skizze.slice", "action-sketch-slice", Sketch, [];
    /// Öffnet und schließt das Aufklappfeld „Anzeigeoptionen“ im Skizzenfeld (Skizzen 12); ohne
    /// Vorgabetaste.
    SketchDisplayMenu, "skizze.anzeige_menue", "action-sketch-display-menu", Sketch, [];
    /// Fusion „Profil anzeigen“ (Skizzen 12): Haken im Skizzenfeld; ohne Vorgabetaste.
    SketchShowProfile, "skizze.profil_anzeigen", "action-sketch-show-profile", Sketch, [];
    /// Fusion „Punkte anzeigen“ (Skizzen 12): Haken im Skizzenfeld; ohne Vorgabetaste.
    SketchShowPoints, "skizze.punkte_anzeigen", "action-sketch-show-points", Sketch, [];
    /// Fusion „Maße anzeigen“ (Skizzen 12): Haken im Skizzenfeld; ohne Vorgabetaste.
    SketchShowDimensions, "skizze.masse_anzeigen", "action-sketch-show-dimensions", Sketch, [];
    /// Fusion „Abhängigkeiten anzeigen“ (Skizzen 12): Haken im Skizzenfeld; ohne Vorgabetaste.
    SketchShowConstraints, "skizze.abhaengigkeiten_anzeigen", "action-sketch-show-constraints",
        Sketch, [];
    /// Fusion „Konstruktionsgeometrie anzeigen“ (Skizzen 12): Haken im Skizzenfeld; ohne
    /// Vorgabetaste.
    SketchShowConstruction, "skizze.konstruktion_anzeigen", "action-sketch-show-construction",
        Sketch, [];
    /// Fusion „Projizierte Geometrie anzeigen“ (Skizzen 12): Haken im Skizzenfeld; ohne
    /// Vorgabetaste.
    SketchShowProjected, "skizze.projiziert_anzeigen", "action-sketch-show-projected", Sketch, [];
    /// Wählt das zuletzt benutzte Skizzenwerkzeug wieder (eigenes Gedächtnis, siehe
    /// `commands::LastCommand`).
    SketchRepeatLast, "skizze.werkzeug_wiederholen", "action-sketch-repeat-last", Sketch,
        [key(Key::Space)];
    /// Wie der Knopf im Skizzenfeld (Fusion „Normal / Hilfslinie“): nur mit ausgewählten Kurven.
    SketchConstruction, "skizze.konstruktion", "action-sketch-construction", Sketch, [key(Key::X)];
    /// Wie der Knopf im Skizzenfeld: schaltet die ausgewählten Linien zwischen Mittellinie und
    /// normal um (ohne Vorgabetaste).
    SketchCenterline, "skizze.mittellinie", "action-sketch-centerline", Sketch, [];
    /// Fusion „Krümmungsanzeige ein/aus“ (Toggle Curvature Display, Skizzen 11a): wie der Menüpunkt
    /// im Rechtsklickmenü der gewählten Kurve; ohne Vorgabetaste wie in Fusion.
    SketchToggleCurvature, "skizze.kruemmungsanzeige", "action-sketch-toggle-curvature", Sketch, [];
    /// Fusion „Unterbestimmte finden“ (Find Under-Constrained, Skizzen 11a): öffnet die Liste im
    /// Skizzenfeld; ohne Vorgabetaste wie in Fusion.
    SketchFindUnderConstrained, "skizze.unterbestimmte_finden", "action-sketch-find-under", Sketch, [];
    /// Fusion „Skizze berechnen“ (Compute Sketch, Skizzen 11a): wie der Knopf im Skizzenfeld;
    /// ohne Vorgabetaste wie in Fusion.
    SketchCompute, "skizze.berechnen", "action-sketch-compute", Sketch, [];
    /// Fusion „Verknüpfung aufheben“ (Skizzen 6): wie der Knopf im Skizzenfeld, nur mit
    /// ausgewählten projizierten Kurven; ohne Vorgabetaste wie in Fusion.
    SketchBreakLink, "skizze.verknuepfung_aufheben", "action-sketch-break-link", Sketch, [];
    // Skizzen 5: wie die Knöpfe im Skizzenfeld, auf die Auswahl; ohne Vorgabetaste wie in Fusion.
    /// Fusion „Konzentrisch“.
    SketchConcentric, "skizze.konzentrisch", "action-sketch-concentric", Sketch, [];
    /// Fusion „Kollinear“.
    SketchCollinear, "skizze.kollinear", "action-sketch-collinear", Sketch, [];
    /// Fusion „Glatt“.
    SketchSmooth, "skizze.glatt", "action-sketch-smooth", Sketch, [];
    // Skizzen 11b: Zwischenablage der Skizze. Die drei Tasten kommen von egui nicht als Tasten,
    // sondern als `Event::Copy`/`Cut`/`Paste`; `keymap::clipboard_keys` macht sie vor dem
    // Verteiler dazu, damit die Belegung (auch eine Umbelegung) gilt.
    /// Fusion „Kopieren“ (Copy): die Auswahl der offenen Skizze in die Zwischenablage.
    SketchCopy, "skizze.kopieren", "action-sketch-copy", Sketch, [ctrl(Key::C)];
    /// Fusion „Ausschneiden“ (Cut): kopieren und löschen wie Entf, ein Schritt.
    SketchCut, "skizze.ausschneiden", "action-sketch-cut", Sketch, [ctrl(Key::X)];
    /// Fusion „Einfügen“ (Paste): die Zwischenablage an die Lage der Quelle, danach Verschieben.
    SketchPaste, "skizze.einfuegen", "action-sketch-paste", Sketch, [ctrl(Key::V)];
    /// Fusion „Skizze fertig stellen“ (Finish Sketch): beendet die offene Skizze wie der Knopf unten.
    /// Fusion hat dafür keine Taste.
    FinishSketch, "skizze.fertig_stellen", "action-finish-sketch", Sketch, [];
    /// Einpassen in der offenen Skizze: F6 und Doppelklick Mitte wie im Modell (Fusion passt auch
    /// dort ein). Eigene Aktion, weil „Überall“ sich mit F6 der Zeichenfläche stören würde.
    SketchFit, "skizze.einpassen", "action-sketch-fit", Sketch,
        [key(Key::F6), double_click(MouseButton::Middle)];
    /// Wie [`Action::ShowShortcuts`], in der offenen Skizze (eine Aktion hat nur einen Bereich).
    SketchShowShortcuts, "skizze.tastenkuerzel", "action-sketch-show-shortcuts", Sketch, [];
    // Skizzen 10 (3D-Skizze): Tasten der Triade wie Fusion. Die Triade zeichnet Task 10; bis
    // dahin ändern die Aktionen nur den Zustand der Sitzung (Ebene, Griff, Sperre).
    /// Fusion: Alt allein gedrückt und losgelassen schaltet die aktive Triadenebene reihum.
    SketchTriadCyclePlane, "skizze.triade_ebene", "action-sketch-triad-plane", Sketch,
        [Binding::Modifier(ModKey::Alt)];
    /// Fusion: Tab macht reihum einen Drehgriff der Triade aktiv.
    SketchTriadCycleHandle, "skizze.triade_griff", "action-sketch-triad-handle", Sketch,
        [key(Key::Tab)];
    /// Fusion: Pfeil hoch (gehalten) sperrt die Lage in der aktiven Ebene; der Zeiger bewegt
    /// dann nur entlang der Ebenennormale. Wirkt nur, solange die Taste gehalten wird
    /// ([`super::dispatch::held`]); `run_action` tut nichts.
    SketchLockZ, "skizze.z_sperren", "action-sketch-lock-z", Sketch, [key(Key::ArrowUp)];
    // Zeichnung: die vorhandenen Werkzeuge (wie ihr Schalter). Entf (Gewähltes
    // löschen) ist fest (`drawing_view`).
    /// Werkzeug „Maß“ ein/aus (Fusion „Bemaßung“).
    DrawingDimension, "zeichnung.mass", "action-drawing-dimension", Drawing, [key(Key::D)];
    /// Werkzeug „Position“ ein/aus (Fusion „Ballon“).
    DrawingBalloon, "zeichnung.position", "action-drawing-balloon", Drawing, [key(Key::B)];
    /// Werkzeug „Mittelpunktmarke“ ein/aus.
    DrawingCenterMark, "zeichnung.mittelpunktmarke", "center-mark-tool", Drawing, [key(Key::C)];
    /// Werkzeug „Projizierte Ansicht“ ein/aus.
    DrawingProjectedView, "zeichnung.projizierte_ansicht", "projected-view-tool", Drawing, [key(Key::P)];
    /// Werkzeug „Text“ ein/aus.
    DrawingText, "zeichnung.text", "sheet-text-tool", Drawing, [key(Key::T)];
    /// Werkzeug „Verschieben“ ein/aus.
    DrawingMove, "zeichnung.verschieben", "sheet-move-tool", Drawing, [key(Key::M)];
    /// Blatt einpassen (Fusion „Einpassen“, F6).
    DrawingFit, "zeichnung.einpassen", "action-drawing-fit", Drawing, [key(Key::F6)];
    // Zeichenfläche eines Plug-in-Arbeitsbereichs (Plug-ins Etappe 3): die Bedienung der Fläche
    // selbst; Löschen und alles Weitere sind Befehle des Plug-ins.
    /// Fang auf das Gitter ein/aus (wie in der Skizze).
    CanvasToggleGridSnap, "flaeche.fang-raster", "action-canvas-toggle-grid-snap", Canvas, [];
    /// Ansicht einpassen (Fusion „Einpassen“, F6).
    CanvasFit, "flaeche.einpassen", "action-canvas-fit", Canvas, [key(Key::F6)];
    // Zwischenablage der Plug-in-Fläche (Etappe 4): Kopieren, Ausschneiden und Einfügen gehen als
    // `on-copy`, `on-cut` und `on-paste` an das Plug-in der Fläche, die den Tastaturfokus hat.
    /// Kopieren: das Plug-in schreibt in die Zwischenablage (`on-copy`).
    CanvasCopy, "flaeche.kopieren", "action-canvas-copy", Canvas, [ctrl(Key::C)];
    /// Ausschneiden (`on-cut`).
    CanvasCut, "flaeche.ausschneiden", "action-canvas-cut", Canvas, [ctrl(Key::X)];
    /// Einfügen: der Text der Systemzwischenablage geht an das Plug-in (`on-paste`).
    CanvasPaste, "flaeche.einfuegen", "action-canvas-paste", Canvas, [ctrl(Key::V)];
}

impl Action {
    /// Werkzeug, Priorität oder „Durch alles wählen“ des Menüs „Auswählen“ (TP 8), dazu die
    /// Suchen „In Browser/Fenster/Zeitachse suchen“ (TP 8 E3)? Sie ändern nichts am Dokument und
    /// gelten auch in alten Versionen. Nicht dabei: „Anfangsknoten und Umgrenzung“, dessen OK
    /// einen Auswahlsatz anlegt (alte Versionen gesperrt).
    pub fn selection_tool(self) -> bool {
        matches!(
            self,
            Action::SelectWindow
                | Action::SelectFreehand
                | Action::SelectPaint
                | Action::SelectPriorityBody
                | Action::SelectPriorityFace
                | Action::SelectPriorityEdge
                | Action::SelectThrough
                | Action::SelectByName
                | Action::SelectByBoundary
                | Action::SelectInvert
                | Action::SelectBySize
                | Action::FindInBrowser
                | Action::FindInWindow
                | Action::FindInTimeline
        )
    }

    /// Merkt sich „Letzten Befehl wiederholen“ diese Aktion? Nur Erzeugen- und
    /// Bearbeiten-Befehle mit eigenem Fenster oder Werkzeug und die Werkzeuge der Skizze (mit
    /// eigenem Gedächtnis); nicht Datei, Rückgängig, Ansicht, Sichtbarkeit, Löschen
    /// und Entfernen (ohne Fenster), die Schalter der Zeichnung und das Wiederholen selbst.
    pub fn repeatable(self) -> bool {
        matches!(
            self,
            Action::ExtrudeSketch
                | Action::RevolveSketch
                | Action::Hole
                | Action::Thread
                | Action::Fillet
                | Action::Chamfer
                | Action::Shell
                | Action::PressPull
                | Action::OffsetFace
                | Action::ReplaceFace
                | Action::SplitFace
                | Action::Taper
                | Action::SplitBody
                | Action::SilhouetteSplit
                | Action::PatternRect
                | Action::PatternCircle
                | Action::PatternPath
                | Action::MirrorBodies
                | Action::CreateSketch
                | Action::CreateBox
                | Action::CreateCylinder
                | Action::CreateSphere
                | Action::CreateCone
                | Action::BooleanUnion
                | Action::BooleanSubtract
                | Action::BooleanIntersect
                | Action::MoveCopy
                | Action::Align
                | Action::Scale
        ) || self == Action::Ucs
            || crate::plane_dialog::PlaneCommand::for_action(self).is_some()
            || crate::axis_info::AxisCommand::for_action(self).is_some()
            || crate::point_info::PointCommand::for_action(self).is_some()
            || self.sketch_tool().is_some()
    }

    /// Beendet diese Aktion, über eine Taste ausgelöst, das laufende Werkzeug eines Plug-ins? Ja
    /// für jeden Befehl des Programms; nein für die Tasten der Fläche selbst (Einpassen, Fang):
    /// sie wirken mitten im Werkzeug.
    pub fn ends_canvas_tool(self) -> bool {
        self.area() != Area::Canvas
    }

    /// Das Skizzenwerkzeug, das diese Aktion wählt.
    pub fn sketch_tool(self) -> Option<crate::sketch_state::Tool> {
        use crate::sketch_state::Tool;
        match self {
            Action::SketchLine => Some(Tool::Line),
            Action::SketchProjectEdge => Some(Tool::ProjectEdge),
            Action::SketchTrim => Some(Tool::Trim),
            Action::SketchInsertControlPoint => Some(Tool::InsertControlPoint),
            Action::SketchExtend => Some(Tool::Extend),
            Action::SketchBreak => Some(Tool::Break),
            Action::SketchOffset => Some(Tool::Offset),
            Action::SketchMoveCopy => Some(Tool::MoveCopy),
            Action::SketchScale => Some(Tool::Scale),
            Action::SketchBlendCurve => Some(Tool::BlendCurve),
            Action::SketchDimension => Some(Tool::Dimension),
            Action::SketchText => Some(Tool::Text),
            _ => self.sketch_kind().map(crate::sketch_kinds::ToolKind::tool),
        }
    }

    /// Die Art einer Form, die diese Aktion wählt.
    pub fn sketch_kind(self) -> Option<crate::sketch_kinds::ToolKind> {
        crate::sketch_kinds::ToolKind::ALL
            .iter()
            .copied()
            .find(|k| k.action() == self)
    }

    /// Die Aktion, die die Art `kind` wählt.
    pub fn for_kind(kind: crate::sketch_kinds::ToolKind) -> Action {
        kind.action()
    }

    /// Die Aktion, die das Skizzenwerkzeug `tool` wählt (nicht jedes Werkzeug hat eine); bei
    /// einer Form die ihrer ersten Art.
    pub fn for_sketch_tool(tool: crate::sketch_state::Tool) -> Option<Action> {
        Action::ALL
            .iter()
            .copied()
            .find(|a| a.sketch_tool() == Some(tool))
    }

    /// Wertet diese Aktion eine Belegung „Umschalttaste allein“ ([`Binding::Modifier`]) aus? Nur
    /// die Tasten der Triade (Skizzen 10): Ebene und Griff über den Tipp
    /// ([`super::dispatch::tap_actions`]), „Z sperren“ über das Halten ([`super::dispatch::held`]).
    /// Für alle anderen lehnen Erfassung und Konfiguration so eine Belegung ab.
    pub fn accepts_modifier(self) -> bool {
        matches!(
            self,
            Action::SketchTriadCyclePlane | Action::SketchTriadCycleHandle | Action::SketchLockZ
        )
    }

    /// Nimmt die Aktion einen Doppelklick ([`super::Gesture::DoubleClick`])? Nur die
    /// Ansichtsbefehle, die die 3D-Ansicht selbst ausführt ([`Action::view_command`]); für alle
    /// anderen lehnen Erfassung und Konfiguration so eine Belegung ab.
    pub fn accepts_double_click(self) -> bool {
        self.view_command().is_some_and(|c| !c.is_tool())
    }

    /// Der Ansichtsbefehl dieser Aktion (Einpassen, Start, Kameraart, Stil, Objektsichtbarkeit);
    /// `None` für alle anderen.
    pub fn view_command(self) -> Option<ViewCommand> {
        use crate::nav_tool::{NavTool, OrbitKind};
        use planora_feature::CameraMode;
        use planora_render::VisualStyle;
        Some(match self {
            Action::ViewFit | Action::SketchFit => ViewCommand::Fit,
            Action::ViewHome => ViewCommand::Home,
            Action::ViewOrbitFree => ViewCommand::Orbit(OrbitKind::Free),
            Action::ViewOrbitConstrained => ViewCommand::Orbit(OrbitKind::Constrained),
            Action::ViewPanTool => ViewCommand::Tool(NavTool::Pan),
            Action::ViewZoomTool => ViewCommand::Tool(NavTool::Zoom),
            Action::ViewWindowZoom => ViewCommand::Tool(NavTool::WindowZoom),
            Action::ViewLookAt => ViewCommand::Tool(NavTool::LookAt),
            Action::ViewSetOrbitCenter => ViewCommand::Tool(NavTool::OrbitCenter),
            Action::ViewResetOrbitCenter => ViewCommand::ResetOrbitCenter,
            Action::CameraOrthographic => ViewCommand::Camera(CameraMode::Orthographic),
            Action::CameraPerspective => ViewCommand::Camera(CameraMode::Perspective),
            Action::CameraPerspectiveOrthoFaces => {
                ViewCommand::Camera(CameraMode::PerspectiveOrthoFaces)
            }
            Action::StyleShaded => ViewCommand::Style(VisualStyle::Shaded),
            Action::StyleShadedHidden => ViewCommand::Style(VisualStyle::ShadedHiddenEdges),
            Action::StyleShadedVisible => ViewCommand::Style(VisualStyle::ShadedVisibleEdges),
            Action::StyleWireframe => ViewCommand::Style(VisualStyle::Wireframe),
            Action::StyleWireframeHidden => ViewCommand::Style(VisualStyle::WireframeHiddenEdges),
            Action::StyleWireframeVisible => ViewCommand::Style(VisualStyle::WireframeVisibleEdges),
            Action::ViewMultiToggle => ViewCommand::MultiToggle,
            Action::ViewSync => ViewCommand::Sync,
            Action::ViewReset => ViewCommand::Reset,
            Action::ObjectVisibilityAll => ViewCommand::ObjectVisibility(None),
            a => {
                let kind = crate::object_visibility::ObjectKind::ALL
                    .into_iter()
                    .find(|k| k.action() == a)?;
                ViewCommand::ObjectVisibility(Some(kind))
            }
        })
    }

    /// Lässt die Aktion ein laufendes Navigationswerkzeug stehen? Ja für Ansichtsbefehle (ein
    /// anderes Navigationswerkzeug ersetzt es beim Start) und die Mausgesten Schwenken, Drehen,
    /// Zoomen; jeder andere Befehl beendet es wie in Fusion.
    pub fn keeps_nav_tool(self) -> bool {
        self.view_command().is_some()
            || matches!(self, Action::ViewPan | Action::ViewOrbit | Action::ViewZoom)
            // OK/Abbrechen gelten dem laufenden Befehl, auch dem Navigationswerkzeug selbst.
            || matches!(self, Action::MarkingOk | Action::MarkingCancel)
            // Die Befehlsbox ist kein Befehl: Sie öffnet bei laufendem Werkzeug nicht (TP 8 E3).
            || matches!(self, Action::CommandBox | Action::SketchCommandBox)
    }

    /// Stelle in [`Action::ALL`] (die Varianten stehen dort in Tabellenreihenfolge).
    pub(super) fn index(self) -> usize {
        self as usize
    }

    /// Die Aktion zu einer Id aus der Konfiguration.
    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|a| a.id() == id)
    }
}

/// Ein Ansichtsbefehl der Tastenbelegung: wirkt auf das aktive Fenster, ist Ansichtszustand
/// (nicht „geändert“, kein Rückgängig-Schritt) und geht deshalb auch in alten Versionen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewCommand {
    /// [`crate::state::AppState::frame_all`].
    Fit,
    /// [`crate::state::AppState::go_home`].
    Home,
    /// [`crate::state::AppState::set_camera_mode`].
    Camera(planora_feature::CameraMode),
    /// [`crate::state::AppState::set_visual_style`].
    Style(planora_render::VisualStyle),
    /// Orbit-Werkzeug mit dieser Art starten ([`crate::state::AppState::start_nav_tool`]); die
    /// Art gilt auch für Umschalt+Mitte.
    Orbit(crate::nav_tool::OrbitKind),
    /// Schwenk-, Zoom-, Fenster-Zoom- oder Blick-auf-Werkzeug starten oder den Orbitmittelpunkt
    /// festlegen.
    Tool(crate::nav_tool::NavTool),
    /// Orbitmittelpunkt zurücksetzen ([`crate::state::AppState::reset_pivot`]).
    ResetOrbitCenter,
    /// Eine oder vier Ansichten ([`crate::state::AppState::toggle_view_panes`]).
    MultiToggle,
    /// Ansichten synchronisieren ein/aus ([`crate::state::AppState::toggle_sync_views`]).
    Sync,
    /// Ansichten zurücksetzen ([`crate::state::AppState::reset_views`]).
    Reset,
    /// Einen Schalter der „Objektsichtbarkeit“ umschalten
    /// ([`crate::state::AppState::toggle_object_kind`]); `None`: „Alle Arbeitselemente“
    /// ([`crate::state::AppState::toggle_all_work_features`]). Gilt für alle Fenster.
    ObjectVisibility(Option<crate::object_visibility::ObjectKind>),
}

impl ViewCommand {
    /// Führt den Befehl im aktiven Fenster von `state` aus.
    pub fn run(self, state: &mut crate::state::AppState) {
        match self {
            ViewCommand::Fit => state.frame_all(),
            ViewCommand::Home => state.go_home(),
            ViewCommand::Camera(mode) => state.set_camera_mode(mode),
            ViewCommand::Style(style) => state.set_visual_style(style),
            ViewCommand::Orbit(kind) => {
                state.orbit_kind = kind;
                state.start_nav_tool(crate::nav_tool::NavTool::Orbit);
            }
            ViewCommand::Tool(tool) => state.start_nav_tool(tool),
            ViewCommand::ResetOrbitCenter => state.reset_pivot(),
            ViewCommand::MultiToggle => state.toggle_view_panes(),
            ViewCommand::Sync => state.toggle_sync_views(),
            ViewCommand::Reset => state.reset_views(),
            ViewCommand::ObjectVisibility(Some(kind)) => state.toggle_object_kind(kind),
            ViewCommand::ObjectVisibility(None) => state.toggle_all_work_features(),
        }
    }

    /// Startet der Befehl ein Navigationswerkzeug (statt die Ansicht sofort zu ändern)? Solche
    /// Befehle nehmen keinen Doppelklick.
    pub fn is_tool(self) -> bool {
        matches!(self, ViewCommand::Orbit(_) | ViewCommand::Tool(_))
    }
}

const fn key(key: Key) -> Binding {
    Binding::Key(KeyChord {
        key,
        ctrl: false,
        shift: false,
        alt: false,
    })
}

const fn shift(key: Key) -> Binding {
    Binding::Key(KeyChord {
        key,
        ctrl: false,
        shift: true,
        alt: false,
    })
}

const fn ctrl(key: Key) -> Binding {
    Binding::Key(KeyChord {
        key,
        ctrl: true,
        shift: false,
        alt: false,
    })
}

const fn ctrl_shift(key: Key) -> Binding {
    Binding::Key(KeyChord {
        key,
        ctrl: true,
        shift: true,
        alt: false,
    })
}

const fn drag(button: MouseButton, shift: bool) -> Binding {
    Binding::Mouse(Gesture::Drag {
        button,
        ctrl: false,
        shift,
        alt: false,
    })
}

const fn double_click(button: MouseButton) -> Binding {
    Binding::Mouse(Gesture::DoubleClick {
        button,
        ctrl: false,
        shift: false,
        alt: false,
    })
}

const WHEEL: Binding = Binding::Mouse(Gesture::Wheel {
    ctrl: false,
    shift: false,
    alt: false,
});

const CTRL_WHEEL: Binding = Binding::Mouse(Gesture::Wheel {
    ctrl: true,
    shift: false,
    alt: false,
});
