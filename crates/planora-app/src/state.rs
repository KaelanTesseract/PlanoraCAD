use crate::construct_object::ConstructKind;
use crate::history::{History, sketch_bytes};
use crate::measure_topo::{refind_edge, refind_edge_end, refind_face};
use crate::msg::Msg;
use crate::select_filter::SelectionTools;
use crate::selection::{SelectMode, Selection};
use crate::sketch_state::SketchSession;
use crate::view_panes::ViewPanes;
use glam::{Vec2, Vec3};
use planora_exchange::{ExchangeMesh, MeshReport, MeshTransform, check_mesh};
use planora_feature::pattern::construct::ConstructionGeom;
use planora_feature::planes::{PlaneDef, StdAxis};
use planora_feature::{
    BlendArt, BodyOp, BodyRef, CopySource, CopyTarget, Document, EdgeCopy, ExtrudeOptions,
    FeatureError, FeatureId, FeatureKind, FeatureStatus, FieldKey, Formulas, MeshId, NewStepBody,
    ParamEdit, ParamId, ProfileSel, RestoreKind, RevolveDirection, RevolveExtent, RevolveOptions,
    SketchFeature, SketchPlane, StepShape, UcsPart, mesh_locked,
};
use planora_feature::{MoveFacesSpec, OffsetFacesSpec, ReplaceFacesSpec};
use planora_i18n::tr;
use planora_kernel::boolean::BoolOp;
use planora_kernel::bounds::{ExactBounds, exact_bounds};
use planora_kernel::{AnalyticKernel, Edge, Face, Id, Solid};
use planora_math::{DQuat, DVec2, DVec3, Frame};
use planora_mesh::{
    MassProperties, Mesh, TessellationOptions, is_watertight, mass_properties, tessellate,
};
use planora_render::{
    BodyStyle, EdgeRef, FaceRef, Highlight, OrbitCamera, Palette, Pick, PlaneRect, Ray, SceneData,
    build_scene_view, pick_axis, pick_edge_boxed, pick_face_indexed, pick_plane, pick_vertex_boxed,
};
use planora_sketch::constraint::ConstraintKind;
use planora_sketch::helpers::Included;
use planora_sketch::model::{CurveId, PointId, Sketch};
use planora_sketch::{ExtractedProfiles, ProfileRef, plane_of_face};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    Box,
    Cylinder,
    Sphere,
    Cone,
    Extrusion,
    Revolution,
    /// Ergebnis einer Booleschen Operation (oder Art unbekannt).
    Combined,
    /// Eingelesenes Netz (Netz-Körper, Teilprojekt 9).
    Mesh,
    /// Aus einer STEP-Datei übernommener exakter Körper (STEP-Körper); verschoben bleibt er es.
    Step,
}

/// Stand der Schriftliste für Skizzentext (Skizzen 8, Spec A1, G4). Die Liste entsteht einmal je
/// Programmlauf im Hintergrund ([`crate::fonts_library::start`]); bis sie da ist, wartet nichts
/// auf sie. Die App fragt den Kanal in jedem Bild ab ([`FontState::poll`]).
pub enum FontState {
    /// Die Schriftordner werden noch durchsucht; die Liste kommt über den Kanal.
    Loading(Receiver<planora_text::FontLibrary>),
    /// Die Liste ist da.
    Ready(Arc<planora_text::FontLibrary>),
}

impl FontState {
    /// Fragt den Kanal ab, ohne zu warten, und liefert die Liste, sobald sie da ist. Bricht das
    /// Durchsuchen ohne Liste ab (Kanal geschlossen), gelten die mitgelieferten Schriften, mit
    /// einer Zeile im Protokoll: Text bleibt so immer setzbar.
    pub fn poll(&mut self) -> Option<&Arc<planora_text::FontLibrary>> {
        if let FontState::Loading(rx) = self {
            match rx.try_recv() {
                Ok(lib) => *self = FontState::Ready(Arc::new(lib)),
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    crate::diag::warn("Font scan ended without a font list; using bundled fonts");
                    *self = FontState::Ready(Arc::new(planora_text::FontLibrary::bundled_only()));
                }
            }
        }
        match self {
            FontState::Ready(lib) => Some(lib),
            FontState::Loading(_) => None,
        }
    }
}

/// Vorschau eines Einfügen-Fensters: Lage der Ebene und Linienzüge darin (Skizzenkoordinaten).
#[derive(Clone, Debug, PartialEq)]
pub struct InsertPreview {
    pub frame: Frame,
    pub lines: Vec<Vec<DVec2>>,
}

/// Griffe auf der Vorschau eines Einfügen-Fensters ([`crate::sketch_grips`] ohne Werkzeug):
/// Lage in Skizzenkoordinaten der Ebene `frame`, intern (Y nach oben, Winkel gegen den
/// Uhrzeigersinn). Die Mitte der Griffe ist `offset`, dort liegt die Mitte der Vorschau.
#[derive(Clone, Debug, PartialEq)]
pub struct InsertGrips {
    pub frame: Frame,
    pub offset: DVec2,
    /// Winkel in Radiant, gegen den Uhrzeigersinn.
    pub angle: f64,
    /// Maßstab als Faktor.
    pub factor: f64,
    /// Griff unter dem Zeiger.
    pub hot: Option<crate::sketch_grips::Grip>,
    /// Laufender Zug.
    pub drag: Option<crate::sketch_grips::GripDrag>,
    /// Der Zug hat die Lage geändert; das Fenster übernimmt sie in seine Felder.
    pub moved: bool,
    /// Esc hat in diesem Bild nur den Zug abgebrochen: Das Fenster schließt darauf nicht.
    pub esc_taken: bool,
}

impl InsertGrips {
    /// Nimmt die Ansicht den Zeiger (Griff unter dem Zeiger oder laufender Zug)?
    pub fn busy(&self) -> bool {
        self.hot.is_some() || self.drag.is_some()
    }
}

/// Grundebenen für neue Skizzen (gemeinsame Definition mit dem Feature-Modell).
pub use planora_feature::StandardPlane;

/// Größte Nummer „Bezeichnung N“, die beim Laden als Namenszähler fortgesetzt wird. Größere
/// Nummern (nur aus fremden oder bösartigen Dateien denkbar) werden ignoriert, damit der Zähler
/// nicht an `u64::MAX` stößt; neue Namen kollidieren mit ihnen erst nach so vielen Features.
const MAX_NAME_COUNTER: u64 = 1_000_000;

/// Sehnentoleranz (mm), mit der die App Dokumente aufbaut (`Document::from_snapshot`).
pub const CHORD_TOLERANCE: f64 = 0.05;

/// Meldung, wenn sich ein Schritt nicht zurückladen lässt (Rückgängig).
pub fn undo_failed() -> String {
    tr!("state-undo-failed")
}
/// Meldung, wenn sich ein Schritt nicht zurückladen lässt (Wiederholen).
pub fn redo_failed() -> String {
    tr!("state-redo-failed")
}
/// Sperre der Parameter, solange eine Skizze offen ist (ihr Entwurf hängt an den alten Werten).
pub fn sketch_open_lock() -> String {
    tr!("state-sketch-open-lock")
}

static NEXT_SCENE_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Das Rechteck einer Ebene für Anzeige und Klick.
fn rect_of(e: planora_feature::plane_extent::PlaneExtent) -> PlaneRect {
    PlaneRect {
        frame: e.frame,
        half: e.half,
    }
}

/// Szenenstände sind über alle Tabs eindeutig, damit ein Tab-Wechsel die GPU-Szene sicher
/// neu hochlädt (siehe viewport.rs).
fn next_scene_version() -> u64 {
    NEXT_SCENE_VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Was das Aussehen der Szene bestimmt (ohne Analysen), mit dem Änderungszähler des
/// Dokuments beim Vergleich (siehe [`AppState::sync_scene_styles`]).
#[derive(Default)]
struct SceneLook {
    edits: u64,
    materials: Vec<planora_material::Material>,
    default: Option<String>,
    assigned: std::collections::BTreeMap<planora_drawing::BodyKey, String>,
    appearances: planora_feature::DocAppearances,
}

impl SceneLook {
    fn of(doc: &Document) -> SceneLook {
        let m = doc.materials();
        SceneLook {
            edits: doc.edit_count(),
            materials: m.in_design.clone(),
            default: m.default.clone(),
            assigned: m.assigned.clone(),
            appearances: doc.appearances().clone(),
        }
    }

    fn matches(&self, doc: &Document) -> bool {
        let m = doc.materials();
        self.materials == m.in_design
            && self.default == m.default
            && self.assigned == m.assigned
            && self.appearances == *doc.appearances()
    }
}

/// Körper, deren Flächen die Szene ganz färbt ([`AppState::scene_marks`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct BodyMarkKey {
    /// Ziel beim Ziehen eines Materials.
    drop: Option<usize>,
    /// Mehrfachauswahl (ab zwei Körpern).
    selected: Vec<usize>,
    /// Von der Vorschau des Fensters „Extrudieren“ ersetzte Körper.
    preview_hidden: Vec<BodyRef>,
}

/// Sichtbarer Körper, abgeleitet aus dem Feature-Dokument (nie direkt verändert).
#[derive(Clone)]
pub struct Body {
    pub name: String,
    pub kind: BodyKind,
    /// Verweis auf den Körper im Dokument.
    pub source: BodyRef,
    /// Exakter Körper, geteilt: Bleibt der Körper bei einer Neuberechnung gleich (gleiche
    /// Quelle, gleicher [`Body::stamp`], dieselben Kennungen), behält er denselben `Arc` (die
    /// Zwischenspeicher von Messen und Masseneigenschaften greifen weiter). Seine Kennungen gelten
    /// immer auch im Körper des Dokuments. Netz-Körper: leer.
    pub solid: Arc<Solid>,
    /// Stand des Körpers ([`body_stamp`]: Anzeige-Netz und Flächenmarken; Netz-Körper nur
    /// [`mesh_stamp`]): Gleich heißt Geometrie, Nummerierung von Flächen und Kanten und die
    /// Flächenmarken unverändert.
    pub stamp: u64,
    pub mesh: Mesh,
    /// Sehnentoleranz, mit der `mesh` gerechnet ist (Netz-Körper: 0).
    pub(crate) mesh_tolerance: f64,
    /// Suchbaum der Dreiecke und Hüllboxen der Kanten für die Auswahl (aus `mesh`); bei gleichem
    /// [`Body::stamp`] geteilt mit dem alten Körper.
    pub pick_index: Arc<planora_render::PickBvh>,
    pub edge_boxes: Arc<planora_render::EdgeBoxes>,
    pub mass: MassProperties,
    /// Achsenparallele Hülle `(min, max)` in Millimetern, aus dem Netz (Zeichnen, Bildausschnitt,
    /// Auswahl). Position und Abmessungen nehmen [`AppState::body_extent`].
    pub bounds: (DVec3, DVec3),
    /// Genaue Hülle aus der B-Rep-Geometrie (`exact_bounds` mit den Netzpunkten); Netzkörper:
    /// `None`.
    pub exact_bounds: Option<ExactBounds>,
    /// Das Netz ist an einzelnen Stellen ungenau (`Mesh::inexact_faces`) oder nicht geschlossen;
    /// die Statuszeile zeigt dann [`mesh_note`]. Der Körper selbst ist davon nicht betroffen.
    pub mesh_inexact: bool,
    /// Prüfbericht des Netzes; nur bei Netz-Körpern (Spec §6).
    pub mesh_report: Option<MeshReport>,
    /// Woraus er gebaut ist; nur bei Netz-Körpern.
    pub(crate) mesh_origin: Option<crate::mesh_body::MeshOrigin>,
    /// Die Ansicht zeigt nur einen Teil der Dreiecke (Netz-Körper über `display_triangles`).
    pub preview: bool,
}

/// Darf der Querschnitt den Körper füllen? Nur geschlossene Netze, die vollständig gezeigt
/// werden: Offene Netze füllten falsch (Stencil-Parität), gekürzte Anzeigen zeigen nicht alle
/// Dreiecke.
fn mesh_cap_allowed(b: &Body) -> bool {
    !b.preview && b.mesh_report.as_ref().is_some_and(|r| r.closed)
}

/// Hinweis in der Statuszeile, wenn das Netz eines Körpers ungenau ist.
pub fn mesh_note() -> String {
    tr!("state-mesh-note")
}

/// Punkte näher als das gelten bei der Prüfung auf ein geschlossenes Netz als derselbe Punkt
/// (wie in den Netztests; benachbarte Flächen teilen ihre Kantenpunkte exakt).
const WATERTIGHT_EPS: f64 = 1e-6;

/// Wunsch aus dem Browser (Kontextmenü einer Skizze), einen Dialog zu öffnen; die App setzt ihn
/// im selben Bild in den passenden Dialog um.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SketchRequest {
    /// „Skizze extrudieren“ für dieses Skizzen-Feature.
    Extrude(FeatureId),
    /// „Skizze drehen“ für dieses Skizzen-Feature.
    Revolve(FeatureId),
    /// Fenster „Bohrung“ ([`AppState::request_hole_dialog`]).
    Hole,
}

/// Ein Wahlmodus ohne Fenster: Der nächste Klick in der 3D-Ansicht oder im Browser wählt etwas
/// für einen Befehl (Skizzen 6). Esc oder Rechtsklick beenden ihn ohne Änderung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingPick {
    /// „Skizzenebene neu festlegen“ für diese Skizze: Grundebene, Konstruktionsebene oder
    /// ebene Fläche wählen.
    SketchPlane(FeatureId),
    /// „Skizze erstellen“ (wie Fusion „Create Sketch“): Grundebene, Konstruktionsebene oder
    /// ebene Fläche wählen; der Klick legt die Skizze an und öffnet sie.
    NewSketch,
}

/// Bearbeiten eines Schritts mit vorübergehendem Markersprung (Spec §4.10, wie Fusion): Der
/// Marker steht hinter dem bearbeiteten Schritt `step`; beim Bestätigen oder Abbrechen kehrt er
/// auf `m0` zurück. Rückgängig-Bilder, Speichern und Autosicherung schreiben `m0`
/// ([`AppState::snapshot`]), der Sprung selbst ist kein Rückgängig-Schritt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditMarker {
    /// Marker vor dem Bearbeiten (Zahl der aktiven Schritte).
    pub m0: usize,
    /// Der bearbeitete Schritt.
    pub step: FeatureId,
    /// Der erste Schritt hinter `m0` beim Öffnen (`None`: `m0` war das Ende). Die Rückkehr
    /// stellt den Marker vor ihn: So zählen Schritte, die während der Bearbeitung vor `m0`
    /// eingefügt oder gelöscht wurden, mit (Review Focus 2).
    rest: Option<FeatureId>,
}

/// Stand des Dokuments an der Grenze zweier Handlungen: Er wird ein eigener Schritt des Verlaufs,
/// auch wenn die nächste Handlung vor dem Ende der Geste oder des Bildes kommt.
pub(crate) struct StepCut {
    pub state: planora_feature::Snapshot,
    /// Nur nach einem Umbenennen: der Stand davor. Während einer Bearbeitung mit Markersprung
    /// wird genau dieser Unterschied ein Schritt.
    pub renamed_from: Option<planora_feature::Snapshot>,
}

/// Was ein Befehl vom Tab braucht, um in einem anderen Thread zu rechnen
/// ([`AppState::rehearsal`]).
pub(crate) struct Rehearsal {
    document: Document,
    name_counters: BTreeMap<String, u64>,
    edit_marker: Option<EditMarker>,
    edit_before: Option<(planora_feature::Snapshot, Option<planora_feature::Snapshot>)>,
    chord_tolerance: f64,
    /// Manche Befehle nennen ihren Körper nach dem Platz in dieser Liste.
    bodies: Vec<Body>,
}

impl Rehearsal {
    /// Der Tab für den Lauf auf der Kopie; angezeigt wird er nie.
    pub(crate) fn into_state(self) -> AppState {
        let mut s = AppState::new();
        s.document = self.document;
        s.name_counters = self.name_counters;
        s.edit_marker = self.edit_marker;
        s.edit_before = self.edit_before;
        s.chord_tolerance = self.chord_tolerance;
        s.bodies = self.bodies;
        s
    }
}

/// Alles, was die Oberfläche anzeigt. Enthält keine egui-Typen und ist deshalb testbar.
pub struct AppState {
    /// Das Feature-Dokument; Quelle aller Körper.
    pub document: Document,
    /// Sichtbare Körper des Dokuments, abgeleitet mit [`AppState::refresh`].
    pub bodies: Vec<Body>,
    pub selected_body: Option<usize>,
    /// Auswahl der Ansicht (TP 8): Flächen, Kanten, Ecken, ganze Körper, Ebenen, Achsen,
    /// Grundebenen und Leinwände in Wahlreihenfolge; das letzte ist das Hauptelement
    /// ([`AppState::primary_pick`]). Gesetzt über [`AppState::set_selection`] und
    /// [`AppState::apply_selection`]; die Körperliste liefert [`AppState::body_selection`].
    pub selection: Selection,
    /// `selected_body` beim letzten Setzen der Auswahl: Die Körperliste der Auswahl gilt nur,
    /// solange `selected_body` noch dieser Körper ist (R4); jede andere Wahl lässt sie verfallen.
    /// `None`: verfallen, es gilt nur noch `selected_body`.
    body_anchor: Option<Option<usize>>,
    pub hover: Option<Pick>,
    /// Auswahlwerkzeug, Filter und Priorität (TP 8): ein Wert je App-Sitzung, den
    /// [`crate::workspace::Workspace::sync_selection_tools`] in alle Tabs kopiert. Nicht gespeichert,
    /// nicht im Rückgängig. Ändern über [`AppState::set_tools`].
    pub tools: SelectionTools,
    /// Hat dieser Tab `tools` geändert und der Arbeitsbereich muss es noch weitergeben?
    pub tools_changed: bool,
    /// Laufende Ziehauswahl der Ansicht (Fenster, Freihand, Malen; TP 8). Nicht gespeichert,
    /// nicht im Rückgängig.
    pub drag_select: Option<crate::select_drag::DragSelect>,
    /// Das Fenster nach „Klicken und Halten“ ([`crate::hold_menu`]).
    pub hold_menu: Option<crate::hold_menu::HoldMenu>,
    /// Wo der Zeiger beim Wählen in dieser Liste stand; solange er dort ruht, hellt die Ansicht
    /// nichts auf.
    pub hold_menu_rest: Option<egui::Pos2>,
    /// Eine Ziehauswahl wurde mit der rechten Taste abgebrochen und die Taste ist noch nicht
    /// losgelassen: Der Rechtsklick, den das Loslassen auslöst, gilt nicht (kein Wählen, kein
    /// Menü).
    pub drag_right_abort: bool,
    /// Ansichtsfenster mit ihren Kameras; Zugriff über [`AppState::camera`] und
    /// [`AppState::panes`].
    panes: ViewPanes,
    /// Aktives Navigationswerkzeug (Orbit, Schwenken, Zoom; TP 8 E2): Linksziehen in der 3D-Ansicht
    /// navigiert. Sitzungszustand, nicht gespeichert, nicht im Rückgängig.
    pub nav_tool: Option<crate::nav_tool::NavTool>,
    /// Laufende Befehle und die Anfrage OK/Abbrechen von außen (TP 8 E3, Spec §5.2).
    /// Sitzungszustand, nicht gespeichert, nicht im Rückgängig.
    pub(crate) running: crate::running_command::RunningLog,
    /// Die offene Befehlsbox (Taste S, TP 8 E3, Spec §6). Sitzungszustand, nicht gespeichert,
    /// nicht im Rückgängig; kein laufender Befehl.
    pub command_box: Option<crate::command_box::CommandBox>,
    /// Das Rechteck, das der Fenster-Zoom gerade aufzieht (Bildpunkte im Bereich des Fensters:
    /// Druckpunkt, aktueller Punkt). Ansichtszustand, nicht im Dokument.
    pub window_zoom_drag: Option<(glam::Vec2, glam::Vec2)>,
    /// Art des Orbits für Orbit-Werkzeug und Umschalt+Mitte (zuletzt gewählte Art).
    pub orbit_kind: crate::nav_tool::OrbitKind,
    /// Zuletzt gewähltes Zoom-Werkzeug ([`NavTool::Zoom`](crate::nav_tool::NavTool::Zoom) oder
    /// [`NavTool::WindowZoom`](crate::nav_tool::NavTool::WindowZoom)), gleich ob über Leiste,
    /// Menü oder Taste: Der Zoom-Knopf der Leiste zeigt und startet es. Ansichtszustand.
    pub zoom_tool: crate::nav_tool::NavTool,
    /// Stand der Befehle beim letzten Abgleich, solange ein Navigationswerkzeug läuft
    /// ([`AppState::watch_nav_tool`]); `None`: beim nächsten Abgleich neu merken.
    pub(crate) nav_mark: Option<crate::nav_tool::CommandMark>,
    pub scene: Arc<SceneData>,
    pub scene_version: u64,
    /// Stand der Aussehens-Daten, aus dem `scene` gebaut ist; weicht das Dokument ab (Zuweisen,
    /// Entfernen, Ersetzen, Rückgängig), baut [`AppState::sync_scene_styles`] die Szene neu.
    scene_look: SceneLook,
    /// Körper, deren Flächen die Szene `scene` ganz färbt (Ziel beim Ziehen eines Materials,
    /// Mehrfachauswahl, Z-10b-3); weicht [`AppState::body_mark_key`] ab, baut
    /// [`AppState::sync_body_marks`] die Szene neu.
    scene_body_marks: BodyMarkKey,
    pub dark: bool,
    pub kernel: AnalyticKernel,
    pub chord_tolerance: f64,
    /// Letzte Fehlermeldung für die Statuszeile.
    pub message: Option<String>,
    /// Stufe der Meldung eines Plug-ins: Text und Stufe. Die Statuszeile färbt `message` nach
    /// der Stufe, solange der Text noch gleich ist (andere Meldungen bleiben Fehler).
    pub plugin_message: Option<(String, planora_plugin_host::runtime::Level)>,
    /// Letzter Hinweis ohne Fehler für die Statuszeile (etwa „Rückgängig: Quader anlegen“),
    /// in der normalen Textfarbe. Eine Meldung in `message` hat Vorrang; der Hinweis endet mit
    /// dem nächsten Verlaufsschritt oder einer Meldung ([`crate::workspace::DocTab::observe_history`]).
    pub info: Option<String>,
    /// Bis wann (egui-Zeit) der genannte Hinweis steht ([`AppState::expire_info`]).
    pub(crate) info_until: Option<(String, f64)>,
    /// Der Hinweis `info` beschreibt die Änderung, aus der der nächste Verlaufsschritt wird (etwa
    /// die Zusammenfassung von „STEP importieren“): dieser eine Schritt beendet ihn nicht.
    pub info_outlives_step: bool,
    /// Ein Befehl der Liste des Markierungsmenüs (TP 8 E3) wurde gewählt; der Arbeitsbereich führt
    /// ihn je Bild aus ([`crate::workspace::Workspace::serve_list_request`]), auch Kopieren,
    /// Ausschneiden und Einfügen der Skizze mit der Zwischenablage des Arbeitsbereichs.
    pub list_request: Option<crate::command_box::HitAction>,
    /// Gesperrte Befehle der gerade offenen Liste des Markierungsmenüs mit ihrem Grund
    /// (`availability`, je Bild vom Arbeitsbereich aufgefrischt: das Menü kennt nur den Tab).
    pub list_grey: Vec<(crate::keymap::Action, String)>,
    /// Laufende Nummer je Bezeichnung für neue Features („Quader 1“, „Quader 2“, …); zählt
    /// nur hoch, damit Namen auch nach dem Löschen eindeutig bleiben.
    name_counters: BTreeMap<String, u64>,
    /// Im Browser gewähltes Feature (bis zum Feature-Baum: eine Skizze).
    pub selected_feature: Option<FeatureId>,
    /// In der Zeitleiste gewählte Schritte in Listenordnung (Spec §4.7); je Tab, nicht im
    /// Rückgängig. Gelöschte Kennungen fallen in `refresh` heraus.
    pub timeline_selection: Vec<FeatureId>,
    /// Anker der Umschalt-Auswahl: der letzte einfache Klick oder Strg-Klick, der hinzufügte.
    pub timeline_anchor: Option<FeatureId>,
    /// Schritt, zu dem die Zeitleiste im nächsten Bild rollt (einmalig; „In Zeitleiste suchen“).
    pub timeline_reveal: Option<FeatureId>,
    /// Aufgeklappte Zeitleistengruppen (Spec §4.5); je Tab, nicht im Rückgängig, nicht gespeichert.
    /// Nach dem Öffnen steht nur die Gruppe darin, in der der Marker zwischen zwei Mitgliedern
    /// steht. Wer nicht darin steht, ist zugeklappt.
    pub timeline_expanded: std::collections::BTreeSet<planora_feature::TimelineGroupId>,
    /// Gruppe, die gerade in der Klammer umbenannt wird, mit dem getippten Namen (Enter übernimmt,
    /// Esc oder Fokusverlust ohne Enter bricht ab); je Tab, nicht im Rückgängig.
    pub timeline_group_rename: Option<(planora_feature::TimelineGroupId, String)>,
    /// Auswahlsatz, der gerade in seiner Browserzeile umbenannt wird, mit dem getippten Namen
    /// (TP 8; Enter übernimmt, Esc oder Fokusverlust ohne Enter bricht ab); nicht im Rückgängig.
    pub selection_set_rename: Option<(planora_feature::SelectionSetId, String)>,
    /// Benannte Ansicht, die gerade in ihrer Browserzeile umbenannt wird, mit dem getippten Namen
    /// (TP 8 E2; Enter übernimmt, Esc bricht ab); nicht im Rückgängig.
    pub named_view_rename: Option<(planora_feature::NamedViewId, String)>,
    /// Gruppe, für die die Rückfrage „Löschen“ offen ist (nur Gruppe oder samt Inhalt).
    pub pending_timeline_group_delete: Option<planora_feature::TimelineGroupId>,
    /// Taste „Abspielen/Anhalten“ der Zeitleiste: die Leiste (sie kennt den egui-Kontext)
    /// schaltet im nächsten Bild um.
    pub timeline_play_toggle: bool,
    /// Zeile, zu der der Feature-Baum im nächsten Bild rollt (einmalig; „Im Browser suchen“).
    pub tree_reveal: Option<FeatureId>,
    /// Auf- und zugeklappte Ordner des Feature-Baums (je Tab).
    pub tree_folders: crate::browser::FolderState,
    /// Aufgeklappte Skizzengruppen im Ordner „Skizzen“ (Skizzen 11b; Ansicht, nicht Dokument).
    pub tree_groups_open: std::collections::BTreeSet<planora_feature::SketchGroupId>,
    /// Aufgeklappte Benutzerkoordinatensysteme im Ordner „Konstruktion“ (TP 7 E3; Ansicht, nicht
    /// Dokument); sie starten zugeklappt.
    pub tree_ucs_open: std::collections::BTreeSet<FeatureId>,
    /// Per Strg-Klick im Ordner „Skizzen“ gewählte Skizzen (Skizzen 11b); gilt nur, solange
    /// `selected_feature` darin steht (siehe [`AppState::browser_sketch_selection`]).
    pub browser_sketches: Vec<FeatureId>,
    /// Markierungsmenü der Ansicht (TP 8 E3): Zug der rechten Taste oder offenes Rad samt Liste.
    pub marking: Option<crate::marking_menu::view::MarkingMenu>,
    /// Zeichenbefehl aus dem Skizzenrad ohne offene Skizze: läuft, sobald „Skizze erstellen“ eine
    /// Skizze geöffnet hat; endet der Wahlmodus ohne Skizze, verfällt er.
    pub marking_sketch_tool: Option<crate::keymap::Action>,
    /// Im Ordner „Skizzen“ gewählte Gruppe (Skizzen 11b); gilt nur ohne `selected_feature`.
    pub browser_group: Option<planora_feature::SketchGroupId>,
    /// Grundebene unter dem Zeiger (hell gezeichnet; gilt nur für das laufende Bild).
    pub origin_hover: Option<StandardPlane>,
    /// Geöffneter Skizzen-Modus.
    pub sketch_session: Option<SketchSession>,
    /// Entwurf des geöffneten Skizzen-Features (Entscheidung F6): eine Kopie der Definition mit
    /// der berechneten Skizze. Der Skizzen-Modus arbeitet nur hierauf; erst
    /// [`AppState::close_sketch`] schreibt den Entwurf ins Dokument zurück.
    pub sketch_draft: Option<SketchFeature>,
    /// Verlauf der offenen Skizze (R10): Bilder des Entwurfs, angelegt beim Öffnen, verworfen,
    /// sobald die Sitzung endet (Beenden, Löschen, Zurückladen des Dokuments). Geändert heißt:
    /// der Entwurf ist ungleich dem aktuellen Bild (Stand der Skizze, Kopien), siehe
    /// [`AppState::observe_sketch`].
    sketch_history: Option<History<SketchFeature>>,
    /// Kamera vor dem Öffnen des Skizzen-Modus, mit dem Fenster, in dem die Skizze geöffnet
    /// wurde, und der Zahl der Fenster damals: Beim Beenden springt nur dieses Fenster zurück
    /// (Spec §5.8), auch wenn inzwischen ein anderes aktiv ist.
    saved_camera: Option<SavedCamera>,
    /// Einpassen beim Öffnen einer Skizze, das die 3D-Ansicht mit dem freien Rechteck des
    /// Skizzenmodus nachholt ([`AppState::refit_sketch_view`]).
    sketch_fit: Option<SketchFit>,
    /// Die Ansicht wurde ohne bekanntes freies Rechteck eingepasst (neuer Tab, geladener Stand)
    /// und wird einmal nachgeholt, sobald die 3D-Ansicht das freie Rechteck kennt
    /// ([`crate::viewport::show_in`]).
    pub fit_pending: bool,
    /// Offener Dialogwunsch aus dem Browser (siehe [`SketchRequest`]).
    pub sketch_request: Option<SketchRequest>,
    /// Zuletzt berechnete Profile (für die Dialoge, die jedes Bild neu zeichnen).
    pub profile_cache: ProfileCache,
    /// Abgetastete Kurven und feste Mengen der fertigen Skizzen je Stand (Skizzen 12, Task 12b),
    /// damit nicht jedes Bild jede Kurve neu abtastet.
    pub finished_cache: crate::finished_cache::FinishedSketchCache,
    /// Zwischenspeicher der kosmetischen Gewinde ([`crate::thread_strokes`], TP 11).
    pub thread_cache: crate::thread_strokes::ThreadCache,
    /// Profile der fertigen Skizzen je Feature für die Auswahl von „Messen“ (Teilprojekt 10a).
    pub measure_profiles: crate::measure_target::MeasureProfiles,
    /// Geteilte Körper für „Messen“ je Stand der Körperliste (siehe `bodies_revision`).
    pub measure_bodies: crate::measure_target::MeasureBodies,
    /// Stand der Körperliste: steigt bei jedem Neuaufbau von `bodies` ([`AppState::refresh`]),
    /// also bei jeder Änderung von Geometrie oder Lage eines Körpers.
    pub bodies_revision: u64,
    /// Skizzenraster zeigen (Skizzenfeld, wie Fusions Skizzenpalette); Vorgabe an. Ohne Raster
    /// kein Raster-Fang. Den Stand führt [`crate::workspace::Workspace::sync_sketch_grid`].
    pub sketch_show_grid: bool,
    /// Freie Punkte am sichtbaren Raster fangen (Skizzenfeld „Fang“); Vorgabe an.
    pub sketch_snap_grid: bool,
    /// Ein Schalter wurde betätigt: Der Arbeitsbereich speichert den Stand und gibt ihn allen Tabs.
    pub sketch_grid_changed: bool,
    /// Aufklappfeld „Anzeigeoptionen“ im Skizzenfeld offen (Skizzen 12). Der Zustand liegt hier,
    /// nicht im Popup-Speicher von egui: Der steht je Fenster, und das Skizzenfeld kann in einem
    /// eigenen Fenster liegen.
    pub sketch_display_menu_open: bool,
    /// „Ebenen anzeigen“ der Triade der 3D-Skizze (Rechtsklickmenü, Skizzen 10); Vorgabe an. Den
    /// Stand führt [`crate::workspace::Workspace::sync_triad_view`].
    pub triad_planes: bool,
    /// „Drehgriffe anzeigen“ der Triade; Vorgabe an.
    pub triad_handles: bool,
    /// Ein Haken des Menüs wurde betätigt: Der Arbeitsbereich speichert und gibt ihn allen Tabs.
    pub triad_view_changed: bool,
    /// Schalter der „Objektsichtbarkeit“ (Navigationsleiste → Anzeigeeinstellungen, TP 7 E3):
    /// Programmeinstellung, nicht Teil des Dokuments. Den Stand führt
    /// [`crate::workspace::Workspace::sync_object_visibility`].
    pub object_visibility: crate::object_visibility::ObjectVisibility,
    /// Ein Schalter wurde betätigt: Der Arbeitsbereich speichert und gibt ihn allen Tabs.
    pub object_visibility_changed: bool,
    /// Offene Profilwahl eines Dialogs „Extrudieren“/„Drehen“: Die 3D-Ansicht zeigt die Profile
    /// der Skizze und schaltet sie per Klick um (siehe [`ProfilePick`]).
    pub profile_pick: Option<ProfilePick>,
    /// Wahlmodus „Im Modell wählen“ eines Plug-in-Dialogs (siehe [`ModelPick`]); legt
    /// [`crate::plugins::show`] an und räumt ihn weg.
    pub model_pick: Option<ModelPick>,
    /// Offene Rückfrage „Löschen mit Folgen“ aus dem Feature-Baum.
    pub pending_delete: Option<crate::browser::DeletePlan>,
    /// Offenes Fenster „Umbenennen“: Feature und Entwurf des Namens.
    pub rename_draft: Option<(FeatureId, String)>,
    /// Gilt `rename_draft` einem kopierten Körper (TP 9), dieser: Seinen Namen trägt nicht der
    /// Schritt, der mehrere Kopien haben kann.
    pub rename_copy: Option<BodyRef>,
    /// Offenes Fenster „Umbenennen“ einer Skizzengruppe (Skizzen 11b): Gruppe und Entwurf.
    pub group_rename_draft: Option<(planora_feature::SketchGroupId, String)>,
    /// Offene Rückfrage „Zeichnung oder Ansicht löschen“ aus dem Abschnitt „Zeichnungen“.
    pub pending_delete_drawing: Option<crate::drawing_browser::DrawingDeletePlan>,
    /// Offenes Fenster „Umbenennen“ einer Zeichnung: Zeichnung und Entwurf des Namens.
    pub rename_drawing_draft: Option<(planora_drawing::DrawingId, String)>,
    /// Wunsch aus dem Feature-Baum, den Bearbeiten-Dialog für dieses Feature zu öffnen.
    pub edit_request: Option<FeatureId>,
    /// Plug-in-Körper, die der Nutzer bearbeiten will (Doppelklick, „Bearbeiten“): die App ruft
    /// `on-edit-body` beim Besitzer ([`crate::plugin_bodies::deliver_edits`]).
    pub plugin_edit_requests: Vec<FeatureId>,
    /// Vorübergehender Markersprung beim Bearbeiten eines Schritts (Spec §4.10, wie Fusion):
    /// gesetzt von [`AppState::begin_edit_marker`], beendet von [`AppState::end_edit_marker`].
    pub edit_marker: Option<EditMarker>,
    /// Ein Befehl hat eine Bearbeitung beendet ([`AppState::leave_edit`]); der Tab schließt noch
    /// ihre Fenster.
    pub(crate) edit_left: bool,
    /// Bild des Dokuments vor dem Öffnen der Bearbeitung (echter Marker `m0`) und Bild gleich
    /// nach dem Sprung (Marker `m0`, mit allem, was das Nachrechnen der übersprungenen Schritte
    /// in die Definitionen zurückschreibt). Gleicht das Dokument beim Ende noch dem zweiten,
    /// wurde nichts geändert: Dann gilt wieder genau das erste (Abbrechen hinterlässt nichts).
    edit_before: Option<(planora_feature::Snapshot, Option<planora_feature::Snapshot>)>,
    /// Darf ein Befehl im Hintergrund rechnen ([`crate::background`])? Nur im Programm; Prüfungen
    /// und Abläufe ohne Fenster rechnen sofort.
    pub background_on: bool,
    /// Der Befehl, der gerade im Hintergrund rechnet.
    pub(crate) background: Option<crate::background::Run>,
    /// Markierte Kanten (Mehrfachauswahl im Fenster „Verrunden“/„Fase“), alle aus einem Körper.
    pub marked_edges: Vec<EdgeRef>,
    /// Von Plug-ins hervorgehobene Körper (`model.highlight`, Ersteller-Kennungen, sortiert):
    /// ihre Flächen gehen als Markierung in die Szene ([`AppState::plugin_marks`]).
    pub plugin_highlight: Vec<FeatureId>,
    /// Mit „Kopieren“ gemerkte Körper ([`AppState::copy_bodies`]). Die Kennung folgt dem Körper
    /// durch spätere Schritte; kein Teil des Dokuments.
    pub(crate) body_clipboard: Vec<planora_drawing::BodyKey>,
    /// Besitzer der Plug-in-Körper des Dokuments: läuft das Plug-in, welches Symbol hat es (vom
    /// Arbeitsbereich je Bild aufgefrischt, [`crate::plugin_look::refresh_owners`]). Ohne Eintrag
    /// gilt ein Besitzer als nicht laufend.
    pub plugin_owners: BTreeMap<String, crate::plugin_look::OwnerState>,
    /// Zugeklappte Unterordner der Plug-in-Körper im Baum (Besitzer, Ordnername); sie starten
    /// aufgeklappt.
    pub plugin_body_folders_closed: BTreeSet<(String, String)>,
    /// Klicks auf Kanten markieren statt zu wählen (solange das Fenster offen ist).
    pub edge_picking: bool,
    /// Ein Klick markiert die ganze Tangentenkette.
    pub chain_marking: bool,
    /// Offenes Fenster einer Konstruktionsebene (Skizzen 6): Klicks in der 3D-Ansicht und im
    /// Ordner „Ursprung“ füllen sein aktives Auswahlfeld statt zu wählen; dazu die Vorschau.
    pub plane_pick: Option<crate::plane_dialog::PlanePick>,
    /// Die Ebene oder Achse, die das Fenster „Konstruktionsgeometrie“ gerade bearbeitet. Wie in
    /// Fusion steht dann nur die Vorschau in der Ansicht: [`AppState::plane_rects`] und
    /// [`AppState::axis_segments`] lassen das Feature weg, bis das Fenster schließt.
    pub construct_editing: Option<FeatureId>,
    /// Fangpunkte unter dem Zeiger und Vorschau des Fensters „Benutzerkoordinatensystem (BKS)“
    /// (TP 7 E3); gilt nur zusammen mit `plane_pick`.
    pub snap_pick: Option<crate::snap_pick::SnapPick>,
    /// Offenes Fenster „Verschieben/Kopieren“ (TP 9). Nie gleichzeitig mit einem Fenster der
    /// Konstruktionsgeometrie: Alle wählen in der Ansicht.
    pub move_dialog: Option<crate::move_dialog::MoveDialog>,
    /// Wunsch aus dem Rechtsklickmenü eines Körpers, „Verschieben/Kopieren“ mit der Auswahl zu
    /// öffnen; der Arbeitsbereich setzt ihn im selben Bild um.
    pub move_request: bool,
    /// Typ und Richtung des letzten Aufrufs von „Verschieben/Kopieren“.
    pub move_memory: crate::move_dialog::MoveMemory,
    /// Vorschau von „Verschieben/Kopieren“: Körper, die nur beim Zeichnen woanders stehen.
    pub move_preview: Option<crate::move_dialog::MovePreview>,
    /// Offenes Fenster „Ausrichten“ (TP 9); nie gleichzeitig mit „Verschieben/Kopieren“.
    pub align_dialog: Option<crate::align_dialog::AlignDialog>,
    /// Wunsch aus dem Rechtsklickmenü eines Körpers, „Ausrichten“ zu öffnen (wie `move_request`).
    pub align_request: bool,
    /// Offenes Fenster „Maßstab“ (TP 9); nie gleichzeitig mit den beiden davor.
    pub scale_dialog: Option<crate::scale_dialog::ScaleDialog>,
    /// Wunsch aus dem Rechtsklickmenü eines Körpers, „Maßstab“ mit der Auswahl zu öffnen (wie
    /// `move_request`).
    pub scale_request: bool,
    /// Zuletzt berechnete Fangpunkte ([`crate::snap_pick`]).
    pub(crate) snap_cache: crate::snap_pick::SnapCache,
    /// `plane_pick` stammt vom Fenster „Extrudieren“ (Start-, Zielobjekt, Flächen oder Kurven als
    /// Profil): Schließt es auf einem anderen Weg, endet der Wahlmodus mit ihm
    /// ([`crate::app::clear_profile_pick_without_dialog`]).
    pub extrude_view_pick: bool,
    /// Ziehgriffe des Fensters „Extrudieren“ (Abstand je Seite, Konuswinkel;
    /// [`crate::extrude_grip`]).
    pub extrude_grip: Option<crate::extrude_grip::ExtrudeGrips>,
    /// Winkelgriffe des Fensters „Drehen“ ([`crate::revolve_grip`]); die Vorschau teilt sich das
    /// Fenster mit `extrude_preview`.
    pub revolve_grip: Option<crate::revolve_grip::RevolveGrips>,
    /// Griffe des Fensters „Bohrung“ ([`crate::hole_grip`]).
    pub hole_grip: Option<crate::hole_grip::HoleGrips>,
    /// Griffe des Fensters „Verjüngung“ ([`crate::taper_grip`]).
    pub taper_grip: Option<crate::taper_grip::TaperGrips>,
    /// Griffe und Kästchen des Fensters „Anordnung“ ([`crate::pattern_grip`]).
    pub pattern_grip: Option<crate::pattern_grip::PatternGrips>,
    /// Punktwahl des Fensters „Bohrung“ ([`crate::hole_pick`]); gilt nur zusammen mit `plane_pick`.
    pub hole_pick: Option<crate::hole_pick::HolePick>,
    /// Wo die gewählte Fläche angeklickt wurde ([`crate::hole_pick::FaceClick`]).
    pub face_click: Option<crate::hole_pick::FaceClick>,
    /// Zuletzt benutzte Werte des Fensters „Bohrung“; alle Tabs teilen den Speicher des
    /// Arbeitsbereichs ([`AppState::share_hole_memory`]).
    pub hole_last: crate::hole_dialog::HoleMemory,
    /// Gewinde zur Auswahl: die Normen und die eigenen. Ein Fenster nimmt sie beim Öffnen mit.
    pub thread_library: std::sync::Arc<planora_feature::thread_library::ThreadLibrary>,
    /// Meldungen zu threads.json vom letzten Lesen ([`AppState::reload_threads`]).
    pub thread_problems: Vec<String>,
    /// Gemerkte Größe und Ort der eigenen Gewinde; alle Tabs teilen ihn wie `hole_last`.
    pub thread_memory: crate::thread_choice::ThreadMemory,
    /// Zuletzt benutzter Versatztyp von „Drücken/Ziehen“; alle Tabs teilen ihn wie oben.
    pub offset_type_memory: crate::offset_face_dialog::OffsetTypeMemory,
    /// Das Fenster „Gewinde“ möchte den Ordner von threads.json öffnen.
    pub thread_folder: Option<crate::thread_choice::ThreadFolder>,
    /// Griffe des Fensters „Benutzerkoordinatensystem (BKS)“ ([`crate::ucs_grip`]); zugleich die
    /// Vorschau.
    pub ucs_grip: Option<crate::ucs_grip::UcsGrip>,
    /// Vorschau der Extrusion im Hintergrund ([`crate::extrude_preview`]).
    pub extrude_preview: Option<crate::extrude_preview::ExtrudePreview>,
    /// Das Fenster „Drücken/Ziehen“ hat seine Wahl: Das nächste Bild öffnet das passende Fenster.
    pub press_pull_picked: bool,
    /// Im Fenster „Drücken/Ziehen“ angeklicktes Profil einer Skizze.
    pub press_pull_profile: Option<ProfileHover>,
    /// Profil unter dem Zeiger, solange „Drücken/Ziehen“ nach der Auswahl fragt.
    pub press_pull_hover: Option<ProfileHover>,
    /// Letzter Klick auf ein Feature im Browser mit fortlaufender Nummer (auch derselbe Eintrag
    /// zählt erneut): Das Fenster „Extrudieren“ nimmt eine so gewählte Skizze ganz.
    pub browser_select: Option<(u64, FeatureId)>,
    /// Offenes Fenster „Messen“ (10a): Klicks in der 3D-Ansicht füllen sein aktives Auswahlfeld
    /// statt zu wählen.
    pub measure_pick: Option<crate::measure_dialog::MeasurePick>,
    /// Anzeige des offenen Fensters „Messen“ in der Ansicht (10a, Task 7); das Fenster legt sie je
    /// Bild ab, beim Schließen verschwindet sie.
    pub measure_view: Option<crate::measure_overlay::MeasureView>,
    /// Ein Material aus dem Fenster „Physisches Material“ wird gerade gezogen (10b, Task 4);
    /// das Fenster legt es je Bild aus der egui-Nutzlast ab, die Ansicht und der Browser lesen
    /// es zum Hervorheben und Ablegen.
    pub material_drag: Option<crate::material_dialog::MaterialDrag>,
    /// Körper unter dem Zeiger beim Ziehen eines Materials (gilt nur für das laufende Bild).
    pub material_drop: Option<usize>,
    /// Wunsch aus dem Rechtsklickmenü eines Körpers, das Fenster „Physisches Material“ zu
    /// öffnen; der Arbeitsbereich setzt ihn im selben Bild um.
    pub material_request: bool,
    /// Wunsch aus einem Rechtsklickmenü, Material oder Standardmaterial zu entfernen
    /// (Erscheinungsbild, Spec §6); der Arbeitsbereich setzt ihn um, außer in alten Versionen.
    pub material_removal: Option<crate::material_dialog::MaterialRemoval>,
    /// Ist die aktive Version eine alte (nur ansehen)? Der Arbeitsbereich setzt es je Bild; die
    /// Körpermenüs sperren damit ihre ändernden Einträge.
    pub read_only_view: bool,
    /// Körper und Fläche unter dem Rechtsklick dieses Menüs („Erscheinungsbild der Fläche
    /// entfernen“, Erscheinungsbild Task 5).
    pub body_pick_face: Option<(usize, Id<Face>)>,
    /// Ein Erscheinungsbild aus dem Fenster „Erscheinungsbild“ wird gezogen (Task 5); wie
    /// [`AppState::material_drag`].
    pub appearance_drag: Option<crate::appearance_dialog::AppearanceDrag>,
    /// Körper bzw. Fläche unter dem Zeiger beim Ziehen eines Erscheinungsbilds (nur das laufende
    /// Bild).
    pub appearance_drop: Option<crate::appearance_dialog::AppearanceDrop>,
    /// Wunsch aus einem Rechtsklickmenü, das Fenster „Erscheinungsbild“ zu öffnen.
    pub appearance_request: bool,
    /// Wunsch aus einem Rechtsklickmenü, Erscheinungsbilder zu entfernen; der Arbeitsbereich
    /// setzt ihn um, außer in alten Versionen.
    pub appearance_removal: Option<crate::appearance_dialog::AppearanceRemoval>,
    /// Wunsch aus einem Rechtsklickmenü oder dem Befehl, das Fenster „Eigenschaften“ für diese
    /// Körper (Indizes in `bodies`) zu öffnen (10b, Task 5); der Arbeitsbereich setzt ihn um.
    pub properties_request: Option<Vec<usize>>,
    /// Masseneigenschaften je Körper, Genauigkeit und Stand, im Hintergrund gerechnet (10b).
    pub mass_cache: crate::mass_cache::MassCache,
    /// Ergebnis je Schwerpunkt-Analyse (Kennung), je Bild von [`crate::center_of_mass::update`]
    /// aus dem `mass_cache` und dem Material gerechnet (10b, Task 6).
    pub com_view: std::collections::BTreeMap<u32, crate::center_of_mass::ComView>,
    /// Zählt jede Änderung an `com_view` (Messen rechnet die Auswahl dann neu).
    pub com_version: u64,
    /// Zwischenspeicher von [`AppState::title_material`]: Schlüssel (Inhaltsstand des Dokuments,
    /// Sprache) und Text.
    title_material_cache: RefCell<Option<((u64, planora_i18n::Lang), String)>>,
    /// Vorschau des offenen Querschnitt-Fensters (10c); geht vor den Querschnitten des
    /// Dokuments ([`AppState::active_section`]).
    pub section_live: Option<crate::section_analysis::SectionLive>,
    /// Gemerkte Bezugsrahmen der Querschnitte je Stand ([`AppState::section_status`]).
    pub section_frames: crate::section_analysis::FrameCache,
    /// Genaue Konturen des aktiven Querschnitts, im Hintergrund gerechnet (10c); je Bild von
    /// der Ansicht nachgeführt, nie im Dokument.
    pub section_cache: crate::section_cache::SectionCache,
    /// Vorschau des offenen Fensters „Zebra-Analyse“ (setzt das Fenster); geht vor den
    /// Zebra-Analysen des Dokuments ([`crate::zebra::assignment`]).
    pub zebra_preview: Option<crate::zebra::ZebraPreview>,
    /// Vorschau des offenen Fensters „Krümmungskarte“; zählt in der gemeinsamen Zuordnung der
    /// Flächenanalysen wie die Zebra-Vorschau ([`crate::zebra::active_preview`]).
    pub curvature_preview: Option<crate::curvature_map::CurvaturePreview>,
    /// Vorschau des offenen Fensters „Minimalradius“ (wie `curvature_preview`).
    pub min_radius_preview: Option<crate::curvature_map::MinRadiusPreview>,
    /// Vorschau des offenen Fensters „Entformschräge“ (wie `curvature_preview`).
    pub draft_preview: Option<crate::curvature_map::DraftPreview>,
    /// Vorschau des offenen Fensters „Zugänglichkeit“ (wie `curvature_preview`).
    pub access_preview: Option<crate::curvature_map::AccessPreview>,
    /// Aufgelöste Richtungsbezüge je Körper- und Dokumentstand ([`crate::direction_cache`]).
    pub direction_cache: crate::direction_cache::DirectionCache,
    /// Zahl der nicht gefundenen Elemente je Auswahlsatz am Körper- und Dokumentstand
    /// ([`crate::selection_sets::MissingCache`]; Warnung der Satzzeilen im Browser).
    pub set_missing_cache: crate::selection_sets::MissingCache,
    /// Kleinster Radius der Minimalradius-Analysen je Körper, im Hintergrund gerechnet (10f);
    /// je Bild von der Ansicht nachgeführt, nie im Dokument.
    pub min_radius_cache: crate::min_radius_cache::MinRadiusCache,
    /// Vorschau des offenen Fensters „Isokurven“ (wie `min_radius_preview`, 10h).
    pub iso_preview: Option<crate::shape_targets::IsoPreview>,
    /// Vorschau des offenen Fensters „Krümmungskamm“ (10h).
    pub comb_preview: Option<crate::shape_targets::CombPreview>,
    /// Isokurven je Fläche der Isokurven-Analysen, im Hintergrund gerechnet (10h); je Bild von
    /// der Ansicht nachgeführt, nie im Dokument.
    pub iso_cache: crate::isocurve_cache::IsoCache,
    /// Rot gezeichnete scharfe Kanten der Minimalradius-Analysen (10f) am Stand
    /// `bodies_revision`; von [`crate::sharp_edges::sync`] nachgeführt, nie im Dokument.
    pub sharp_edges: crate::sharp_edges::SharpEdges,
    /// Hintergrundaufträge und Ergebnisse der scharfen Kanten je Körper.
    pub sharp_edge_cache: crate::sharp_edges::SharpEdgeCache,
    /// Puffer der Analyse aller analysierten Körper; nur [`crate::zebra::sync`] baut sie
    /// (`None`: kein Körper analysiert).
    pub analysis: Option<Arc<planora_render::analysis::AnalysisData>>,
    /// Stand der Geometrie von `analysis` (über alle Tabs eindeutig, wie `scene_version`).
    pub analysis_geometry_version: u64,
    /// Stand des Aussehens von `analysis` (über alle Tabs eindeutig).
    pub analysis_look_version: u64,
    /// Schlüssel, Plätze und Protokoll der letzten Zebra-Abstimmung ([`crate::zebra::sync`]).
    pub(crate) zebra_memo: crate::zebra::ZebraMemo,
    /// Gezeichnete Linien und Kämme je sichtbarer Isokurven- und Kamm-Analyse
    /// ([`crate::shape_view::sync`]); nie im Dokument.
    pub(crate) shape_memo:
        std::collections::HashMap<crate::zebra::Owner, crate::shape_view::ShapeMemoEntry>,
    /// Weltstriche der Isokurven und Kämme für den Shader-Weg ([`crate::shape_view::sync`]);
    /// nie im Dokument.
    pub(crate) shape_world: Option<Arc<planora_render::WorldStrokes>>,
    /// Wovon `shape_world` gebaut wurde.
    pub(crate) shape_world_key: Option<crate::shape_view::WorldKey>,
    /// Zahl nicht gefundener Ziele je ausgeblendeter Isokurven- oder Kamm-Analyse, je Stand der
    /// Körper und Eingaben ([`crate::shape_view::has_warning`]); nie im Dokument.
    pub(crate) missing_memo:
        RefCell<std::collections::HashMap<u32, crate::shape_view::MissingMemo>>,
    /// Gewählte Schwerpunkt-Analyse (Klick auf das Symbol oder die Zeile im Ordner „Analyse“);
    /// gelesen über [`AppState::selected_analysis_id`].
    selected_analysis: Option<u32>,
    /// Offenes Befehlsfenster „Schwerpunkt“: Klicks auf Körper in Ansicht und Browser füllen
    /// dessen Feld „Körper“ statt zu wählen.
    pub com_pick: Option<crate::center_of_mass::ComPick>,
    /// Klicks auf Körper für das Feld „Körper“ des offenen Fensters „Interferenz“ (Kollision).
    pub interference_pick: Option<crate::interference::InterferencePick>,
    /// Offenes Fenster „Nach Begrenzung auswählen“ (TP 8 E3): Ein Klick auf einen Körper setzt
    /// dessen Feld „Schwerpunkt“ statt zu wählen ([`crate::select_boundary`]).
    pub boundary_pick: Option<crate::center_of_mass::ComPick>,
    /// Form und Griffe des Fensters „Nach Begrenzung auswählen“ in der Ansicht (das Fenster setzt
    /// sie je Bild); nie im Dokument.
    pub boundary_view: Option<crate::select_boundary::BoundaryView>,
    /// Offenes Fenster „Anfangsknoten und Umgrenzung“ (TP 8 E3): Ein Klick auf eine Fläche oder
    /// Kante geht an dessen aktives Feld statt zu wählen ([`crate::select_seed`]).
    pub seed_pick: Option<crate::select_seed::SeedPick>,
    /// Was die Ansicht von den Interferenzergebnissen zeichnet (das Fenster setzt es je Bild;
    /// `None`: nichts, auch bei veralteten Ergebnissen).
    pub interference_view: Option<crate::interference::InterferenceView>,
    /// Wunsch aus dem Browser, das Fenster „Schwerpunkt“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub com_edit_request: Option<u32>,
    /// Wunsch aus dem Browser, das Fenster „Querschnittanalyse“ für diesen Querschnitt zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub section_edit_request: Option<u32>,
    /// Offenes Befehlsfenster „Zebra-Analyse“: Klicks auf Körper in Ansicht und Browser füllen
    /// dessen Feld „Körper“ statt zu wählen (wie [`AppState::com_pick`]).
    pub zebra_pick: Option<crate::center_of_mass::ComPick>,
    /// Wunsch aus dem Browser, das Fenster „Zebra-Analyse“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub zebra_edit_request: Option<u32>,
    /// Offenes Befehlsfenster „Krümmungskarte“: Klicks auf Körper in Ansicht und Browser füllen
    /// dessen Feld „Körper“ (wie [`AppState::zebra_pick`]).
    pub curvature_pick: Option<crate::center_of_mass::ComPick>,
    /// Wunsch aus dem Browser, das Fenster „Krümmungskarte“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub curvature_edit_request: Option<u32>,
    /// Offenes Befehlsfenster „Entformschräge“: Klicks auf Körper in Ansicht und Browser füllen
    /// dessen Feld „Körper“ (wie [`AppState::curvature_pick`]).
    pub draft_pick: Option<crate::center_of_mass::ComPick>,
    /// Offenes Fenster mit Richtung (Entformschräge): welches Feld die Klicks bekommt und die
    /// angeklickte Richtung (Ansicht oder Ordner „Ursprung“).
    pub pull_pick: Option<crate::pull_pick::PullPick>,
    /// Wunsch aus dem Browser, das Fenster „Entformschräge“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub draft_edit_request: Option<u32>,
    /// Offenes Befehlsfenster „Zugänglichkeit“: Klicks auf Körper in Ansicht und Browser füllen
    /// dessen Feld „Körper“ (wie [`AppState::curvature_pick`]).
    pub access_pick: Option<crate::center_of_mass::ComPick>,
    /// Wunsch aus dem Browser, das Fenster „Zugänglichkeit“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub access_edit_request: Option<u32>,
    /// Offenes Befehlsfenster „Minimalradius“: Klicks auf Körper in Ansicht und Browser füllen
    /// dessen Feld „Körper“ (wie [`AppState::zebra_pick`]).
    pub min_radius_pick: Option<crate::center_of_mass::ComPick>,
    /// Wunsch aus dem Browser, das Fenster „Minimalradius“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub min_radius_edit_request: Option<u32>,
    /// Offenes Befehlsfenster „Isokurvenanalyse“: Klicks auf Flächen und Körper in Ansicht und
    /// Browser füllen dessen Feld „Körper/Flächen“ (10h).
    pub iso_pick: Option<crate::iso_dialog::IsoPick>,
    /// Wunsch aus dem Browser, das Fenster „Isokurvenanalyse“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub iso_edit_request: Option<u32>,
    /// Offenes Befehlsfenster „Krümmungskammanalyse“: Klicks auf Kanten in der Ansicht füllen
    /// dessen Feld „Kanten“ (10h).
    pub comb_pick: Option<crate::comb_dialog::CombPick>,
    /// Wunsch aus dem Browser, das Fenster „Krümmungskammanalyse“ für diese Analyse zu öffnen
    /// (Bearbeiten); der Arbeitsbereich setzt ihn um.
    pub comb_edit_request: Option<u32>,
    /// Fenster „Umbenennen“ einer Analyse: Kennung und Entwurf des Namens.
    pub analysis_rename_draft: Option<(u32, String)>,
    /// Laufender Wahlmodus ohne Fenster ([`PendingPick`]); schließt sich mit `plane_pick` und
    /// dem Fenster „Verrunden“/„Fase“ gegenseitig aus.
    pub pending_pick: Option<PendingPick>,
    /// Laufendes „Kalibrieren“ einer Leinwand (Skizzen 9): ein Klickmodus in der Ansicht
    /// außerhalb der Skizze ([`crate::insert::calibrate::Calibrate`]).
    pub calibrate: Option<crate::insert::calibrate::Calibrate>,
    /// Name des nächsten Rückgängig-Schritts, wenn der Vergleich der Bilder ihn nicht
    /// erkennt (etwa „Kalibrieren“, das sonst wie „Leinwand bearbeiten“ aussähe). Gilt nur für
    /// genau den nächsten Schritt.
    pub undo_label_hint: Option<fn() -> String>,
    /// Stände zwischen zwei Handlungen, die sonst ein gemeinsamer Schritt würden ([`StepCut`]).
    pub(crate) step_cuts: Vec<StepCut>,
    /// Knoten der Plug-ins im Modellbrowser (vom Arbeitsbereich je Bild aufgefrischt,
    /// [`crate::plugin_document::sync`]); Task 4: graue Knoten fehlender Plug-ins.
    pub plugin_nodes: Vec<crate::plugin_document::PluginTreeNode>,
    /// Rechtsklick „Daten entfernen …“ auf einem Plug-in-Knoten (Kennung); der Arbeitsbereich
    /// macht daraus die Rückfrage.
    pub plugin_data_request: Option<String>,
    /// Klicks, Augen und Befehle auf Plug-in-Knoten (Auswählen, Sichtbarkeit, Befehl); der
    /// Arbeitsbereich gibt sie je Bild an die Plug-ins ([`crate::plugin_tree::deliver`]).
    pub plugin_tree_events: Vec<crate::plugin_tree::TreeRequest>,
    /// Befehle der Plug-ins am Platz `tree.body` für das Kontextmenü eines Körpers (je Bild
    /// aufgefrischt, [`crate::plugin_places::refresh`]).
    pub plugin_body_commands: Vec<crate::plugin_places::BodyEntry>,
    /// Gewählte Körper-Befehle; der Arbeitsbereich ruft sie je Bild auf
    /// ([`crate::plugin_places::deliver`]).
    pub plugin_body_requests: Vec<crate::plugin_places::BodyRequest>,
    /// Aufgeklappte Zweige der Plug-in-Bäume (Schlüssel `PluginTreeNode::fold`); Zweige mit
    /// Kindern starten zugeklappt. Ausnahme: die Wurzel eines Plug-ins (siehe
    /// `plugin_tree_closed`). Ansicht, nicht Dokument.
    pub plugin_tree_open: std::collections::BTreeSet<u64>,
    /// Vom Nutzer zugeklappte Plug-in-Wurzeln (Schlüssel `PluginTreeNode::fold`). Wurzeln
    /// starten aufgeklappt, damit die Knoten eines Plug-ins sofort zu sehen sind; darum steht
    /// hier die Ausnahme statt der aufgeklappten.
    pub plugin_tree_closed: std::collections::BTreeSet<u64>,
    /// Die Parametertabelle hat sich geändert (Skizzen 11b, Parameter im Text): Der Tab setzt
    /// seine Texte im nächsten Bild neu ([`crate::workspace::DocTab::apply_fonts`]).
    pub(crate) texts_due: bool,
    /// Ist ein Fenster „DXF einfügen“ oder „SVG einfügen“ offen (Stand des letzten Bildes)? Dann
    /// gehört Esc dem Fenster: Die offene Skizze bricht damit nicht auch ihr Werkzeug ab
    /// (Gesamtprüfung M1).
    pub insert_dialog_open: bool,
    /// Ist im Tab ein Erzeugen- oder Bearbeiten-Dialog oder eine Rückfrage offen
    /// ([`crate::workspace::DocTab::dialog_open`], Stand vor dem Zeichnen der Zeitleiste)? Dann
    /// ist Umordnen in der Zeitleiste gesperrt (Spec §4.4): Offene Dialoge halten Körperindizes,
    /// die ein Umordnen still auf andere Körper zeigen ließe.
    pub dialog_open: bool,
    /// Vorschau eines offenen Einfügen-Fensters (Skizzen 9, „DXF einfügen“): Linienzüge in
    /// Skizzenkoordinaten auf der gewählten Ebene, als Linien über der Ansicht gezeichnet.
    pub insert_preview: Option<InsertPreview>,
    /// Griffe auf der Vorschau eines Einfügen-Fensters (Skizzen 9, „SVG einfügen“): das Fenster
    /// schreibt die Lage in jedem Bild, die Ansicht den Zug am Griff ([`InsertGrips::moved`]).
    pub insert_grips: Option<InsertGrips>,
    /// Vorschau des Fensters „Leinwand“ (Skizzen 9): das Bild mit der Lage aus den Feldern.
    pub canvas_preview: Option<crate::canvas::CanvasPreview>,
    /// Entschlüsselte Bilder der Leinwände, einmal je Bild ([`crate::canvas::TextureCache`]).
    pub canvas_textures: crate::canvas::TextureCache,
    /// Auswählbare Leinwand unter dem Zeiger (nur für dieses Bild, Rahmen in der Ansicht).
    pub canvas_hover: Option<FeatureId>,
    /// Die Zeichenflächen der Plug-ins in diesem Tab: Ansichten und Ereignisse fürs Plug-in
    /// ([`crate::canvas::tool`]).
    pub canvas_ui: crate::canvas::tool::CanvasUi,
    /// Verschieben, das der laufende Zug im Eigenschaftenfenster angelegt hat.
    drag_move: Option<FeatureId>,
    /// Prüfberichte der Netze, einmal je Netz berechnet (Plan P13).
    mesh_reports: BTreeMap<MeshId, MeshReport>,
    /// Ab so vielen Dreiecken zeigt die Ansicht Netz-Körper als Vorschau (Spec §11).
    pub display_triangles: usize,
    /// Zeichnungsbereich: geöffnete Zeichnung, Auswahl, Blattansicht und Hintergrundberechnung.
    pub drawing_ui: crate::drawing_state::DrawingUi,
    /// Aufgelöste Maße der geöffneten Zeichnung mit Zwischenspeicher und letzten Lagen.
    pub dimension_ui: crate::dimension_state::DimensionUi,
    /// Werkzeug „Maß“ des Zeichnungsbereichs (Untermodus, gewählte Bezüge, Vorschau).
    pub dimension_tool: crate::dimension_tool::DimensionTool,
    /// Werkzeug „Position“ im Zeichnungsbereich.
    pub balloon_tool: crate::balloon_tool::BalloonTool,
    /// Blattwerkzeuge nach Fusion (Mittelpunktmarke …).
    pub sheet_tool: crate::sheet_tool::SheetTool,
    /// Werkzeug „Schnitt“ im Zeichnungsbereich.
    pub section_tool: crate::section_tool::SectionTool,
    /// Offenes Fenster „Maß bearbeiten“.
    pub dimension_dialog: Option<crate::dimension_dialog::DimensionDialog>,
    /// Offenes Fenster „Blattangaben“.
    pub sheet_dialog: Option<crate::sheet_dialog::SheetInfoDialog>,
    /// Offener Dialog „Auf Fläche projizieren“ oder „Schnittkurve“ der offenen Skizze
    /// (Skizzen 10); er folgt der gewählten Art ([`crate::surface_project_dialog::sync`]).
    pub surface_dialog: Option<crate::surface_project_dialog::SurfaceDialog>,
    /// Offener Dialog „Krümmungsanzeige einrichten“ der offenen Skizze (Skizzen 11a); seine
    /// Vorschau zeichnet die Ansicht, die Skizze ändert erst OK.
    pub curvature_dialog: Option<crate::curvature_dialog::CurvatureDialog>,
    /// Offener Dialog „Verlorene Projektionen verwalten“ (Skizzen 11a); bleibt über das Öffnen
    /// der Skizze für „Neu verknüpfen“ offen.
    pub lost_dialog: Option<crate::lost_projections_dialog::LostProjectionsDialog>,
    /// Offener Dialog „Als DXF speichern“ einer Skizze (Skizzen 11b); ändert das Dokument nie.
    pub sketch_dxf_dialog: Option<crate::sketch_dxf_dialog::SketchDxfDialog>,
    /// Hervorhebungsliste der Ansicht (Task H3): was die Felder des offenen Dialogs
    /// [`AppState::surface_dialog`] gewählt haben. Flächen sind getönt, Kanten, Ecken, Achsen,
    /// Ebenen und Kurven fertiger Skizzen stehen in der Auswahlfarbe. Setzen nur über
    /// [`AppState::set_dialog_marks`] (baut die Szene neu).
    pub dialog_marks: Vec<IncludePick>,
    /// Was davon abzieht oder trennt und darum rot erscheint ([`ToolMarks`]).
    pub tool_marks: ToolMarks,
    /// Offene Rückfrage „Maß löschen“ (Kettenglieder) aus dem Abschnitt „Maße“.
    pub pending_delete_dimension: Option<crate::dimension_browser::DimDeletePlan>,
    /// Name des Dokuments für die Zeichnungsnummer im Schriftfeld („Werkstück-01“); die App setzt
    /// ihn in jedem Bild aus dem Namen des Tabs.
    pub document_name: String,
    /// Kennung dieses Zustands (jedes Tab hat einen eigenen; eindeutig im Programm). Trennt die
    /// programmweiten Zwischenspeicher der Zeichnungsansicht nach Dokumenten.
    pub instance: u64,
    /// Die Schriftliste des Programms, sobald sie da ist ([`AppState::fonts`]); die App gibt sie
    /// jedem Tab ([`crate::workspace::Workspace::apply_fonts`]).
    fonts: Option<Arc<planora_text::FontLibrary>>,
    /// Die zuletzt benutzten Werte des Werkzeugs „Text“ (Spec C4): geteilt mit dem
    /// Arbeitsbereich und allen seinen Tabs, so gelten sie für den Programmlauf
    /// ([`AppState::share_text_memory`]). Jede Skizzensitzung bekommt denselben Speicher.
    text_memory: crate::sketch_text::TextMemoryShare,
}

/// Profilwahl eines offenen Dialogs „Extrudieren“/„Drehen“ (wie in Fusion: Klick in die Ansicht
/// schaltet ein Profil um). Der Dialog legt Skizze und Wahl in jedem Bild ab; die 3D-Ansicht
/// trägt die Profile unter dem Mauszeiger ein (`hover`: die ein Klick jetzt umschalten würde, bei
/// einem Textprofil ohne Strg also alle Profile des Textes, [`crate::profile_pick::click_set`])
/// und ein angeklicktes (`clicked`, mit den beim Klick gedrückten Tasten), das der Dialog im
/// selben Bild umschaltet und löscht ([`crate::profile_pick::take_click`]). Indizes in
/// `profiles()` der berechneten Skizze.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfilePick {
    pub sketch: FeatureId,
    pub selected: Vec<usize>,
    pub hover: Vec<usize>,
    pub clicked: Option<(usize, egui::Modifiers)>,
    /// Ergebnis eines Fensters in der Ansicht (Profile) mit seinem Modus, das der Dialog noch
    /// nicht abgeholt hat ([`crate::window_target`]).
    pub window: Option<(Vec<usize>, crate::selection::SelectMode)>,
}

/// Was der Wahlmodus [`ModelPick`] wählt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelPickKind {
    /// Eine Skizze (über eine ihrer Kurven oder Punkte).
    #[default]
    Sketch,
    /// Ein Profil einer fertigen, sichtbaren Skizze.
    Profile,
    /// Ein Körper (Kennung: das Feature, das ihn angelegt hat).
    Body,
}

/// Wahlmodus „Im Modell wählen“ eines Plug-in-Dialogs (Plug-ins Etappe 2, Task 7), wie die
/// Auswahlfelder in Fusion: Die 3D-Ansicht hebt hervor, was ein Klick träfe (eine Kurve oder ein
/// Punkt einer fertigen, sichtbaren Skizze, bei `profile` ein Profil einer solchen Skizze), und
/// trägt den Klick in `done` ein; Esc oder Rechtsklick ergeben [`ModelPicked::Cancelled`]. Der
/// Dialog holt das Ergebnis im nächsten Bild ab ([`crate::plugins::show`]).
#[derive(Debug, Default)]
pub struct ModelPick {
    /// Was gewählt wird.
    pub kind: ModelPickKind,
    /// Das Profil unter dem Mauszeiger (nur bei `Profile`).
    pub hover: Option<ProfileHover>,
    /// Der Ersteller des Körpers unter dem Mauszeiger (nur bei `Body`); die Ansicht hebt alle
    /// Flächen dieses Körpers hervor ([`AppState::plugin_marks`]).
    pub body_hover: Option<FeatureId>,
    /// Ergebnis, sobald gewählt oder abgebrochen.
    pub done: Option<ModelPicked>,
    /// Die übrigen Wahlmodi, Befehle und das Skizzenwerkzeug im letzten Bild (siehe
    /// [`OtherModes`]): Beginnt etwas davon neu, endet dieser Wahlmodus ohne Ergebnis.
    pub others: OtherModes,
    /// Profile je Skizze zu ihrem Stand ([`Sketch::revision`]), solange gewählt wird.
    profiles: RefCell<BTreeMap<FeatureId, (u64, Arc<ExtractedProfiles>)>>,
}

impl ModelPick {
    /// Frischer Wahlmodus der Art `kind`.
    pub fn new(kind: ModelPickKind) -> ModelPick {
        ModelPick {
            kind,
            ..ModelPick::default()
        }
    }

    /// Die Profile der Skizze `id` (aus dem Speicher, solange sich die Skizze nicht ändert).
    pub fn profiles_of(&self, id: FeatureId, sk: &Sketch) -> Arc<ExtractedProfiles> {
        let mut map = self.profiles.borrow_mut();
        if let Some((rev, p)) = map.get(&id)
            && *rev == sk.revision()
        {
            return Arc::clone(p);
        }
        let p = Arc::new(sk.profiles());
        map.insert(id, (sk.revision(), Arc::clone(&p)));
        p
    }
}

impl Clone for ModelPick {
    fn clone(&self) -> ModelPick {
        ModelPick {
            kind: self.kind,
            hover: self.hover,
            body_hover: self.body_hover,
            done: self.done.clone(),
            others: self.others,
            profiles: RefCell::new(self.profiles.borrow().clone()),
        }
    }
}

/// Gleich heißt: gleiche Art, gleiches Profil unter dem Zeiger, gleiches Ergebnis (der
/// Speicher der Profile zählt nicht).
impl PartialEq for ModelPick {
    fn eq(&self, other: &ModelPick) -> bool {
        (self.kind, self.hover, self.body_hover, &self.done)
            == (other.kind, other.hover, other.body_hover, &other.done)
    }
}

/// Was außer [`ModelPick`] in einem Tab gerade läuft: je offenes Fenster oder Wahlmodus ein
/// Bit (Fenster der Befehle, „Skizzenebene neu festlegen“/„Skizze erstellen“, Profilwahl,
/// Ebenen-Fenster, Kalibrieren, Einfügen, offene Skizze) und das Werkzeug der offenen Skizze.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OtherModes {
    pub bits: u32,
    pub tool: Option<std::mem::Discriminant<crate::sketch_state::Tool>>,
}

impl OtherModes {
    /// Hat gegenüber `before` etwas Neues begonnen (ein Bit dazu oder ein anderes Werkzeug)?
    pub fn started_since(self, before: OtherModes) -> bool {
        self.bits & !before.bits != 0 || (self.tool.is_some() && self.tool != before.tool)
    }
}

/// Ein Profil unter dem Mauszeiger im Wahlmodus [`ModelPick`]: Skizze und Index in deren
/// `profiles()` (dieselbe Reihenfolge wie die Profile, die ein Plug-in lesen kann).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileHover {
    pub sketch: FeatureId,
    pub index: usize,
}

/// Ergebnis des Wahlmodus [`ModelPick`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelPicked {
    /// Eine Skizze (über eine ihrer Kurven oder Punkte).
    Sketch(FeatureId),
    /// Ein Profil: Skizze, Index in deren `profiles()` und die stabile Kennung
    /// ([`planora_sketch::profile_key`]).
    Profile(FeatureId, usize, String),
    /// Ein Körper: das Feature, das ihn angelegt hat ([`planora_feature::Document::body_creator`]).
    Body(FeatureId),
    /// Esc oder Rechtsklick: nichts gewählt, der alte Wert bleibt.
    Cancelled,
}

/// Merkt sich die Profile der zuletzt gefragten Skizze zu ihrem Stand
/// ([`Sketch::revision`], über alle Skizzen eindeutig). Ändert sich die Skizze, ändert sich der
/// Stand, und die Profile werden neu berechnet.
#[derive(Debug, Default)]
pub struct ProfileCache {
    entry: RefCell<Option<(u64, Arc<ExtractedProfiles>)>>,
    computed: Cell<usize>,
    /// Gruppen der Profilwahl ([`crate::profile_pick::groups`]) zum selben Stand.
    groups: RefCell<Option<(u64, Arc<Vec<crate::profile_pick::ProfileGroup>>)>>,
    /// Zahl der Profile nach dem alten Algorithmus ([`Sketch::legacy_profiles`]) zum Stand.
    legacy: Cell<Option<(u64, usize)>>,
    legacy_computed: Cell<usize>,
}

impl ProfileCache {
    /// Die Profile von `sk`, aus dem Speicher, wenn sich die Skizze seither nicht geändert hat.
    pub fn get(&self, sk: &Sketch) -> Arc<ExtractedProfiles> {
        let mut entry = self.entry.borrow_mut();
        if let Some((rev, p)) = entry.as_ref()
            && *rev == sk.revision()
        {
            return Arc::clone(p);
        }
        let p = Arc::new(sk.profiles());
        self.computed.set(self.computed.get() + 1);
        *entry = Some((sk.revision(), Arc::clone(&p)));
        p
    }

    /// Die Gruppen der Profile von `sk` (je Text eine, sonst je Profil eine, Spec D2), aus dem
    /// Speicher, wenn sich die Skizze seither nicht geändert hat. So läuft die Zuordnung der
    /// Profile zu Texten einmal je Stand und nicht in jedem Bild.
    pub fn groups(&self, sk: &Sketch) -> Arc<Vec<crate::profile_pick::ProfileGroup>> {
        if let Some((rev, g)) = self.groups.borrow().as_ref()
            && *rev == sk.revision()
        {
            return Arc::clone(g);
        }
        let g = Arc::new(crate::profile_pick::groups(&self.get(sk), sk));
        *self.groups.borrow_mut() = Some((sk.revision(), Arc::clone(&g)));
        g
    }

    /// Wie oft bisher tatsächlich berechnet wurde (für Tests).
    pub fn computations(&self) -> usize {
        self.computed.get()
    }

    /// Zahl der Profile von `sk` nach dem alten Algorithmus (für alte Profilnummern, die keiner
    /// heutigen Fläche entsprechen); neu gezählt nur nach einer Änderung der Skizze.
    pub fn legacy_count(&self, sk: &Sketch) -> usize {
        if let Some((rev, n)) = self.legacy.get()
            && rev == sk.revision()
        {
            return n;
        }
        let n = sk.legacy_profiles().profiles.len();
        self.legacy_computed.set(self.legacy_computed.get() + 1);
        self.legacy.set(Some((sk.revision(), n)));
        n
    }

    /// Wie oft die alten Profile bisher gezählt wurden (für Tests).
    pub fn legacy_computations(&self) -> usize {
        self.legacy_computed.get()
    }
}

/// R10: Der Schritt bleibt offen, solange ein Werkzeug offene Punkte hat (`pending`) und seit
/// dem letzten Bild `before` **nur** Punkte hinzukamen (samt ihrer Bindung an eine Kurve beim
/// Fangen): Der erste Klick einer Linie, eines Kreises, Bogens, Splines gehört zum Element.
/// Alles Vorhandene muss dafür unverändert sein: Kurven (Art, Hilfslinie), Punkte und alle
/// übrigen Werte bitgleich, Abhängigkeiten (Art samt Maßwert, „anzeigend“, aktiv, Lage), Kopien.
/// Kam eine Kurve hinzu, fehlt oder änderte sich etwas (Maßwert, „anzeigend“, Hilfslinie), ist
/// es ein eigener Schritt (ein Linienzug: je Linie einer). Ebenso ein umgeschalteter Haken
/// „3D-Skizze“: Er ist ein eigener Schritt (Spec 4), auch bei offenem Punkt.
fn deferred_by_tool(se: &SketchSession, before: &SketchFeature, after: &SketchFeature) -> bool {
    if se.pending.is_empty()
        || before.copies != after.copies
        || before.sketch.three_d != after.sketch.three_d
    {
        return false;
    }
    let (b, a) = (&before.sketch, &after.sketch);
    let same_curves = a.curves().count() == b.curves().count()
        && b.curves().all(|(id, c)| {
            a.curve(id).is_some_and(|n| {
                n.kind == c.kind && n.construction == c.construction && n.centerline == c.centerline
            })
        });
    let bits = |v: DVec2| (v.x.to_bits(), v.y.to_bits());
    let points_kept = b.points().all(
        |(id, _)| matches!((b.point_xy(id), a.point_xy(id)), (Ok(p), Ok(q)) if bits(p) == bits(q)),
    );
    // Alle bisherigen Werte (Koordinaten, Radien, Kurvenparameter) bitgleich; neue Punkte
    // hängen ihre Werte hinten an.
    let (bv, av) = (b.variables(), a.variables());
    let values_kept =
        av.len() >= bv.len() && bv.iter().zip(av).all(|(x, y)| x.to_bits() == y.to_bits());
    let constraints_kept = b.constraints().all(|(id, c)| {
        a.constraint(id).is_some_and(|n| {
            n.kind == c.kind
                && n.driven == c.driven
                && n.enabled == c.enabled
                && n.branch() == c.branch()
        })
    });
    // Fangbindungen des offenen Punktes gehören zum Element: auf der Kurve, in der Linienmitte,
    // im Ursprung.
    let new_open = |p: &PointId| se.pending.contains(p) && b.point_xy(*p).is_err();
    // Ein beim Fang an einer Körperecke eingezogener Punkt (A7) gehört ebenso zum Element.
    let included =
        |p: &PointId| se.included_vertices.iter().any(|(q, _)| q == p) && b.point_xy(*p).is_err();
    let only_snaps = a
        .constraints()
        .filter(|(id, _)| b.constraint(*id).is_none())
        .all(|(_, c)| match &c.kind {
            ConstraintKind::PointOnCurve(..) => true,
            ConstraintKind::Fixed(p, ..) | ConstraintKind::Fixed3(p, ..) if included(p) => true,
            ConstraintKind::Coincident(p, q) => {
                (new_open(p) && included(q)) || (new_open(q) && included(p))
            }
            ConstraintKind::Midpoint(p, _) => new_open(p),
            ConstraintKind::Fixed(p, x, y) => new_open(p) && *x == 0.0 && *y == 0.0,
            ConstraintKind::Fixed3(p, x, y, z) => {
                new_open(p) && *x == 0.0 && *y == 0.0 && *z == 0.0
            }
            _ => false,
        });
    same_curves && points_kept && values_kept && constraints_kept && only_snaps
}

/// Verknüpft die eingezogenen Eckpunkte der Sitzung `se` (A7) im Entwurf `draft` mit ihren
/// Körperecken; tote Punkte und Ecken ohne Verweis entfallen (der Punkt bleibt dann fest stehen).
fn link_vertices(state: &AppState, se: &mut SketchSession, draft: &mut SketchFeature) {
    let tol = state.kernel.tolerance;
    let visible = state.document.visible_bodies_before(se.sketch);
    for (q, i) in std::mem::take(&mut se.included_vertices) {
        let target = planora_feature::CopyTarget::Point(q);
        if draft.sketch.point_xy(q).is_err() || draft.copies.iter().any(|c| c.target == target) {
            continue;
        }
        let Some(v) = se.body_vertices.get(i).copied() else {
            continue;
        };
        let source = state.bodies.get(v.body).map(|b| b.source);
        let Some(solid) = visible
            .iter()
            .find(|b| Some(b.body) == source)
            .map(|b| b.solid)
        else {
            continue;
        };
        let Ok(edge) = planora_feature::EdgeRef::from_edge(solid, v.edge, &tol) else {
            continue;
        };
        let source = CopySource::Include(planora_feature::IncludeRef::Vertex(
            planora_feature::VertexRef { edge, end: v.end },
        ));
        draft.copies.push(EdgeCopy {
            target,
            source,
            piece: 0,
            of: 1,
        });
    }
}

/// Länge des Geometrieschlüssels einer Kante (Anfangs- und Endpunkt, Parameterbereich).
const EDGE_KEY_LEN: usize = 8;

/// Geometrieschlüssel einer Kante (Bitmuster von Endpunkten und Parameterbereich); gleich nur,
/// wenn die Kante unverändert liegt. `None`, wenn es die Kante nicht gibt.
fn edge_key(solid: &Solid, edge: Id<Edge>) -> Option<[u64; EDGE_KEY_LEN]> {
    let e = solid.edges.get(edge)?;
    let (a, b) = (
        solid.vertices.get(e.start)?.point,
        solid.vertices.get(e.end)?.point,
    );
    Some([
        a.x.to_bits(),
        a.y.to_bits(),
        a.z.to_bits(),
        b.x.to_bits(),
        b.y.to_bits(),
        b.z.to_bits(),
        e.t0.to_bits(),
        e.t1.to_bits(),
    ])
}

/// Größter Betrag einer Koordinate oder eines Maßes in mm (wie
/// [`planora_feature::MAX_COORD_MM`], dort für jede Berechnung geprüft): Darüber ist der
/// Abstand benachbarter `f64`-Werte größer als die Toleranz.
pub const MAX_COORD_MM: f64 = planora_feature::MAX_COORD_MM;
/// Bezeichnung (und Namensstamm) von Skizzen-Features. Der Name wird mit dem Feature
/// gespeichert und bleibt in der Sprache, in der er entstand.
fn sketch_label() -> String {
    tr!("state-sketch-label")
}
/// Fangweite für Kanten (auch die Schnittkanten von „Messen“, 10c).
pub(crate) const PICK_EDGE_PX: f32 = 6.0;
/// Fangweite für Konstruktionsachsen in Bildpunkten (TP 5c).
pub(crate) const AXIS_PICK_PX: f64 = 6.0;
/// Fangweite für Eckpunkte bei der Punktwahl (Skizzen 6, „Ebene durch drei Punkte“) und für
/// die Fangpunkte von „Messen“.
pub const PICK_VERTEX_PX: f32 = 8.0;

/// Länge der Pfeile eines Benutzerkoordinatensystems in logischen Punkten (TP 7 E3). Das Maß in
/// Fusion ist nicht gemessen.
const UCS_ARROW_PX: f64 = 60.0;

/// Tiefenversatz des Dreibeins (Bruchteil des Abstands): Es sitzt meist auf einer Körperecke; ohne
/// ihn verschwänden die Pfeile, die in den Körper zeigen. Ob das BKS selbst verdeckt ist,
/// entscheidet vorher [`AppState::point_unoccluded`].
pub(crate) const UCS_DEPTH_BIAS: f32 = 0.1;

/// Um so viel liegt ein Pfeil des Dreibeins in der Strahltiefe `t` vor seiner Lage, wie er
/// gezeichnet wird: perspektivisch [`UCS_DEPTH_BIAS`] des Abstands vom Auge
/// ([`OrbitCamera::eye_depth`]); parallel der lineare Versatz der Linien
/// ([`planora_render::ortho_stroke_bias`]) in Weltmaß, `bias · (far − near)`, also (bis auf
/// dessen Untergrenze) [`UCS_DEPTH_BIAS`] des Kameraabstands, gleich wie tief der Pfeil liegt.
fn ucs_pick_lift(cam: &OrbitCamera, t: f64) -> f64 {
    match planora_render::ortho_stroke_bias(cam, UCS_DEPTH_BIAS) {
        Some(bias) => {
            let (near, far) = cam.depth_range();
            f64::from(bias) * f64::from(far - near)
        }
        None => f64::from(UCS_DEPTH_BIAS) * cam.eye_depth(t).abs(),
    }
}

/// Was [`AppState::pick_with`] finden darf (Skizzen 6). Ausgeschaltete Flächen verdecken
/// trotzdem, was hinter ihnen liegt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickFilter {
    /// Konstruktionsebenen.
    pub planes: bool,
    /// Eckpunkte der Körper (nur bei der Punktwahl eines Dialogs).
    pub vertices: bool,
    /// Kanten der Körper.
    pub edges: bool,
    /// Flächen der Körper.
    pub faces: bool,
    /// Punkte fertiger, sichtbarer Skizzen (Skizzen 12); normale Auswahl und Punktfelder.
    pub sketch_points: bool,
    /// Kurven fertiger, sichtbarer Skizzen (Skizzen 12); normale Auswahl und Achsenfelder.
    pub sketch_curves: bool,
    /// Konstruktionsachsen (TP 5c); normale Auswahl und Achsfelder (Kanten, Drehen, Zugrichtung).
    pub axes: bool,
    /// Konstruktionspunkte (TP 7 E2); normale Auswahl und Punktfelder.
    pub points: bool,
    /// Dreibeine der Benutzerkoordinatensysteme (TP 7 E3); normale Auswahl. Ihre eingeblendeten
    /// Kinder laufen über `planes`, `axes` und `points`.
    pub ucs: bool,
    /// Nur die Achsen der Benutzerkoordinatensysteme, ohne Konstruktionsachsen („3D-Geometrie
    /// einbeziehen“, TP 7 E3); in `axes` sind sie enthalten.
    pub ucs_axes: bool,
}

impl PickFilter {
    /// Normale Auswahl in der 3D-Ansicht: Flächen, Kanten, Ebenen und die fertigen Skizzen
    /// (Skizzen 12), keine Eckpunkte.
    pub const SELECT: PickFilter = PickFilter {
        planes: true,
        vertices: false,
        edges: true,
        faces: true,
        sketch_points: true,
        sketch_curves: true,
        axes: true,
        points: true,
        ucs: true,
        ucs_axes: false,
    };
    /// Nur Flächen und Kanten (Projizieren und Schneiden im Skizzen-Modus).
    pub const GEOMETRY: PickFilter = PickFilter {
        planes: false,
        vertices: false,
        edges: true,
        faces: true,
        sketch_points: false,
        sketch_curves: false,
        axes: false,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
    /// Punktwahl: Eckpunkte vor allem anderen, dann Kanten und Flächen. Ebenen zählen nicht
    /// und verdecken keine Ecken (die Punkte liegen oft hinter einer schon gezeichneten Ebene).
    pub const POINTS: PickFilter = PickFilter {
        planes: false,
        vertices: true,
        edges: true,
        faces: true,
        sketch_points: false,
        sketch_curves: false,
        axes: false,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
    /// „3D-Geometrie einbeziehen“ (Skizzen 10): Ecken, Kanten, Flächen, Ebenen und
    /// Konstruktionspunkte (TP 7 E2).
    pub const INCLUDE: PickFilter = PickFilter {
        planes: true,
        vertices: true,
        edges: true,
        faces: true,
        sketch_points: false,
        sketch_curves: false,
        axes: false,
        points: true,
        ucs: false,
        ucs_axes: true,
    };
    /// Werkzeug „3D-Geometrie einbeziehen“ und „Neu verknüpfen“ eingezogener 3D-Geometrie: wie
    /// [`PickFilter::INCLUDE`], dazu Konstruktionsachsen (TP 7 Nachtrag, wie Fusion).
    pub const INCLUDE_TOOL: PickFilter = PickFilter {
        axes: true,
        ..PickFilter::INCLUDE
    };
    /// „Projizieren“ mit dem Filter „Objekte“: Ecken, Kanten, Flächen, Konstruktionspunkte und
    /// Achsen (Restpunkte M-B1, O-A7).
    pub const PROJECT: PickFilter = PickFilter {
        vertices: true,
        points: true,
        axes: true,
        ucs_axes: true,
        ..PickFilter::GEOMETRY
    };
    /// „Im Modell wählen“ einer Skizze (Plug-in-Dialog): nur Kurven und Punkte fertiger Skizzen
    /// (Körper verdecken sie weiter).
    pub const SKETCHES: PickFilter = PickFilter {
        planes: false,
        vertices: false,
        edges: false,
        faces: false,
        sketch_points: true,
        sketch_curves: true,
        axes: false,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
    /// Bezug eines Ebenen-Fensters: Flächen und Ebenen, keine Kanten.
    pub const BASES: PickFilter = PickFilter {
        planes: true,
        vertices: false,
        edges: false,
        faces: true,
        sketch_points: false,
        sketch_curves: false,
        axes: false,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
    /// Nur Flächen (Tangentialebene).
    pub const FACES: PickFilter = PickFilter {
        planes: false,
        vertices: false,
        edges: false,
        faces: true,
        sketch_points: false,
        sketch_curves: false,
        axes: false,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
    /// Nur Kanten (Achse der Ebene unter Winkel).
    pub const EDGES: PickFilter = PickFilter {
        planes: false,
        vertices: false,
        edges: true,
        faces: false,
        sketch_points: false,
        sketch_curves: false,
        axes: true,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
    /// Nur Eckpunkte („Ebene durch drei Punkte“).
    pub const VERTICES: PickFilter = PickFilter {
        planes: false,
        vertices: true,
        edges: false,
        faces: false,
        sketch_points: false,
        sketch_curves: false,
        axes: false,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
    /// Alles, was „Messen“ wählt (Teilprojekt 10a): Ebenen, Ecken, Kanten, Flächen,
    /// Skizzenpunkte und -kurven.
    pub const MEASURE: PickFilter = PickFilter {
        planes: true,
        vertices: true,
        edges: true,
        faces: true,
        sketch_points: true,
        sketch_curves: true,
        axes: false,
        points: false,
        ucs: false,
        ucs_axes: false,
    };
}
const BODY_GAP_MM: f64 = 10.0;
/// Mindestgröße des Bereichs, auf den die Ansicht beim Öffnen einer Skizze eingepasst wird.
const MIN_SKETCH_VIEW_MM: f64 = 10.0;
/// Halbe Kantenlänge des Bereichs um den Ursprung der Ebene, den eine leere Skizze ohne Fläche
/// und ohne Körper zeigt (wie `frame_all` ohne Körper: ±25 mm).
const EMPTY_SKETCH_HALF_MM: f64 = 25.0;
/// So viele Bilder in Folge mit unverändertem freiem Rechteck beendet das Nachholen des
/// Einpassens beim Öffnen einer Skizze.
const SKETCH_FIT_STABLE_FRAMES: u8 = 3;

/// Einpassen beim Öffnen einer Skizze: die Punkte, auf die eingepasst wird, und die Kamera nach
/// dem letzten Einpassen. Die 3D-Ansicht passt nach, solange sich das freie Rechteck ändert
/// (beim Öffnen gilt noch das des Modellmodus) und der Benutzer die Ansicht nicht bewegt hat.
#[derive(Clone, Debug)]
struct SketchFit {
    points: Vec<Vec3>,
    fitted: OrbitCamera,
    stable: u8,
}

/// Nächste Kennung für [`AppState::instance`].
static NEXT_INSTANCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

thread_local! {
    /// Anzahl der Rechnungen von [`Document::title_material_auto`] über
    /// [`AppState::title_material`] in diesem Thread (für Tests).
    static TITLE_MATERIAL_RUNS: Cell<u64> = const { Cell::new(0) };
}

/// Wie oft [`AppState::title_material`] in diesem Thread neu gerechnet hat (nur für Tests).
#[doc(hidden)]
pub fn title_material_computations_for_tests() -> u64 {
    TITLE_MATERIAL_RUNS.with(Cell::get)
}

impl AppState {
    /// Automatischer Werkstoff des Schriftfelds ([`Document::title_material_auto`]), je
    /// Inhaltsstand des Dokuments und Sprache nur einmal gerechnet (P1-22): Die Zeichnung fragt
    /// ihn in jedem Bild.
    pub fn title_material(&self) -> String {
        let count = self.document.content_edit_count();
        let lang = planora_i18n::current();
        if let Some(((n, l), text)) = &*self.title_material_cache.borrow()
            && *n == count
            && l.id() == lang.id()
        {
            return text.clone();
        }
        TITLE_MATERIAL_RUNS.with(|c| c.set(c.get() + 1));
        let text = self.document.title_material_auto();
        *self.title_material_cache.borrow_mut() = Some(((count, lang), text.clone()));
        text
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Die Kamera vor dem Öffnen einer Skizze ([`AppState::open_sketch`]) und ihr Fenster.
#[derive(Clone, Copy, Debug)]
struct SavedCamera {
    camera: OrbitCamera,
    /// Index des Fensters, in dem die Skizze geöffnet wurde.
    pane: usize,
    /// Zahl der Fenster beim Öffnen.
    count: usize,
}

impl AppState {
    /// Die Ansichtsfenster.
    pub fn panes(&self) -> &ViewPanes {
        &self.panes
    }

    /// Die Ansichtsfenster, schreibend.
    pub fn panes_mut(&mut self) -> &mut ViewPanes {
        &mut self.panes
    }

    /// Setzt die Kameraart des aktiven Fensters. Ansichtszustand: weder geändert noch im
    /// Rückgängig-Verlauf.
    pub fn set_camera_mode(&mut self, mode: planora_feature::CameraMode) {
        let frame = self.cube_frame();
        let pane = self.panes.active_mut();
        pane.mode = mode;
        pane.sync_projection(frame);
    }

    /// Ausrichtung des Navigationswürfels (Würfel nach Welt) aus dem Rahmen „Vorne“ des Dokuments
    /// (Spec §5.5); ohne Rahmen die Einheit. Würfel, Standardansichten und „Perspektivisch mit
    /// orthogonalen Flächen“ rechnen darin.
    pub fn cube_frame(&self) -> glam::Quat {
        crate::view_panes::frame_quat(self.document.named_views().front_frame.as_ref())
    }

    /// Setzt den Darstellungsstil des aktiven Fensters. Ansichtszustand: weder geändert noch im
    /// Rückgängig-Verlauf. Die Szene wird neu gebaut, weil Hover und Auswahl im Drahtkörper die
    /// Kanten der Flächen färben.
    pub fn set_visual_style(&mut self, style: planora_render::VisualStyle) {
        if self.panes.active().style == style {
            return;
        }
        let was_wireframe = self.active_wireframe();
        self.panes.active_mut().style = style;
        if was_wireframe != self.active_wireframe() {
            self.rebuild_scene();
        }
    }

    /// Zeigt das aktive Fenster ein Drahtkörper (Flächen unsichtbar, nur Tiefe)?
    pub fn active_wireframe(&self) -> bool {
        !self.panes.active().style.faces_colored()
    }

    /// Teilt die Ansicht in vier Fenster (Spec §5.8, [`ViewPanes::split_four`]); die Fenster
    /// Oben, Vorne und Rechts passen alles ein. Ansichtszustand: weder geändert noch im
    /// Rückgängig-Verlauf.
    pub fn split_view_four(&mut self) {
        if self.panes.panes().len() != 1 {
            return;
        }
        let frame = self.cube_frame();
        let (min, max) = self.frame_all_bounds();
        self.panes.split_four(frame, |c| c.frame_bounds(min, max));
        // Eine in der Einzelansicht geöffnete Skizze kehrt beim Beenden dorthin zurück, wo die
        // Einzelansicht jetzt steht: rechts oben.
        if let Some(saved) = self.saved_camera.as_mut() {
            saved.pane = self.panes.active_index();
            saved.count = self.panes.panes().len();
        }
    }

    /// Zurück zur Einzelansicht; das aktive Fenster bleibt ([`ViewPanes::join`]).
    /// Ansichtszustand.
    pub fn join_views(&mut self) {
        let was_wireframe = self.active_wireframe();
        let kept = self.panes.active_index();
        if self.panes.panes().len() > 1
            && let Some(saved) = self.saved_camera.take()
            && saved.pane == kept
        {
            // Nur wenn das Fenster der Skizze bleibt, springt es beim Beenden zurück; sonst
            // bleibt die Ansicht beim Beenden, wie sie ist.
            self.saved_camera = Some(SavedCamera {
                pane: 0,
                count: 1,
                ..saved
            });
        }
        self.panes.join();
        if was_wireframe != self.active_wireframe() {
            self.rebuild_scene();
        }
    }

    /// „Mehrere Ansichten“ ein oder aus: eine Ansicht wird zu vieren, vier werden zu einer.
    pub fn toggle_view_panes(&mut self) {
        if self.panes.panes().len() > 1 {
            self.join_views();
        } else {
            self.split_view_four();
        }
    }

    /// Schwenken oder Zoomen im aktiven Fenster: `f` ändert dessen Kamera, danach folgen mit
    /// „Ansichten synchronisieren“ die anderen Fenster ([`ViewPanes::sync_from_active`]).
    pub fn pan_zoom(&mut self, f: impl FnOnce(&mut OrbitCamera)) {
        let before = *self.camera();
        f(self.camera_mut());
        self.panes.sync_from_active(&before);
    }

    /// „Ansichten synchronisieren“ ein oder aus ([`ViewPanes::synchronized`]). Ansichtszustand.
    pub fn toggle_sync_views(&mut self) {
        self.panes.synchronized = !self.panes.synchronized;
    }

    /// „Ansichten zurücksetzen“ (Spec §5.8): vier Fenster in die Startbelegung, alle
    /// eingepasst ([`ViewPanes::reset`]); mit einem Fenster dessen Startansicht des Dokuments
    /// ([`Self::go_home`]), eingepasst. Ansichtszustand: weder geändert noch im
    /// Rückgängig-Verlauf.
    pub fn reset_views(&mut self) {
        if self.panes.panes().len() == 1 {
            self.go_home();
            self.frame_all();
            return;
        }
        let was_wireframe = self.active_wireframe();
        let frame = self.cube_frame();
        let (min, max) = self.frame_all_bounds();
        self.panes.reset(frame, |c| c.frame_bounds(min, max));
        if was_wireframe != self.active_wireframe() {
            self.rebuild_scene();
        }
    }

    /// Macht das Fenster `i` aktiv. Die geteilte Szene färbt Hover und Auswahl im Drahtkörper an
    /// den Flächenkanten nach dem Stil des aktiven Fensters: Wechselt damit Drahtkörper oder
    /// nicht, wird sie neu gebaut.
    pub fn activate_pane(&mut self, i: usize) {
        if i == self.panes.active_index() {
            return;
        }
        let was_wireframe = self.active_wireframe();
        self.panes.set_active(i);
        if was_wireframe != self.active_wireframe() {
            self.rebuild_scene();
        }
    }

    /// „Start“ im aktiven Fenster: die Startansicht des Dokuments (Ziel, Abstand, Ausrichtung,
    /// Kameraart; bei „Einpassen“ danach alles eingepasst), ohne sie die Werkseinstellung
    /// (Isometrisch im Würfelrahmen, alles eingepasst). Ansichtszustand, kein Rückgängig-Schritt.
    pub fn go_home(&mut self) {
        self.reset_pivot();
        match self.document.named_views().home {
            Some(home) => {
                self.apply_cam_to_active(&home.cam);
                if home.fit {
                    self.frame_all();
                }
            }
            None => {
                let frame = self.cube_frame();
                self.camera_mut().set_iso_view_framed(frame);
                self.frame_all();
            }
        }
    }

    /// Setzt die gespeicherte Kamera `cam` im aktiven Fenster und zieht die Projektion nach.
    pub(crate) fn apply_cam_to_active(&mut self, cam: &planora_feature::ViewCam) {
        let frame = self.cube_frame();
        let pane = self.panes.active_mut();
        pane.apply_view_cam(cam);
        pane.sync_projection(frame);
    }

    /// Standardansicht `face` des Würfels (in seiner Ausrichtung) im aktiven Fenster; der
    /// Drehpunkt fällt auf das Ziel zurück.
    pub fn set_view(&mut self, face: planora_render::ViewFace) {
        self.reset_pivot();
        let frame = self.cube_frame();
        self.camera_mut().set_view_framed(face, frame);
    }

    /// Isometrische Ansicht des Würfels (in seiner Ausrichtung) im aktiven Fenster.
    pub fn set_iso_view(&mut self) {
        self.reset_pivot();
        let frame = self.cube_frame();
        self.camera_mut().set_iso_view_framed(frame);
    }

    /// Ansicht der Würfelregion `region` (in der Ausrichtung des Würfels) im aktiven Fenster; der
    /// Drehpunkt fällt auf das Ziel zurück.
    pub fn set_view_region(&mut self, region: planora_render::CubeRegion) {
        self.reset_pivot();
        let frame = self.cube_frame();
        self.camera_mut().set_view_region_framed(region, frame);
    }

    /// Kamera der Ansicht (TP 8 E2: Zugriff nur über diese Methoden).
    pub fn camera(&self) -> &OrbitCamera {
        &self.panes.active().camera
    }

    /// Schreibender Zugriff auf die Kamera der Ansicht.
    pub fn camera_mut(&mut self) -> &mut OrbitCamera {
        &mut self.panes.active_mut().camera
    }

    pub fn new() -> Self {
        let chord_tolerance = CHORD_TOLERANCE;
        let mut state = Self {
            document: Document::with_options(chord_tolerance),
            bodies: Vec::new(),
            selected_body: None,
            selection: Selection::new(),
            body_anchor: Some(None),
            hover: None,
            tools: SelectionTools::default(),
            tools_changed: false,
            drag_select: None,
            hold_menu: None,
            hold_menu_rest: None,
            drag_right_abort: false,
            panes: ViewPanes::single(OrbitCamera::default()),
            nav_tool: None,
            running: Default::default(),
            command_box: None,
            window_zoom_drag: None,
            orbit_kind: crate::nav_tool::OrbitKind::default(),
            zoom_tool: crate::nav_tool::NavTool::Zoom,
            nav_mark: None,
            scene: Arc::new(SceneData::default()),
            scene_version: 0,
            scene_look: SceneLook::default(),
            scene_body_marks: BodyMarkKey::default(),
            dark: true,
            kernel: AnalyticKernel::default(),
            chord_tolerance,
            message: None,
            info: None,
            info_until: None,
            info_outlives_step: false,
            list_request: None,
            list_grey: Vec::new(),
            name_counters: BTreeMap::new(),
            selected_feature: None,
            timeline_selection: Vec::new(),
            timeline_anchor: None,
            timeline_reveal: None,
            timeline_expanded: std::collections::BTreeSet::new(),
            timeline_group_rename: None,
            selection_set_rename: None,
            named_view_rename: None,
            pending_timeline_group_delete: None,
            timeline_play_toggle: false,
            tree_reveal: None,
            tree_folders: crate::browser::FolderState::default(),
            tree_groups_open: std::collections::BTreeSet::new(),
            tree_ucs_open: std::collections::BTreeSet::new(),
            browser_sketches: Vec::new(),
            marking: None,
            marking_sketch_tool: None,
            browser_group: None,
            origin_hover: None,
            sketch_session: None,
            sketch_draft: None,
            sketch_history: None,
            saved_camera: None,
            sketch_fit: None,
            fit_pending: false,
            sketch_request: None,
            profile_cache: ProfileCache::default(),
            finished_cache: Default::default(),
            thread_cache: Default::default(),
            measure_profiles: Default::default(),
            measure_bodies: Default::default(),
            bodies_revision: 0,
            sketch_show_grid: true,
            sketch_snap_grid: true,
            sketch_grid_changed: false,
            sketch_display_menu_open: false,
            triad_planes: true,
            triad_handles: true,
            triad_view_changed: false,
            object_visibility: Default::default(),
            object_visibility_changed: false,
            profile_pick: None,
            model_pick: None,
            pending_delete: None,
            rename_draft: None,
            rename_copy: None,
            group_rename_draft: None,
            pending_delete_drawing: None,
            rename_drawing_draft: None,
            edit_request: None,
            plugin_edit_requests: Vec::new(),
            edit_marker: None,
            edit_left: false,
            edit_before: None,
            background_on: false,
            background: None,
            marked_edges: Vec::new(),
            plugin_highlight: Vec::new(),
            body_clipboard: Vec::new(),
            plugin_owners: BTreeMap::new(),
            plugin_body_folders_closed: BTreeSet::new(),
            edge_picking: false,
            chain_marking: true,
            plane_pick: None,
            move_dialog: None,
            move_request: false,
            align_dialog: None,
            align_request: false,
            scale_dialog: None,
            scale_request: false,
            move_memory: crate::move_dialog::MoveMemory::default(),
            move_preview: None,
            construct_editing: None,
            snap_pick: None,
            snap_cache: Default::default(),
            extrude_view_pick: false,
            extrude_grip: None,
            revolve_grip: None,
            hole_grip: None,
            taper_grip: None,
            pattern_grip: None,
            hole_pick: None,
            face_click: None,
            hole_last: Default::default(),
            thread_library: Default::default(),
            thread_problems: Vec::new(),
            thread_memory: Default::default(),
            offset_type_memory: Default::default(),
            thread_folder: None,
            ucs_grip: None,
            extrude_preview: None,
            press_pull_picked: false,
            press_pull_profile: None,
            press_pull_hover: None,
            browser_select: None,
            measure_pick: None,
            measure_view: None,
            material_drag: None,
            material_drop: None,
            material_request: false,
            material_removal: None,
            read_only_view: false,
            body_pick_face: None,
            appearance_drag: None,
            appearance_drop: None,
            appearance_request: false,
            appearance_removal: None,
            properties_request: None,
            mass_cache: crate::mass_cache::MassCache::default(),
            com_view: std::collections::BTreeMap::new(),
            com_version: 0,
            title_material_cache: RefCell::new(None),
            section_live: None,
            section_frames: Default::default(),
            section_cache: Default::default(),
            zebra_preview: None,
            curvature_preview: None,
            min_radius_preview: None,
            draft_preview: None,
            access_preview: None,
            direction_cache: Default::default(),
            set_missing_cache: Default::default(),
            min_radius_cache: Default::default(),
            iso_preview: None,
            comb_preview: None,
            iso_cache: Default::default(),
            sharp_edges: Default::default(),
            sharp_edge_cache: Default::default(),
            analysis: None,
            analysis_geometry_version: 0,
            analysis_look_version: 0,
            zebra_memo: Default::default(),
            shape_memo: Default::default(),
            shape_world: None,
            shape_world_key: None,
            missing_memo: Default::default(),
            selected_analysis: None,
            com_pick: None,
            interference_pick: None,
            boundary_pick: None,
            boundary_view: None,
            seed_pick: None,
            interference_view: None,
            com_edit_request: None,
            section_edit_request: None,
            zebra_pick: None,
            zebra_edit_request: None,
            curvature_pick: None,
            curvature_edit_request: None,
            draft_pick: None,
            pull_pick: None,
            draft_edit_request: None,
            access_pick: None,
            access_edit_request: None,
            min_radius_pick: None,
            min_radius_edit_request: None,
            iso_pick: None,
            iso_edit_request: None,
            comb_pick: None,
            comb_edit_request: None,
            analysis_rename_draft: None,
            pending_pick: None,
            calibrate: None,
            undo_label_hint: None,
            step_cuts: Vec::new(),
            plugin_nodes: Vec::new(),
            plugin_data_request: None,
            plugin_tree_events: Vec::new(),
            plugin_body_commands: Vec::new(),
            plugin_body_requests: Vec::new(),
            plugin_tree_open: std::collections::BTreeSet::new(),
            plugin_tree_closed: std::collections::BTreeSet::new(),
            plugin_message: None,
            texts_due: false,
            insert_dialog_open: false,
            dialog_open: false,
            insert_preview: None,
            insert_grips: None,
            canvas_preview: None,
            canvas_textures: crate::canvas::TextureCache::default(),
            canvas_hover: None,
            canvas_ui: crate::canvas::tool::CanvasUi::default(),
            drag_move: None,
            mesh_reports: BTreeMap::new(),
            display_triangles: crate::mesh_body::DISPLAY_TRIANGLES,
            drawing_ui: crate::drawing_state::DrawingUi::default(),
            dimension_ui: crate::dimension_state::DimensionUi::default(),
            dimension_tool: crate::dimension_tool::DimensionTool::default(),
            balloon_tool: crate::balloon_tool::BalloonTool::default(),
            sheet_tool: crate::sheet_tool::SheetTool::default(),
            section_tool: crate::section_tool::SectionTool::default(),
            dimension_dialog: None,
            sheet_dialog: None,
            surface_dialog: None,
            curvature_dialog: None,
            lost_dialog: None,
            sketch_dxf_dialog: None,
            dialog_marks: Vec::new(),
            tool_marks: ToolMarks::default(),
            pending_delete_dimension: None,
            document_name: tr!("state-unnamed"),
            instance: NEXT_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            fonts: None,
            text_memory: Default::default(),
        };
        // Verbund-Körper baut die Oberfläche im Hintergrund ([`crate::compound_build`]).
        state.document.set_defer_compound_builds(true);
        state.rebuild_scene();
        state
    }

    /// Teilt die gemerkten Werte des Werkzeugs „Text“ mit `share` (dem Speicher des
    /// Arbeitsbereichs, Spec C4: für den Programmlauf, über alle Tabs); eine offene Sitzung
    /// bekommt ihn auch.
    pub fn share_text_memory(&mut self, share: &crate::sketch_text::TextMemoryShare) {
        self.text_memory = share.clone();
        if let Some(se) = self.sketch_session.as_mut() {
            se.text_memory = share.clone();
        }
    }

    /// Teilt die zuletzt benutzten Werte des Fensters „Bohrung“ mit `share`, dem Speicher des
    /// Arbeitsbereichs.
    pub fn share_hole_memory(&mut self, share: &crate::hole_dialog::HoleMemory) {
        self.hole_last = share.clone();
    }

    /// Teilt gemerkte Größe und Ort der eigenen Gewinde mit `share`, dem Speicher des
    /// Arbeitsbereichs.
    pub fn share_thread_memory(&mut self, share: &crate::thread_choice::ThreadMemory) {
        self.thread_memory = share.clone();
    }

    /// Der Speicher der gemerkten Werte des Werkzeugs „Text“.
    pub fn text_memory_share(&self) -> &crate::sketch_text::TextMemoryShare {
        &self.text_memory
    }

    /// Die Schriftliste; `None`, solange die Schriftordner noch durchsucht werden (Spec G4).
    pub fn fonts(&self) -> Option<&Arc<planora_text::FontLibrary>> {
        self.fonts.as_ref()
    }

    /// Gibt dem Zustand die Schriftliste (einmal, sobald sie da ist).
    pub(crate) fn set_fonts(&mut self, fonts: Arc<planora_text::FontLibrary>) {
        self.fonts = Some(fonts);
    }

    /// Setzt alle Texte des Dokuments mit der Schriftliste neu (Spec G4: nach dem Laden und nach
    /// jedem Zurückladen). `true`, wenn sich die Form geändert hat; dann ist das Dokument neu
    /// berechnet und die Körper sind neu aufgebaut, ohne die Ansicht neu einzupassen. Ohne Liste
    /// geschieht nichts. Ob das ein Schritt wird, entscheidet der Aufrufer (nie: siehe
    /// [`crate::workspace::DocTab`]).
    pub(crate) fn reshape_texts(&mut self) -> bool {
        let Some(lib) = self.fonts.clone() else {
            return false;
        };
        let changed = self
            .document
            .reshape_texts(&crate::fonts_library::Guarded(&lib));
        if changed {
            self.refresh_with(None, false);
        }
        changed
    }

    /// Farben der 3D-Szene im aktuellen Thema (Raster, Achsen, Auswahl aus dem Graphit-Theme).
    pub fn palette(&self) -> Palette {
        crate::viewport::render_palette(self.dark)
    }

    /// Palette der Szene: im Skizzen-Modus gedämpft.
    pub(crate) fn scene_palette(&self) -> Palette {
        if self.sketch_session.is_some() {
            self.palette().dimmed()
        } else {
            self.palette()
        }
    }

    /// Kopie des Tabs, auf der ein Befehl im Voraus rechnet ([`crate::background`]).
    pub(crate) fn rehearsal(&self) -> Rehearsal {
        Rehearsal {
            document: self.document.clone(),
            name_counters: self.name_counters.clone(),
            edit_marker: self.edit_marker,
            edit_before: self.edit_before.clone(),
            chord_tolerance: self.chord_tolerance,
            bodies: self.bodies.clone(),
        }
    }

    /// Baut Körperliste, Netze, Maße und Szene aus den sichtbaren Körpern des Dokuments neu
    /// auf. Auswahl, Hervorhebung und gewählter Körper bleiben, solange ihr Körper sichtbar ist
    /// (Indizes werden auf die neue Liste abgebildet); sonst werden sie gelöscht. Die Ansicht
    /// wird nur neu eingepasst, wenn sich die Zahl der Körper geändert hat.
    pub fn refresh(&mut self) {
        self.refresh_following(None);
    }

    /// Wie [`AppState::refresh`]; Verweise auf den Körper `follow.0` gehen auf `follow.1` über
    /// (z. B. auf das Ergebnis eines neuen Verschiebens).
    fn refresh_following(&mut self, follow: Option<(BodyRef, BodyRef)>) {
        self.refresh_with(follow, true);
    }

    /// Wie [`AppState::refresh_following`]; mit `fit == false` wird die Ansicht nie neu
    /// eingepasst (Rückgängig/Wiederholen, Spec §3).
    /// Nach einem Vorbau von Verbund-Körpern ([`crate::compound_build`]): Körper neu, ohne die
    /// Ansicht einzupassen.
    pub(crate) fn refresh_after_build(&mut self) {
        self.refresh_with(None, false);
    }

    pub(crate) fn refresh_with(&mut self, follow: Option<(BodyRef, BodyRef)>, fit: bool) {
        let old: Vec<BodyRef> = self.bodies.iter().map(|b| b.source).collect();
        // Geometrie der markierten Kanten vor der Neuberechnung: Ändert sich der Körper, können
        // Kanten-Ids umnummeriert sein; eine Markierung darf dann nicht still auf eine andere
        // Kante zeigen.
        let mark_keys: Vec<Option<[u64; EDGE_KEY_LEN]>> = self
            .marked_edges
            .iter()
            .map(|m| {
                self.bodies
                    .get(m.body)
                    .and_then(|b| edge_key(&b.solid, m.edge))
            })
            .collect();
        let count_before = self.bodies.len();
        let mut bodies = Vec::new();
        let mut failed = Vec::new();
        for v in self.document.visible_bodies() {
            let name = self
                .document
                .body_display_name(v.body)
                .unwrap_or_else(|| v.name.clone());
            let kind = body_kind(&self.document, v.body);
            // Derselbe Körper wie vorher: Netz, Masse und Auswahlhilfen weiter nutzen (M-B10).
            let before = self.bodies.iter().find(|b| {
                b.source == v.body
                    && b.kind != BodyKind::Mesh
                    && b.mesh_tolerance == self.chord_tolerance
                    && crate::same_solid::same_solid(&b.solid, v.solid)
            });
            let make = || match before {
                Some(b) => {
                    let mut body = Body {
                        name: name.clone(),
                        kind,
                        ..b.clone()
                    };
                    if !v.solid.same_ids(&b.solid) {
                        body.solid = Arc::new(v.solid.clone());
                        crate::same_solid::adopt_ids(&mut body.mesh, v.solid);
                    }
                    Ok(body)
                }
                None => self.make_body(kind, name.clone(), v.body, v.solid.clone()),
            };
            match crate::background::body(&self.document, v.body, make) {
                Ok(b) => bodies.push(b),
                Err(e) => failed.push(tr!("tree-status-line", name = &name, error = e)),
            }
        }
        for v in self.document.visible_meshes() {
            // Dasselbe Netz in derselben Lage: der Körper von vorher, sonst der aus dem
            // Hintergrund. Ein großes Netz neu zu bauen dauert Sekunden.
            let origin = crate::mesh_body::MeshOrigin::new(&v, self.display_triangles);
            let same = |b: &&Body| {
                b.source == v.body && b.mesh_origin.as_ref().is_some_and(|o| o.same(&origin))
            };
            let before = self.bodies.iter().find(same).cloned();
            let ready = before.or_else(|| crate::background::mesh_body(v.body, &origin));
            let body = match ready {
                Some(body) => Body {
                    name: v.name.clone(),
                    ..body
                },
                None => {
                    let report = *self
                        .mesh_reports
                        .entry(v.mesh_id)
                        .or_insert_with(|| check_mesh(v.mesh));
                    let body = crate::mesh_body::make_body(v.name.clone(), v.body, origin, report);
                    crate::background::keep_mesh_body(&body);
                    body
                }
            };
            if let Some(report) = body.mesh_report {
                self.mesh_reports.insert(v.mesh_id, report);
            }
            bodies.push(body);
        }
        self.mesh_reports
            .retain(|id, _| self.document.mesh(*id).is_some());
        // Unveränderte Körper (gleiche Quelle, gleicher Stempel) behalten ihre Auswahlhilfen, mit
        // denselben Kennungen auch den geteilten exakten Körper: Zwischenspeicher, die an seiner
        // Identität hängen, gelten weiter.
        let kept: std::collections::HashMap<BodyRef, (u64, &Body)> = self
            .bodies
            .iter()
            .map(|b| (b.source, (b.stamp, b)))
            .collect();
        for b in &mut bodies {
            if let Some(&(stamp, old)) = kept.get(&b.source)
                && stamp == b.stamp
            {
                if b.solid.same_ids(&old.solid) {
                    b.solid = Arc::clone(&old.solid);
                }
                b.pick_index = Arc::clone(&old.pick_index);
                b.edge_boxes = Arc::clone(&old.edge_boxes);
            }
        }
        drop(kept);
        let before = std::mem::replace(&mut self.bodies, bodies);
        self.bodies_revision += 1;
        self.forget_gone_timeline_ids();
        let new: Vec<BodyRef> = self.bodies.iter().map(|b| b.source).collect();
        let map = |i: usize| -> Option<usize> {
            let mut r = *old.get(i)?;
            if let Some((from, to)) = follow
                && r == from
            {
                r = to;
            }
            new.iter().position(|n| *n == r)
        };
        self.selected_body = self.selected_body.and_then(map);
        self.body_anchor = self.body_anchor.map(|a| a.and_then(map));
        // Elemente, die es nicht mehr gibt, fallen aus der Auswahl (TP 8, Spec §5.1).
        let picks: Vec<Pick> = self
            .selection
            .items()
            .iter()
            .filter_map(|&p| self.remap_pick(p, &before, map))
            .collect();
        self.selection.apply(&picks, SelectMode::Replace);
        self.hover = self.hover.and_then(|p| self.remap_pick(p, &before, map));
        // Markierungen bleiben nur, wenn jede Kante im selben Körper mit derselben Geometrie
        // wieder da ist; sonst ändert sich der Körper und die Markierung entfällt ganz.
        let marks: Option<Vec<EdgeRef>> = self
            .marked_edges
            .iter()
            .zip(&mark_keys)
            .map(
                |(m, key)| match self.remap_pick(Pick::Edge(*m), &before, map) {
                    Some(Pick::Edge(x)) => (edge_key(&self.bodies[x.body].solid, x.edge) == *key
                        && key.is_some())
                    .then_some(x),
                    _ => None,
                },
            )
            .collect();
        self.marked_edges = marks.unwrap_or_default();
        if !failed.is_empty() {
            self.message = Some(failed.join("; "));
        }
        self.rebuild_scene();
        crate::background::threads(&self.document, &self.thread_cache);
        if fit && self.bodies.len() != count_before {
            self.frame_all();
        }
    }

    /// Bildet eine Auswahl in den Körpern `before` auf die jetzigen ab. Fläche und Kante werden
    /// im neuberechneten Körper wiedergesucht ([`crate::measure_topo`]); sind sie dort nicht
    /// eindeutig zu finden, entfallen sie. Ihre alte Nummer kann dort etwas anderes sein.
    fn remap_pick(
        &self,
        pick: Pick,
        before: &[Body],
        map: impl Fn(usize) -> Option<usize>,
    ) -> Option<Pick> {
        let solids = |old: usize| -> Option<(usize, &Arc<Solid>, &Arc<Solid>)> {
            let new = map(old)?;
            Some((new, &before.get(old)?.solid, &self.bodies.get(new)?.solid))
        };
        match pick {
            Pick::Face(FaceRef { body, face }) => {
                let (body, was, now) = solids(body)?;
                // Ein Netz-Körper hat eine einzige Fläche ohne Kernel-Gegenstück.
                let face = if self.bodies[body].kind == BodyKind::Mesh {
                    face
                } else if Arc::ptr_eq(was, now) {
                    now.faces.contains(face).then_some(face)?
                } else {
                    refind_face(was, face, now)?
                };
                Some(Pick::Face(FaceRef { body, face }))
            }
            Pick::Edge(EdgeRef { body, edge }) => {
                let (body, was, now) = solids(body)?;
                let edge = if Arc::ptr_eq(was, now) {
                    now.edges.contains(edge).then_some(edge)?
                } else {
                    refind_edge(was, edge, now)?
                };
                Some(Pick::Edge(EdgeRef { body, edge }))
            }
            Pick::Vertex { body, edge, end } => {
                let (body, was, now) = solids(body)?;
                let (edge, end) = if Arc::ptr_eq(was, now) {
                    now.edges.contains(edge).then_some((edge, end))?
                } else {
                    refind_edge_end(was, (edge, end), now)?
                };
                Some(Pick::Vertex { body, edge, end })
            }
            // Eine Ebene hängt an keinem Körper; sie bleibt, solange sie gezeichnet wird.
            Pick::Plane(id) => self.plane_rect(id).map(|_| pick),
            // Ebenso eine Konstruktionsachse.
            Pick::Axis(id) => self.axis_segment(id).map(|_| pick),
            // Ein Konstruktionspunkt bleibt, solange er berechnet ist.
            Pick::Point(id) => self.document.point_pos(id).map(|_| pick),
            // Ein BKS und seine Kinder bleiben, solange es berechnet ist.
            Pick::Ucs(id) | Pick::UcsPart(id, _) => self.document.ucs_frame(id).map(|_| pick),
            // Eine Skizzenkurve oder ein Skizzenpunkt bleibt, solange es sie gibt.
            Pick::SketchCurve { sketch, curve } => self
                .document
                .sketch_of(sketch)
                .and_then(|sk| sk.curve(curve))
                .map(|_| pick),
            Pick::SketchPoint { sketch, point } => self
                .document
                .sketch_of(sketch)
                .and_then(|sk| sk.point_xyz(point).ok())
                .map(|_| pick),
            // Ein ganzer Körper folgt seinem Index.
            Pick::Body(b) => map(b).map(Pick::Body),
            // Eine Grundebene gibt es immer.
            Pick::OriginPlane(_) => Some(pick),
            // Eine Leinwand bleibt, solange es ihr Feature gibt.
            Pick::Canvas(id) => self.document.feature(id).map(|_| pick),
        }
    }

    /// Ist der Körper `j` (Index in `bodies`) gerade ausgeblendet (selbst, über den Ordner oder
    /// über die Isolierung)? Ein isolierter Körper ist sichtbar, auch wenn sein Auge oder der
    /// Ordner aus ist (TP 8 E3). Unbekannte nicht.
    pub fn is_body_hidden(&self, j: usize) -> bool {
        self.body_hidden_with(j, true)
    }

    /// Wie [`AppState::is_body_hidden`]; `folder`: zählt der Ordner „Körper“ mit?
    fn body_hidden_with(&self, j: usize, folder: bool) -> bool {
        self.body_key_of(j)
            .is_some_and(|k| self.key_hidden(&k, folder))
    }

    /// Ist der Körper `r` in der Ansicht eingeblendet (Augen, Ordner und Isolierung)? Für
    /// Modellbefehle wie die Vorgabe der beteiligten Körper und den Vorschlag der Operation;
    /// Zeichnungen, Stückliste, Export und Vorschaubilder lesen dagegen
    /// [`planora_feature::Document::body_shown`] ohne Isolierung.
    pub fn body_ref_shown(&self, r: BodyRef) -> bool {
        !self.key_hidden(&self.document.body_key(r), true)
    }

    /// Ist der Körper mit dem Schlüssel `k` ausgeblendet? `folder`: zählt der Ordner „Körper“ mit?
    fn key_hidden(&self, k: &planora_drawing::BodyKey, folder: bool) -> bool {
        body_key_hidden(&self.document, k, folder)
    }

    /// Ersetzt die Vorschau des Fensters „Extrudieren“ den Körper `j` (beteiligter Körper bzw.
    /// altes Ergebnis beim Bearbeiten)? Nur solange sie gültig ist. Das gilt allein fürs
    /// Zeichnen der Szene ([`AppState::rebuild_scene`]); Wählen, Fangen, Messen und der Baum
    /// sehen den echten Körper weiter.
    fn preview_hides(&self, j: usize) -> bool {
        self.extrude_preview
            .as_ref()
            .zip(self.bodies.get(j))
            .is_some_and(|(p, b)| p.hides(b.source))
    }

    /// Zeigt das Auge des Körpers `j` „aus“ (ohne den Ordner)? Während einer Isolierung der
    /// wirksame Stand wie in Fusion: aus in der Schicht, an beim isolierten Körper.
    pub fn own_body_hidden(&self, j: usize) -> bool {
        self.body_hidden_with(j, false)
    }

    /// Blendet den Körper `j` aus oder ein (Auge im Feature-Baum). Das Modell bleibt: Ein
    /// ausgeblendeter Körper wird nicht gezeichnet und nicht gewählt; Auswahl und Hervorhebung auf
    /// ihm entfallen. Ein unbekannter Index ändert nichts.
    pub fn set_body_hidden(&mut self, j: usize, hidden: bool) {
        let Some(b) = self.bodies.get(j) else {
            return;
        };
        let key = self.document.body_key(b.source);
        let mut v = self.document.visibility().clone();
        // Während einer Isolierung: Ein Körper der Schicht verlässt sie, ein isolierter Körper
        // verlässt die Isolierung (mit dem letzten endet sie, `pruned_visibility`).
        if let Some(iso) = &mut v.isolation {
            iso.hidden_bodies.remove(&key);
            if hidden {
                iso.isolated.remove(&key);
            }
        }
        if hidden {
            v.bodies.insert(key);
        } else {
            v.bodies.remove(&key);
        }
        self.apply_visibility(v);
    }

    /// Ist die Skizze oder Konstruktionsebene `id` gerade ausgeblendet (selbst oder über den
    /// Ordner)?
    pub fn is_feature_hidden(&self, id: FeatureId) -> bool {
        let v = self.document.visibility();
        // Je Bild für jede Skizze gerufen: das Feature nur einmal suchen, die Gruppen aus dem
        // Zwischenspeicher des Dokuments (Skizzen 12, Task 12).
        let (folder, sketch) = match self.document.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Sketch(_)) => (v.folders.sketches, true),
            Some(
                FeatureKind::Plane(_)
                | FeatureKind::Axis(_)
                | FeatureKind::Point(_)
                | FeatureKind::Ucs(_),
            ) => (v.folders.planes, false),
            Some(FeatureKind::Canvas(_)) => (v.folders.canvases, false),
            // Kopie einer Ebene, einer Achse oder eines Punkts (TP 12).
            None if id.copy_number().is_some() => (v.folders.planes, false),
            _ => (false, false),
        };
        // Skizzen 11b: eine Skizze in einer ausgeblendeten Gruppe (ihr eigenes Auge bleibt).
        folder
            || v.features.contains(&id)
            || self.layer_hides_feature(id)
            || (sketch && self.document.sketch_hidden_by_group(id))
    }

    /// Die im Ordner „Skizzen“ gewählten Skizzen (Skizzen 11b): die Strg-Klick-Wahl, solange
    /// `selected_feature` darin steht, sonst die gewählte Skizze allein; nur vorhandene Skizzen.
    pub fn browser_sketch_selection(&self) -> Vec<FeatureId> {
        let is_sketch = |id: &FeatureId| {
            self.document
                .feature(*id)
                .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))
        };
        let Some(sel) = self.selected_feature.filter(is_sketch) else {
            return Vec::new();
        };
        if self.browser_sketches.contains(&sel) {
            self.browser_sketches
                .iter()
                .copied()
                .filter(is_sketch)
                .collect()
        } else {
            vec![sel]
        }
    }

    /// Die im Ordner „Skizzen“ gewählte Gruppe (Skizzen 11b): nur, solange nichts anderes gewählt
    /// ist (Feature, Körper, Auswahl in der Ansicht, Zeichnung, Grundebene) und es sie gibt.
    pub fn selected_sketch_group(&self) -> Option<planora_feature::SketchGroupId> {
        self.browser_group.filter(|g| {
            self.selected_feature.is_none()
                && self.selected_body.is_none()
                && self.selection.is_empty()
                && self.drawing_ui.selected_drawing.is_none()
                && self.document.sketch_groups().group(*g).is_some()
        })
    }

    /// Gelöschte Schritte fallen aus der Zeitleistenwahl und den einmaligen Rollwünschen heraus
    /// (auch nach Rückgängig, das ebenfalls `refresh` aufruft).
    fn forget_gone_timeline_ids(&mut self) {
        let doc = &self.document;
        let there = |id: &FeatureId| doc.feature(*id).is_some();
        self.timeline_selection.retain(there);
        self.timeline_anchor = self.timeline_anchor.filter(there);
        self.timeline_reveal = self.timeline_reveal.filter(there);
        self.tree_reveal = self.tree_reveal.filter(there);
        // Gruppen, die es nicht mehr gibt (aufgelöst, Rückgängig), verlieren Klappzustand und
        // Umbenennen.
        let groups = self.document.timeline_groups();
        self.timeline_expanded
            .retain(|g| groups.group(*g).is_some());
        if self
            .pending_timeline_group_delete
            .is_some_and(|g| groups.group(g).is_none())
        {
            self.pending_timeline_group_delete = None;
        }
        if self
            .timeline_group_rename
            .as_ref()
            .is_some_and(|(g, _)| groups.group(*g).is_none())
        {
            self.timeline_group_rename = None;
        }
        // Ein Auswahlsatz, den es nicht mehr gibt (Rückgängig), verliert sein Umbenennen.
        if self
            .selection_set_rename
            .as_ref()
            .is_some_and(|(id, _)| self.document.selection_sets().get(*id).is_none())
        {
            self.selection_set_rename = None;
        }
        // Ebenso eine benannte Ansicht.
        if self
            .named_view_rename
            .as_ref()
            .is_some_and(|(id, _)| self.document.named_views().get(*id).is_none())
        {
            self.named_view_rename = None;
        }
        self.open_marker_group();
    }

    /// Fenster und Wahl einer Skizzengruppe, die es nicht mehr gibt, entfallen (Skizzen 11b).
    fn forget_gone_groups(&mut self) {
        let groups = self.document.sketch_groups();
        if self
            .group_rename_draft
            .as_ref()
            .is_some_and(|(g, _)| groups.group(*g).is_none())
        {
            self.group_rename_draft = None;
        }
        if self
            .browser_group
            .is_some_and(|g| groups.group(g).is_none())
        {
            self.browser_group = None;
        }
    }

    /// Die Schritte, die neben Körpern in der Auswahl stehen: Konstruktionsobjekte, Leinwände und
    /// die im Baum gewählten Skizzen.
    pub fn selected_steps(&self) -> Vec<FeatureId> {
        let step = |p: &Pick| match *p {
            Pick::Plane(id)
            | Pick::Axis(id)
            | Pick::Point(id)
            | Pick::Ucs(id)
            | Pick::Canvas(id) => Some(id),
            _ => None,
        };
        let mut out: Vec<FeatureId> = self.selection.items().iter().filter_map(step).collect();
        out.extend(self.browser_sketch_selection());
        out
    }

    /// Strg-Klick im Baum, wenn Körper, Skizzen und Konstruktionsobjekte zusammen gewählt sind
    /// oder werden (4832): `pick` (Körper, Konstruktionsobjekt) oder die Skizze `sketch` kommt
    /// dazu oder geht heraus.
    pub fn toggle_browser_mixed(&mut self, pick: Option<Pick>, sketch: Option<FeatureId>) {
        let mut sketches = self.browser_sketch_selection();
        let mut picks = self.body_selection();
        let mut picks: Vec<Pick> = picks.drain(..).map(Pick::Body).collect();
        let steps = self.selection.items().iter().copied();
        picks.extend(steps.filter(|p| pick_body(*p).is_none()));
        // Eine Zeile im Baum wählt nur das Feature, nicht die Ansicht.
        let row = self.selected_feature.and_then(|id| self.construct_pick(id));
        if let Some(p) = row.filter(|p| !picks.contains(p)) {
            picks.push(p);
        }
        fn toggle<T: PartialEq>(list: &mut Vec<T>, x: T) {
            match list.iter().position(|y| *y == x) {
                Some(i) => drop(list.remove(i)),
                None => list.push(x),
            }
        }
        if let Some(p) = pick {
            toggle(&mut picks, p);
        }
        if let Some(id) = sketch {
            toggle(&mut sketches, id);
        }
        self.drawing_ui.selected_drawing = None;
        self.selected_feature = None;
        self.selected_body = None;
        self.set_selection(None);
        self.apply_selection(&picks, SelectMode::Replace);
        self.selected_body = picks.iter().rev().find_map(|p| pick_body(*p));
        self.body_anchor = Some(self.selected_body);
        self.choose_browser_sketches(sketches);
        self.rebuild_scene();
    }

    /// Stellt die im Baum gewählten Skizzen wieder neben die Auswahl der Ansicht.
    fn choose_browser_sketches(&mut self, sketches: Vec<FeatureId>) {
        if let Some(last) = sketches.last() {
            self.selected_feature = Some(*last);
            self.browser_sketches = sketches;
        }
    }

    /// Das Konstruktionsobjekt `id` als Auswahl der Ansicht.
    pub(crate) fn construct_pick(&self, id: FeatureId) -> Option<Pick> {
        match self.construct_kind(id)? {
            ConstructKind::Plane => Some(Pick::Plane(id)),
            ConstructKind::Axis => Some(Pick::Axis(id)),
            ConstructKind::Point => Some(Pick::Point(id)),
            ConstructKind::Ucs => Some(Pick::Ucs(id)),
        }
    }

    /// Strg-Klick auf die Skizzenzeile `id`: nimmt sie in die Wahl auf oder heraus.
    pub fn toggle_browser_sketch(&mut self, id: FeatureId) {
        let mut list = self.browser_sketch_selection();
        if let Some(i) = list.iter().position(|s| *s == id) {
            list.remove(i);
        } else {
            list.push(id);
        }
        self.selected_feature = list.last().copied();
        self.browser_sketches = list;
        self.browser_group = None;
        self.selected_body = None;
        self.drawing_ui.selected_drawing = None;
        self.set_selection(None);
    }

    /// Fusion „Gruppe erstellen“ (Skizzen 11b): die gewählten Skizzen und `row` (die Zeile des
    /// Menüs) kommen in eine neue Gruppe; sie wird aufgeklappt und gewählt. Ein Schritt.
    pub fn create_sketch_group_from_browser(
        &mut self,
        row: Option<FeatureId>,
    ) -> Result<planora_feature::SketchGroupId, String> {
        let mut list = self.browser_sketch_selection();
        if let Some(r) = row
            && !list.contains(&r)
        {
            list.push(r);
        }
        let items: Vec<planora_feature::GroupItem> = list
            .into_iter()
            .map(planora_feature::GroupItem::Sketch)
            .collect();
        match self.document.create_sketch_group(&items) {
            Ok(g) => {
                self.tree_groups_open.insert(g);
                self.message = None;
                Ok(g)
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Fusion „Gruppe auflösen“ (auch „Löschen“ einer Gruppe): der Inhalt geht eine Ebene höher,
    /// keine Skizze wird gelöscht. Ein Schritt.
    pub fn ungroup_sketch_group(
        &mut self,
        id: planora_feature::SketchGroupId,
    ) -> Result<(), String> {
        let hidden = self
            .document
            .sketch_groups()
            .group(id)
            .is_some_and(|g| g.hidden);
        match self.document.ungroup_sketch_group(id) {
            Ok(()) => {
                self.tree_groups_open.remove(&id);
                if self.browser_group == Some(id) {
                    self.browser_group = None;
                }
                if self.group_rename_draft.as_ref().is_some_and(|d| d.0 == id) {
                    self.group_rename_draft = None;
                }
                if hidden {
                    self.sync_visibility();
                }
                Ok(())
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Legt eine Skizze oder Gruppe in die Gruppe `target` (`None`: oben in den Ordner).
    pub fn move_to_sketch_group(
        &mut self,
        item: planora_feature::GroupItem,
        target: Option<planora_feature::SketchGroupId>,
    ) -> Result<(), String> {
        match self.document.move_to_group(item, target) {
            Ok(()) => {
                self.sync_visibility();
                Ok(())
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Benennt die Skizzengruppe `id` um (leere Namen sind ungültig).
    pub fn rename_sketch_group(
        &mut self,
        id: planora_feature::SketchGroupId,
        name: &str,
    ) -> Result<(), String> {
        match self.document.rename_sketch_group(id, name) {
            Ok(()) => Ok(()),
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Auge der Skizzengruppe `id`: blendet alle Skizzen darin aus oder ein (ihr eigenes Auge
    /// bleibt).
    /// Während einer Isolierung verlässt die Gruppe beim Einblenden die Schicht, mit ihren
    /// Untergruppen und Skizzen.
    pub fn set_sketch_group_hidden(&mut self, id: planora_feature::SketchGroupId, hidden: bool) {
        let Some(before) = self.document.sketch_groups().group(id).map(|g| g.hidden) else {
            return;
        };
        let mut v = self.document.visibility().clone();
        if hidden {
            if let Some(iso) = &mut v.isolation {
                iso.hidden_groups.remove(&id);
            }
        } else {
            self.release_group_from_layer(&mut v, id);
        }
        let layer = v != *self.document.visibility();
        if before == hidden && !layer {
            return;
        }
        if layer {
            self.document.set_visibility(v);
        }
        self.document.set_sketch_group_hidden(id, hidden);
        self.sync_visibility();
    }

    /// Zeigt das Auge der Skizze oder Konstruktionsebene `id` „aus“ (eigenes Auge oder
    /// Isolierung, ohne Ordner)?
    pub fn own_feature_hidden(&self, id: FeatureId) -> bool {
        self.document.visibility().features.contains(&id) || self.layer_hides_feature(id)
    }

    /// Blendet die Skizze oder Konstruktionsebene `id` aus oder ein (Auge im Feature-Baum). Eine
    /// ausgeblendete Ebene wird nicht gezeichnet und nicht angeklickt, Auswahl und Hervorhebung
    /// auf ihr entfallen; eine ausgeblendete Skizze wird in 3D nicht gezeichnet. Andere Features
    /// und das Ausblenden der geöffneten Skizze (sie bleibt sichtbar) ändern nichts.
    pub fn set_feature_hidden(&mut self, id: FeatureId, hidden: bool) {
        if !self.can_hide(id) || (hidden && self.open_sketch_id() == Some(id)) {
            return;
        }
        let mut v = self.document.visibility().clone();
        // Während einer Isolierung verlässt das Objekt die Schicht; eine Skizze nimmt ihre
        // Gruppen mit, sonst bliebe sie dahinter verborgen.
        if let Some(iso) = &mut v.isolation {
            iso.hidden_features.remove(&id);
        }
        if !hidden {
            self.release_sketch_parents_from_layer(&mut v, id);
        }
        if hidden {
            v.features.insert(id);
        } else {
            v.features.remove(&id);
        }
        self.apply_visibility(v);
    }

    /// Die Skizze der gewählten Skizzenkurve oder des gewählten Skizzenpunkts in der 3D-Ansicht
    /// (Skizzen 12).
    pub fn picked_sketch(&self) -> Option<FeatureId> {
        match self.primary_pick() {
            Some(Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. }) => {
                Some(sketch)
            }
            _ => None,
        }
    }

    /// „Skizze bearbeiten“ im Rechtsklickmenü auf Skizzengeometrie: öffnet die Skizze der
    /// Auswahl wie ein Doppelklick im Baum. Ohne gewählte Skizzengeometrie nichts.
    pub fn edit_picked_sketch(&mut self) {
        if let Some(id) = self.picked_sketch() {
            crate::browser::edit(self, id);
        }
    }

    /// „Ausblenden“ im Rechtsklickmenü auf Skizzengeometrie: das Auge der Skizze geht aus
    /// (wie im Baum; die Auswahl entfällt dabei). Ohne gewählte Skizzengeometrie nichts.
    pub fn hide_picked_sketch(&mut self) {
        if let Some(id) = self.picked_sketch() {
            self.set_feature_hidden(id, true);
        }
    }

    /// Der Haken „Maße anzeigen“ im Rechtsklickmenü einer Skizze (Baum und 3D-Ansicht, Skizzen 12):
    /// `Some(an)` für eine fertige Skizze, `None` bei der gerade geöffneten (dort gilt der Haken
    /// im Skizzenfeld) und bei einer Kennung ohne Skizze.
    pub fn sketch_dimension_menu(&self, id: FeatureId) -> Option<bool> {
        self.document.sketch_of(id)?;
        (self.open_sketch_id() != Some(id))
            .then(|| self.document.sketch_display(id).dimensions_finished)
    }

    /// Schaltet „Maße anzeigen“ der fertigen Skizze `id` um (ein Schritt, Beschriftung
    /// „Skizzenanzeige ändern“). Bei der geöffneten Skizze und ohne Skizze geschieht nichts.
    pub fn toggle_finished_dimensions(&mut self, id: FeatureId) {
        let Some(on) = self.sketch_dimension_menu(id) else {
            return;
        };
        let mut d = self.document.sketch_display(id);
        d.dimensions_finished = !on;
        self.document.set_sketch_display(id, d);
    }

    /// Die Skizze für den belegbaren Befehl „Maße anzeigen“ der fertigen Skizze: die gewählte
    /// Skizzengeometrie in der 3D-Ansicht, sonst die im Baum gewählte Skizze.
    pub fn sketch_for_dimension_menu(&self) -> Option<FeatureId> {
        self.picked_sketch().or_else(|| {
            let id = self.selected_feature?;
            self.document.sketch_of(id).map(|_| id)
        })
    }

    /// Ist die Grundebene `p` eingeblendet (Auge im Ordner „Ursprung“, nicht durch eine
    /// Isolierung ausgeblendet)?
    pub fn is_origin_plane_shown(&self, p: StandardPlane) -> bool {
        self.document.visibility().origin_shown(p) && !self.layer_hides_origin(p)
    }

    /// Steht das Auge des Kinds `part` des Benutzerkoordinatensystems `id` auf „an“ (Vorgabe:
    /// aus)? Zu sehen ist es nur, solange auch das BKS zu sehen ist.
    pub fn is_ucs_part_shown(&self, id: FeatureId, part: UcsPart) -> bool {
        let v = self.document.visibility();
        if id == crate::ucs_part::ORIGIN {
            let at = planora_feature::origin_part_index(part);
            return at.is_some_and(|i| v.origin_parts[i] && !self.layer_hides_origin_part(i));
        }
        v.ucs_parts.contains(&(id, part))
    }

    /// Schaltet das Auge des Kinds `part` des Benutzerkoordinatensystems `id`; andere Features
    /// ändern nichts.
    pub fn set_ucs_part_shown(&mut self, id: FeatureId, part: UcsPart, shown: bool) {
        if id == crate::ucs_part::ORIGIN {
            // Verlässt wie eine Grundebene die Schicht einer Isolierung.
            if let Some(i) = planora_feature::origin_part_index(part) {
                let mut v = self.document.visibility().clone();
                if let Some(iso) = &mut v.isolation {
                    iso.hidden_origin_parts[i] = false;
                }
                v.origin_parts[i] = shown;
                self.apply_visibility(v);
            }
            return;
        }
        let ucs = self.document.feature(id).map(|f| &f.kind);
        if !matches!(ucs, Some(FeatureKind::Ucs(_))) {
            return;
        }
        let mut v = self.document.visibility().clone();
        if shown {
            v.ucs_parts.insert((id, part));
        } else {
            v.ucs_parts.remove(&(id, part));
        }
        self.apply_visibility(v);
    }

    /// Wählt das Kind `part` des Benutzerkoordinatensystems `id` (Klick im Baum), auch wenn es
    /// ausgeblendet ist. Alles andere ist danach nicht mehr gewählt.
    pub fn select_ucs_part(&mut self, id: FeatureId, part: UcsPart) {
        self.set_selection(Some(Pick::UcsPart(id, part)));
        self.selected_feature = None;
        self.selected_body = None;
        self.body_anchor = Some(None);
        self.drawing_ui.selected_drawing = None;
    }

    /// Blendet die Grundebene `p` in der 3D-Ansicht ein oder aus (verlässt dabei die Schicht
    /// einer Isolierung).
    pub fn set_origin_plane_shown(&mut self, p: StandardPlane, shown: bool) {
        let mut v = self.document.visibility().clone();
        if let Some(iso) = &mut v.isolation {
            iso.hidden_origin[crate::isolate::origin_index(p)] = false;
        }
        v.set_origin_shown(p, shown);
        self.apply_visibility(v);
    }

    /// Zeigt das Auge des Ordners `f` „aus“? „Ursprung“: nichts darin ist eingeblendet;
    /// „Zeichnungen“ hat kein Auge.
    pub fn is_folder_hidden(&self, f: crate::browser::Folder) -> bool {
        use crate::browser::Folder;
        let v = self.document.visibility();
        match f {
            // Während einer Isolierung der wirksame Stand (Spec §8): aus, wenn die Schicht alles
            // darin ausblendet; der Schalter selbst bleibt.
            Folder::Bodies => v.folders.bodies || self.layer_hides_folder(f),
            Folder::Sketches => v.folders.sketches || self.layer_hides_folder(f),
            Folder::Construction => v.folders.planes || self.layer_hides_folder(f),
            Folder::Canvases => v.folders.canvases || self.layer_hides_folder(f),
            Folder::Analysis => {
                let list = &self.document.materials().analyses;
                !list.is_empty() && list.iter().all(|a| !a.visible)
            }
            Folder::Origin => {
                [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ]
                    .into_iter()
                    .all(|p| !self.is_origin_plane_shown(p))
                    && UcsPart::ALL
                        .into_iter()
                        .all(|p| !self.is_ucs_part_shown(crate::ucs_part::ORIGIN, p))
            }
            Folder::Drawings | Folder::SelectionSets | Folder::NamedViews => false,
        }
    }

    /// Auge am Ordner `f`. Körper, Skizzen und Konstruktion: Alles darin geht aus oder an, die
    /// Augen der Zeilen bleiben stehen (wie in Fusion). „Ursprung“: Ist etwas darin an, geht
    /// alles aus, sonst alles an (Punkt, Achsen und Ebenen).
    pub fn toggle_folder_hidden(&mut self, f: crate::browser::Folder) {
        use crate::browser::Folder;
        let mut v = self.document.visibility().clone();
        // Zeigt das Auge „aus“ nur wegen der Isolierung, nimmt der Klick den Inhalt aus der
        // Schicht (wie das Auge einer Zeile); der Schalter des Ordners bleibt.
        if matches!(
            f,
            Folder::Bodies | Folder::Sketches | Folder::Construction | Folder::Canvases
        ) && self.layer_hides_folder(f)
        {
            let own = match f {
                Folder::Bodies => v.folders.bodies,
                Folder::Sketches => v.folders.sketches,
                Folder::Construction => v.folders.planes,
                _ => v.folders.canvases,
            };
            if !own {
                self.release_folder_from_layer(&mut v, f);
                self.apply_visibility(v);
                return;
            }
        }
        match f {
            Folder::Bodies => v.folders.bodies = !v.folders.bodies,
            Folder::Sketches => v.folders.sketches = !v.folders.sketches,
            Folder::Construction => v.folders.planes = !v.folders.planes,
            Folder::Canvases => v.folders.canvases = !v.folders.canvases,
            // Das Auge am Ordner blendet alle Analysen aus (oder, sind alle aus, wieder ein).
            Folder::Analysis => {
                let hide = !self.is_folder_hidden(Folder::Analysis);
                self.document.set_all_analyses_visible(!hide);
                return;
            }
            // Wirksamer Stand (Isolierung); das Auge nimmt die Ebenen aus der Schicht.
            Folder::Origin => {
                let show = self.is_folder_hidden(Folder::Origin);
                v.origin_planes = [show; 3];
                v.origin_parts = [show; 4];
                if let Some(iso) = &mut v.isolation {
                    iso.hidden_origin = [false; 3];
                    iso.hidden_origin_parts = [false; 4];
                }
            }
            Folder::Drawings | Folder::SelectionSets | Folder::NamedViews => return,
        }
        self.apply_visibility(v);
    }

    /// Übernimmt `v` ins Dokument und lässt die Ansicht folgen.
    pub(crate) fn apply_visibility(&mut self, v: planora_feature::Visibility) {
        if v != *self.document.visibility() {
            self.document.set_visibility(v);
            self.sync_visibility();
        }
    }

    /// Nach einer geänderten Sichtbarkeit: Auswahl und Hervorhebung auf Ausgeblendetem entfallen,
    /// die Szene wird neu gebaut.
    fn sync_visibility(&mut self) {
        let hidden = |s: &Self, p: Option<Pick>| match p {
            Some(Pick::Plane(id) | Pick::Axis(id) | Pick::Point(id) | Pick::Ucs(id)) => {
                s.is_feature_hidden(id)
            }
            // Ein Kind fällt mit seinem BKS weg. Sein eigenes Auge lässt es gewählt (wie bei
            // einer Grundebene), so schaltet die Taste V es wieder ein.
            Some(Pick::UcsPart(id, _)) => s.is_feature_hidden(id),
            Some(Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. }) => {
                s.is_feature_hidden(sketch)
            }
            Some(p) => pick_body(p).is_some_and(|j| s.is_body_hidden(j)),
            None => false,
        };
        let shown: Vec<Pick> = self
            .selection
            .items()
            .iter()
            .copied()
            .filter(|p| !hidden(self, Some(*p)))
            .collect();
        self.selection.apply(&shown, SelectMode::Replace);
        let part_off = |s: &Self| matches!(s.hover, Some(Pick::UcsPart(id, part)) if !s.is_ucs_part_shown(id, part));
        if hidden(self, self.hover) || part_off(self) {
            self.hover = None;
        }
        if self.selected_body.is_some_and(|j| self.is_body_hidden(j)) {
            self.selected_body = None;
        }
        let marks = std::mem::take(&mut self.marked_edges);
        self.marked_edges = marks
            .into_iter()
            .filter(|e| !self.is_body_hidden(e.body))
            .collect();
        self.rebuild_scene();
    }

    /// Wählt die Grundebene `p` (Klick in der Ansicht oder im Ordner „Ursprung“). Alles andere ist
    /// danach nicht mehr gewählt.
    pub fn select_origin_plane(&mut self, p: StandardPlane) {
        self.select_origin_plane_with(p, SelectMode::Replace);
    }

    /// Wie [`Self::select_origin_plane`], aber Strg schaltet um und Umschalt fügt hinzu.
    pub fn select_origin_plane_with(&mut self, p: StandardPlane, mode: SelectMode) {
        self.apply_selection(&[Pick::OriginPlane(p)], mode);
        if self.primary_pick() == Some(Pick::OriginPlane(p)) {
            self.selected_feature = None;
            self.selected_body = None;
            self.body_anchor = Some(None);
        }
        self.drawing_ui.selected_drawing = None;
    }

    /// Wählt die Schwerpunkt-Analyse `id` (Klick auf das Symbol oder im Ordner „Analyse“). Alles
    /// andere ist danach nicht mehr gewählt.
    pub fn select_analysis(&mut self, id: u32) {
        self.set_selection(None);
        self.selected_feature = None;
        self.selected_body = None;
        self.drawing_ui.selected_drawing = None;
        self.selected_analysis = Some(id);
    }

    /// Leert die Wahl einer Analyse, die es nicht mehr gibt.
    pub fn forget_gone_analysis_selection(&mut self) {
        if let Some(id) = self.selected_analysis
            && !self
                .document
                .materials()
                .analyses
                .iter()
                .any(|a| a.id == id)
        {
            self.selected_analysis = None;
        }
    }

    /// Die gewählte Analyse, wenn es sie gibt; jede andere Wahl hat Vorrang (eine gewählte
    /// Grundebene nicht, wie vor TP 8).
    pub fn selected_analysis_id(&self) -> Option<u32> {
        self.selected_analysis.filter(|id| {
            self.primary_pick()
                .is_none_or(|p| matches!(p, Pick::OriginPlane(_)))
                && self.selected_feature.is_none()
                && self.selected_body.is_none()
                && self
                    .document
                    .materials()
                    .analyses
                    .iter()
                    .any(|a| a.id == *id)
        })
    }

    /// Die gewählte Grundebene: das Hauptelement der Auswahl, solange kein Feature und kein
    /// Körper gewählt ist (jede andere Wahl hat Vorrang).
    pub fn selected_origin_plane(&self) -> Option<StandardPlane> {
        match self.primary_pick() {
            Some(Pick::OriginPlane(p))
                if self.selected_feature.is_none() && self.selected_body.is_none() =>
            {
                Some(p)
            }
            _ => None,
        }
    }

    /// „Ein-/Ausblenden“ (Taste V): die gewählte Skizze, Konstruktionsgeometrie,
    /// Grundebene oder das gewählte Kind eines Benutzerkoordinatensystems,
    /// sonst der gewählte Körper. `false`, wenn nichts davon gewählt ist.
    pub fn toggle_selected_visibility(&mut self) -> bool {
        // Eine gewählte Kurve oder ein gewählter Punkt einer fertigen Skizze: das Auge der Skizze
        // (Liste des Markierungsmenüs, vorher „Ausblenden“ im Skizzenmenü).
        if let Some(id) = self.picked_sketch() {
            let hidden = self.own_feature_hidden(id);
            self.set_feature_hidden(id, !hidden);
            return true;
        }
        let feature = self.selected_feature.filter(|id| self.can_hide(*id));
        if let Some(id) = feature {
            let hidden = self.own_feature_hidden(id);
            self.set_feature_hidden(id, !hidden);
            return true;
        }
        if let Some(p) = self.selected_origin_plane() {
            let shown = self.is_origin_plane_shown(p);
            self.set_origin_plane_shown(p, !shown);
            return true;
        }
        if let Some(Pick::UcsPart(id, part)) = self.primary_pick() {
            let shown = self.is_ucs_part_shown(id, part);
            self.set_ucs_part_shown(id, part, !shown);
            return true;
        }
        match self.chosen_body() {
            Some(j) => {
                let hidden = self.own_body_hidden(j);
                self.set_body_hidden(j, !hidden);
                true
            }
            None => false,
        }
    }

    /// Index des Körpers `r` in der Körperliste, falls er sichtbar ist.
    pub fn body_index(&self, r: BodyRef) -> Option<usize> {
        self.bodies.iter().position(|b| b.source == r)
    }

    /// Stand der Zeitleiste zum Speichern (eine offene Skizze wird vorher mit `try_close_sketch`
    /// ins Dokument geschrieben; das ist Sache des Aufrufers). Während einer Bearbeitung mit
    /// Markersprung ([`EditMarker`]) trägt das Bild den Marker der Rückkehr (`m0`), nicht den
    /// vorübergehenden: Rückgängig-Bilder, Speichern und Autosicherung kennen den Sprung nicht.
    pub fn snapshot(&self) -> planora_feature::Snapshot {
        let mut s = self.document.snapshot();
        if self.edit_marker.is_some() {
            s.marker = self.edit_return_marker();
        }
        s
    }

    /// Marker, auf den eine Bearbeitung zurückkehrt: vor den ersten Schritt, der beim Öffnen
    /// hinter `m0` stand; war `m0` das Ende, wieder das Ende. Ist jener Schritt fort, `m0`,
    /// höchstens die Länge der Liste. Ohne Bearbeitung der jetzige Marker.
    pub(crate) fn edit_return_marker(&self) -> usize {
        let Some(e) = &self.edit_marker else {
            return self.document.marker();
        };
        let len = self.document.features().len();
        match e.rest {
            None => len,
            Some(id) => self.document.index_of(id).unwrap_or(e.m0.min(len)),
        }
    }

    /// Beginnt das Bearbeiten von `step` (Spec §4.10): merkt den Marker `m0` und setzt den Marker
    /// hinter den Schritt ([`AppState::edit_position`]), direkt im Dokument und ohne eine offene Skizze zu beenden.
    /// Das ist kein Rückgängig-Schritt ([`AppState::snapshot`] liefert weiter `m0`). Läuft schon
    /// eine Bearbeitung, bleibt ihr `m0`.
    pub fn begin_edit_marker(&mut self, step: FeatureId) -> Result<(), String> {
        let Some(idx) = self.document.index_of(step) else {
            return self.fail(tr!("tree-feature-gone"));
        };
        let (m0, rest) = match &self.edit_marker {
            Some(e) => (e.m0, e.rest),
            None => {
                let m = self.document.marker();
                self.edit_before = Some((self.document.snapshot(), None));
                (m, self.document.features().get(m).map(|f| f.id))
            }
        };
        // Ein zweites Öffnen zählt als unverändert nur, solange seit dem Sprung nichts geschah.
        let untouched = self.edit_untouched();
        self.edit_marker = Some(EditMarker { m0, step, rest });
        self.jump_to_edited(step, idx);
        let jumped = untouched.then(|| self.snapshot());
        if let Some((_, j)) = self.edit_before.as_mut() {
            *j = jumped;
        }
        Ok(())
    }

    /// Wo der Marker beim Bearbeiten von `step` (Platz `idx`) steht: hinter dem Schritt, bei
    /// „Verschieben“, „Maßstab“, der Schale, bei geänderten Flächen, beim Gewinde, beim Kombinieren
    /// und Teilen davor. „Verschieben“ und „Maßstab“ zeigen wie in Fusion die Körper davor und ihre
    /// Vorschau. Die gewählten Flächen und Körper der übrigen sind im Ergebnis weg oder woanders; nur
    /// davor sind sie zu sehen und zu wählen (wie Fusion).
    fn edit_position(&self, step: FeatureId, idx: usize) -> usize {
        let kind = self.document.feature(step).map(|f| &f.kind);
        let face_step = matches!(
            kind,
            Some(
                FeatureKind::Shell(_)
                    | FeatureKind::OffsetFaces(_)
                    | FeatureKind::ReplaceFaces(_)
                    | FeatureKind::Thread(_)
                    | FeatureKind::Boolean { .. }
                    | FeatureKind::Combine(_)
                    | FeatureKind::SplitBody(_)
                    | FeatureKind::SplitFace(_)
                    | FeatureKind::SilhouetteSplit(_)
                    | FeatureKind::Taper(_)
                    | FeatureKind::Pattern(_)
                    | FeatureKind::Mirror(_)
            )
        );
        if face_step || self.is_body_step(step) {
            idx
        } else {
            idx + 1
        }
    }

    /// Setzt den Marker einer laufenden Bearbeitung von `step` hinter den Schritt, damit das
    /// Übernehmen ihn rechnet. Ohne Bearbeitung geschieht nichts.
    pub(crate) fn edit_marker_behind(&mut self, step: FeatureId) {
        if self.edit_marker.is_some_and(|e| e.step == step)
            && let Some(idx) = self.document.index_of(step)
            && self.document.marker() <= idx
        {
            self.jump_marker(idx + 1);
        }
    }

    /// Beendet das Bearbeiten (Bestätigen oder Abbrechen): Der Marker kehrt auf `m0` zurück
    /// (höchstens die Länge der Liste, vor `m0` eingefügte Schritte zählen mit) und das Dokument
    /// rechnet neu, was sich geändert hat. Ohne Bearbeitung geschieht nichts.
    ///
    /// Gleicht das Dokument noch dem Stand gleich nach dem Sprung (Abbrechen, oder Bestätigen
    /// ohne Änderung), gilt wieder genau das Bild vor dem Öffnen: Auch was das Nachrechnen der
    /// übersprungenen Schritte zurückgeschrieben hat (Skizzen-Hinweise, Leinwandlage,
    /// Stücklistenblätter), fällt weg, und es entsteht kein Schritt. Sonst bleibt alles, und die
    /// Änderung wird mit dem Nachgerechneten genau ein Schritt.
    pub fn end_edit_marker(&mut self) {
        if self.edit_marker.is_none() {
            return;
        }
        let back = self.edit_return_marker();
        let untouched = self.edit_untouched();
        self.edit_marker = None;
        let before = self.edit_before.take().map(|(b, _)| b);
        self.jump_marker(back);
        // Nur zurückholen, was das Nachrechnen wirklich geändert hat.
        if let (true, Some(before)) = (untouched, before)
            && !self.document.snapshot().same_content(&before)
        {
            if let Err(e) = self.document.restore(before) {
                self.message = Some(e.to_string());
            }
            self.refresh();
        }
    }

    /// Gleicht das Dokument (mit dem Marker der Rückkehr) dem Stand gleich nach dem Sprung?
    /// Ohne Bearbeitung: wahr.
    fn edit_untouched(&self) -> bool {
        match (&self.edit_marker, &self.edit_before) {
            (None, _) => true,
            (Some(_), Some((_, Some(jumped)))) => self.snapshot().same_content(jumped),
            (Some(_), _) => false,
        }
    }

    /// Wie [`AppState::end_edit_marker`], aber nur, wenn gerade `step` bearbeitet wird.
    pub fn end_edit_of(&mut self, step: FeatureId) {
        if self.edit_marker.is_some_and(|e| e.step == step) {
            self.end_edit_marker();
        }
    }

    /// Setzt nach einem misslungenen Öffnen die Bearbeitung von vorher (`before`) wieder ein:
    /// ohne eine war es keine Bearbeitung, sonst steht der Marker wieder hinter ihrem Schritt.
    pub(crate) fn restore_edit_marker(&mut self, before: Option<EditMarker>) {
        match before {
            None => self.end_edit_marker(),
            Some(e) => {
                self.edit_marker = Some(e);
                if let Some(idx) = self.document.index_of(e.step) {
                    self.jump_to_edited(e.step, idx);
                }
            }
        }
    }

    /// Der Marker steht nie in einer zugeklappten Gruppe (Spec §4.2): Steht er zwischen zwei
    /// Mitgliedern einer Gruppe (Marker setzen, Rückgängig, Wiederholen, Bearbeiten), ist sie
    /// aufgeklappt. Kein Rückgängig-Schritt; läuft bei jedem `refresh` und am Ende von
    /// [`AppState::restore_document`] (auch ohne Neuberechnung).
    pub(crate) fn open_marker_group(&mut self) {
        let inside = crate::history_bar::initial_expanded(&self.document);
        self.timeline_expanded.extend(inside);
    }

    /// Setzt den Marker für das Bearbeiten von `step` an `idx` ([`AppState::edit_position`]), immer
    /// zuerst hinter den Schritt: Vorher berechnet folgt er noch neu verteilten Körpern.
    fn jump_to_edited(&mut self, step: FeatureId, idx: usize) {
        self.jump_marker(idx + 1);
        self.jump_marker(self.edit_position(step, idx));
    }

    /// Ist `id` ein Schritt „Verschieben“ (alt oder neu) oder „Maßstab“?
    pub fn is_body_step(&self, id: FeatureId) -> bool {
        self.document.feature(id).is_some_and(|f| {
            matches!(
                f.kind,
                FeatureKind::Move { .. }
                    | FeatureKind::MoveBodies(_)
                    | FeatureKind::MoveFaces(_)
                    | FeatureKind::ScaleBodies(_)
            )
        })
    }

    /// Ändert den Schritt `id` auf `new` ([`Document::edit_body_step`]). Der Marker steht
    /// danach hinter dem Schritt. Lässt er sich nicht berechnen, bleibt das Dokument unverändert.
    pub(crate) fn update_body_step(
        &mut self,
        id: FeatureId,
        new: planora_feature::BodyStep,
        formulas: Formulas,
        repicked: &[BodyRef],
    ) -> Result<(), String> {
        let before = self.document.snapshot();
        let result = self.try_update_body_step(id, new, formulas, repicked);
        if result.is_err() {
            let _ = self.document.restore(before);
        }
        self.refresh_with(None, false);
        match result {
            Ok(()) => {
                self.message = None;
                Ok(())
            }
            Err(e) => self.fail(tr!("edit-rejected", error = e)),
        }
    }

    fn try_update_body_step(
        &mut self,
        id: FeatureId,
        new: planora_feature::BodyStep,
        formulas: Formulas,
        repicked: &[BodyRef],
    ) -> Result<(), String> {
        let doc = &mut self.document;
        doc.edit_body_step(id, new, formulas, repicked)
            .map_err(|e| e.to_string())?;
        // Der Schritt liegt beim Bearbeiten hinter dem Marker: erst danach ist er berechnet.
        if let Some(idx) = doc.index_of(id)
            && doc.marker() <= idx
        {
            doc.set_marker(idx + 1).map_err(|e| e.to_string())?;
        }
        match doc.feature(id).map(|f| &f.status) {
            Some(FeatureStatus::Error(e) | FeatureStatus::Skipped(e)) => Err(e.clone()),
            _ => Ok(()),
        }
    }

    /// Setzt den Marker auf `n` (sofern er nicht schon dort steht) und leitet die Körper neu ab.
    fn jump_marker(&mut self, n: usize) {
        if n == self.document.marker() {
            return;
        }
        if let Err(e) = self.document.set_marker(n) {
            self.message = Some(e.to_string());
            return;
        }
        // Die Kamera bleibt beim Sprung (Öffnen und Ende des Bearbeitens), wie in Fusion
        // (Handtest A2).
        self.refresh_with(None, false);
    }

    /// Warum die Zeitleiste gerade gesperrt ist, weil ein Schritt bearbeitet wird (Spec §4.10:
    /// kein Ziehen, kein Abspielen, kein Setzen des Markers).
    pub fn edit_lock(&self) -> Option<String> {
        self.edit_marker.map(|_| tr!("history-editing"))
    }

    /// Neuer Zustand aus einem geladenen Stand: Dokument aufbauen und berechnen, Namenszähler
    /// fortsetzen, Körper ableiten, Ansicht einpassen.
    pub fn from_snapshot(snapshot: planora_feature::Snapshot) -> Result<AppState, String> {
        Self::from_snapshot_for(snapshot, false)
    }

    /// Wie [`AppState::from_snapshot`]; `read_only` (eine ältere, schreibgeschützte Version eines
    /// Projekts) wählt den Hinweis zu verworfenen Rückrollstellen ohne den Satz zum Speichern.
    pub fn from_snapshot_for(
        snapshot: planora_feature::Snapshot,
        read_only: bool,
    ) -> Result<AppState, String> {
        let mut s = AppState::new();
        let dissolved = snapshot.dissolved_patterns;
        let dropped = snapshot.dropped_rollbacks;
        // Verbund-Körper baut die Oberfläche danach im Hintergrund ([`crate::compound_build`]).
        s.document = Document::from_snapshot_with(snapshot, s.chord_tolerance, true)
            .map_err(|e| e.to_string())?;
        s.rebuild_name_counters();
        s.refresh();
        s.timeline_expanded = crate::history_bar::initial_expanded(&s.document);
        // Der Blick des Haus-Knopfs, samt eigenem Start und Vorderseite des Dokuments.
        s.go_home();
        // Die frische Kamera kennt das freie Rechteck noch nicht; ein fester Start bleibt.
        s.fit_pending = s.document.named_views().home.is_none_or(|h| h.fit);
        // Skizzen 5: Muster in einer Schleife hat das Laden aufgelöst; die Meldung sagt es.
        if dissolved > 0 {
            s.message = Some(tr!("state-patterns-dissolved-on-load", n = dissolved));
        }
        // Rückrollstellen gibt es nicht mehr; die Datei hatte welche (Format 11). Das Dokument
        // gilt als unverändert, erst Speichern schreibt ohne sie. Steht schon eine Meldung (Muster
        // aufgelöst, ein Körper scheitert), kommt der Hinweis mit in sie: `info` endet mit der
        // ersten Meldung (`DocTab::observe_history`) und wäre sonst nie zu sehen.
        if dropped > 0 {
            let hint = if read_only {
                tr!("open-rollbacks-dropped-readonly")
            } else {
                tr!("open-rollbacks-dropped")
            };
            match s.message.take() {
                Some(m) => s.message = Some(format!("{m} {hint}")),
                None => s.info = Some(hint),
            }
        }
        Ok(s)
    }

    /// Ersetzt nur das Dokument durch das Bild `s` (Rückgängig/Wiederholen, Spec §6a.1, R1, R2,
    /// R9). Kamera, Hell/Dunkel, `instance` und `fit_pending` bleiben; die Ansicht wird nicht neu
    /// eingepasst.
    ///
    /// Bei Erfolg: Namenszähler aus den Namen neu; Körper neu ohne Einpassen (Weg
    /// [`RestoreKind::Full`]; bei [`RestoreKind::Annotations`] bleiben Körper und Szene, wie sie
    /// sind); auf dem vollen Weg entfallen Flächen-/Kantenwahl und Hervorhebung, gewählter Körper
    /// und gewähltes Feature bleiben, solange es sie gibt (der Körper auch über ein
    /// zurückgenommenes oder wiederholtes Verschieben, Verrunden oder eine Boolesche Operation
    /// hinweg, siehe `same_body_after`); auf dem Zeichnungsweg bleiben Auswahl,
    /// Hervorhebung und gewählter Körper unverändert; offene Rückfragen, Umbenennen-Felder, Dialogwünsche, Maß- und
    /// Blattangaben-Fenster, markierte Kanten, ein laufender Zug und die Werkzeuge des
    /// Zeichnungsbereichs werden geleert, `message` ebenso. Eine offene Skizze (kommt über die
    /// Oberfläche nicht vor, R10) wird verworfen wie beim Löschen ihres Features. Eine geöffnete
    /// Zeichnung, die es im Bild nicht gibt, schaltet auf das Modell zurück
    /// ([`crate::drawing_state::DrawingUi::forget_missing`]).
    ///
    /// Bei Fehler bleibt alles unverändert (auch `message`; die Meldung setzt der Aufrufer).
    ///
    /// Sache des Aufrufers (`DocTab`, Aufgabe 6): Die Fenster des Tabs (`feature_dialog`,
    /// `blend_dialog`, `dialog`, …) halten `FeatureId`s und Kanten des alten Dokuments
    /// und kennen diesen Zustand nicht; nach jedem gelungenen Aufruf muss
    /// `DocTab::close_dialogs()` sie schließen.
    pub fn restore_document(
        &mut self,
        s: planora_feature::Snapshot,
    ) -> Result<RestoreKind, String> {
        // Herkunft der Körper im alten Stand: Ein gewählter Körper bleibt gewählt, solange es
        // ihn aus Sicht des Nutzers noch gibt (nur ein Verschieben, Verrunden oder eine Boolesche
        // Operation an ihm wurde zurückgenommen oder wiederholt).
        let chosen = self
            .selected_body
            .and_then(|i| self.bodies.get(i))
            .map(|b| b.source);
        let old_inputs = carried_bodies(&self.document);
        let visibility_before = self.document.visibility().clone();
        let groups_before = self.document.sketch_groups().clone();
        let kind = self.document.restore(s).map_err(|e| e.to_string())?;
        // Die Kennung eines Körpers, den es nicht mehr gibt, kann neu vergeben werden: Er fällt
        // aus der Zwischenablage, sonst fügte Strg+V später einen anderen ein.
        let doc = &self.document;
        self.body_clipboard
            .retain(|k| doc.feature(FeatureId(k.feature)).is_some());
        // Eine Bearbeitung endet ohne Rückkehr: Es gilt der Marker des zurückgeholten Bilds
        // (Ruling F1).
        self.edit_marker = None;
        self.edit_before = None;
        self.step_cuts.clear();
        self.forget_gone_groups();
        self.rebuild_name_counters();
        // Eine offene Skizze verwerfen: Ihr Entwurf (samt Verlauf) gehört zum alten Dokument.
        self.sketch_draft = None;
        self.sketch_history = None;
        let left_sketch = self.sketch_session.take().is_some();
        let had_marks = !self.marked_edges.is_empty()
            || !self.dialog_marks.is_empty()
            || self.tool_marks != ToolMarks::default();
        self.marked_edges.clear();
        self.edge_picking = false;
        self.plane_pick = None;
        self.move_preview = None;
        self.pending_pick = None;
        self.calibrate = None;
        self.drag_move = None;
        self.timeline_group_rename = None;
        self.pending_timeline_group_delete = None;
        self.pending_delete = None;
        self.pending_delete_drawing = None;
        self.pending_delete_dimension = None;
        self.rename_draft = None;
        self.group_rename_draft = None;
        self.rename_drawing_draft = None;
        self.edit_request = None;
        self.plugin_edit_requests.clear();
        self.sketch_request = None;
        self.dimension_dialog = None;
        self.sheet_dialog = None;
        self.surface_dialog = None;
        self.curvature_dialog = None;
        self.lost_dialog = None;
        self.sketch_dxf_dialog = None;
        self.dialog_marks.clear();
        self.tool_marks = ToolMarks::default();
        self.dimension_tool = crate::dimension_tool::DimensionTool::default();
        self.balloon_tool = crate::balloon_tool::BalloonTool::default();
        self.sheet_tool = crate::sheet_tool::SheetTool::default();
        self.section_tool = crate::section_tool::SectionTool::default();
        self.message = None;
        if self
            .selected_feature
            .is_some_and(|id| self.document.feature(id).is_none())
        {
            self.selected_feature = None;
        }
        self.drawing_ui.forget_missing(&self.document);
        match kind {
            RestoreKind::Full => {
                // Ein zurückgeholter Körper kann seine Flächen und Kanten anders nummerieren:
                // Flächen-/Kantenwahl und Hervorhebung entfallen, damit sie nie auf einer gleich
                // nummerierten, aber anderen Fläche stehen. Der gewählte Körper bleibt (über
                // seinen Verweis abgebildet), solange es ihn gibt.
                self.selection.clear();
                self.hover = None;
                let follow = chosen.map(|from| (from, self.same_body_after(from, &old_inputs)));
                self.refresh_with(follow, false);
            }
            // Gleiches Modell: Körper und Auswahl gelten weiter; die Szene nur neu, wenn sich
            // ihre Hervorhebung (markierte Kanten) geändert hat.
            RestoreKind::Annotations if had_marks && !left_sketch => self.rebuild_scene(),
            RestoreKind::Annotations => {}
        }
        // Auch der schnelle Weg (nur Anmerkungen, etwa die Zeitleistengruppen nach „Nur Gruppe
        // löschen“ und Rückgängig) läuft ohne `refresh`: nie ein Marker in zugeklappter Gruppe.
        self.open_marker_group();
        if *self.document.visibility() != visibility_before
            || *self.document.sketch_groups() != groups_before
        {
            self.sync_visibility();
        }
        if left_sketch {
            // Wie beim Verwerfen einer Skizze: die Kamera von vor dem Skizzenmodus.
            self.restore_camera();
        }
        Ok(kind)
    }

    /// Derselbe Körper aus Sicht des Nutzers im zurückgeladenen Stand (der Verweis `from` stammt
    /// aus dem alten): Ist `from` nicht mehr sichtbar, geht es zurück zum Eingangskörper eines
    /// fehlenden Verschiebens/Verrundens/einer Booleschen Operation (`old_inputs`, alter Stand)
    /// bzw. vorwärts zum Ergebnis eines solchen Features im neuen Stand, das ihn fortführt. Ein
    /// Körper ohne solche Herkunft (etwa ein zurückgenommener Quader) bleibt `from` und
    /// entfällt dann bei der Abbildung.
    fn same_body_after(&self, from: BodyRef, old_inputs: &[(BodyRef, BodyRef)]) -> BodyRef {
        let visible: Vec<BodyRef> = self
            .document
            .visible_bodies()
            .iter()
            .map(|v| v.body)
            .chain(self.document.visible_meshes().iter().map(|v| v.body))
            .collect();
        let new_inputs = carried_bodies(&self.document);
        let mut r = from;
        // Jeder Schritt führt zu einem anderen Feature; mehr Schritte als Features gibt es nicht.
        for _ in 0..=self.document.features().len() + old_inputs.len() {
            if visible.contains(&r) {
                break;
            }
            if let Some((output, _)) = new_inputs.iter().find(|(_, input)| *input == r) {
                r = *output;
                continue;
            }
            let back = old_inputs
                .iter()
                .find(|(output, _)| *output == r)
                .filter(|_| self.document.feature(r.feature).is_none());
            match back {
                Some((_, input)) => r = *input,
                None => break,
            }
        }
        r
    }

    /// Feature des laufenden Zugs im Eigenschaftenfenster (nur für Tests).
    #[doc(hidden)]
    pub fn drag_move(&self) -> Option<FeatureId> {
        self.drag_move
    }

    /// Setzt die Zähler je Bezeichnung aus vorhandenen Namen „Bezeichnung N“ fort, damit neue
    /// Namen nach dem Laden nicht doppelt vergeben werden.
    fn rebuild_name_counters(&mut self) {
        self.name_counters.clear();
        for f in self.document.features() {
            if let Some((label, num)) = f.name.rsplit_once(' ')
                && let Ok(n) = num.parse::<u64>()
                && n <= MAX_NAME_COUNTER
            {
                let c = self.name_counters.entry(label.to_string()).or_insert(0);
                *c = (*c).max(n);
            }
        }
    }

    /// Nächster Name `{Bezeichnung} {Nummer}` für `label`, ohne den Zähler zu erhöhen.
    pub(crate) fn next_name(&self, label: &str) -> String {
        format!("{label} {}", self.next_number(label))
    }

    /// Nächste Nummer für `label`; Kopien von Konstruktionsgeometrie zählen mit („Ebene 3“ nach
    /// der Kopie „Ebene 2“, TP 12).
    fn next_number(&self, label: &str) -> u64 {
        let counted = self.name_counters.get(label).copied().unwrap_or(0);
        counted
            .max(self.document.last_copy_number(label))
            .saturating_add(1)
    }

    /// Zählt den Namenszähler für `label` weiter (nur nach erfolgreichem Anlegen).
    pub(crate) fn count_name(&mut self, label: &str) {
        let n = self.next_number(label);
        self.name_counters.insert(label.to_string(), n);
    }

    /// Legt ein Feature `{Bezeichnung} {Nummer}` am Marker an (Bezeichnung `base_name` oder
    /// die der Feature-Art; der Zähler je Bezeichnung zählt nur hoch) und aktualisiert die
    /// Körper. Ein Feature mit dem Status `Error` wird trotzdem angelegt; seine Meldung steht
    /// dann in `message`.
    pub fn add_feature(
        &mut self,
        base_name: Option<&str>,
        kind: FeatureKind,
    ) -> Result<FeatureId, String> {
        self.add_feature_with(base_name, kind, Formulas::new())
    }

    /// Wie [`AppState::add_feature`], mit den Formeln der Zahlenfelder. Eine Formel, die sich
    /// nicht auswerten lässt, wird abgelehnt (Dokument unverändert); ein unzulässiges Ergebnis
    /// (etwa Breite 0) ergibt den Fehlerstatus mit Meldung.
    pub fn add_feature_with(
        &mut self,
        base_name: Option<&str>,
        kind: FeatureKind,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.leave_edit()?;
        let label = base_name.map_or_else(|| kind.label(), str::to_string);
        let name = self.next_name(&label);
        match self
            .document
            .add_feature_with_formulas(name, kind, formulas)
        {
            Ok(id) => {
                self.count_name(&label);
                self.refresh();
                if let Some(FeatureStatus::Error(e)) = self.document.feature(id).map(|f| &f.status)
                {
                    self.message = Some(e.clone());
                }
                Ok(id)
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Ursprung für einen neuen Grundkörper rechts neben den vorhandenen Körpern (10 mm
    /// Abstand). `extent_x` ist der Abstand vom Ursprung des Grundkörpers zu seiner linken
    /// Kante (Quader 0, sonst der Radius). Ohne Körper liegt er im Nullpunkt.
    pub fn free_origin(&self, extent_x: f64) -> DVec3 {
        match self.bodies.iter().map(|b| b.bounds.1.x).reduce(f64::max) {
            None => DVec3::ZERO,
            Some(max_x) => DVec3::new(max_x + BODY_GAP_MM + extent_x, 0.0, 0.0),
        }
    }

    /// Prüft die Maße eines Grundkörpers (endlich und größer als die Toleranz).
    fn check_sizes(&mut self, values: &[f64]) -> Result<(), String> {
        let min = self.kernel.tolerance.linear;
        if !values.iter().all(|v| v.is_finite() && *v > min) {
            return self.fail(tr!("state-create-sizes-positive"));
        }
        if values.iter().any(|v| *v > MAX_COORD_MM) {
            return self.fail(tr!(
                "state-create-sizes-max",
                max = planora_i18n::len_arg(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
                unit = planora_i18n::unit_symbol()
            ));
        }
        Ok(())
    }

    /// Quader neben den vorhandenen Körpern.
    pub fn create_box(&mut self, size: DVec3) -> Result<FeatureId, String> {
        self.create_box_with(size, Formulas::new())
    }

    /// Wie [`AppState::create_box`], mit Formeln (`size` sind die Werte der Felder; die Formeln
    /// bestimmen ihre Felder beim Rechnen).
    pub fn create_box_with(
        &mut self,
        size: DVec3,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.check_sizes(&size.to_array())?;
        let origin = self.free_origin(0.0);
        self.add_feature_with(None, FeatureKind::Box { size, origin }, formulas)
    }

    /// Zylinder neben den vorhandenen Körpern.
    pub fn create_cylinder(&mut self, radius: f64, height: f64) -> Result<FeatureId, String> {
        self.create_cylinder_with(radius, height, Formulas::new())
    }

    /// Wie [`AppState::create_cylinder`], mit Formeln.
    pub fn create_cylinder_with(
        &mut self,
        radius: f64,
        height: f64,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.check_sizes(&[radius, height])?;
        let origin = self.free_origin(radius);
        self.add_feature_with(
            None,
            FeatureKind::Cylinder {
                radius,
                height,
                origin,
            },
            formulas,
        )
    }

    /// Kugel neben den vorhandenen Körpern (linke Kante am freien Rand).
    pub fn create_sphere(&mut self, radius: f64) -> Result<FeatureId, String> {
        self.create_sphere_with(radius, Formulas::new())
    }

    /// Wie [`AppState::create_sphere`], mit Formeln.
    pub fn create_sphere_with(
        &mut self,
        radius: f64,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.check_sizes(&[radius])?;
        let origin = self.free_origin(radius);
        self.add_feature_with(None, FeatureKind::Sphere { radius, origin }, formulas)
    }

    /// Kegel neben den vorhandenen Körpern.
    pub fn create_cone(&mut self, radius: f64, height: f64) -> Result<FeatureId, String> {
        self.create_cone_with(radius, height, Formulas::new())
    }

    /// Wie [`AppState::create_cone`], mit Formeln.
    pub fn create_cone_with(
        &mut self,
        radius: f64,
        height: f64,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.check_sizes(&[radius, height])?;
        let origin = self.free_origin(radius);
        self.add_feature_with(
            None,
            FeatureKind::Cone {
                radius,
                height,
                origin,
            },
            formulas,
        )
    }

    /// Legt eine Kombinieren `a op b` (Körperindizes) an. Das Ergebnis ersetzt beide
    /// Körper an der Stelle des vorderen und wird gewählt. Schlägt die Operation fehl, wird das
    /// Feature wieder entfernt: Dokument und Körper bleiben unverändert, die Meldung steht in
    /// `message`.
    pub fn add_boolean(&mut self, a: usize, b: usize, op: BoolOp) -> Result<FeatureId, String> {
        if a == b || a >= self.bodies.len() || b >= self.bodies.len() {
            return self.fail(tr!("state-pick-two-bodies"));
        }
        if self.is_mesh(a) || self.is_mesh(b) {
            return self.fail(mesh_locked());
        }
        let kind = FeatureKind::Boolean {
            target: self.bodies[a].source,
            tool: self.bodies[b].source,
            op,
        };
        // Name nach der Art („Kombinieren N“); die Operation zeigen Baum und
        // Eigenschaften.
        let id = self.add_checked(&kind.label(), kind)?;
        self.hover = None;
        self.selection.clear();
        self.refresh();
        self.select_single_body(self.body_index(BodyRef {
            feature: id,
            index: 0,
        }));
        Ok(id)
    }

    /// Legt eine Rundung oder Fase an den Kanten `edges` des Körpers `body` an. Das Ergebnis
    /// ersetzt den Körper (Name bleibt) und wird gewählt. Schlägt sie fehl, wird das Feature
    /// wieder entfernt: Dokument und Körper bleiben unverändert, die Meldung steht in `message`.
    pub fn add_blend(
        &mut self,
        body: usize,
        edges: &[Id<Edge>],
        art: BlendArt,
        tangentenkette: bool,
    ) -> Result<FeatureId, String> {
        self.add_blend_first(body, edges, art, tangentenkette, None)
    }

    /// Wie [`AppState::add_blend`]; `first_face` ist die Rolle der Fläche 1 (bei Fasen mit zwei
    /// Abständen oder Winkel), `None`: die erste Fläche der Kante.
    pub fn add_blend_first(
        &mut self,
        body: usize,
        edges: &[Id<Edge>],
        art: BlendArt,
        tangentenkette: bool,
        first_face: Option<&str>,
    ) -> Result<FeatureId, String> {
        self.add_blend_with(
            body,
            edges,
            art,
            tangentenkette,
            first_face,
            Formulas::new(),
        )
    }

    /// Wie [`AppState::add_blend_first`], mit Formeln (Radius, Abstände, Winkel).
    pub fn add_blend_with(
        &mut self,
        body: usize,
        edges: &[Id<Edge>],
        art: BlendArt,
        tangentenkette: bool,
        first_face: Option<&str>,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        if self.is_mesh(body) {
            return self.fail(mesh_locked());
        }
        let Some(b) = self.bodies.get(body) else {
            return self.fail(tr!("state-body-not-found"));
        };
        if edges.is_empty() {
            return self.fail(tr!("state-pick-edge-first"));
        }
        let tol = self.kernel.tolerance;
        let mut refs = Vec::with_capacity(edges.len());
        for &e in edges {
            match planora_feature::EdgeRef::from_edge(&b.solid, e, &tol) {
                Ok(r) => refs.push(r),
                Err(err) => return self.fail(err.to_string()),
            }
        }
        if let Some(role) = first_face {
            crate::blend_dialog::set_first_face(&mut refs, role);
        }
        let source = b.source;
        self.try_close_sketch()?;
        let kind = FeatureKind::Verrunden {
            body: source,
            edges: refs,
            art,
            tangentenkette,
        };
        let id = self.add_checked_with(&kind.label(), kind, formulas)?;
        self.hover = None;
        self.selection.clear();
        self.refresh();
        self.select_single_body(self.body_index(BodyRef {
            feature: id,
            index: 0,
        }));
        Ok(id)
    }

    /// Legt ein Feature an und nimmt es wieder heraus, wenn es nicht berechnet werden konnte
    /// (die Meldung steht dann in `message`). Aktualisiert die Körper nicht.
    fn add_checked(&mut self, label: &str, kind: FeatureKind) -> Result<FeatureId, String> {
        self.add_checked_with(label, kind, Formulas::new())
    }

    /// Wie [`AppState::add_checked`], mit Formeln.
    pub(crate) fn add_checked_with(
        &mut self,
        label: &str,
        kind: FeatureKind,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        let id = self.add_checked_named(self.next_name(label), kind, formulas)?;
        self.count_name(label);
        Ok(id)
    }

    /// Wie [`AppState::add_checked_with`], mit festem Namen (ohne Zähler).
    pub(crate) fn add_checked_named(
        &mut self,
        name: String,
        kind: FeatureKind,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.leave_edit()?;
        // Steht der Marker vor dem Ende, hängt das Einfügen spätere Verbraucher auf den neuen
        // Schritt um (Spec §4.3). Löschen wäre dann keine Umkehr mehr: Es nähme die umgehängten
        // Verbraucher als Abhängige mit. Bei einem Fehlschlag kommt darum das Bild von vorher
        // zurück. Das ergibt keinen Rückgängig-Schritt, weil das Bild dem letzten Schritt gleicht
        // (`same_content` in `DocTab::observe_document`).
        let before = (self.document.marker() < self.document.features().len())
            .then(|| self.document.snapshot());
        let id = match self
            .document
            .add_feature_with_formulas(name, kind, formulas)
        {
            Ok(id) => id,
            Err(e) => return self.fail(e.to_string()),
        };
        match self.document.feature(id).map(|f| f.status.clone()) {
            Some(FeatureStatus::Ok) => Ok(id),
            status => {
                let restored = before.is_some_and(|b| self.document.restore(b).is_ok());
                if !restored {
                    let _ = self.document.discard_added(id);
                }
                self.fail(status_message(status))
            }
        }
    }

    /// Genaue Hülle des Körpers `index` für Position und Abmessungen (TP 10 Nacharbeit N1).
    /// B-Rep-Körper: aus der genauen Geometrie ([`Body::exact_bounds`]); fehlt sie, die
    /// Netzhülle als Näherung (`exact == false`). Netzkörper: die Netzhülle, denn ihr Netz ist
    /// die Geometrie (`exact == true`).
    pub fn body_extent(&self, index: usize) -> Option<ExactBounds> {
        let body = self.bodies.get(index)?;
        let (min, max) = body.bounds;
        if body.kind == BodyKind::Mesh {
            return Some(ExactBounds {
                min,
                max,
                exact: true,
            });
        }
        Some(body.exact_bounds.unwrap_or(ExactBounds {
            min,
            max,
            exact: false,
        }))
    }

    /// Verschiebt den Körper `index` um `delta` (Millimeter) **zusätzlich** zur derzeitigen
    /// Lage (Entscheidung F9). Ist der Körper das Ergebnis eines Verschiebens und liest ihn
    /// danach kein anderes Feature (siehe [`AppState::read_later`]) und hat es keine Formeln
    /// (P11), wird dessen Verschiebung erhöht; sonst entsteht ein neues Verschieben am Marker.
    /// Auswahl
    /// und gewählter Körper gehen auf das Ergebnis über. Bei einem Fehler bleibt alles
    /// unverändert. Eine offene Skizze wird vorher beendet (ihr Entwurf übernommen), damit
    /// Dokument und Entwurf nicht auseinanderlaufen.
    pub fn move_body(&mut self, index: usize, delta: DVec3) -> Result<(), String> {
        self.drag_move = None;
        self.move_body_with(index, delta, false)
    }

    /// Wie [`AppState::move_body`] während eines Zugs (Ziehen der Position im
    /// Eigenschaftenfenster): Ein Verschieben, das derselbe Zug angelegt hat, wird erweitert,
    /// auch wenn ein späteres Feature den Körper liest. Der Zug wirkt damit wie eine einzige
    /// Verschiebung um die Gesamtstrecke, statt je Bild ein neues Verschieben anzulegen.
    /// [`AppState::end_drag`] beendet den Zug.
    pub fn move_body_dragging(&mut self, index: usize, delta: DVec3) -> Result<(), String> {
        self.move_body_with(index, delta, true)
    }

    /// Beendet einen Zug (siehe [`AppState::move_body_dragging`]).
    pub fn end_drag(&mut self) {
        self.drag_move = None;
    }

    fn move_body_with(&mut self, index: usize, delta: DVec3, dragging: bool) -> Result<(), String> {
        if !delta.is_finite() {
            return self.fail(tr!("state-invalid-move"));
        }
        let Some(r) = self.bodies.get(index).map(|b| b.source) else {
            return self.fail(tr!("state-body-not-found"));
        };
        if delta == DVec3::ZERO {
            return Ok(());
        }
        // Netz-Körper verschieben sich über ihre eigene Lage (Plan P10), ohne Feature.
        if self.is_mesh(index) {
            return self.move_mesh_body(r, delta);
        }
        let Some(r) = self.leave_edit_with(&[r])?.pop() else {
            return self.fail(tr!("state-body-invisible"));
        };
        // Beim Übernehmen des Entwurfs kann sich die Körperliste ändern (etwa wenn eine
        // Extrusion der Skizze danach fehlschlägt): den Körper über seinen Verweis neu suchen.
        self.try_close_sketch()?;
        let Some((index, (lo, hi))) = self.body_index(r).map(|i| (i, self.bodies[i].bounds)) else {
            return self.fail(tr!("state-body-invisible"));
        };
        // Der Körper muss danach im darstellbaren Bereich liegen; das deckt auch Summen ab, die
        // beim Erweitern eines Verschiebens nicht mehr endlich wären.
        let inside = |p: DVec3| p.is_finite() && p.abs().max_element() <= MAX_COORD_MM;
        if !(inside(lo + delta) && inside(hi + delta)) {
            return self.fail(tr!(
                "state-move-rejected",
                max = planora_i18n::len_arg(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
                unit = planora_i18n::unit_symbol()
            ));
        }
        // Ein Verschieben mit Formeln wird nie erweitert (P11): Die Formeln bleiben gültig, die
        // neue Strecke bekommt ein eigenes Verschieben.
        let extendable = r.index == 0
            && self.document.feature(r.feature).is_some_and(|f| {
                matches!(f.kind, FeatureKind::Move { .. }) && f.formulas().is_empty()
            })
            && (!self.read_later(index) || (dragging && self.drag_move == Some(r.feature)));
        let moved = if extendable {
            self.extend_move(r.feature, delta)?;
            r
        } else {
            let id = self.add_checked(
                &tr!("state-move-label"),
                FeatureKind::Move { body: r, delta },
            )?;
            if dragging {
                self.drag_move = Some(id);
            }
            BodyRef {
                feature: id,
                index: 0,
            }
        };
        self.refresh_following(Some((r, moved)));
        Ok(())
    }

    /// Liest ein Feature nach dem erzeugenden Feature des Körpers `index` (auch hinter dem
    /// Marker) diesen Körper? Gelesen wird über einen Verweis auf das erzeugende Feature selbst
    /// oder über die Flächenmarken des Körpers: Skizzen auf Flächen und Kantenkopien verweisen
    /// auf die Herkunft der Marke (etwa den Quader), nicht auf das Verschieben.
    fn read_later(&self, index: usize) -> bool {
        let Some(body) = self.bodies.get(index) else {
            return false;
        };
        let mut origins: Vec<FeatureId> = body
            .solid
            .faces
            .iter()
            .filter_map(|(_, f)| f.tag.as_ref().map(|t| FeatureId(t.origin)))
            .collect();
        origins.push(body.source.feature);
        let Some(start) = self.document.index_of(body.source.feature) else {
            return false;
        };
        // Auch Features hinter dem Marker zählen: Sie wanderten sonst beim Vorrücken des Markers
        // mit dem erweiterten Verschieben mit.
        self.document.features()[start + 1..].iter().any(|f| {
            f.kind
                .all_dependencies()
                .iter()
                .any(|d| origins.contains(d))
        })
    }

    /// Erhöht die Verschiebung des Features `id` um `delta`. Ist das Verschieben danach nicht
    /// berechenbar oder schlägt dadurch ein späteres, bisher fehlerfreies Feature fehl, wird
    /// die alte Verschiebung zurückgeschrieben: Das Dokument bleibt dann unverändert.
    fn extend_move(&mut self, id: FeatureId, delta: DVec3) -> Result<(), String> {
        let (old, old_formulas) = match self.document.feature(id) {
            Some(f) => match &f.kind {
                FeatureKind::Move { delta, .. } => (*delta, f.formulas().clone()),
                _ => return self.fail(tr!("state-move-gone")),
            },
            None => return self.fail(tr!("state-move-gone")),
        };
        let was_ok: Vec<FeatureId> = self
            .document
            .features()
            .iter()
            .filter(|f| f.status == FeatureStatus::Ok)
            .map(|f| f.id)
            .collect();
        let set = |k: &mut FeatureKind, to: DVec3| {
            if let FeatureKind::Move { delta, .. } = k {
                *delta = to;
            }
        };
        if let Err(e) = self.document.update(id, |k| set(k, old + delta)) {
            return self.fail(e.to_string());
        }
        let broken = self
            .document
            .features()
            .iter()
            .find(|f| was_ok.contains(&f.id) && f.status != FeatureStatus::Ok)
            .map(|f| (f.id, f.status.clone()));
        match broken {
            None => Ok(()),
            Some((broken_id, status)) => {
                // Zurückschreiben samt Formeln (nie still eine Formel verlieren).
                let _ = self
                    .document
                    .update_with_formulas(id, |k| set(k, old), old_formulas);
                let message = status_message(Some(status));
                if broken_id == id {
                    self.fail(message)
                } else {
                    let name = self
                        .document
                        .feature(broken_id)
                        .map_or_else(String::new, |f| f.name.clone());
                    self.fail(tr!("state-move-discarded", name = name, message = message))
                }
            }
        }
    }

    /// Anzeigename des Körpers `r` (auch wenn er gerade nicht sichtbar ist); ohne Feature
    /// „Feature {Id}“.
    pub fn body_ref_name(&self, r: BodyRef) -> String {
        self.document
            .body_display_name(r)
            .unwrap_or_else(|| tr!("state-feature-n", n = r.feature.0))
    }

    /// Das Feature, das den Namen des Körpers `index` trägt: das erzeugende Feature, bei
    /// verschobenen Körpern das Feature, das den Körper ursprünglich erzeugt hat.
    pub fn naming_feature(&self, index: usize) -> Option<FeatureId> {
        let r = self.bodies.get(index)?.source;
        Some(self.document.naming_origin(r).feature)
    }

    /// Benennt ein Feature um (leere Namen sind ungültig) und aktualisiert die Körpernamen.
    pub fn rename_feature(&mut self, id: FeatureId, name: &str) -> Result<(), String> {
        let before = self.snapshot();
        let renamed = self.document.rename(id, name);
        // Auch die gerade offene Skizze zeigt sofort ihren neuen Namen.
        self.show_open_sketch_name();
        self.show_new_names(renamed)?;
        self.cut_after_rename(before);
        Ok(())
    }

    /// Der Name der offenen Skizze gehört zum Dokument: Entwurf und alle Bilder ihres Verlaufs
    /// folgen ihm, damit er dort kein Schritt wird und Rückgängig in der Skizze ihn nicht ändert.
    fn show_open_sketch_name(&mut self) {
        let Some(id) = self.open_sketch_id() else {
            return;
        };
        let name = self.document.object_name(id).to_string();
        if let Some(draft) = self.sketch_draft.as_mut() {
            draft.sketch.name.clone_from(&name);
        }
        if let Some(h) = self.sketch_history.as_mut() {
            h.for_each_state(|s| s.sketch.name.clone_from(&name));
        }
    }

    /// Das Umbenennen seit `before` wird ein eigener Schritt; was davor offen war, auch.
    fn cut_after_rename(&mut self, before: planora_feature::Snapshot) {
        let after = self.snapshot();
        if after.same_content(&before) {
            return;
        }
        self.step_cuts.push(StepCut {
            state: before.clone(),
            renamed_from: None,
        });
        self.step_cuts.push(StepCut {
            state: after,
            renamed_from: Some(before),
        });
    }

    /// Stand gleich nach dem Markersprung der laufenden Bearbeitung ([`AppState::edit_before`]).
    pub(crate) fn edit_jumped(&self) -> Option<&planora_feature::Snapshot> {
        self.edit_before.as_ref()?.1.as_ref()
    }

    /// Trägt einen Schritt, der nur Namen und Beiwerk ändert, in die Bilder der laufenden
    /// Bearbeitung nach: Abbrechen nimmt ihn sonst mit.
    pub(crate) fn carry_into_edit(
        &mut self,
        from: &planora_feature::Snapshot,
        to: &planora_feature::Snapshot,
    ) {
        if let Some((before, jumped)) = self.edit_before.as_mut() {
            before.carry_labels(from, to);
            if let Some(j) = jumped {
                j.carry_labels(from, to);
            }
        }
    }

    /// Rückgängig oder Wiederholen eines Schritts, der nur Namen und Beiwerk ändert, bei offener
    /// Skizze: Sie bleibt offen, das Modell rechnet nicht. `false`: Der Schritt ändert mehr.
    pub(crate) fn apply_labels(
        &mut self,
        from: &planora_feature::Snapshot,
        to: &planora_feature::Snapshot,
    ) -> Result<bool, String> {
        let visibility = self.document.visibility().clone();
        let groups = self.document.sketch_groups().clone();
        let applied = self.document.apply_labels(from, to);
        if !applied.map_err(|e| e.to_string())? {
            return Ok(false);
        }
        self.carry_into_edit(from, to);
        self.show_open_sketch_name();
        let _ = self.show_new_names(Ok(()));
        self.forget_gone_groups();
        self.open_marker_group();
        self.drawing_ui.forget_missing(&self.document);
        self.message = None;
        if *self.document.visibility() != visibility || *self.document.sketch_groups() != groups {
            self.sync_visibility();
        }
        Ok(true)
    }

    /// Läuft in der offenen Skizze etwas, das Rückgängig zuerst zurücknimmt (offene Änderung,
    /// erster Klick, Zug an einem Griff)?
    pub(crate) fn sketch_busy(&self) -> bool {
        let dragging = self.sketch_session.as_ref().is_some_and(|se| {
            se.grip_drag.is_some() || se.curve_drag.as_ref().is_some_and(|d| d.before.is_some())
        });
        dragging || self.sketch_open_change().is_some()
    }

    /// Verwirft, was in der offenen Skizze zu wiederholen wäre (eine neue Handlung am Dokument).
    pub(crate) fn discard_sketch_redo(&mut self) {
        if let Some(h) = self.sketch_history.as_mut() {
            while h.redo_len() > 0 {
                h.discard_redo();
            }
        }
    }

    /// Lässt den Hinweis `info` nach derselben Zeit verschwinden wie die Meldung eines Plug-ins
    /// ohne eigene Angabe, lange Texte nach ihrer Lesezeit. Liegt der Zeiger auf der Statuszeile
    /// (`held`), bleibt er stehen. Liefert die Sekunden bis dahin. Fehler (`message`) bleiben.
    pub(crate) fn expire_info(&mut self, now: f64, held: bool) -> Option<f64> {
        /// Lesezeit je Zeichen.
        const READ_S: f64 = 0.08;
        let Some(info) = &self.info else {
            self.info_until = None;
            return None;
        };
        let until = match &self.info_until {
            Some((text, until)) if text == info => *until,
            _ => now + (info.chars().count() as f64 * READ_S).max(crate::plugin_status::SHOWN_S),
        };
        let until = if held {
            until.max(now + crate::plugin_status::HOLD_S)
        } else {
            until
        };
        if until <= now {
            self.info = None;
            self.info_until = None;
            return None;
        }
        self.info_until = Some((info.clone(), until));
        Some(until - now)
    }

    /// Benennt den Körper `index` um: eine Kopie selbst, sonst das Feature, das den Namen trägt.
    pub fn rename_body(&mut self, index: usize, name: &str) -> Result<(), String> {
        let Some(r) = self.bodies.get(index).map(|b| b.source) else {
            return self.fail(tr!("state-body-not-found"));
        };
        self.rename_body_ref(r, name)
    }

    /// Wie [`AppState::rename_body`] für einen Körper, der nicht sichtbar sein muss.
    pub fn rename_body_ref(&mut self, r: BodyRef, name: &str) -> Result<(), String> {
        let before = self.snapshot();
        let renamed = self.document.rename_body(r, name);
        self.show_new_names(renamed)?;
        self.cut_after_rename(before);
        Ok(())
    }

    /// Nach einem Umbenennen: die Körpernamen nachziehen oder den Fehler melden.
    fn show_new_names(&mut self, renamed: Result<(), FeatureError>) -> Result<(), String> {
        match renamed {
            Ok(()) => {
                for i in 0..self.bodies.len() {
                    if let Some(n) = self.document.body_display_name(self.bodies[i].source) {
                        self.bodies[i].name = n;
                    }
                }
                Ok(())
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Vor einer Änderung am Dokument aus dem Feature-Baum (R12): Betrifft sie die geöffnete
    /// Skizze selbst (`target`), bleibt alles unverändert und die Meldung bittet, die Skizze
    /// zuerst zu beenden; sonst wird eine offene Skizze beendet und ihr Entwurf übernommen.
    pub fn end_sketch_for(&mut self, target: Option<FeatureId>) -> Result<(), String> {
        if target.is_some() && target == self.open_sketch_id() {
            return self.fail(tr!("state-end-sketch-first"));
        }
        self.close_sketch_as_step()
    }

    /// Beendet eine offene Skizze vor einer anderen Handlung: Das Fertigstellen ist ein eigener
    /// Schritt.
    pub(crate) fn close_sketch_as_step(&mut self) -> Result<(), String> {
        let open = self.sketch_session.is_some();
        self.try_close_sketch()?;
        if open && self.sketch_session.is_none() {
            self.step_cuts.push(StepCut {
                state: self.snapshot(),
                renamed_from: None,
            });
        }
        Ok(())
    }

    /// Vor dem Löschen von `id`: Eine offene Skizze, die dabei mitgelöscht wird, wird verworfen
    /// (siehe [`AppState::forget_deleted`]); jede andere wird beendet und übernommen.
    /// Bleibt die Skizze offen (Entwurf abgelehnt), liefert es den Fehler.
    pub(crate) fn end_sketch_before_delete(&mut self, id: FeatureId) -> Result<(), String> {
        if let Some(open) = self.open_sketch_id()
            && (open == id || self.document.dependents(id).contains(&open))
        {
            return Ok(());
        }
        self.close_sketch_as_step()
    }

    /// Löscht ein Feature, von dem nichts abhängt. Hängen andere Features davon ab, bleibt
    /// alles unverändert und der Fehlertext nennt die abhängigen Features. Eine offene Skizze
    /// wird vorher beendet, außer sie selbst wird gelöscht.
    pub fn delete_feature(&mut self, id: FeatureId) -> Result<(), String> {
        if self.document.feature(id).is_some() {
            self.end_sketch_before_delete(id)?;
        }
        match self.document.delete(id) {
            Ok(()) => {
                self.forget_deleted();
                self.refresh();
                Ok(())
            }
            Err(FeatureError::HasDependents(ids)) => {
                let name = self
                    .document
                    .feature(id)
                    .map_or_else(String::new, |f| f.name.clone());
                let names: Vec<String> = ids
                    .iter()
                    .filter_map(|d| self.document.feature(FeatureId(*d)))
                    .map(|f| tr!("tree-quoted-name", name = &f.name))
                    .collect();
                self.fail(tr!(
                    "state-delete-blocked",
                    name = name,
                    list = names.join(", ")
                ))
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Löscht ein Feature samt allen abhängigen Features; liefert die entfernten Ids. Eine
    /// offene Skizze wird vorher beendet, außer sie wird mitgelöscht.
    pub fn delete_feature_with_dependents(
        &mut self,
        id: FeatureId,
    ) -> Result<Vec<FeatureId>, String> {
        if self.document.feature(id).is_some() {
            self.end_sketch_before_delete(id)?;
        }
        match self.document.delete_with_dependents(id) {
            Ok(removed) => {
                self.forget_deleted();
                self.refresh();
                Ok(removed)
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Löscht das Feature, das den Körper erzeugt hat, samt seiner Verschiebungen. Bauen
    /// andere Features darauf auf, bleibt alles unverändert und die Meldung nennt sie (in der
    /// Oberfläche läuft Löschen über den Feature-Baum mit Rückfrage). Eine offene Skizze wird
    /// vorher beendet. Eine von mehreren Kopien eines Schritts wird nur entfernt
    /// ([`crate::body_delete`]).
    pub fn delete_body(&mut self, index: usize) -> Result<(), String> {
        let Some(r) = self.bodies.get(index).map(|b| b.source) else {
            return self.fail(tr!("state-body-not-found"));
        };
        // Beim Übernehmen des Entwurfs kann sich die Körperliste ändern.
        self.close_sketch_as_step()?;
        let Some(id) = self.body_index(r).and_then(|i| self.naming_feature(i)) else {
            return self.fail(tr!("state-body-not-found"));
        };
        if !crate::body_delete::split(self, &[r]).remove.is_empty() {
            return self.remove_body_refs(&[r]);
        }
        let doc = &self.document;
        let only_moves = doc.dependents(id).iter().all(|d| {
            doc.feature(*d).is_some_and(|f| match &f.kind {
                FeatureKind::Move { .. } => true,
                // Bewegt der Schritt noch andere Körper, baut mehr als dieser darauf auf.
                FeatureKind::MoveBodies(m) => {
                    m.bodies.iter().all(|b| doc.naming_origin(*b).feature == id)
                }
                FeatureKind::ScaleBodies(s) => {
                    s.bodies.iter().all(|b| doc.naming_origin(*b).feature == id)
                }
                _ => false,
            })
        });
        if only_moves {
            self.delete_feature_with_dependents(id).map(|_| ())
        } else {
            self.delete_feature(id)
        }
    }

    /// Netz, Masse und Hülle eines sichtbaren Körpers berechnen.
    fn make_body(
        &self,
        kind: BodyKind,
        name: String,
        source: BodyRef,
        solid: Solid,
    ) -> Result<Body, String> {
        let mesh = self.mesh_of(&solid)?;
        let mass = mass_properties(&mesh);
        let bounds = bounds_of(&mesh);
        let exact_bounds = exact_bounds(&solid, &mesh.positions, &self.kernel.tolerance);
        let mesh_inexact = !mesh.inexact_faces.is_empty() || !is_watertight(&mesh, WATERTIGHT_EPS);
        let stamp = body_stamp(&mesh, &solid);
        let pick_index = Arc::new(planora_render::PickBvh::build(&mesh));
        let edge_boxes = Arc::new(planora_render::EdgeBoxes::build(&mesh));
        Ok(Body {
            name,
            kind,
            source,
            solid: Arc::new(solid),
            stamp,
            mesh,
            mesh_tolerance: self.chord_tolerance,
            pick_index,
            edge_boxes,
            mass,
            bounds,
            exact_bounds,
            mesh_inexact,
            mesh_report: None,
            mesh_origin: None,
            preview: false,
        })
    }

    fn mesh_of(&self, solid: &Solid) -> Result<Mesh, String> {
        tessellate(
            solid,
            &TessellationOptions {
                chord_tolerance: self.chord_tolerance,
            },
        )
        .map_err(|e| tr!("state-tessellation-failed", error = e.to_string()))
    }

    /// Die Flächen der Körper, die Plug-ins hervorheben ([`AppState::plugin_highlight`]; Körper
    /// nach Ersteller, [`planora_feature::Document::body_creator`]). Netz-Körper haben keine
    /// Flächen im Kernel und bleiben ohne Markierung.
    pub fn plugin_marks(&self) -> Vec<Pick> {
        let hovered = self.model_pick.as_ref().and_then(|p| p.body_hover);
        if self.plugin_highlight.is_empty() && hovered.is_none() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (j, b) in self.bodies.iter().enumerate() {
            if b.kind == BodyKind::Mesh
                || self.is_body_hidden(j)
                || !{
                    let creator = self.document.body_creator(b.source);
                    self.plugin_highlight.contains(&creator) || hovered == Some(creator)
                }
            {
                continue;
            }
            out.extend(
                b.solid
                    .faces
                    .iter()
                    .map(|(face, _)| Pick::Face(FaceRef { body: j, face })),
            );
        }
        out
    }

    /// Das Aussehen je Körper für die Szene (Erscheinungsbild §8, Ruling R5), im Vorrang:
    /// Flächen-Überschreibung ([`Document::body_face_appearances`]), Körper-Überschreibung
    /// ([`Document::body_appearance`]), die Farbe des Plug-ins, das den Körper angelegt hat
    /// ([`planora_feature::PluginBody::color`], folgt Verschieben und Verrechnen über
    /// [`Document::body_creator`], ohne Glanz wie bisher), Farbe und Glanz des Materials
    /// ([`Document::body_material`]), sonst die Vorgabe (`None`: graublau ohne Glanz). Im
    /// Skizzen-Modus gedämpft wie die übrigen Flächenfarben.
    pub(crate) fn body_styles(&self) -> Vec<BodyStyle> {
        let dim = self.sketch_session.is_some();
        let doc = &self.document;
        let look = |a: &planora_material::Appearance| {
            (
                planora_material::color_rgba(a.color),
                planora_render::gloss_value(a.gloss),
            )
        };
        // Nur Körper mit Flächen-Überschreibungen lösen Flächenmarken auf.
        let with_faces: std::collections::HashSet<planora_drawing::BodyKey> =
            doc.appearances().faces.iter().map(|f| f.body).collect();
        // Rote scharfe Kanten gelten nur für den Stand der Körperliste, für den sie gerechnet sind.
        let sharp =
            (self.sharp_edges.revision == self.bodies_revision).then_some(&self.sharp_edges.bodies);
        self.bodies
            .iter()
            .enumerate()
            .map(|(j, b)| {
                let key = doc.body_key(b.source);
                let plugin = doc
                    .plugin_body(doc.body_creator(b.source))
                    .and_then(|p| p.color)
                    .map(|c| {
                        // Die Szene zeichnet Körper deckend: der Alphawert des Plug-ins gilt nicht.
                        let mut rgba = crate::plugin_look::rgba(c);
                        rgba[3] = 1.0;
                        (rgba, 0.0)
                    });
                let material = plugin.or_else(|| {
                    doc.body_material(key).map(|m| {
                        (
                            planora_material::color_rgba(m.color),
                            planora_render::gloss_value(m.gloss),
                        )
                    })
                });
                let body = doc.body_appearance(key).map(|a| look(&a));
                let faces = if with_faces.contains(&key) {
                    doc.body_face_appearances(key, &b.solid)
                        .into_iter()
                        .map(|(f, a)| {
                            let (c, g) = look(&a);
                            (f, c, g)
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let mut style = BodyStyle::layered(material, body, faces);
                // Netzkörper füllt der Querschnitt nur, wenn das Netz geschlossen und vollständig
                // gezeigt ist; sonst blendet er sie nur aus.
                style.no_cap = b.kind == BodyKind::Mesh && !mesh_cap_allowed(b);
                let sharp_edges = sharp.and_then(|s| s.iter().find(|(i, _)| *i == j));
                if let Some((_, edges)) = sharp_edges {
                    style.edges = edges
                        .iter()
                        .map(|&e| (e, planora_render::analysis::SHARP_EDGE_COLOR))
                        .collect();
                }
                if self.tool_marks.bodies.contains(&b.source) {
                    let red = crate::theme::sketch_colors(self.dark).cut_tool;
                    let red = crate::sketch_view::stroke_rgba(red);
                    style.base = Some((red, 0.0));
                    style.faces.clear();
                    // Bündig zum Ziel bliebe sonst dessen Auswahlfarbe stehen.
                    style.front = true;
                }
                style.marks = self.tool_face_colors(j);
                if dim { style.dimmed() } else { style }
            })
            .collect()
    }

    /// Farben der bei „Fläche teilen“ und „Körper teilen“ gewählten Flächen des Körpers `body`
    /// (T-A20): zu teilende Flächen blau, ihre Werkzeuge hell violett (eine Fläche in beiden
    /// Feldern bleibt blau); Werkzeuge, die einen Körper trennen, rot.
    fn tool_face_colors(&self, body: usize) -> Vec<(Id<Face>, [f32; 4])> {
        let col = crate::theme::sketch_colors(self.dark);
        let Some(targets) = &self.tool_marks.split_faces else {
            let red = crate::sketch_view::stroke_rgba(col.cut_tool);
            let cut = self.tool_marks.cut.iter().filter_map(|m| match *m {
                IncludePick::Face(b, face) if b == body => Some((face, red)),
                _ => None,
            });
            return cut.collect();
        };
        let marks = self.dialog_marks.iter().filter_map(|m| match *m {
            IncludePick::Face(b, face) if b == body => {
                let own = targets.contains(m);
                let c = if own {
                    col.split_target
                } else {
                    col.split_tool
                };
                Some((face, crate::sketch_view::stroke_rgba(c)))
            }
            _ => None,
        });
        marks.collect()
    }

    /// Alle Flächen der rot gezeigten Werkzeugkörper: Sie bleiben auch stehen, wo die Vorschau
    /// den Körper ersetzt.
    fn tool_faces(&self) -> impl Iterator<Item = Pick> + '_ {
        let bodies = self.bodies.iter().enumerate();
        bodies
            .filter(|(_, b)| self.tool_marks.bodies.contains(&b.source))
            .flat_map(|(body, b)| {
                let faces = b.solid.faces.iter();
                faces.map(move |(face, _)| Pick::Face(planora_render::FaceRef { body, face }))
            })
    }

    /// Baut die Szene neu, wenn sich die Aussehens-Daten des Dokuments (Material-Kopien,
    /// Standard, Zuweisungen, Erscheinungsbilder) seit dem letzten Bau geändert haben (je Bild
    /// vom Viewport aufgerufen; Zuweisen und Entfernen bauen die Szene nicht selbst). Günstig:
    /// verglichen wird nur nach einer Änderung am Dokument ([`Document::edit_count`]), und dann
    /// nur, was das Aussehen bestimmt; Analysen etwa bauen nichts neu.
    pub fn sync_scene_styles(&mut self) {
        let edits = self.document.edit_count();
        if edits == self.scene_look.edits {
            return;
        }
        if self.scene_look.matches(&self.document) {
            self.scene_look.edits = edits;
        } else {
            self.rebuild_scene();
        }
    }

    /// Hervorhebung (Hover, Auswahl) und markierte Kanten und Flächen der Szene; dieselben
    /// nimmt die Zebra-Analyse ([`crate::zebra::sync`]). Markiert sind auch alle Flächen des
    /// Körpers, auf den gerade ein Material gezogen wird, und bei mindestens zwei gewählten
    /// Körpern alle Flächen jedes gewählten Körpers (Z-10b-3: der ganze Körper leuchtet, nicht
    /// nur sein Umriss; Netzkörper ohne Flächen zeigen weiter den Umriss).
    pub fn scene_marks(&self) -> (Highlight, Vec<Pick>) {
        let highlight = Highlight {
            hover: self.hover,
            selected: self.selection.items().into(),
            // Vorschau einer laufenden Ziehauswahl in der Hover-Farbe (TP 8).
            previews: self.drag_preview().into(),
        };
        let mut marked: Vec<Pick> = self.marked_edges.iter().map(|e| Pick::Edge(*e)).collect();
        // Flächen und Kanten, die ein offener Dialog gewählt hat (Task H3).
        marked.extend(self.dialog_marks.iter().filter_map(|m| match *m {
            IncludePick::Face(body, face) => Some(Pick::Face(FaceRef { body, face })),
            IncludePick::Edge(body, edge) => Some(Pick::Edge(EdgeRef { body, edge })),
            _ => None,
        }));
        marked.extend(self.plugin_marks());
        let key = self.body_mark_key();
        for b in key.drop.into_iter().chain(key.selected) {
            marked.extend(self.body_face_picks(b));
        }
        (highlight, marked)
    }

    /// Hat der Körper `b` Flächen des Kerns (Volumenkörper; Netzkörper nicht)?
    pub fn body_has_faces(&self, b: usize) -> bool {
        self.bodies
            .get(b)
            .is_some_and(|body| body.solid.faces.iter().next().is_some())
    }

    /// Alle Flächen des Körpers `b` als Auswahl der Ansicht (leer bei Netzkörpern).
    fn body_face_picks(&self, b: usize) -> Vec<Pick> {
        self.bodies.get(b).map_or_else(Vec::new, |body| {
            body.solid
                .faces
                .iter()
                .map(|(face, _)| Pick::Face(FaceRef { body: b, face }))
                .collect()
        })
    }

    /// Welche Körper die Szene ganz färbt: das Ziel beim Ziehen eines Materials und die
    /// Mehrfachauswahl ganzer Körper (ab zwei Körpern; gewählte Flächen färben ihren Körper
    /// nicht), je nur Körper mit Flächen.
    fn body_mark_key(&self) -> BodyMarkKey {
        let sel = self.whole_body_selection();
        BodyMarkKey {
            drop: self.material_drop.filter(|&b| self.body_has_faces(b)),
            selected: if sel.len() >= 2 {
                sel.into_iter()
                    .filter(|&b| self.body_has_faces(b))
                    .collect()
            } else {
                Vec::new()
            },
            preview_hidden: self
                .extrude_preview
                .as_ref()
                .filter(|p| p.error().is_none())
                .map(|p| p.hidden().to_vec())
                .unwrap_or_default(),
        }
    }

    /// Baut die Szene neu, wenn sich die ganz gefärbten Körper geändert haben (je Bild aus der
    /// Ansicht): beim Ziehen also nur, wenn ein anderer Körper unter dem Zeiger liegt.
    pub fn sync_body_marks(&mut self) {
        if self.body_mark_key() != self.scene_body_marks {
            self.rebuild_scene();
        }
    }

    /// Baut die Szene neu. Die Zebra-Analyse baut sie nicht: das macht [`crate::zebra::sync`]
    /// je Bild.
    pub fn rebuild_scene(&mut self) {
        // Ausgeblendete Körper behalten ihren Platz (die Indizes der Auswahl bleiben gültig),
        // tragen aber kein Netz bei.
        let empty = Mesh::default();
        let (highlight, marked) = self.scene_marks();
        // Ein von der Vorschau ersetzter Körper wird nicht gezeichnet; nur seine gewählten,
        // überfahrenen, markierten und in der Vorschau einer Ziehauswahl stehenden Flächen und
        // Kanten bleiben als Hervorhebung stehen.
        let picks: HashSet<Pick> = highlight
            .hover
            .into_iter()
            .chain(highlight.selected.iter().copied())
            .chain(highlight.previews.iter().copied())
            .chain(marked.iter().copied())
            .chain(self.tool_faces())
            .collect();
        let only: Vec<Option<Mesh>> = self
            .bodies
            .iter()
            .enumerate()
            .map(|(j, b)| {
                (!self.is_body_hidden(j) && self.preview_hides(j))
                    .then(|| highlight_only(&b.mesh, j, &picks))
            })
            .collect();
        let meshes: Vec<&Mesh> = self
            .bodies
            .iter()
            .enumerate()
            .map(|(j, b)| match (&only[j], self.is_body_hidden(j)) {
                (_, true) => &empty,
                (Some(m), false) => m,
                (None, false) => &b.mesh,
            })
            .collect();
        self.scene_body_marks = self.body_mark_key();
        let styles = self.body_styles();
        self.scene_look = SceneLook::of(&self.document);
        self.scene = Arc::new(build_scene_view(
            &meshes,
            &highlight,
            &marked,
            &styles,
            &self.scene_palette(),
            self.active_wireframe(),
        ));
        self.scene_version = next_scene_version();
    }

    /// Wie [`AppState::frame_all`], nur für die Körper `indices` (Indizes in `bodies`; unbekannte
    /// zählen nicht). Ohne einen solchen Körper bleibt die Kamera, wie sie ist.
    pub fn frame_bodies(&mut self, indices: &[usize]) {
        let mut iter = indices
            .iter()
            .filter_map(|&i| self.bodies.get(i))
            .map(|b| b.bounds);
        let Some(first) = iter.next() else {
            return;
        };
        let (min, max) = iter.fold(first, |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
        self.camera_mut().frame_bounds(to_vec3(min), to_vec3(max));
    }

    /// Richtet die Kamera auf alle Körper aus (ohne Körper: Standardansicht auf den Ursprung).
    pub fn frame_all(&mut self) {
        let (min, max) = self.frame_all_bounds();
        self.camera_mut().frame_bounds(min, max);
    }

    /// Der Quader, den [`Self::frame_all`] einpasst: alle Körper, ohne Körper ein Würfel um den
    /// Ursprung.
    fn frame_all_bounds(&self) -> (Vec3, Vec3) {
        let mut iter = self.bodies.iter().map(|b| b.bounds);
        let Some(first) = iter.next() else {
            return (Vec3::splat(-25.0), Vec3::splat(25.0));
        };
        let (min, max) = iter.fold(first, |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
        (
            Vec3::new(min.x as f32, min.y as f32, min.z as f32),
            Vec3::new(max.x as f32, max.y as f32, max.z as f32),
        )
    }

    pub fn set_hover(&mut self, hover: Option<Pick>) {
        if self.hover != hover {
            self.hover = hover;
            self.rebuild_scene();
        }
    }

    /// Das Hauptelement der Auswahl (zuletzt hinzugefügt), mit dem alle Befehle mit einem
    /// einzelnen Element arbeiten.
    pub fn primary_pick(&self) -> Option<Pick> {
        self.selection.primary()
    }

    /// Ersetzt die Auswahl durch höchstens ein Element (einfacher Klick oder Aufheben).
    pub fn set_selection(&mut self, selection: Option<Pick>) {
        let mut next = Selection::new();
        next.set_single(selection);
        self.replace_selection(next);
    }

    /// Wendet ein Klick- oder Fensterergebnis nach `mode` auf die Auswahl an (TP 8): ersetzen,
    /// hinzufügen (Umschalt) oder umschalten (Strg). `selected_body`/`selected_feature` folgen
    /// dem Hauptelement wie bei [`AppState::set_selection`]. Wird die Auswahl dadurch leer (Strg
    /// schaltet das letzte Element heraus, Klick ins Leere oder Fenster ohne Treffer beim
    /// Ersetzen), ist wie in Fusion auch kein Körper mehr gewählt, und eine aus der Auswahl
    /// stammende Ebene, Achse oder Leinwand ist es im Baum auch nicht mehr (Handtest-Befund 3).
    pub fn apply_selection(&mut self, picks: &[Pick], mode: SelectMode) {
        let mut next = self.selection.clone();
        next.apply(picks, mode);
        let emptied = next.is_empty() && !self.selection.is_empty();
        let feature = match self.selection.primary() {
            Some(
                Pick::Plane(id)
                | Pick::Axis(id)
                | Pick::Point(id)
                | Pick::Ucs(id)
                | Pick::Canvas(id),
            ) => Some(id),
            _ => None,
        };
        // Mit Strg oder Umschalt bleiben die im Baum gewählten Skizzen dabei (4832).
        let sketches = match mode {
            SelectMode::Replace => Vec::new(),
            _ => self.browser_sketch_selection(),
        };
        self.replace_selection(next);
        self.choose_browser_sketches(sketches);
        if emptied {
            self.selected_body = None;
            self.body_anchor = Some(None);
            if feature.is_some() && self.selected_feature == feature {
                self.selected_feature = None;
            }
        }
    }

    /// Setzt die Auswahl auf `next`; leitet `selected_body`/`selected_feature` aus dem neuen
    /// Hauptelement ab, wenn sich die Auswahl ändert, und baut dann die Szene neu.
    fn replace_selection(&mut self, next: Selection) {
        self.selected_analysis = None;
        // Jede Wahl in der Ansicht (auch ihr Aufheben) verdrängt die Skizzengruppe (Skizzen 11b);
        // die Gruppenzeile setzt ihre Wahl erst danach.
        self.browser_group = None;
        if self.selection != next {
            self.selection = next;
            // Eine Ebene, Achse oder Leinwand wählt ihr Feature (wie ein Klick im Browser),
            // alles andere den Körper.
            match self.selection.primary() {
                Some(
                    Pick::Plane(id)
                    | Pick::Axis(id)
                    | Pick::Point(id)
                    | Pick::Ucs(id)
                    | Pick::Canvas(id),
                ) => {
                    self.selected_feature = Some(id);
                    self.selected_body = None;
                }
                Some(p) => {
                    self.selected_feature = None;
                    self.selected_body = pick_body(p);
                }
                None => {}
            }
            self.rebuild_scene();
        }
        // Ein neuer Stand der Auswahl beginnt eine neue Körperliste (R4).
        self.body_anchor = Some(self.selected_body);
    }

    /// Markiert die Kante `e` (mit `chain_marking` ihre Tangentenkette). Ohne `extend` ersetzt
    /// die Gruppe die Markierung (dieselbe Gruppe noch einmal: leeren); mit `extend` kommt sie
    /// dazu oder wird entfernt, wenn sie schon ganz markiert ist. Kanten eines anderen Körpers
    /// ersetzen die Markierung.
    pub fn toggle_edge_mark(&mut self, e: EdgeRef, extend: bool) {
        // Unbekannter Körper oder unbekannte Kante: nichts ändern (bestehende Markierung bleibt).
        let Some(b) = self.bodies.get(e.body) else {
            return;
        };
        if b.solid.edges.get(e.edge).is_none() {
            return;
        }
        let group: Vec<EdgeRef> = if self.chain_marking {
            planora_kernel::blend::chain::tangent_chain(&b.solid, e.edge)
                .into_iter()
                .map(|edge| EdgeRef { body: e.body, edge })
                .collect()
        } else {
            vec![e]
        };
        let all_marked = group.iter().all(|g| self.marked_edges.contains(g));
        if !extend || self.marked_edges.iter().any(|m| m.body != e.body) {
            self.marked_edges = if all_marked && self.marked_edges.len() == group.len() {
                Vec::new()
            } else {
                group
            };
        } else if all_marked {
            self.marked_edges.retain(|m| !group.contains(m));
        } else {
            for g in group {
                if !self.marked_edges.contains(&g) {
                    self.marked_edges.push(g);
                }
            }
        }
        // Ein Kantenklick ist eine einfache Wahl: Die Mehrfachauswahl verfällt (R4).
        self.clear_body_selection_list();
        self.selected_body = Some(e.body);
        self.rebuild_scene();
    }

    /// Schaltet die Tangentenkette beim Markieren um. Wird sie eingeschaltet, werden die schon
    /// markierten Kanten sofort um ihre Ketten ergänzt (die Vorschau gleicht dem, was der Kernel
    /// rechnet); beim Ausschalten bleibt die Markierung, wie sie ist.
    pub fn set_chain_marking(&mut self, on: bool) {
        let turned_on = on && !self.chain_marking;
        self.chain_marking = on;
        if !turned_on || self.marked_edges.is_empty() {
            return;
        }
        let mut all = self.marked_edges.clone();
        for m in &self.marked_edges {
            let Some(b) = self.bodies.get(m.body) else {
                continue;
            };
            for edge in planora_kernel::blend::chain::tangent_chain(&b.solid, m.edge) {
                let r = EdgeRef { body: m.body, edge };
                if !all.contains(&r) {
                    all.push(r);
                }
            }
        }
        if all.len() != self.marked_edges.len() {
            self.marked_edges = all;
            self.rebuild_scene();
        }
    }

    /// Löscht die Markierung.
    pub fn clear_edge_marks(&mut self) {
        if !self.marked_edges.is_empty() {
            self.marked_edges.clear();
            self.rebuild_scene();
        }
    }

    /// Was liegt unter dem Mauszeiger? `cursor` in Pixeln (Ursprung oben links) im Viewport der Größe `viewport`.
    /// Kanten haben Vorrang, wenn sie nahe genug und nicht verdeckt sind. Konstruktionsebenen
    /// zählen mit, Eckpunkte nicht ([`AppState::pick_with`] mit [`PickFilter::SELECT`]).
    pub fn pick(&self, cursor: Vec2, viewport: Vec2) -> Option<Pick> {
        self.pick_with(cursor, viewport, PickFilter::SELECT)
    }

    /// Wie [`AppState::pick`] mit der Kamera `cam` eines Ansichtsfensters statt der aktiven.
    pub fn pick_in(&self, cam: &OrbitCamera, cursor: Vec2, viewport: Vec2) -> Option<Pick> {
        self.pick_with_in(cam, cursor, viewport, PickFilter::SELECT)
    }

    /// Was ein Klick in der 3D-Ansicht trifft: beim Markieren von Kanten (Dialoge Abrunden und
    /// Fase, [`AppState::edge_picking`]) nur Flächen und Kanten, damit keine Ebene die Kanten
    /// dahinter verdeckt; sonst wie [`AppState::pick`].
    pub fn view_pick(&self, cursor: Vec2, viewport: Vec2) -> Option<Pick> {
        let filter = if self.edge_picking {
            PickFilter::GEOMETRY
        } else {
            PickFilter::SELECT
        };
        self.pick_with(cursor, viewport, filter)
    }

    /// Wird die Ebene `id` hervorgehoben gezeichnet? Gewählt in der Ansicht, im Browser
    /// (`selected_feature`) oder unter dem Mauszeiger.
    pub fn plane_highlighted(&self, id: FeatureId) -> bool {
        let this = Some(Pick::Plane(id));
        this.is_some_and(|p| self.selection.contains(&p) || self.is_hovered(&p))
            || self.selected_feature == Some(id)
            || self.dialog_marked(&IncludePick::Plane(planora_feature::PlaneId::Feature(id)))
    }

    /// Hat ein Feld des offenen Dialogs `pick` gewählt ([`AppState::dialog_marks`])?
    pub fn dialog_marked(&self, pick: &IncludePick) -> bool {
        self.dialog_marks.contains(pick)
    }

    /// Setzt die Hervorhebungsliste der Ansicht ([`AppState::dialog_marks`]); baut die Szene nur
    /// neu, wenn sich etwas geändert hat.
    pub fn set_dialog_marks(&mut self, marks: Vec<IncludePick>) {
        self.set_dialog_marks_with(marks, ToolMarks::default());
    }

    /// Wie [`Self::set_dialog_marks`], dazu die rot gezeigten Werkzeuge.
    pub fn set_dialog_marks_with(&mut self, marks: Vec<IncludePick>, tools: ToolMarks) {
        if self.dialog_marks != marks || self.tool_marks != tools {
            self.dialog_marks = marks;
            self.tool_marks = tools;
            self.rebuild_scene();
        }
    }

    /// Wie [`AppState::pick`], mit Wahl, was zählt ([`PickFilter`]). Reihenfolge:
    /// Konstruktionspunkt, Ursprung eines Benutzerkoordinatensystems (beide mit `filter.points`),
    /// Eckpunkt (mit `filter.vertices`), Mitte und dann Pfeil eines Dreibeins (beide mit
    /// `filter.ucs`), Kante (mit `filter.edges`), Skizze, Konstruktions- und Kinderachse (mit
    /// `filter.axes`), dann das Vordere aus Fläche und Ebene (eine ausgeschaltete Fläche
    /// ergibt nichts, verdeckt aber weiter). Punkte, Ursprünge und Dreibeine zählen nur, wenn sie
    /// auch gezeichnet sind ([`AppState::point_unoccluded`]). Ob eine Ebene
    /// Ecken und Kanten dahinter verdeckt, hängt vom Filter ab: bei `planes: true` verdeckt sie
    /// wie eine Fläche (liegt eine Fläche näher, gewinnt diese); mit `planes: false` (etwa
    /// `PickFilter::VERTICES`) zählen Ebenen nicht und verdecken nichts. Bei Slice und
    /// Querschnitt ([`AppState::active_cuts`]) zählt von den Körpern nur, was keiner der beiden
    /// wegschneidet.
    pub fn pick_with(&self, cursor: Vec2, viewport: Vec2, filter: PickFilter) -> Option<Pick> {
        self.pick_with_in(self.camera(), cursor, viewport, filter)
    }

    /// Wie [`AppState::pick_with`] mit der Kamera `cam` eines Ansichtsfensters statt der
    /// aktiven.
    pub fn pick_with_in(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        filter: PickFilter,
    ) -> Option<Pick> {
        self.pick_placed_in(cam, cursor, viewport, filter)
            .map(|(pick, _)| pick)
    }

    /// Wie [`AppState::pick_with_in`]; dazu, ob der Körper des Treffers an seiner Stelle in der
    /// Vorschau getroffen ist ([`AppState::placed_pick`]).
    pub(crate) fn pick_placed_in(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        filter: PickFilter,
    ) -> Option<(Pick, bool)> {
        self.pick_within(cam, cursor, viewport, filter, PICK_EDGE_PX)
    }

    /// Wie [`AppState::pick_placed_in`] mit der Fangweite `edge_px` für Kanten.
    pub(crate) fn pick_within(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        filter: PickFilter,
        edge_px: f32,
    ) -> Option<(Pick, bool)> {
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return None;
        }
        let nearest_face = self.nearest_face_placed(cam, cursor, viewport);
        // Slice und Querschnitt: weggeschnittene Kanten(-teile) und Ecken zählen nicht und
        // verdrängen keine sichtbaren (die Flächen schon in `nearest_face_hit`).
        let cuts = self.active_cuts_for(cam);
        let nearest_plane = if filter.planes {
            self.nearest_plane_hit(cam, cursor, viewport)
        } else {
            None
        };
        let plane_distance = nearest_plane.map(|(_, d)| d as f32);
        let occluder = match (nearest_face.map(|(_, _, h)| h.distance), plane_distance) {
            (Some(f), Some(p)) => Some(f.min(p)),
            (f, p) => f.or(p),
        };

        // Gesperrte Körper („Nicht auswählbar“, Spec §8) zählen wie ausgeblendete: Der Klick geht
        // auf das Nächste dahinter (auch `nearest_face_hit` übergeht sie).
        let shown = || {
            self.bodies
                .iter()
                .enumerate()
                .filter(|(j, _)| self.is_body_pickable(*j))
        };
        // Kanten und Ecken eines Körpers in der Vorschau: mit der ebenso zurückbewegten Kamera
        // gegen sein unbewegtes Netz.
        let placed = self.placed_pick();
        let at_place =
            |j: usize, moved: bool| crate::move_triad::places(placed.as_ref(), j).contains(&moved);
        let views: Vec<(bool, OrbitCamera, planora_render::Cuts)> =
            std::iter::once((false, *cam, cuts))
                .chain(
                    placed
                        .as_ref()
                        .map(|p| (true, cam.moved(&p.back), cuts.moved(&p.back))),
                )
                .collect();
        let in_front =
            |t: f64| occluder.is_none_or(|o| self.axis_in_front(cam, t, f64::from(o), viewport));
        // Konstruktionspunkt (TP 7 E2): wie ein Eckpunkt nach Pixelabstand, noch vor den Ecken
        // und Kanten (ein Punkt auf einer Körperecke oder -kante bleibt wählbar, Handtest
        // 2026-12-21); was Fläche oder Ebene verdeckt, zählt nicht.
        if filter.points {
            let points = self.point_markers().into_iter();
            let points = points.map(|(id, p, _)| (Pick::Point(id), p));
            // Danach der eingeblendete Ursprung eines BKS.
            let origins = self.ucs_origins().into_iter();
            let origins = origins.map(|(id, p, _)| (Pick::UcsPart(id, UcsPart::Origin), p));
            let hit = self
                .nearest_point_hit(cam, cursor, viewport, points)
                .filter(|(_, t)| in_front(*t))
                .or_else(|| {
                    self.nearest_point_hit(cam, cursor, viewport, origins)
                        .filter(|(_, t)| in_front(*t))
                });
            if let Some((pick, _)) = hit {
                return Some((pick, false));
            }
        }
        if filter.vertices {
            let mut best: Option<(Pick, bool, f32)> = None;
            for (moved, cam, cuts) in &views {
                let meshes: Vec<(usize, &Mesh, &planora_render::EdgeBoxes)> = shown()
                    .filter(|(j, _)| at_place(*j, *moved))
                    .map(|(j, b)| (j, &b.mesh, &*b.edge_boxes))
                    .collect();
                let hit = pick_vertex_boxed(
                    &meshes,
                    cam,
                    viewport,
                    cursor,
                    PICK_VERTEX_PX,
                    occluder,
                    *cuts,
                );
                let Some((body, edge, end)) = hit else {
                    continue;
                };
                // Nur zwischen beiden Lagen zählt der Abstand noch einmal.
                let away = self
                    .edge_end(body, edge, end)
                    .and_then(|p| cam.project(p.as_vec3(), viewport))
                    .map_or(0.0, |s| s.distance(cursor));
                if best.is_none_or(|(_, _, d)| away < d) {
                    best = Some((Pick::Vertex { body, edge, end }, *moved, away));
                }
            }
            if let Some((pick, moved, _)) = best {
                return Some((pick, moved));
            }
        }
        // Dreibein (TP 7 E3): nach den Ecken, denn ein BKS sitzt meist genau auf einer und die
        // Ecke soll erreichbar bleiben; vor den Kanten, denn dort liegen dann seine Pfeile.
        if filter.ucs {
            let ucs = self.ucs_markers();
            let centers = ucs.iter().map(|(id, f, _)| (Pick::Ucs(*id), f.origin));
            let hit = self
                .nearest_point_hit(cam, cursor, viewport, centers)
                .filter(|(_, t)| in_front(*t))
                .or_else(|| {
                    self.nearest_arrow_hit(cam, cursor, viewport, &ucs)
                        .filter(|(_, t)| in_front(*t))
                });
            if let Some((pick, _)) = hit {
                return Some((pick, false));
            }
        }
        let mut edge_hits: Vec<(usize, bool, planora_render::EdgeHit)> = Vec::new();
        for (body, b) in shown().filter(|_| filter.edges) {
            for (moved, cam, cuts) in &views {
                if !at_place(body, *moved) {
                    continue;
                }
                if let Some(hit) = pick_edge_boxed(
                    &b.mesh,
                    &b.edge_boxes,
                    cam,
                    viewport,
                    cursor,
                    edge_px,
                    occluder,
                    *cuts,
                ) {
                    edge_hits.push((body, *moved, hit));
                }
            }
        }
        let spot = |(_, _, h): &(usize, bool, planora_render::EdgeHit)| (h.pixel_distance, h.depth);
        let best_edge = planora_render::frontmost(edge_hits, spot, cam, viewport);
        if let Some((body, moved, hit)) = best_edge {
            let edge = hit.edge;
            return Some((Pick::Edge(EdgeRef { body, edge }), moved));
        }
        // Skizzenpunkt, dann Skizzenkurve einer fertigen, sichtbaren Skizze (Skizzen 12); was ein
        // Körper verdeckt, zählt nicht.
        if filter.sketch_points || filter.sketch_curves {
            let map = crate::sketch_view::Mapper {
                camera: *cam,
                frame: planora_math::Frame::WORLD,
                rect: egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(viewport.x, viewport.y),
                ),
            };
            if let Some(hit) = crate::sketch_view::finished_sketch_under(
                self,
                &map,
                egui::pos2(cursor.x, cursor.y),
                cuts,
                filter.sketch_points,
                filter.sketch_curves,
            ) {
                return Some((hit, false));
            }
        }
        // Konstruktionsachse (TP 5c), Kinderachse eines BKS (TP 7 E3): wie eine Kante nach
        // Pixelabstand, was Fläche oder Ebene verdeckt, zählt nicht.
        if (filter.axes || filter.ucs_axes)
            && let Some((pick, t)) = self.nearest_axis_hit(cam, cursor, viewport, filter.axes)
            && in_front(t)
        {
            return Some((pick, false));
        }
        match (nearest_face, nearest_plane) {
            (Some((_, _, f)), Some((pick, p))) if p < f.distance as f64 => Some((pick, false)),
            (None, Some((pick, _))) => Some((pick, false)),
            (face, _) => face.filter(|_| filter.faces).map(|(body, moved, hit)| {
                let face = hit.face;
                (Pick::Face(FaceRef { body, face }), moved)
            }),
        }
    }

    /// Lage des Anfangs bzw. Endes der Kante `edge` im Dokument.
    fn edge_end(&self, body: usize, edge: Id<Edge>, end: bool) -> Option<DVec3> {
        let solid = &self.bodies.get(body)?.solid;
        let e = solid.edges.get(edge)?;
        let v = if end { e.end } else { e.start };
        Some(solid.vertices.get(v)?.point)
    }

    /// Die vorderste gezeichnete Konstruktionsebene oder Kinderebene eines BKS unter dem Zeiger
    /// und die Strahllänge bis zu ihr (gleiches Maß wie [`planora_render::FaceHit::distance`]).
    /// Gesperrte Ebenen und BKS zählen nicht (Spec §8).
    pub(crate) fn nearest_plane_hit(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<(Pick, f64)> {
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let ray = Ray {
            origin: origin.as_dvec3(),
            dir: dir.as_dvec3(),
        };
        let planes = self.plane_rects().into_iter();
        let children = self.ucs_plane_rects().into_iter();
        planes
            .map(|(id, rect)| (Pick::Plane(id), rect))
            .chain(children.map(|(id, p, rect)| (Pick::UcsPart(id, UcsPart::Plane(p)), rect)))
            .filter(|(pick, _)| !self.is_pick_locked(pick))
            .filter_map(|(pick, rect)| pick_plane(&ray, &rect).map(|t| (pick, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Die vorderste sichtbare Konstruktionsachse (nur mit `construction`) oder Achse eines BKS
    /// unter dem Zeiger und die Strahllänge bis dorthin.
    fn nearest_axis_hit(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        construction: bool,
    ) -> Option<(Pick, f64)> {
        let axes = construction.then(|| self.axis_segments());
        let axes = axes.into_iter().flatten();
        let axes = axes.map(|(id, a, b, _)| (Pick::Axis(id), a, b));
        let children = self.ucs_axis_segments().into_iter();
        let children = children.map(|(id, x, a, b)| (Pick::UcsPart(id, UcsPart::Axis(x)), a, b));
        self.line_hits(cam, cursor, viewport, axes.chain(children))
            .min_by(|x, y| x.1.total_cmp(&y.1))
    }

    /// Der vorderste Pfeil der Dreibeine `ucs` ([`AppState::ucs_markers`]) unter dem Zeiger und
    /// die Strahllänge bis dorthin, um den Versatz näher, um den er gezeichnet wird
    /// ([`ucs_pick_lift`]). Bei verdecktem Ursprung ist das Dreibein nicht gezeichnet und zählt
    /// nicht.
    fn nearest_arrow_hit(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        ucs: &[(FeatureId, Frame, bool)],
    ) -> Option<(Pick, f64)> {
        ucs.iter()
            .filter_map(|(id, frame, _)| {
                let tips = self.ucs_arrow_tips(cam, frame, viewport)?;
                let arrows = tips
                    .map(|tip| (Pick::Ucs(*id), frame.origin, tip))
                    .into_iter();
                let hit = self
                    .line_hits(cam, cursor, viewport, arrows)
                    .min_by(|x, y| x.1.total_cmp(&y.1))?;
                // Der Strahl gegen die Körper ist teuer: erst nach dem Treffer.
                let lift = ucs_pick_lift(cam, hit.1);
                self.point_unoccluded(cam, frame.origin, viewport)
                    .then_some((hit.0, hit.1 - lift))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
    }

    /// Die Strecken aus `lines` unter dem Zeiger (höchstens [`AXIS_PICK_PX`] Bildpunkte daneben)
    /// und die Strahllänge bis zu ihnen.
    fn line_hits(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        lines: impl Iterator<Item = (Pick, DVec3, DVec3)>,
    ) -> impl Iterator<Item = (Pick, f64)> {
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let ray = Ray {
            origin: origin.as_dvec3(),
            dir: dir.as_dvec3(),
        };
        // Gesperrte Achsen, Dreibeine und BKS-Kinder (Spec §8) zählen nicht.
        lines
            .filter(move |(pick, ..)| !self.is_pick_locked(pick))
            .filter_map(move |(pick, a, b)| {
                // Tiefe der Strecke unter dem Zeiger bestimmen, dort das Weltmaß der Pixel nehmen.
                let t0 = pick_axis(&ray, a, b, 1e30)?;
                let per_px = self.world_per_px(cam, ray.origin + ray.dir * t0, viewport)?;
                pick_axis(&ray, a, b, AXIS_PICK_PX * per_px).map(|t| (pick, t))
            })
    }

    /// Liegt die Achse in der Strahltiefe `t` nicht hinter dem Verdecker in der Tiefe `o`? Mit
    /// derselben Toleranz wie bei Kanten (relativ, plus die Pixelweite in der Tiefe), damit eine
    /// Achse auf einer Körperfläche oder in einer sichtbaren Ebene wählbar bleibt.
    /// Relativ zählt der Abstand vom Auge ([`OrbitCamera::eye_depth`]: parallel vom virtuellen
    /// Auge, nicht vom weit entfernten Strahlursprung).
    fn axis_in_front(&self, cam: &OrbitCamera, t: f64, o: f64, viewport: Vec2) -> bool {
        let depth = cam.eye_depth(o);
        let pixel_world = f64::from(cam.world_per_pixel(depth as f32, viewport.y));
        t <= o + 1.0e-3 * depth.abs() + 2.0 * AXIS_PICK_PX * pixel_world + 0.01
    }

    /// Weltmaß eines Bildpunkts quer zum Blick an der Stelle `p`; `None` hinter der Kamera.
    fn world_per_px(&self, cam: &OrbitCamera, p: DVec3, viewport: Vec2) -> Option<f64> {
        let s = cam.project(p.as_vec3(), viewport)?;
        let ndc = Vec2::new(
            2.0 * (s.x + 1.0) / viewport.x - 1.0,
            1.0 - 2.0 * s.y / viewport.y,
        );
        let (o, d) = cam.ray(ndc);
        let u = (p - o.as_dvec3()).cross(d.as_dvec3()).length();
        (u.is_finite() && u > 0.0).then_some(u)
    }

    /// Halbe Anzeigelänge einer Achse ohne begrenzte Quelle und halbe Kante der Kinderebenen
    /// eines BKS.
    pub(crate) fn axis_half(&self) -> f64 {
        planora_feature::plane_rect::plane_half_for_bounds(
            self.bodies
                .iter()
                .enumerate()
                .filter(|(j, _)| !self.is_body_hidden(*j))
                .map(|(_, b)| b.bounds),
        )
    }

    /// Die Strecke, als die eine berechnete Achse `line` gezeichnet wird (Vorschau des Fensters
    /// einer Achse, noch ohne Feature); `None`, wenn sie nicht endlich ist.
    pub fn axis_display(&self, line: &planora_feature::AxisLine) -> Option<(DVec3, DVec3)> {
        let (a, b) = planora_feature::display_segment(line, self.axis_half());
        (a.is_finite() && b.is_finite()).then_some((a, b))
    }

    /// Die Strecke, als die die Konstruktionsachse `id` gezeichnet und angeklickt wird
    /// ([`planora_feature::display_segment`]); `None` für unterdrückte, fehlerhafte und
    /// zurückgerollte Achsen und andere Features.
    pub fn axis_segment(&self, id: FeatureId) -> Option<(DVec3, DVec3)> {
        if !self.document.is_active(id) {
            return None;
        }
        let line = self.document.axis_line(id)?;
        let (a, b) = planora_feature::display_segment(&line, self.axis_half());
        (a.is_finite() && b.is_finite()).then_some((a, b))
    }

    /// Alle sichtbaren, berechneten Konstruktionsachsen in der Reihenfolge des Verlaufs mit
    /// ihrer Anzeigestrecke und ob sie hervorgehoben sind ([`AppState::axis_highlighted`]);
    /// die gerade bearbeitete ([`AppState::construct_editing`]) fehlt.
    pub fn axis_segments(&self) -> Vec<(FeatureId, DVec3, DVec3, bool)> {
        self.document
            .features()
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Axis(_)))
            .filter(|f| !self.feature_hidden_in_view(f.id))
            .filter(|f| self.construct_editing != Some(f.id))
            .filter_map(|f| {
                let (a, b) = self.axis_segment(f.id)?;
                Some((f.id, a, b, self.axis_highlighted(f.id)))
            })
            .chain(self.copies_in_view().filter_map(|(id, geom)| {
                matches!(geom, ConstructionGeom::Axis(_)).then_some(())?;
                let (a, b) = self.axis_segment(id)?;
                Some((id, a, b, self.axis_highlighted(id)))
            }))
            .collect()
    }

    /// Wird die Achse `id` hervorgehoben gezeichnet? Gewählt in der Ansicht, im Browser
    /// (`selected_feature`), unter dem Mauszeiger oder in einem Feld eines offenen Dialogs (etwa
    /// „Kurven“ von „Auf Fläche projizieren“, [`AppState::dialog_marked`]).
    pub fn axis_highlighted(&self, id: FeatureId) -> bool {
        let this = Pick::Axis(id);
        self.selection.contains(&this)
            || self.is_hovered(&this)
            || self.selected_feature == Some(id)
            || self.dialog_marked(&IncludePick::ConstructionAxis(id))
    }

    /// Alle sichtbaren, berechneten Konstruktionspunkte (TP 7 E2) in der Reihenfolge des
    /// Verlaufs mit ihrer Lage und ob sie hervorgehoben sind ([`AppState::point_highlighted`]);
    /// ausgeblendete, unterdrückte, zurückgerollte, fehlerhafte und die gerade bearbeitete
    /// ([`AppState::construct_editing`]) fehlen.
    pub fn point_markers(&self) -> Vec<(FeatureId, DVec3, bool)> {
        // „Konstruktionspunkte“ der Objektsichtbarkeit aus: keiner.
        if !self.object_visibility.construction_points {
            return Vec::new();
        }
        // Je Bild gerufen: ein Durchlauf, keine Suche je Punkt (`feature`, `index_of`). Ein Punkt
        // sitzt im Ordner „Konstruktion“ (`is_feature_hidden`).
        let v = self.document.visibility();
        let marker = self.document.marker();
        self.document
            .features()
            .iter()
            .enumerate()
            .filter(|(i, f)| *i < marker && matches!(f.kind, FeatureKind::Point(_)))
            .filter(|(_, f)| {
                !(v.folders.planes || v.features.contains(&f.id) || self.layer_hides_feature(f.id))
            })
            .filter(|(_, f)| self.construct_editing != Some(f.id))
            .filter_map(|(_, f)| {
                let p = f.point_pos()?;
                p.is_finite()
                    .then(|| (f.id, p, self.point_highlighted(f.id)))
            })
            .chain(self.copies_in_view().filter_map(|(id, geom)| match geom {
                ConstructionGeom::Point(p) if p.is_finite() => {
                    Some((id, p, self.point_highlighted(id)))
                }
                _ => None,
            }))
            .collect()
    }

    /// Wird der Konstruktionspunkt `id` hervorgehoben gezeichnet? Gewählt in der Ansicht, im
    /// Browser (`selected_feature`), in einem Feld des offenen Dialogs („Auf Fläche
    /// projizieren“) oder unter dem Mauszeiger.
    pub fn point_highlighted(&self, id: FeatureId) -> bool {
        let this = Pick::Point(id);
        self.selection.contains(&this)
            || self.is_hovered(&this)
            || self.selected_feature == Some(id)
            || self.dialog_marked(&IncludePick::ConstructionPoint(id))
    }

    /// Liegt der Konstruktionspunkt `p` frei vor den Körpern? Ein Strahl durch seinen Bildpunkt
    /// trifft keine Fläche deutlich vor ihm (Toleranz wie beim Wählen, [`Self::axis_in_front`]).
    /// Das Symbol wird nur dann gezeichnet, dafür ohne Verdeckung durch die eigene Fläche
    /// (Handtest 2026-12-21). `cam` ist die Kamera des Fensters, `viewport` in logischen Punkten.
    pub fn point_unoccluded(&self, cam: &OrbitCamera, p: DVec3, viewport: Vec2) -> bool {
        let Some(s) = cam.project(p.as_vec3(), viewport) else {
            return false;
        };
        let ndc = Vec2::new(2.0 * s.x / viewport.x - 1.0, 1.0 - 2.0 * s.y / viewport.y);
        let (origin, dir) = cam.ray(ndc);
        let t = (p - origin.as_dvec3()).dot(dir.as_dvec3());
        self.nearest_face_along(origin, dir, self.active_cuts_for(cam))
            .is_none_or(|(_, h)| self.axis_in_front(cam, t, f64::from(h.distance), viewport))
    }

    /// Alle sichtbaren, berechneten Benutzerkoordinatensysteme (TP 7 E3) in der Reihenfolge des
    /// Verlaufs mit ihrer Lage und ob ihr Dreibein hervorgehoben ist (gewählt in der Ansicht oder
    /// im Browser, unter dem Mauszeiger). Es fehlen dieselben wie bei
    /// [`AppState::point_markers`]; mit einem BKS fehlen auch seine Kinder.
    pub fn ucs_markers(&self) -> Vec<(FeatureId, Frame, bool)> {
        // „Benutzerkoordinatensysteme“ der Objektsichtbarkeit aus: keins, also auch kein Kind.
        if !self.object_visibility.ucs {
            return Vec::new();
        }
        let marker = self.document.marker();
        self.document
            .features()
            .iter()
            .enumerate()
            .filter(|(i, f)| *i < marker && matches!(f.kind, FeatureKind::Ucs(_)))
            .filter(|(_, f)| !self.feature_hidden_in_view(f.id))
            .filter(|(_, f)| self.construct_editing != Some(f.id))
            .filter_map(|(_, f)| {
                let frame = f.ucs_frame()?;
                let this = Pick::Ucs(f.id);
                let lit = self.selection.contains(&this)
                    || self.is_hovered(&this)
                    || self.selected_feature == Some(f.id);
                frame.origin.is_finite().then_some((f.id, frame, lit))
            })
            .collect()
    }

    /// Die Spitzen der drei Pfeile (X, Y, Z) des Dreibeins im System `frame`:
    /// [`UCS_ARROW_PX`] Bildpunkte lang, wenn sie quer zum Blick stehen; `None` hinter der Kamera.
    /// `viewport` in logischen Punkten.
    pub fn ucs_arrow_tips(
        &self,
        cam: &OrbitCamera,
        frame: &Frame,
        viewport: Vec2,
    ) -> Option<[DVec3; 3]> {
        let len = self.world_per_px(cam, frame.origin, viewport)? * UCS_ARROW_PX;
        Some([frame.x, frame.y, frame.z].map(|d| frame.origin + d * len))
    }

    /// Die eingeblendeten Kinder der sichtbaren Benutzerkoordinatensysteme mit der Lage des BKS;
    /// die Objektsichtbarkeit behandelt sie wie Konstruktionsebenen, -achsen und -punkte.
    fn shown_ucs_parts(&self) -> Vec<(FeatureId, UcsPart, Frame)> {
        // Dazu Punkt und Achsen des Ursprungs.
        let world = |part: &UcsPart| {
            self.is_ucs_part_shown(crate::ucs_part::ORIGIN, *part) && self.ucs_part_allowed(*part)
        };
        let world = UcsPart::ALL.into_iter().filter(world);
        let world = world.map(|part| (crate::ucs_part::ORIGIN, part, Frame::WORLD));
        // Je Bild gerufen: ohne eingeschaltetes Kind nichts suchen.
        let shown = &self.document.visibility().ucs_parts;
        if shown.is_empty() {
            return world.collect();
        }
        self.ucs_markers()
            .into_iter()
            .flat_map(|(id, frame, _)| {
                let parts = shown
                    .iter()
                    .filter(move |(of, part)| *of == id && self.ucs_part_allowed(*part));
                parts.map(move |(_, part)| (id, *part, frame))
            })
            .chain(world)
            .collect()
    }

    /// Eingeblendete Ursprünge der BKS mit ihrer Lage und ob sie hervorgehoben sind; gezeichnet
    /// und angeklickt wie Konstruktionspunkte.
    pub fn ucs_origins(&self) -> Vec<(FeatureId, DVec3, bool)> {
        self.shown_ucs_parts()
            .into_iter()
            .filter(|(_, part, _)| *part == UcsPart::Origin)
            .map(|(id, part, f)| (id, f.origin, self.ucs_part_highlighted(id, part)))
            .collect()
    }

    /// Eingeblendete Kinderachsen der BKS als Strecken, so lang wie Konstruktionsachsen ohne
    /// begrenzte Quelle und mittig auf dem Ursprung des BKS.
    pub fn ucs_axis_segments(&self) -> Vec<(FeatureId, StdAxis, DVec3, DVec3)> {
        self.shown_ucs_parts()
            .into_iter()
            .filter_map(|(id, part, frame)| {
                let UcsPart::Axis(axis) = part else {
                    return None;
                };
                let line = planora_feature::AxisLine {
                    point: frame.origin,
                    dir: planora_feature::ucs::child_axis(&frame, axis),
                    span: None,
                };
                let (a, b) = self.axis_display(&line)?;
                Some((id, axis, a, b))
            })
            .collect()
    }

    /// Eingeblendete Kinderebenen der BKS als Rechtecke, siehe [`AppState::ucs_plane_rect`].
    pub fn ucs_plane_rects(&self) -> Vec<(FeatureId, StandardPlane, PlaneRect)> {
        self.shown_ucs_parts()
            .into_iter()
            .filter_map(|(id, part, frame)| {
                let UcsPart::Plane(plane) = part else {
                    return None;
                };
                Some((id, plane, self.ucs_plane_rect_in(&frame, plane)?))
            })
            .collect()
    }

    /// Rechteck der Kinderebene `plane` des BKS `id`: so groß wie eine Konstruktionsebene, mittig
    /// auf dem Ursprung des BKS (dieselbe Regel wie „3D-Geometrie einbeziehen“); `None`, wenn das
    /// BKS nicht berechnet ist. Fragt nicht nach dem Auge.
    pub fn ucs_plane_rect(&self, id: FeatureId, plane: StandardPlane) -> Option<PlaneRect> {
        if !self.document.is_active(id) {
            return None;
        }
        self.ucs_plane_rect_in(&self.document.ucs_frame(id)?, plane)
    }

    /// Wie [`AppState::ucs_plane_rect`] für das schon bekannte System `ucs` des BKS.
    fn ucs_plane_rect_in(&self, ucs: &Frame, plane: StandardPlane) -> Option<PlaneRect> {
        let frame = planora_feature::ucs::child_plane(ucs, plane);
        let rect = planora_feature::plane_extent::ucs_plane_extent(&frame, self.axis_half());
        (frame.origin.is_finite() && rect.half.is_finite()).then_some(rect_of(rect))
    }

    /// Wird das Kind `part` des BKS `id` hervorgehoben gezeichnet? Gewählt (Ansicht oder Baum),
    /// unter dem Mauszeiger oder in einem Feld des offenen Dialogs.
    pub fn ucs_part_highlighted(&self, id: FeatureId, part: UcsPart) -> bool {
        let this = Pick::UcsPart(id, part);
        self.selection.contains(&this)
            || self.is_hovered(&this)
            || self.dialog_marked(&crate::ucs_part::include_pick(id, part))
    }

    /// Der Punkt aus `points`, dessen Symbol dem Zeiger am nächsten liegt (höchstens
    /// [`PICK_VERTEX_PX`] Bildpunkte entfernt; nach Bildabstand, nicht nach Tiefe), und die
    /// Strahllänge bis zu ihm. Verdeckte Punkte ([`AppState::point_unoccluded`]) zählen nicht.
    fn nearest_point_hit(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        points: impl Iterator<Item = (Pick, DVec3)>,
    ) -> Option<(Pick, f64)> {
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let (origin, dir) = (origin.as_dvec3(), dir.as_dvec3());
        // Gesperrte Punkte und BKS (Spec §8) zählen nicht.
        points
            .filter(|(pick, _)| !self.is_pick_locked(pick))
            .filter_map(|(pick, p)| {
                let s = cam.project(p.as_vec3(), viewport)?;
                let d = (s - cursor).length();
                // Verdeckt ist er nicht gezeichnet, auch wenn der Zeiger neben dem Körper steht.
                (d <= PICK_VERTEX_PX && self.point_unoccluded(cam, p, viewport))
                    .then(|| (pick, d, (p - origin).dot(dir)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(pick, _, t)| (pick, t))
    }

    /// Alle gezeichneten Konstruktionsebenen in der Reihenfolge des Verlaufs (siehe
    /// [`AppState::plane_rect`]); im Baum ausgeblendete und die gerade bearbeitete
    /// ([`AppState::construct_editing`]) fehlen.
    pub fn plane_rects(&self) -> Vec<(FeatureId, PlaneRect)> {
        self.document
            .features()
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Plane(_)))
            .filter(|f| !self.feature_hidden_in_view(f.id))
            .filter(|f| self.construct_editing != Some(f.id))
            .map(|f| f.id)
            .chain(
                self.copies_in_view().filter_map(|(id, geom)| {
                    matches!(geom, ConstructionGeom::Plane(_)).then_some(id)
                }),
            )
            .filter_map(|id| self.plane_rect(id).map(|r| (id, r)))
            .collect()
    }

    /// Die eingeblendeten Grundebenen als Rechtecke im Ursprung, so groß wie
    /// Konstruktionsebenen ([`AppState::plane_rect_for`]). In einem Wahlmodus ohne Fenster
    /// ([`PendingPick`]: „Skizze erstellen“, „Skizzenebene neu festlegen“) alle drei, auch
    /// ausgeblendete, wie in Fusion; die Sichtbarkeit im Dokument bleibt dabei unverändert.
    pub fn origin_plane_rects(&self) -> Vec<(StandardPlane, PlaneRect)> {
        // Im Wahlmodus alle drei, auch beim Wählen einer Zugrichtung (10g).
        let picking = self.pending_pick.is_some() || crate::pull_pick::picking_direction(self);
        [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ]
            .into_iter()
            .filter(|p| picking || self.origin_plane_in_view(*p))
            .filter_map(|p| self.origin_plane_rect(p).map(|r| (p, r)))
            .collect()
    }

    /// Rechteck der Grundebene `p`, auch wenn sie ausgeblendet ist.
    pub(crate) fn origin_plane_rect(&self, p: StandardPlane) -> Option<PlaneRect> {
        Some(rect_of(planora_feature::plane_extent::origin_plane_extent(
            p,
        )))
    }

    /// Die vorderste gezeichnete Grundebene unter dem Zeiger, für die `keep` gilt, und die
    /// Strahllänge bis zu ihr (wie [`Self::nearest_plane_hit`]).
    pub(crate) fn nearest_origin_hit_where(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        keep: impl Fn(StandardPlane) -> bool,
    ) -> Option<(StandardPlane, f64)> {
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let ray = Ray {
            origin: origin.as_dvec3(),
            dir: dir.as_dvec3(),
        };
        self.origin_plane_rects()
            .into_iter()
            .filter(|(p, _)| keep(*p))
            .filter_map(|(p, rect)| pick_plane(&ray, &rect).map(|t| (p, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Setzt Werkzeug, Filter und Priorität und merkt die Änderung für alle Tabs vor.
    pub fn set_tools(&mut self, tools: SelectionTools) {
        if self.tools != tools {
            self.tools = tools;
            self.tools_changed = true;
        }
    }

    /// Was ein Klick oder Hover der normalen Auswahl in der 3D-Ansicht trifft: wie
    /// [`Self::view_click_at`], aber nach dem Auswahlfilter und der Priorität des Nutzers
    /// ([`Self::tools`]). Ausgeschaltete Arten verdecken weiter; bei „Körper“ wird ein Treffer
    /// auf Fläche oder Kante zum ganzen Körper. Beim Markieren von Kanten (Dialoge) gilt der
    /// Filter nicht.
    pub fn select_click_at(
        &self,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<crate::plane_dialog::PlaneClick> {
        self.select_click_at_in(self.camera(), cursor, viewport)
    }

    /// Wie [`Self::select_click_at`] mit der Kamera `cam` eines Ansichtsfensters statt der
    /// aktiven (Hover im Fenster unter dem Zeiger).
    pub fn select_click_at_in(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<crate::plane_dialog::PlaneClick> {
        use crate::plane_dialog::PlaneClick;
        if self.edge_picking {
            let filter = PickFilter::GEOMETRY;
            return self.plane_click_at_in(cam, cursor, viewport, filter);
        }
        let filter = self.tools.filter;
        match self.plane_click_at_in(cam, cursor, viewport, filter.to_pick_filter())? {
            // Netzkörper nur unter ihrem eigenen Filter (wie beim Fenster).
            PlaneClick::View(p)
                if !filter.mesh_bodies && pick_body(p).is_some_and(|b| self.is_mesh(b)) =>
            {
                None
            }
            PlaneClick::View(p) => filter.resolve(p).map(PlaneClick::View),
            standard => filter.construction.then_some(standard),
        }
    }

    /// Was ein Klick in der normalen Auswahl trifft: wie [`Self::view_pick`], dazu die
    /// eingeblendeten Grundebenen ([`Self::plane_click_at`]; beim Markieren von Kanten nicht).
    pub fn view_click_at(
        &self,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<crate::plane_dialog::PlaneClick> {
        self.view_click_at_in(self.camera(), cursor, viewport)
    }

    /// Wie [`Self::view_click_at`] mit der Kamera `cam` eines Ansichtsfensters.
    pub fn view_click_at_in(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<crate::plane_dialog::PlaneClick> {
        let filter = if self.edge_picking {
            PickFilter::GEOMETRY
        } else {
            PickFilter::SELECT
        };
        self.plane_click_at_in(cam, cursor, viewport, filter)
    }

    /// Was ein Klick in einem Wahlmodus (Ebenen-Fenster, „Skizzenebene neu festlegen“) trifft:
    /// wie [`Self::pick_with`], dazu bei `filter.planes` die eingeblendeten Grundebenen. Eine
    /// Grundebene gewinnt, wenn nichts davor liegt (Ecken und Kanten gehen immer vor).
    pub fn plane_click_at(
        &self,
        cursor: Vec2,
        viewport: Vec2,
        filter: PickFilter,
    ) -> Option<crate::plane_dialog::PlaneClick> {
        self.plane_click_at_in(self.camera(), cursor, viewport, filter)
    }

    /// Wie [`Self::plane_click_at`] mit der Kamera `cam` eines Ansichtsfensters.
    pub fn plane_click_at_in(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
        filter: PickFilter,
    ) -> Option<crate::plane_dialog::PlaneClick> {
        use crate::plane_dialog::PlaneClick;
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return None;
        }
        let hit = self.pick_with_in(cam, cursor, viewport, filter);
        // Eine nur für den Wahlmodus eingeblendete Grundebene (im Baum ausgeblendet) steht hinter
        // jedem anderen Treffer zurück, auch hinter einer sichtbaren Grundebene: Sie geht durch
        // das Modell und soll nichts dahinter verdecken. Sie zählt nur ohne anderen Treffer.
        // Ausnahme ist die Wahl der Skizzenebene (wie Fusion): Dort sind die Grundebenen das
        // Angebot, und die vordere gewinnt gegen Fläche oder Ebene dahinter.
        let shown = filter
            .planes
            .then(|| {
                self.nearest_origin_hit_where(cam, cursor, viewport, |p| {
                    self.origin_plane_in_view(p)
                })
            })
            .flatten();
        // Abstand des anderen Treffers; Ecken und Kanten liegen vorn.
        let front = || match hit {
            None => None,
            Some(Pick::Face(_)) => self
                .nearest_face_hit(cam, cursor, viewport)
                .map(|(_, f)| f.distance as f64),
            Some(Pick::Plane(_) | Pick::UcsPart(_, UcsPart::Plane(_))) => self
                .nearest_plane_hit(cam, cursor, viewport)
                .map(|(_, d)| d),
            Some(_) => Some(f64::NEG_INFINITY),
        };
        let Some((plane, t)) = shown else {
            if !filter.planes || hit.is_some() && self.pending_pick.is_none() {
                return hit.map(PlaneClick::View);
            }
            let offered = self
                .nearest_origin_hit_where(cam, cursor, viewport, |p| !self.origin_plane_in_view(p));
            // Liegt eine Fläche in der Grundebene, bleibt es bei der Fläche.
            return match (offered, hit) {
                (Some((_, t)), Some(h)) if front().is_none_or(|d| d <= t + 1e-4 * t.abs()) => {
                    Some(PlaneClick::View(h))
                }
                (Some((p, _)), _) => Some(PlaneClick::Standard(p)),
                (None, h) => h.map(PlaneClick::View),
            };
        };
        match (hit, front()) {
            (Some(h), Some(d)) if d <= t => Some(PlaneClick::View(h)),
            _ => Some(PlaneClick::Standard(plane)),
        }
    }

    /// Strahllänge bis zum Treffer `click` unter dem Zeiger (wie in [`Self::plane_click_at`]):
    /// Ecken und Kanten liegen ganz vorn (`-∞`), ohne Treffer `None`.
    pub(crate) fn click_distance(
        &self,
        cursor: Vec2,
        viewport: Vec2,
        click: Option<crate::plane_dialog::PlaneClick>,
    ) -> Option<f64> {
        use crate::plane_dialog::PlaneClick;
        match click? {
            PlaneClick::Standard(p) => self
                .nearest_origin_hit_where(self.camera(), cursor, viewport, |q| q == p)
                .map(|(_, t)| t),
            PlaneClick::View(Pick::Face(_)) => self
                .nearest_face_hit(self.camera(), cursor, viewport)
                .map(|(_, f)| f64::from(f.distance)),
            PlaneClick::View(Pick::Plane(_) | Pick::UcsPart(_, UcsPart::Plane(_))) => self
                .nearest_plane_hit(self.camera(), cursor, viewport)
                .map(|(_, d)| d),
            PlaneClick::View(_) => Some(f64::NEG_INFINITY),
        }
    }

    /// Rechteck, als das die Konstruktionsebene `id` gezeichnet und angeklickt wird (Skizzen 6);
    /// `None` für unterdrückte, fehlerhafte und zurückgerollte Ebenen und andere Features.
    /// Lage und Größe wie in Fusion ([`planora_feature::plane_extent`]).
    pub fn plane_rect(&self, id: FeatureId) -> Option<PlaneRect> {
        if id.copy_number().is_some() {
            return self.copied_plane_rect(id);
        }
        let Some(FeatureKind::Plane(pf)) = self.document.feature(id).map(|f| &f.kind) else {
            return None;
        };
        if !self.document.is_active(id) {
            return None;
        }
        let rect = self.document.plane_extent(id, &|| self.axis_half())?;
        Some(self.sized(rect_of(rect), pf.size))
    }

    /// Wie [`AppState::plane_rect_for`] mit der Anzeigegröße `size` (TP 7, Spec 5.3):
    /// „Erweitert“ füllt die Ansicht. Die halbe Kante ist dann der Abstand der Kamera zum Ziel
    /// mal tan(fov/2) mal Seitenverhältnis, mindestens die Standard-Halbkante. Nur die Anzeige
    /// ändert sich, nicht die Lage und nicht das Rechteck von „3D-Geometrie einbeziehen“.
    pub fn plane_rect_sized(
        &self,
        def: &PlaneDef,
        frame: Frame,
        size: planora_feature::planes::PlaneSize,
    ) -> Option<PlaneRect> {
        Some(self.sized(self.plane_rect_for(def, frame)?, size))
    }

    /// Das Rechteck in der Anzeigegröße `size` (siehe [`AppState::plane_rect_sized`]).
    fn sized(&self, mut rect: PlaneRect, size: planora_feature::planes::PlaneSize) -> PlaneRect {
        if size == planora_feature::planes::PlaneSize::Extended {
            // Halbe Bildhöhe am Ziel (beide Projektionen: `view_height` wächst mit dem Abstand).
            let c = self.camera();
            let fill = f64::from(c.view_height() * 0.5 * c.aspect.max(1.0));
            if fill.is_finite() {
                rect.half = DVec2::splat(fill.max(rect.half.max_element()));
            }
        }
        rect
    }

    /// Rechteck einer Ebene mit der Definition `def` und der Lage `frame` (wie
    /// [`AppState::plane_rect`]; auch für die Vorschau des Fensters, die noch kein Feature ist).
    pub fn plane_rect_for(&self, def: &PlaneDef, frame: Frame) -> Option<PlaneRect> {
        let rect = planora_feature::plane_extent::plane_extent(
            &self.document,
            def,
            &frame,
            &crate::plane_dialog::solids(self),
            &self.kernel.tolerance,
        );
        (rect.frame.origin.is_finite() && rect.half.is_finite()).then_some(rect_of(rect))
    }

    /// Wie [`AppState::pick`], aber nur Flächen (Kanten zählen nicht): für Schneiden und
    /// Silhouette, die Flächen wählen.
    pub fn pick_face_under(&self, cursor: Vec2, viewport: Vec2) -> Option<FaceRef> {
        self.pick_face_under_in(self.camera(), cursor, viewport)
    }

    /// Wie [`Self::pick_face_under`] mit der Kamera `cam` eines Ansichtsfensters.
    pub fn pick_face_under_in(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<FaceRef> {
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return None;
        }
        self.nearest_face_hit(cam, cursor, viewport)
            .map(|(body, hit)| FaceRef {
                body,
                face: hit.face,
            })
    }

    /// Wie [`AppState::pick_face_under`], dazu die getroffene Stelle in Weltkoordinaten (für den
    /// Punkt der Isokurve, Skizzen 11b).
    pub fn face_point_under(
        &self,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<(usize, Id<Face>, DVec3)> {
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return None;
        }
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = self.camera().ray(ndc);
        let (body, hit) = self.nearest_face_hit(self.camera(), cursor, viewport)?;
        let at = origin.as_dvec3() + dir.as_dvec3() * f64::from(hit.distance);
        Some((body, hit.face, at))
    }

    /// Die vorderste sichtbare Fläche unter dem Zeiger (Index des Körpers und Treffer), auch auf
    /// gesperrten Körpern: für den Drehpunkt der Navigation, der dem Bild folgt.
    pub(crate) fn nearest_shown_face_hit(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<(usize, planora_render::FaceHit)> {
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let shown = (0..self.bodies.len()).filter(|j| !self.is_body_hidden(*j));
        self.nearest_face_in(origin, dir, self.active_cuts_for(cam), shown)
    }

    /// Die vorderste wählbare Fläche unter dem Zeiger (Index des Körpers und Treffer): Gesperrte
    /// Körper („Nicht auswählbar“, Spec §8) sind für jede Wahl durchsichtig.
    pub(crate) fn nearest_face_hit(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<(usize, planora_render::FaceHit)> {
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        self.nearest_face_along(origin, dir, self.active_cuts_for(cam))
    }

    /// Wie [`Self::nearest_face_hit`]; dazu, ob der Körper an seiner Stelle in der Vorschau
    /// getroffen ist ([`AppState::placed_pick`]).
    pub(crate) fn nearest_face_placed(
        &self,
        cam: &OrbitCamera,
        cursor: Vec2,
        viewport: Vec2,
    ) -> Option<(usize, bool, planora_render::FaceHit)> {
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let shown = (0..self.bodies.len()).filter(|j| self.is_body_pickable(*j));
        self.nearest_placed_in(origin, dir, self.active_cuts_for(cam), shown)
    }

    /// Alle Flächen unter dem Zeiger von vorn nach hinten, jede einmal; ausgeblendete, gesperrte
    /// und weggeschnittene zählen nicht.
    pub fn faces_under(&self, cursor: Vec2, viewport: Vec2) -> Vec<crate::hold_menu::Layer> {
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return Vec::new();
        }
        let cam = self.camera();
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let cuts = self.active_cuts_for(cam);
        let mut found: Vec<(f32, crate::hold_menu::Layer)> = Vec::new();
        for body in (0..self.bodies.len()).filter(|j| self.is_body_pickable(*j)) {
            // Jeder Treffer ist der Anfang der Suche nach dem nächsten desselben Körpers.
            let mut start = 0.0f32;
            for _ in 0..MAX_LAYERS {
                let from = origin + dir * start;
                let Some((_, hit)) = self.nearest_face_in(from, dir, cuts, std::iter::once(body))
                else {
                    break;
                };
                let distance = start + hit.distance;
                let face = planora_render::FaceRef {
                    body,
                    face: hit.face,
                };
                if found.iter().all(|(_, l)| l.face != face) {
                    let at = (origin + dir * distance).as_dvec3();
                    let at = DVec3::new(at.x, at.y, at.z);
                    found.push((distance, crate::hold_menu::Layer { face, at }));
                }
                start = distance + (distance * 1e-5).max(1e-3);
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, l)| l).collect()
    }

    /// Strahllänge bis zum ersten Körpertreffer des Strahls `origin` + t · `dir` (derselbe Treffer
    /// wie beim Anklicken von Flächen, auch bei Slice und Querschnitt: Was `cuts` wegschneidet,
    /// zählt nicht; ausgeblendete und gesperrte Körper fehlen). `None`, wenn der Strahl keinen
    /// Körper trifft. Damit prüfen fertige Skizzen und Messen beim Wählen, ob eine Stelle
    /// verdeckt ist: Der Treffer liegt dann vor ihr.
    pub fn body_hit_distance(
        &self,
        origin: DVec3,
        dir: DVec3,
        cuts: planora_render::Cuts,
    ) -> Option<f64> {
        self.nearest_face_along(to_vec3(origin), to_vec3(dir), cuts)
            .map(|(_, h)| f64::from(h.distance))
    }

    /// Wie [`Self::body_hit_distance`], aber nur gegen die Körper `shown` (Indizes, vorab ohne
    /// ausgeblendete): Die Sichtbarkeit je Körper kostet einen Blick ins Dokument, für viele
    /// Strahlen je Bild (Fensterauswahl, TP 8) wird sie einmal vorab bestimmt.
    pub fn body_hit_distance_among(
        &self,
        origin: DVec3,
        dir: DVec3,
        cuts: planora_render::Cuts,
        shown: &[usize],
    ) -> Option<f64> {
        self.nearest_face_in(to_vec3(origin), to_vec3(dir), cuts, shown.iter().copied())
            .map(|(_, h)| f64::from(h.distance))
    }

    /// Die vorderste Fläche, die der Strahl trifft, mit dem Index ihres Körpers; ausgeblendete
    /// und gesperrte Körper zählen nicht (Wahl, Spec §8).
    fn nearest_face_along(
        &self,
        origin: Vec3,
        dir: Vec3,
        cuts: planora_render::Cuts,
    ) -> Option<(usize, planora_render::FaceHit)> {
        let shown = (0..self.bodies.len()).filter(|j| self.is_body_pickable(*j));
        self.nearest_face_in(origin, dir, cuts, shown)
    }

    /// Wie [`Self::nearest_face_along`] über die Körper `bodies`.
    fn nearest_face_in(
        &self,
        origin: Vec3,
        dir: Vec3,
        cuts: planora_render::Cuts,
        bodies: impl Iterator<Item = usize>,
    ) -> Option<(usize, planora_render::FaceHit)> {
        self.nearest_placed_in(origin, dir, cuts, bodies)
            .map(|(body, _, hit)| (body, hit))
    }

    /// Die vorderste Fläche der Körper `bodies` und ob ihr Körper dabei an seiner Stelle in der
    /// Vorschau steht ([`AppState::placed_pick`]; sonst gelten alle, wo das Dokument sie hat).
    fn nearest_placed_in(
        &self,
        origin: Vec3,
        dir: Vec3,
        cuts: planora_render::Cuts,
        bodies: impl Iterator<Item = usize>,
    ) -> Option<(usize, bool, planora_render::FaceHit)> {
        // Slice und Querschnitt: Was sie wegschneiden, zählt nicht; der Strahl beginnt erst dort,
        // wo er ins Sichtbare kommt (knapp davor, so dass Flächen in den Ebenen zählen).
        let skip = cuts.ray_start(origin.as_dvec3(), dir.as_dvec3())?;
        let start = origin + dir * skip;
        // Ein bewegter Körper: der zurückbewegte Strahl gegen sein unbewegtes Netz, die Länge
        // bis zum Treffer ist dieselbe.
        let placed = self.placed_pick();
        let back = placed.as_ref().map_or((start, dir), |p| {
            let from = p.back.transform_point3(start.as_dvec3());
            let along = p.back.transform_vector3(dir.as_dvec3());
            (to_vec3(from), to_vec3(along))
        });
        let mut nearest: Option<(usize, bool, planora_render::FaceHit)> = None;
        for body in bodies {
            let Some(b) = self.bodies.get(body) else {
                continue;
            };
            for &moved in crate::move_triad::places(placed.as_ref(), body) {
                let (from, along) = if moved { back } else { (start, dir) };
                let hit = pick_face_indexed(&b.mesh, &b.pick_index, from, along);
                let Some(mut hit) = hit else {
                    continue;
                };
                hit.distance += skip;
                let at = (origin + dir * hit.distance).as_dvec3();
                if cuts.cuts(at) {
                    continue;
                }
                if nearest.is_none_or(|(_, _, h)| hit.distance < h.distance) {
                    nearest = Some((body, moved, hit));
                }
            }
        }
        nearest
    }
}

/// Was „Projizieren“ in die Skizze legt: eine Kante, eine Fläche (ihre Schleifen) oder einen
/// ganzen Körper; je mit dem Index des Körpers in [`AppState::bodies`]. Dazu (Skizzen 10,
/// Spec 3) eine Kurve einer fertigen Skizze, die im Verlauf vor der offenen steht: Projizieren
/// wirft sie in die Ebene, Schneiden liefert ihre Schnittpunkte mit der Ebene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectTarget {
    Edge(usize, Id<Edge>),
    Face(usize, Id<Face>),
    Body(usize),
    SketchCurve(FeatureId, CurveId),
    /// Eine Achse (nur Projizieren): ihre Strecke fällt in die Skizzenebene.
    Axis(AxisPick),
    /// Eine Körperecke, ein Konstruktionspunkt oder ein Ursprung (nur Projizieren).
    Point(PointPick),
}

/// Ein Punkt als Wahl von „Projizieren“ (O-A7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointPick {
    /// Anfang (`end == false`) oder Ende der Kante `edge`.
    Vertex {
        body: usize,
        edge: Id<Edge>,
        end: bool,
    },
    Construction(FeatureId),
    Ucs(FeatureId),
    /// Der Ursprung.
    Origin,
}

impl From<PointPick> for IncludePick {
    fn from(p: PointPick) -> Self {
        match p {
            PointPick::Vertex { body, edge, end } => IncludePick::Vertex { body, edge, end },
            PointPick::Construction(id) => IncludePick::ConstructionPoint(id),
            PointPick::Ucs(id) => IncludePick::UcsOrigin(id),
            PointPick::Origin => IncludePick::Origin,
        }
    }
}

/// Eine Achse als Wahl von „Projizieren“: Ursprung, BKS oder Konstruktionsachse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisPick {
    Origin(planora_feature::AxisId),
    Ucs(FeatureId, planora_feature::AxisId),
    Construction(FeatureId),
}

impl From<AxisPick> for IncludePick {
    fn from(a: AxisPick) -> Self {
        match a {
            AxisPick::Origin(a) => IncludePick::Axis(a),
            AxisPick::Ucs(id, a) => IncludePick::UcsAxis(id, a),
            AxisPick::Construction(id) => IncludePick::ConstructionAxis(id),
        }
    }
}

/// So viele Treffer je Körper sucht [`AppState::faces_under`] höchstens.
const MAX_LAYERS: usize = 64;

/// Werkzeuge des offenen Fensters, die etwas wegnehmen oder trennen: „Kombinieren“ beim
/// Ausschneiden und „Körper teilen“ zeigen sie wie Fusion rot, „Fläche teilen“ hell violett
/// (T-A20).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolMarks {
    /// Körper, die als Ganzes rot sind.
    pub bodies: Vec<planora_feature::BodyRef>,
    /// Die Ebenen in [`AppState::dialog_marks`] sind Trennebenen.
    pub planes: bool,
    /// „Körper teilen“: die Werkzeuge aus [`AppState::dialog_marks`]; ihre Flächen und
    /// Skizzenkurven sind rot.
    pub cut: Vec<IncludePick>,
    /// „Fläche teilen“: die zu teilenden Flächen (blau). Alles andere in
    /// [`AppState::dialog_marks`] ist dann Werkzeug (hell violett).
    pub split_faces: Option<Vec<IncludePick>>,
}

/// Was „3D-Geometrie einbeziehen“ (Skizzen 10, Spec 5) in die Skizze holt; Körper je mit ihrem
/// Index in [`AppState::bodies`].
#[derive(Clone, Debug, PartialEq)]
pub enum IncludePick {
    /// Eine Körperkante.
    Edge(usize, Id<Edge>),
    /// Alle Randkanten einer Fläche.
    Face(usize, Id<Face>),
    /// Eine Körperecke: Anfang (`end == false`) oder Ende der Kante `edge`.
    Vertex {
        body: usize,
        edge: Id<Edge>,
        end: bool,
    },
    /// Grund- oder Konstruktionsebene oder Ebene eines BKS (vier Randlinien ihres Rechtecks).
    Plane(planora_feature::PlaneId),
    /// Eine Achse des Ursprungs.
    Axis(planora_feature::AxisId),
    /// Eine Konstruktionsachse (Feature); nur das Feld „Achse“ des Drehprofils nimmt sie.
    ConstructionAxis(FeatureId),
    /// Ein Konstruktionspunkt (Feature) vor der Skizze.
    ConstructionPoint(FeatureId),
    /// Eine Achse eines Benutzerkoordinatensystems vor der Skizze (TP 7 E3).
    UcsAxis(FeatureId, planora_feature::AxisId),
    /// Der Ursprung eines Benutzerkoordinatensystems vor der Skizze (TP 7 E3).
    UcsOrigin(FeatureId),
    /// Der Ursprung.
    Origin,
    /// Eine Kurve einer Skizze, die im Verlauf vor der offenen steht.
    SketchCurve { sketch: FeatureId, curve: CurveId },
}

/// Läuft die Strecke `a`–`b` längs des Einheitsvektors `n`?
pub(crate) fn along(a: DVec3, b: DVec3, n: DVec3) -> bool {
    let d = b - a;
    d.length() > 0.0 && d.cross(n).length() <= 1e-9 * d.length()
}

/// Meldung zu einem Fehler des Ebenenschnitts (`section`) oder der Silhouette, mit dem Text des
/// Befehls statt dem des Rechners.
fn section_error(e: &planora_kernel::SectionError, section: bool) -> Msg {
    use planora_kernel::SectionError;
    match (e, section) {
        (SectionError::Unsupported { surface, .. }, true) => crate::msg!(
            "sketch-intersect-unsupported",
            surface = planora_kernel::boolean::surface_label(surface)
        ),
        (SectionError::Unsupported { surface, .. }, false) => crate::msg!(
            "sketch-silhouette-unsupported",
            surface = planora_kernel::boolean::surface_label(surface)
        ),
        (SectionError::Freeform(_), true) => crate::msg!("sketch-intersect-freeform"),
        (SectionError::Freeform(_), false) => crate::msg!("sketch-silhouette-freeform"),
    }
}

/// Nähte von Zylinder, Kegel und Kugel: Kanten, deren Halbkanten alle in derselben Fläche liegen
/// (wie in der Zeichnung). Sie sind keine echten Ränder und werden nicht projiziert. Eine
/// Schlitzkante (TP 5a) liegt zweimal in einer Fläche und noch in den Flächen des anderen
/// Bereichs: Sie ist eine echte Kante.
fn seam_edges(solid: &Solid) -> std::collections::HashSet<Id<Edge>> {
    let mut faces: std::collections::HashMap<Id<Edge>, Vec<Id<Face>>> =
        std::collections::HashMap::new();
    for (fid, face) in solid.faces.iter() {
        for he in std::iter::once(&face.outer)
            .chain(&face.inner)
            .flat_map(|l| &l.half_edges)
        {
            faces.entry(he.edge).or_default().push(fid);
        }
    }
    faces
        .into_iter()
        .filter(|(_, fs)| fs.len() >= 2 && fs.iter().all(|f| *f == fs[0]))
        .map(|(e, _)| e)
        .collect()
}

/// Kanten, die nicht projiziert werden: Nähte und Kanten der Länge 0 von Eckenschleifen (TP 5a).
fn skipped_edges(solid: &Solid) -> std::collections::HashSet<Id<Edge>> {
    let mut out = seam_edges(solid);
    out.extend(
        solid
            .edges
            .iter()
            .filter(|(_, e)| e.is_point())
            .map(|(id, _)| id),
    );
    out
}

/// Die Kanten der Schleifen von `face` (außen, dann die Löcher), ohne Nähte, Kanten der Länge 0
/// und Wiederholung; `None`, wenn es die Fläche nicht gibt.
fn face_edges(solid: &Solid, face: Id<Face>) -> Option<Vec<Id<Edge>>> {
    let f = solid.faces.get(face)?;
    let skipped = skipped_edges(solid);
    let mut out: Vec<Id<Edge>> = Vec::new();
    for he in std::iter::once(&f.outer)
        .chain(&f.inner)
        .flat_map(|l| &l.half_edges)
    {
        if !skipped.contains(&he.edge) && !out.contains(&he.edge) {
            out.push(he.edge);
        }
    }
    Some(out)
}

/// Alle Kanten des Körpers ohne Nähte (auch die zwischen Abschnitten eines modellierten Gewindes) und
/// Kanten der Länge 0.
fn body_edges(solid: &Solid) -> Vec<Id<Edge>> {
    let mut skipped = skipped_edges(solid);
    skipped.extend(planora_kernel::thread_form::thread_seams(solid));
    solid
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|id| !skipped.contains(id))
        .collect()
}

/// Körper einer Auswahl in der Ansicht (Fläche, Kante, Ecke oder ganzer Körper), sonst `None`.
pub fn pick_body_of(p: Pick) -> Option<usize> {
    pick_body(p)
}

/// Index des Körpers, zu dem eine Fläche, Kante oder Ecke gehört, bzw. der gewählte Körper
/// selbst (eine Ebene: `None`).
fn pick_body(p: Pick) -> Option<usize> {
    match p {
        Pick::Face(FaceRef { body, .. })
        | Pick::Edge(EdgeRef { body, .. })
        | Pick::Vertex { body, .. }
        | Pick::Body(body) => Some(body),
        Pick::Plane(_)
        | Pick::Axis(_)
        | Pick::Point(_)
        | Pick::Ucs(_)
        | Pick::UcsPart(..)
        | Pick::SketchCurve { .. }
        | Pick::SketchPoint { .. }
        | Pick::OriginPlane(_)
        | Pick::Canvas(_) => None,
    }
}

/// Vom Netz des Körpers `body` nur die Flächen und Kanten, die `picks` nennen (die Hervorhebung
/// eines von der Vorschau ersetzten Körpers); nennt `picks` den ganzen Körper, alle Flächen.
fn highlight_only(mesh: &Mesh, body: usize, picks: &HashSet<Pick>) -> Mesh {
    let whole = picks.contains(&Pick::Body(body));
    let faces = |f| whole || picks.contains(&Pick::Face(FaceRef { body, face: f }));
    let edges = |e| picks.contains(&Pick::Edge(EdgeRef { body, edge: e }));
    let mut out = Mesh {
        positions: mesh.positions.clone(),
        normals: mesh.normals.clone(),
        uvs: mesh.uvs.clone(),
        ..Mesh::default()
    };
    for r in mesh.face_ranges.iter().filter(|r| faces(r.face)) {
        let (a, n) = (r.first_index as usize, r.index_count as usize);
        out.face_ranges.push(planora_mesh::FaceRange {
            face: r.face,
            first_index: out.indices.len() as u32,
            index_count: r.index_count,
        });
        out.indices.extend_from_slice(&mesh.indices[a..a + n]);
    }
    out.edge_lines = mesh
        .edge_lines
        .iter()
        .filter(|l| edges(l.edge))
        .cloned()
        .collect();
    out
}

fn to_vec3(v: DVec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}

// ---- Skizzen ----------------------------------------------------------------------------------

impl AppState {
    /// Hinweis für die Statuszeile, wenn das Netz eines sichtbaren Körpers ungenau ist oder nur
    /// als Vorschau gezeigt wird: mit dem Namen des Körpers (des gewählten, wenn er betroffen
    /// ist, sonst des ersten). Ändert nichts.
    pub fn mesh_note(&self) -> Option<String> {
        let noted = |b: &&Body| b.mesh_inexact || b.preview;
        let chosen = self
            .selected_body
            .and_then(|i| self.bodies.get(i))
            .filter(noted);
        let body = chosen.or_else(|| self.bodies.iter().find(noted))?;
        let note = if body.preview {
            crate::mesh_body::preview_note()
        } else {
            mesh_note()
        };
        Some(tr!("state-body-note", name = &body.name, note = note))
    }

    /// Fehler als Meldung ablegen und zurückgeben.
    pub(crate) fn fail<T>(&mut self, e: String) -> Result<T, String> {
        self.message = Some(e.clone());
        Err(e)
    }

    /// Skizzen-Features der Zeitleiste in ihrer Reihenfolge, mit Namen.
    pub fn sketch_features(&self) -> Vec<(FeatureId, String)> {
        self.document
            .features()
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Sketch(_)))
            .map(|f| (f.id, f.name.clone()))
            .collect()
    }

    /// Der Arbeitsbereich eines Plug-ins, dessen Fläche gerade die Arbeitsfläche des Tabs ist:
    /// der Bereich `WorkArea::Plugin`. Eine offene Skizze geht vor, außer die Tasten kommen gerade
    /// aus dem eigenen Fenster einer Fläche (`canvas_ui.key_window`): Dann gelten sie dieser
    /// Fläche.
    pub fn canvas_workspace(&self) -> Option<crate::canvas::registry::WsRef> {
        if let Some(w) = self.canvas_ui.key_window {
            return Some(w);
        }
        if self.sketch_session.is_some() {
            return None;
        }
        match self.drawing_ui.area {
            crate::drawing_state::WorkArea::Plugin(w) => Some(w),
            _ => None,
        }
    }

    /// Das geöffnete Skizzen-Feature.
    pub fn open_sketch_id(&self) -> Option<FeatureId> {
        self.sketch_session.as_ref().map(|s| s.sketch)
    }

    /// Schnittebene von Slice (Skizzen 12, [`planora_render::slice_plane`]) für die Kamera `cam`
    /// eines Ansichtsfensters: nur bei geöffneter Skizze mit Haken `SketchDisplay::slice`. Die
    /// Ebene ist die Skizzenebene (`frame`, auch bei 3D-Skizzen); die Seite folgt der Kamera
    /// dieses Augenblicks, je Fenster für dessen Kameraseite (Spec §5.8). Weggeschnitten wird die
    /// Seite der Kamera: perspektivisch die des Auges, parallel die, auf die `back()` zeigt (das
    /// virtuelle Auge kann dort hinter der Ebene liegen, obwohl die Kamera auf ihre Vorderseite
    /// blickt).
    pub fn active_slice(&self, cam: &OrbitCamera) -> Option<[f32; 4]> {
        let id = self.open_sketch_id()?;
        if !self.document.sketch_display(id).slice {
            return None;
        }
        let frame = *self.sketch_draft.as_ref()?.sketch.frame();
        let camera_side = match cam.projection {
            planora_render::Projection::Perspective => cam.eye().as_dvec3(),
            planora_render::Projection::Orthographic => frame.origin + cam.back().as_dvec3(),
        };
        Some(planora_render::slice_plane(
            frame.origin,
            frame.z,
            camera_side,
        ))
    }

    /// Legt ein leeres Skizzen-Feature „Skizze N“ auf der Ebene `plane` am Marker an. Bei
    /// `OnFace` bestimmt die Berechnung die Lage aus der Fläche. Lässt sich die Skizze nicht
    /// berechnen (etwa weil es die Fläche nicht gibt), bleibt das Dokument unverändert.
    pub fn add_sketch(&mut self, plane: SketchPlane) -> Result<FeatureId, String> {
        let frame = match &plane {
            SketchPlane::Standard(p) => p.frame(),
            // Ohne bekannte Fläche vorläufig; die Berechnung setzt die Ebene der Fläche.
            // [`AppState::new_sketch_on_face`] gibt die echte Ebene mit.
            SketchPlane::OnFace(_) => Frame::WORLD,
            // Lage der Konstruktionsebene; nur ohne berechnete Ebene vorläufig die Weltebene.
            SketchPlane::OnPlane(id) => self.document.plane_frame(*id).unwrap_or(Frame::WORLD),
            // Ebenso die Kinderebene eines BKS.
            SketchPlane::OnUcs(id, p) => self.document.ucs_plane(*id, *p).unwrap_or(Frame::WORLD),
        };
        self.add_sketch_in(plane, frame)
    }

    /// Legt ein leeres Skizzen-Feature auf `plane` an; `frame` ist die Lage der Ebene, die in
    /// der Definition gespeichert wird.
    fn add_sketch_in(&mut self, plane: SketchPlane, frame: Frame) -> Result<FeatureId, String> {
        let label = sketch_label();
        let sketch = Sketch::new(frame, self.next_name(&label), self.kernel.tolerance);
        let kind = FeatureKind::Sketch(SketchFeature {
            sketch,
            plane,
            copies: Vec::new(),
            formulas: Default::default(),
            text_formulas: Default::default(),
        });
        self.add_checked(&label, kind)
    }

    /// Legt ein Skizzen-Feature auf `plane` (Lage `frame`) an, dessen Skizze `fill` vorher füllt
    /// (Einfügen, Skizzen 9). Ohne `name` heißt sie „Skizze N“. Scheitert `fill` oder lässt
    /// sich die Skizze nicht berechnen, bleibt das Dokument unverändert.
    pub(crate) fn add_filled_sketch<R>(
        &mut self,
        plane: SketchPlane,
        frame: Frame,
        name: Option<&str>,
        fill: impl FnOnce(&mut Sketch) -> Result<R, String>,
    ) -> Result<(FeatureId, R), String> {
        let label = sketch_label();
        let given = name.map(str::trim).filter(|n| !n.is_empty());
        let name = given.map_or_else(|| self.next_name(&label), str::to_string);
        let mut sketch = Sketch::new(frame, name.clone(), self.kernel.tolerance);
        let out = fill(&mut sketch)?;
        let kind = FeatureKind::Sketch(SketchFeature {
            sketch,
            plane,
            copies: Vec::new(),
            formulas: Default::default(),
            text_formulas: Default::default(),
        });
        let id = self.add_checked_named(name, kind, Formulas::new())?;
        // Nur ein Name aus dem Zähler zählt ihn weiter (ein Layername nicht).
        if given.is_none() {
            self.count_name(&label);
        }
        Ok((id, out))
    }

    /// Nimmt Features zurück, die ein Befehl im selben Bild angelegt hat (alles oder nichts).
    pub(crate) fn remove_features(&mut self, ids: &[FeatureId]) {
        for &id in ids.iter().rev() {
            let _ = self.document.discard_added(id);
        }
    }

    /// Legt ein Skizzen-Feature auf der ebenen Fläche `face` des sichtbaren Körpers `body` an.
    /// Die Skizze verweist über Marke und Hinweispunkt auf die Fläche und wandert mit ihr.
    pub fn new_sketch_on_face(&mut self, body: usize, face: Id<Face>) -> Result<FeatureId, String> {
        if self.is_mesh(body) {
            return self.fail(mesh_locked());
        }
        let Some(b) = self.bodies.get(body) else {
            return self.fail(tr!("state-body-not-found"));
        };
        if b.solid.faces.get(face).is_none() {
            return self.fail(tr!("state-face-not-found"));
        }
        let Some(frame) = plane_of_face(&b.solid, face) else {
            return self.fail(tr!("state-sketch-planar-only"));
        };
        let r = match planora_feature::FaceRef::from_face(&b.solid, face, &self.kernel.tolerance) {
            Ok(r) => r,
            Err(e) => {
                return self.fail(tr!("state-sketch-on-face-failed", error = e.to_string()));
            }
        };
        self.add_sketch_in(SketchPlane::OnFace(r), frame)
    }

    /// Legt eine Konstruktionsebene „Ebene N“ mit der Definition `def` am Marker an (Skizzen 6,
    /// Menü „Konstruieren“). Ein Schritt; lässt sich die Ebene nicht berechnen, bleibt sie mit
    /// Fehlerstatus stehen (wie andere Features) und die Meldung steht in `message`.
    pub fn add_plane(&mut self, def: PlaneDef) -> Result<FeatureId, String> {
        self.add_plane_with(def, Formulas::new())
    }

    /// Wie [`AppState::add_plane`], mit den Formeln der Felder „Abstand“ bzw. „Winkel“.
    pub fn add_plane_with(
        &mut self,
        def: PlaneDef,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.add_plane_feature(planora_feature::planes::PlaneFeature::new(def), formulas)
    }

    /// Wie [`AppState::add_plane_with`] mit dem ganzen Feature (Versatz und Anzeigegröße aus dem
    /// Fenster „Konstruktionsgeometrie“, TP 7): ein Schritt.
    pub fn add_plane_feature(
        &mut self,
        pf: planora_feature::planes::PlaneFeature,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        self.add_feature_with(None, FeatureKind::Plane(pf), formulas)
    }

    /// Legt eine Konstruktionsachse „Achse N“ mit der Definition `def` am Marker an (TP 5c). Ein
    /// Schritt; lässt sich die Achse nicht berechnen, bleibt sie mit Fehlerstatus stehen (wie
    /// die Ebenen) und die Meldung steht in `message`.
    pub fn add_axis(&mut self, def: planora_feature::AxisDef) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        let kind = FeatureKind::Axis(planora_feature::AxisFeature { def });
        self.add_feature_with(None, kind, Formulas::new())
    }

    /// Ändert die Konstruktionsachse `id` auf `def` (Fenster „Bearbeiten“): ein Schritt. Lässt
    /// sich die Achse danach nicht berechnen, steht der Grund in `message` und im Baum.
    pub fn update_axis(
        &mut self,
        id: FeatureId,
        def: planora_feature::AxisDef,
    ) -> Result<(), String> {
        if !self
            .document
            .feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Axis(_)))
        {
            return self.fail(tr!("state-axis-not-found"));
        }
        self.end_sketch_for(None)?;
        let kind = FeatureKind::Axis(planora_feature::AxisFeature { def });
        if let Err(e) = self
            .document
            .update_with_formulas(id, |k| *k = kind, Formulas::new())
        {
            return self.fail(tr!("edit-rejected", error = e.to_string()));
        }
        self.message = None;
        self.refresh();
        if let Some(f) = self.document.feature(id)
            && let FeatureStatus::Error(e) = &f.status
        {
            self.message = Some(tr!("tree-status-line", name = &f.name, error = e));
        }
        Ok(())
    }

    /// Legt einen Konstruktionspunkt „Punkt N“ mit der Definition `def` und der Formel seines
    /// Werts (entlang Pfad) am Marker an (TP 7 E2): ein Schritt. Lässt sich der Punkt nicht
    /// berechnen, bleibt er mit Fehlerstatus stehen (wie Ebenen und Achsen), die Meldung steht in
    /// `message`.
    pub fn add_point(
        &mut self,
        def: planora_feature::PointDef,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        let kind = FeatureKind::Point(planora_feature::PointFeature { def });
        self.add_feature_with(None, kind, formulas)
    }

    /// Ändert den Konstruktionspunkt `id` auf `def` mit `formulas` (Fenster „Bearbeiten“): ein
    /// Schritt; unverändert keiner. Lässt sich der Punkt danach nicht berechnen, steht der Grund
    /// in `message` und im Baum.
    pub fn update_point(
        &mut self,
        id: FeatureId,
        def: planora_feature::PointDef,
        formulas: Formulas,
    ) -> Result<(), String> {
        if !self
            .document
            .feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Point(_)))
        {
            return self.fail(tr!("state-point-not-found"));
        }
        self.end_sketch_for(None)?;
        let kind = FeatureKind::Point(planora_feature::PointFeature { def });
        if let Err(e) = self
            .document
            .update_with_formulas(id, |k| *k = kind, formulas)
        {
            return self.fail(tr!("edit-rejected", error = e.to_string()));
        }
        self.message = None;
        self.refresh();
        if let Some(f) = self.document.feature(id)
            && let FeatureStatus::Error(e) = &f.status
        {
            self.message = Some(tr!("tree-status-line", name = &f.name, error = e));
        }
        Ok(())
    }

    /// Wie oft die Fangpunkte unter dem Zeiger bisher neu berechnet wurden (für Tests).
    #[doc(hidden)]
    pub fn snap_computed(&self) -> usize {
        self.snap_cache.computed()
    }

    /// Legt ein Benutzerkoordinatensystem mit der Definition `uf` und den Formeln seiner Winkel
    /// und Versätze am Marker an (TP 7 E3): ein Schritt. Lässt es sich nicht berechnen, bleibt
    /// es mit Fehlerstatus stehen (wie die Konstruktionspunkte), die Meldung steht in `message`.
    pub fn add_ucs(
        &mut self,
        uf: planora_feature::UcsFeature,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        self.add_feature_with(None, FeatureKind::Ucs(uf), formulas)
    }

    /// Ändert das Benutzerkoordinatensystem `id` auf `uf` mit `formulas` (Fenster
    /// „Bearbeiten“): ein Schritt; unverändert keiner. Lässt es sich danach nicht berechnen,
    /// steht der Grund in `message` und im Baum.
    pub fn update_ucs(
        &mut self,
        id: FeatureId,
        uf: planora_feature::UcsFeature,
        formulas: Formulas,
    ) -> Result<(), String> {
        if !self
            .document
            .feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Ucs(_)))
        {
            return self.fail(tr!("state-ucs-not-found"));
        }
        self.end_sketch_for(None)?;
        let kind = FeatureKind::Ucs(uf);
        if let Err(e) = self
            .document
            .update_with_formulas(id, |k| *k = kind, formulas)
        {
            return self.fail(tr!("edit-rejected", error = e.to_string()));
        }
        self.message = None;
        self.refresh();
        if let Some(f) = self.document.feature(id)
            && let FeatureStatus::Error(e) = &f.status
        {
            self.message = Some(tr!("tree-status-line", name = &f.name, error = e));
        }
        Ok(())
    }

    /// Ändert die Konstruktionsebene `id` auf `pf` (Definition, Versatz, Größe) mit `formulas`
    /// (Fenster „Bearbeiten“): ein Schritt. Lässt sich die Ebene danach nicht berechnen, steht der
    /// Grund in `message` und im Baum; das gilt trotzdem als übernommen.
    pub fn update_plane(
        &mut self,
        id: FeatureId,
        pf: planora_feature::planes::PlaneFeature,
        formulas: Formulas,
    ) -> Result<(), String> {
        if !self
            .document
            .feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Plane(_)))
        {
            return self.fail(tr!("state-plane-not-found"));
        }
        self.end_sketch_for(None)?;
        let kind = FeatureKind::Plane(pf);
        if let Err(e) = self
            .document
            .update_with_formulas(id, |k| *k = kind, formulas)
        {
            return self.fail(tr!("edit-rejected", error = e.to_string()));
        }
        self.message = None;
        self.refresh();
        if let Some(f) = self.document.feature(id)
            && let FeatureStatus::Error(e) = &f.status
        {
            self.message = Some(tr!("tree-status-line", name = &f.name, error = e));
        }
        Ok(())
    }

    /// „Skizzenebene neu festlegen“ (Skizzen 6): setzt die Skizze `sketch` auf `plane`. Ein
    /// Schritt; eine offene Skizze wird vorher beendet. Lehnt das Dokument ab (etwa eine Fläche
    /// eines späteren Features), bleibt es unverändert und der Grund steht in `message`.
    pub fn redefine_sketch_plane(
        &mut self,
        sketch: FeatureId,
        plane: SketchPlane,
    ) -> Result<(), String> {
        if !self
            .document
            .feature(sketch)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))
        {
            return self.fail(tr!("state-sketch-not-found"));
        }
        self.try_close_sketch()?;
        if let Err(e) = self.document.set_sketch_plane(sketch, plane) {
            return self.fail(tr!("edit-rejected", error = e.to_string()));
        }
        self.message = None;
        self.refresh();
        if let Some(f) = self.document.feature(sketch)
            && let FeatureStatus::Error(e) = &f.status
        {
            self.message = Some(tr!("tree-status-line", name = &f.name, error = e));
        }
        Ok(())
    }

    /// Beginnt den Wahlmodus „Skizzenebene neu festlegen“ für `sketch` (Kontextmenü, Taste).
    /// Eine offene Skizze wird vorher beendet (wie „Extrudieren“ aus dem Kontextmenü); wird ihr
    /// Entwurf abgelehnt, beginnt der Modus nicht. Andere Wahlmodi enden.
    pub fn start_redefine_sketch_plane(&mut self, sketch: FeatureId) -> Result<(), String> {
        if !self
            .document
            .feature(sketch)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))
        {
            return self.fail(tr!("state-sketch-not-found"));
        }
        self.try_close_sketch()?;
        self.plane_pick = None;
        self.edge_picking = false;
        self.clear_edge_marks();
        self.selected_feature = Some(sketch);
        self.selected_body = None;
        self.set_selection(None);
        self.message = None;
        self.pending_pick = Some(PendingPick::SketchPlane(sketch));
        Ok(())
    }

    /// Beendet einen Wahlmodus ohne Änderung (Esc, Rechtsklick), auch „Kalibrieren“: Wer ein
    /// Fenster öffnet, das in der Ansicht wählt, beendet damit jeden Klickmodus.
    /// Die Meldung des Modus („nur auf ebenen Flächen“) geht mit ihm; auch die Wahl einer Ebene beendet
    /// ihn hier.
    pub fn cancel_pending_pick(&mut self) {
        if self.pending_pick.take().is_some() {
            self.message = None;
        }
        self.calibrate = None;
        self.set_hover(None);
    }

    /// Ein Klick im Wahlmodus „Skizzenebene neu festlegen“ (Ansicht oder Ordner „Ursprung“).
    /// Eine Grundebene, Konstruktionsebene oder ebene Fläche setzt die Skizze darauf und beendet
    /// den Modus, auch wenn das Dokument ablehnt. Eine gekrümmte Fläche (oder eine Fläche eines
    /// Netz-Körpers) gibt nur eine Meldung; der Modus bleibt.
    pub fn pick_sketch_plane(&mut self, click: crate::plane_dialog::PlaneClick) {
        use crate::plane_dialog::PlaneClick;
        let sketch = match self.pending_pick {
            Some(PendingPick::SketchPlane(sketch)) => sketch,
            Some(PendingPick::NewSketch) => return self.pick_new_sketch_plane(click),
            None => return,
        };
        let plane = match click {
            PlaneClick::Standard(p) => SketchPlane::Standard(p),
            PlaneClick::View(Pick::Plane(id)) => SketchPlane::OnPlane(id),
            PlaneClick::View(Pick::UcsPart(id, UcsPart::Plane(p))) => SketchPlane::OnUcs(id, p),
            PlaneClick::View(Pick::Face(f)) => match self.face_ref_for_sketch(f.body, f.face) {
                Ok(r) => SketchPlane::OnFace(r),
                Err(e) => {
                    self.message = Some(e);
                    return;
                }
            },
            // Kanten und Eckpunkte wählt der Filter nicht.
            PlaneClick::View(_) => return,
        };
        self.cancel_pending_pick();
        let _ = self.redefine_sketch_plane(sketch, plane);
    }

    /// „Skizze erstellen“ (wie Fusion „Create Sketch“, ein Rückgängig-Schritt). Ist eine
    /// Grundebene, eine Konstruktionsebene, die Ebene eines BKS oder eine ebene Fläche gewählt,
    /// entsteht die Skizze sofort darauf und wird geöffnet (`Ok(Some(id))`). Sonst wird die Auswahl geleert und der
    /// Wahlmodus [`PendingPick::NewSketch`] beginnt (`Ok(None)`). Eine offene Skizze wird zuerst
    /// geschlossen; scheitert das oder ist die Vorauswahl gesperrt, kommt der Grund zurück (auch
    /// in `message`) und es gibt keinen Wahlmodus.
    pub fn start_create_sketch(&mut self) -> Result<Option<FeatureId>, String> {
        self.leave_edit()?;
        self.try_close_sketch()?;
        self.message = None;
        let origin = self.selected_origin_plane();
        let plane = self.selected_plane();
        let child = self.selected_ucs_plane();
        let face = match self.primary_pick() {
            Some(Pick::Face(FaceRef { body, face })) => self
                .bodies
                .get(body)
                .is_some_and(|b| plane_of_face(&b.solid, face).is_some())
                .then_some((body, face)),
            _ => None,
        };
        if origin.is_some() || plane.is_some() || child.is_some() || face.is_some() {
            if let Some(why) = self.sketch_on_face_blocked() {
                return self.fail(why);
            }
            self.end_pick_modes();
            let made = match (origin, plane, child, face) {
                (Some(p), ..) => self.add_sketch(SketchPlane::Standard(p)),
                (None, Some(id), ..) => self.new_sketch_on_plane(id),
                (None, None, Some((id, p)), _) => self.add_sketch(SketchPlane::OnUcs(id, p)),
                (None, None, None, Some((body, face))) => self.new_sketch_on_face(body, face),
                (None, None, None, None) => unreachable!("checked above"),
            }?;
            // Die Vorauswahl ist verbraucht (wie Fusion): Nach „Skizze fertig stellen“ ist nichts
            // gewählt, der nächste Aufruf wählt neu.
            self.selected_feature = None;
            self.selected_body = None;
            self.set_selection(None);
            self.open_sketch(made)?;
            return Ok(Some(made));
        }
        self.end_pick_modes();
        self.selected_feature = None;
        self.selected_body = None;
        self.set_selection(None);
        self.pending_pick = Some(PendingPick::NewSketch);
        Ok(None)
    }

    /// Beendet die Klickmodi der Ansicht (Ebenen-Fenster, Kanten markieren, Wahlmodus), bevor
    /// „Skizze erstellen“ wirkt. Erst nach den Prüfungen, damit ein abgelehnter Aufruf nichts
    /// ändert.
    fn end_pick_modes(&mut self) {
        self.plane_pick = None;
        self.edge_picking = false;
        self.clear_edge_marks();
        self.cancel_pending_pick();
    }

    /// Ein Klick im Wahlmodus „Skizze erstellen“: Grundebene, Konstruktionsebene oder ebene
    /// Fläche legt die Skizze an, öffnet sie und beendet den Modus (auch wenn das Dokument
    /// ablehnt, dann mit Meldung). Eine gekrümmte Fläche (oder eine Fläche eines Netz-Körpers)
    /// gibt nur eine Meldung; der Modus bleibt.
    fn pick_new_sketch_plane(&mut self, click: crate::plane_dialog::PlaneClick) {
        use crate::plane_dialog::PlaneClick;
        if let PlaneClick::View(Pick::Face(f)) = click
            && let Err(e) = self.face_ref_for_sketch(f.body, f.face)
        {
            self.message = Some(e);
            return;
        }
        let made = match click {
            PlaneClick::Standard(p) => {
                self.cancel_pending_pick();
                self.add_sketch(SketchPlane::Standard(p))
            }
            PlaneClick::View(Pick::Plane(id)) => {
                self.cancel_pending_pick();
                self.new_sketch_on_plane(id)
            }
            PlaneClick::View(Pick::UcsPart(id, UcsPart::Plane(p))) => {
                self.cancel_pending_pick();
                self.add_sketch(SketchPlane::OnUcs(id, p))
            }
            PlaneClick::View(Pick::Face(f)) => {
                self.cancel_pending_pick();
                self.new_sketch_on_face(f.body, f.face)
            }
            // Kanten und Eckpunkte wählt der Filter nicht.
            PlaneClick::View(_) => return,
        };
        if let Ok(id) = made {
            let _ = self.open_sketch(id);
        }
    }

    /// Verweis auf die ebene Fläche `face` des sichtbaren Körpers `body` für eine Skizze; sonst
    /// der Grund.
    pub(crate) fn face_ref_for_sketch(
        &self,
        body: usize,
        face: Id<Face>,
    ) -> Result<planora_feature::FaceRef, String> {
        if self.is_mesh(body) {
            return Err(mesh_locked());
        }
        let b = self
            .bodies
            .get(body)
            .ok_or_else(|| tr!("state-body-not-found"))?;
        if b.solid.faces.get(face).is_none() {
            return Err(tr!("state-face-not-found"));
        }
        if plane_of_face(&b.solid, face).is_none() {
            return Err(tr!("state-sketch-planar-only"));
        }
        planora_feature::FaceRef::from_face(&b.solid, face, &self.kernel.tolerance)
            .map_err(|e| tr!("state-sketch-on-face-failed", error = e.to_string()))
    }

    /// Legt ein leeres Skizzen-Feature auf der Konstruktionsebene `id` an (Kontextmenü
    /// „Skizze erstellen“, „Skizze auf gewählter Fläche“ mit gewählter Ebene). Die Skizze folgt
    /// der Ebene. Nur für berechnete Ebenen.
    pub fn new_sketch_on_plane(&mut self, id: FeatureId) -> Result<FeatureId, String> {
        if self.construct_kind(id) != Some(ConstructKind::Plane) {
            return self.fail(tr!("state-plane-not-found"));
        }
        let Some(frame) = self.document.plane_frame(id) else {
            return self.fail(tr!("state-plane-not-computed"));
        };
        self.try_close_sketch()?;
        self.add_sketch_in(SketchPlane::OnPlane(id), frame)
    }

    /// Die gewählte, berechnete Konstruktionsebene (in der Ansicht angeklickt oder im Browser
    /// gewählt), sonst `None`.
    pub fn selected_plane(&self) -> Option<FeatureId> {
        let id = match self.primary_pick() {
            Some(Pick::Plane(id)) => id,
            _ => self.selected_feature?,
        };
        self.plane_rect(id).map(|_| id)
    }

    /// Die gewählte Ebene eines Benutzerkoordinatensystems, wenn sie eine Lage hat (TP 7 E3).
    fn selected_ucs_plane(&self) -> Option<(FeatureId, StandardPlane)> {
        match self.primary_pick() {
            Some(Pick::UcsPart(id, UcsPart::Plane(p))) => {
                self.ucs_plane_rect(id, p).map(|_| (id, p))
            }
            _ => None,
        }
    }

    /// Öffnet den Skizzen-Modus für das Skizzen-Feature `id` auf einem Entwurf (Kopie der
    /// Definition mit der berechneten Skizze): Kamera senkrecht auf die Skizzenebene, übrige
    /// Szene gedämpft. Eine schon geöffnete Skizze wird vorher zurückgeschrieben; die gemerkte
    /// Kamera bleibt dabei erhalten.
    pub fn open_sketch(&mut self, id: FeatureId) -> Result<(), String> {
        if !self
            .document
            .feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))
        {
            return self.fail(tr!("state-sketch-not-found"));
        }
        // Im Skizzen-Modus wählt die Ansicht nichts für einen anderen Befehl.
        self.pending_pick = None;
        self.calibrate = None;
        let switching = self.sketch_session.is_some();
        if switching {
            // Bleibt die alte Skizze offen (Entwurf abgelehnt), wird nicht gewechselt.
            self.commit_draft()?;
        }
        let Some(f) = self.document.feature(id) else {
            return self.fail(tr!("state-sketch-not-found"));
        };
        let FeatureKind::Sketch(def) = &f.kind else {
            return self.fail(tr!("state-sketch-not-found"));
        };
        let mut draft = def.clone();
        // Die berechnete Skizze trägt die aufgelöste Ebene und die nachgeführten Kantenkopien;
        // ohne Ergebnis (etwa hinter dem Marker) dient die Definition.
        if let Some(sk) = self.document.sketch_of(id) {
            draft.sketch = sk.clone();
        }
        draft.sketch.name = f.name.clone();
        let frame = *draft.sketch.frame();
        let view_points = self.sketch_view_points(&draft.plane, &frame, draft.sketch.extent());
        let mut session = SketchSession::new(id);
        session.body_vertices = self.body_vertices(id, &frame);
        session.last_report = Some(draft.sketch.clone().solve());
        session.text_memory = self.text_memory.clone();
        // Parameter im Text (Skizzen 11b): Der Entwurf zeigt den ersetzten Inhalt.
        session.text_scope = self.document.param_scope();
        planora_feature::text_refs::apply_shown(&mut draft.sketch, &session.text_scope);
        if !switching {
            self.saved_camera = Some(SavedCamera {
                camera: *self.camera(),
                pane: self.panes.active_index(),
                count: self.panes.panes().len(),
            });
        }
        self.sketch_session = Some(session);
        // Jede geöffnete Skizze beginnt mit einem eigenen, leeren Verlauf (R10).
        self.sketch_history = Some(History::new(draft.clone(), sketch_bytes(&draft)));
        self.sketch_draft = Some(draft);
        self.sync_sketch_display();
        self.selected_feature = Some(id);
        // Senkrecht auf die Ebene blicken, dann mittig in das freie Rechteck einpassen. Die
        // Kamera kennt hier noch das freie Rechteck des vorigen Bildes (Modellmodus); die
        // 3D-Ansicht passt mit dem des Skizzenmodus nach (`refit_sketch_view`).
        self.camera_mut()
            .look_along(to_vec3(frame.z), to_vec3(frame.y));
        self.camera_mut().frame_points(&view_points);
        self.sketch_fit = Some(SketchFit {
            points: view_points,
            fitted: *self.camera(),
            stable: 0,
        });
        self.rebuild_scene();
        Ok(())
    }

    /// Fusion „Blick auf“ (Look At) für die offene Skizze: Die Kamera schaut senkrecht auf ihre
    /// Ebene, „oben“ ist die nächstliegende Achse der Skizze (dieselbe Rechnung wie
    /// [`AppState::look_at`], [`OrbitCamera::look_at_normal`]). Nur Richtung und Ziel ändern sich
    /// (das Ziel wandert in die Ebene), der Abstand bleibt; kein Rückgängig-Schritt. Das
    /// Einpassen beim Öffnen endet damit, es springt nichts mehr nach. Ohne offene Skizze
    /// geschieht nichts.
    pub fn look_at_sketch(&mut self) {
        let Some(frame) = self.sketch_draft.as_ref().map(|d| *d.sketch.frame()) else {
            return;
        };
        if self.sketch_session.is_none() {
            return;
        }
        let n = to_vec3(frame.z);
        let target = self.camera().target;
        let off = (target - to_vec3(frame.origin)).dot(n);
        self.camera_mut().target = target - n * off;
        self.camera_mut()
            .look_at_normal(n, Some((to_vec3(frame.x), to_vec3(frame.y))));
        self.sketch_fit = None;
    }

    /// Das Koordinatensystem einer ebenen Körperfläche (`z` = Außennormale).
    pub(crate) fn face_frame(&self, f: planora_render::FaceRef) -> Option<Frame> {
        plane_of_face(&self.bodies.get(f.body)?.solid, f.face)
    }

    /// „Blick auf“: Die Kamera des aktiven Fensters blickt senkrecht auf `target` und passt es
    /// ein. Fläche von ihrer Außennormale, Ebene und Skizze von `+z` ihres Systems; „oben“ ist
    /// die nächstliegende Achse des Systems, so wenig Drehung wie möglich
    /// ([`OrbitCamera::look_at_normal`]). Der Drehpunkt wird zurückgesetzt (wie bei einer
    /// Standardansicht: Er gehörte zur alten Ansicht). Ansichtszustand: nicht „geändert“, kein
    /// Rückgängig-Schritt. `false`, wenn das Ziel nicht (mehr) zu finden ist.
    pub fn look_at(&mut self, target: crate::nav_tool::LookTarget) -> bool {
        let Some((frame, points)) = self.look_frame_and_points(target) else {
            return false;
        };
        self.reset_pivot();
        let cam = self.camera_mut();
        cam.look_at_normal(to_vec3(frame.z), Some((to_vec3(frame.x), to_vec3(frame.y))));
        cam.frame_points(&points);
        self.sketch_fit = None;
        true
    }

    /// System und Einpasspunkte (Weltkoordinaten) eines Ziels von „Blick auf“.
    pub(crate) fn look_frame_and_points(
        &self,
        target: crate::nav_tool::LookTarget,
    ) -> Option<(Frame, Vec<Vec3>)> {
        use crate::nav_tool::LookTarget;
        let pts = |v: &[DVec3]| v.iter().map(|p| to_vec3(*p)).collect::<Vec<_>>();
        match target {
            LookTarget::Face(f) => {
                let frame = self.face_frame(f)?;
                let mesh = &self.bodies.get(f.body)?.mesh;
                let outline = planora_feature::plane_rect::mesh_face_points(mesh, f.face)?;
                Some((frame, pts(&outline)))
            }
            LookTarget::Plane(id) => {
                let rect = self.plane_rect(id)?;
                Some((rect.frame, pts(&rect.corners())))
            }
            LookTarget::UcsPlane(id, p) => {
                let rect = self.ucs_plane_rect(id, p)?;
                Some((rect.frame, pts(&rect.corners())))
            }
            LookTarget::OriginPlane(p) => {
                let rect = self.origin_plane_rect(p)?;
                Some((rect.frame, pts(&rect.corners())))
            }
            LookTarget::Sketch(id) => {
                // Die offene Skizze zählt mit ihrem Entwurf, sonst die berechnete.
                let open = self
                    .sketch_session
                    .as_ref()
                    .filter(|s| s.sketch == id)
                    .and(self.sketch_draft.as_ref());
                let (plane, sketch) = match open {
                    Some(d) => (d.plane.clone(), &d.sketch),
                    None => {
                        let FeatureKind::Sketch(def) = &self.document.feature(id)?.kind else {
                            return None;
                        };
                        (def.plane.clone(), self.document.sketch_of(id)?)
                    }
                };
                let frame = *sketch.frame();
                Some((
                    frame,
                    self.sketch_view_points(&plane, &frame, sketch.extent()),
                ))
            }
        }
    }

    /// Punkte, auf die die Ansicht beim Öffnen einer Skizze eingepasst wird (alle in der
    /// Skizzenebene `frame`):
    /// - Skizze mit Geometrie: ihre Hülle (`extent`), mindestens `MIN_SKETCH_VIEW_MM` groß;
    /// - leere Skizze auf einer Fläche: der Umriss der Fläche, in die Ebene gelegt;
    /// - sonst (Grundebene, oder die Fläche ist nicht mehr zu finden): die Hüllen aller Körper,
    ///   in die Ebene gelegt; ohne Körper ±25 mm um den Ursprung der Ebene.
    fn sketch_view_points(
        &self,
        plane: &SketchPlane,
        frame: &Frame,
        extent: Option<(DVec2, DVec2)>,
    ) -> Vec<Vec3> {
        // Rechteck `lo..hi` der Ebene, sehr kleine (ein Punkt, eine winzige Kurve) mit
        // Mindestgröße um ihre Mitte.
        let rect = |lo: DVec2, hi: DVec2| -> Vec<Vec3> {
            let (lo, hi) = if (hi - lo).max_element() < MIN_SKETCH_VIEW_MM {
                let c = (lo + hi) * 0.5;
                let half = DVec2::splat(MIN_SKETCH_VIEW_MM * 0.5);
                (c - half, c + half)
            } else {
                (lo, hi)
            };
            [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]
                .iter()
                .map(|&p| to_vec3(frame.point_2d(p)))
                .collect()
        };
        let in_plane = |p: DVec3| {
            let l = frame.to_local(p);
            DVec2::new(l.x, l.y)
        };
        let hull = |pts: &[DVec2]| {
            pts.iter()
                .fold((pts[0], pts[0]), |(a, b), &p| (a.min(p), b.max(p)))
        };
        if let Some((lo, hi)) = extent {
            return rect(lo, hi);
        }
        if let SketchPlane::OnFace(r) = plane
            && let Some(outline) = self.face_outline(r)
        {
            let pts: Vec<DVec2> = outline.into_iter().map(in_plane).collect();
            if !pts.is_empty() && pts.iter().all(|p| p.is_finite()) {
                let (lo, hi) = hull(&pts);
                if (hi - lo).max_element() < MIN_SKETCH_VIEW_MM {
                    return rect(lo, hi);
                }
                return pts
                    .into_iter()
                    .map(|p| to_vec3(frame.point_2d(p)))
                    .collect();
            }
        }
        let corners: Vec<DVec2> = self
            .bodies
            .iter()
            .flat_map(|b| {
                let (lo, hi) = b.bounds;
                (0..8).map(move |i| {
                    DVec3::new(
                        if i & 1 == 0 { lo.x } else { hi.x },
                        if i & 2 == 0 { lo.y } else { hi.y },
                        if i & 4 == 0 { lo.z } else { hi.z },
                    )
                })
            })
            .map(in_plane)
            .filter(|p| p.is_finite())
            .collect();
        if corners.is_empty() {
            let half = DVec2::splat(EMPTY_SKETCH_HALF_MM);
            return rect(-half, half);
        }
        let (lo, hi) = hull(&corners);
        rect(lo, hi)
    }

    /// Eckpunkte des Anzeigenetzes der Fläche, auf die `r` verweist (unter den sichtbaren
    /// Körpern); `None`, wenn sie sich nicht finden lässt.
    fn face_outline(&self, r: &planora_feature::FaceRef) -> Option<Vec<DVec3>> {
        let solids: Vec<&Solid> = self.bodies.iter().map(|b| &*b.solid).collect();
        let found = planora_feature::resolve_face(&solids, r, &self.kernel.tolerance).ok()?;
        let mesh = &self.bodies.get(found.body)?.mesh;
        planora_feature::plane_rect::mesh_face_points(mesh, found.face)
    }

    /// Holt das Einpassen beim Öffnen einer Skizze mit dem freien Rechteck nach, das die
    /// 3D-Ansicht gerade gesetzt hat (jedes Bild im Skizzenmodus nach `set_visible`). Beim
    /// Öffnen aus einem Menü kennt die Kamera nur das freie Rechteck des Modellmodus; das des
    /// Skizzenmodus steht erst im nächsten Bild fest. Nachgepasst wird, solange sich das freie
    /// Rechteck ändert; es endet, sobald es `SKETCH_FIT_STABLE_FRAMES` Bilder gleich bleibt oder
    /// der Benutzer die Ansicht bewegt (Verschieben, Zoomen, Würfel).
    pub fn refit_sketch_view(&mut self) {
        if self.sketch_session.is_none() {
            self.sketch_fit = None;
            return;
        }
        let cam = *self.camera();
        let Some(fit) = self.sketch_fit.as_mut() else {
            return;
        };
        let was = fit.fitted;
        if (cam.target, cam.distance, cam.yaw(), cam.pitch())
            != (was.target, was.distance, was.yaw(), was.pitch())
        {
            // Vom Benutzer bewegt: seine Ansicht bleibt.
            self.sketch_fit = None;
            return;
        }
        let rect = |c: &OrbitCamera| {
            (
                c.aspect,
                c.ndc_offset,
                c.visible_aspect,
                c.visible_height_fraction,
            )
        };
        if rect(&cam) == rect(&was) {
            fit.stable += 1;
            if fit.stable >= SKETCH_FIT_STABLE_FRAMES {
                self.sketch_fit = None;
            }
            return;
        }
        let points = fit.points.clone();
        self.camera_mut().frame_points(&points);
        let fitted = *self.camera();
        if let Some(fit) = self.sketch_fit.as_mut() {
            fit.fitted = fitted;
            fit.stable = 0;
        }
    }

    /// Beendet das Nachpassen der Ansicht beim Öffnen einer Skizze (die Ansicht wurde bewegt).
    pub(crate) fn cancel_sketch_fit(&mut self) {
        self.sketch_fit = None;
    }

    /// Skizze der offenen Sitzung (der Entwurf).
    pub fn session_sketch(&self) -> Option<&Sketch> {
        self.sketch_session.as_ref()?;
        self.sketch_draft.as_ref().map(|d| &d.sketch)
    }

    /// Übernimmt die Anzeigeschalter der geöffneten Skizze (Dokument) und die Kopien ihres
    /// Entwurfs in die Sitzung (Skizzen 12), damit Wählen, Rahmenauswahl und Fang auslassen, was
    /// die Schalter ausblenden. Je Bild vor den Eingaben ([`crate::sketch_view::show_overlay`])
    /// und beim Öffnen; ohne offene Skizze nichts.
    pub fn sync_sketch_display(&mut self) {
        let filter = crate::sketch_view::DisplayFilter::of_open(self);
        if let Some(se) = self.sketch_session.as_mut()
            && se.display != filter
        {
            se.display = filter;
        }
    }

    /// Sitzung und Entwurfsskizze gemeinsam (für die Werkzeuge des Skizzen-Modus).
    pub fn session_sketch_mut(&mut self) -> Option<(&mut SketchSession, &mut Sketch)> {
        let AppState {
            sketch_session,
            sketch_draft,
            ..
        } = self;
        Some((sketch_session.as_mut()?, &mut sketch_draft.as_mut()?.sketch))
    }

    /// Sitzung und ganzer Entwurf (Skizze, Kopien, Formeln der Maße) gemeinsam; der Entwurf
    /// selbst, keine Kopie.
    pub fn session_draft_mut(&mut self) -> Option<(&mut SketchSession, &mut SketchFeature)> {
        let AppState {
            sketch_session,
            sketch_draft,
            ..
        } = self;
        Some((sketch_session.as_mut()?, sketch_draft.as_mut()?))
    }

    /// Schreibt den Entwurf ins Dokument zurück (Skizze und Kopien aus dem Entwurf; die Ebene
    /// bleibt die der aktuellen Definition, im Skizzen-Modus lässt sie sich nicht ändern) und beendet
    /// die Sitzung, ohne die Kamera anzufassen. Ein unveränderter Entwurf löst keine
    /// Neuberechnung aus.
    ///
    /// Lehnt das Dokument den Entwurf ab, bleiben Sitzung und Entwurf offen; die Meldung steht
    /// in `message` und im Skizzenfenster.
    /// Gleicht der Entwurf `draft` der Skizze `id` dem Stand im Dokument (dann übernimmt das
    /// Beenden nichts)? Auch eine reine Formeländerung (gleicher Wert, etwa „Breite“ →
    /// „breite“) zählt als Änderung.
    fn draft_matches_document(&self, id: FeatureId, draft: &SketchFeature) -> bool {
        let Some(FeatureKind::Sketch(def)) = self.document.feature(id).map(|f| &f.kind) else {
            return true;
        };
        draft.copies == def.copies
            && draft.formulas == def.formulas
            && self
                .document
                .sketch_of(id)
                .is_some_and(|sk| sk.revision() == draft.sketch.revision())
    }

    /// Hat die offene Skizze etwas, das das Beenden übernähme (auch einen offenen Punkt des
    /// laufenden Werkzeugs)? Ohne offene Skizze `false`. Bloßes Öffnen ändert nichts (wie Fusion).
    pub fn sketch_draft_changed(&self) -> bool {
        match (self.sketch_session.as_ref(), self.sketch_draft.as_ref()) {
            (Some(se), Some(draft)) => !self.draft_matches_document(se.sketch, draft),
            _ => false,
        }
    }

    fn commit_draft(&mut self) -> Result<(), String> {
        // Der Skizzenverlauf endet mit der Sitzung; nur wenn das Dokument den Entwurf ablehnt
        // und die Skizze offen bleibt, bleibt er auch.
        let history = self.sketch_history.take();
        let (Some(mut se), Some(mut draft)) =
            (self.sketch_session.take(), self.sketch_draft.take())
        else {
            return Ok(());
        };
        // Ein Befehl ohne fertige Form hinterlässt nichts, auch beim Beenden der Skizze.
        se.drop_open_points(&mut draft.sketch);
        se.clear_pending();
        // Eingezogene Eckpunkte fertiger Elemente behalten ihre Verknüpfung (A7).
        link_vertices(self, &mut se, &mut draft);
        // Projektionen gelöschter Kurven werden nicht gespeichert (Skizzen 6; beim Laden ebenso).
        draft.prune_copies();
        let id = se.sketch;
        let Some(FeatureKind::Sketch(def)) = self.document.feature(id).map(|f| &f.kind) else {
            return Ok(());
        };
        draft.plane = def.plane.clone();
        if self.draft_matches_document(id, &draft) {
            return Ok(());
        }
        let kind = FeatureKind::Sketch(draft.clone());
        match self.document.update(id, |k| *k = kind) {
            Ok(()) => {
                self.refresh();
                if let Some(FeatureStatus::Error(e)) = self.document.feature(id).map(|f| &f.status)
                {
                    self.message = Some(e.clone());
                }
                Ok(())
            }
            Err(e) => {
                let message = tr!("state-sketch-commit-failed", error = e.to_string());
                se.message = Some(crate::msg!(
                    "state-sketch-commit-failed",
                    error = e.to_string()
                ));
                self.sketch_session = Some(se);
                self.sketch_draft = Some(draft);
                self.sketch_history = history;
                self.fail(message)
            }
        }
    }

    /// Beendet den Skizzen-Modus: schreibt den Entwurf zurück, berechnet neu und stellt die
    /// vorherige Kamera wieder her.
    /// Lässt sich der Entwurf nicht übernehmen, bleibt die Skizze offen (Meldung in
    /// `message`); siehe [`AppState::try_close_sketch`].
    pub fn close_sketch(&mut self) {
        let _ = self.try_close_sketch();
    }

    /// Wie [`AppState::close_sketch`], mit Ergebnis: Ein Fehler bedeutet, dass die Skizze
    /// offen geblieben ist.
    pub fn try_close_sketch(&mut self) -> Result<(), String> {
        if self.sketch_session.is_none() {
            self.sketch_draft = None;
            self.sketch_history = None;
            return Ok(());
        }
        // Parameter im Text (Skizzen 11b): Ein Text mit `{…}` aus der Sitzung (etwa ohne
        // Schriftliste eingefügt) wird nach dem Schließen mit den Werten des Dokuments neu
        // gesetzt; bei unveränderter Form ändert das nichts.
        let param_texts = self.sketch_draft.as_ref().is_some_and(|d| {
            d.sketch
                .texts()
                .any(|(_, t)| planora_feature::text_refs::has_param_ref(&t.content))
        });
        let closed = self.open_sketch_id();
        self.commit_draft()?;
        if param_texts {
            self.texts_due = true;
        }
        // „Skizze fertig stellen“ bestätigt das Bearbeiten: Der Marker kehrt zurück (Spec §4.10).
        if let Some(id) = closed {
            self.end_edit_of(id);
        }
        self.restore_camera();
        Ok(())
    }

    /// Die gewählten Kurven der offenen Skizze, die Projektionen sind (Ziel von „Verknüpfung
    /// aufheben“ an Knopf und Aktion); ohne offene Skizze leer.
    pub fn selected_projections(&self) -> Vec<CurveId> {
        match (self.sketch_session.as_ref(), self.sketch_draft.as_ref()) {
            (Some(se), Some(draft)) => se.selected_projections(draft),
            _ => Vec::new(),
        }
    }

    /// „Verknüpfung aufheben“ (Skizzen 6, Fusion „Break Link“), der einzige Weg für Knopf und
    /// Aktion: Die projizierten Kurven `curves` der offenen Skizze folgen ihrer Herkunft nicht
    /// mehr, Lage und Fixierung bleiben. Alle zusammen sind genau ein Skizzen-Rückgängig-Schritt
    /// („Verknüpfung aufheben“); Rückgängig stellt die Verknüpfungen wieder her. Kurven ohne
    /// Projektion werden übergangen. Liefert die Zahl der gelösten Kurven.
    /// Fehler (Meldung auch in `message`, nichts geändert): keine offene Skizze, oder keine der
    /// Kurven ist eine Projektion.
    pub fn break_projection_links(&mut self, curves: &[CurveId]) -> Result<usize, String> {
        if self.sketch_session.is_none() || self.sketch_draft.is_none() {
            return self.fail(tr!("state-no-open-sketch"));
        }
        // Offene Änderungen vorher als eigener Schritt, damit dieser nur das Lösen enthält.
        self.observe_sketch(false);
        let broken = self
            .sketch_draft
            .as_mut()
            .map_or(0, |d| curves.iter().filter(|c| d.break_link(**c)).count());
        if broken == 0 {
            return self.fail(tr!("state-curve-not-projected"));
        }
        if let Some(se) = self.sketch_session.as_mut() {
            se.edit_label = Some(crate::msg!("action-sketch-break-link"));
        }
        self.observe_sketch(false);
        Ok(broken)
    }

    /// [`break_projection_links`](Self::break_projection_links) für eine Kurve.
    pub fn break_projection_link(&mut self, curve: CurveId) -> Result<(), String> {
        self.break_projection_links(&[curve]).map(|_| ())
    }

    // ---- Verlorene Projektionen verwalten (Skizzen 11a, Fusion „Manage Lost Projections“) ----

    /// Öffnet den Dialog „Verlorene Projektionen verwalten“ für die Skizze `sketch`; nur, wenn
    /// sie verlorene Projektionen hat (sonst nichts, `false`).
    pub fn open_lost_projections(&mut self, sketch: FeatureId) -> bool {
        if !crate::lost_projections_dialog::offers(self, sketch) {
            return false;
        }
        self.selected_feature = Some(sketch);
        self.lost_dialog = Some(crate::lost_projections_dialog::LostProjectionsDialog::new(
            sketch,
        ));
        true
    }

    /// Die Ziele der Skizze `sketch` mit verlorenem Bezug, wie der Dialog sie zeigt: aus der
    /// letzten Berechnung, ohne die in der offenen Skizze schon gelösten, gelöschten oder neu
    /// verknüpften (dort zählt der Entwurf, das Dokument rechnet erst beim Beenden).
    pub fn lost_rows(&self, sketch: FeatureId) -> Vec<CopyTarget> {
        let Some(f) = self.document.feature(sketch) else {
            return Vec::new();
        };
        let FeatureKind::Sketch(def) = &f.kind else {
            return Vec::new();
        };
        let lost = f.lost_projections();
        let draft = self
            .sketch_draft
            .as_ref()
            .filter(|_| self.open_sketch_id() == Some(sketch));
        let Some(draft) = draft else {
            return lost.to_vec();
        };
        lost.iter()
            .copied()
            .filter(|t| {
                let old = def
                    .copies
                    .iter()
                    .find(|c| c.target == *t)
                    .map(|c| &c.source);
                draft
                    .copies
                    .iter()
                    .any(|c| c.target == *t && Some(&c.source) == old)
            })
            .collect()
    }

    /// „Verknüpfung aufheben“ im Dialog für die Ziele `targets` der Skizze `sketch`: Ist sie
    /// offen, am Entwurf als ein Skizzen-Schritt, sonst am Dokument als ein Schritt
    /// ([`Document::unlink_projections`]); eine andere offene Skizze wird vorher beendet.
    /// Liefert die Zahl der gelösten Kopien (0: nichts geändert, kein Schritt).
    pub fn unlink_lost_projections(
        &mut self,
        sketch: FeatureId,
        targets: &[CopyTarget],
    ) -> Result<usize, String> {
        if self.open_sketch_id() == Some(sketch) {
            self.observe_sketch(false);
            let n = self.sketch_draft.as_mut().map_or(0, |d| {
                targets.iter().filter(|t| d.break_link_target(**t)).count()
            });
            if n > 0 {
                if let Some(se) = self.sketch_session.as_mut() {
                    se.edit_label = Some(crate::msg!("lost-break-link"));
                }
                self.observe_sketch(false);
            }
            return Ok(n);
        }
        self.try_close_sketch()?;
        match self.document.unlink_projections(sketch, targets) {
            Ok(n) => {
                if n > 0 {
                    self.undo_label_hint = Some(|| tr!("lost-break-link"));
                    self.refresh();
                }
                Ok(n)
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// „Geometrie löschen“ im Dialog: wie [`AppState::unlink_lost_projections`], löscht aber
    /// die Kurven und Punkte samt Kopie ([`Document::delete_lost_geometry`]); in der offenen
    /// Skizze dieselbe Regel am Entwurf. Liefert die Zahl der gelöschten Ziele.
    pub fn delete_lost_geometry(
        &mut self,
        sketch: FeatureId,
        targets: &[CopyTarget],
    ) -> Result<usize, String> {
        if self.open_sketch_id() == Some(sketch) {
            self.observe_sketch(false);
            let Some(draft) = self.sketch_draft.as_mut() else {
                return Ok(0);
            };
            // Derselbe Weg wie am Dokument; an einer Kopie, damit ein Fehler nichts ändert.
            let mut trial = draft.clone();
            let n = match planora_feature::delete_lost_targets(&mut trial, targets) {
                Ok(n) => n,
                Err(e) => return self.fail(e.to_string()),
            };
            if n > 0 {
                *draft = trial;
                if let Some(se) = self.sketch_session.as_mut() {
                    se.forget_removed(&draft.sketch);
                    se.edit_label = Some(crate::msg!("lost-delete-geometry"));
                }
                self.observe_sketch(false);
            }
            return Ok(n);
        }
        self.try_close_sketch()?;
        match self.document.delete_lost_geometry(sketch, targets) {
            Ok(n) => {
                if n > 0 {
                    self.undo_label_hint = Some(|| tr!("lost-delete-geometry"));
                    self.refresh();
                }
                Ok(n)
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// „Neu verknüpfen“ im Dialog (Ruling F9): öffnet die Skizze `sketch` (falls zu) und setzt
    /// die Wahl der Sitzung ([`crate::sketch_state::RelinkPick`]); der nächste passende Klick in
    /// der Ansicht (dieselbe Auswahl wie „Projizieren“ bzw. bei eingezogener 3D-Geometrie wie
    /// „3D-Geometrie einbeziehen“) ruft [`AppState::relink_pick`] bzw.
    /// [`AppState::relink_include_pick`]. Esc nimmt
    /// die Wahl zurück. Fehler (Meldung auch in `message`): keine Kopie, Art nicht wählbar. Bei
    /// offener Skizze zählen die Kopien des Entwurfs.
    pub fn start_relink(&mut self, sketch: FeatureId, target: CopyTarget) -> Result<(), String> {
        let copies = match self.sketch_draft.as_ref() {
            Some(draft) if self.open_sketch_id() == Some(sketch) => Some(&draft.copies),
            _ => match self.document.feature(sketch).map(|f| &f.kind) {
                Some(FeatureKind::Sketch(def)) => Some(&def.copies),
                _ => None,
            },
        };
        let family = copies
            .and_then(|cs| cs.iter().find(|c| c.target == target))
            .map(|c| c.source.clone());
        let Some(family) = family else {
            return self.fail(tr!("feature-relink-no-copy"));
        };
        if !relink_pickable(&family) {
            return self.fail(tr!("lost-relink-unsupported"));
        }
        if self.open_sketch_id() != Some(sketch) {
            self.open_sketch(sketch)?;
        }
        let Some((se, sk)) = self.session_sketch_mut() else {
            return self.fail(tr!("state-no-open-sketch"));
        };
        se.set_tool(sk, crate::sketch_state::Tool::Select);
        se.relink = Some(crate::sketch_state::RelinkPick { target, family });
        se.message = Some(crate::msg!("lost-relink-pick"));
        Ok(())
    }

    /// Der Klick der Wahl „Neu verknüpfen“ auf `picked` (Kante, Fläche oder Kurve einer früheren
    /// Skizze, wie bei „Projizieren“): Passt er zur Familie, wird er die neue Herkunft
    /// ([`AppState::relink_projection`]); sonst bleibt die Wahl, und die Meldung der Sitzung nennt
    /// den Grund.
    pub fn relink_pick(&mut self, picked: ProjectTarget) -> Result<(), String> {
        let r = self.try_relink_pick(picked);
        self.report_to_session(r.map(|()| 1)).map(|_| ())
    }

    fn try_relink_pick(&mut self, picked: ProjectTarget) -> Result<(), Msg> {
        let pick = self
            .sketch_session
            .as_ref()
            .and_then(|se| se.relink.clone())
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?;
        let source = self.relink_source(&pick.family, picked)?;
        self.try_relink(pick.target, source)
    }

    /// Wie [`AppState::relink_pick`] für eingezogene 3D-Geometrie (Ruling T18-1): Der Klick
    /// `pick` (dieselbe Auswahl wie „3D-Geometrie einbeziehen“: Ecke, Kante, Fläche, Ebene, Achse,
    /// Ursprung, Kurve einer früheren Skizze) wird über [`AppState::include_ref`] die neue Herkunft.
    /// Eine projizierte Achse nimmt genauso eine andere Achse. Eine andere Art als die verlorene
    /// lehnt es ab (die Wahl bleibt).
    pub fn relink_include_pick(&mut self, pick: IncludePick) -> Result<(), String> {
        let r = self.try_relink_include(pick);
        self.report_to_session(r.map(|()| 1)).map(|_| ())
    }

    fn try_relink_include(&mut self, pick: IncludePick) -> Result<(), Msg> {
        let relink = self
            .sketch_session
            .as_ref()
            .and_then(|se| se.relink.clone())
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?;
        let r = self.include_ref(pick)?;
        let source = match relink.family {
            CopySource::Projected(_) if r.is_axis() || r.is_point() => CopySource::Projected(r),
            _ => CopySource::Include(r),
        };
        if !relink.family.same_family(&source) {
            return Err(crate::msg!("lost-relink-wrong-pick"));
        }
        self.try_relink(relink.target, source)
    }

    /// Die neue Herkunft der Familie `family` aus dem Klick `picked`; Schnitt und Silhouette
    /// behalten den Stückindex der alten Herkunft.
    fn relink_source(&self, family: &CopySource, picked: ProjectTarget) -> Result<CopySource, Msg> {
        use planora_feature::IncludeRef;
        let tol = self.kernel.tolerance;
        let edge = |b: usize, e: Id<Edge>| -> Result<planora_feature::EdgeRef, Msg> {
            planora_feature::EdgeRef::from_edge(&self.solid_before_sketch(b)?, e, &tol)
                .map_err(|err| crate::msg!("state-edge-copy-failed", error = err.to_string()))
        };
        let face = |b: usize, f: Id<Face>| -> Result<planora_feature::FaceRef, Msg> {
            planora_feature::FaceRef::from_face(&self.solid_before_sketch(b)?, f, &tol)
                .map_err(|e| crate::msg!("state-face-link-failed", error = e.to_string()))
        };
        Ok(match (family, picked) {
            (CopySource::Edge(_), ProjectTarget::Edge(b, e)) => CopySource::Edge(edge(b, e)?),
            (CopySource::Include(IncludeRef::Edge(_)), ProjectTarget::Edge(b, e)) => {
                CopySource::Include(IncludeRef::Edge(edge(b, e)?))
            }
            (CopySource::Section { index, .. }, ProjectTarget::Face(b, f)) => CopySource::Section {
                face: face(b, f)?,
                index: *index,
            },
            (CopySource::Silhouette { index, .. }, ProjectTarget::Face(b, f)) => {
                CopySource::Silhouette {
                    face: face(b, f)?,
                    index: *index,
                }
            }
            (CopySource::Include(IncludeRef::FaceBoundary(_)), ProjectTarget::Face(b, f)) => {
                CopySource::Include(IncludeRef::FaceBoundary(face(b, f)?))
            }
            // Isokurve (Skizzen 11b): neue Fläche, Richtung und Anteil bleiben.
            (
                CopySource::Isoparametric {
                    direction, value, ..
                },
                ProjectTarget::Face(b, f),
            ) => CopySource::Isoparametric {
                face: face(b, f)?,
                direction: *direction,
                value: *value,
            },
            (CopySource::SketchCurve { .. }, ProjectTarget::SketchCurve(sketch, curve)) => {
                self.check_source_sketch(sketch)?;
                CopySource::SketchCurve { sketch, curve }
            }
            (
                CopySource::Include(IncludeRef::SketchCurve { .. }),
                ProjectTarget::SketchCurve(sketch, curve),
            ) => {
                self.check_source_sketch(sketch)?;
                CopySource::Include(IncludeRef::SketchCurve { sketch, curve })
            }
            _ => return Err(crate::msg!("lost-relink-wrong-pick")),
        })
    }

    /// „Neu verknüpfen“ in der offenen Skizze: gibt der Kopie mit dem Ziel `target` (bei Gruppen
    /// der ganzen Gruppe, [`planora_feature::relink_copies`]) die Herkunft `source` und führt sie
    /// sofort nach, wie die Neuberechnung ([`Document::follow_draft_copies`]). Genau ein
    /// Skizzen-Schritt („Neu verknüpfen“); die Wahl endet. Andere Familie, keine Kopie oder eine
    /// Quelle, der die Kurve nicht folgen kann: Fehler, nichts geändert (die Wahl bleibt).
    pub fn relink_projection(
        &mut self,
        target: CopyTarget,
        source: CopySource,
    ) -> Result<(), String> {
        let r = self.try_relink(target, source);
        self.report_to_session(r.map(|()| 1)).map(|_| ())
    }

    fn try_relink(&mut self, target: CopyTarget, source: CopySource) -> Result<(), Msg> {
        let id = self
            .open_sketch_id()
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?;
        // Offene Änderungen vorher als eigener Schritt, damit dieser nur das Verknüpfen enthält.
        self.observe_sketch(false);
        let draft = self
            .sketch_draft
            .as_ref()
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?;
        let old = draft
            .copies
            .iter()
            .find(|c| c.target == target)
            .map(|c| c.source.clone())
            .ok_or_else(|| crate::msg!("feature-relink-no-copy"))?;
        if !old.same_family(&source) {
            return Err(crate::msg!("feature-relink-kind"));
        }
        if old == source {
            // Dieselbe Herkunft: nichts zu tun, die Wahl endet ohne Schritt.
            if let Some(se) = self.sketch_session.as_mut() {
                se.relink = None;
                se.message = None;
            }
            return Ok(());
        }
        let mut trial = draft.clone();
        planora_feature::relink_copies(&mut trial, target, &old, &source);
        let group: Vec<CopyTarget> = trial
            .copies
            .iter()
            .filter(|c| c.source == source)
            .map(|c| c.target)
            .collect();
        let lost = self
            .document
            .follow_draft_copies(id, &mut trial, &group)
            .map_err(|e| Msg::Raw(e.to_string()))?;
        if lost.contains(&target) {
            return Err(crate::msg!("lost-relink-failed"));
        }
        self.sketch_draft = Some(trial);
        if let Some(se) = self.sketch_session.as_mut() {
            se.relink = None;
            se.message = None;
            se.edit_label = Some(crate::msg!("lost-relink"));
        }
        self.observe_sketch(false);
        Ok(())
    }

    /// Hängt für jeden beim Fang an einer Körperecke eingezogenen Punkt der offenen Skizze, der
    /// noch lebt, seine Verknüpfung mit der Ecke an (`CopySource::Include(Vertex)`, A7) und leert
    /// die Liste der Sitzung.
    fn link_included_vertices(&mut self) {
        let (Some(mut se), Some(mut draft)) =
            (self.sketch_session.take(), self.sketch_draft.take())
        else {
            return;
        };
        link_vertices(self, &mut se, &mut draft);
        self.sketch_session = Some(se);
        self.sketch_draft = Some(draft);
    }

    /// Rechnet die fangbaren Körperecken der offenen Skizze neu (nach dem Umschalten der Sperre,
    /// Spec §8); ohne offene Skizze geschieht nichts.
    pub(crate) fn refresh_body_vertices(&mut self) {
        let Some(id) = self.sketch_session.as_ref().map(|se| se.sketch) else {
            return;
        };
        let Some(frame) = self.sketch_draft.as_ref().map(|d| *d.sketch.frame()) else {
            return;
        };
        let list = self.body_vertices(id, &frame);
        if let Some(se) = self.sketch_session.as_mut() {
            se.body_vertices = list;
        }
    }

    /// Die Körperecken vor der Skizze `id` in Skizzenkoordinaten von `frame`, je Ecke einmal
    /// (Fang beim Zeichnen in 3D, A7). Ausgeblendete und gesperrte („Nicht auswählbar“, Spec §8)
    /// Körper fangen nicht.
    fn body_vertices(&self, id: FeatureId, frame: &Frame) -> Vec<crate::sketch_draw3::BodyVertex> {
        let visible = self.document.visible_bodies_before(id);
        // Ecken auf der weggeschnittenen Seite (Querschnitt, Schnitt) sind nicht zu fangen.
        let cuts = self.active_cuts();
        let mut out = Vec::new();
        for (j, b) in self.bodies.iter().enumerate() {
            if !self.is_body_pickable(j) {
                continue;
            }
            let Some(v) = visible.iter().find(|v| v.body == b.source) else {
                continue;
            };
            let solid = v.solid;
            let mut seen = std::collections::HashSet::new();
            for (e, edge) in solid.edges.iter() {
                for (vid, end) in [(edge.start, false), (edge.end, true)] {
                    if seen.insert(vid)
                        && let Some(vx) = solid.vertices.get(vid)
                        && !cuts.cuts(vx.point)
                    {
                        out.push(crate::sketch_draw3::BodyVertex {
                            at: frame.to_local(vx.point),
                            body: j,
                            edge: e,
                            end,
                        });
                    }
                }
            }
        }
        out
    }

    // ---- Rückgängig in der offenen Skizze (R10) ------------------------------------------

    /// Verlauf der offenen Skizze (lesen); `None` ohne offene Skizze (er lebt genau so lange
    /// wie die Sitzung).
    pub fn sketch_history(&self) -> Option<&History<SketchFeature>> {
        self.sketch_history.as_ref()
    }

    /// Eine noch nicht als Schritt erfasste Änderung am Entwurf (er gleicht nicht dem letzten
    /// Bild: anderer Stand der Skizze oder andere Kopien): Verlauf und Entwurf, dazu, ob sie
    /// aufgeschoben ist ([`deferred_by_tool`], offener erster Klick eines Werkzeugs).
    fn sketch_open_change(&self) -> Option<(&History<SketchFeature>, &SketchFeature, bool)> {
        let se = self.sketch_session.as_ref()?;
        let h = self.sketch_history.as_ref()?;
        let draft = self.sketch_draft.as_ref()?;
        if draft == h.current() {
            return None;
        }
        Some((h, draft, deferred_by_tool(se, h.current(), draft)))
    }

    /// Am Ende eines Bildes bei offener Skizze (R4, R10): Weicht der Entwurf vom letzten Bild ab
    /// und läuft keine Geste (Maustaste, Eingabefeld), wird er ein Schritt mit dem Namen aus
    /// dem Vergleich ([`describe_sketch_change`](crate::undo_labels::describe_sketch_change)).
    /// Ziehen eines Punktes ist so ein Schritt; der erste Klick eines Werkzeugs bleibt offen,
    /// bis das Element entsteht.
    /// Vorher entfallen im Entwurf die Formeln an Maßen, die keine haben können (gelöscht,
    /// anzeigend), damit kein Bild des Verlaufs sie trägt.
    pub fn observe_sketch(&mut self, gesture: bool) {
        if let Some(draft) = self.sketch_draft.as_mut() {
            draft.prune_formulas();
        }
        if gesture {
            return;
        }
        let Some((_, _, false)) = self.sketch_open_change() else {
            // Kein Schritt: ein Schrittname eines Werkzeugs gehört zu keiner Änderung mehr.
            if self.sketch_open_change().is_none()
                && let Some(se) = self.sketch_session.as_mut()
            {
                se.edit_label = None;
                se.included_vertices.clear();
                se.replace_step = false;
            }
            return;
        };
        // Die Verknüpfungen eingezogener Eckpunkte (A7) kommen mit dem Schritt dazu.
        self.link_included_vertices();
        let Some((h, draft, _)) = self.sketch_open_change() else {
            return;
        };
        // Bestätigtes Verschieben der eingefügten Kopie: kein zweiter Schritt, das Bild des
        // Schritts „Einfügen“ wird ersetzt (Skizzen 11b, Spec-Entscheidung 5). Der Name bleibt.
        let replace = self
            .sketch_session
            .as_ref()
            .is_some_and(|se| se.replace_step)
            && h.undo_len() > 0;
        if replace {
            let after = draft.clone();
            let bytes = sketch_bytes(&after);
            if let Some(h) = self.sketch_history.as_mut() {
                h.replace_current(after, bytes);
            }
            if let Some(se) = self.sketch_session.as_mut() {
                se.edit_label = None;
                se.replace_step = false;
            }
            return;
        }
        let label = self.sketch_label(h.current(), draft);
        crate::diag::step(&crate::diag::in_english(|| {
            self.sketch_label(h.current(), draft)
        }));
        let after = draft.clone();
        let bytes = sketch_bytes(&after);
        if let Some(h) = self.sketch_history.as_mut() {
            h.record(after, bytes, label);
        }
        if let Some(se) = self.sketch_session.as_mut() {
            se.edit_label = None;
        }
    }

    // ---- Zwischenablage der Skizze (Skizzen 11b, Task 3) ----------------------------------

    /// Die Auswahl der offenen Skizze als Zwischenablage. Ändert die Skizze nicht; die Meldung
    /// sagt, wie viele Elemente es sind. Fehler: keine Skizze offen, nichts gewählt, Text auf
    /// einem Pfad ohne seinen Pfad.
    pub fn copy_sketch_selection(&mut self) -> Result<planora_feature::FeatureClip, Msg> {
        let (Some(se), Some(sf)) = (self.sketch_session.as_mut(), self.sketch_draft.as_ref())
        else {
            return Err(crate::msg!("state-no-open-sketch"));
        };
        let set = clip_set_of(se, &sf.sketch);
        let n = set.curves.len() + set.points.len();
        if n == 0 {
            let m = crate::msg!("sketch-nothing-selected");
            se.message = Some(m.clone());
            return Err(m);
        }
        let frame = *sf.sketch.frame();
        match planora_feature::copy_selection(sf, &frame, &set) {
            Ok(clip) => {
                se.message = Some(crate::msg!("sketch-copy-done", n = n));
                Ok(clip)
            }
            Err(e) => {
                let m = crate::sketch_state::err(e);
                se.message = Some(m.clone());
                Err(m)
            }
        }
    }

    /// Ausschneiden: kopieren und die Auswahl wie mit Entf löschen (Löschregel der Skizze), ein
    /// Schritt „Ausschneiden“. Scheitert das Kopieren, bleibt die Skizze, wie sie war.
    pub fn cut_sketch_selection(&mut self) -> Result<planora_feature::FeatureClip, Msg> {
        // Dieselben Sperren wie Entf (`sketch_view`): mitten in einem Zug, in der offenen Anordnung
        // und im offenen Abschnitt „Text“ gehört die Auswahl dem Werkzeug; dann geschieht nichts
        // (auch keine Zwischenablage, keine Meldung).
        if self
            .sketch_session
            .as_ref()
            .is_some_and(|se| se.in_gesture() || se.runs_pattern() || se.runs_text())
        {
            return Err(Msg::Join(Vec::new()));
        }
        // Was davor offen war, ist ein eigener Schritt.
        self.observe_sketch(false);
        let clip = self.copy_sketch_selection()?;
        if let Some((se, sf)) = self.session_draft_mut() {
            se.delete_selection_in(sf);
            sf.prune_formulas();
            se.edit_label = Some(crate::msg!("undo-sketch-cut"));
        }
        self.observe_sketch(false);
        Ok(clip)
    }

    /// Einfügen: die Zwischenablage an die Lage der Quelle in die offene Skizze, ein Schritt
    /// „Einfügen“. Danach sind alle eingefügten Elemente gewählt und Verschieben/Kopieren ist
    /// damit offen (`TransformState::pasted`); ein bestätigtes Verschieben ersetzt das Bild dieses
    /// Schritts, ein Abbruch lässt die Kopie an der Quelllage. Enthält die Kopie einen festen
    /// Spline, bleibt sie gewählt, das Werkzeug geht nicht auf, und eine Meldung sagt es. Ein
    /// Fehler (etwa „sketch-move-fixed“ beim Einfügen von 3D-Inhalt in eine andere Ebene) ändert
    /// nichts.
    pub fn paste_sketch_clip(
        &mut self,
        clip: &planora_feature::FeatureClip,
    ) -> Result<planora_feature::PasteReport, Msg> {
        use crate::sketch_state::{Item, Tool};
        if self.sketch_session.is_none() || self.sketch_draft.is_none() {
            return Err(crate::msg!("state-no-open-sketch"));
        }
        // Was davor offen war, ist ein eigener Schritt; ein laufendes Werkzeug endet.
        self.observe_sketch(false);
        let scope = self.document.param_scope();
        let fonts = self.fonts.clone();
        let Some((se, sf)) = self.session_draft_mut() else {
            return Err(crate::msg!("state-no-open-sketch"));
        };
        se.set_tool(&mut sf.sketch, Tool::Select);
        let frame = *sf.sketch.frame();
        let before = sf.clone();
        let report = match planora_feature::paste_clip(sf, &frame, clip, &scope) {
            Ok(r) => r,
            Err(e) => {
                let m = crate::sketch_state::err(e);
                se.message = Some(m.clone());
                return Err(m);
            }
        };
        // Parameter im Text (Skizzen 11b): Ein eingefügter Text zeigt den Wert dieses Dokuments
        // (ein fehlender Parameter steht wörtlich da und warnt), im selben Schritt neu gesetzt.
        // Ohne Schriftliste setzt das Schließen der Skizze neu (`try_close_sketch`).
        planora_feature::text_refs::apply_shown(&mut sf.sketch, &scope);
        if let Some(lib) = &fonts {
            sf.sketch
                .reshape_texts(&crate::fonts_library::Guarded(lib.as_ref()));
        }
        if let Err(m) = se.solve_checked(&mut sf.sketch, &before.sketch) {
            *sf = before;
            se.message = Some(m.clone());
            return Err(m);
        }
        // Alle eingefügten Elemente sind gewählt: die Kurven und die freien Punkte. Ein neu
        // gesetzter Text kann andere Kurven haben als die Quelle: nur lebende, dazu alle
        // heutigen Kurven der eingefügten Texte.
        let mut curves: Vec<CurveId> = report
            .map
            .curves
            .values()
            .copied()
            .filter(|&c| sf.sketch.curve(c).is_some())
            .collect();
        for t in report.map.texts.values() {
            if let Some(d) = sf.sketch.text(*t) {
                for &c in &d.curves {
                    if !curves.contains(&c) {
                        curves.push(c);
                    }
                }
            }
        }
        let grown = sf.sketch.transform_set(&curves, &[]);
        let mut selection: Vec<Item> = curves.iter().map(|&c| Item::Curve(c)).collect();
        selection.extend(
            report
                .map
                .points
                .values()
                .filter(|p| !grown.points.contains(p) && sf.sketch.point_xy(**p).is_ok())
                .map(|&p| Item::Point(p)),
        );
        let points: Vec<PointId> = report
            .map
            .points
            .values()
            .copied()
            .filter(|&p| sf.sketch.point_xy(p).is_ok())
            .collect();
        se.selection = selection.clone();
        se.drop_curve_picks();
        se.edit_label = Some(crate::msg!("undo-sketch-paste"));
        let mut notes = Vec::new();
        if clip.made_free > 0 {
            notes.push(crate::msg!("sketch-paste-made-free", n = clip.made_free));
        }
        if report.formulas_dropped > 0 {
            notes.push(crate::msg!(
                "sketch-paste-formulas-dropped",
                n = report.formulas_dropped
            ));
        }
        if report.constraints_dropped > 0 {
            notes.push(crate::msg!(
                "sketch-move-dropped",
                n = report.constraints_dropped
            ));
        }
        // Ein fester Spline in der Kopie: Sie lässt sich nicht verschieben.
        let movable = !paste_is_fixed(&sf.sketch, &curves, &points);
        if !movable {
            notes.push(crate::msg!("sketch-paste-fixed-spline"));
        }
        se.message = match notes.len() {
            0 => None,
            1 => notes.pop(),
            _ => Some(Msg::Join(notes)),
        };
        // Die Kopie ist ein Schritt, bevor sie bewegt wird.
        self.observe_sketch(false);
        if movable && let Some((se, sf)) = self.session_draft_mut() {
            let message = se.message.take();
            se.set_tool(&mut sf.sketch, Tool::MoveCopy);
            se.transform.selection_before = selection;
            se.transform.pasted = true;
            se.message = message;
        }
        Ok(report)
    }

    /// Rückgängig in der offenen Skizze. Offene Änderungen werden vorher ein Schritt. Bleibt
    /// danach nur ein offener erster Klick eines Werkzeugs (aufgeschoben), nimmt Rückgängig nur
    /// diesen zurück (wie Esc, samt dem gesetzten Punkt) und lässt den Verlauf, wie er ist; sonst
    /// den letzten Schritt. Der Entwurf wird jeweils der Klon des Bildes (gleicher Stand);
    /// laufendes Werkzeug, Auswahl, Ziehen und Meldung entfallen, der Lösungsbericht wird neu
    /// bestimmt ([`SketchSession::after_history_jump`]). Das Dokument bleibt unberührt.
    /// `false`: keine Skizze offen oder nichts zurückzunehmen.
    pub fn undo_sketch(&mut self) -> bool {
        self.sketch_jump(true)
    }

    /// Gegenstück zu [`AppState::undo_sketch`]; bei einem offenen ersten Klick gibt es nichts zu
    /// wiederholen.
    pub fn redo_sketch(&mut self) -> bool {
        self.sketch_jump(false)
    }

    fn sketch_jump(&mut self, back: bool) -> bool {
        // Mitten im Griffzug nimmt Rückgängig nur den Zug zurück: Die Skizze hat er nicht berührt.
        if back
            && let Some(se) = self.sketch_session.as_mut()
            && se.grip_drag.is_some()
        {
            se.abort_grip();
            return true;
        }
        // Ebenso mitten im Griffzug an der Skizze: Er geht ganz zurück, auch ein Einschalten.
        if back
            && let Some((se, sk)) = self.session_sketch_mut()
            && se.abort_handle_drag(sk)
        {
            return true;
        }
        self.observe_sketch(false);
        let AppState {
            sketch_session: Some(se),
            sketch_draft: Some(draft),
            sketch_history: Some(h),
            ..
        } = self
        else {
            return false;
        };
        let target = if *draft != *h.current() {
            // Nur noch ein aufgeschobener erster Klick ist offen.
            if !back {
                return false;
            }
            h.current().clone()
        } else {
            let target = if back { h.peek_undo() } else { h.peek_redo() };
            let Some(target) = target.cloned() else {
                return false;
            };
            if back {
                h.commit_undo();
            } else {
                h.commit_redo();
            }
            target
        };
        *draft = target;
        se.after_history_jump(&draft.sketch);
        true
    }

    /// Name des Schritts, den Rückgängig in der offenen Skizze zurücknähme (eine noch offene
    /// Änderung zählt mit, auch ein offener erster Klick); `None`: nichts da.
    pub fn sketch_undo_label(&self) -> Option<String> {
        match self.sketch_open_change() {
            // Nur ein offener erster Klick: Rückgängig nimmt diesen Punkt zurück.
            Some((h, draft, true)) => Some(crate::undo_labels::describe_sketch_change(
                h.current(),
                draft,
            )),
            Some((h, draft, false)) => Some(self.sketch_label(h.current(), draft)),
            None => self.sketch_history()?.undo_label().map(str::to_string),
        }
    }

    /// Name eines Skizzenschritts; offene Punkte des laufenden Werkzeugs gehören zum nächsten
    /// Element und benennen ihn nicht.
    ///
    /// Hat ein Werkzeug den Namen gesetzt (Stutzen, Dehnen, Brechen: `edit_label`), gilt
    /// dieser; [`observe_sketch`](Self::observe_sketch) leert ihn mit dem Schritt.
    fn sketch_label(&self, before: &SketchFeature, after: &SketchFeature) -> String {
        if let Some(label) = self
            .sketch_session
            .as_ref()
            .and_then(|se| se.edit_label.as_ref())
        {
            return label.text();
        }
        let open = self
            .sketch_session
            .as_ref()
            .map_or(&[][..], |se| se.pending.as_slice());
        crate::undo_labels::describe_sketch_change_beside(before, after, open)
    }

    /// Name des Schritts, den Wiederholen in der offenen Skizze herstellte. Bei einer offenen
    /// Änderung (auch einem offenen ersten Klick) gibt es nichts zu wiederholen: `None`.
    pub fn sketch_redo_label(&self) -> Option<String> {
        if self.sketch_open_change().is_some() {
            return None;
        }
        self.sketch_history()?.redo_label().map(str::to_string)
    }

    /// Verwirft Sitzung und Entwurf (das Skizzen-Feature gibt es nicht mehr).
    fn discard_sketch(&mut self) {
        self.sketch_draft = None;
        self.sketch_history = None;
        if let Some(se) = self.sketch_session.take() {
            // Abbruch des Bearbeitens: Der Marker kehrt zurück (Spec §4.10).
            self.end_edit_of(se.sketch);
            self.restore_camera();
        }
    }

    fn restore_camera(&mut self) {
        self.sketch_fit = None;
        if let Some(saved) = self.saved_camera.take() {
            // Zurück in das Fenster der Skizze (beim Aufteilen und Zusammenlegen nachgeführt,
            // siehe `split_view_four`, `join_views`); passt die Zahl trotzdem nicht, ins aktive.
            let i = if saved.count == self.panes.panes().len() {
                saved.pane
            } else {
                self.panes.active_index()
            };
            let pane = &mut self.panes.panes_mut()[i];
            let mut cam = saved.camera;
            // Seitenverhältnis und freies Rechteck gehören zum aktuellen Fenster.
            crate::view_panes::keep_view_size(&mut cam, &pane.camera);
            pane.camera = cam;
        }
        self.rebuild_scene();
    }

    /// Nach dem Löschen von Features: Auswahl, Dialogwünsche und eine Sitzung auf gelöschte
    /// Features aufgeben. Eine überlebende Skizze ist vor dem Löschen schon beendet worden
    /// (ihr Entwurf übernommen), Kantenkopien hängen also im Dokument und werden mitgelöscht.
    fn forget_deleted(&mut self) {
        if self
            .selected_feature
            .is_some_and(|id| self.document.feature(id).is_none())
        {
            self.selected_feature = None;
        }
        let gone = |doc: &Document, id: &FeatureId| doc.feature(*id).is_none();
        if self
            .edit_request
            .as_ref()
            .is_some_and(|id| gone(&self.document, id))
        {
            self.edit_request = None;
        }
        {
            let doc = &self.document;
            self.plugin_edit_requests.retain(|id| !gone(doc, id));
        }
        if self
            .rename_draft
            .as_ref()
            .is_some_and(|(id, _)| gone(&self.document, id))
        {
            self.rename_draft = None;
        }
        self.forget_gone_groups();
        if self
            .open_sketch_id()
            .is_some_and(|id| gone(&self.document, &id))
        {
            self.discard_sketch();
        }
    }

    /// Projiziert die Kante `edge` des sichtbaren Körpers `body` verknüpft in die geöffnete
    /// Skizze (Kurzform von [`AppState::project_into_sketch`]).
    pub fn project_edge_into_sketch(&mut self, body: usize, edge: Id<Edge>) -> Result<(), String> {
        self.project_into_sketch(ProjectTarget::Edge(body, edge), true)
            .map(|_| ())
    }

    /// Fusion „Projizieren“ (Skizzen 6): projiziert eine Kante, alle Kanten der Schleifen einer
    /// Fläche (außen und Löcher) oder alle Kanten eines Körpers in die geöffnete Skizze, als feste,
    /// normale Kurven. Kanten, die nur ein Punkt wären, und Nähte entfallen; deckungsgleiche
    /// Projektionen kommen nur einmal, auch gegen schon projizierte Kurven der Skizze. Mit `link`
    /// bekommt jede Kurve ihren Verweis auf die Kante und folgt dem Körper. Freiformkanten werden
    /// übersprungen und in der Meldung gezählt. Nur Körper, die vor dem Skizzen-Feature sichtbar
    /// sind, sind erlaubt. Liefert die Zahl neuer Kurven; alles ist ein Rückgängig-Schritt.
    /// Fehler stehen auch in der Meldung der Sitzung.
    pub fn project_into_sketch(
        &mut self,
        target: ProjectTarget,
        link: bool,
    ) -> Result<usize, String> {
        let r = self.try_project(target, link);
        self.report_to_session(r)
    }

    /// Fusion „Schneiden“ (Skizzen 6): schneidet die Skizzenebene mit einer Fläche oder allen
    /// Flächen eines Körpers und legt je Schnittstück eine feste, normale Kurve in die geöffnete
    /// Skizze. Jede Kurve ist mit ihrer Fläche verknüpft (`CopySource::Section`) und folgt dem
    /// Körper. Kann der Rechner eine getroffene Fläche nicht schneiden (Freiform, Lage ohne
    /// Rechenweg), entsteht nichts und die Meldung nennt den Grund. Kanten lassen sich nicht
    /// schneiden. Liefert die Zahl neuer Kurven; alles ist ein Rückgängig-Schritt. Fehler stehen
    /// auch in der Meldung der Sitzung.
    pub fn intersect_into_sketch(&mut self, target: ProjectTarget) -> Result<usize, String> {
        let r = self.try_intersect(target);
        self.report_to_session(r)
    }

    /// Fusion „Silhouette“ (Skizzen 6): legt den Umriss der Fläche `face` des sichtbaren Körpers
    /// `body` in Blickrichtung der Skizzenebene (ihre Normale) als feste, normale Kurven in die
    /// geöffnete Skizze, verknüpft über `CopySource::Silhouette`. Fehler des Rechners wie bei
    /// [`AppState::intersect_into_sketch`]. Ein Rückgängig-Schritt.
    pub fn silhouette_into_sketch(&mut self, body: usize, face: Id<Face>) -> Result<usize, String> {
        let r = self.try_silhouette(body, face);
        self.report_to_session(r)
    }

    /// Ein Fehler eines Befehls steht auch in der Meldung der Skizzensitzung.
    fn report_to_session(&mut self, r: Result<usize, Msg>) -> Result<usize, String> {
        r.map_err(|m| {
            let text = m.text();
            if let Some(se) = self.sketch_session.as_mut() {
                se.message = Some(m);
            }
            text
        })
    }

    /// Der Körper `body` (Index in [`AppState::bodies`]), wie er vor der geöffneten Skizze
    /// sichtbar ist; nur diese Körper lassen sich in die Skizze bringen.
    pub(crate) fn solid_before_sketch(&self, body: usize) -> Result<Solid, Msg> {
        let id = self
            .open_sketch_id()
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?;
        let source = self
            .bodies
            .get(body)
            .map(|b| b.source)
            .ok_or_else(|| crate::msg!("state-body-not-found"))?;
        self.document
            .visible_bodies_before(id)
            .into_iter()
            .find(|v| v.body == source)
            .map(|v| v.solid.clone())
            .ok_or_else(|| crate::msg!("state-edge-body-later"))
    }

    fn try_project(&mut self, target: ProjectTarget, link: bool) -> Result<usize, Msg> {
        let body = match target {
            ProjectTarget::Edge(b, _) | ProjectTarget::Face(b, _) | ProjectTarget::Body(b) => b,
            ProjectTarget::SketchCurve(sketch, curve) => {
                // Skizzen 10, Spec 3: dieselbe Rechnung wie die Neuberechnung
                // (`CopySource::SketchCurve`, Kurve in Raumlage, wie eine Kante projiziert).
                let piece = self.source_sketch_curve(sketch, curve)?;
                let source = link.then_some(CopySource::SketchCurve { sketch, curve });
                return self.place_projection(
                    &[piece],
                    &[source],
                    true,
                    0,
                    crate::msg!("sketch-project-nothing-new"),
                    crate::msg!("undo-edge-project"),
                );
            }
            ProjectTarget::Point(point) => {
                let r = self.include_ref(point.into())?;
                let (idx, frame) = self.open_sketch_place()?;
                let at = planora_feature::projected_point(&self.document, idx, &frame, &r)
                    .ok_or_else(|| crate::msg!("sketch-include-failed"))?;
                let source = CopySource::Projected(r);
                let known = |d: &SketchFeature| d.copies.iter().any(|c| c.source == source);
                if link && self.sketch_draft.as_ref().is_some_and(known) {
                    return Err(crate::msg!("sketch-project-nothing-new"));
                }
                return self.place_groups(
                    vec![(vec![Included::Point(at)], source)],
                    link,
                    crate::msg!("undo-edge-project"),
                );
            }
            ProjectTarget::Axis(axis) => {
                // Dieselbe Strecke wie „3D-Geometrie einbeziehen“ und wie die Neuberechnung.
                let r = self.include_ref(axis.into())?;
                let (idx, frame) = self.open_sketch_place()?;
                let piece = planora_feature::axis_piece(&self.document, idx, &frame, &r)
                    .ok_or_else(|| crate::msg!("sketch-include-failed"))?;
                if along(piece.0.point(piece.1), piece.0.point(piece.2), frame.z) {
                    return Err(crate::msg!("sketch-project-axis-perpendicular"));
                }
                let source = link.then_some(CopySource::Projected(r));
                return self.place_projection(
                    &[piece],
                    &[source],
                    true,
                    0,
                    crate::msg!("sketch-project-nothing-new"),
                    crate::msg!("undo-edge-project"),
                );
            }
        };
        let solid = self.solid_before_sketch(body)?;
        let tol = self.kernel.tolerance;
        let single = matches!(target, ProjectTarget::Edge(..));
        let edges = match target {
            ProjectTarget::Edge(_, e) => vec![e],
            ProjectTarget::Face(_, f) => {
                face_edges(&solid, f).ok_or_else(|| crate::msg!("state-face-not-found"))?
            }
            ProjectTarget::Body(_) => body_edges(&solid),
            // Oben schon abgeschlossen.
            ProjectTarget::SketchCurve(..) | ProjectTarget::Axis(_) | ProjectTarget::Point(_) => {
                Vec::new()
            }
        };
        // Je Kante Kurvenstück und (mit Verknüpfung) Verweis; eine Kante ohne Verweis wird
        // übersprungen, bei einer einzelnen Kante ist das ein Fehler wie früher.
        let mut pieces = Vec::with_capacity(edges.len());
        let mut sources = Vec::with_capacity(edges.len());
        // Übersprungene Kanten ohne Verweis (Freiform zählt die Sitzung selbst).
        let mut skipped_other = 0;
        for e in edges {
            let edge_ref = if link {
                match planora_feature::EdgeRef::from_edge(&solid, e, &tol) {
                    Ok(r) => Some(CopySource::Edge(r)),
                    Err(err) if single => {
                        return Err(crate::msg!(
                            "state-edge-copy-failed",
                            error = err.to_string()
                        ));
                    }
                    Err(_) => {
                        skipped_other += 1;
                        continue;
                    }
                }
            } else {
                None
            };
            let Some(edge) = solid.edges.get(e) else {
                return Err(crate::msg!("state-edge-copy-failed", error = String::new()));
            };
            pieces.push((edge.curve.clone(), edge.t0, edge.t1));
            sources.push(edge_ref);
        }
        // Der Schritt heißt wie der Befehl (Fusion „Projizieren“), auch ohne Verknüpfung.
        self.place_projection(
            &pieces,
            &sources,
            single,
            skipped_other,
            crate::msg!("sketch-project-nothing-new"),
            crate::msg!("undo-edge-project"),
        )
    }

    fn try_intersect(&mut self, target: ProjectTarget) -> Result<usize, Msg> {
        let (body, faces) = match target {
            ProjectTarget::Edge(..) | ProjectTarget::Axis(_) | ProjectTarget::Point(_) => {
                return Err(crate::msg!("sketch-pick-intersect"));
            }
            ProjectTarget::SketchCurve(sketch, curve) => {
                return self.try_intersect_curve(sketch, curve);
            }
            ProjectTarget::Face(b, f) => (b, Some(f)),
            ProjectTarget::Body(b) => (b, None),
        };
        let solid = self.solid_before_sketch(body)?;
        let frame = *self
            .sketch_draft
            .as_ref()
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?
            .sketch
            .frame();
        let faces: Vec<Id<Face>> = match faces {
            Some(f) if solid.faces.get(f).is_some() => vec![f],
            Some(_) => return Err(crate::msg!("state-face-not-found")),
            None => solid.faces.iter().map(|(f, _)| f).collect(),
        };
        let tol = self.kernel.tolerance;
        // Je Fläche einzeln geschnitten: Der Index eines Stücks zählt unter den Stücken seiner
        // Fläche, so wie `follow_copy` im Feature ihn beim Nachführen auflöst.
        self.place_face_pieces(
            &solid,
            &faces,
            |f| {
                planora_kernel::section_by_plane(&solid, &frame, Some(&[f]), &tol)
                    .map_err(|e| section_error(&e, true))
            },
            true,
        )
    }

    fn try_silhouette(&mut self, body: usize, face: Id<Face>) -> Result<usize, Msg> {
        let solid = self.solid_before_sketch(body)?;
        if solid.faces.get(face).is_none() {
            return Err(crate::msg!("state-face-not-found"));
        }
        let view = self
            .sketch_draft
            .as_ref()
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?
            .sketch
            .frame()
            .z;
        let tol = self.kernel.tolerance;
        self.place_face_pieces(
            &solid,
            &[face],
            |f| {
                planora_kernel::silhouette(&solid, f, view, &tol)
                    .map_err(|e| section_error(&e, false))
            },
            false,
        )
    }

    /// Schneiden und Silhouette: die Stücke der Flächen `faces` (je Fläche aus `pieces_of`),
    /// jedes verknüpft mit seiner Fläche und seinem Index unter den Stücken dieser Fläche
    /// (`section`: Schnitt, sonst Umriss). Ein Fehler des Rechners bricht alles ab, bevor etwas
    /// angelegt ist. Eine Fläche ohne Verweis zählt mit ihren Stücken als übersprungen; ist sie die
    /// einzige, ist das ein Fehler.
    fn place_face_pieces(
        &mut self,
        solid: &Solid,
        faces: &[Id<Face>],
        pieces_of: impl Fn(Id<Face>) -> Result<Vec<planora_kernel::SectionPiece>, Msg>,
        section: bool,
    ) -> Result<usize, Msg> {
        let tol = self.kernel.tolerance;
        let mut pieces = Vec::new();
        let mut sources = Vec::new();
        let mut skipped_other = 0;
        for &f in faces {
            let found = pieces_of(f)?;
            if found.is_empty() {
                continue;
            }
            let face = match planora_feature::FaceRef::from_face(solid, f, &tol) {
                Ok(r) => r,
                Err(e) if faces.len() == 1 => {
                    return Err(crate::msg!("state-face-link-failed", error = e.to_string()));
                }
                Err(_) => {
                    skipped_other += found.len();
                    continue;
                }
            };
            for (index, p) in found.into_iter().enumerate() {
                let face = face.clone();
                sources.push(Some(if section {
                    CopySource::Section { face, index }
                } else {
                    CopySource::Silhouette { face, index }
                }));
                pieces.push((p.curve, p.t0, p.t1));
            }
        }
        if pieces.is_empty() && skipped_other == 0 {
            return Err(if section {
                crate::msg!("sketch-intersect-nothing")
            } else {
                crate::msg!("sketch-silhouette-nothing")
            });
        }
        let (nothing, label) = if section {
            (
                crate::msg!("sketch-intersect-nothing-new"),
                crate::msg!("undo-sketch-intersect"),
            )
        } else {
            (
                crate::msg!("sketch-silhouette-nothing-new"),
                crate::msg!("undo-silhouette"),
            )
        };
        self.place_projection(&pieces, &sources, false, skipped_other, nothing, label)
    }

    /// Die Kurve `curve` der Skizze `sketch` in Raumlage als Quelle für die offene Skizze: Die
    /// Quelle muss im Verlauf davor stehen (Spec 10) und berechnet sein.
    fn source_sketch_curve(
        &self,
        sketch: FeatureId,
        curve: CurveId,
    ) -> Result<(planora_kernel::Curve, f64, f64), Msg> {
        self.check_source_sketch(sketch)?;
        self.document
            .sketch_of(sketch)
            .and_then(|sk| sk.curve_world(curve))
            .ok_or_else(|| crate::msg!("sketch-include-failed"))
    }

    /// Steht die Skizze `sketch` im Verlauf vor der offenen (Spec 10)? Sonst die Meldung.
    pub(crate) fn check_source_sketch(&self, sketch: FeatureId) -> Result<(), Msg> {
        let id = self
            .open_sketch_id()
            .ok_or_else(|| crate::msg!("state-no-open-sketch"))?;
        if planora_feature::sketch_source_allowed(&self.document, id, sketch) {
            Ok(())
        } else {
            Err(crate::msg!("sketch-source-sketch-later"))
        }
    }

    /// Stelle der offenen Skizze im Verlauf und ihre Ebene (Skizzenkoordinaten).
    fn open_sketch_place(&self) -> Result<(usize, Frame), Msg> {
        let no = || crate::msg!("state-no-open-sketch");
        let id = self.open_sketch_id().ok_or_else(no)?;
        let idx = self.document.index_of(id).ok_or_else(no)?;
        let frame = *self.sketch_draft.as_ref().ok_or_else(no)?.sketch.frame();
        Ok((idx, frame))
    }

    /// Schneiden mit einer Skizzenkurve (Skizzen 10, Spec 3): je Schnittpunkt mit der Ebene ein
    /// fester Punkt, alle in einer Gruppe mit der Herkunft `CopySource::SketchCurve` (dieselbe
    /// Rechnung wie die Neuberechnung). Ein Rückgängig-Schritt.
    fn try_intersect_curve(&mut self, sketch: FeatureId, curve: CurveId) -> Result<usize, Msg> {
        self.source_sketch_curve(sketch, curve)?;
        let (idx, frame) = self.open_sketch_place()?;
        let points =
            planora_feature::sketch_curve_points(&self.document, idx, &frame, sketch, curve)
                .ok_or_else(|| crate::msg!("sketch-intersect-curve-in-plane"))?;
        if points.is_empty() {
            return Err(crate::msg!("sketch-intersect-nothing"));
        }
        let pieces: Vec<Included> = points.into_iter().map(Included::Point).collect();
        self.place_included(
            &pieces,
            CopySource::SketchCurve { sketch, curve },
            crate::msg!("undo-sketch-intersect"),
        )
    }

    /// Fusion „3D-Geometrie einbeziehen“ (Skizzen 10, Spec 5, A4): holt Kante, Flächenrand,
    /// Ecke, Ebene, Achse, Ursprung oder eine Kurve einer früheren Skizze als feste 3D-Geometrie
    /// in Raumlage in die geöffnete Skizze, verknüpft (lila) mit ihrer Herkunft
    /// (`CopySource::Include`); mehrere Stücke bilden eine Gruppe. Gerechnet wird mit
    /// [`planora_feature::included_pieces`], also genau wie bei der Neuberechnung. Geht auch ohne
    /// den Haken „3D-Skizze“. Ein Rückgängig-Schritt; Fehler stehen auch in der Meldung der
    /// Sitzung, und die Skizze bleibt dann unverändert.
    pub fn include_into_sketch(&mut self, pick: IncludePick) -> Result<(), String> {
        let r = self.try_include(pick);
        self.report_to_session(r).map(|_| ())
    }

    fn try_include(&mut self, pick: IncludePick) -> Result<usize, Msg> {
        let r = self.include_ref(pick)?;
        let (idx, frame) = self.open_sketch_place()?;
        let pieces = planora_feature::included_pieces(&self.document, idx, &frame, &r)
            .filter(|p| !p.is_empty())
            .ok_or_else(|| crate::msg!("sketch-include-failed"))?;
        self.place_included(
            &pieces,
            CopySource::Include(r),
            crate::msg!("undo-include-3d"),
        )
    }

    /// Der dauerhafte Verweis zur Wahl `pick` (Körper vor der offenen Skizze, Ebenen und Skizzen
    /// davor).
    pub(crate) fn include_ref(
        &self,
        pick: IncludePick,
    ) -> Result<planora_feature::IncludeRef, Msg> {
        use planora_feature::{EdgeRef, FaceRef, IncludeRef, PlaneId, VertexRef};
        let (idx, _) = self.open_sketch_place()?;
        let tol = self.kernel.tolerance;
        let edge_ref = |solid: &Solid, e: Id<Edge>| {
            EdgeRef::from_edge(solid, e, &tol)
                .map_err(|err| crate::msg!("state-edge-copy-failed", error = err.to_string()))
        };
        // Ein BKS muss vor der Skizze stehen und berechnet sein.
        let ucs_before = |id| crate::ucs_part::check_before(self, id, self.open_sketch_id());
        Ok(match pick {
            IncludePick::Edge(b, e) => {
                IncludeRef::Edge(edge_ref(&self.solid_before_sketch(b)?, e)?)
            }
            IncludePick::Face(b, f) => {
                let solid = self.solid_before_sketch(b)?;
                IncludeRef::FaceBoundary(
                    FaceRef::from_face(&solid, f, &tol).map_err(|e| {
                        crate::msg!("state-face-link-failed", error = e.to_string())
                    })?,
                )
            }
            IncludePick::Vertex { body, edge, end } => IncludeRef::Vertex(VertexRef {
                edge: edge_ref(&self.solid_before_sketch(body)?, edge)?,
                end,
            }),
            IncludePick::Plane(p) => {
                if let PlaneId::Feature(f) = p
                    && !self.document.index_of(f.owner()).is_some_and(|i| i < idx)
                {
                    return Err(crate::msg!("sketch-include-plane-later"));
                }
                if let PlaneId::Ucs(id, _) = p {
                    ucs_before(id)?;
                }
                IncludeRef::Plane(p)
            }
            IncludePick::Axis(a) => IncludeRef::Axis(a),
            // Eine Konstruktionsachse muss vor der Skizze stehen und berechnet sein (TP 7 Nachtrag;
            // dieselbe Regel wie die Neuberechnung).
            IncludePick::ConstructionAxis(id) => {
                if planora_feature::axes::construction_axis_before(&self.document, id, idx)
                    .is_none()
                {
                    return Err(crate::msg!("sketch-include-failed"));
                }
                IncludeRef::ConstructionAxis(id)
            }
            // Ein Konstruktionspunkt muss vor der Skizze stehen und berechnet sein (TP 7 E2;
            // dieselbe Regel wie die Neuberechnung).
            IncludePick::ConstructionPoint(id) => {
                if planora_feature::points::construction_point_before(&self.document, id, idx)
                    .is_none()
                {
                    return Err(crate::msg!("sketch-include-failed"));
                }
                IncludeRef::ConstructionPoint(id)
            }
            IncludePick::UcsAxis(id, a) => {
                ucs_before(id)?;
                IncludeRef::UcsAxis(id, a)
            }
            IncludePick::UcsOrigin(id) => {
                ucs_before(id)?;
                IncludeRef::UcsOrigin(id)
            }
            IncludePick::Origin => IncludeRef::Origin,
            IncludePick::SketchCurve { sketch, curve } => {
                self.check_source_sketch(sketch)?;
                IncludeRef::SketchCurve { sketch, curve }
            }
        })
    }

    /// Fusion „Auf Fläche projizieren“ (Skizzen 10, Spec 6) bzw. „Schnittkurve“ (Spec 7) mit der
    /// Herkunft `source` ([`CopySource::OnSurface`] oder [`CopySource::Intersection`]): rechnet
    /// genau wie die Neuberechnung (Toleranz des Dokuments, Zeitgrenze
    /// [`planora_feature::surface_project::surface_budget`]) und legt die Stücke als verknüpfte
    /// 3D-Geometrie in die offene Skizze, als eine Gruppe. Ein Rückgängig-Schritt; trifft nichts
    /// oder dauert es zu lange, bleibt die Skizze unverändert, und die Meldung steht auch in der
    /// Sitzung. Liefert die Zahl der Stücke.
    pub fn surface_curves_into_sketch(&mut self, source: CopySource) -> Result<usize, String> {
        let r = self.try_surface_curves(source);
        self.report_to_session(r)
    }

    fn try_surface_curves(&mut self, source: CopySource) -> Result<usize, Msg> {
        use planora_feature::surface_project::{ProjectError, surface_budget};
        use planora_feature::{DocView, SURFACE_PROJECT_BUDGET, intersection_curve};
        let (idx, frame) = self.open_sketch_place()?;
        let view = DocView::new(&self.document, idx, frame);
        let tol = self.document.kernel().tolerance;
        let (pieces, label) = match &source {
            CopySource::OnSurface(p) => (
                planora_feature::project_to_surface(&view, p, &tol, surface_budget()),
                crate::msg!("undo-project-to-surface"),
            ),
            CopySource::Intersection(p) => (
                intersection_curve(&view, p, &tol, surface_budget()),
                crate::msg!("undo-intersection-curve"),
            ),
            _ => return Err(crate::msg!("sketch-include-failed")),
        };
        let pieces = pieces.map_err(|e| match e {
            ProjectError::NoHit => crate::msg!("feature-surface-no-hit"),
            ProjectError::TooSlow => crate::msg!(
                "feature-surface-too-slow",
                seconds = i64::try_from(SURFACE_PROJECT_BUDGET.as_secs()).unwrap_or(i64::MAX)
            ),
            ProjectError::Lost => crate::msg!("feature-surface-lost"),
        })?;
        self.place_included(&pieces, source, label)
    }

    /// Legt die Stücke `pieces` einer Quelle als feste Geometrie in die Skizze
    /// ([`SketchSession::include_pieces`]) und hängt je Stück seine Kopie an: dieselbe Herkunft
    /// `source`, Stückindex in der Reihenfolge der Stücke, Stückzahl der Gruppe. Benennt den
    /// Schritt mit `label`; liefert die Zahl der Stücke.
    fn place_included(
        &mut self,
        pieces: &[Included],
        source: CopySource,
        label: Msg,
    ) -> Result<usize, Msg> {
        self.place_groups(vec![(pieces.to_vec(), source)], true, label)
    }

    /// Wie [`AppState::place_included`] für mehrere Gruppen auf einmal (je Gruppe Stücke und
    /// Herkunft), alles in einem Schritt: Schlägt eine Gruppe fehl, bleibt die Skizze unverändert.
    /// Mit `linked == false` entstehen freie Kurven ohne Fixierung und ohne Eintrag in `copies`.
    fn place_groups(
        &mut self,
        groups: Vec<(Vec<Included>, CopySource)>,
        linked: bool,
        label: Msg,
    ) -> Result<usize, Msg> {
        let (Some(se), Some(draft)) = (self.sketch_session.as_mut(), self.sketch_draft.as_mut())
        else {
            return Err(crate::msg!("state-no-open-sketch"));
        };
        let all: Vec<Included> = groups.iter().flat_map(|(p, _)| p.iter().cloned()).collect();
        let targets = match se.include_pieces_as(&mut draft.sketch, &all, linked) {
            Ok(t) => t,
            Err(e) => return Err(se.message.clone().unwrap_or(Msg::Raw(e))),
        };
        if linked {
            let mut from = 0;
            for (pieces, source) in &groups {
                let part = &targets[from..from + pieces.len()];
                from += pieces.len();
                let of = u32::try_from(part.len()).unwrap_or(u32::MAX);
                for (k, target) in part.iter().enumerate() {
                    draft.copies.push(EdgeCopy {
                        target: *target,
                        source: source.clone(),
                        piece: u32::try_from(k).unwrap_or(u32::MAX),
                        of,
                    });
                }
            }
        }
        se.edit_label = Some(label);
        Ok(targets.len())
    }

    /// Fusion „Drehprofil“ (Skizzen 11b, Spec 5): rechnet mit
    /// [`planora_feature::spun_profile`] (wie die Neuberechnung) und legt die Kurven in die
    /// offene Skizze. Mit `linked` sind sie violett verknüpft (`CopySource::SpunProfile`, eine
    /// Gruppe), sonst freie Kurven ohne Fixierung und ohne Eintrag in `copies`. Mit
    /// `project_axis` kommt die Achse dazu: eine Kante als `Include(Edge)`, eine Ursprungsachse
    /// als `Include(Axis)`, eine Konstruktionsachse als
    /// `Include(ConstructionAxis)`, eine Linie einer früheren Skizze als `Include(SketchCurve)`; eine
    /// Linie der eigenen Skizze liegt schon da. Ein Rückgängig-Schritt („Drehprofil“); bei einem
    /// Fehler bleibt die Skizze unverändert, die Meldung steht auch in der Sitzung.
    pub fn add_spun_profile(
        &mut self,
        spec: planora_feature::SpunSpec,
        project_axis: bool,
        linked: bool,
    ) -> Result<usize, Msg> {
        let r = self.try_spun_profile(spec, project_axis, linked);
        if let Err(m) = &r
            && let Some(se) = self.sketch_session.as_mut()
        {
            se.message = Some(m.clone());
        }
        r
    }

    fn try_spun_profile(
        &mut self,
        spec: planora_feature::SpunSpec,
        project_axis: bool,
        linked: bool,
    ) -> Result<usize, Msg> {
        let (idx, frame) = self.open_sketch_place()?;
        let pieces = self.spun_pieces(&spec)?;
        let mut groups = vec![(pieces, CopySource::SpunProfile(spec.clone()))];
        if project_axis && let Some(r) = spun_axis_include(&spec.axis) {
            let axis = planora_feature::included_pieces(&self.document, idx, &frame, &r)
                .filter(|p| !p.is_empty())
                .ok_or_else(|| crate::msg!("sketch-include-failed"))?;
            groups.push((axis, CopySource::Include(r)));
        }
        self.place_groups(groups, linked, crate::msg!("undo-spun-profile"))
    }

    /// Die Kurvenstücke des Drehprofils `spec` in der offenen Skizze, gerechnet wie die
    /// Neuberechnung; die Vorschau des Dialogs nutzt dieselbe Rechnung. Ein Fehler der Rechnung
    /// ist die Meldung in der aktuellen Sprache.
    pub fn spun_pieces(&self, spec: &planora_feature::SpunSpec) -> Result<Vec<Included>, Msg> {
        use planora_feature::{DocView, SpunAxis, SpunError, spun_profile};
        let (idx, frame) = self.open_sketch_place()?;
        let own = match &spec.axis {
            SpunAxis::Own(c) => Some(
                self.session_sketch()
                    .and_then(|sk| crate::spun_profile_dialog::own_axis_of(sk, *c))
                    .ok_or_else(|| crate::msg!("sketch-spun-lost"))?,
            ),
            SpunAxis::Ref(_) => None,
        };
        let view = DocView::new(&self.document, idx, frame);
        let tol = self.document.kernel().tolerance;
        spun_profile(&view, spec, own, &tol).map_err(|e| match e {
            SpunError::AxisNotInPlane => crate::msg!("sketch-spun-axis-off-plane"),
            SpunError::NotRevolved => crate::msg!("sketch-spun-not-revolved"),
            SpunError::NotRevolvedProjected => crate::msg!("sketch-spun-not-revolved-projected"),
            SpunError::Lost => crate::msg!("sketch-spun-lost"),
            SpunError::Nothing => crate::msg!("sketch-spun-nothing"),
        })
    }

    /// Fusion „Isoparametrische Kurve“ (Skizzen 11b, Spec 6): je Paar (Richtung, Anteil) aus
    /// `pairs` die Kurven `u = const` bzw. `v = const` der Fläche `face`, gerechnet mit
    /// [`planora_feature::isoparametric::iso_curves`] (wie die Neuberechnung). Mit `linked` ist
    /// jedes Paar eine violette Gruppe (`CopySource::Isoparametric`), sonst freie Kurven (ohne
    /// Fixierung, nur feste Splines behalten ihre Enden, ohne Eintrag in `copies`). Die Skizze
    /// wird zur 3D-Skizze. Ein Rückgängig-Schritt („Isoparametrische Kurve“); ein Paar ohne Stück
    /// fällt weg, ergibt keines ein Stück, ist es ein Fehler. Bei einem Fehler bleibt die Skizze
    /// unverändert, die Meldung steht auch in der Sitzung.
    pub fn add_isoparametric(
        &mut self,
        face: planora_feature::FaceRef,
        pairs: &[(planora_feature::IsoDirection, f64)],
        linked: bool,
    ) -> Result<usize, Msg> {
        let r = self.try_isoparametric(face, pairs, linked);
        if let Err(m) = &r
            && let Some(se) = self.sketch_session.as_mut()
        {
            se.message = Some(m.clone());
        }
        r
    }

    fn try_isoparametric(
        &mut self,
        face: planora_feature::FaceRef,
        pairs: &[(planora_feature::IsoDirection, f64)],
        linked: bool,
    ) -> Result<usize, Msg> {
        let mut groups = Vec::new();
        for &(direction, value) in pairs {
            let pieces = self.iso_pieces(&face, direction, value)?;
            if !pieces.is_empty() {
                let source = CopySource::Isoparametric {
                    face: face.clone(),
                    direction,
                    value,
                };
                groups.push((pieces, source));
            }
        }
        if groups.is_empty() {
            return Err(crate::msg!("iso-no-hit"));
        }
        let n = self.place_groups(groups, linked, crate::msg!("undo-isoparametric"))?;
        // Wie „Auf Fläche projizieren“ liegen die Kurven im Raum: Die Skizze wird zur
        // 3D-Skizze, im selben Schritt.
        if let Some(draft) = self.sketch_draft.as_mut() {
            draft.sketch.set_three_d(true);
        }
        Ok(n)
    }

    /// Die Isokurven der Fläche `face` in der Richtung `dir` beim Anteil `value` in der offenen
    /// Skizze, gerechnet wie die Neuberechnung; die Vorschau des Dialogs nutzt dieselbe Rechnung.
    /// Trifft der Wert nichts, ist das Ergebnis leer; verlorene Fläche und Zeitgrenze sind
    /// Fehler (Meldung in der aktuellen Sprache).
    pub fn iso_pieces(
        &self,
        face: &planora_feature::FaceRef,
        dir: planora_feature::IsoDirection,
        value: f64,
    ) -> Result<Vec<Included>, Msg> {
        use planora_feature::surface_project::{ProjectError, surface_budget};
        use planora_feature::{DocView, SURFACE_PROJECT_BUDGET};
        let (idx, frame) = self.open_sketch_place()?;
        let view = DocView::new(&self.document, idx, frame);
        let tol = self.document.kernel().tolerance;
        match planora_feature::isoparametric::iso_curves(
            &view,
            face,
            dir,
            value,
            &tol,
            surface_budget(),
        ) {
            Ok(p) => Ok(p),
            Err(ProjectError::NoHit) => Ok(Vec::new()),
            Err(ProjectError::Lost) => Err(crate::msg!("iso-lost")),
            Err(ProjectError::TooSlow) => Err(crate::msg!(
                "feature-surface-too-slow",
                seconds = i64::try_from(SURFACE_PROJECT_BUDGET.as_secs()).unwrap_or(i64::MAX)
            )),
        }
    }

    /// Gemeinsamer Abschluss von Projizieren, Schneiden und Silhouette: legt die Kurvenstücke
    /// `pieces` über [`SketchSession::project_pieces`] in die Skizze (ohne Punkte und Doppelte),
    /// hängt je neue Kurve ihre Herkunft aus `sources` an (gleicher Index; `None`: ohne
    /// Verknüpfung) und benennt den Schritt mit `label`. Übersprungene Stücke stehen als Hinweis
    /// in der Meldung (`skipped_other` kommt zu den anderen der Sitzung dazu); ohne neue Kurve
    /// ist das Ergebnis ein Fehler (`nothing`, wenn nichts übersprungen ist).
    fn place_projection(
        &mut self,
        pieces: &[(planora_kernel::Curve, f64, f64)],
        sources: &[Option<CopySource>],
        single: bool,
        mut skipped_other: usize,
        nothing: Msg,
        label: Msg,
    ) -> Result<usize, Msg> {
        let (Some(se), Some(draft)) = (self.sketch_session.as_mut(), self.sketch_draft.as_mut())
        else {
            return Err(crate::msg!("state-no-open-sketch"));
        };
        let known: Vec<CurveId> = draft.copies.iter().filter_map(|c| c.curve()).collect();
        // Fehler der Sitzung stehen schon als Grund in ihrer Meldung.
        let outcome = match se.project_pieces(&mut draft.sketch, pieces, &known, single) {
            Ok(o) => o,
            Err(e) => return Err(se.message.clone().unwrap_or(Msg::Raw(e))),
        };
        skipped_other += outcome.skipped_other;
        let skipped_freeform = outcome.skipped_freeform;
        let mut notes = Vec::new();
        if skipped_freeform > 0 {
            notes.push(crate::msg!(
                "sketch-project-skipped",
                count = skipped_freeform
            ));
        }
        if skipped_other > 0 {
            notes.push(crate::msg!(
                "sketch-project-skipped-other",
                count = skipped_other
            ));
        }
        if outcome.added.is_empty() {
            return Err(match notes.len() {
                0 => nothing,
                1 => notes.remove(0),
                _ => Msg::Join(notes),
            });
        }
        for &(i, curve) in &outcome.added {
            if let Some(source) = sources[i].clone() {
                draft.copies.push(EdgeCopy::new(curve, source));
            }
        }
        for note in notes {
            se.add_note(note);
        }
        se.edit_label = Some(label);
        Ok(outcome.added.len())
    }

    /// Wunsch aus dem Kontextmenü des Browsers, „Skizze extrudieren/drehen“ zu öffnen: beendet
    /// die offene Skizze, wählt die Skizze im Browser und hebt die Auswahl von Körpern und in
    /// der 3D-Ansicht auf (wie ein einfacher Klick auf die Skizze).
    /// „Bohrung“ ([`SketchRequest::Hole`]) gehört zu keiner Skizze: Sie geht unverändert an
    /// [`AppState::request_hole_dialog`], die Auswahl bleibt.
    pub fn request_sketch_dialog(&mut self, request: SketchRequest) {
        let (SketchRequest::Extrude(id) | SketchRequest::Revolve(id)) = request else {
            return self.request_hole_dialog();
        };
        // Wird der Entwurf abgelehnt, bleibt die Skizze offen und es öffnet sich kein Dialog.
        if self.try_close_sketch().is_err() {
            return;
        }
        self.selected_feature = Some(id);
        self.selected_body = None;
        self.set_selection(None);
        self.sketch_request = Some(request);
    }

    /// Prüft, dass `sketch` eine berechnete Skizze ist und `sel` (Indizes in `profiles()`)
    /// mindestens ein vorhandenes Profil wählt; liefert den Namen des Skizzen-Features und die
    /// Verweise der gewählten Profile (ohne Wiederholung).
    fn check_profiles(
        &self,
        sketch: FeatureId,
        sel: &[usize],
    ) -> Result<(String, Vec<ProfileRef>), String> {
        let f = self
            .document
            .feature(sketch)
            .filter(|f| matches!(f.kind, FeatureKind::Sketch(_)))
            .ok_or_else(|| tr!("state-sketch-not-found"))?;
        let sk = self.document.sketch_of(sketch).ok_or_else(|| {
            tr!(
                "state-sketch-not-computed",
                name = &f.name,
                reason = status_message(Some(f.status.clone()))
            )
        })?;
        if sel.is_empty() {
            return Err(tr!("create-pick-profile"));
        }
        let extracted = self.profile_cache.get(sk);
        let mut refs = Vec::with_capacity(sel.len());
        for (k, &i) in sel.iter().enumerate() {
            let r = extracted
                .refs
                .get(i)
                .ok_or_else(|| tr!("state-profile-not-found"))?;
            if !sel[..k].contains(&i) {
                refs.push(r.clone());
            }
        }
        Ok((f.name.clone(), refs))
    }

    /// Auswahl der Profile `sel` (Indizes in `profiles()`) der berechneten Skizze `sketch` für ein
    /// Feature: Verweise auf die Flächen, damit das Feature bei Skizzenänderungen an denselben
    /// Flächen bleibt (gespeichert als alte Profilnummer, wenn das geht). Unbekannte Indizes
    /// entfallen; ohne berechnete Skizze ist die Wahl leer.
    pub(crate) fn profiles_selection(&self, sketch: FeatureId, sel: &[usize]) -> ProfileSel {
        let refs = self
            .document
            .sketch_of(sketch)
            .map(|sk| {
                let extracted = self.profile_cache.get(sk);
                sel.iter()
                    .filter_map(|&i| extracted.refs.get(i).cloned())
                    .collect()
            })
            .unwrap_or_default();
        ProfileSel::Refs(refs)
    }

    /// Vorgabe der Profilwahl für die Skizze `sketch` wie in Fusion: Hat sie genau ein Profil,
    /// ist es gewählt, sonst keins.
    pub fn default_profiles(&self, sketch: FeatureId) -> Vec<usize> {
        match self.document.sketch_of(sketch) {
            Some(sk) if self.profile_cache.get(sk).profiles.len() == 1 => vec![0],
            _ => Vec::new(),
        }
    }

    /// Kurven (ohne Konstruktionslinien) der Skizze `sketch`, wenn sie kein geschlossenes Profil
    /// hat: „Extrudieren“ nimmt sie dann wie Fusion als offene Kurven für die dünne Extrusion
    /// (Handtest 3 K5). Leer bei einer Skizze mit Profil oder ohne Kurven.
    pub fn open_extrude_curves(&self, sketch: FeatureId) -> Vec<CurveId> {
        match self.document.sketch_of(sketch) {
            Some(sk) if self.profile_cache.get(sk).profiles.is_empty() => sk
                .curves()
                .filter(|(_, c)| !c.construction)
                .map(|(id, _)| id)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Indizes (in `profiles()` der berechneten Skizze `sketch`) der Profile, die `sel` heute
    /// wählt; leer, wenn die Skizze nicht berechnet ist oder kein Profil (mehr) passt.
    pub(crate) fn selected_profile_indices(
        &self,
        sketch: FeatureId,
        sel: &ProfileSel,
    ) -> Vec<usize> {
        let Some(sk) = self.document.sketch_of(sketch) else {
            return Vec::new();
        };
        let refs = match sel {
            ProfileSel::Refs(r) => r.clone(),
            ProfileSel::Index(n) => match sk.migrate_profile_index(*n) {
                Some(r) => r,
                None => return Vec::new(),
            },
            // Flächen und Kurven sind keine Skizzenprofile.
            ProfileSel::Faces(_) | ProfileSel::Curves(_) => return Vec::new(),
        };
        self.profile_cache
            .get(sk)
            .resolve(&refs)
            .unwrap_or_default()
    }

    /// Extrudiert Profil `profile` des Skizzen-Features `sketch` um `height` entlang der
    /// Skizzennormalen (Kurzform von [`AppState::extrude_profiles`] für ein Profil).
    pub fn extrude_sketch(
        &mut self,
        sketch: FeatureId,
        profile: usize,
        height: f64,
    ) -> Result<FeatureId, String> {
        self.extrude_profiles(sketch, &[profile], height, Formulas::new())
    }

    /// Wie [`AppState::extrude_sketch`], mit Formeln (Höhe).
    pub fn extrude_sketch_with(
        &mut self,
        sketch: FeatureId,
        profile: usize,
        height: f64,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.extrude_profiles(sketch, &[profile], height, formulas)
    }

    /// Extrudiert die Profile `sel` (Indizes in `profiles()`) des Skizzen-Features `sketch` um
    /// `height` entlang der Skizzennormalen; der Körper entsteht an Ort und Stelle.
    /// Nebeneinanderliegende Profile werden ein Körper, getrennte mehrere (wie Fusion).
    /// `formulas` sind die Formeln der Felder (Höhe). Eine offene Skizze wird vorher beendet.
    /// Bei einem Fehler bleibt das Dokument unverändert.
    pub fn extrude_profiles(
        &mut self,
        sketch: FeatureId,
        sel: &[usize],
        height: f64,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.extrude_profiles_tapered(sketch, sel, height, 0.0, formulas)
    }

    /// Wie [`AppState::extrude_profiles`], mit Verjüngungswinkel `taper` in Grad (positiv: der
    /// Querschnitt wächst entlang der Skizzennormalen). Ein Winkel, den der Kern ablehnt, gibt
    /// einen Fehler am Feature (Status), keinen Absturz.
    pub fn extrude_profiles_tapered(
        &mut self,
        sketch: FeatureId,
        sel: &[usize],
        height: f64,
        taper: f64,
        formulas: Formulas,
    ) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        if !taper.is_finite() {
            return self.fail(tr!("feature-what-extrude-taper"));
        }
        if !(height.is_finite() && height > self.kernel.tolerance.linear) {
            return self.fail(tr!("state-height-positive"));
        }
        let refs = match self.check_profiles(sketch, sel) {
            Ok((_, refs)) => refs,
            Err(e) => return self.fail(e),
        };
        self.create_extrude(ExtrudeSpec {
            sketch,
            profiles: ProfileSel::Refs(refs),
            height,
            taper,
            options: ExtrudeOptions::default(),
            formulas,
        })
    }

    /// Legt eine Extrusion mit allen Optionen an (TP 5a): ein Rückgängig-Schritt „Extrudieren“.
    /// Optionen nur mit Vorgaben stehen nicht im Feature (altes Dateiformat). Lässt sie sich
    /// nicht berechnen, bleibt das Dokument unverändert und die Meldung steht in `message`. Eine
    /// offene Skizze wird vorher beendet.
    pub fn create_extrude(&mut self, spec: ExtrudeSpec) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        if let Err(e) = self.check_extrude_spec(&spec) {
            return self.fail(e);
        }
        let kind = spec.kind();
        self.create_from_sketch(spec.sketch, kind, spec.formulas, extrusion_name)
    }

    /// Legt das Körper-Feature `kind` (Extrusion oder Drehung) zur Skizze `sketch` an, mit dem
    /// Namen aus `name_of(Dokument, Name der Quelle)`. Gemeinsamer Rumpf von
    /// [`AppState::create_extrude`] und [`AppState::create_revolve`]: Lässt es sich nicht
    /// berechnen, bleibt das Dokument unverändert ([`AppState::add_checked_named`]).
    fn create_from_sketch(
        &mut self,
        sketch: FeatureId,
        kind: FeatureKind,
        formulas: Formulas,
        name_of: fn(&Document, &str) -> String,
    ) -> Result<FeatureId, String> {
        let Some(source) = self.document.feature(sketch).map(|f| f.name.clone()) else {
            return self.fail(tr!("state-sketch-not-found"));
        };
        let id = self.add_checked_named(name_of(&self.document, &source), kind, formulas)?;
        // Die Kamera bleibt nach dem Erzeugen, wie in Fusion (Handtest A2).
        self.refresh_with(None, false);
        Ok(id)
    }

    /// Übernimmt die bearbeitete Extrusion `id` (ein Rückgängig-Schritt). Spätere Körperbezüge
    /// folgen ihrer Kennung (Spec §6.1, [`planora_feature::Document::later_body_refs_to`]); was
    /// sich nicht eindeutig umhängen lässt, wird am späteren Feature ein Fehler, nie still ein
    /// anderer Körper. Das Ergebnis zählt die umgehängten und die verlorenen Bezüge. Ein Fehler
    /// an der Extrusion selbst steht in `message` (wie im Bearbeiten-Fenster), die Änderung
    /// bleibt.
    pub fn apply_extrude_edit(
        &mut self,
        id: FeatureId,
        spec: ExtrudeSpec,
    ) -> Result<EditOutcome, String> {
        self.apply_extrude_edit_repicked(id, spec, &[])
    }

    /// Wie [`AppState::apply_extrude_edit`]; `repicked` sind die beteiligten Körper, die der
    /// Nutzer in diesem Bearbeiten ausdrücklich angehakt hat. Deren gemerkte Kennung entfällt
    /// ([`planora_feature::Document::update_with_formulas_repicked`]).
    pub fn apply_extrude_edit_repicked(
        &mut self,
        id: FeatureId,
        spec: ExtrudeSpec,
        repicked: &[BodyRef],
    ) -> Result<EditOutcome, String> {
        if !matches!(
            self.document.feature(id).map(|f| &f.kind),
            Some(FeatureKind::Extrude { .. })
        ) {
            return self.fail(FeatureError::UnknownFeature.to_string());
        }
        self.end_sketch_for(None)?;
        if let Err(e) = self.check_extrude_spec(&spec) {
            return self.fail(e);
        }
        self.apply_kind_edit(id, spec.kind(), spec.formulas, repicked)
    }

    /// Übernimmt die neue Art `kind` des Körper-Features `id` (Extrusion oder Drehung) mit
    /// Umhängen der späteren Körperbezüge über ihre Kennung. Gemeinsamer Rumpf von
    /// [`AppState::apply_extrude_edit_repicked`] und [`AppState::apply_revolve_edit`].
    pub(crate) fn apply_kind_edit(
        &mut self,
        id: FeatureId,
        kind: FeatureKind,
        formulas: Formulas,
        repicked: &[BodyRef],
    ) -> Result<EditOutcome, String> {
        // Vorher: je späteren Bezug die Kennung, die er meint.
        let before: Vec<(FeatureId, usize, BodyRef, planora_drawing::BodyKey)> = self
            .document
            .later_body_refs_to(id)
            .into_iter()
            .map(|(f, pos, r)| {
                let key = self
                    .document
                    .remembered_body_key(f, r)
                    .unwrap_or_else(|| self.document.body_key(r));
                (f, pos, r, key)
            })
            .collect();
        let refs_before: Vec<(FeatureId, Vec<BodyRef>)> = later_refs(&self.document, id).collect();
        self.message = None;
        if let Err(e) =
            self.document
                .update_with_formulas_repicked(id, |k| *k = kind, formulas, repicked)
        {
            return self.fail(tr!("edit-rejected", error = e.to_string()));
        }
        // Die Kamera bleibt, wie in Fusion (Handtest A2).
        self.refresh_with(None, false);
        if let Some(f) = self.document.feature(id)
            && let FeatureStatus::Error(e) = &f.status
        {
            self.message = Some(tr!("tree-status-line", name = &f.name, error = e));
        }
        let doc = &self.document;
        let produced = (0..)
            .take_while(|&index| doc.body(BodyRef { feature: id, index }).is_some())
            .count();
        let has_key = |r: BodyRef, key| doc.body(r).is_some() && doc.body_key(r) == key;
        // Herausgenommene Körper liegen wieder frei vor dem Schritt.
        let free = doc.visible_bodies_before(id);
        let waiting = |f| {
            doc.feature(f).is_some_and(|f| {
                matches!(
                    f.status,
                    FeatureStatus::NotComputed | FeatureStatus::Suppressed
                )
            })
        };
        let mut out = EditOutcome::default();
        for (f, pos, old, key) in before {
            let now = doc.body_refs_of(f).get(pos).copied().unwrap_or(old);
            if now != old {
                out.remapped += 1;
            } else if has_key(now, key) {
                // unverändert
            } else if (0..produced).any(|index| has_key(BodyRef { feature: id, index }, key))
                || (waiting(f) && free.iter().any(|v| doc.body_key(v.body) == key))
            {
                // Noch nicht gerechnet (unterdrückt, hinter dem Marker): folgt erst beim Rechnen,
                // ist also noch nicht umgehängt und auch nicht verloren.
            } else {
                out.lost += 1;
            }
        }
        // Bezüge auf einen eben aufgenommenen Körper: Sie zeigen jetzt auf diesen Schritt.
        for (f, refs) in refs_before {
            let now = doc.body_refs_of(f);
            out.remapped += refs
                .iter()
                .zip(&now)
                .filter(|(old, now)| old.feature != id && now.feature == id)
                .count();
        }
        Ok(out)
    }

    /// Prüft die Eingaben einer Extrusion vor dem Anlegen oder Übernehmen.
    fn check_extrude_spec(&self, spec: &ExtrudeSpec) -> Result<(), String> {
        check_extrude(spec, self.kernel.tolerance.linear)
    }

    /// Dreht Profil `profile` des Skizzen-Features `sketch` um die Linie `axis` (Kurzform von
    /// [`AppState::revolve_profiles`] für ein Profil).
    pub fn revolve_sketch(
        &mut self,
        sketch: FeatureId,
        profile: usize,
        axis: CurveId,
    ) -> Result<FeatureId, String> {
        self.revolve_profiles(sketch, &[profile], axis)
    }

    /// Dreht die Profile `sel` (Indizes in `profiles()`) des Skizzen-Features `sketch` um die
    /// Linie `axis` (360°); der Körper entsteht an Ort und Stelle. Eine offene Skizze wird
    /// vorher beendet. Bei einem Fehler bleibt das Dokument unverändert. Kurzform von
    /// [`AppState::create_revolve`] mit Vorgaben.
    pub fn revolve_profiles(
        &mut self,
        sketch: FeatureId,
        sel: &[usize],
        axis: CurveId,
    ) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        let refs = match self.check_profiles(sketch, sel) {
            Ok((_, refs)) => refs,
            Err(e) => return self.fail(e),
        };
        self.create_revolve(RevolveSpec {
            sketch,
            profiles: ProfileSel::Refs(refs),
            axis,
            options: RevolveOptions::default(),
            formulas: Formulas::new(),
        })
    }

    /// Legt eine Drehung mit allen Optionen an (TP 5b): ein Rückgängig-Schritt „Drehen“.
    /// Optionen nur mit Vorgaben stehen nicht im Feature (altes Dateiformat). Lässt sie sich
    /// nicht berechnen, bleibt das Dokument unverändert (auch der Rückgängig-Stapel) und die
    /// Meldung steht in `message`. Eine offene Skizze wird vorher beendet.
    pub fn create_revolve(&mut self, spec: RevolveSpec) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        if let Err(e) = check_revolve(&spec, self.kernel.tolerance.linear) {
            return self.fail(e);
        }
        let kind = spec.kind();
        self.create_from_sketch(spec.sketch, kind, spec.formulas, revolve_name)
    }

    /// Übernimmt die bearbeitete Drehung `id` (ein Rückgängig-Schritt). Spätere Körperbezüge
    /// folgen ihrer Kennung wie bei [`AppState::apply_extrude_edit`]; was sich nicht eindeutig
    /// umhängen lässt, wird am späteren Feature ein Fehler, nie still ein anderer Körper.
    pub fn apply_revolve_edit(
        &mut self,
        id: FeatureId,
        spec: RevolveSpec,
    ) -> Result<EditOutcome, String> {
        self.apply_revolve_edit_repicked(id, spec, &[])
    }

    /// Wie [`AppState::apply_revolve_edit`]; `repicked` sind die ausdrücklich neu angehakten
    /// beteiligten Körper (ihre gemerkte Kennung entfällt).
    pub fn apply_revolve_edit_repicked(
        &mut self,
        id: FeatureId,
        spec: RevolveSpec,
        repicked: &[BodyRef],
    ) -> Result<EditOutcome, String> {
        if !matches!(
            self.document.feature(id).map(|f| &f.kind),
            Some(FeatureKind::Revolve { .. })
        ) {
            return self.fail(FeatureError::UnknownFeature.to_string());
        }
        self.end_sketch_for(None)?;
        if let Err(e) = check_revolve(&spec, self.kernel.tolerance.linear) {
            return self.fail(e);
        }
        self.apply_kind_edit(id, spec.kind(), spec.formulas, repicked)
    }
}

/// Eingaben einer Drehung zum Anlegen oder Bearbeiten (TP 5b): Profil, Achse (Kurve der
/// Skizze; `options.axis` überschreibt sie), alle übrigen Optionen und die Formeln der Felder.
#[derive(Clone, Debug, PartialEq)]
pub struct RevolveSpec {
    pub sketch: FeatureId,
    pub profiles: ProfileSel,
    pub axis: CurveId,
    pub options: RevolveOptions,
    pub formulas: Formulas,
}

impl RevolveSpec {
    /// Die Art des Features; Optionen nur mit Vorgaben entfallen (altes Dateiformat). Bei voller
    /// Drehung gelten Richtung und Winkel nicht ([`RevolveOptions::normalized`]).
    pub fn kind(&self) -> FeatureKind {
        let options = self.options.clone().normalized();
        FeatureKind::Revolve {
            sketch: self.sketch,
            profiles: self.profiles.clone(),
            axis: self.axis,
            options: (!options.is_default()).then(|| Box::new(options)),
        }
    }
}

/// Prüft die Eingaben einer Drehung vor dem Anlegen, Übernehmen und der Vorschau (`tol`:
/// lineare Toleranz des Kerns in mm; die Winkel prüft der Kern genauer).
pub fn check_revolve(spec: &RevolveSpec, _tol: f64) -> Result<(), String> {
    let empty = match &spec.profiles {
        ProfileSel::Index(_) => false,
        ProfileSel::Refs(r) => r.is_empty(),
        ProfileSel::Faces(f) => f.is_empty(),
        ProfileSel::Curves(c) => c.is_empty(),
    };
    if empty {
        return Err(tr!("create-pick-profile"));
    }
    let o = &spec.options;
    // Bei voller Drehung gelten Richtung und Winkel nicht.
    if o.extent == RevolveExtent::Full {
        return Ok(());
    }
    let angle = |a: f64| -> Result<(), String> {
        if !a.is_finite() {
            Err(tr!("revolve-angle-invalid"))
        } else if a == 0.0 {
            Err(tr!("revolve-angle-zero"))
        } else {
            Ok(())
        }
    };
    if o.extent == RevolveExtent::Angle {
        angle(o.angle)?;
    }
    match &o.direction {
        RevolveDirection::OneSide => {}
        RevolveDirection::Symmetric => {
            if o.extent != RevolveExtent::Angle {
                return Err(tr!("revolve-symmetric-needs-angle"));
            }
        }
        RevolveDirection::TwoSides(s2) => match &s2.extent {
            // Seite 2 kennt nur Winkel und „Bis Objekt“.
            RevolveExtent::Full => return Err(tr!("revolve-angle-invalid")),
            RevolveExtent::Angle => angle(s2.angle)?,
            RevolveExtent::ToObject(_) => {}
        },
    }
    Ok(())
}

/// Eingaben einer Extrusion zum Anlegen oder Bearbeiten (TP 5a): Profil, Abstand und Konus
/// der Seite 1, alle übrigen Optionen und die Formeln der Felder.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtrudeSpec {
    pub sketch: FeatureId,
    pub profiles: ProfileSel,
    pub height: f64,
    pub taper: f64,
    pub options: ExtrudeOptions,
    pub formulas: Formulas,
}

impl ExtrudeSpec {
    /// Die Art des Features; Optionen nur mit Vorgaben entfallen (altes Dateiformat).
    pub fn kind(&self) -> FeatureKind {
        FeatureKind::Extrude {
            sketch: self.sketch,
            profiles: self.profiles.clone(),
            height: self.height,
            taper: self.taper,
            options: (!self.options.is_default()).then(|| Box::new(self.options.clone())),
        }
    }
}

/// Prüft die Eingaben einer Extrusion vor dem Anlegen, Übernehmen und der Vorschau (`tol`:
/// lineare Toleranz des Kerns in mm).
pub fn check_extrude(spec: &ExtrudeSpec, tol: f64) -> Result<(), String> {
    if !spec.taper.is_finite() {
        return Err(tr!("feature-what-extrude-taper"));
    }
    // Ein negativer Abstand kehrt die Richtung um (Spec §4.4), auch mit Vorgaben allein; nur der
    // Abstand 0 ist ein Fehler.
    if !spec.height.is_finite()
        || (spec.options.extent == planora_feature::Extent::Distance && spec.height.abs() <= tol)
    {
        return Err(tr!("state-extrude-distance-zero"));
    }
    // Ebenso auf Seite 2 (Zwei Seiten, Abstand).
    if let planora_feature::ExtrudeDirection2::TwoSides(s2) = &spec.options.direction
        && s2.extent == planora_feature::Extent::Distance
        && !(s2.distance.is_finite() && s2.distance.abs() > tol)
    {
        return Err(tr!("state-extrude-distance-zero"));
    }
    let empty = match &spec.profiles {
        ProfileSel::Index(_) => false,
        ProfileSel::Refs(r) => r.is_empty(),
        ProfileSel::Faces(f) => f.is_empty(),
        ProfileSel::Curves(c) => c.is_empty(),
    };
    if empty {
        return Err(tr!("create-pick-profile"));
    }
    Ok(())
}

/// Name einer neuen Extrusion aus dem Namen ihrer Quelle (Skizze oder Feature der gewählten
/// Flächen): „Extrusion: Quelle“. Ist die Quelle selbst eine Extrusion, steht der Vorsatz nur
/// einmal da; gibt es den Namen schon, kommt eine Nummer dazu, „Extrusion: Skizze 2 (2)“
/// (Handtest A5).
pub fn extrusion_name(doc: &Document, source: &str) -> String {
    unique_name(doc, source, |name| tr!("state-extrusion-name", name = name))
}

/// Name einer neuen Drehung wie [`extrusion_name`]: „Drehen: Quelle“ mit Nummer bei Doppelten.
pub fn revolve_name(doc: &Document, source: &str) -> String {
    unique_name(doc, source, |name| tr!("state-revolve-name", name = name))
}

/// Name aus dem Muster `pattern(Quelle)` (Vorsatz höchstens einmal) und Nummer bei Doppelten.
fn unique_name(doc: &Document, source: &str, pattern: fn(&str) -> String) -> String {
    // Vorsatz aus der Übersetzung ermitteln (Platzhalter durch eine Marke ersetzen).
    const MARK: &str = "\u{E000}";
    let pattern_text = pattern(MARK);
    let (pre, post) = pattern_text
        .split_once(MARK)
        .unwrap_or((pattern_text.as_str(), ""));
    let mut inner = source;
    while let Some(rest) = inner.strip_prefix(pre).and_then(|r| r.strip_suffix(post))
        && !rest.is_empty()
    {
        inner = rest;
    }
    let base = pattern(inner);
    let taken = |n: &str| doc.features().iter().any(|f| f.name == n);
    if !taken(&base) {
        return base;
    }
    (2_u64..)
        .map(|k| format!("{base} ({k})"))
        .find(|n| !taken(n))
        .unwrap_or(base)
}

/// Rechnet `spec` auf einer Kopie des Dokuments wie [`AppState::create_extrude`] (beim Anlegen)
/// bzw. [`AppState::apply_extrude_edit`] (mit `editing`) und liefert die Kopie samt Kennung des
/// Features; mit derselben Meldung wie dort, wenn es sich nicht rechnen lässt. Das Dokument
/// selbst bleibt unberührt (Vorschau im Hintergrund, TP 5a Task 9). `cancelled` wird vor der
/// Rechnung geprüft (Abbruch gibt eine leere Meldung).
pub fn extrude_on_copy(
    doc: &Document,
    tol: f64,
    spec: &ExtrudeSpec,
    editing: Option<FeatureId>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Document, FeatureId), String> {
    check_extrude(spec, tol)?;
    spec_on_copy(
        doc,
        spec.sketch,
        spec.kind(),
        &spec.formulas,
        extrusion_name,
        |k| matches!(k, FeatureKind::Extrude { .. }),
        editing,
        cancelled,
    )
}

/// Wie [`extrude_on_copy`] für die Drehung (Vorschau im Hintergrund, TP 5b Task 9): rechnet
/// `spec` auf einer Kopie wie [`AppState::create_revolve`] bzw. [`AppState::apply_revolve_edit`],
/// mit denselben Meldungen und leerer Meldung bei Abbruch.
pub fn revolve_on_copy(
    doc: &Document,
    tol: f64,
    spec: &RevolveSpec,
    editing: Option<FeatureId>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Document, FeatureId), String> {
    check_revolve(spec, tol)?;
    spec_on_copy(
        doc,
        spec.sketch,
        spec.kind(),
        &spec.formulas,
        revolve_name,
        |k| matches!(k, FeatureKind::Revolve { .. }),
        editing,
        cancelled,
    )
}

/// Gemeinsamer Rumpf von [`extrude_on_copy`] und [`revolve_on_copy`] (Eingaben schon geprüft).
#[allow(clippy::too_many_arguments)]
fn spec_on_copy(
    doc: &Document,
    sketch: FeatureId,
    kind: FeatureKind,
    formulas: &Formulas,
    name_of: fn(&Document, &str) -> String,
    is_kind: fn(&FeatureKind) -> bool,
    editing: Option<FeatureId>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Document, FeatureId), String> {
    if cancelled() {
        return Err(String::new());
    }
    let mut doc = doc.clone();
    match editing {
        None => {
            let Some(source) = doc.feature(sketch).map(|f| f.name.clone()) else {
                return Err(tr!("state-sketch-not-found"));
            };
            let id = doc
                .add_feature_with_formulas(name_of(&doc, &source), kind, formulas.clone())
                .map_err(|e| e.to_string())?;
            match doc.feature(id).map(|f| f.status.clone()) {
                Some(FeatureStatus::Ok) => Ok((doc, id)),
                status => Err(status_message(status)),
            }
        }
        Some(id) => {
            if !doc.feature(id).is_some_and(|f| is_kind(&f.kind)) {
                return Err(FeatureError::UnknownFeature.to_string());
            }
            doc.update_with_formulas(id, |k| *k = kind, formulas.clone())
                .map_err(|e| tr!("edit-rejected", error = e.to_string()))?;
            match doc.feature(id) {
                Some(f) => match &f.status {
                    FeatureStatus::Error(e) => {
                        Err(tr!("tree-status-line", name = &f.name, error = e))
                    }
                    _ => Ok((doc, id)),
                },
                None => Err(FeatureError::UnknownFeature.to_string()),
            }
        }
    }
}

/// Wie viele spätere Körperbezüge eine übernommene Bearbeitung umgehängt hat und wie viele sich
/// nicht umhängen ließen (am späteren Feature ein Fehler, Spec §6.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditOutcome {
    pub remapped: usize,
    pub lost: usize,
}

/// Vorschlag der Operation beim Öffnen (Spec §6, Fusion-Verhalten aus der Praxis): Liegt das
/// Profil auf einer Körperfläche (Skizze auf einer Fläche oder Flächen als Profil) und geht die
/// Extrusion eine Seite um einen Abstand ab der Profilebene, entscheidet die Richtung entlang
/// der Außennormale: heraus Verbinden, hinein Ausschneiden. Sonst Verbinden, wenn das Werkzeug
/// einen vorhandenen, eingeblendeten Körper wirklich berührt
/// ([`planora_feature::extrude_touched_bodies`], nicht nur die Hülle), sonst Neuer Körper.
/// Gerechnet an der Stelle vor der bearbeiteten Extrusion `editing` (ihr eigenes Ergebnis und
/// alles danach zählt nicht), beim Anlegen (`None`) am Marker.
pub fn suggest_op(state: &AppState, spec: &ExtrudeSpec, editing: Option<FeatureId>) -> BodyOp {
    suggest_op_with(state, spec, || {
        // Berührt im Sinne von Verbinden (auch Fläche an Fläche), unabhängig von der Operation.
        let mut probe = spec.clone();
        probe.options.op = BodyOp::NewBody;
        probe.options.participants = planora_feature::Participants::default();
        planora_feature::extrude_touched_bodies(&state.document, &probe.kind(), editing)
            .unwrap_or_default()
    })
}

/// Wie [`suggest_op`] mit den schon bekannten berührten Körpern (`touched` wird nur gerufen,
/// wenn die Richtung allein nicht entscheidet).
pub fn suggest_op_with(
    state: &AppState,
    spec: &ExtrudeSpec,
    touched: impl FnOnce() -> Vec<BodyRef>,
) -> BodyOp {
    let doc = &state.document;
    let o = &spec.options;
    // Der Rahmen einer Skizze auf einer Fläche und der eines Flächenprofils zeigt mit `z` aus
    // dem Körper heraus (`plane_of_face`): Die Höhe ist die Richtung entlang der Außennormale.
    let outward = (profile_on_face(doc, spec.sketch, &spec.profiles)
        && o.direction == planora_feature::ExtrudeDirection2::OneSide
        && o.extent == planora_feature::Extent::Distance
        && o.start == planora_feature::ExtrudeStart::ProfilePlane)
        .then_some(spec.height);
    suggest_by_rule(state, outward, touched)
}

/// Liegt das Profil auf einer Körperfläche (Flächen als Profil oder Skizze auf einer Fläche)?
fn profile_on_face(doc: &Document, sketch: FeatureId, profiles: &ProfileSel) -> bool {
    match profiles {
        ProfileSel::Faces(f) => !f.is_empty(),
        _ => matches!(
            doc.feature(sketch).map(|f| &f.kind),
            Some(FeatureKind::Sketch(sf)) if matches!(sf.plane, SketchPlane::OnFace(_))
        ),
    }
}

/// Gemeinsame Regel des Vorschlags (Extrudieren und Drehen): `outward` ist die Anfangsrichtung
/// des Werkzeugs entlang der Außennormale der Profilfläche, wenn sie allein entscheidet (heraus
/// Verbinden, hinein Ausschneiden); sonst Verbinden, wenn das Werkzeug einen eingeblendeten
/// Körper berührt, sonst Neuer Körper.
fn suggest_by_rule(
    state: &AppState,
    outward: Option<f64>,
    touched: impl FnOnce() -> Vec<BodyRef>,
) -> BodyOp {
    match outward {
        Some(d) if d > 0.0 => return BodyOp::Join,
        Some(d) if d < 0.0 => return BodyOp::Cut,
        _ => {}
    }
    // Eingeblendet in der Ansicht, also mit Isolierung (TP 8 E3).
    if touched().iter().any(|r| state.body_ref_shown(*r)) {
        BodyOp::Join
    } else {
        BodyOp::NewBody
    }
}

/// Wie viele spätere Features die Bearbeitung der Extrusion `id` mit `spec` betrifft (Hinweis
/// im Fenster vor dem Übernehmen, Spec §6.1): Features mit Körperbezug auf die Extrusion oder
/// auf einen neu aufgenommenen Körper, wenn sich Operation oder beteiligte Körper ändern (bei
/// Neuer Körper auch die Profile, denn sie bestimmen die Plätze). Sonst 0.
pub fn affected_later_steps(state: &AppState, id: FeatureId, spec: &ExtrudeSpec) -> usize {
    let doc = &state.document;
    let Some(FeatureKind::Extrude {
        profiles, options, ..
    }) = doc.feature(id).map(|f| &f.kind)
    else {
        return 0;
    };
    let default = ExtrudeOptions::default();
    let old = options.as_deref().unwrap_or(&default);
    let new = &spec.options;
    let slots_change = old.op != new.op
        || old.participants != new.participants
        || (new.op == BodyOp::NewBody && *profiles != spec.profiles);
    if !slots_change {
        return 0;
    }
    later_steps_of(doc, id, new.op, &new.participants)
}

/// Spätere Features mit einem Körperbezug auf `id` oder auf einen Körper, den die feste Liste
/// `participants` jetzt aufnimmt (er wird Körper dieses Schritts, der Bezug hängt um).
pub(crate) fn later_steps_of(
    doc: &Document,
    id: FeatureId,
    op: BodyOp,
    participants: &planora_feature::Participants,
) -> usize {
    let taken: &[BodyRef] = match participants {
        planora_feature::Participants::Fixed(list) if op != BodyOp::NewBody => list,
        _ => &[],
    };
    later_refs(doc, id)
        .filter(|(_, refs)| refs.iter().any(|r| r.feature == id || taken.contains(r)))
        .count()
}

/// Die Features hinter `id` mit ihren Körperbezügen.
fn later_refs(
    doc: &Document,
    id: FeatureId,
) -> impl Iterator<Item = (FeatureId, Vec<BodyRef>)> + '_ {
    let from = doc.index_of(id).map_or(doc.features().len(), |idx| idx + 1);
    doc.features()[from..]
        .iter()
        .map(|f| (f.id, doc.body_refs_of(f.id)))
}

/// Vorschlag der Operation für die Drehung mit derselben Regel wie [`suggest_op`]: Liegt das
/// Profil auf einer Körperfläche und dreht es eine Seite um einen Teilwinkel, entscheidet die
/// Anfangsrichtung der Drehung entlang der Außennormale (heraus Verbinden, hinein
/// Ausschneiden); sonst Verbinden, wenn das Werkzeug einen eingeblendeten Körper berührt, sonst
/// Neuer Körper. Gerechnet an der Stelle vor der bearbeiteten Drehung `editing`, beim Anlegen
/// (`None`) am Marker.
pub fn suggest_op_revolve(
    state: &AppState,
    spec: &RevolveSpec,
    editing: Option<FeatureId>,
) -> BodyOp {
    suggest_op_revolve_with(state, spec, editing, || {
        // Berührt im Sinne von Verbinden (auch Fläche an Fläche), unabhängig von der Operation.
        let mut probe = spec.clone();
        probe.options.op = BodyOp::Join;
        probe.options.participants = planora_feature::Participants::default();
        planora_feature::extrude_touched_bodies(&state.document, &probe.kind(), editing)
            .unwrap_or_default()
    })
}

/// Wie [`suggest_op_revolve`] mit den schon bekannten berührten Körpern (`touched` wird nur
/// gerufen, wenn die Richtung allein nicht entscheidet).
pub fn suggest_op_revolve_with(
    state: &AppState,
    spec: &RevolveSpec,
    editing: Option<FeatureId>,
    touched: impl FnOnce() -> Vec<BodyRef>,
) -> BodyOp {
    let doc = &state.document;
    let o = &spec.options;
    let partial = o.direction == planora_feature::RevolveDirection::OneSide
        && o.extent == planora_feature::RevolveExtent::Angle
        && o.angle.is_finite()
        && o.angle.abs() < 360.0;
    let outward = (partial && profile_on_face(doc, spec.sketch, &spec.profiles))
        .then(|| planora_feature::revolve_axis_geometry(doc, &spec.kind(), editing).ok())
        .flatten()
        .map(|g| g.start_direction(o.angle).dot(g.profile_normal))
        // Eine Achse senkrecht zur Fläche entscheidet nichts (Bewegung in der Fläche).
        .filter(|d| d.abs() > 1e-9);
    suggest_by_rule(state, outward, touched)
}

/// Wie viele spätere Features die Bearbeitung der Drehung `id` mit `spec` betrifft (wie
/// [`affected_later_steps`]): Features mit Körperbezug auf die Drehung, wenn sich Operation
/// oder beteiligte Körper ändern (bei Neuer Körper auch die Profile). Sonst 0.
pub fn affected_later_steps_revolve(state: &AppState, id: FeatureId, spec: &RevolveSpec) -> usize {
    let doc = &state.document;
    let Some(FeatureKind::Revolve {
        profiles, options, ..
    }) = doc.feature(id).map(|f| &f.kind)
    else {
        return 0;
    };
    let default = RevolveOptions::default();
    let old = options.as_deref().unwrap_or(&default);
    let new = &spec.options;
    let slots_change = old.op != new.op
        || old.participants != new.participants
        || (new.op == BodyOp::NewBody && *profiles != spec.profiles);
    if !slots_change {
        return 0;
    }
    later_steps_of(doc, id, new.op, &new.participants)
}

fn bounds_of(mesh: &Mesh) -> (DVec3, DVec3) {
    mesh.positions.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

/// Schneller 64-Bit-Hash über Wörter (zwei Spuren mit Multiplizieren und Drehen, am Ende
/// gründlich gemischt); kein Schutz gegen gezielte Kollisionen, das braucht der Stempel nicht.
struct StampHasher {
    a: u64,
    b: u64,
    n: u64,
}

impl StampHasher {
    const K1: u64 = 0x9E37_79B9_7F4A_7C15;
    const K2: u64 = 0xC2B2_AE3D_27D4_EB4F;

    fn new() -> Self {
        StampHasher {
            a: 0x243F_6A88_85A3_08D3,
            b: 0x1319_8A2E_0370_7344,
            n: 0,
        }
    }

    fn word(&mut self, w: u64) {
        self.a = (self.a ^ w).wrapping_mul(Self::K1).rotate_left(31);
        self.b = (self.b.rotate_left(27) ^ w.wrapping_mul(Self::K2)).wrapping_add(self.a);
        self.n += 1;
    }

    fn finish(self) -> u64 {
        let mut h = self.a ^ self.b.rotate_left(17) ^ self.n.wrapping_mul(Self::K2);
        // Abschluss wie bei splitmix64.
        h ^= h >> 30;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 27;
        h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^ (h >> 31)
    }
}

/// Stempel eines exakten Körpers: [`mesh_stamp`] des Netzes und dazu die Marken der Flächen
/// (`FaceTag`: Herkunft und Rolle). Flächenverweise entstehen aus den Marken; ändert sich nur
/// eine Marke, muss der Körper trotzdem als geändert gelten (sonst behielte `refresh_with` den
/// alten `Arc` mit veralteten Marken).
pub(crate) fn body_stamp(mesh: &Mesh, solid: &Solid) -> u64 {
    let mut h = StampHasher::new();
    h.word(mesh_stamp(mesh));
    h.word(solid.faces.len() as u64);
    for (_, f) in solid.faces.iter() {
        match &f.tag {
            None => h.word(u64::MAX),
            Some(tag) => {
                h.word(tag.origin);
                h.word(tag.role.len() as u64);
                for chunk in tag.role.as_bytes().chunks(8) {
                    let mut w = [0u8; 8];
                    w[..chunk.len()].copy_from_slice(chunk);
                    h.word(u64::from_le_bytes(w));
                }
            }
        }
    }
    h.finish()
}

/// Bitmuster-Hash des Körpernetzes (Positionen, Indizes, FaceRanges mit Flächen-Id, Kanten-Ids
/// und Punkte der edge_lines). Gleich ⇔ Geometrie und Nummerierung unverändert (bis auf Hash-Kollision).
pub(crate) fn mesh_stamp(mesh: &Mesh) -> u64 {
    let mut h = StampHasher::new();
    // Längen vorweg, damit sich Abschnitte nicht gegeneinander verschieben können.
    h.word(mesh.positions.len() as u64);
    h.word(mesh.indices.len() as u64);
    h.word(mesh.face_ranges.len() as u64);
    h.word(mesh.edge_lines.len() as u64);
    for p in &mesh.positions {
        h.word(p.x.to_bits());
        h.word(p.y.to_bits());
        h.word(p.z.to_bits());
    }
    for pair in mesh.indices.chunks(2) {
        let hi = pair.get(1).copied().unwrap_or(u32::MAX);
        h.word(u64::from(pair[0]) | (u64::from(hi) << 32));
    }
    for r in &mesh.face_ranges {
        h.word(r.face.index() as u64);
        h.word(u64::from(r.first_index) | (u64::from(r.index_count) << 32));
    }
    // Auch die Punkte der Kantenlinien: An ihnen hängen die Hüllboxen der Kanten
    // (`EdgeBoxes`), die bei gleichem Stempel geteilt werden. Kosten O(Punkte).
    for e in &mesh.edge_lines {
        h.word(e.edge.index() as u64);
        h.word(e.points.len() as u64);
        for p in &e.points {
            h.word(p.x.to_bits());
            h.word(p.y.to_bits());
            h.word(p.z.to_bits());
        }
    }
    h.finish()
}

/// Meldung zu einem Feature, das nicht berechnet werden konnte.
pub(crate) fn body_key_hidden(doc: &Document, k: &planora_drawing::BodyKey, folder: bool) -> bool {
    let v = doc.visibility();
    if let Some(iso) = &v.isolation {
        if iso.isolated.contains(k) {
            return false;
        }
        if iso.hidden_bodies.contains(k) {
            return true;
        }
    }
    (folder && v.folders.bodies) || v.bodies.contains(k)
}

pub(crate) fn status_message(status: Option<FeatureStatus>) -> String {
    match status {
        Some(FeatureStatus::Error(e) | FeatureStatus::Skipped(e)) => e,
        _ => tr!("state-feature-failed"),
    }
}

/// Art eines Körpers aus dem Feature, das ihn erzeugt hat; Verschieben und Kopieren übernehmen
/// die Art des Körpers.
fn body_kind(doc: &Document, r: BodyRef) -> BodyKind {
    match doc.feature(doc.shape_origin(r).feature).map(|f| &f.kind) {
        Some(FeatureKind::Box { .. }) => BodyKind::Box,
        Some(FeatureKind::Cylinder { .. }) => BodyKind::Cylinder,
        Some(FeatureKind::Sphere { .. }) => BodyKind::Sphere,
        Some(FeatureKind::Cone { .. }) => BodyKind::Cone,
        Some(FeatureKind::Extrude { .. }) => BodyKind::Extrusion,
        Some(FeatureKind::Revolve { .. }) => BodyKind::Revolution,
        Some(FeatureKind::MeshBody { .. }) => BodyKind::Mesh,
        Some(FeatureKind::StepBody { .. }) => BodyKind::Step,
        // Plug-in-Körper: die Art ihrer Bauanleitung, wie das Symbol in `icons::FeatureIcon::of`.
        Some(FeatureKind::PluginBody(b)) => crate::plugin_look::recipe_kind(&b.recipe),
        _ => BodyKind::Combined,
    }
}

// ---- Netz-Körper ------------------------------------------------------------------------------

/// Bezeichnung (und Namensstamm) eingelesener Netze. Der Name wird mit dem Feature gespeichert
/// und bleibt in der Sprache, in der er entstand.
fn mesh_label() -> String {
    tr!("state-mesh-label")
}

/// Hinweis an ausgegrauten Menüpunkten bei gewähltem Netz-Körper (Spec §6).
pub fn mesh_locked_hint() -> String {
    tr!("state-mesh-locked")
}

/// Der Verweis, mit dem „Achse projizieren“ (Drehprofil) die Achse in die Skizze einzieht; `None`
/// bei einer Linie der eigenen Skizze (sie liegt schon da).
fn spun_axis_include(axis: &planora_feature::SpunAxis) -> Option<planora_feature::IncludeRef> {
    use planora_feature::planes::AxisRef;
    use planora_feature::{IncludeRef, SpunAxis};
    match axis {
        SpunAxis::Own(_) => None,
        SpunAxis::Ref(AxisRef::Standard(a)) => Some(IncludeRef::Axis(*a)),
        SpunAxis::Ref(AxisRef::Edge(e)) => Some(IncludeRef::Edge(e.clone())),
        SpunAxis::Ref(AxisRef::SketchLine { sketch, curve }) => Some(IncludeRef::SketchCurve {
            sketch: *sketch,
            curve: *curve,
        }),
        // Wie die Ursprungsachse (M-B5: Fusion macht keinen Unterschied).
        SpunAxis::Ref(AxisRef::Construction(id)) => Some(IncludeRef::ConstructionAxis(*id)),
        SpunAxis::Ref(AxisRef::Ucs(id, a)) => Some(IncludeRef::UcsAxis(*id, *a)),
    }
}

/// Lässt sich die Herkunft `source` mit „Neu verknüpfen“ in der Ansicht neu wählen? Kante,
/// Schnitt, Silhouette und Skizzenkurve über die Auswahl von „Projizieren“ (Ruling F9),
/// eingezogene 3D-Geometrie (Kante, Flächenrand, Ecke, Ebene, Achse, Ursprung, Skizzenkurve)
/// über die Auswahl von „3D-Geometrie einbeziehen“ (Ruling T18-1), auch Konstruktionspunkte
/// (TP 7 E2). Nicht: „Auf Fläche projizieren“, die Schnittkurve und das Drehprofil
/// (mehrteilige Eingaben ihres Dialogs; Abweichung in offene-punkte). Die Isokurve
/// (Skizzen 11b) wählt ihre Fläche neu, Richtung und Anteil bleiben.
pub fn relink_pickable(source: &CopySource) -> bool {
    match source {
        CopySource::Edge(_)
        | CopySource::Section { .. }
        | CopySource::Silhouette { .. }
        | CopySource::SketchCurve { .. }
        | CopySource::Isoparametric { .. }
        | CopySource::Projected(_)
        | CopySource::Include(_) => true,
        CopySource::OnSurface(_) | CopySource::Intersection(_) | CopySource::SpunProfile(_) => {
            false
        }
    }
}

/// Wählt „Neu verknüpfen“ für die Herkunft `family` über die Auswahl von „3D-Geometrie
/// einbeziehen“ (Ecken, Ebenen, Achsen, Ursprung; Ruling T18-1), so auch für eine projizierte
/// Achse und einen projizierten Punkt? Sonst über die von
/// „Projizieren“.
pub fn relink_picks_like_include(family: &CopySource) -> bool {
    matches!(family, CopySource::Include(_) | CopySource::Projected(_))
}

/// Was ein Klick bei „Neu verknüpfen“ für die Herkunft `family` treffen darf: eingezogene
/// 3D-Geometrie wie das Werkzeug „3D-Geometrie einbeziehen“ (Ecken, Ebenen, Achsen samt
/// Konstruktionsachsen, Ursprung; Ruling T18-1), die Isokurve eine neue Fläche (Skizzen 11b),
/// alles andere wie „Projizieren“ (Ruling F9).
pub fn relink_pick_filter(family: &CopySource) -> PickFilter {
    if relink_picks_like_include(family) {
        PickFilter::INCLUDE_TOOL
    } else if matches!(family, CopySource::Isoparametric { .. }) {
        PickFilter::FACES
    } else {
        PickFilter::GEOMETRY
    }
}

/// Die Körper, die Schritte fortführen (Ergebnis, Eingang; für den Nutzer „derselbe Körper“):
/// Verschieben und Maßstab, auch mehrerer Körper, Verrunden/Fase, bei Booleschen Operationen und
/// Kombinieren das Ziel, bei Schale, Fläche versetzen, ersetzen und teilen, Gewinde und Körper
/// teilen jeder ihrer Körper. Platz im Ergebnis = Platz in der Liste.
fn carried_bodies(doc: &Document) -> Vec<(BodyRef, BodyRef)> {
    let mut out = Vec::new();
    for f in doc.features() {
        let inputs: Vec<BodyRef> = match &f.kind {
            FeatureKind::MoveBodies(m) => m.bodies.clone(),
            FeatureKind::ScaleBodies(s) => s.bodies.clone(),
            FeatureKind::Boolean { target, .. } => vec![*target],
            FeatureKind::Shell(s) => s.bodies(),
            FeatureKind::Hole(_) => doc.consumed_by(f.id),
            FeatureKind::OffsetFaces(OffsetFacesSpec { picks, .. })
            | FeatureKind::ReplaceFaces(ReplaceFacesSpec { picks, .. })
            | FeatureKind::MoveFaces(MoveFacesSpec { picks, .. }) => {
                picks.iter().map(|p| p.body).collect()
            }
            FeatureKind::Thread(t) => t.picks.iter().map(|p| p.body).collect(),
            FeatureKind::Combine(s) => vec![s.target],
            FeatureKind::SplitBody(s) => s.bodies.clone(),
            FeatureKind::SplitFace(s) => s.faces.iter().map(|p| p.body).collect(),
            FeatureKind::Taper(s) => s.picks.iter().map(|p| p.body).collect(),
            FeatureKind::SilhouetteSplit(s) => vec![s.body],
            kind => kind.carried_body(0).into_iter().collect(),
        };
        let feature = f.id;
        out.extend(
            inputs
                .into_iter()
                .enumerate()
                .map(|(index, b)| (BodyRef { feature, index }, b)),
        );
    }
    out
}

/// Schreibt die Lage `t` in einen Netz-Körper (bei einem Plug-in-Netzkörper als Lage des
/// Nutzers, Ruling 20).
fn set_transform(kind: &mut FeatureKind, t: MeshTransform) {
    kind.set_mesh_transform(t);
}

impl AppState {
    /// Ist der Körper `index` ein Netz-Körper?
    pub fn is_mesh(&self, index: usize) -> bool {
        self.bodies
            .get(index)
            .is_some_and(|b| b.kind == BodyKind::Mesh)
    }

    /// Ist der gewählte Körper ein Netz-Körper?
    pub fn selected_is_mesh(&self) -> bool {
        self.selected_body.is_some_and(|i| self.is_mesh(i))
    }

    /// Der Körper, um den es bei Menü, Befehlsfeld und Tasten geht (Index in `bodies`): der
    /// gewählte, sonst der Körper der gewählten Fläche oder Kante.
    pub fn chosen_body(&self) -> Option<usize> {
        self.selected_body
            .or(self.primary_pick().and_then(pick_body))
    }

    /// Die gewählten Körper (R4, Mehrfachauswahl wie Fusion; TP 8 Spec §5.7): alle ganz
    /// gewählten Körper der Auswahl und die Körper gewählter Flächen, Kanten und Ecken, ohne
    /// Doppel, in Auswahlreihenfolge. Das gilt, solange `selected_body` seit dem letzten Setzen
    /// der Auswahl unverändert ist; sonst (oder ohne Körper in der Auswahl) nur der gewählte
    /// Körper; leer ohne Wahl. Unbekannte Indizes zählen nicht.
    pub fn body_selection(&self) -> Vec<usize> {
        let n = self.bodies.len();
        let single = || self.selected_body.filter(|&b| b < n).into_iter().collect();
        if self.body_anchor != Some(self.selected_body) {
            return single();
        }
        let mut list: Vec<usize> = Vec::new();
        for &p in self.selection.items() {
            if let Some(b) = pick_body(p)
                && b < n
                && !list.contains(&b)
            {
                list.push(b);
            }
        }
        if list.is_empty() { single() } else { list }
    }

    /// Die ganz gewählten Körper der Auswahl (`Pick::Body`, in Auswahlreihenfolge), solange die
    /// Körperliste nicht verfallen ist; Körper gewählter Flächen, Kanten und Ecken zählen nicht.
    fn whole_body_selection(&self) -> Vec<usize> {
        if self.body_anchor != Some(self.selected_body) {
            return Vec::new();
        }
        let n = self.bodies.len();
        let mut list: Vec<usize> = Vec::new();
        for &p in self.selection.items() {
            if let Pick::Body(b) = p
                && b < n
                && !list.contains(&b)
            {
                list.push(b);
            }
        }
        list
    }

    /// Strg-Klick auf den Körper `j` im Browser oder in der Ansicht (R4): nimmt ihn in die Wahl
    /// auf oder heraus. `pick` ist das in der Ansicht getroffene Element; es wird das
    /// Hauptelement der Auswahl, wenn `j` dazukommt. `selected_body` ist danach der zuletzt
    /// geklickte Körper (beim Herausnehmen der zuletzt verbliebene), alles Bestehende arbeitet
    /// mit ihm weiter.
    pub fn toggle_body_selected(&mut self, j: usize, pick: Option<Pick>) {
        if j >= self.bodies.len() {
            return;
        }
        let mut list = self.body_selection();
        let removed = match list.iter().position(|&i| i == j) {
            Some(k) => {
                list.remove(k);
                true
            }
            None => {
                list.push(j);
                false
            }
        };
        let pick = pick.filter(|p| !removed && pick_body(*p) == Some(j));
        // `set_selection` ersetzt die Liste; die Körper kommen danach davor.
        self.set_selection(pick);
        self.selected_feature = None;
        self.drawing_ui.selected_drawing = None;
        self.set_body_selection(list);
        self.rebuild_scene();
    }

    /// Setzt die ganz gewählten Körper auf `list` (Indizes in `bodies`, Reihenfolge der Klicks)
    /// vor die übrigen Elemente der Auswahl; `selected_body` wird ihr letzter Körper. Baut die
    /// Szene nicht neu.
    pub fn set_body_selection(&mut self, list: Vec<usize>) {
        let rest: Vec<Pick> = self
            .selection
            .items()
            .iter()
            .copied()
            .filter(|p| !matches!(p, Pick::Body(_)))
            .collect();
        let picks: Vec<Pick> = list.iter().map(|&b| Pick::Body(b)).chain(rest).collect();
        self.selection.apply(&picks, SelectMode::Replace);
        self.selected_body = list.last().copied();
        self.body_anchor = Some(self.selected_body);
    }

    /// Setzt `selected_body` und beendet die Körperliste (jede Zuweisung außerhalb von
    /// `set_body_selection`/`toggle_body_selected`): Wählt ein Befehl seinen Ergebniskörper,
    /// gilt nur noch dieser, auch wenn er denselben Index hat wie der Anker der Liste (wie
    /// Fusion, P1-35).
    pub fn select_single_body(&mut self, b: Option<usize>) {
        self.clear_body_selection_list();
        self.selected_body = b;
    }

    /// Verwirft die ganz gewählten Körper der Auswahl; die Körperliste ist verfallen (es bleibt
    /// höchstens `selected_body` gewählt).
    fn clear_body_selection_list(&mut self) {
        let before = self.selection.len();
        self.selection.retain(|p| !matches!(p, Pick::Body(_)));
        self.body_anchor = None;
        if self.selection.len() != before {
            self.rebuild_scene();
        }
    }

    /// Lässt eine Körperliste verfallen, deren Körper `selected_body` inzwischen anders gesetzt
    /// wurde (je Bild vom Arbeitsbereich aufgerufen): Auch wenn `selected_body` später wieder
    /// auf den alten Körper zurückfällt, lebt die alte Liste nicht wieder auf.
    pub fn expire_body_selection(&mut self) {
        if self.body_anchor.is_some() && self.body_anchor != Some(self.selected_body) {
            self.clear_body_selection_list();
        }
    }

    /// Warum „Vereinigen“, „Abziehen“ und „Schneiden“ gerade nicht gehen (`None`: sie gehen).
    pub fn boolean_blocked(&self) -> Option<String> {
        if self.selected_is_mesh() {
            Some(mesh_locked_hint())
        } else if self.solid_body_count() < 2 {
            Some(tr!("state-need-two-bodies"))
        } else {
            None
        }
    }

    /// Warum „Verrunden“ und „Fase“ gerade nicht gehen (`None`: sie gehen).
    pub fn blend_blocked(&self) -> Option<String> {
        if self.selected_is_mesh() {
            Some(mesh_locked_hint())
        } else if self.solid_body_count() == 0 {
            Some(tr!("state-need-one-body"))
        } else {
            None
        }
    }

    /// Warum „Skizze auf gewählter Fläche“ gerade nicht geht (`None`: es geht). Eine gewählte
    /// Konstruktionsebene zählt wie eine ebene Fläche (Skizzen 6).
    pub fn sketch_on_face_blocked(&self) -> Option<String> {
        if self.selected_origin_plane().is_some() {
            return None;
        }
        if self.selected_plane().is_some() || self.selected_ucs_plane().is_some() {
            return None;
        }
        if self.selected_is_mesh() {
            return Some(mesh_locked_hint());
        }
        let planar = match self.primary_pick() {
            Some(Pick::Face(FaceRef { body, face })) => self
                .bodies
                .get(body)
                .is_some_and(|b| plane_of_face(&b.solid, face).is_some())
                .then_some(body),
            _ => None,
        };
        if planar.is_some() {
            None
        } else {
            Some(tr!("state-pick-planar-face"))
        }
    }

    /// Anzahl der sichtbaren Körper, die keine Netz-Körper sind.
    pub fn solid_body_count(&self) -> usize {
        self.bodies
            .iter()
            .filter(|b| b.kind != BodyKind::Mesh)
            .count()
    }

    /// Lage des Netz-Körpers `index`; `None` für andere Körper.
    pub fn mesh_transform(&self, index: usize) -> Option<MeshTransform> {
        let b = self
            .bodies
            .get(index)
            .filter(|b| b.kind == BodyKind::Mesh)?;
        self.document.mesh_body(b.source.feature).map(|(_, t)| t)
    }

    /// Legt ein eingelesenes Netz als Netz-Körper an (Lage: Ursprung, Maßstab `unit_scale` =
    /// Millimeter je Einheit der Datei) und wählt ihn. Ein leerer Name ergibt „Netz-Körper N“.
    /// Schlägt es fehl, bleibt das Dokument unverändert (Spec §5).
    pub fn import_mesh(
        &mut self,
        name: &str,
        mesh: Arc<ExchangeMesh>,
        unit_scale: f64,
    ) -> Result<FeatureId, String> {
        self.leave_edit()?;
        self.try_close_sketch()?;
        let trimmed = name.trim();
        let label = mesh_label();
        let (name, counted) = if trimmed.is_empty() {
            (self.next_name(&label), true)
        } else {
            (trimmed.to_string(), false)
        };
        let t = MeshTransform {
            offset: DVec3::ZERO,
            rotation: DQuat::IDENTITY,
            scale: unit_scale,
        };
        match self.document.add_mesh_body(name, mesh, t) {
            Ok(id) => {
                if counted {
                    self.count_name(&label);
                }
                self.hover = None;
                self.selection.clear();
                self.selected_feature = None;
                self.refresh();
                self.select_single_body(self.body_index(BodyRef {
                    feature: id,
                    index: 0,
                }));
                Ok(id)
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Setzt die Lage des Netz-Körpers `index`. Lässt er sich damit nicht berechnen, wird die
    /// alte Lage zurückgeschrieben und die Meldung steht in `message`.
    pub fn set_mesh_transform(&mut self, index: usize, t: MeshTransform) -> Result<(), String> {
        let Some(r) = self
            .bodies
            .get(index)
            .filter(|b| b.kind == BodyKind::Mesh)
            .map(|b| b.source)
        else {
            return self.fail(tr!("state-not-mesh"));
        };
        self.set_mesh_transform_of(r, t)
    }

    fn move_mesh_body(&mut self, r: BodyRef, delta: DVec3) -> Result<(), String> {
        let Some(mut t) = self.document.mesh_body(r.feature).map(|(_, t)| t) else {
            return self.fail(tr!("state-body-not-found"));
        };
        t.offset += delta;
        self.set_mesh_transform_of(r, t)
    }

    /// Setzt die Lage `t` (P2: ändert sich ein Feld mit Formel, entfällt nur diese Formel).
    fn set_mesh_transform_of(&mut self, r: BodyRef, t: MeshTransform) -> Result<(), String> {
        self.try_close_sketch()?;
        let Some(old) = self.document.mesh_body(r.feature).map(|(_, t)| t) else {
            return self.fail(tr!("state-body-not-found"));
        };
        if old == t {
            return Ok(());
        }
        // Ein Plug-in-Netzkörper lässt sich verschieben und drehen, sein Maßstab bleibt 1
        // (Ruling 20).
        if t.scale != old.scale && self.document.plugin_body(r.feature).is_some() {
            return self.fail(tr!("state-plugin-mesh-scale"));
        }
        self.update_mesh_body(r, |k| set_transform(k, t), None)
    }

    /// Formelfeld des Netz-Körpers `index` (Position x/y/z, Maßstab; P10): Eine Zahl setzt den
    /// Wert, die Formel dieses Feldes entfällt; sonst wird der Text die Formel des Feldes und
    /// bestimmt den Wert. Eine kaputte Formel oder ein Wert, mit dem sich der Körper nicht
    /// berechnen lässt, wird abgelehnt; Lage und Formeln bleiben dann, wie sie waren.
    pub fn set_mesh_formula(
        &mut self,
        index: usize,
        key: FieldKey,
        text: &str,
    ) -> Result<(), String> {
        let Some(r) = self
            .bodies
            .get(index)
            .filter(|b| b.kind == BodyKind::Mesh)
            .map(|b| b.source)
        else {
            return self.fail(tr!("state-not-mesh"));
        };
        let text = text.trim();
        if text.is_empty() {
            return self.fail(crate::formula_field::empty());
        }
        self.try_close_sketch()?;
        let Some(f) = self.document.feature(r.feature) else {
            return self.fail(tr!("state-body-not-found"));
        };
        if !planora_feature::field_keys(&f.kind).contains(&key) {
            return self
                .fail(FeatureError::InvalidInput(tr!("state-field-no-formula")).to_string());
        }
        let mut formulas = f.formulas().clone();
        let number = planora_feature::expr::plain_number(text);
        match number {
            Some(v) => {
                let same = planora_feature::field_value(&f.kind, key).map(f64::to_bits)
                    == Some(v.to_bits());
                if same && !formulas.contains_key(&key) {
                    return Ok(());
                }
                formulas.remove(&key);
            }
            None => {
                if formulas.get(&key).map(String::as_str) == Some(text) {
                    return Ok(());
                }
                formulas.insert(key, text.to_string());
            }
        }
        self.update_mesh_body(
            r,
            |k| {
                if let Some(v) = number {
                    planora_feature::set_field_value(k, key, v);
                }
            },
            Some(formulas),
        )
    }

    /// Ändert den Netz-Körper `r` (mit `formulas`: ganze Formeltabelle, sonst P2). Lässt er sich
    /// danach nicht berechnen, werden Lage **und Formeln** zurückgeschrieben (nie still eine
    /// Formel verlieren) und die Meldung steht in `message`.
    fn update_mesh_body(
        &mut self,
        r: BodyRef,
        f: impl FnOnce(&mut FeatureKind),
        formulas: Option<Formulas>,
    ) -> Result<(), String> {
        let Some((old_kind, old_formulas)) = self
            .document
            .feature(r.feature)
            .map(|f| (f.kind.clone(), f.formulas().clone()))
        else {
            return self.fail(tr!("state-body-not-found"));
        };
        let changed = match formulas {
            Some(t) => self
                .document
                .update_with_formulas(r.feature, f, t)
                .map(|_| ()),
            None => self.document.update(r.feature, f),
        };
        if let Err(e) = changed {
            return self.fail(e.to_string());
        }
        match self.document.feature(r.feature).map(|f| f.status.clone()) {
            Some(FeatureStatus::Ok) => {
                self.refresh();
                Ok(())
            }
            status => {
                let _ =
                    self.document
                        .update_with_formulas(r.feature, |k| *k = old_kind, old_formulas);
                self.refresh();
                self.fail(status_message(status))
            }
        }
    }
}

// ---- STEP-Körper ------------------------------------------------------------------------------

/// Bezeichnung (und Namensstamm) der aus STEP-Dateien übernommenen Körper, gleich
/// `FeatureKind::StepBody.label()`. Nur in der Crate sichtbar: `export_dialog::STEP_LABEL` (Name
/// des Exportformats) trägt denselben Namen, und Tests binden beide Module mit `*` ein.
pub(crate) fn step_label() -> String {
    planora_step::unnamed_body()
}

/// Nummer `n`, wenn `name` genau „STEP-Körper n“ ist (n höchstens `MAX_NAME_COUNTER`).
fn step_number(name: &str) -> Option<u64> {
    let (label, num) = name.trim().rsplit_once(' ')?;
    let n = num.parse::<u64>().ok()?;
    (label == step_label() && n <= MAX_NAME_COUNTER).then_some(n)
}

impl AppState {
    /// Die Namen, die [`AppState::import_step`] den Körpern mit den Namen `given` (in dieser
    /// Reihenfolge) geben würde: ein Name wird getrimmt übernommen, ein leerer wird
    /// „STEP-Körper n“. Die Nummern liegen über allen „STEP-Körper k“ im Dokument (Features und
    /// sichtbare Körper, auch umbenannte), über allen schon vergebenen und über denen in `given`
    /// selbst, damit kein Name doppelt vorkommt. Das Fenster „STEP importieren“ benutzt sie für
    /// die Lage-Meldung (`ImportedBody::warnings_named`), damit Meldung und Baum übereinstimmen.
    pub fn step_body_names(&self, given: &[String]) -> Vec<String> {
        self.plan_step_names(given).0
    }

    /// Wie [`AppState::step_body_names`]; dazu die letzte vergebene Nummer (keine: `None`).
    fn plan_step_names(&self, given: &[String]) -> (Vec<String>, Option<u64>) {
        let base = self
            .document
            .features()
            .iter()
            .map(|f| f.name.as_str())
            .chain(self.bodies.iter().map(|b| b.name.as_str()))
            .chain(given.iter().map(String::as_str))
            .filter_map(step_number)
            .chain(self.name_counters.get(&step_label()).copied())
            .max()
            .unwrap_or(0);
        let mut next = base;
        let mut last = None;
        let names = given
            .iter()
            .map(|name| {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    next = next.saturating_add(1);
                    last = Some(next);
                    format!("{} {next}", step_label())
                } else {
                    trimmed.to_string()
                }
            })
            .collect();
        (names, last)
    }

    /// Legt die Körper `bodies` (Name, Form aus dem Import) als STEP-Körper an, alle in einem
    /// Schritt am Marker (ganz oder gar nicht). Ein leerer Name ergibt „STEP-Körper n“ (Zähler wie
    /// bei „Netz-Körper n“; er zählt nur nach gelungenem Anlegen weiter). Danach ist der erste
    /// neue Körper gewählt und die Kamera auf die neuen Körper ausgerichtet. Eine offene Skizze
    /// wird vorher beendet. Schlägt es fehl, bleibt das Dokument unverändert und die Meldung
    /// steht in `message` (etwa die Summengrenze der STEP-Formen). Eine leere Liste ändert nichts.
    pub fn import_step(
        &mut self,
        bodies: Vec<(String, Arc<StepShape>)>,
    ) -> Result<Vec<FeatureId>, String> {
        self.leave_edit()?;
        self.try_close_sketch()?;
        if bodies.is_empty() {
            return Ok(Vec::new());
        }
        let given: Vec<String> = bodies.iter().map(|(n, _)| n.clone()).collect();
        let (names, last) = self.plan_step_names(&given);
        let list: Vec<NewStepBody> = bodies
            .into_iter()
            .zip(names)
            .map(|((_, shape), name)| NewStepBody { name, shape })
            .collect();
        match self.document.add_step_bodies(list) {
            Ok(ids) => {
                if let Some(n) = last {
                    self.name_counters.insert(step_label(), n);
                }
                self.hover = None;
                self.selection.clear();
                self.selected_feature = None;
                self.refresh();
                let shown: Vec<usize> = ids
                    .iter()
                    .filter_map(|id| {
                        self.body_index(BodyRef {
                            feature: *id,
                            index: 0,
                        })
                    })
                    .collect();
                self.select_single_body(shown.first().copied());
                self.frame_bodies(&shown);
                Ok(ids)
            }
            Err(e) => self.fail(e.to_string()),
        }
    }
}

// ---- Parameter --------------------------------------------------------------------------------

impl AppState {
    /// Neue Zeile mit Vorgaben (`ParameterN`, Formel „10“, Länge; Plan P13).
    pub fn add_parameter(&mut self) -> Result<ParamId, String> {
        self.parameter_action(Document::add_parameter_default)
    }

    /// Ändert Name, Formel, Art und Kommentar eines Parameters; die Formeln, die ihn nennen,
    /// rechnen mit, ein neuer Name wird in allen Formeln ersetzt.
    pub fn edit_parameter(&mut self, id: ParamId, edit: ParamEdit) -> Result<(), String> {
        self.parameter_action(|d| d.set_parameter(id, edit).map(|_| ()))
    }

    /// Löscht einen Parameter, den keine Formel nennt (sonst Meldung mit den Benutzern).
    pub fn delete_parameter(&mut self, id: ParamId) -> Result<(), String> {
        self.parameter_action(|d| d.remove_parameter(id))
    }

    /// „Durch den Wert ersetzen“: Formeln, die den Parameter nennen, werden durch ihren Wert
    /// ersetzt, dann wird er gelöscht (ein Schritt, kein Wert ändert sich; Plan P7).
    pub fn replace_parameter(&mut self, id: ParamId) -> Result<(), String> {
        self.parameter_action(|d| d.replace_parameter_by_value(id))
    }

    /// Gemeinsamer Ablauf der Parameter-Aktionen: Bei offener Skizze gesperrt
    /// ([`sketch_open_lock`], Dokument unverändert). Sonst die Änderung am Dokument (abgelehnt:
    /// nichts ändert sich, Meldung in `message`), danach die Körper neu; Auswahl und gewählter
    /// Körper folgen den Regeln von [`AppState::refresh`]. Scheitert dadurch ein Feature, das
    /// vorher keinen Fehler hatte, nennt `message` das erste davon („„Quader 1“: …“).
    fn parameter_action<T>(
        &mut self,
        act: impl FnOnce(&mut Document) -> Result<T, FeatureError>,
    ) -> Result<T, String> {
        if self.sketch_session.is_some() {
            return self.fail(sketch_open_lock());
        }
        let failed_before: Vec<FeatureId> = self
            .document
            .features()
            .iter()
            .filter(|f| matches!(f.status, FeatureStatus::Error(_)))
            .map(|f| f.id)
            .collect();
        let count = self.document.edit_count();
        let constraints_before = self.sketch_constraint_counts();
        let out = match act(&mut self.document) {
            Ok(out) => out,
            Err(e) => return self.fail(e.to_string()),
        };
        if self.document.edit_count() == count {
            return Ok(out);
        }
        self.texts_due = true;
        self.refresh();
        // Skizzen 5: Senkt eine Formel die Anzahl eines Musters, entfallen die Abhängigkeiten an
        // den wegfallenden Exemplaren; die Meldung nennt ihre Zahl wie im Werkzeug.
        let after = self.sketch_constraint_counts();
        let dropped: usize = constraints_before
            .iter()
            .filter_map(|(id, n)| {
                let now = after.iter().find(|(f, _)| f == id)?.1;
                Some(n.saturating_sub(now))
            })
            .sum();
        if dropped > 0 {
            self.message = Some(tr!("sketch-pattern-dropped", n = dropped));
        }
        let newly_failed = self
            .document
            .features()
            .iter()
            .find_map(|f| match &f.status {
                FeatureStatus::Error(e) if !failed_before.contains(&f.id) => {
                    Some(tr!("tree-status-line", name = &f.name, error = e))
                }
                _ => None,
            });
        if let Some(m) = newly_failed {
            self.message = Some(match self.message.take() {
                Some(note) if dropped > 0 => format!("{m} {note}"),
                _ => m,
            });
        }
        Ok(out)
    }

    /// Zahl der Abhängigkeiten (ohne interne) je Skizzen-Feature, für die Meldung nach einer
    /// Parameteränderung. Aus der Definition, nicht aus dem Ergebnis: Eine Skizze mit Fehler hat
    /// kein Ergebnis, ihre Abhängigkeiten zählen trotzdem (die Anzahl eines Musters schreibt der
    /// Formel-Durchgang in die Definition).
    fn sketch_constraint_counts(&self) -> Vec<(FeatureId, usize)> {
        self.document
            .features()
            .iter()
            .filter_map(|f| match &f.kind {
                FeatureKind::Sketch(sf) => Some((f.id, sf.sketch.constraints().count())),
                _ => None,
            })
            .collect()
    }
}

/// Die Auswahl der Sitzung als Menge für die Zwischenablage: gewählte Kurven und Punkte (was nicht
/// mehr lebt, fällt weg).
fn clip_set_of(se: &SketchSession, sk: &Sketch) -> planora_sketch::clipboard::ClipSet {
    use crate::sketch_state::Item;
    let mut set = planora_sketch::clipboard::ClipSet::default();
    for item in &se.selection {
        match *item {
            Item::Curve(c) if sk.curve(c).is_some() => set.curves.push(c),
            Item::Point(p) if sk.point_xy(p).is_ok() => set.points.push(p),
            _ => {}
        }
    }
    set
}

/// Hält etwas in der eingefügten Menge fest (fester Spline: seine Enden bleiben `Fixed`)? Dann
/// geht Verschieben/Kopieren dafür nicht.
fn paste_is_fixed(sk: &Sketch, curves: &[CurveId], points: &[PointId]) -> bool {
    use planora_sketch::transform::{Similarity, TransformBlock};
    let set = sk.transform_set(curves, points);
    let base = set
        .points
        .first()
        .and_then(|&p| sk.point_xy(p).ok())
        .unwrap_or(DVec2::ZERO);
    let probe = Similarity {
        base,
        offset: DVec2::new(1.0, 0.0),
        angle: 0.0,
        factor: 1.0,
    };
    matches!(
        sk.check_transform(&set, &probe),
        Err(TransformBlock::FixedInSet(_) | TransformBlock::BoundToFixed(_))
    )
}

#[cfg(test)]
mod stamp_tests {
    use super::*;
    use planora_kernel::FaceTag;

    /// Ändert sich nur die Marke einer Fläche (Netz gleich), ändert sich der Stempel trotzdem.
    #[test]
    fn face_tags_change_the_stamp() {
        let tol = planora_math::Tolerance::default();
        let mut solid = planora_kernel::primitives::make_box(DVec3::splat(10.0), &tol).unwrap();
        let f = solid.faces.iter().next().unwrap().0;
        solid.faces[f].tag = Some(FaceTag {
            origin: 1,
            role: "Deckel".into(),
        });
        let mesh = tessellate(&solid, &TessellationOptions::default()).unwrap();
        let before = body_stamp(&mesh, &solid);
        assert_eq!(before, body_stamp(&mesh, &solid), "deterministic");
        solid.faces[f].tag.as_mut().unwrap().role = "Boden".into();
        let renamed = body_stamp(&mesh, &solid);
        assert_ne!(before, renamed, "role is part of the stamp");
        solid.faces[f].tag.as_mut().unwrap().origin = 2;
        assert_ne!(
            renamed,
            body_stamp(&mesh, &solid),
            "origin is part of the stamp"
        );
        solid.faces[f].tag = None;
        assert_ne!(before, body_stamp(&mesh, &solid), "missing tag differs");
    }

    /// Schlussprüfung M5-1: Ändern sich nur die Punkte einer Kantenlinie (Dreiecke gleich),
    /// ändert sich der Stempel; sonst teilte der neue Körper die Hüllboxen des alten.
    #[test]
    fn edge_line_points_change_the_stamp() {
        let tol = planora_math::Tolerance::default();
        let solid = planora_kernel::primitives::make_box(DVec3::splat(10.0), &tol).unwrap();
        let mut mesh = tessellate(&solid, &TessellationOptions::default()).unwrap();
        let before = mesh_stamp(&mesh);
        mesh.edge_lines[0].points[0].x += 0.5;
        assert_ne!(before, mesh_stamp(&mesh), "a moved edge point");
        mesh.edge_lines[0].points[0].x -= 0.5;
        assert_eq!(before, mesh_stamp(&mesh), "back to the same stamp");
        mesh.edge_lines[0].points.push(DVec3::ZERO);
        assert_ne!(before, mesh_stamp(&mesh), "an extra edge point");
    }
}
