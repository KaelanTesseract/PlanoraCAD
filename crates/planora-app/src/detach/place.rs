//! Plätze und ihre Schlüssel in der Konfiguration.

/// Ein Platz, der sich als eigenes Fenster abdocken lässt.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    Tree,
    Right,
    SketchSide,
    Dialog(&'static str),
    /// Die Fläche eines Plug-in-Arbeitsbereichs im eigenen Fenster (Plug-ins Etappe 3, Task 13);
    /// der Index ist der von [`crate::canvas::registry::WsRef`].
    Canvas(u16),
}

/// Alle Dialogschlüssel (`Dialog::dock_key`): fest und sprachunabhängig, je Dialog bzw. je
/// Feature-Art einer. Der Test `tests/dialog_dock_keys.rs` hält die Liste und die Aufrufe
/// gleich.
pub const DIALOG_KEYS: &[&str] = &[
    "about",
    "boolean",
    // Erzeugen (`create_dialog`), je Art
    "box",
    "cylinder",
    "sphere",
    "cone",
    "extrude",
    "revolve",
    // Bohrung (`hole_dialog`, TP 11): Anlegen und Bearbeiten in einem Fenster
    "hole",
    // Verrunden und Fase (`blend_dialog`)
    "fillet",
    "chamfer",
    "shell",
    "offset_face",
    "press_pull",
    "replace_face",
    // Gewinde (`thread_dialog`, TP 11 Etappe 2): Anlegen und Bearbeiten in einem Fenster
    "thread",
    "split_body",
    "split_face",
    "taper",
    "silhouette_split",
    // Anordnung und Spiegeln (`pattern_dialog`, `mirror_dialog`, TP 12)
    "pattern",
    "mirror_bodies",
    // Bearbeiten eines Features (`feature_dialog`), je Art; eigene Plätze, weil das Fenster
    // „Bearbeiten“ neben dem Erzeugen-Fenster derselben Art offen sein kann
    "edit_box",
    "edit_cylinder",
    "edit_sphere",
    "edit_cone",
    "edit_extrude",
    "edit_revolve",
    "edit_fillet",
    "edit_chamfer",
    "edit_feature",
    // Konstruktionsgeometrie (`construct_dialog`, TP 7): Ebenen und Achsen in einem Fenster
    "construct",
    // Benutzerkoordinatensystem (`ucs_dialog`, TP 7 E3)
    "ucs",
    // Verschieben/Kopieren von Körpern (`move_dialog`, TP 9)
    "move_bodies",
    // Ausrichten von Körpern (`align_dialog`, TP 9)
    "align",
    // Maßstab für Körper (`scale_dialog`, TP 9)
    "scale_bodies",
    // Prüfen → Messen (10a)
    "measure",
    // Bearbeiten → Physisches Material (10b) und sein Fenster „Kopieren und bearbeiten“
    "material",
    "material_edit",
    // Bearbeiten → Erscheinungsbild und sein Fenster „Eigene Farbe“
    "appearance",
    "appearance_custom",
    // Rechtsklick auf Körper → Eigenschaften (10b)
    "properties",
    // Prüfen → Schwerpunkt (10b)
    "center_of_mass",
    // Prüfen → Querschnittanalyse (10c)
    "section_analysis",
    // Prüfen → Interferenz (Kollision): Eingabe und Ergebnis
    "interference",
    "interference_results",
    // Prüfen → Zebra-Analyse (10e)
    "zebra",
    // Prüfen → Entformschräge (10g)
    "draft",
    // Prüfen → Zugänglichkeit (10g)
    "accessibility",
    // Prüfen → Krümmungskarte (10f)
    "curvature_map",
    // Prüfen → Minimalradius (10f)
    "min_radius",
    // Prüfen → Isokurvenanalyse (10h)
    "isocurves",
    // Prüfen → Krümmungskammanalyse (10h)
    "curvature_comb",
    // Auswählen → Auswahlwerkzeuge → Nach Name wählen, Nach Begrenzung auswählen, Auswahl nach
    // Größe, Anfangsknoten und Umgrenzung (TP 8 E3)
    "select_by_name",
    "select_by_boundary",
    "select_by_size",
    "select_seed_boundary",
    // Einfügen (Skizzen 9)
    "insert_dxf",
    "insert_svg",
    "canvas",
    // Auf Fläche projizieren und Schnittkurve (Skizzen 10)
    "sketch_project_to_surface",
    "sketch_intersection_curve",
    // Drehprofil (Skizzen 11b)
    "sketch_spun_profile",
    "sketch_isoparametric",
    // Krümmungsanzeige einrichten (Skizzen 11a)
    "curvature_display",
    // Verlorene Projektionen verwalten (Skizzen 11a)
    "lost_projections",
    // Skizze als DXF speichern (Skizzen 11b)
    "sketch_dxf",
    // Skizzengruppe umbenennen (Skizzen 11b)
    "tree_group_rename",
    "tree_analysis_rename",
    // Baum und Zeichnung
    "tree_rename",
    "tree_delete",
    "drawing_rename",
    "drawing_delete",
    "dimension_delete",
    "dimension_edit",
    "drawing_text",
    "drawing_move",
    "drawing_new",
    "sheet_info",
    // Austausch
    "export",
    "mesh_import",
    "step_import",
    // Fenster
    "addins",
    "parameters",
    "projects",
    "settings",
    "shortcuts",
    "feedback",
    "update_done",
    // Beschriebene Dialoge der Plug-ins (`plugin_dialog`), ein Platz für alle
    "plugin_dialog",
    // Einstellungsdialog eines Plug-ins (`plugin_settings`, Plug-ins Etappe 4)
    "plugin_settings",
    // Protokoll je Plug-in (`plugin_log_window`, Plug-ins Etappe 7)
    "plugin_log",
];

/// Die abdockbaren Felder (alle Plätze außer den Dialogen).
pub const FIELDS: [Place; 3] = [Place::Tree, Place::Right, Place::SketchSide];

/// Schlüssel einer Fläche mit unbekanntem Index (nie in `config.json`).
pub(super) const UNKNOWN_CANVAS: &str = "canvas:?";

impl Place {
    /// Ein Feld (Baum, rechte Spalte, Skizzenfeld)? Dialoge und die Fläche eines Arbeitsbereichs
    /// nicht.
    pub fn is_field(self) -> bool {
        matches!(self, Place::Tree | Place::Right | Place::SketchSide)
    }

    /// Schlüssel in `config.json` (`detached`).
    pub fn key(self) -> String {
        match self {
            Place::Tree => "tree".to_string(),
            Place::Right => "right".to_string(),
            Place::SketchSide => "sketch_side".to_string(),
            Place::Dialog(k) => format!("dialog:{k}"),
            // `canvas:<plug-in>/<arbeitsbereich>`; ein unbekannter Index wird nie gespeichert
            // ([`DetachState::set`]).
            Place::Canvas(i) => crate::canvas::registry::key(crate::canvas::registry::WsRef(i))
                .unwrap_or_else(|| UNKNOWN_CANVAS.to_string()),
        }
    }
}
