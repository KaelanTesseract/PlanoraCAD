//! Mehrere offene Dokumente (Tabs) mit Speichern, Öffnen, Versionen und Autosicherung. Die
//! Logik kennt keine Oberfläche; die Fenster dazu stehen in `tabs.rs`, `prompts.rs` und den Panels.

use crate::align_dialog::AlignDialog;
use crate::blend_dialog::BlendDialog;
use crate::construct_dialog::ConstructDialog;
use crate::create_dialog::CreateDialog;
use crate::drawing_dialog::NewDrawingDialog;
use crate::export_dialog::ExportDialog;
use crate::feature_dialog::FeatureDialog;
use crate::history::{History, StepId, Tracker, snapshot_bytes, step_bytes};
use crate::import_dialog::ImportDialog;
use crate::insert::canvas_dialog::CanvasDialog;
use crate::insert::dxf_dialog::DxfDialog;
use crate::insert::svg_dialog::SvgDialog;
use crate::keymap::Keymap;
use crate::move_dialog::MoveDialog;
use crate::opening::What;
use crate::parameter_dialog::ParameterDialog;
use crate::places::{FavoriteChange, Places};
use crate::scale_dialog::ScaleDialog;
use crate::state::{AppState, redo_failed, undo_failed};
use crate::step_import_dialog::StepImportDialog;
use crate::ucs_dialog::UcsDialog;
use crate::undo_labels::describe_change;
use planora_feature::{FeatureId, FeatureKind, PluginBodyOp, PluginSection, Snapshot};
use planora_i18n::tr;
use planora_plugin_host::runtime::DocumentEvent;
use planora_project::config::{
    Config, PendingUpdate, THEME_DARK, THEME_LIGHT, WindowState, clamp_panel_transparency,
};
use planora_project::docstore::{
    Autosave, DocStore, DocumentInfo, LockMode, peek, read_version_noted,
};
use planora_project::fsutil::validate_name;
use planora_project::library::{DOCUMENT_SUFFIX, Library, NodePath};
use planora_project::{ProjectError, Result as ProjectResult};
use planora_update::{Channel, Version};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Die Plug-in-Abschnitte eines Dokuments (Kennung → Abschnitt).
type PluginSections = BTreeMap<String, std::sync::Arc<PluginSection>>;

/// Abstand der Autosicherungen geänderter Dokumente.
pub const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(120);

/// Meldung, wenn noch kein Projektverzeichnis gewählt ist.
pub fn no_root() -> String {
    tr!("project-no-root")
}
/// Schritt (Letzte Schritte, englisch) nach einem gelungenen Speichern; erst dann, nicht schon
/// beim Befehl.
const SAVE_STEP: &str = "Save";

/// Ablehnung eines Dokumentnamens auf „.pcad“ (wie bei Ordnern; die Endung hängt das Programm
/// selbst an).
pub fn document_name_suffix() -> String {
    tr!("project-name-suffix")
}

/// Geprüfter Dokumentname (wie `validate_name`, dazu ohne „.pcad“ am Ende, gleich welche
/// Schreibweise).
fn document_name(name: &str) -> Result<String, String> {
    let name = validate_name(name).map_err(err)?;
    if name.to_lowercase().ends_with(DOCUMENT_SUFFIX) {
        return Err(document_name_suffix());
    }
    Ok(name)
}

/// Meldung von [`Workspace::choose_root`], solange gespeicherte Dokumente offen sind.
pub fn root_locked() -> String {
    tr!("settings-root-locked")
}

/// Die Versionen aller Features: Ändert sich eine, ist neu gerechnet worden.
fn feature_versions(doc: &planora_feature::Document) -> Vec<u64> {
    doc.features().iter().map(|f| f.version()).collect()
}

/// Grund, warum Rückgängig nicht geht: kein Schritt da.
pub fn nothing_to_undo() -> String {
    tr!("project-nothing-to-undo")
}
/// Grund, warum Wiederholen nicht geht: kein Schritt da.
pub fn nothing_to_redo() -> String {
    tr!("project-nothing-to-redo")
}
/// Grund, warum Rückgängig und Wiederholen nicht gehen: das Export-Fenster schreibt eine Datei.
pub fn export_writing() -> String {
    tr!("project-export-writing")
}

/// Meldung, solange ein Wahlmodus läuft („Skizze erstellen“, „Skizzenebene neu festlegen“): Wie
/// in Fusion ruhen Rückgängig und Wiederholen, solange ein Befehl läuft.
pub fn pick_running() -> String {
    tr!("project-pick-running")
}

/// Ein Schritt des Dokuments, der bei offener Skizze entstand und das Modell in Ruhe lässt:
/// seine Nummer und der Schritt der Skizze, nach dem er kam.
struct SketchDocStep {
    doc: StepId,
    sketch: StepId,
}

/// Dokumentschritte seit dem Öffnen der Skizze, die Rückgängig und Wiederholen dort in der
/// Reihenfolge mitnehmen, in der sie geschahen.
#[derive(Default)]
struct SketchDocSteps {
    done: Vec<SketchDocStep>,
    undone: Vec<SketchDocStep>,
    /// Änderungszähler, den [`DocTab::observe_labels`] schon geprüft hat.
    seen: Option<u64>,
}

pub struct DocTab {
    pub id: u64,
    pub state: AppState,
    pub dialog: Option<CreateDialog>,
    pub feature_dialog: Option<FeatureDialog>,
    pub blend_dialog: Option<BlendDialog>,
    /// Fenster „Konstruktionsgeometrie“ (Ebenen und Achsen, Menü „Konstruieren“, auch
    /// „Bearbeiten“; TP 7).
    pub construct_dialog: Option<ConstructDialog>,
    /// Fenster „Benutzerkoordinatensystem (BKS)“ (Anlegen und Bearbeiten, TP 7 E3). Nie
    /// gleichzeitig mit `construct_dialog`: Beide wählen in der Ansicht.
    pub ucs_dialog: Option<UcsDialog>,
    pub export_dialog: Option<ExportDialog>,
    pub import_dialog: Option<ImportDialog>,
    /// Fenster „STEP importieren“.
    pub step_import_dialog: Option<StepImportDialog>,
    /// Fenster „DXF einfügen“ (Skizzen 9, Menü „Einfügen“); bleibt bei offener Skizze offen.
    pub dxf_dialog: Option<DxfDialog>,
    /// Fenster „SVG einfügen“ (Skizzen 9); bleibt bei offener Skizze offen.
    pub svg_dialog: Option<SvgDialog>,
    /// Fenster „Leinwand“ und „Leinwand bearbeiten“ (Skizzen 9); nur ohne offene Skizze.
    pub canvas_dialog: Option<CanvasDialog>,
    /// Fenster „Neue Zeichnung“.
    pub drawing_dialog: Option<NewDrawingDialog>,
    /// Fenster „Parameter“. Es sperrt Rückgängig nicht (Plan P8): nicht in
    /// [`DocTab::dialog_open`], nicht in [`DocTab::close_dialogs`]; nach jedem Sprung lädt es neu.
    pub parameter_dialog: Option<ParameterDialog>,
    /// Fenster „Messen“ (Prüfen → Messen, 10a). Wie „Parameter“ sperrt es Rückgängig nicht: Es
    /// ändert nichts; nach einem Sprung leert es nur Auswahlen, deren Element fehlt.
    pub measure_dialog: Option<crate::measure_dialog::MeasureDialog>,
    /// Fenster „Physisches Material“ (Bearbeiten, 10b). Kein Befehl: Es sperrt Rückgängig
    /// nicht, beendet keine anderen Werkzeuge und bleibt über Sprünge offen (es liest das
    /// Dokument je Bild).
    pub material_dialog: Option<crate::material_dialog::MaterialDialog>,
    /// Fenster „Erscheinungsbild“ (Bearbeiten, Taste A; Erscheinungsbild Task 5). Wie
    /// „Physisches Material“ kein Befehl.
    pub appearance_dialog: Option<crate::appearance_dialog::AppearanceDialog>,
    /// Fenster „Eigenschaften“ (Rechtsklick auf Körper, 10b). Wie „Physisches Material“ kein
    /// Befehl: Es sperrt Rückgängig nicht und bleibt über Sprünge offen (rechnet neu).
    pub properties_dialog: Option<crate::properties_dialog::PropertiesDialog>,
    /// Befehlsfenster „Schwerpunkt“ (Prüfen, 10b): wählt Körper in Ansicht und Browser, solange es
    /// offen ist ([`crate::state::AppState::com_pick`]).
    pub com_dialog: Option<crate::center_of_mass::CenterOfMassDialog>,
    /// Befehlsfenster „Auswahl nach Größe“ (TP 8 E3, Spec §7): wählt die Treffer sofort;
    /// Abbrechen und Werkzeugwechsel stellen die alte Auswahl her ([`crate::select_tools`]).
    pub select_size: Option<crate::select_tools::SizeDialog>,
    /// Befehlsfenster „Nach Name wählen“ (TP 8 E3, Spec §7): wählt erst nach „Suchen“ oder Enter;
    /// Abbrechen und Werkzeugwechsel stellen die alte Auswahl her ([`crate::select_tools`]).
    pub select_name: Option<crate::select_tools::NameDialog>,
    /// Befehlsfenster „Nach Begrenzung auswählen“ (TP 8 E3, Spec §7): wählt die Treffer sofort;
    /// Abbrechen und Werkzeugwechsel stellen die alte Auswahl her ([`crate::select_boundary`]).
    pub select_boundary: Option<crate::select_boundary::BoundaryDialog>,
    /// Offenes Befehlsfenster „Anfangsknoten und Umgrenzung“ (TP 8 E3): OK legt einen
    /// Auswahlsatz an, Abbrechen und Werkzeugwechsel hinterlassen nichts ([`crate::select_seed`]).
    pub select_seed: Option<crate::select_seed::SeedDialog>,
    /// Befehlsfenster „Interferenz“ (Prüfen, Kollision): wählt Körper in Ansicht und Browser über
    /// [`crate::state::AppState::interference_pick`] und rechnet im Hintergrund. Der Auftrag
    /// läuft weiter, wenn ein anderer Tab vorn ist.
    pub interference_dialog: Option<crate::interference::InterferenceDialog>,
    /// Befehlsfenster „Querschnittanalyse“ (Prüfen, 10c): wählt die Ebene in Ansicht und Browser
    /// über [`crate::state::AppState::plane_pick`] und zeigt die Vorschau über
    /// [`crate::state::AppState::section_live`].
    pub section_dialog: Option<crate::section_analysis::SectionDialog>,
    /// Befehlsfenster „Zebra-Analyse“ (Prüfen, 10e): wählt Körper in Ansicht und Browser über
    /// [`crate::state::AppState::zebra_pick`] und zeigt die Vorschau über
    /// [`crate::state::AppState::zebra_preview`].
    pub zebra_dialog: Option<crate::zebra_dialog::ZebraDialog>,
    /// Befehlsfenster „Krümmungskarte“ (Prüfen, 10f): wie `zebra_dialog` über
    /// [`crate::state::AppState::curvature_pick`] und
    /// [`crate::state::AppState::curvature_preview`].
    pub curvature_map_dialog: Option<crate::curvature_map_dialog::CurvatureMapDialog>,
    /// Befehlsfenster „Minimalradius“ (Prüfen, 10f): wie `zebra_dialog` über
    /// [`crate::state::AppState::min_radius_pick`] und
    /// [`crate::state::AppState::min_radius_preview`].
    pub min_radius_dialog: Option<crate::min_radius_dialog::MinRadiusDialog>,
    /// Befehlsfenster „Isokurvenanalyse“ (10h): Eingaben und bearbeitete Analyse; gehört mit
    /// [`crate::state::AppState::iso_pick`] und [`crate::state::AppState::iso_preview`]
    /// zusammen.
    pub iso_dialog: Option<crate::iso_dialog::IsoDialog>,
    /// Befehlsfenster „Krümmungskammanalyse“ (10h): Eingaben und bearbeitete Analyse; gehört mit
    /// [`crate::state::AppState::comb_pick`] und [`crate::state::AppState::comb_preview`]
    /// zusammen.
    pub comb_dialog: Option<crate::comb_dialog::CombDialog>,
    /// Befehlsfenster „Entformschräge“ (Prüfen, 10g): wie `curvature_map_dialog` über
    /// [`crate::state::AppState::draft_pick`], [`crate::state::AppState::pull_pick`] und
    /// [`crate::state::AppState::draft_preview`].
    pub draft_dialog: Option<crate::draft_dialog::DraftDialog>,
    /// Befehlsfenster „Zugänglichkeit“ (Prüfen, 10g): wie `draft_dialog` über
    /// [`crate::state::AppState::access_pick`], [`crate::state::AppState::pull_pick`] und
    /// [`crate::state::AppState::access_preview`].
    pub access_dialog: Option<crate::access_dialog::AccessDialog>,
    /// Anzeigename ohne `.pcad`, bzw. „Unbenannt n“.
    pub name: String,
    pub path: Option<NodePath>,
    pub store: Option<DocStore>,
    /// Dokumentordner einer schreibgeschützten Ansicht (ohne Sperre).
    pub source_dir: Option<PathBuf>,
    /// Version, auf der der Stand beruht.
    pub based_on: Option<u32>,
    pub read_only: bool,
    /// Angebotene, noch nicht beantwortete Autosicherung. Solange sie offen ist, wird die
    /// Datei weder überschrieben noch gelöscht (sie ist nach einem Absturz die einzige Kopie).
    pub pending_autosave: Option<Autosave>,
    /// Eine vorhandene Autosicherung ließ sich nicht lesen (z. B. von einer neueren
    /// Programmversion). Sie bleibt unangetastet: keine neue Autosicherung, kein Löschen.
    keep_autosave: bool,
    /// Verlauf für Rückgängig und Wiederholen (Bilder des Dokuments, R3, R7). Die Nummer des
    /// gespeicherten Stands ersetzt den früheren Zählervergleich für „ungespeichert“.
    history: History<Snapshot>,
    /// Erkennt Änderungen am Dokument je Bild und fasst Gesten zusammen (R4).
    tracker: Tracker,
    /// Reihenfolge der Dokumentschritte bei offener Skizze unter den Schritten der Skizze.
    sketch_doc: SketchDocSteps,
    autosaved_edits: u64,
    /// Seit dem letzten Speichern hat dieser Tab eine Autosicherung geschrieben. Ist der Tab
    /// danach wieder sauber (Rückgängig bis zum gespeicherten Stand), ist sie überholt und wird
    /// gelöscht ([`DocTab::drop_stale_autosave`]).
    autosave_written: bool,
    last_autosave: Instant,
    /// Die Texte des Dokuments sind mit der Schriftliste neu zu setzen (Skizzen 8, Spec G4):
    /// nach dem Laden und nach jedem Zurückladen, denn geladene Texte sind nicht gesetzt.
    /// Erledigt [`DocTab::apply_fonts`], sobald die Liste da ist.
    reshape_due: bool,
    /// Plug-ins, deren Abschnitt Rückgängig oder Wiederholen geändert hat; der Arbeitsbereich
    /// meldet es ihnen (`changed-by-undo`, [`crate::plugin_document::sync`]) und leert die Liste.
    pub(crate) plugin_undone: BTreeSet<String>,
    /// Rückgängig oder Wiederholen ist gelaufen: ein Werkzeug der Zeichenfläche endet ohne
    /// Ergebnis ([`crate::plugin_document::sync`] leert die Marke).
    pub(crate) history_jumped: bool,
    /// Laufender Vorbau von Verbund-Körpern ([`crate::compound_build`]); solange er läuft,
    /// entsteht kein Schritt und Rückgängig/Wiederholen sind gesperrt.
    pub(crate) compound_build: Option<crate::compound_build::Run>,
    /// Plug-ins, deren Abschnitt beim Öffnen ein älteres Schema hatte, während sie nicht liefen:
    /// Umstellung ausstehend ([`crate::plugin_document::sync`] holt sie nach).
    pub(crate) plugin_pending: BTreeSet<String>,
    /// Zählt jede Änderung am Dokument dieses Tabs in dieser Sitzung (Eintrag in den Verlauf,
    /// Rückgängig, Wiederholen, Neusetzen und Ersetzen des Stands) für `document.state`. Ein
    /// Wechsel des Tabs ändert nichts.
    pub model_rev: u64,
    /// Zählt je Plug-in die Änderungen an dessen Abschnitt (nur wenn er sich dabei wirklich
    /// ändert, auch bei eigenen Commits) für `document.state`. Geteilt mit dem Bild für die
    /// Plug-ins ([`crate::plugin_document::publish`]): kopiert wird erst bei einer Änderung.
    pub section_revs: std::sync::Arc<std::collections::HashMap<String, u64>>,
    /// Änderungszähler des Dokuments beim letzten Zählen von `model_rev` (siehe
    /// [`DocTab::sync_rev`]).
    counted_edits: u64,
    /// Die Abschnitte beim letzten Zählen von `section_revs`.
    counted_sections: PluginSections,
}

impl DocTab {
    fn new(id: u64, name: String, state: AppState) -> DocTab {
        let edits = state.document.edit_count();
        // Die Abschnitte, mit denen der Tab beginnt, sind der Ausgangsstand: Das erste
        // `sync_rev` zählt sie nicht als Änderung.
        let counted_sections = state.document.plugin_sections().clone();
        let (history, tracker) = fresh_history(&state);
        DocTab {
            id,
            state,
            dialog: None,
            feature_dialog: None,
            blend_dialog: None,
            construct_dialog: None,
            ucs_dialog: None,
            export_dialog: None,
            import_dialog: None,
            step_import_dialog: None,
            dxf_dialog: None,
            svg_dialog: None,
            canvas_dialog: None,
            drawing_dialog: None,
            parameter_dialog: None,
            measure_dialog: None,
            material_dialog: None,
            appearance_dialog: None,
            properties_dialog: None,
            com_dialog: None,
            select_size: None,
            select_name: None,
            select_boundary: None,
            select_seed: None,
            interference_dialog: None,
            section_dialog: None,
            zebra_dialog: None,
            curvature_map_dialog: None,
            min_radius_dialog: None,
            iso_dialog: None,
            comb_dialog: None,
            draft_dialog: None,
            access_dialog: None,
            name,
            path: None,
            store: None,
            source_dir: None,
            based_on: None,
            read_only: false,
            pending_autosave: None,
            keep_autosave: false,
            history,
            tracker,
            sketch_doc: SketchDocSteps::default(),
            autosaved_edits: edits,
            autosave_written: false,
            last_autosave: Instant::now(),
            reshape_due: true,
            plugin_undone: BTreeSet::new(),
            history_jumped: false,
            compound_build: None,
            plugin_pending: BTreeSet::new(),
            model_rev: 0,
            section_revs: std::sync::Arc::new(std::collections::HashMap::new()),
            counted_edits: edits,
            counted_sections,
        }
    }

    /// Zählt Änderungen, die noch kein Schritt sind (Geste, offenes Eingabefeld): Die Plug-ins
    /// sehen sie schon, also muss `document.state` sie auch zeigen. Läuft vor jedem Bereitlegen des
    /// Tabs. Ein Zähler mehr als nötig schadet nie, ein fehlender schon.
    pub(crate) fn sync_rev(&mut self) {
        let edits = self.state.document.edit_count();
        let sections = self.state.document.plugin_sections();
        // Eine Kennung, die in beiden Ständen steht, zählt einmal (daher die Menge).
        let changed: BTreeSet<String> = self
            .counted_sections
            .keys()
            .chain(sections.keys())
            .filter(|id| self.counted_sections.get(*id) != sections.get(*id))
            .cloned()
            .collect();
        if edits == self.counted_edits && changed.is_empty() {
            return;
        }
        self.model_rev += 1;
        if !changed.is_empty() {
            let revs = std::sync::Arc::make_mut(&mut self.section_revs);
            for id in changed {
                *revs.entry(id).or_insert(0) += 1;
            }
        }
        self.counted_edits = edits;
        self.counted_sections = self.state.document.plugin_sections().clone();
    }

    /// Ein übernommenes `commit` ist im Tab gescheitert oder blieb ohne Änderung, der Dienst hat
    /// es aber schon gezählt: Der Tab zählt nach, damit die Zähler nie rückwärts laufen.
    pub(crate) fn count_lost_commit(&mut self, plugin: &str) {
        self.model_rev += 1;
        *std::sync::Arc::make_mut(&mut self.section_revs)
            .entry(plugin.to_string())
            .or_insert(0) += 1;
    }

    /// Zählt eine Änderung des Dokuments: `model_rev` immer, `section_revs` für jedes Plug-in, dessen
    /// Abschnitt jetzt anders ist als in `before`. Liefert diese Plug-ins. Die einzige Stelle, an
    /// der die Zähler wachsen; aufgerufen nach jedem Eintrag in den Verlauf, nach Rückgängig und
    /// Wiederholen und nach dem Ersetzen des Stands.
    fn count_change(&mut self, before: &PluginSections) -> Vec<String> {
        self.model_rev += 1;
        let now = self.state.document.plugin_sections();
        // Eine Kennung, die in beiden Ständen steht, zählt einmal (daher die Menge).
        let changed: BTreeSet<String> = before
            .keys()
            .chain(now.keys())
            .filter(|id| before.get(*id) != now.get(*id))
            .cloned()
            .collect();
        if !changed.is_empty() {
            let revs = std::sync::Arc::make_mut(&mut self.section_revs);
            for id in &changed {
                *revs.entry(id.clone()).or_insert(0) += 1;
            }
        }
        self.counted_edits = self.state.document.edit_count();
        self.counted_sections = self.state.document.plugin_sections().clone();
        changed.into_iter().collect()
    }

    /// Gibt dem Tab die Schriftliste und setzt, wenn fällig, seine Texte neu (Spec G4). Am Ende
    /// eines Bildes nach [`DocTab::observe_history`]. Das Neusetzen ist nie ein
    /// Rückgängig-Schritt: Bleibt die Form gleich, ändert sich nichts (kein „●“); ändert sie sich
    /// (fehlende oder andere Schrift), nimmt der Verlauf den neuen Stand ohne Schritt als
    /// aktuelles Bild, und der Tab gilt als geändert, weil Speichern sonst etwas anderes schriebe,
    /// als zu sehen ist.
    ///
    /// Es wartet, solange eine Skizze offen ist (ihr Entwurf ist eine Kopie, die beim Beenden
    /// zurückgeschrieben wird) und solange eine Änderung noch kein Schritt ist (Geste läuft).
    ///
    /// `true`, wenn das Bild dieses Durchgangs veraltet ist, weil es danach läuft: Der Tab hat die
    /// Liste gerade bekommen (der Abschnitt „Text“ wartet nicht mehr), seine Texte sind neu gesetzt
    /// oder eine Warnung hat sich geändert (fehlende Schrift, Text ließ sich nicht setzen).
    pub(crate) fn apply_fonts(
        &mut self,
        fonts: &std::sync::Arc<planora_text::FontLibrary>,
    ) -> bool {
        let mut stale = false;
        if self.state.fonts().is_none() {
            self.state.set_fonts(fonts.clone());
            stale = true;
        }
        // Parameter im Text (Skizzen 11b): Nach einer Änderung der Parametertabelle zeigen die
        // Texte neue Werte.
        if std::mem::take(&mut self.state.texts_due) {
            self.reshape_due = true;
        }
        if !self.reshape_due
            || self.state.sketch_session.is_some()
            || self.tracker.is_pending(self.state.document.edit_count())
        {
            return stale;
        }
        self.reshape_due = false;
        // Eine neue Version einer Skizze heißt: neu gesetzt oder neue Warnung (`reshape_texts` im
        // Dokument).
        let versions = feature_versions(&self.state.document);
        let reshaped = self.state.reshape_texts();
        stale |= feature_versions(&self.state.document) != versions;
        if !reshaped {
            return stale;
        }
        // Neuer Zählerstand ohne Schritt, wie nach dem Zurückladen; das Bild des Verlaufs ist ab
        // jetzt der neu gesetzte Stand (Rückgängig kehrt dorthin zurück, nicht zur alten Form).
        self.tracker.reset(self.state.document.edit_count());
        // Kein Schritt: Ein gemerkter Name gälte sonst für den nächsten, fremden Schritt.
        self.state.undo_label_hint = None;
        let snapshot = self.state.snapshot();
        let bytes = snapshot_bytes(&snapshot);
        self.history.replace_current(snapshot, bytes);
        // Die Texte sind neu gesetzt: eine Änderung des Dokuments, nicht der Abschnitte.
        self.model_rev += 1;
        crate::diag::info("Texts reshaped with the fonts of this computer");
        true
    }

    /// Ungespeicherte Änderungen (R7): die offene Skizze weicht vom Dokument ab (bloßes Öffnen
    /// zählt nicht, wie Fusion), eine Änderung ist noch kein Schritt (auch vor dem ersten Bild
    /// danach und während einer Geste), oder der aktuelle Schritt ist nicht der gespeicherte.
    /// Schreibgeschützte Ansichten sind nie „geändert“.
    pub fn is_dirty(&self) -> bool {
        !self.read_only
            && (self.state.sketch_draft_changed()
                || self.tracker.is_pending(self.state.document.edit_count())
                || !self.history.is_saved())
    }

    pub fn title(&self) -> String {
        match (self.read_only, self.based_on) {
            (true, Some(n)) => format!("{} · v{n}", self.name),
            _ => self.name.clone(),
        }
    }

    /// Versionsbaum zum Anzeigen: aus dem Speicher des Tabs, sonst (Ansicht) frisch gelesen.
    pub fn version_info(&self) -> Option<DocumentInfo> {
        match (&self.store, &self.source_dir) {
            (Some(s), _) => Some(s.info().clone()),
            (None, Some(dir)) => peek(dir).ok().map(|(i, _)| i),
            _ => None,
        }
    }

    /// Darf die Autosicherungsdatei dieses Tabs geschrieben oder gelöscht werden?
    fn owns_autosave(&self) -> bool {
        self.pending_autosave.is_none() && !self.keep_autosave
    }

    /// Der Stand ist gespeichert: offene Änderungen werden zuerst ein Schritt, dann merkt sich
    /// der Verlauf diesen Schritt als gespeichert (R7). Der Verlauf bleibt erhalten.
    fn mark_clean(&mut self) {
        self.observe_history(false);
        self.history.mark_saved();
        self.autosaved_edits = self.state.document.edit_count();
        self.autosave_written = false;
    }

    /// Löscht eine selbst geschriebene Autosicherung, wenn der Tab wieder sauber ist (etwa nach
    /// Rückgängig bis zum gespeicherten Stand): Sie hielte einen zurückgenommenen Stand fest und
    /// würde beim nächsten Öffnen angeboten. Der saubere Stand liegt als Version auf der Platte.
    /// Fremde oder unlesbare Sicherungen (Angebot offen, `keep_autosave`) bleiben.
    fn drop_stale_autosave(&mut self) {
        if !self.autosave_written || self.read_only || !self.owns_autosave() || self.is_dirty() {
            return;
        }
        if let Some(store) = &self.store {
            store.discard_autosave();
        }
        self.autosave_written = false;
        self.autosaved_edits = self.state.document.edit_count();
    }

    /// „Verwerfen“ im Dialog „Änderungen speichern?“ (Handtest Skizzen 8, B5, Dennis): Die
    /// Autosicherung dieses Tabs wird mit verworfen, sonst böte der nächste Start den verworfenen
    /// Stand wieder an. Fremde oder unlesbare Sicherungen (Angebot offen, `keep_autosave`) und
    /// schreibgeschützte Ansichten bleiben unberührt.
    fn discard_own_autosave(&mut self) {
        if self.read_only || !self.owns_autosave() {
            return;
        }
        if let Some(store) = &self.store {
            store.discard_autosave();
        }
        self.autosave_written = false;
    }

    // ---- Rückgängig und Wiederholen --------------------------------------------------

    /// Am Ende eines Bildes (R3, R4): Hat sich das Dokument geändert und läuft keine Geste
    /// (Maustaste gedrückt, Eingabefeld aktiv) mehr, wird die Änderung ein Schritt – außer das
    /// neue Bild gleicht dem letzten (etwa „angelegt und wieder entfernt“). Ob sich etwas
    /// geändert hat, entscheidet zuerst der Änderungszähler (in beide Richtungen, ohne Verlass
    /// auf Steigen); nur dann entsteht ein Bild. So bildet auch ein Dokument, dessen Bild nie
    /// sich selbst gleicht (eine Zahl „keine Zahl“), ohne Änderung keine Schritte. Danach die
    /// offene Skizze in ihrem eigenen Verlauf (R10, [`AppState::observe_sketch`]); das
    /// Dokument selbst ändert sich während der Skizze kaum (Anlegen im selben Bild, Löschen).
    ///
    /// Der Hinweis `state.info` („Rückgängig: …“) endet hier, sobald ein neuer Schritt entsteht
    /// (im Dokument oder in der Skizze) oder eine Meldung in `state.message` steht.
    pub fn observe_history(&mut self, gesture: bool) {
        self.settle_edit_marker();
        // Stand des Bildes für die Sperre des Umordnens (Spec §4.4); die Leiste setzt ihn vor dem
        // Zeichnen noch einmal.
        self.state.dialog_open = self.dialog_open();
        let steps = |t: &DocTab| {
            (
                t.history.current_id(),
                t.state.sketch_history().map(|h| h.current_id()),
            )
        };
        let before = steps(self);
        if !self.in_sketch() {
            self.sketch_doc = SketchDocSteps::default();
        }
        self.observe_document(gesture);
        self.observe_open_sketch(gesture);
        let new_step = steps(self) != before;
        // Ein Hinweis zur gerade entstehenden Änderung überlebt genau ihren Schritt.
        let kept = new_step && std::mem::take(&mut self.state.info_outlives_step);
        if (new_step && !kept) || self.state.message.is_some() {
            self.state.info = None;
            self.state.info_outlives_step = false;
        }
    }

    fn observe_document(&mut self, gesture: bool) {
        // Ein Befehl, dessen Verbund-Körper noch im Hintergrund entstehen, ist noch kein Schritt:
        // Bricht der Nutzer den Bau ab, wird er zurückgenommen ([`crate::compound_build`]).
        if self.compound_build.is_some() {
            return;
        }
        // Während einer Bearbeitung mit Markersprung (Spec §4.10) entsteht kein Schritt: Das
        // Nachrechnen der übersprungenen Schritte ist noch keine Änderung. Die offene Änderung
        // bleibt offen (der Zähler wird nicht übernommen) und wird nach dem Bestätigen genau ein
        // Schritt; ein Abbrechen stellt das Bild vor dem Öffnen wieder her
        // ([`crate::state::AppState::end_edit_marker`]).
        // Ausgenommen sind Namen und Beiwerk ([`DocTab::observe_labels`]).
        let cuts = std::mem::take(&mut self.state.step_cuts);
        if self.state.edit_marker.is_some() {
            self.observe_labels(cuts, gesture);
            return;
        }
        for cut in cuts {
            self.record_document(cut.state, None);
        }
        if !self
            .tracker
            .observe(self.state.document.edit_count(), gesture)
        {
            return;
        }
        // Ein Name vom Befehl selbst (etwa „Kalibrieren“) gilt genau für diesen Schritt.
        let hint = self.state.undo_label_hint.take();
        self.record_document(self.state.snapshot(), hint);
    }

    /// Macht aus dem Stand `after` einen Schritt des Dokuments, wenn er vom letzten abweicht.
    fn record_document(&mut self, after: Snapshot, hint: Option<fn() -> String>) {
        if after.same_content(self.history.current()) {
            return;
        }
        // Lässt der Schritt das Modell in Ruhe, nimmt ihn Rückgängig auch bei offener Skizze zurück.
        let sketch = self.state.sketch_history().map(|h| h.current_id());
        let sketch = sketch
            .filter(|_| self.in_sketch() && self.history.current().differs_only_in_labels(&after));
        let name = |s: &Self| match hint {
            Some(h) => h(),
            None => describe_change(s.history.current(), &after),
        };
        let label = name(self);
        crate::diag::step(&crate::diag::in_english(|| name(self)));
        let bytes = step_bytes(self.history.current(), &after);
        let before = self.history.current().plugin_sections.clone();
        self.history.record(after, bytes, label);
        self.count_change(&before);
        if let Some(sketch) = sketch {
            let doc = self.history.current_id();
            self.sketch_doc.done.push(SketchDocStep { doc, sketch });
            self.sketch_doc.undone.clear();
            self.state.discard_sketch_redo();
        }
    }

    /// Während einer Bearbeitung mit Markersprung: Ein Umbenennen und, bei offener Skizze, jede
    /// andere Änderung, die das Modell in Ruhe lässt, wird sofort ein eigener Schritt, der von der
    /// Bearbeitung nichts enthält. Alles Übrige wartet auf ihr Ende.
    fn observe_labels(&mut self, cuts: Vec<crate::state::StepCut>, gesture: bool) {
        for cut in cuts {
            if let Some(from) = cut.renamed_from {
                self.record_labels(&from, &cut.state);
            }
        }
        let count = self.state.document.edit_count();
        if gesture || !self.in_sketch() || self.sketch_doc.seen == Some(count) {
            return;
        }
        self.sketch_doc.seen = Some(count);
        let now = self.state.snapshot();
        let from = self.state.edit_jumped().cloned();
        if let Some(from) = from.filter(|f| f.differs_only_in_labels(&now)) {
            self.record_labels(&from, &now);
        }
    }

    fn record_labels(&mut self, from: &Snapshot, to: &Snapshot) {
        let mut after = self.history.current().clone();
        after.carry_labels(from, to);
        self.state.carry_into_edit(from, to);
        self.record_document(after, None);
    }

    /// Die offene Skizze in ihrem Verlauf. Ein neuer Schritt dort beendet, was am Dokument zu
    /// wiederholen wäre; ein ersetztes Bild behält seinen Platz in der Reihenfolge.
    fn observe_open_sketch(&mut self, gesture: bool) {
        let id = |t: &Self| t.state.sketch_history().map(|h| h.current_id());
        let replacing = self
            .state
            .sketch_session
            .as_ref()
            .is_some_and(|se| se.replace_step);
        let before = id(self);
        self.state.observe_sketch(gesture);
        let (Some(before), Some(after)) = (before, id(self)) else {
            return;
        };
        if before == after {
            return;
        }
        if replacing {
            for m in &mut self.sketch_doc.done {
                if m.sketch == before {
                    m.sketch = after;
                }
            }
        } else if !self.sketch_doc.undone.is_empty() {
            self.sketch_doc.undone.clear();
            while self.history.redo_len() > 0 {
                self.history.discard_redo();
            }
        }
    }

    /// Ist bei offener Skizze ein Schritt des Dokuments an der Reihe (Rückgängig, wenn `back`,
    /// sonst Wiederholen)?
    fn document_step_next(&self, back: bool) -> bool {
        let Some(sketch) = self.state.sketch_history().map(|h| h.current_id()) else {
            return false;
        };
        if !self.in_sketch() || self.state.sketch_busy() {
            return false;
        }
        if back {
            let last = self.sketch_doc.done.last();
            last.is_some_and(|m| m.sketch == sketch && m.doc == self.history.current_id())
        } else {
            let next = self.sketch_doc.undone.last();
            next.is_some_and(|m| m.sketch == sketch) && self.history.redo_len() > 0
        }
    }

    /// Nimmt bei offener Skizze den Dokumentschritt zurück, der an der Reihe ist, oder stellt ihn
    /// wieder her ([`DocTab::document_step_next`]). Die Skizze bleibt offen.
    fn jump_document_step(&mut self, back: bool) -> Result<(), String> {
        let target = if back {
            self.history.peek_undo()
        } else {
            self.history.peek_redo()
        };
        let Some(target) = target.cloned() else {
            return Err(nothing_to_undo());
        };
        let from = self.history.current().clone();
        let before = self.state.document.plugin_sections().clone();
        match self.state.apply_labels(&from, &target) {
            Ok(true) => {}
            Ok(false) | Err(_) => {
                self.sketch_doc = SketchDocSteps::default();
                let text = if back { undo_failed() } else { redo_failed() };
                self.state.message = Some(text.clone());
                return Err(text);
            }
        }
        let steps = &mut self.sketch_doc;
        if back {
            self.history.commit_undo();
            steps.undone.extend(steps.done.pop());
        } else {
            self.history.commit_redo();
            steps.done.extend(steps.undone.pop());
        }
        let count = self.state.document.edit_count();
        steps.seen = Some(count);
        // In einer Bearbeitung mit Markersprung bleibt deren Änderung offen.
        if self.state.edit_marker.is_none() {
            self.tracker.reset(count);
        }
        self.state.undo_label_hint = None;
        self.note_plugin_changes(&before);
        self.reload_parameter_dialog();
        Ok(())
    }

    /// Warum ein Plug-in das Dokument dieses Tabs gerade nicht ändern darf (`None`: es darf):
    /// alte Version, Export schreibt, ein Wahlmodus läuft oder eine Skizze ist offen (deren
    /// Verlauf hat dann Vorrang, R10).
    pub(crate) fn plugin_block(&self) -> Option<String> {
        self.plugin_block_base().or_else(|| self.edit_block(None))
    }

    /// Wie [`Self::plugin_block`], für das Plug-in `plugin`: Das Plug-in, dessen Körper gerade
    /// bearbeitet wird, darf schreiben (Ruling F3).
    pub(crate) fn plugin_block_for(&self, plugin: &str) -> Option<String> {
        self.plugin_block_base()
            .or_else(|| self.edit_block(Some(plugin)))
    }

    /// Die Sperren ohne die Bearbeitung: alte Version, Export, Wahlmodus, offene Skizze.
    pub(crate) fn plugin_block_base(&self) -> Option<String> {
        self.history_locked()
            .or_else(|| self.in_sketch().then(|| tr!("plugin-doc-sketch-open")))
    }

    /// Steht der Marker für eine Bearbeitung (Spec §4.10), schreibt kein Plug-in in die Liste:
    /// Es fügte sonst am vorübergehenden Marker mitten ein (Ruling F3). Ausgenommen ist der
    /// Besitzer des bearbeiteten Plug-in-Körpers (`plugin`).
    pub(crate) fn edit_block(&self, plugin: Option<&str>) -> Option<String> {
        self.state.edit_marker?;
        if let (Some(p), Some(owner)) = (plugin, self.edit_owner())
            && p == owner
        {
            return None;
        }
        Some(tr!("plugin-doc-editing"))
    }

    /// Der Besitzer des Plug-in-Körpers, der gerade bearbeitet wird (sonst `None`).
    pub(crate) fn edit_owner(&self) -> Option<String> {
        let e = self.state.edit_marker?;
        self.state
            .document
            .plugin_body(e.step)
            .map(|b| b.owner.clone())
    }

    /// Beendet eine Bearbeitung (Spec §4.10), deren Fenster oder Skizze nicht mehr offen ist –
    /// gleich auf welchem Weg es schloss (OK, Abbrechen, Esc, ein anderes Fenster). Läuft am
    /// Anfang jedes Beobachtens des Verlaufs, also am Ende jedes Bilds. Plug-in-Körper enden über
    /// [`crate::plugin_bodies::settle_edits`].
    pub fn settle_edit_marker(&mut self) {
        self.close_left_edit();
        let Some(e) = self.state.edit_marker else {
            return;
        };
        let s = &self.state;
        if s.document.plugin_body(e.step).is_some() {
            return;
        }
        let open = s.open_sketch_id() == Some(e.step)
            || s.edit_request == Some(e.step)
            || self
                .feature_dialog
                .as_ref()
                .is_some_and(|d| d.feature() == e.step)
            || self
                .construct_dialog
                .as_ref()
                .is_some_and(|d| d.editing() == Some(e.step))
            || self
                .ucs_dialog
                .as_ref()
                .is_some_and(|d| d.editing() == Some(e.step))
            || s.editing_body_step() == Some(e.step)
            || self
                .canvas_dialog
                .as_ref()
                .is_some_and(|d| d.edit == Some(e.step));
        if !open {
            self.state.end_edit_marker();
        }
    }

    /// Ein eingebautes Bearbeiten-Fenster mit Markersprung (Spec §4.10) ist offen: Fenster eines
    /// Features, einer Konstruktionsebene oder einer Leinwand. Plug-in-Körper und offene Skizzen
    /// zählen nicht (eigene Wege).
    pub fn edit_window_open(&self) -> bool {
        let Some(e) = self.state.edit_marker else {
            return false;
        };
        let s = &self.state;
        if s.document.plugin_body(e.step).is_some() || s.open_sketch_id() == Some(e.step) {
            return false;
        }
        s.edit_request == Some(e.step)
            || self
                .feature_dialog
                .as_ref()
                .is_some_and(|d| d.feature() == e.step)
            || self
                .construct_dialog
                .as_ref()
                .is_some_and(|d| d.editing() == Some(e.step))
            || self
                .ucs_dialog
                .as_ref()
                .is_some_and(|d| d.editing() == Some(e.step))
            || s.editing_body_step() == Some(e.step)
            || self
                .canvas_dialog
                .as_ref()
                .is_some_and(|d| d.edit == Some(e.step))
    }

    /// Strg+Z bei offenem Bearbeiten-Fenster (Spec §4.10, wie Fusion: Rückgängig bricht zuerst
    /// den laufenden Befehl ab): schließt das Fenster wie „Abbrechen“, der Marker kehrt zurück,
    /// kein Schritt entsteht. `true`, wenn eines offen war.
    pub fn cancel_edit_window(&mut self) -> bool {
        if !self.edit_window_open() {
            return false;
        }
        self.feature_dialog = None;
        self.close_construct_dialog();
        if let Some(mut d) = self.canvas_dialog.take() {
            d.cancel();
            CanvasDialog::finish(&mut self.state);
        }
        self.state.edit_request = None;
        self.state.end_edit_marker();
        true
    }

    /// Übernimmt das `commit` eines Plug-ins als genau einen Rückgängig-Schritt namens `label`:
    /// seinen Abschnitt (`None`: unverändert, `Some(None)`: entfernen) und seine Körper
    /// ([`planora_feature::Document::apply_plugin_bodies`], `owner_name` ist der Name des
    /// Plug-ins). Eine offene Änderung wird vorher ihr eigener Schritt. Bei Fehler bleibt das
    /// Dokument unverändert (alles oder nichts).
    pub(crate) fn apply_plugin_commit(
        &mut self,
        plugin: &str,
        owner_name: &str,
        section: Option<Option<PluginSection>>,
        bodies: Vec<PluginBodyOp>,
        label: String,
    ) -> Result<bool, String> {
        self.apply_plugin_step(plugin, owner_name, section, bodies, label, false)
    }

    /// Entfernt die Daten von `plugin` als einen Rückgängig-Schritt, auch beschädigte oder
    /// gesperrte Abschnitte („Daten entfernen …“ für ein fehlendes Plug-in oder beschädigte
    /// Daten eines installierten Plug-ins).
    pub(crate) fn discard_plugin_data(
        &mut self,
        plugin: &str,
        label: String,
    ) -> Result<(), String> {
        self.apply_plugin_step(plugin, plugin, Some(None), Vec::new(), label, true)
            .map(|_| ())
    }

    /// Gemeinsamer Weg von [`Self::apply_plugin_commit`] und [`Self::discard_plugin_data`].
    /// Liefert `true`, wenn ein Schritt entstand (und der Tab ihn gezählt hat, siehe
    /// [`Self::count_change`]); `false`, wenn der Stand schon gleich war.
    fn apply_plugin_step(
        &mut self,
        plugin: &str,
        owner_name: &str,
        section: Option<Option<PluginSection>>,
        bodies: Vec<PluginBodyOp>,
        label: String,
        force: bool,
    ) -> Result<bool, String> {
        if let Some(why) = self.plugin_block_for(plugin) {
            return Err(why);
        }
        self.observe_history(false);
        let doc = &mut self.state.document;
        let changed_section = section.is_some();
        match section {
            Some(Some(s)) => doc
                .set_plugin_section(plugin, s)
                .map_err(|e| e.to_string())?,
            Some(None) if force => doc.discard_plugin_section(plugin),
            Some(None) => doc
                .remove_plugin_section(plugin)
                .map_err(|e| e.to_string())?,
            None => {}
        }
        if !bodies.is_empty() {
            if let Err(e) = doc.apply_plugin_bodies(plugin, owner_name, bodies) {
                // Alles oder nichts: auch der Abschnitt geht auf den Stand vor dem Schritt.
                // Scheitert auch das, bleibt der Grund der Körper die Meldung; der Zähler der
                // offenen Änderung folgt dem Dokument, wie es jetzt ist.
                if changed_section {
                    let back = self.history.current().clone();
                    let _ = self.state.restore_document(back);
                    self.tracker.reset(self.state.document.edit_count());
                }
                return Err(e.to_string());
            }
            // Körperliste, Netze und Szene aus dem neuen Stand.
            self.state.refresh();
        }
        // Das Ergebnis des bearbeitenden Plug-ins bestätigt das Bearbeiten (Spec §4.10, Ruling
        // F2): Der Marker kehrt vor dem Bild zurück, damit das Nachrechnen der späteren Schritte
        // (etwa eine Skizze auf dem neuen Körper) in diesem einen Schritt liegt.
        if self.edit_owner().as_deref() == Some(plugin) {
            self.state.end_edit_marker();
        }
        self.tracker.reset(self.state.document.edit_count());
        self.state.undo_label_hint = None;
        let after = self.state.snapshot();
        if after.same_content(self.history.current()) {
            return Ok(false);
        }
        crate::diag::step(&label);
        let bytes = step_bytes(self.history.current(), &after);
        let before = self.history.current().plugin_sections.clone();
        self.history.record(after, bytes, label);
        self.count_change(&before);
        Ok(true)
    }

    /// Steht der Tab noch auf dem Stand beim Öffnen (kein Schritt, nichts Offenes)? Dann ersetzt
    /// eine nachgeholte Umstellung diesen Stand, statt einen Schritt anzulegen. Schreibgeschützte
    /// Ansichten haben keinen Verlauf und zählen immer so.
    fn at_opening_state(&self) -> bool {
        self.read_only
            || (self.history.undo_len() == 0
                && self.history.redo_len() == 0
                && !self.tracker.is_pending(self.state.document.edit_count()))
    }

    /// Muss eine nachgeholte Umstellung warten? Ja, wenn sie ein Schritt würde und sich der Tab
    /// gerade nicht ändern lässt (offene Skizze, Wahlmodus, Export).
    pub(crate) fn plugin_upgrade_waits(&self) -> bool {
        !self.at_opening_state() && self.plugin_block().is_some()
    }

    /// Sperrt den ungesperrten Abschnitt `plugin` vor einer Umstellung nach einem Update des
    /// Plug-ins: Der Stand davor (Ziel von Rückgängig) ist dann wie beim Öffnen gesperrt, nicht
    /// ungesperrt im alten Schema. Kein Schritt; das Bild des Verlaufs trägt die Sperre.
    pub(crate) fn lock_plugin_section(&mut self, plugin: &str, target: u32) {
        self.observe_history(false);
        let doc = &mut self.state.document;
        let Some(old) = doc.plugin_section(plugin).filter(|s| !s.read_only).cloned() else {
            return;
        };
        let mut locked = (*old).clone();
        locked.read_only = true;
        doc.discard_plugin_section(plugin);
        if doc.set_plugin_section(plugin, locked).is_err() {
            let _ = doc.set_plugin_section(plugin, (*old).clone());
        }
        self.tracker.reset(self.state.document.edit_count());
        let snapshot = self.state.snapshot();
        let bytes = snapshot_bytes(&snapshot);
        self.history.replace_current(snapshot, bytes);
        self.lock_past_sections(plugin, target);
    }

    /// Sperrt in allen älteren Bildern des Verlaufs den Abschnitt `plugin`, wenn er ein Schema
    /// unter `target` trägt (unabhängig vom aktuellen Stand): Ein Plug-in mit neuem Schema bekommt
    /// nach Rückgängig oder Wiederholen nie ungesperrte Bytes im alten Schema. Kein Schritt; die
    /// Bilder teilen weiter ihren `Arc`.
    pub(crate) fn lock_past_sections(&mut self, plugin: &str, target: u32) {
        let mut done: Vec<(std::sync::Arc<PluginSection>, std::sync::Arc<PluginSection>)> =
            Vec::new();
        self.history.for_each_past_state(|snap| {
            let Some(s) = snap.plugin_sections.get_mut(plugin) else {
                return;
            };
            if s.read_only || s.schema >= target {
                return;
            }
            let new = match done.iter().find(|(o, _)| std::sync::Arc::ptr_eq(o, s)) {
                Some((_, n)) => n.clone(),
                None => {
                    let mut l = (**s).clone();
                    l.read_only = true;
                    let n = std::sync::Arc::new(l);
                    done.push((s.clone(), n.clone()));
                    n
                }
            };
            *s = new;
        });
    }

    /// Setzt den umgestellten Abschnitt `new` an die Stelle des gesperrten alten. Auf dem Stand
    /// beim Öffnen wird dieser ersetzt (Dokument gilt als geändert), sonst entsteht ein
    /// Rückgängig-Schritt `label`. Bei Fehler bleibt der alte Abschnitt.
    pub(crate) fn apply_plugin_upgrade(
        &mut self,
        plugin: &str,
        new: PluginSection,
        label: String,
    ) -> Result<(), String> {
        let base = self.at_opening_state();
        if !base {
            if let Some(why) = self.plugin_block() {
                return Err(why);
            }
            self.observe_history(false);
        }
        let doc = &mut self.state.document;
        let old = doc.plugin_section(plugin).cloned();
        doc.discard_plugin_section(plugin);
        if let Err(e) = doc.set_plugin_section(plugin, new) {
            if let Some(o) = old {
                // Ein gesperrter, geladener Abschnitt lässt sich wieder einsetzen.
                let _ = doc.set_plugin_section(plugin, (*o).clone());
            }
            self.tracker.reset(self.state.document.edit_count());
            return Err(e.to_string());
        }
        self.tracker.reset(self.state.document.edit_count());
        self.state.undo_label_hint = None;
        let after = self.state.snapshot();
        let before = self.history.current().plugin_sections.clone();
        if base {
            let bytes = snapshot_bytes(&after);
            self.history.replace_current(after, bytes);
            if !self.read_only {
                self.history.forget_saved();
            }
        } else {
            crate::diag::step(&label);
            let bytes = step_bytes(self.history.current(), &after);
            self.history.record(after, bytes, label);
        }
        self.count_change(&before);
        Ok(())
    }

    /// Merkt die Plug-ins, deren Abschnitt sich zwischen `before` und dem jetzigen Stand
    /// unterscheidet (nach Rückgängig oder Wiederholen).
    fn note_plugin_changes(&mut self, before: &PluginSections) {
        let changed = self.count_change(before);
        self.plugin_undone.extend(changed);
    }

    /// Eine Änderung, die noch kein Schritt ist und sich vom letzten Schritt unterscheidet (sie
    /// würde beim nächsten Beobachten einer): das Bild dazu.
    fn pending_change(&self) -> Option<Snapshot> {
        if !self.tracker.is_pending(self.state.document.edit_count()) {
            return None;
        }
        let now = self.state.snapshot();
        (!now.same_content(self.history.current())).then_some(now)
    }

    /// Gemeinsame Sperren von Rückgängig und Wiederholen: alte Version, Export schreibt, ein
    /// Wahlmodus läuft (wie Fusion: Während eines Befehls ruht der Verlauf).
    fn history_locked(&self) -> Option<String> {
        if self.compound_build.is_some() {
            Some(planora_i18n::tr!("compound-build-locked"))
        } else if crate::background::running(&self.state) {
            Some(planora_i18n::tr!("background-locked"))
        } else if self.read_only {
            Some(crate::drawing_browser::read_only_hint())
        } else if self
            .export_dialog
            .as_ref()
            .is_some_and(|d| d.is_writing_file())
        {
            Some(export_writing())
        } else if self.state.pending_pick.is_some() {
            Some(pick_running())
        } else {
            None
        }
    }

    /// Die Meldung „Erst eine Ebene oder Fläche wählen …“ gilt nur, solange der Wahlmodus läuft;
    /// danach verschwindet sie (jedes Bild aufgerufen), sonst stünde sie über dem Ende hinaus.
    pub fn forget_pick_hint(&mut self) {
        if self.state.pending_pick.is_none()
            && self.state.message.as_deref() == Some(pick_running().as_str())
        {
            self.state.message = None;
        }
    }

    /// Ist eine Skizze offen? Dann wirken Rückgängig und Wiederholen auf ihren Verlauf (R10) und
    /// auf die Schritte des Dokuments, die seit dem Öffnen dazukamen und das Modell in Ruhe
    /// lassen (Umbenennen, Augen); der übrige Dokumentverlauf ruht.
    pub(crate) fn in_sketch(&self) -> bool {
        self.state.sketch_session.is_some()
    }

    /// Warum Rückgängig gerade nicht geht (`None`: es geht).
    pub fn undo_blocked(&self) -> Option<String> {
        self.history_locked().or_else(|| {
            let nothing = if self.in_sketch() {
                !self.document_step_next(true) && self.state.sketch_undo_label().is_none()
            } else {
                self.history.undo_len() == 0 && self.pending_change().is_none()
            };
            nothing.then(nothing_to_undo)
        })
    }

    /// Warum Wiederholen gerade nicht geht (`None`: es geht). Eine noch offene Änderung leert
    /// beim Übernehmen die Wiederholen-Liste; dann gibt es nichts zu wiederholen.
    pub fn redo_blocked(&self) -> Option<String> {
        self.history_locked().or_else(|| {
            let nothing = if self.in_sketch() {
                !self.document_step_next(false) && self.state.sketch_redo_label().is_none()
            } else {
                self.history.redo_len() == 0 || self.pending_change().is_some()
            };
            nothing.then(nothing_to_redo)
        })
    }

    /// Name des Schritts, den Rückgängig zurücknähme (eine noch offene Änderung zählt mit; bei
    /// offener Skizze der Schritt der Skizze).
    pub fn undo_label(&self) -> Option<String> {
        if self.document_step_next(true) {
            return self.history.undo_label().map(str::to_string);
        }
        if self.in_sketch() {
            return self.state.sketch_undo_label();
        }
        match self.pending_change() {
            Some(now) => Some(match self.state.undo_label_hint {
                Some(h) => h(),
                None => describe_change(self.history.current(), &now),
            }),
            None => self.history.undo_label().map(str::to_string),
        }
    }

    /// Name des Schritts, den Wiederholen herstellte (bei offener Skizze der Schritt der
    /// Skizze).
    pub fn redo_label(&self) -> Option<String> {
        if self.document_step_next(false) {
            return self.history.redo_label().map(str::to_string);
        }
        if self.in_sketch() {
            return self.state.sketch_redo_label();
        }
        if self.pending_change().is_some() {
            return None;
        }
        self.history.redo_label().map(str::to_string)
    }

    /// Nimmt den letzten Schritt zurück. Offene Änderungen werden vorher ein Schritt. Gelingt
    /// das Zurückladen, schließen die Fenster des Tabs (sie gehören zum alten Stand); schlägt es
    /// fehl, bleibt das Dokument, nur dieser Schritt wird verworfen und `state.message` sagt
    /// [`undo_failed`] (Spec §6a.8). Bei offener Skizze nur deren Verlauf (R10); das Dokument
    /// bleibt dann unberührt, auch wenn die Skizze nichts zurückzunehmen hat.
    pub fn undo(&mut self) -> Result<(), String> {
        if let Some(why) = self.history_locked() {
            return Err(why);
        }
        self.observe_history(false);
        if self.document_step_next(true) {
            return self.jump_document_step(true);
        }
        if self.in_sketch() {
            return if self.state.undo_sketch() {
                Ok(())
            } else {
                Err(nothing_to_undo())
            };
        }
        let Some(target) = self.history.peek_undo().cloned() else {
            return Err(nothing_to_undo());
        };
        let before = self.state.document.plugin_sections().clone();
        match self.state.restore_document(target) {
            Ok(_) => {
                self.history.commit_undo();
                self.note_plugin_changes(&before);
                self.after_jump();
                Ok(())
            }
            Err(e) => {
                self.history.discard_undo();
                self.state.message = Some(undo_failed());
                Err(e)
            }
        }
    }

    /// Macht aus den fertigen Netzen der Ansicht die Miniatur der gespeicherten Version, in einem
    /// eigenen Thread ([`crate::thumbnail_cache::store_meshes`]). Nur im Programm.
    pub(crate) fn keep_preview(&self) {
        use crate::thumbnail_cache::{ThumbKey, store_meshes};
        let (Some(store), Some(version)) = (&self.store, self.based_on) else {
            return;
        };
        let state = &self.state;
        if !state.background_on || self.read_only {
            return;
        }
        let info = store.info();
        let key = ThumbKey::new(&info.id, version, &info.active_branch, state.dark);
        let dir = store.dir().to_path_buf();
        let shown = state.bodies.iter();
        let shown = shown.filter(|b| state.document.body_shown(b.source));
        let meshes: Vec<_> = shown.map(|b| b.mesh.clone()).collect();
        let home = state.document.named_views().home.as_ref();
        let view = crate::thumbnail::ThumbView::from_home(home);
        std::thread::spawn(move || store_meshes(&dir, &key, &meshes, view));
    }

    /// Rechnet Rückgängig (`undo`) oder Wiederholen im Hintergrund ([`crate::background`]).
    /// `true`: Der Sprung ist damit erledigt oder kommt später; sonst geht es ohne weiter.
    pub(crate) fn jump_ahead(&mut self, undo: bool) -> bool {
        if !self.state.background_on || self.history_locked().is_some() || self.in_sketch() {
            return false;
        }
        self.observe_history(false);
        let target = if undo {
            self.history.peek_undo()
        } else {
            self.history.peek_redo()
        };
        let Some(target) = target.cloned() else {
            return false;
        };
        if let Some(done) = crate::background::jump(&mut self.state, undo, target) {
            done.replay(|| crate::app::jump_history(self, undo));
        }
        true
    }

    /// Stellt den zuletzt zurückgenommenen Schritt wieder her (Gegenstück zu [`DocTab::undo`];
    /// Meldung bei Fehler [`redo_failed`]; bei offener Skizze nur deren Verlauf).
    pub fn redo(&mut self) -> Result<(), String> {
        if let Some(why) = self.history_locked() {
            return Err(why);
        }
        self.observe_history(false);
        if self.document_step_next(false) {
            return self.jump_document_step(false);
        }
        if self.in_sketch() {
            return if self.state.redo_sketch() {
                Ok(())
            } else {
                Err(nothing_to_redo())
            };
        }
        let Some(target) = self.history.peek_redo().cloned() else {
            return Err(nothing_to_redo());
        };
        let before = self.state.document.plugin_sections().clone();
        match self.state.restore_document(target) {
            Ok(_) => {
                self.history.commit_redo();
                self.note_plugin_changes(&before);
                self.after_jump();
                Ok(())
            }
            Err(e) => {
                self.history.discard_redo();
                self.state.message = Some(redo_failed());
                Err(e)
            }
        }
    }

    /// Nach gelungenem Zurückladen: der neue Zählerstand ist kein Schritt; die Fenster des Tabs
    /// halten Kennungen des alten Stands und schließen.
    /// Läuft ein Vorbau von Verbund-Körpern ([`crate::compound_build`])?
    pub fn compound_build_running(&self) -> bool {
        self.compound_build.is_some()
    }

    /// Bricht einen laufenden Vorbau ab (wie „Abbrechen“ im Fenster); er endet im nächsten Bild.
    pub fn cancel_compound_build(&self) {
        if let Some(run) = &self.compound_build {
            run.cancel();
        }
    }

    /// Ist eine Änderung am Dokument noch kein Schritt (ein Befehl lief gerade)?
    pub(crate) fn command_pending(&self) -> bool {
        self.state.edit_marker.is_some()
            || self.tracker.is_pending(self.state.document.edit_count())
    }

    /// Nimmt einen Befehl ohne Schritt zurück, dessen Verbund-Bau abgebrochen wurde: zurück zum
    /// Stand `before` (dem letzten Schritt). Was dort noch zu bauen wäre, gilt als abgebrochen,
    /// damit der Bau nicht sofort von vorn beginnt.
    pub(crate) fn rollback_command(&mut self, before: planora_feature::Snapshot) {
        if self.state.restore_document(before).is_ok() {
            self.close_dialogs();
        }
        let rest = self.state.document.pending_compound_builds();
        if !rest.is_empty() {
            self.state
                .document
                .finish_compound_builds(planora_feature::PrebuiltBodies::cancelled(&rest));
            self.state.refresh_after_build();
        }
        self.tracker.reset(self.state.document.edit_count());
    }

    fn after_jump(&mut self) {
        self.history_jumped = true;
        self.tracker.reset(self.state.document.edit_count());
        // Ein gemerkter Name (etwa „Kalibrieren“) gälte sonst für den nächsten, fremden Schritt.
        self.state.undo_label_hint = None;
        // Das zurückgeladene Bild kann ungesetzte Texte halten (Schritt vor der Schriftliste).
        self.reshape_due = true;
        self.close_dialogs();
        self.reload_parameter_dialog();
    }

    /// Das Fenster „Parameter“ liest seine Zeilen neu (Entwürfe und Kennungen des alten Stands
    /// entfallen); es bleibt offen.
    fn reload_parameter_dialog(&mut self) {
        if let Some(d) = &mut self.parameter_dialog {
            d.reload(&self.state);
        }
    }

    /// Nach einer Änderung im Fenster „Parameter“: Die Änderung wird sofort ein eigener Schritt
    /// (auch wenn die Maustaste schon für ein Ziehen gedrückt ist, das sonst mit ihr zu einem
    /// Schritt verschmölze). Ein offenes Bearbeiten-Fenster schließt mit Hinweis: Seine Felder
    /// zeigten alte Werte und Formeln, „Übernehmen“ würde Formeln still verwerfen.
    pub fn after_parameter_change(&mut self) {
        self.observe_history(false);
        let edit_plane = self
            .construct_dialog
            .as_ref()
            .is_some_and(|d| d.editing().is_some())
            || self
                .ucs_dialog
                .as_ref()
                .is_some_and(|d| d.editing().is_some())
            || self.state.editing_body_step().is_some();
        if self.feature_dialog.take().is_some() || edit_plane {
            if edit_plane {
                self.close_construct_dialog();
            }
            self.state.info = Some(crate::parameter_dialog::dialog_closed());
        }
        // Das Bearbeiten-Fenster ist zu: Der Marker kehrt zurück (Ruling F1).
        self.settle_edit_marker();
    }

    /// Schließt die Fenster „Konstruktionsgeometrie“, „Benutzerkoordinatensystem (BKS)“,
    /// „Verschieben/Kopieren“, „Ausrichten“ und „Maßstab“ (falls offen) und gibt Ansicht und
    /// Browser wieder frei; es bleibt nichts zurück.
    pub fn close_construct_dialog(&mut self) {
        if self.construct_dialog.take().is_some() {
            ConstructDialog::finish(&mut self.state);
        }
        if self.ucs_dialog.take().is_some() {
            UcsDialog::finish(&mut self.state);
        }
        if self.state.move_dialog.take().is_some() {
            MoveDialog::finish(&mut self.state);
        }
        if self.state.align_dialog.take().is_some() {
            AlignDialog::finish(&mut self.state);
        }
        if self.state.scale_dialog.take().is_some() {
            ScaleDialog::finish(&mut self.state);
        }
    }

    /// Schließt „DXF einfügen“, „SVG einfügen“ und „Leinwand“ samt Vorschau und Griffen.
    pub(crate) fn close_insert_dialogs(&mut self) {
        if self.dxf_dialog.take().is_some() {
            DxfDialog::finish(&mut self.state);
        }
        if self.svg_dialog.take().is_some() {
            SvgDialog::finish(&mut self.state);
        }
        if self.canvas_dialog.take().is_some() {
            CanvasDialog::finish(&mut self.state);
        }
    }

    /// Schließt ein Fenster „Bohrung“ zum Anlegen: Seine Punktwahl nähme den Fenstern
    /// „Konstruktionsgeometrie“ und „BKS“ die Klicks in der Ansicht weg.
    pub fn close_hole_dialog(&mut self) {
        if matches!(self.dialog, Some(CreateDialog::Hole(_))) {
            self.dialog = None;
            crate::extrude_dialog::ExtrudeForm::finish(&mut self.state);
        }
    }

    /// Schließt das Fenster „Verrunden“/„Fase“ samt Kantenmarkierung (ein Ebenen-Fenster
    /// übernimmt die Klicks in der Ansicht; beide gleichzeitig gibt es nicht).
    pub fn close_blend_dialog(&mut self) {
        if let Some(d) = self.blend_dialog.take() {
            d.finish(&mut self.state);
        }
        self.state.edge_picking = false;
        self.state.clear_edge_marks();
    }

    /// Läuft ein Wahlmodus ([`crate::state::PendingPick`]), schließen ein Ebenen-Fenster, das
    /// Fenster „Verrunden“/„Fase“ und ein Fenster mit Profilwahl (Extrudieren, Drehen; neu oder
    /// beim Bearbeiten): Sie wählen sonst in derselben Ansicht. Wer eines dieser Fenster öffnet,
    /// beendet umgekehrt den Wahlmodus.
    pub fn exclude_pick_modes(&mut self) {
        let new_sketch = matches!(
            self.state.pending_pick,
            Some(crate::state::PendingPick::NewSketch)
        );
        if self.state.calibrate.is_some() || new_sketch {
            // „Kalibrieren“ klickt auf die Leinwand selbst, „Skizze erstellen“ wählt eine Ebene
            // im Bild: Fenster mit Vorschau und Griffen in der Ansicht schließen ebenso.
            if self.dxf_dialog.take().is_some() {
                DxfDialog::finish(&mut self.state);
            }
            if self.svg_dialog.take().is_some() {
                SvgDialog::finish(&mut self.state);
            }
            if self.canvas_dialog.take().is_some() {
                CanvasDialog::finish(&mut self.state);
            }
        } else if self.state.pending_pick.is_none() {
            return;
        }
        self.close_construct_dialog();
        if self.blend_dialog.is_some() {
            self.close_blend_dialog();
        }
        if self
            .dialog
            .as_ref()
            .is_some_and(CreateDialog::picks_in_view)
        {
            self.dialog = None;
            crate::extrude_dialog::ExtrudeForm::finish(&mut self.state);
        }
        if self
            .feature_dialog
            .as_ref()
            .is_some_and(FeatureDialog::picks_profiles)
        {
            self.feature_dialog = None;
        }
        self.state.profile_pick = None;
    }

    /// Öffnet das Fenster „Bearbeiten“ für das Feature `id`: bei Konstruktionsebene, -achse und
    /// -punkt das Fenster „Konstruktionsgeometrie“ mit ihren Werten, beim
    /// Benutzerkoordinatensystem das Fenster „Benutzerkoordinatensystem (BKS)“, bei „Verschieben“
    /// das Fenster „Verschieben/Kopieren“, bei „Ausrichten“ das Fenster „Ausrichten“, sonst
    /// [`FeatureDialog`].
    pub fn open_edit(&mut self, id: FeatureId) {
        self.open_edit_in(id, None);
    }

    /// Wie [`Self::open_edit`]; `dir` ist der zuletzt benutzte Ordner der Austauschfenster
    /// (wie beim Einfügen), sonst der Standardordner.
    pub fn open_edit_in(&mut self, id: FeatureId, dir: Option<std::path::PathBuf>) {
        self.close_left_edit();
        let open = self.feature_dialog.as_ref();
        if open.is_some_and(|d| d.picks_profiles() && d.feature() == id) {
            // Das Fenster dieses Schritts ist schon offen: Es behält seine Eingaben und den Marker.
            return;
        }
        self.close_create_windows();
        if self.state.is_canvas(id) {
            // „Leinwand bearbeiten“: gesperrt, solange eine Skizze offen ist.
            if let Some(why) = self.state.canvas_lock() {
                self.state.message = Some(why);
                return;
            }
            let dir = dir.unwrap_or_else(crate::file_chooser::default_dir);
            if let Some(d) = CanvasDialog::edit(dir, &self.state, id) {
                self.feature_dialog = None;
                self.close_blend_dialog();
                self.state.cancel_pending_pick();
                self.close_construct_dialog();
                self.close_insert_dialogs();
                self.canvas_dialog = Some(d);
            }
            return;
        }
        if self.state.is_body_step(id) {
            // „Verschieben“ bearbeitet das Fenster „Verschieben/Kopieren“, „Ausrichten“ und
            // „Maßstab“ je ihr eigenes; jedes nimmt nur seine Schritte. Sie wählen in der Ansicht:
            // „Extrudieren“, „Drehen“ und „Schale“ schließen vorher.
            crate::app::close_view_forms(self);
            self.feature_dialog = None;
            self.close_blend_dialog();
            self.state.cancel_pending_pick();
            self.close_insert_dialogs();
            self.close_construct_dialog();
            // Es braucht den Stand vor dem Schritt, auch ohne den Weg über `open_editor`.
            if self.state.begin_edit_marker(id).is_ok() {
                self.state.move_dialog = MoveDialog::edit(&self.state, id);
                self.state.align_dialog = AlignDialog::edit(&self.state, id);
                self.state.scale_dialog = ScaleDialog::edit(&self.state, id);
            }
            return;
        }
        let construct = ConstructDialog::edit(&self.state, id);
        let ucs = UcsDialog::edit(&self.state, id);
        if construct.is_some() || ucs.is_some() {
            // Ebenen, Achsen und Punkte bearbeitet das Fenster „Konstruktionsgeometrie“, ein
            // Benutzerkoordinatensystem sein eigenes. Auch „Extrudieren“, „Drehen“ und „Schale“
            // (Anlegen) schließen: Sie wählen in derselben Ansicht.
            crate::app::close_view_forms(self);
            self.feature_dialog = None;
            self.close_blend_dialog();
            self.state.cancel_pending_pick();
            self.close_insert_dialogs();
            self.close_hole_dialog();
            self.close_construct_dialog();
            self.construct_dialog = construct;
            self.ucs_dialog = ucs;
        } else {
            // Ein noch offenes Bearbeiten-Fenster mit Profilwahl wird ersetzt: vorher schließen
            // (Griffe, Vorschau, Marker des alten Features).
            if self
                .feature_dialog
                .as_ref()
                .is_some_and(FeatureDialog::picks_profiles)
                && let Some(d) = self.feature_dialog.take()
            {
                d.close_from_outside(&mut self.state);
            }
            // Das Bearbeiten-Fenster kann Profile wählen: ein Wahlmodus endet.
            self.state.cancel_pending_pick();
            self.close_blend_dialog();
            self.close_insert_dialogs();
            // „Verschieben/Kopieren“, „Ausrichten“, „Konstruktionsgeometrie“ und BKS wählen in
            // derselben Ansicht. Der Marker gehört schon zu diesem Schritt und bleibt.
            self.close_construct_dialog();
            let kind = self.state.document.feature(id).map(|f| &f.kind);
            if matches!(kind, Some(FeatureKind::Hole(_) | FeatureKind::Thread(_))) {
                self.state.reload_threads();
            }
            self.feature_dialog = FeatureDialog::new(&self.state, id);
            // Die Bohrung wählt Punkt, Kanten und Ziel in der Ansicht: „Konstruktionsgeometrie“
            // und „BKS“ schließen wie beim Anlegen einer Bohrung.
            if self
                .feature_dialog
                .as_ref()
                .is_some_and(|d| d.hole_form().is_some())
            {
                self.close_construct_dialog();
            }
            // Wählt es Profile, schließt sich ein offenes Fenster „Extrudieren“ bzw. „Drehen“
            // (Anlegen): ein Befehl zur Zeit.
            if self
                .feature_dialog
                .as_ref()
                .is_some_and(FeatureDialog::picks_profiles)
                && self
                    .dialog
                    .as_ref()
                    .is_some_and(CreateDialog::picks_in_view)
            {
                self.dialog = None;
                crate::extrude_dialog::ExtrudeForm::finish(&mut self.state);
            }
        }
    }

    /// Ist ein Fenster oder eine Rückfrage dieses Tabs offen (sperrt Rückgängig, R8)?
    pub fn dialog_open(&self) -> bool {
        let s = &self.state;
        self.dialog.is_some()
            || self.feature_dialog.is_some()
            || self.blend_dialog.is_some()
            || self.construct_dialog.is_some()
            || self.ucs_dialog.is_some()
            || self.export_dialog.is_some()
            || self.import_dialog.is_some()
            || self.step_import_dialog.is_some()
            || self.dxf_dialog.is_some()
            || self.svg_dialog.is_some()
            || self.canvas_dialog.is_some()
            || self.drawing_dialog.is_some()
            || s.dimension_dialog.is_some()
            || s.sheet_dialog.is_some()
            || s.moving_window_open()
            || s.pending_delete.is_some()
            || s.pending_delete_drawing.is_some()
            || s.pending_delete_dimension.is_some()
            || s.rename_draft.is_some()
            || s.rename_drawing_draft.is_some()
    }

    /// Beendet ein Navigationswerkzeug, wenn seit dem letzten Bild ein anderer Befehl begonnen hat
    /// (Fenster, Wahlmodus, Skizze, Skizzenwerkzeug; [`AppState::watch_nav_tool`]). Je Bild vor
    /// der Ansicht.
    pub fn watch_nav_tool(&mut self) {
        let dialog = self.dialog_open();
        self.state.watch_nav_tool(dialog);
    }

    /// Schließt alle Fenster und Rückfragen des Tabs, außer einem Export-Fenster, das gerade
    /// eine Datei schreibt (es darf nicht ohne Meldung enden).
    pub fn close_dialogs(&mut self) {
        // Die Fenster der Auswahlwerkzeuge enden wie Abbrechen: die alte Auswahl zurück.
        crate::select_tools::cancel(self);
        self.dialog = None;
        self.feature_dialog = None;
        self.blend_dialog = None;
        self.close_construct_dialog();
        self.state.plane_pick = None;
        self.state.cancel_pending_pick();
        self.section_dialog = None;
        self.state.section_live = None;
        if !self
            .export_dialog
            .as_ref()
            .is_some_and(|d| d.is_writing_file())
        {
            self.export_dialog = None;
        }
        self.import_dialog = None;
        self.step_import_dialog = None;
        if self.dxf_dialog.take().is_some() {
            DxfDialog::finish(&mut self.state);
        }
        if self.svg_dialog.take().is_some() {
            SvgDialog::finish(&mut self.state);
        }
        if self.canvas_dialog.take().is_some() {
            CanvasDialog::finish(&mut self.state);
        }
        self.drawing_dialog = None;
        let s = &mut self.state;
        s.dimension_dialog = None;
        s.sheet_dialog = None;
        s.pending_delete = None;
        s.pending_delete_drawing = None;
        s.pending_delete_dimension = None;
        s.rename_draft = None;
        s.rename_drawing_draft = None;
        s.edit_request = None;
        // Mit den Fenstern endet das Bearbeiten (Ruling F1): Der Marker kehrt auf `m0` zurück;
        // nach Rückgängig/Wiederholen ist `edit_marker` schon leer (es gilt der Marker des
        // zurückgeholten Bilds). Eine offene Skizze bleibt offen und mit ihr der Sprung.
        if s.edit_marker
            .is_some_and(|e| s.open_sketch_id() != Some(e.step))
        {
            s.end_edit_marker();
        }
    }

    /// Ersetzt den ganzen Zustand des Tabs (Autosicherung übernommen, Version wiederhergestellt):
    /// ein neuer Verlauf beginnt, die Fenster des alten Stands schließen.
    pub fn replace_state(&mut self, state: AppState) {
        // Die gemerkten Werte des Werkzeugs „Text“, der Bohrung und der Gewinde gehören zum
        // Programmlauf, nicht zum Stand.
        let memory = self.state.text_memory_share().clone();
        let holes = self.state.hole_last.clone();
        let threads = self.state.thread_memory.clone();
        let offset_type = self.state.offset_type_memory.clone();
        let before = self.state.document.plugin_sections().clone();
        self.state = state;
        self.state.share_text_memory(&memory);
        self.state.share_hole_memory(&holes);
        self.state.share_thread_memory(&threads);
        self.state.offset_type_memory = offset_type;
        (self.history, self.tracker) = fresh_history(&self.state);
        self.count_change(&before);
        self.reshape_due = true;
        // Die gemerkte Auswahl gehört zum alten Stand: nicht zurückholen.
        self.select_size = None;
        self.select_name = None;
        self.select_boundary = None;
        self.select_seed = None;
        self.close_dialogs();
        // Ein ganz neuer Zustand (andere Version): die Auswahl des Messens gehört nicht dazu.
        self.measure_dialog = None;
        self.com_dialog = None;
        self.interference_dialog = None;
        self.state.interference_pick = None;
        self.section_dialog = None;
        self.state.section_live = None;
        crate::zebra_dialog::close(self);
        crate::curvature_map_dialog::close(self);
        crate::min_radius_dialog::close(self);
        crate::iso_dialog::close(self);
        crate::comb_dialog::close(self);
        crate::draft_dialog::close(self);
        crate::access_dialog::close(self);
        self.reload_parameter_dialog();
    }

    /// Verlauf des Tabs (lesen).
    pub fn history(&self) -> &History<Snapshot> {
        &self.history
    }

    /// Verlauf des Tabs zum Verändern (nur für Tests).
    #[doc(hidden)]
    pub fn history_mut(&mut self) -> &mut History<Snapshot> {
        &mut self.history
    }
}

/// Neuer Verlauf und Beobachter für `state`; der Anfangsstand gilt als gespeichert.
fn fresh_history(state: &AppState) -> (History<Snapshot>, Tracker) {
    let snapshot = state.snapshot();
    let bytes = snapshot_bytes(&snapshot);
    (
        // Fällt der älteste Schritt weg, zahlt der nächste die Abschnitte, die er mit ihm geteilt hat.
        History::new(snapshot, bytes).with_rebase(snapshot_bytes),
        Tracker::new(state.document.edit_count()),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    CloseTab,
    Quit,
}

#[derive(Clone, Debug)]
pub enum Prompt {
    SaveChanges {
        tab: u64,
        then: After,
    },
    /// `branch = Some` → ein Zweigname ist Pflicht.
    SaveComment {
        tab: u64,
        then: Option<After>,
        comment: String,
        branch: Option<String>,
    },
    SaveAs {
        tab: u64,
        then: Option<After>,
        parent: NodePath,
        name: String,
        comment: String,
    },
    TakeOver {
        path: NodePath,
        version: Option<u32>,
    },
    AutosaveOffer {
        tab: u64,
    },
    /// Hinweis als fertiger Text in der Sprache beim Entstehen: die Rückfrage ist modal, die
    /// Sprache lässt sich bei offenem Hinweis nicht wechseln (die Fehlertexte aus
    /// `planora-project` folgen in Task 13).
    Notice(String),
    /// „Plug-in X entfernen?“ aus den Einstellungen (Kennung und Anzeigename). Mit `dev_twin`
    /// ist unter der Kennung auch ein Entwicklungsordner geladen: Die Rückfrage sagt dann, dass
    /// nur das installierte (samt Datenordner) geht und die Entwicklungskopie bleibt.
    RemovePlugin {
        id: String,
        name: String,
        dev_twin: bool,
    },
    /// „Daten entfernen …“ am Knoten eines fehlenden Plug-ins: Tab, Kennung und Größe in Bytes.
    RemovePluginData {
        tab: u64,
        id: String,
        size: u64,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved(u32),
    NeedsLocation,
    NeedsBranch,
}

pub struct OpenResult {
    pub tab: usize,
    pub notes: Vec<String>,
    pub autosave_offered: bool,
}

pub struct Workspace {
    pub tabs: Vec<DocTab>,
    pub active: usize,
    /// Auswahlwerkzeug, Filter und Priorität dieser Sitzung (TP 8), geteilt von allen Tabs.
    pub selection_tools: crate::select_filter::SelectionTools,
    pub library: Option<Library>,
    pub config: Config,
    /// Abgedockte Fenster je Platz (aus `config.detached`).
    pub detach: crate::detach::DetachState,
    /// Ort der Konfigurationsdatei (Vorgabe [`Config::config_path`]; Tests setzen einen
    /// Temp-Ordner, damit nie die echte Datei geschrieben wird).
    pub config_path: PathBuf,
    /// Favoriten-Änderungen, die noch nicht gespeichert werden konnten (Datei unlesbar,
    /// schreibgeschützt, gesperrt). Sie stehen schon in `config.favorites` und werden beim
    /// nächsten gelungenen Schreiben mit angewandt.
    pub favorites_pending: Vec<FavoriteChange>,
    /// Meldung aus dem letzten Speichern der Favoriten (z. B. Liste auf der Platte voll); geht
    /// über [`Workspace::places`] an die nächste gezeichnete Dateiauswahl.
    pub favorites_notice: Option<String>,
    /// Die Durchsichtigkeit in `config.panel_transparency` konnte noch nicht gespeichert werden;
    /// sie wird beim nächsten gelungenen Schreiben ([`Workspace::try_persist_config`]) mit
    /// geschrieben.
    pub panel_transparency_pending: bool,
    /// Geltende Tastenbelegung (Voreinstellung plus Abweichungen aus `config.keys`).
    pub keymap: Keymap,
    /// Hinweise vom Laden der Tastenbelegung: übergangene Einträge der Konfiguration
    /// (unbekannte Aktion, ungültige Belegung, Doppelbelegung).
    pub key_notes: Vec<String>,
    /// Die Abweichungen in `config.keys` konnten noch nicht gespeichert werden; sie werden beim
    /// nächsten gelungenen Schreiben der Konfiguration mit geschrieben (wie
    /// `panel_transparency_pending`).
    pub keys_pending: bool,
    /// Die Update-Felder in `config` (Kanal, Prüfen beim Start, letzte Prüfung, übersprungene
    /// Version, begonnenes Update, ausführliches Protokoll) konnten noch nicht gespeichert werden; sie werden beim
    /// nächsten gelungenen Schreiben der Konfiguration alle mit geschrieben (wie
    /// `keys_pending`).
    pub update_settings_pending: bool,
    /// Das Design in `config.theme` konnte noch nicht gespeichert werden; es wird beim nächsten
    /// gelungenen Schreiben der Konfiguration mit geschrieben (wie `keys_pending`).
    pub theme_pending: bool,
    /// Die Sprache in `config.language` konnte noch nicht gespeichert werden; sie wird beim
    /// nächsten gelungenen Schreiben der Konfiguration mit geschrieben (wie `theme_pending`).
    pub language_pending: bool,
    /// Die Maßeinheit in `config.length_unit` konnte noch nicht gespeichert werden; sie wird beim
    /// nächsten gelungenen Schreiben der Konfiguration mit geschrieben (wie `language_pending`).
    pub length_unit_pending: bool,
    /// Die Schalter `config.sketch_grid` und `config.sketch_snap` konnten noch nicht gespeichert
    /// werden; sie werden beim nächsten gelungenen Schreiben der Konfiguration mit geschrieben
    /// (wie `length_unit_pending`).
    pub sketch_grid_pending: bool,
    /// Die Plug-ins des Programms ([`crate::plugins::Plugins`]). [`Workspace::new`] legt sie leer
    /// an (ohne Fundorte, damit Tests nie die echten Ordner lesen); das Programm setzt sie in
    /// [`crate::app::PlanoraApp::new`] auf die Fundorte des Systems.
    pub plugins: crate::plugins::Plugins,
    /// `config.plugins` konnte noch nicht gespeichert werden; es wird beim nächsten gelungenen
    /// Schreiben über [`Workspace::try_persist_config`] mit geschrieben.
    pub plugins_pending: bool,
    /// `config.catalog_hint_shown` konnte noch nicht gespeichert werden.
    pub catalog_hint_pending: bool,
    /// Die angehefteten Befehle der Befehlsbox (`config.verknuepfungen_*`) konnten noch nicht
    /// gespeichert werden.
    pub pins_pending: bool,
    /// Für „Letzten Befehl wiederholen“ (Leertaste): der zuletzt abgeschlossene Befehl, über
    /// alle Tabs.
    pub last_command: crate::commands::LastCommand,
    /// Die Zwischenablage der Skizze (Skizzen 11b, Task 3): über Tabs und Dokumente, solange das
    /// Programm läuft (**Annahme**: nicht in der Systemzwischenablage).
    pub sketch_clipboard: Option<planora_feature::FeatureClip>,
    /// Der Text, den Strg+V in diesem Bild geliefert hat (für `CanvasPaste`; die App setzt ihn vor
    /// den Aktionen, [`crate::keymap::clipboard_keys::take_paste_text`]).
    pub paste_text: Option<String>,
    /// Die Fläche im eigenen Fenster, deren Strg+C/X/V gerade ausgeführt wird (sonst die des
    /// aktiven Tabs mit Tastaturfokus, [`crate::plugin_canvas::clipboard`]).
    pub clip_canvas: Option<crate::canvas::registry::WsRef>,
    /// „Bearbeiten → Einfügen“ in einer Plug-in-Fläche wartet auf den Text der
    /// Systemzwischenablage (`RequestPaste`): Fläche und wie viele Bilder noch
    /// ([`crate::plugin_canvas::take_menu_paste`]).
    pub menu_paste: Option<(crate::canvas::registry::WsRef, u8)>,
    pub prompt: Option<Prompt>,
    pub quit: bool,
    /// Die Rückfrage zum Beenden kommt vom Neustart für ein Update (die App setzt das); sie
    /// nennt dann das Update.
    pub quit_for_update: bool,
    /// Der Dialog „Über PlanoraCAD“ ist offen.
    pub about_open: bool,
    /// Zählt Änderungen an der Bibliothek auf der Festplatte, die über den Arbeitsbereich laufen
    /// (Speichern unter, Wurzelwechsel); das Fenster Projekte liest danach den Baum neu.
    pub library_revision: u64,
    /// Dürfen Befehle und das Öffnen im Hintergrund rechnen ([`crate::background`])? Nur im
    /// Programm; Prüfungen und Abläufe ohne Fenster rechnen sofort.
    pub background_on: bool,
    /// Das Dokument, das gerade im Hintergrund öffnet.
    pub(crate) opening: Option<crate::opening::Opening>,
    /// Zählt neue Stände von Dokumenten über den Arbeitsbereich (jedes gelungene Speichern,
    /// Speichern unter, neues Dokument, Wiederherstellen, Version oder Zweig löschen, Zweig
    /// wechseln). Das Fenster Projekte liest danach neu (Version, Datum, Miniatur), lässt aber
    /// – anders als bei `library_revision` – Ort, Auswahl und offene Fenster der Aktionen stehen.
    pub content_revision: u64,
    pub autosave_interval: Duration,
    /// Zuletzt benutzter Ordner der Dateiauswahl beim Exportieren und Importieren (nicht
    /// gespeichert).
    pub exchange_dir: Option<PathBuf>,
    next_tab_id: u64,
    untitled: usize,
    /// Die zuletzt benutzten Werte des Werkzeugs „Text“ (Skizzen 8, Spec C4): einer für den
    /// Programmlauf, alle Tabs teilen ihn.
    text_memory: crate::sketch_text::TextMemoryShare,
    /// Die zuletzt benutzten Werte des Fensters „Bohrung“, ebenso für alle Tabs.
    hole_memory: crate::hole_dialog::HoleMemory,
    /// Gemerkte Gewindegröße und Ort von threads.json, ebenso für alle Tabs.
    pub(crate) thread_memory: crate::thread_choice::ThreadMemory,
    /// Zuletzt benutzter Versatztyp von „Drücken/Ziehen“, bis zum Programmende.
    offset_type_memory: crate::offset_face_dialog::OffsetTypeMemory,
    /// Die Grafikkarte rechnet die Normalen der Analyse (Zebra) genau aus der Fläche
    /// ([`planora_render::gpu::GpuScene::install`]); sonst nimmt sie die Netznormale.
    pub analysis_exact: bool,
    /// Grenzen der Grafikkarte für die Analyse (TP 10 Paket 3, P3-4/P3-6:
    /// [`planora_render::analysis::AnalysisLimits::for_device`], beim Start gesetzt; Tests
    /// setzen sie künstlich klein). Ohne Gerät die festen Werte.
    pub analysis_limits: planora_render::analysis::AnalysisLimits,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Anzeigename eines Dokuments aus seinem Pfad (letzter Teil ohne `.pcad`).
pub(crate) fn display_name(path: &NodePath) -> String {
    path.last()
        .map(|p| p.strip_suffix(".pcad").unwrap_or(p).to_string())
        .unwrap_or_default()
}

/// Standardmaterial eines neuen Dokuments aus der Einstellung (10b, R3), ohne
/// Rückgängig-Schritt. Bei „Kein Material“ (ab Werk) bleibt das Dokument ohne Material und
/// damit im bisherigen Format; ein gewähltes Material (auch Stahl) gilt bewusst (Spec §6).
fn init_default_material(state: &mut AppState, config: &Config) {
    if let Some(m) = config.materials.default_material() {
        state.document.init_default_material(&m);
    }
}

impl Workspace {
    pub fn new(library: Option<Library>, config: Config) -> Workspace {
        let (keymap, key_notes) = Keymap::from_overrides(&config.keys);
        let detach = crate::detach::DetachState::from_config(&config);
        let mut w = Workspace {
            tabs: Vec::new(),
            active: 0,
            library,
            config,
            detach,
            config_path: Config::config_path(),
            favorites_pending: Vec::new(),
            favorites_notice: None,
            panel_transparency_pending: false,
            keymap,
            key_notes,
            keys_pending: false,
            update_settings_pending: false,
            theme_pending: false,
            language_pending: false,
            selection_tools: Default::default(),
            length_unit_pending: false,
            sketch_grid_pending: false,
            plugins: crate::plugins::Plugins::empty(),
            plugins_pending: false,
            catalog_hint_pending: false,
            pins_pending: false,
            last_command: Default::default(),
            sketch_clipboard: None,
            paste_text: None,
            clip_canvas: None,
            menu_paste: None,
            prompt: None,
            quit: false,
            quit_for_update: false,
            about_open: false,
            library_revision: 0,
            background_on: false,
            opening: None,
            content_revision: 0,
            autosave_interval: AUTOSAVE_INTERVAL,
            exchange_dir: None,
            next_tab_id: 1,
            untitled: 0,
            text_memory: Default::default(),
            hole_memory: Default::default(),
            thread_memory: Default::default(),
            offset_type_memory: Default::default(),
            analysis_exact: true,
            analysis_limits: Default::default(),
        };
        w.new_tab();
        if !w.config.dark() {
            w.set_dark(false);
        }
        // Doppelte Namen eigener Materialien hat das Laden aufgelöst (P1-35); das Protokoll
        // nennt jeden, die Statuszeile einmal den ersten.
        let renamed = std::mem::take(&mut w.config.materials.renamed);
        if let Some((old, new)) = renamed.into_iter().next() {
            w.active_tab_mut().state.info =
                Some(tr!("material-config-renamed", old = old, new = new));
        }
        w
    }

    fn tab_id(&mut self) -> u64 {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        id
    }

    pub fn new_tab(&mut self) -> usize {
        self.untitled += 1;
        let id = self.tab_id();
        let dark = self
            .tabs
            .get(self.active)
            .map(|t| t.state.dark)
            .unwrap_or(true);
        let mut state = AppState::new();
        // Standardmaterial aus der Einstellung (10b), vor dem ersten Bild des Verlaufs: kein
        // Rückgängig-Schritt, Rückgängig stellt es nicht auf Stahl zurück.
        init_default_material(&mut state, &self.config);
        state.share_text_memory(&self.text_memory);
        state.share_hole_memory(&self.hole_memory);
        state.share_thread_memory(&self.thread_memory);
        state.offset_type_memory = self.offset_type_memory.clone();
        state.dark = dark;
        state.rebuild_scene();
        state.frame_all();
        // Die frische Kamera kennt das freie Rechteck noch nicht.
        state.fit_pending = true;
        self.tabs.push(DocTab::new(
            id,
            tr!("project-untitled", n = self.untitled),
            state,
        ));
        self.active = self.tabs.len() - 1;
        self.active
    }

    pub fn activate(&mut self, i: usize) {
        if i < self.tabs.len() {
            self.active = i;
            // Plug-ins lesen ab jetzt den Abschnitt dieses Tabs.
            crate::plugin_document::publish(self);
        }
    }

    fn active_index(&self) -> usize {
        self.active.min(self.tabs.len() - 1)
    }

    pub fn active_tab(&self) -> &DocTab {
        &self.tabs[self.active_index()]
    }

    pub fn active_tab_mut(&mut self) -> &mut DocTab {
        let i = self.active_index();
        &mut self.tabs[i]
    }

    pub fn tab_index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Beschreibbarer Tab des Dokuments `path`.
    pub fn tab_for_path(&self, path: &NodePath) -> Option<usize> {
        self.tabs
            .iter()
            .position(|t| !t.read_only && t.path.as_ref() == Some(path))
    }

    pub fn set_dark(&mut self, dark: bool) {
        for t in &mut self.tabs {
            t.state.dark = dark;
            t.state.rebuild_scene();
        }
    }

    /// Schließt einen Tab ohne Rückfrage; nach dem letzten entsteht ein frischer leerer Tab.
    /// Eine vorhandene `.autosave.json` des Dokuments bleibt liegen (wie nach einem Absturz) und
    /// wird beim nächsten Öffnen wieder angeboten – außer der Tab ist sauber und hat sie selbst
    /// geschrieben (dann ist sie überholt und wird gelöscht). „Verwerfen“ löscht sie vorher
    /// ([`Workspace::discard_and_continue`]).
    pub fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.tabs[i].drop_stale_autosave();
        // Ein laufendes Werkzeug der Zeichenfläche endet ohne Ergebnis, solange der Tab noch da
        // ist (seine Aufrufe an die Fläche gehen an ihn).
        let id = self.tabs[i].id;
        crate::plugin_canvas::end_tools(self, id, planora_plugin_host::runtime::ToolEnd::Cancelled);
        crate::plugin_canvas::deliver(self);
        self.plugins.document.canvas.forget_tab(id);
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.new_tab();
        } else if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
        self.plugins.document.queue(DocumentEvent::Closed);
        crate::plugin_document::publish(self);
    }

    /// Hebt ein offenes Autosicherungs-Angebot wieder als Prompt hervor, wenn gerade keiner
    /// steht. Die Oberfläche ruft das in jedem Bild vor dem Zeichnen der Prompts auf; so geht
    /// kein Angebot verloren, auch wenn mehrere Dokumente mit Autosicherung geöffnet wurden.
    pub fn refresh_prompts(&mut self) {
        if self.prompt.is_none()
            && let Some(t) = self.tabs.iter().find(|t| {
                // Was gerade übernommen wird, ist beantwortet, bis es fertig ist oder abbricht.
                t.pending_autosave.is_some()
                    && !self.opening.as_ref().is_some_and(|o| o.recovers(t.id))
            })
        {
            self.prompt = Some(Prompt::AutosaveOffer { tab: t.id });
        }
    }

    /// Steht (nach `refresh_prompts`) ein Autosicherungs-Angebot an? Dann muss es zuerst
    /// beantwortet werden; Schließen und Beenden warten darauf.
    fn autosave_offer_pending(&mut self) -> bool {
        // Schließen und Beenden brechen eine laufende Übernahme ab; ihr Angebot kommt zurück.
        if let Some(o) = &self.opening
            && self.tabs.iter().any(|t| o.recovers(t.id))
        {
            self.opening = None;
        }
        self.refresh_prompts();
        matches!(self.prompt, Some(Prompt::AutosaveOffer { .. }))
    }

    /// `true` = geschlossen, `false` = Rückfrage (steht in `prompt`, auch ein noch offenes
    /// Autosicherungs-Angebot, das zuerst beantwortet werden muss).
    pub fn request_close(&mut self, i: usize) -> bool {
        if i >= self.tabs.len() {
            return true;
        }
        if self.autosave_offer_pending() {
            return false;
        }
        let t = &self.tabs[i];
        if t.is_dirty() {
            self.prompt = Some(Prompt::SaveChanges {
                tab: t.id,
                then: After::CloseTab,
            });
            false
        } else {
            self.close_tab(i);
            true
        }
    }

    /// `true` = darf beenden (setzt `quit`); sonst fragt `prompt` nach dem ersten geänderten Tab
    /// (oder zeigt ein noch offenes Autosicherungs-Angebot).
    pub fn request_quit(&mut self) -> bool {
        if self.autosave_offer_pending() {
            return false;
        }
        if let Some(t) = self.tabs.iter().find(|t| t.is_dirty()) {
            self.prompt = Some(Prompt::SaveChanges {
                tab: t.id,
                then: After::Quit,
            });
            false
        } else {
            self.quit = true;
            true
        }
    }

    /// „Verwerfen“ im Prompt `SaveChanges`: verwirft die Änderungen samt der Autosicherung des
    /// Tabs (Handtest Skizzen 8, B5) und schließt ihn bzw. macht beim Beenden weiter.
    pub fn discard_and_continue(&mut self) {
        if let Some(Prompt::SaveChanges { tab, then }) = self.prompt.take() {
            if let Some(i) = self.tab_index(tab) {
                self.tabs[i].discard_own_autosave();
            }
            self.finish_after(tab, Some(then));
        }
    }

    /// Schließt `tab` (Verwerfen oder nach dem Speichern) und macht beim Beenden mit dem
    /// nächsten geänderten Tab weiter.
    pub fn finish_after(&mut self, tab: u64, then: Option<After>) {
        let Some(then) = then else { return };
        if let Some(i) = self.tab_index(tab) {
            self.close_tab(i);
        }
        if then == After::Quit {
            self.request_quit();
        }
    }

    // ---- Speichern -------------------------------------------------------------------

    fn save_tab(
        tab: &mut DocTab,
        comment: &str,
        new_branch: Option<&str>,
    ) -> Result<SaveOutcome, String> {
        if tab.read_only {
            return Err(tr!("project-read-only-save"));
        }
        tab.state.try_close_sketch()?;
        let snapshot = tab.state.snapshot();
        let Some(store) = tab.store.as_mut() else {
            return Ok(SaveOutcome::NeedsLocation);
        };
        match store.save(tab.based_on, &snapshot, comment, new_branch) {
            Ok(n) => {
                if tab.pending_autosave.is_none() && !tab.keep_autosave {
                    // nicht über owns_autosave(): `store` leiht `tab.store` gerade
                    store.discard_autosave();
                }
                tab.based_on = Some(n);
                tab.mark_clean();
                crate::diag::step(SAVE_STEP);
                crate::diag::info(&format!("Saved: {} (version {n})", tab.name));
                tab.keep_preview();
                Ok(SaveOutcome::Saved(n))
            }
            Err(ProjectError::NeedsBranch) => Ok(SaveOutcome::NeedsBranch),
            Err(e) => {
                crate::diag::fehler(&format!("Save failed: {}", tab.name));
                Err(err(e))
            }
        }
    }

    pub fn save_active(
        &mut self,
        comment: &str,
        new_branch: Option<&str>,
    ) -> Result<SaveOutcome, String> {
        let i = self.active_index();
        let r = Self::save_tab(&mut self.tabs[i], comment, new_branch);
        if matches!(r, Ok(SaveOutcome::Saved(_))) {
            self.content_revision += 1;
        }
        r
    }

    pub fn save_as(
        &mut self,
        parent: &NodePath,
        name: &str,
        comment: &str,
    ) -> Result<NodePath, String> {
        let lib = self.library.as_ref().ok_or_else(no_root)?;
        if !lib.is_container(parent) {
            return Err(tr!("project-pick-target"));
        }
        let name = document_name(name)?;
        let mut path = parent.clone();
        path.push(format!("{name}.pcad"));
        let dir = lib.root().resolve(&path).map_err(err)?;
        // vor dem Schließen einer offenen Skizze prüfen, damit ein vergebener Name den Tab
        // nicht verändert (DocStore::create prüft das noch einmal, gegen Wettläufe)
        if dir.exists() {
            return Err(err(ProjectError::Exists(dir.display().to_string())));
        }
        let i = self.active_index();
        let tab = &mut self.tabs[i];
        tab.state.try_close_sketch()?;
        // der bisherige Ordner: die Dateien beschädigter Plug-in-Abschnitte kommen mit
        let source = tab
            .store
            .as_ref()
            .map(|s| s.dir().to_path_buf())
            .or_else(|| tab.source_dir.clone());
        let store = DocStore::create_from(&dir, &tab.state.snapshot(), comment, source.as_deref())
            .map_err(err)?;
        tab.store = Some(store);
        tab.path = Some(path.clone());
        tab.name = name;
        tab.based_on = Some(1);
        tab.read_only = false;
        tab.source_dir = None;
        // ein Angebot des bisherigen Dokuments gilt nicht für das neue; seine Datei bleibt dort
        tab.pending_autosave = None;
        tab.keep_autosave = false;
        crate::diag::step(SAVE_STEP);
        crate::diag::info(&format!("Saved: {} (version 1)", tab.name));
        tab.mark_clean();
        tab.keep_preview();
        self.library_revision += 1;
        self.content_revision += 1;
        Ok(path)
    }

    /// Neues leeres Dokument (Version 1 aus `AppState::new().snapshot()`, Kommentar "") in einem
    /// Projekt oder Ordner; dieselben Prüfungen und Meldungen wie `save_as`; `library_revision += 1`.
    /// Die offenen Tabs bleiben unberührt (Öffnen ist Sache des Aufrufers).
    pub fn create_document(&mut self, parent: &NodePath, name: &str) -> Result<NodePath, String> {
        let lib = self.library.as_ref().ok_or_else(no_root)?;
        if !lib.is_container(parent) {
            return Err(tr!("project-pick-target"));
        }
        let name = document_name(name)?;
        let mut path = parent.clone();
        path.push(format!("{name}.pcad"));
        let dir = lib.root().resolve(&path).map_err(err)?;
        if dir.exists() {
            return Err(err(ProjectError::Exists(dir.display().to_string())));
        }
        // derselbe Stand wie beim ersten Speichern eines neuen Tabs; die Sperre endet mit `store`
        // Ein neues Dokument: Standardmaterial aus der Einstellung wie bei einem neuen Tab.
        let mut fresh = AppState::new();
        init_default_material(&mut fresh, &self.config);
        let store = DocStore::create(&dir, &fresh.snapshot(), "").map_err(err)?;
        drop(store);
        self.library_revision += 1;
        self.content_revision += 1;
        Ok(path)
    }

    /// „Speichern“ im Prompt `SaveChanges`: speichert den Tab und macht weiter; fehlen Ort oder
    /// Zweigname, wechselt der Prompt in das passende Fenster.
    pub fn save_for_prompt(&mut self) {
        let Some(Prompt::SaveChanges { tab, then }) = self.prompt.take() else {
            return;
        };
        let Some(i) = self.tab_index(tab) else { return };
        self.active = i;
        match Self::save_tab(&mut self.tabs[i], "", None) {
            Ok(SaveOutcome::Saved(_)) => {
                self.content_revision += 1;
                self.finish_after(tab, Some(then))
            }
            Ok(SaveOutcome::NeedsLocation) => {
                self.prompt = Some(Prompt::SaveAs {
                    tab,
                    then: Some(then),
                    parent: Vec::new(),
                    name: self.tabs[i].name.clone(),
                    comment: String::new(),
                });
            }
            Ok(SaveOutcome::NeedsBranch) => {
                self.prompt = Some(Prompt::SaveComment {
                    tab,
                    then: Some(then),
                    comment: String::new(),
                    branch: Some(String::new()),
                });
            }
            Err(e) => self.prompt = Some(Prompt::Notice(e)),
        }
    }

    // ---- Öffnen ----------------------------------------------------------------------

    fn replace_empty_start_tab(&self) -> bool {
        self.tabs.len() == 1
            && self.tabs[0].store.is_none()
            && !self.tabs[0].read_only
            && !self.tabs[0].is_dirty()
            && self.tabs[0].state.document.features().is_empty()
    }

    fn push_tab(&mut self, mut tab: DocTab) -> usize {
        tab.state.share_text_memory(&self.text_memory);
        tab.state.share_hole_memory(&self.hole_memory);
        tab.state.share_thread_memory(&self.thread_memory);
        tab.state.offset_type_memory = self.offset_type_memory.clone();
        if self.replace_empty_start_tab() {
            self.tabs[0] = tab;
            self.active = 0;
        } else {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
        }
        self.active
    }

    pub fn open_document(&mut self, path: &NodePath, mode: LockMode) -> ProjectResult<OpenResult> {
        self.open_document_with(path, mode, None)
    }

    /// Wie [`Workspace::open_document`]; `loaded` ist der schon gelesene Stand, falls er noch der
    /// neueste ist.
    pub(crate) fn open_document_with(
        &mut self,
        path: &NodePath,
        mode: LockMode,
        loaded: Option<crate::opening::Loaded>,
    ) -> ProjectResult<OpenResult> {
        if let Some(i) = self.tab_for_path(path) {
            self.active = i;
            return Ok(OpenResult {
                tab: i,
                notes: Vec::new(),
                autosave_offered: false,
            });
        }
        let lib = self
            .library
            .as_ref()
            .ok_or_else(|| ProjectError::Invalid(no_root()))?;
        let dir = lib.document_dir(path)?;
        let (store, report) = DocStore::open(&dir, mode)?;
        let branch = store.info().active_branch.clone();
        let v = store.latest_readable(&branch).ok_or_else(|| {
            ProjectError::corrupt(
                dir.display().to_string(),
                tr!("project-no-readable-version"),
            )
        })?;
        let (mut snapshot, mut notes) = match loaded {
            Some(l) if l.version == v => (l.snapshot, l.notes),
            _ => store.load_version_noted(v)?,
        };
        // Vor dem Verlauf (Spec): ältere Plug-in-Daten umstellen, fehlende Plug-ins nennen.
        let prepared = crate::plugin_document::prepare_sections(
            &mut self.plugins.host,
            &mut snapshot,
            &mut notes,
        );
        let state = AppState::from_snapshot(snapshot).map_err(ProjectError::Invalid)?;
        if !report.orphans.is_empty() {
            notes.push(tr!(
                "project-note-orphans",
                list = report.orphans.join(", ")
            ));
        }
        if !report.missing.is_empty() {
            let list: Vec<String> = report.missing.iter().map(|n| format!("v{n}")).collect();
            notes.push(tr!("project-note-missing", list = list.join(", ")));
        }
        if store.info().tip(&branch) != Some(v) {
            notes.push(tr!("project-note-tip-unreadable", v = v));
        }
        // Eine Autosicherung existiert nur, wenn das letzte Speichern nicht abgeschlossen wurde;
        // „>=“, weil Zeitstempel sekundengenau sind.
        let mut keep_autosave = false;
        let autosave = match store.read_autosave() {
            Ok(Some(a)) if a.time.as_str() >= store.info().latest_time() => Some(a),
            Ok(_) => None,
            // Die Datei bleibt erhalten (nach einem Absturz womöglich die einzige Kopie, oder
            // von einer neueren Programmversion); sie wird weder angeboten noch überschrieben.
            Err(e) => {
                notes.push(tr!(
                    "project-note-autosave-unreadable",
                    error = e.to_string()
                ));
                keep_autosave = true;
                None
            }
        };
        let mut state = state;
        state.dark = self.active_tab().state.dark;
        state.rebuild_scene();
        let offered = autosave.is_some();
        let id = self.tab_id();
        let mut tab = DocTab::new(id, display_name(path), state);
        tab.path = Some(path.clone());
        tab.store = Some(store);
        tab.based_on = Some(v);
        tab.pending_autosave = autosave;
        tab.keep_autosave = keep_autosave;
        if prepared.upgraded {
            // Umgestellte Plug-in-Daten: Speichern schriebe etwas anderes als die Datei.
            tab.history.forget_saved();
        }
        tab.plugin_pending = prepared.pending;
        crate::diag::info(&format!("Opened: {} (version {v})", display_name(path)));
        let i = self.push_tab(tab);
        self.plugins.document.queue(DocumentEvent::Opened);
        // ein schon stehender Prompt (z. B. das Angebot eines anderen Dokuments) bleibt;
        // `refresh_prompts` bietet diese Sicherung danach an
        if offered && self.prompt.is_none() {
            self.prompt = Some(Prompt::AutosaveOffer { tab: id });
        }
        Ok(OpenResult {
            tab: i,
            notes,
            autosave_offered: offered,
        })
    }

    /// Nimmt das Angebot für `tab` aus dem Prompt und hebt das nächste offene hervor.
    fn close_autosave_offer(&mut self, tab: u64) {
        if matches!(self.prompt, Some(Prompt::AutosaveOffer { tab: t }) if t == tab) {
            self.prompt = None;
        }
    }

    /// Die Antwort „Wiederherstellen“: rechnet die Autosicherung im Hintergrund und übernimmt sie
    /// danach ([`Workspace::apply_autosave`]).
    pub(crate) fn recover_autosave(&mut self, tab: u64) {
        self.close_autosave_offer(tab);
        if !self.background_on || !crate::opening::recover(self, tab) {
            self.apply_autosave(tab);
        }
    }

    /// Übernimmt die angebotene Autosicherung in den Tab (gilt danach als ungespeichert).
    pub fn apply_autosave(&mut self, tab: u64) {
        self.close_autosave_offer(tab);
        let Some(i) = self.tab_index(tab) else { return };
        let Some(a) = self.tabs[i].pending_autosave.take() else {
            return;
        };
        let (mut snapshot, mut notes) = (a.snapshot, a.plugin_notes);
        let prepared = crate::plugin_document::prepare_sections(
            &mut self.plugins.host,
            &mut snapshot,
            &mut notes,
        );
        match AppState::from_snapshot(snapshot) {
            Ok(mut state) => {
                state.dark = self.tabs[i].state.dark;
                state.rebuild_scene();
                // Neu geladen: ein offener langer Schritt gehört zum alten Stand.
                crate::plugin_document::cancel_long_steps(self, Some(tab));
                let t = &mut self.tabs[i];
                t.replace_state(state);
                t.based_on = a.based_on.or(t.based_on);
                // gilt als geändert gegenüber dem gespeicherten Stand, bis gespeichert wird
                t.history.forget_saved();
                t.plugin_pending = prepared.pending;
                if !notes.is_empty() {
                    t.state.message = Some(notes.join("\n"));
                }
                self.plugins.document.queue(DocumentEvent::Opened);
            }
            Err(e) => {
                // Datei unangetastet lassen
                self.tabs[i].keep_autosave = true;
                self.prompt = Some(Prompt::Notice(tr!(
                    "project-autosave-load-failed",
                    error = e.to_string()
                )))
            }
        }
        self.refresh_prompts();
    }

    /// Verwirft die angebotene Autosicherung und löscht ihre Datei.
    pub fn discard_autosave(&mut self, tab: u64) {
        self.close_autosave_offer(tab);
        if let Some(i) = self.tab_index(tab) {
            let t = &mut self.tabs[i];
            t.pending_autosave = None;
            if let Some(s) = &t.store
                && !t.keep_autosave
            {
                s.discard_autosave();
            }
        }
        self.refresh_prompts();
    }

    /// Öffnet Version `n` schreibgeschützt (ein zweites Mal: nur dorthin springen).
    pub fn open_version(&mut self, path: &NodePath, n: u32) -> ProjectResult<usize> {
        self.open_version_with(path, n, None)
    }

    /// Wie [`Workspace::open_version`]; `loaded`: die Version ist schon gelesen.
    pub(crate) fn open_version_with(
        &mut self,
        path: &NodePath,
        n: u32,
        loaded: Option<crate::opening::Loaded>,
    ) -> ProjectResult<usize> {
        if let Some(i) = self.version_tab(path, n) {
            self.active = i;
            return Ok(i);
        }
        let lib = self
            .library
            .as_ref()
            .ok_or_else(|| ProjectError::Invalid(no_root()))?;
        let dir = lib.document_dir(path)?;
        let store = self
            .tab_for_path(path)
            .and_then(|i| self.tabs[i].store.as_ref());
        let (mut snapshot, mut notes) = match (loaded, store) {
            (Some(l), _) if l.version == n => (l.snapshot, l.notes),
            (_, Some(store)) => store.load_version_noted(n)?,
            (_, None) => read_version_noted(&dir, n)?,
        };
        let prepared = crate::plugin_document::prepare_sections(
            &mut self.plugins.host,
            &mut snapshot,
            &mut notes,
        );
        let mut state =
            AppState::from_snapshot_for(snapshot, true).map_err(ProjectError::Invalid)?;
        if !notes.is_empty() {
            state.message = Some(notes.join("\n"));
        }
        state.dark = self.active_tab().state.dark;
        state.rebuild_scene();
        let id = self.tab_id();
        let mut tab = DocTab::new(id, display_name(path), state);
        tab.path = Some(path.clone());
        tab.source_dir = Some(dir);
        tab.based_on = Some(n);
        tab.read_only = true;
        tab.plugin_pending = prepared.pending;
        tab.state.share_text_memory(&self.text_memory);
        tab.state.share_hole_memory(&self.hole_memory);
        tab.state.share_thread_memory(&self.thread_memory);
        tab.state.offset_type_memory = self.offset_type_memory.clone();
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.plugins.document.queue(DocumentEvent::Opened);
        Ok(self.active)
    }

    /// Macht eine schreibgeschützte Ansicht bearbeitbar (Abzweigen): holt die Sperre. Gibt es
    /// das Dokument schon beschreibbar in einem anderen Tab, ist das ein Fehler.
    pub fn make_editable(&mut self, i: usize) -> Result<(), String> {
        let tab = self.tabs.get(i).ok_or_else(|| tr!("project-no-such-tab"))?;
        if !tab.read_only {
            return Ok(());
        }
        let path = tab.path.clone().ok_or_else(|| tr!("project-no-location"))?;
        if self.tab_for_path(&path).is_some() {
            return Err(tr!("project-open-elsewhere"));
        }
        let dir = tab
            .source_dir
            .clone()
            .ok_or_else(|| tr!("project-no-location"))?;
        let (store, _) = DocStore::open(&dir, LockMode::Acquire).map_err(err)?;
        let tab = &mut self.tabs[i];
        tab.store = Some(store);
        tab.source_dir = None;
        tab.read_only = false;
        tab.mark_clean();
        Ok(())
    }

    /// Stellt Version `n` wieder her: neue Version am Zweig des beschreibbaren Tabs dieses
    /// Dokuments (bei einer Ansicht: im schon offenen beschreibbaren Tab, sonst wird die Ansicht
    /// bearbeitbar). Danach zeigt der beschreibbare Tab den Stand und ist aktiv. Ungespeicherte
    /// Änderungen im Zieltab verhindern das Wiederherstellen. Schlägt es fehl, nachdem die
    /// Ansicht dafür bearbeitbar gemacht wurde, wird sie wieder zur schreibgeschützten Ansicht
    /// (Sperre freigegeben).
    pub fn restore_version(&mut self, i: usize, n: u32) -> Result<(), String> {
        let read_only = self
            .tabs
            .get(i)
            .ok_or_else(|| tr!("project-no-such-tab"))?
            .read_only;
        let (target, made_editable) = if read_only {
            match self.tabs[i]
                .path
                .as_ref()
                .and_then(|p| self.tab_for_path(p))
            {
                Some(j) => (j, false),
                None => {
                    self.make_editable(i)?;
                    (i, true)
                }
            }
        } else {
            (i, false)
        };
        let result = self.restore_into(target, n);
        if result.is_err() && made_editable {
            let tab = &mut self.tabs[target];
            tab.source_dir = tab.store.take().map(|s| s.dir().to_path_buf());
            tab.read_only = true;
            tab.mark_clean();
        }
        result
    }

    fn restore_into(&mut self, target: usize, n: u32) -> Result<(), String> {
        let tab = &mut self.tabs[target];
        if tab.is_dirty() {
            return Err(tr!("project-unsaved-changes"));
        }
        let store = tab.store.as_mut().ok_or_else(|| tr!("project-not-saved"))?;
        let branch = tab
            .based_on
            .and_then(|b| store.info().version(b))
            .map(|v| v.branch.clone())
            .unwrap_or_else(|| store.info().active_branch.clone());
        let new = store.restore(n, &branch).map_err(err)?;
        let (mut snapshot, mut notes) = store.load_version_noted(new).map_err(err)?;
        let prepared = crate::plugin_document::prepare_sections(
            &mut self.plugins.host,
            &mut snapshot,
            &mut notes,
        );
        let mut state = AppState::from_snapshot(snapshot)?;
        // Neu geladen: ein offener langer Schritt gehört zum alten Stand.
        let id = self.tabs[target].id;
        crate::plugin_document::cancel_long_steps(self, Some(id));
        let tab = &mut self.tabs[target];
        state.dark = tab.state.dark;
        state.rebuild_scene();
        tab.replace_state(state);
        tab.based_on = Some(new);
        tab.mark_clean();
        if prepared.upgraded {
            tab.history.forget_saved();
        }
        tab.plugin_pending = prepared.pending;
        if !notes.is_empty() {
            tab.state.message = Some(notes.join("\n"));
        }
        self.preview_opened(target);
        self.active = target;
        self.content_revision += 1;
        self.plugins.document.queue(DocumentEvent::Opened);
        Ok(())
    }

    /// Nach dem Laden eines Stands in den Tab `i`: Er rechnet künftig wie eingestellt im
    /// Hintergrund, und seine Miniatur entsteht aus den Netzen der Ansicht
    /// ([`DocTab::keep_preview`]).
    pub(crate) fn preview_opened(&mut self, i: usize) {
        let on = self.background_on;
        let tab = &mut self.tabs[i];
        tab.state.background_on = on;
        if !tab.is_dirty() {
            tab.keep_preview();
        }
    }

    /// Löscht Version `n` über den beschreibbaren Tab `i`. Beruht der Tab auf dieser Version,
    /// beruht er danach auf der neuen Spitze ihres Zweigs (sonst auf der des aktiven Zweigs),
    /// damit Speichern weiter möglich ist. Offene Ansichten bleiben als Kopien bestehen.
    pub fn delete_version(&mut self, i: usize, n: u32) -> Result<(), String> {
        let tab = self
            .tabs
            .get_mut(i)
            .ok_or_else(|| tr!("project-no-such-tab"))?;
        let store = tab.store.as_mut().ok_or_else(|| tr!("project-not-saved"))?;
        let branch = store.info().version(n).map(|v| v.branch.clone());
        store.delete_version(n).map_err(err)?;
        Self::fix_based_on(tab, branch.as_deref());
        self.content_revision += 1;
        Ok(())
    }

    /// Löscht den Zweig `name` über den beschreibbaren Tab `i` (siehe `delete_version`).
    pub fn delete_branch(&mut self, i: usize, name: &str) -> Result<(), String> {
        let tab = self
            .tabs
            .get_mut(i)
            .ok_or_else(|| tr!("project-no-such-tab"))?;
        let store = tab.store.as_mut().ok_or_else(|| tr!("project-not-saved"))?;
        store.delete_branch(name).map_err(err)?;
        Self::fix_based_on(tab, Some(name));
        self.content_revision += 1;
        Ok(())
    }

    fn fix_based_on(tab: &mut DocTab, branch: Option<&str>) {
        let Some(store) = &tab.store else { return };
        let info = store.info();
        if tab.based_on.is_some_and(|b| info.version(b).is_none()) {
            let new = branch
                .and_then(|b| info.tip(b))
                .or_else(|| info.tip(&info.active_branch));
            tab.based_on = new;
        }
    }

    /// Wählt die Wurzel (Projektordner, wird bei Bedarf angelegt) und merkt sie in der
    /// Konfiguration (gespeichert wird mit `persist_config`).
    ///
    /// Solange gespeicherte Dokumente offen sind, wird die Wurzel nicht gewechselt: ihre Pfade
    /// gehören zur bisherigen Wurzel.
    pub fn choose_root(&mut self, root: &Path) -> Result<(), String> {
        if self.has_saved_documents() {
            return Err(root_locked());
        }
        let lib = Library::open(root).map_err(err)?;
        self.library = Some(lib);
        self.config.root = Some(root.to_path_buf());
        self.library_revision += 1;
        Ok(())
    }

    /// Ist ein Tab mit einem gespeicherten Dokument offen? Dann bleibt die Wurzel, wie sie ist.
    pub fn has_saved_documents(&self) -> bool {
        self.tabs.iter().any(|t| t.path.is_some())
    }

    /// Am Ende jedes Bildes, sobald die Schriftliste da ist: Jeder Tab bekommt sie und setzt
    /// seine Texte neu, wenn das fällig ist ([`DocTab::apply_fonts`], Spec G4). `true`, wenn das
    /// gerade gezeichnete Bild dadurch veraltet ist (dann braucht es ein weiteres).
    pub fn apply_fonts(&mut self, fonts: &std::sync::Arc<planora_text::FontLibrary>) -> bool {
        let mut stale = false;
        for t in &mut self.tabs {
            stale |= t.apply_fonts(fonts);
        }
        stale
    }

    /// Spiegelt, ob die Zwischenablage der Skizze gefüllt ist, in die Sitzungen der Tabs (das
    /// Rechtsklickmenü der Skizze öffnet damit auch ohne Auswahl).
    pub fn sync_sketch_clip_flag(&mut self) {
        let filled = self.sketch_clipboard.is_some();
        for t in &mut self.tabs {
            if let Some(se) = t.state.sketch_session.as_mut() {
                se.clip_filled = filled;
            }
        }
    }

    /// Je Bild: führt den gewählten Befehl des Markierungsmenüs aus (`AppState::list_request`,
    /// auch Kopieren, Ausschneiden, Einfügen der Skizze), noch im selben `update`, startet ein
    /// Werkzeug des Skizzenrads, sobald seine Skizze offen ist, frischt Sperren und Liste des
    /// offenen Menüs auf und gleicht das Abbild der Zwischenablage ab.
    pub fn serve_menu_commands(&mut self) {
        self.serve_list_request();
        self.serve_marking_sketch_tool();
        self.refresh_list_grey();
        self.sync_sketch_clip_flag();
    }

    /// Zeichenbefehl aus dem Skizzenrad ohne offene Skizze (Spec §5.3): läuft, sobald „Skizze
    /// erstellen“ die Skizze geöffnet hat; endet der Wahlmodus ohne Skizze, verfällt er.
    fn serve_marking_sketch_tool(&mut self) {
        let state = &self.active_tab().state;
        let Some(a) = state.marking_sketch_tool else {
            return;
        };
        if state.sketch_session.is_some() {
            self.active_tab_mut().state.marking_sketch_tool = None;
            crate::commands::run_action_from(self, a, crate::commands::Origin::Menu);
        } else if !matches!(
            state.pending_pick,
            Some(crate::state::PendingPick::NewSketch)
        ) {
            self.active_tab_mut().state.marking_sketch_tool = None;
        }
    }

    /// Trägt für das Markierungsmenü des aktiven Tabs ein, welche Plätze des Rads und welche
    /// Befehle der Liste gesperrt sind und warum (`availability`), den Namen hinter
    /// „Wiederholen“ und die Liste samt angehefteten Befehlen. Ohne Menü bleibt alles leer.
    pub fn refresh_list_grey(&mut self) {
        use crate::marking_menu::list::{actions_of, list_for_ws};
        use crate::marking_menu::view::draws_in_sketch;
        use crate::marking_menu::{Dir, Slot, Wheel, slot, slot_action};
        let state = &self.active_tab().state;
        let Some(m) = state.marking.as_ref() else {
            self.active_tab_mut().state.list_grey.clear();
            return;
        };
        let in_sketch = m.in_sketch;
        let list = list_for_ws(self, in_sketch);
        // „Löschen“ ohne Auswahl ist grau (Spec §5.4: der Zug nach links oben löscht nie, was nur
        // unter dem Zeiger liegt).
        let delete_why =
            nothing_to_delete(state).then(|| planora_i18n::tr!("marking-delete-need-selection"));
        let grey: Vec<_> = actions_of(&list)
            .into_iter()
            .filter_map(|a| {
                let why = match crate::command_catalog::availability(self, a) {
                    Err(e) => Some(e),
                    Ok(()) if a == crate::keymap::Action::DeleteSelection => delete_why.clone(),
                    Ok(()) => None,
                };
                why.map(|e| (a, e))
            })
            .collect();
        let open = state.sketch_session.is_some();
        let running = state.running_command().is_some();
        let last = if open {
            self.last_command.sketch_tool()
        } else {
            self.last_command.last()
        };
        let mut slots: Vec<(Slot, String)> = Vec::new();
        for w in [Wheel::Main, Wheel::Sketch] {
            for d in Dir::ALL {
                let s = slot(w, d, running);
                if slots.iter().any(|(x, _)| *x == s) {
                    continue;
                }
                let why = match s {
                    Slot::SketchMenu => None,
                    Slot::Repeat => match last {
                        None => Some(planora_i18n::tr!("marking-repeat-none")),
                        Some(a) => crate::command_catalog::availability(self, a).err(),
                    },
                    s if !open && draws_in_sketch(s) => crate::command_catalog::availability(
                        self,
                        crate::keymap::Action::CreateSketch,
                    )
                    .err(),
                    s => slot_action(s, open)
                        .and_then(|a| crate::command_catalog::availability(self, a).err())
                        .or_else(|| (s == Slot::Delete).then(|| delete_why.clone()).flatten()),
                };
                if let Some(why) = why {
                    slots.push((s, why));
                }
            }
        }
        let repeat = last.map(crate::keymap::Action::label);
        let state = &mut self.active_tab_mut().state;
        state.list_grey = grey;
        if let Some(m) = state.marking.as_mut() {
            m.grey = slots;
            m.repeat = repeat;
            m.list = Some(list);
        }
    }

    /// Der Befehl der Liste des Markierungsmenüs, falls einer gewählt wurde.
    pub fn serve_list_request(&mut self) {
        use crate::command_box::HitAction;
        let Some(hit) = self.active_tab_mut().state.list_request.take() else {
            return;
        };
        match hit {
            HitAction::App(a) => match crate::command_catalog::availability(self, a) {
                Ok(()) => {
                    crate::commands::run_action_from(self, a, crate::commands::Origin::Menu);
                }
                Err(why) => {
                    let state = &mut self.active_tab_mut().state;
                    state.message = None;
                    state.info = Some(why);
                }
            },
            HitAction::Plugin(id) => crate::plugins::run_keys(self, std::slice::from_ref(&id)),
        }
    }

    /// Am Ende jedes Bildes: Änderungen aller Tabs werden Schritte ihres Verlaufs (R3, R4);
    /// `gesture` = Maustaste gedrückt oder Eingabefeld aktiv.
    pub fn observe_history(&mut self, gesture: bool) {
        for t in &mut self.tabs {
            t.observe_history(gesture);
        }
    }

    /// Entsteht in einem Tab gerade ein Verbund-Körper im Hintergrund? Dann ist die Bedienung
    /// gesperrt (Tasten, abgedockte Fenster, Schreiben der Plug-ins), bis er fertig oder
    /// abgebrochen ist.
    pub fn compound_build_running(&self) -> bool {
        self.tabs.iter().any(DocTab::compound_build_running)
    }

    /// Startet und erledigt die Vorbauten von Verbund-Körpern aller Tabs und zeigt das Fenster
    /// des aktiven Tabs ([`crate::compound_build`]); vor [`Workspace::observe_history`] je Bild.
    /// Bringt Befehle zu Ende, die im Hintergrund rechnen ([`crate::background`]), und zeigt den
    /// des aktiven Tabs mit „Abbrechen“.
    pub fn serve_background(&mut self, ctx: &egui::Context) {
        let active = self.active;
        for (i, t) in self.tabs.iter_mut().enumerate() {
            t.state.background_on = self.background_on;
            if let Some((undo, done)) = crate::background::serve(&mut t.state, i == active) {
                done.replay(|| crate::app::jump_history(t, undo));
            }
        }
        crate::opening::serve(self);
        if let Some(o) = &self.opening {
            crate::background::banner(ctx, &o.text(), || {
                o.cancel();
            });
        } else if crate::background::running(&self.active_tab().state) {
            let state = &self.active_tab().state;
            crate::background::banner(ctx, &tr!("background-running"), || {
                crate::background::cancel(state);
            });
        }
    }

    /// Esc bricht ab, was gerade im Hintergrund rechnet; vor den Fenstern aufgerufen, damit es
    /// dort nichts anderes tut.
    pub(crate) fn take_background_escape(&self, ctx: &egui::Context) {
        let state = &self.active_tab().state;
        if (self.opening.is_none() && !crate::background::running(state))
            || crate::viewport::typing(ctx)
            || !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            return;
        }
        match &self.opening {
            Some(o) => o.cancel(),
            None => crate::background::cancel(state),
        }
    }

    /// Öffnet `path` im Hintergrund ([`crate::opening`]); `false`: nicht nötig oder abgeschaltet.
    pub(crate) fn open_ahead(&mut self, path: &NodePath) -> bool {
        self.background_on
            && self.tab_for_path(path).is_none()
            && crate::opening::start(self, path, What::Latest)
    }

    /// Hält ein anderes Programm oder Fenster die Sperre von `path`? Vor einer langen Rechnung
    /// gefragt, damit die Rückfrage gleich kommt. Ein hier beschreibbar offenes Dokument zählt
    /// nicht.
    pub(crate) fn locked_elsewhere(&self, path: &NodePath) -> bool {
        self.tab_for_path(path).is_none()
            && self.library.as_ref().is_some_and(|l| {
                l.document_dir(path)
                    .is_ok_and(|d| planora_project::fsutil::DocLock::is_locked(&d))
            })
    }

    /// Wie [`Workspace::open_ahead`] für eine alte Version; eine offene Ansicht davon braucht es
    /// nicht.
    pub(crate) fn open_version_ahead(&mut self, path: &NodePath, what: What) -> bool {
        let open = match what {
            What::Version(n) | What::Branch(n) => self.version_tab(path, n).is_some(),
            What::Latest | What::TakeOver(_) => false,
            What::Restore { .. } | What::Recover { .. } => false,
        };
        self.background_on && !open && crate::opening::start(self, path, what)
    }

    /// Rechnet Version `n` für das Wiederherstellen im aktiven Tab; `false`: abgeschaltet oder es
    /// ginge ohnehin nicht ([`Workspace::restore_version`] nennt dann den Grund).
    pub(crate) fn restore_ahead(&mut self, n: u32) -> bool {
        let t = self.active_tab();
        let (tab, Some(path)) = (t.id, t.path.clone()) else {
            return false;
        };
        let dirty = match self.tab_for_path(&path) {
            Some(i) => self.tabs[i].is_dirty(),
            None => t.is_dirty(),
        };
        // Gesperrt: [`Workspace::restore_version`] scheitert gleich mit dem Grund.
        !dirty
            && !self.locked_elsewhere(&path)
            && self.open_version_ahead(&path, What::Restore { tab, n })
    }

    /// Der Tab, der Version `n` schreibgeschützt zeigt.
    fn version_tab(&self, path: &NodePath, n: u32) -> Option<usize> {
        self.tabs
            .iter()
            .position(|t| t.read_only && t.path.as_ref() == Some(path) && t.based_on == Some(n))
    }

    pub fn serve_compound_builds(&mut self, ctx: &egui::Context) {
        for t in &mut self.tabs {
            let repaint = ctx.clone();
            if crate::compound_build::serve(t, move || repaint.request_repaint()) {
                ctx.request_repaint();
            }
        }
        if let Some(run) = &self.active_tab().compound_build {
            crate::compound_build::show(ctx, run);
        }
        crate::detach::set_document_locked(ctx, self.compound_build_running());
    }

    /// Speichert die gewählte Wurzel; Fehler sind nicht schlimm. Nur `root` wird in den Stand
    /// der Datei geschrieben, die Favoriten auf der Platte bleiben (eine andere Instanz kann
    /// sie inzwischen geändert haben) und werden übernommen. Ist die Datei unlesbar, wird sie
    /// wie bisher mit dem Stand im Speicher ersetzt: die Wurzel ist eine bewusste Wahl.
    ///
    /// Noch nicht gespeicherte Favoriten-Änderungen werden dabei mit geschrieben.
    pub fn persist_config(&mut self) {
        self.try_persist_config();
    }

    /// Wie [`Workspace::persist_config`]; `true`, wenn die Datei geschrieben wurde (auch über
    /// den Ersatz einer unlesbaren Datei).
    pub fn try_persist_config(&mut self) -> bool {
        let root = self.config.root.clone();
        let pending = std::mem::take(&mut self.favorites_pending);
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let keys = self.pending_keys();
        let updates = self.pending_update_settings();
        let theme = self.pending_theme();
        let language = self.pending_language();
        let length_unit = self.pending_length_unit();
        let sketch_grid = self.pending_sketch_grid();
        // Mit den Plug-ins auch der Zeitpunkt ihrer letzten Prüfung auf Updates.
        let plugins = self
            .plugins_pending
            .then(|| (self.config.plugins.clone(), self.config.last_plugin_check));
        // Entwicklermodus, „Bei Änderung neu laden“ und Dev-Ordner gehören zu den Plug-ins.
        let plugin_dev = self.plugins_pending.then(|| self.config.plugin_dev.clone());
        let catalog_hint = self.catalog_hint_pending;
        let pins = self.pins_pending.then(|| {
            (
                self.config.verknuepfungen_modell.clone(),
                self.config.verknuepfungen_skizze.clone(),
            )
        });
        let mut full = None;
        let written = Config::update_at(&self.config_path, |c| {
            c.root = root;
            full = apply_changes(&pending, &mut c.favorites);
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(t) = theme {
                c.theme = t;
            }
            if let Some(l) = language {
                c.language = l;
            }
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
            if let Some((p, checked)) = plugins {
                c.plugins = p;
                c.last_plugin_check = checked;
            }
            if let Some(d) = plugin_dev {
                c.plugin_dev = d;
            }
            if catalog_hint {
                c.catalog_hint_shown = true;
            }
            if let Some((model, sketch)) = pins {
                c.verknuepfungen_modell = model;
                c.verknuepfungen_skizze = sketch;
            }
        });
        match written {
            Ok(disk) => {
                self.config.favorites = disk.favorites;
                if full.is_some() {
                    self.favorites_notice = full;
                }
                self.panel_transparency_pending = false;
                self.keys_pending = false;
                self.update_settings_pending = false;
                self.theme_pending = false;
                self.language_pending = false;
                self.length_unit_pending = false;
                self.sketch_grid_pending = false;
                self.plugins_pending = false;
                self.catalog_hint_pending = false;
                self.pins_pending = false;
                true
            }
            Err(_) => {
                // Ersatz der unlesbaren Datei mit dem ganzen Stand im Speicher (samt allem
                // Vorgemerkten). Die abgedockten Fenster mit ihrem aktuellen Stand, nicht dem vom
                // Programmstart; liegt der während eines Bilds im egui-Kontext, schreibt das Ende
                // des Bilds ihn nach (`PlanoraApp::ui`, `save_if_dirty`).
                match self.detach.windows() {
                    Some(w) => self.config.detached = w.clone(),
                    None => self.detach.mark_dirty(),
                }
                let saved = self.config.save_to(&self.config_path).is_ok();
                if saved {
                    self.panel_transparency_pending = false;
                    self.keys_pending = false;
                    self.update_settings_pending = false;
                    self.theme_pending = false;
                    self.language_pending = false;
                    self.length_unit_pending = false;
                    self.sketch_grid_pending = false;
                    self.plugins_pending = false;
                    self.catalog_hint_pending = false;
                    self.pins_pending = false;
                } else {
                    self.favorites_pending = pending;
                }
                saved
            }
        }
    }

    /// Durchsichtigkeit der Panels in Prozent (0 bis 80, Einstellungen → Darstellung).
    pub fn panel_transparency(&self) -> u8 {
        clamp_panel_transparency(self.config.panel_transparency)
    }

    /// Setzt die Durchsichtigkeit (auf 0 bis 80 begrenzt), sie wirkt sofort, und speichert sie
    /// gleich in [`Workspace::config_path`]; `true`, wenn geschrieben wurde. Nur dieses Feld
    /// wird in den Stand der Datei geschrieben (Wurzel und Favoriten bleiben). Lässt sich die
    /// Datei nicht lesen oder schreiben, bleibt sie unangetastet; der Wert gilt dann für die
    /// Sitzung und wird beim nächsten gelungenen Schreiben mit gespeichert.
    pub fn set_panel_transparency(&mut self, percent: u8) -> bool {
        let percent = clamp_panel_transparency(percent);
        self.config.panel_transparency = percent;
        // Vorgemerkte Tasten und Update-Felder kommen mit (wie in `try_persist_config`).
        let keys = self.pending_keys();
        let updates = self.pending_update_settings();
        let theme = self.pending_theme();
        let language = self.pending_language();
        let length_unit = self.pending_length_unit();
        let sketch_grid = self.pending_sketch_grid();
        let written = Config::update_at(&self.config_path, |c| {
            c.panel_transparency = percent;
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(t) = theme {
                c.theme = t;
            }
            if let Some(l) = language {
                c.language = l;
            }
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
        })
        .is_ok();
        self.panel_transparency_pending = !written;
        if written {
            self.keys_pending = false;
            self.update_settings_pending = false;
            self.theme_pending = false;
            self.language_pending = false;
            self.length_unit_pending = false;
            self.sketch_grid_pending = false;
        }
        written
    }

    /// Das Design, wenn es zum Schreiben vorgemerkt ist.
    fn pending_theme(&self) -> Option<Option<String>> {
        self.theme_pending.then(|| self.config.theme.clone())
    }

    /// Wählt das helle oder dunkle Design (Ansicht-Menü): wirkt sofort in allen Tabs und wird
    /// gleich in [`Workspace::config_path`] gespeichert (Feld `theme`); `true`, wenn geschrieben
    /// wurde. Sonst gilt die Wahl für die Sitzung und kommt beim nächsten gelungenen Schreiben
    /// mit ([`Workspace::theme_pending`]); die Datei bleibt dann unangetastet. Anders als
    /// [`Workspace::set_dark`] berührt dies die Konfiguration.
    pub fn set_theme(&mut self, dark: bool) -> bool {
        self.set_dark(dark);
        self.plugins
            .host
            .set_environment(crate::plugins::environment(dark));
        let name = if dark { THEME_DARK } else { THEME_LIGHT };
        self.config.theme = Some(name.to_string());
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let keys = self.pending_keys();
        let updates = self.pending_update_settings();
        let language = self.pending_language();
        let length_unit = self.pending_length_unit();
        let sketch_grid = self.pending_sketch_grid();
        let written = Config::update_at(&self.config_path, |c| {
            c.theme = Some(name.to_string());
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(l) = language {
                c.language = l;
            }
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
        })
        .is_ok();
        self.theme_pending = !written;
        if written {
            self.panel_transparency_pending = false;
            self.keys_pending = false;
            self.update_settings_pending = false;
            self.language_pending = false;
            self.length_unit_pending = false;
            self.sketch_grid_pending = false;
        }
        written
    }

    /// Die Maßeinheit, wenn sie zum Schreiben vorgemerkt ist.
    fn pending_length_unit(&self) -> Option<Option<String>> {
        self.length_unit_pending
            .then(|| self.config.length_unit.clone())
    }

    /// Gespeicherte Wahl der Maßeinheit (Id `mm` oder `in`); ohne Wahl keine.
    pub fn length_unit_id(&self) -> Option<&str> {
        self.config.length_unit.as_deref()
    }

    /// Wählt die Maßeinheit der Anzeige (Einstellungen → Darstellung): wirkt sofort (globale
    /// Einheit, nächstes Bild) und wird gleich in [`Workspace::config_path`] gespeichert (Feld
    /// `length_unit`); `true`, wenn geschrieben wurde. Sonst gilt die Wahl für die Sitzung und
    /// kommt beim nächsten gelungenen Schreiben mit ([`Workspace::length_unit_pending`]).
    pub fn set_length_unit(&mut self, unit: planora_i18n::DisplayUnit) -> bool {
        planora_i18n::set_global_unit(unit);
        let dark = self.active_tab().state.dark;
        self.plugins
            .host
            .set_environment(crate::plugins::environment(dark));
        // Parameter im Text (Skizzen 11b): Längen stehen in der Anzeigeeinheit im Text.
        for t in &mut self.tabs {
            t.reshape_due = true;
        }
        let id = unit.id().to_string();
        self.config.length_unit = Some(id.clone());
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let keys = self.pending_keys();
        let updates = self.pending_update_settings();
        let theme = self.pending_theme();
        let language = self.pending_language();
        let sketch_grid = self.pending_sketch_grid();
        let written = Config::update_at(&self.config_path, |c| {
            c.length_unit = Some(id);
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(t) = theme {
                c.theme = t;
            }
            if let Some(l) = language {
                c.language = l;
            }
        })
        .is_ok();
        self.length_unit_pending = !written;
        if written {
            self.sketch_grid_pending = false;
            self.panel_transparency_pending = false;
            self.keys_pending = false;
            self.update_settings_pending = false;
            self.theme_pending = false;
            self.language_pending = false;
        }
        written
    }

    /// Stellt „Ebenen anzeigen“ und „Drehgriffe anzeigen“ der Triade der 3D-Skizze ein und
    /// speichert beide gleich in [`Workspace::config_path`] (Felder `show_triad_planes`,
    /// `show_triad_handles`); `true`, wenn geschrieben wurde. Sonst gilt die Wahl für die
    /// Sitzung. Die Tabs bekommen den Stand über [`Workspace::sync_triad_view`].
    pub fn set_triad_view(&mut self, planes: bool, handles: bool) -> bool {
        self.config.show_triad_planes = planes;
        self.config.show_triad_handles = handles;
        Config::update_at(&self.config_path, |c| {
            c.show_triad_planes = planes;
            c.show_triad_handles = handles;
        })
        .is_ok()
    }

    /// Stellt die Schalter der „Objektsichtbarkeit“ ein und speichert sie gleich in
    /// [`Workspace::config_path`] (Feld `hidden_objects`, nur ausgeschaltete; unbekannte
    /// Kennungen der Datei bleiben); `true`, wenn geschrieben wurde. Sonst gilt die Wahl für die
    /// Sitzung. Die Tabs bekommen den Stand über [`Workspace::sync_object_visibility`].
    pub fn set_object_visibility(&mut self, v: crate::object_visibility::ObjectVisibility) -> bool {
        self.config.hidden_objects = v.hidden_ids(&self.config.hidden_objects);
        Config::update_at(&self.config_path, |c| {
            c.hidden_objects = v.hidden_ids(&c.hidden_objects);
        })
        .is_ok()
    }

    /// Je Bild wie [`Workspace::sync_triad_view`] für die „Objektsichtbarkeit“: Hat ein Tab einen
    /// Schalter betätigt ([`AppState::object_visibility_changed`]), wird der Stand gespeichert
    /// und in alle Tabs kopiert; sonst bekommt der aktive Tab den Stand der Konfiguration.
    pub fn sync_object_visibility(&mut self) {
        use crate::object_visibility::ObjectVisibility;
        let changed = self.tabs.iter_mut().find_map(|t| {
            std::mem::take(&mut t.state.object_visibility_changed)
                .then_some(t.state.object_visibility)
        });
        if let Some(v) = changed {
            self.set_object_visibility(v);
            for tab in &mut self.tabs {
                if tab.state.object_visibility != v {
                    tab.state.object_visibility = v;
                    tab.state.drop_switched_off_selection();
                }
            }
        } else {
            let v = ObjectVisibility::from_hidden(&self.config.hidden_objects);
            self.active_tab_mut().state.object_visibility = v;
        }
    }

    /// Die Schalter von Skizzenraster und Fang, wenn sie zum Schreiben vorgemerkt sind.
    fn pending_sketch_grid(&self) -> Option<(bool, bool)> {
        self.sketch_grid_pending
            .then_some((self.config.sketch_grid, self.config.sketch_snap))
    }

    /// Stellt Skizzenraster und Fang ein und speichert beide gleich in
    /// [`Workspace::config_path`] (Felder `sketch_grid`, `sketch_snap`); `true`, wenn geschrieben
    /// wurde. Sonst gilt die Wahl für die Sitzung und kommt beim nächsten gelungenen Schreiben mit
    /// ([`Workspace::sketch_grid_pending`]). Wie [`Workspace::set_length_unit`].
    pub fn set_sketch_grid(&mut self, grid: bool, snap: bool) -> bool {
        self.config.sketch_grid = grid;
        self.config.sketch_snap = snap;
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let keys = self.pending_keys();
        let updates = self.pending_update_settings();
        let theme = self.pending_theme();
        let language = self.pending_language();
        let length_unit = self.pending_length_unit();
        let written = Config::update_at(&self.config_path, |c| {
            c.sketch_grid = grid;
            c.sketch_snap = snap;
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(t) = theme {
                c.theme = t;
            }
            if let Some(l) = language {
                c.language = l;
            }
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
        })
        .is_ok();
        self.sketch_grid_pending = !written;
        if written {
            self.panel_transparency_pending = false;
            self.keys_pending = false;
            self.update_settings_pending = false;
            self.theme_pending = false;
            self.language_pending = false;
            self.length_unit_pending = false;
        }
        written
    }

    /// Je Bild: Hat ein Tab einen Schalter betätigt ([`AppState::sketch_grid_changed`]), wird sein
    /// Stand gespeichert und in alle Tabs kopiert; sonst bekommt der aktive Tab den Stand der
    /// Konfiguration (so übernehmen ihn auch neue Tabs).
    pub fn sync_sketch_grid(&mut self) {
        let changed = self.tabs.iter_mut().find_map(|t| {
            std::mem::take(&mut t.state.sketch_grid_changed)
                .then_some((t.state.sketch_show_grid, t.state.sketch_snap_grid))
        });
        if let Some((grid, snap)) = changed {
            self.set_sketch_grid(grid, snap);
            for tab in &mut self.tabs {
                tab.state.sketch_show_grid = grid;
                tab.state.sketch_snap_grid = snap;
            }
        } else {
            let (grid, snap) = (self.config.sketch_grid, self.config.sketch_snap);
            let state = &mut self.active_tab_mut().state;
            state.sketch_show_grid = grid;
            state.sketch_snap_grid = snap;
        }
    }

    /// Je Bild wie [`Workspace::sync_sketch_grid`] für „Ebenen anzeigen“ und „Drehgriffe
    /// anzeigen“ der Triade: Hat ein Tab einen Haken im Menü betätigt
    /// ([`AppState::triad_view_changed`]), wird der Stand gespeichert und in alle Tabs kopiert;
    /// sonst bekommt der aktive Tab den Stand der Konfiguration.
    pub fn sync_triad_view(&mut self) {
        let changed = self.tabs.iter_mut().find_map(|t| {
            std::mem::take(&mut t.state.triad_view_changed)
                .then_some((t.state.triad_planes, t.state.triad_handles))
        });
        if let Some((planes, handles)) = changed {
            self.set_triad_view(planes, handles);
            for tab in &mut self.tabs {
                tab.state.triad_planes = planes;
                tab.state.triad_handles = handles;
            }
        } else {
            let (planes, handles) = (
                self.config.show_triad_planes,
                self.config.show_triad_handles,
            );
            let state = &mut self.active_tab_mut().state;
            state.triad_planes = planes;
            state.triad_handles = handles;
        }
    }

    /// Je Bild: Hat ein Tab Werkzeug, Filter oder Priorität der Auswahl geändert
    /// ([`AppState::tools_changed`]), gilt der Stand für alle Tabs; sonst bekommt der aktive Tab
    /// den gemeinsamen Stand. Nicht gespeichert (TP 8).
    pub fn sync_selection_tools(&mut self) {
        if let Some(tools) = self
            .tabs
            .iter_mut()
            .find_map(|t| std::mem::take(&mut t.state.tools_changed).then(|| t.state.tools.clone()))
        {
            self.selection_tools = tools;
            for tab in &mut self.tabs {
                tab.state.tools = self.selection_tools.clone();
                tab.state.tools_changed = false;
            }
        } else {
            let tools = self.selection_tools.clone();
            self.active_tab_mut().state.tools = tools;
        }
    }

    /// Die Sprache, wenn sie zum Schreiben vorgemerkt ist.
    fn pending_language(&self) -> Option<Option<String>> {
        self.language_pending.then(|| self.config.language.clone())
    }

    /// Gespeicherte Wahl der Sprache (Id wie `en`); ohne Wahl keine.
    pub fn language_id(&self) -> Option<&str> {
        self.config.language.as_deref()
    }

    /// Wählt die Sprache (Einstellungen → Darstellung): wirkt sofort im ganzen Programm (globale
    /// Sprache, nächstes Bild) und wird gleich in [`Workspace::config_path`] gespeichert (Feld
    /// `language`); `true`, wenn geschrieben wurde. Sonst gilt die Wahl für die Sitzung und kommt
    /// beim nächsten gelungenen Schreiben mit ([`Workspace::language_pending`]); die Datei bleibt
    /// dann unangetastet. Wie [`Workspace::set_theme`].
    pub fn set_language(&mut self, lang: &planora_i18n::Lang) -> bool {
        planora_i18n::set_global(lang.clone());
        // Beschriftungen der Plug-in-Befehle und `host-info` später gestarteter Plug-ins.
        let dark = self.active_tab().state.dark;
        self.plugins
            .host
            .set_environment(crate::plugins::environment(dark));
        // Parameter im Text (Skizzen 11b): Das Dezimalzeichen im Text folgt der Sprache.
        for t in &mut self.tabs {
            t.reshape_due = true;
        }
        let id = lang.id().to_string();
        self.config.language = Some(id.clone());
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let keys = self.pending_keys();
        let updates = self.pending_update_settings();
        let length_unit = self.pending_length_unit();
        let sketch_grid = self.pending_sketch_grid();
        let theme = self.pending_theme();
        let written = Config::update_at(&self.config_path, |c| {
            c.language = Some(id);
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(t) = theme {
                c.theme = t;
            }
        })
        .is_ok();
        self.language_pending = !written;
        if written {
            self.panel_transparency_pending = false;
            self.keys_pending = false;
            self.update_settings_pending = false;
            self.length_unit_pending = false;
            self.sketch_grid_pending = false;
            self.theme_pending = false;
        }
        written
    }

    /// Die Abweichungen der Tastenbelegung, wenn sie zum Schreiben vorgemerkt sind.
    fn pending_keys(&self) -> Option<std::collections::BTreeMap<String, Vec<String>>> {
        self.keys_pending.then(|| self.config.keys.clone())
    }

    /// Die Update-Felder, wenn sie zum Schreiben vorgemerkt sind.
    fn pending_update_settings(&self) -> Option<UpdateSettings> {
        self.update_settings_pending
            .then(|| UpdateSettings::of(&self.config))
    }

    /// Update-Kanal (Einstellungen → Updates); eine unbekannte Kennung gilt als Dev.
    pub fn update_channel(&self) -> Channel {
        Channel::from_id(&self.config.update_channel).unwrap_or(Channel::Dev)
    }

    /// Setzt den Update-Kanal und speichert ihn (wie [`Workspace::set_panel_transparency`]).
    pub fn set_update_channel(&mut self, channel: Channel) -> bool {
        self.config.update_channel = channel.id().to_string();
        self.save_update_field(|u, c| c.update_channel = u.channel)
    }

    /// Beim Start nach Updates suchen?
    pub fn update_check_enabled(&self) -> bool {
        self.config.update_check
    }

    /// Schaltet das Suchen beim Start und speichert es.
    pub fn set_update_check(&mut self, on: bool) -> bool {
        self.config.update_check = on;
        self.save_update_field(|u, c| c.update_check = u.check)
    }

    /// Zeitpunkt der letzten Prüfung (Sekunden seit 1970, UTC).
    pub fn last_update_check(&self) -> Option<u64> {
        self.config.last_update_check
    }

    /// Merkt den Zeitpunkt der letzten Prüfung und speichert ihn.
    pub fn set_last_update_check(&mut self, unix_seconds: u64) -> bool {
        self.config.last_update_check = Some(unix_seconds);
        self.save_update_field(|u, c| c.last_update_check = u.last_check)
    }

    /// Merkt, dass der Hinweis auf den Katalog der Zusatzmodule beantwortet ist, und speichert
    /// das gleich ([`Workspace::try_persist_config`]); misslingt das Schreiben, gilt es für die
    /// Sitzung und kommt mit dem nächsten gelungenen Schreiben in die Datei.
    pub fn mark_catalog_hint_shown(&mut self) -> bool {
        self.config.catalog_hint_shown = true;
        self.catalog_hint_pending = true;
        self.try_persist_config()
    }

    /// Übersprungene Version; ein unlesbarer Text gilt als keine.
    pub fn skipped_version(&self) -> Option<Version> {
        Version::parse(self.config.skipped_version.as_deref()?).ok()
    }

    /// Setzt oder leert die übersprungene Version und speichert sie.
    pub fn set_skipped_version(&mut self, version: Option<Version>) -> bool {
        self.config.skipped_version = version.map(|v| v.to_string());
        self.save_update_field(|u, c| c.skipped_version = u.skipped)
    }

    /// Begonnenes Update (von, auf); unlesbare Versionen gelten als keines.
    pub fn pending_update(&self) -> Option<(Version, Version)> {
        let p = self.config.update_pending.as_ref()?;
        Some((Version::parse(&p.from).ok()?, Version::parse(&p.to).ok()?))
    }

    /// Merkt ein begonnenes Update oder leert es und speichert das.
    pub fn set_pending_update(&mut self, update: Option<(Version, Version)>) -> bool {
        self.set_pending_update_with_window(update, None)
    }

    /// Wie [`Workspace::set_pending_update`], dazu das Fenster der laufenden Version, in dessen
    /// Größe und Lage die neue Version öffnet.
    pub fn set_pending_update_with_window(
        &mut self,
        update: Option<(Version, Version)>,
        window: Option<WindowState>,
    ) -> bool {
        self.config.update_pending = update.map(|(from, to)| PendingUpdate {
            from: from.to_string(),
            to: to.to_string(),
            window,
        });
        self.save_update_field(|u, c| c.update_pending = u.pending)
    }

    /// Ausführliches Protokoll an (Einstellungen → Updates)?
    pub fn verbose_log(&self) -> bool {
        self.config.verbose_log
    }

    /// Schaltet das ausführliche Protokoll; es wirkt sofort ([`crate::diag::set_verbose`]) und
    /// wird gespeichert wie ein Update-Feld (misslingt das, gilt es für die Sitzung und kommt
    /// beim nächsten gelungenen Schreiben mit). `true`, wenn geschrieben wurde.
    pub fn set_verbose_log(&mut self, on: bool) -> bool {
        self.config.verbose_log = on;
        crate::diag::set_verbose(on);
        self.save_update_field(|u, c| c.verbose_log = u.verbose)
    }

    /// „Zoomrichtung umkehren“ an (Einstellungen → Tastenkürzel)?
    pub fn zoom_reversed(&self) -> bool {
        self.config.zoom_reversed
    }

    /// Schaltet die Zoomrichtung des Mausrads; sie wirkt ab dem nächsten Bild und wird wie ein
    /// Update-Feld gespeichert. `true`, wenn geschrieben wurde.
    pub fn set_zoom_reversed(&mut self, on: bool) -> bool {
        self.config.zoom_reversed = on;
        self.save_update_field(|u, c| c.zoom_reversed = u.zoom_reversed)
    }

    /// Name für Zeichnungen (Einstellungen → Projekte), leer, solange keiner eingetragen ist.
    pub fn drawing_author(&self) -> &str {
        self.config.drawing_author.as_deref().unwrap_or("")
    }

    /// Setzt das Standardmaterial neuer Dokumente (Einstellungen, 10b; `None`: „Kein
    /// Material“) und speichert es; `false`, wenn das Schreiben misslang (dann gilt es für die
    /// Sitzung). Offene Dokumente behalten ihr eigenes Standardmaterial.
    pub fn set_default_material_setting(&mut self, id: Option<&str>) -> bool {
        let id = id.map(str::to_string);
        self.config.materials.default = id.clone();
        Config::update_at(&self.config_path, |c| c.materials.default = id).is_ok()
    }

    /// Setzt den Namen für Zeichnungen (bereinigt wie im Schriftfeld; leer heißt keiner). Er gilt
    /// sofort für neue Zeichnungen ([`planora_drawing::sheet_info::set_author`]) und wird
    /// gespeichert wie ein Update-Feld. `true`, wenn geschrieben wurde.
    pub fn set_drawing_author(&mut self, name: &str) -> bool {
        let name = planora_drawing::sheet_info::clean_user(name);
        planora_drawing::sheet_info::set_author(&name);
        self.config.drawing_author = (!name.is_empty()).then_some(name);
        self.save_update_field(|u, c| c.drawing_author = u.author)
    }

    /// Das Fenster des begonnenen Updates, falls gemerkt.
    pub fn pending_window(&self) -> Option<WindowState> {
        self.config.update_pending.as_ref()?.window
    }

    /// Speichert ein Update-Feld (schon in `config` gesetzt) gleich in
    /// [`Workspace::config_path`], über denselben Weg wie
    /// [`Workspace::set_panel_transparency`]: `copy` überträgt nur dieses Feld in den Stand der
    /// Datei, alles andere bleibt (Vorgemerktes kommt mit, vorgemerkte Update-Felder alle).
    /// `true`, wenn geschrieben wurde. Lässt sich die Datei nicht lesen oder schreiben, bleibt
    /// sie unangetastet; der Wert gilt dann für die Sitzung und wird beim nächsten gelungenen
    /// Schreiben mit gespeichert ([`Workspace::update_settings_pending`]).
    fn save_update_field(&mut self, copy: impl FnOnce(UpdateSettings, &mut Config)) -> bool {
        let current = UpdateSettings::of(&self.config);
        let all = self.update_settings_pending;
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let keys = self.pending_keys();
        let theme = self.pending_theme();
        let language = self.pending_language();
        let length_unit = self.pending_length_unit();
        let sketch_grid = self.pending_sketch_grid();
        let written = Config::update_at(&self.config_path, |c| {
            if all {
                current.apply(c);
            } else {
                copy(current, c);
            }
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(t) = theme {
                c.theme = t;
            }
            if let Some(l) = language {
                c.language = l;
            }
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
        })
        .is_ok();
        self.update_settings_pending = !written;
        if written {
            self.theme_pending = false;
            self.language_pending = false;
            self.length_unit_pending = false;
            self.sketch_grid_pending = false;
            self.panel_transparency_pending = false;
            self.keys_pending = false;
        }
        written
    }

    /// Übernimmt eine geänderte Tastenbelegung; sie wirkt sofort und wird gleich in
    /// [`Workspace::config_path`] gespeichert (nur ihre Abweichungen von der Voreinstellung,
    /// Abschnitt `keys`); `true`, wenn geschrieben wurde. Nur dieser Abschnitt wird in den Stand
    /// der Datei geschrieben (Wurzel, Favoriten und Durchsichtigkeit bleiben; eine vorgemerkte
    /// Durchsichtigkeit kommt mit). Lässt sich die Datei nicht lesen oder schreiben, bleibt sie
    /// unangetastet; die Belegung gilt dann für die Sitzung und wird beim nächsten gelungenen
    /// Schreiben mit gespeichert ([`Workspace::keys_pending`]). Nach dem Schreiben steht nur noch
    /// die neue Belegung in der Datei: die Hinweise auf beim Laden Übergangenes
    /// ([`Workspace::key_notes`]) sind dann erledigt und werden geleert.
    pub fn set_keymap(&mut self, km: Keymap) -> bool {
        let keys = km.to_overrides();
        self.keymap = km;
        self.config.keys = keys.clone();
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let updates = self.pending_update_settings();
        let theme = self.pending_theme();
        let language = self.pending_language();
        let length_unit = self.pending_length_unit();
        let sketch_grid = self.pending_sketch_grid();
        let written = Config::update_at(&self.config_path, |c| {
            c.keys = keys;
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(t) = theme {
                c.theme = t;
            }
            if let Some(l) = language {
                c.language = l;
            }
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
        })
        .is_ok();
        self.keys_pending = !written;
        if written {
            self.panel_transparency_pending = false;
            self.update_settings_pending = false;
            self.theme_pending = false;
            self.language_pending = false;
            self.length_unit_pending = false;
            self.sketch_grid_pending = false;
            self.key_notes.clear();
        }
        written
    }

    /// Gemeinsamer Stand der Schnellzugriffe für die Dateiauswahlen eines Bildes: Favoriten aus
    /// der Konfiguration, Projektordner = gewählte Wurzel oder ihre Vorgabe.
    pub fn places(&self) -> Places {
        Places {
            favorites: self.config.favorites.clone(),
            project_root: Some(
                self.config
                    .root
                    .clone()
                    .unwrap_or_else(Config::default_root),
            ),
            changes: Vec::new(),
            drives: None,
            notice: self.favorites_notice.clone(),
        }
    }

    /// Übernimmt geänderte Favoriten und speichert sie gleich (in [`Workspace::config_path`]);
    /// `true`, wenn geschrieben wurde. Gelesen, geändert, geschrieben: Die Änderungen werden
    /// auf den Stand der Datei angewandt, deren Wurzel und fremde Favoriten bleiben (eine
    /// andere Instanz oder eine beim Start kurz unlesbare Datei überschreibt so nichts).
    ///
    /// Lässt sich die Datei nicht lesen oder schreiben, bleibt sie unangetastet; die
    /// Änderungen bleiben im Speicher (in der Leiste zu sehen) und vorgemerkt
    /// ([`Workspace::favorites_pending`]) und werden beim nächsten gelungenen Schreiben mit
    /// angewandt, sonst gelten sie bis Programmende. Ist die Liste auf der Platte schon voll
    /// (eine andere Instanz), fehlt der neue Favorit danach und die Auswahl meldet
    /// [`crate::places::favorites_full`].
    pub fn save_places(&mut self, places: Places) -> bool {
        // Die Meldung des letzten Speicherns hat eine Auswahl übernommen (Feld geleert).
        if places.notice.is_none() {
            self.favorites_notice = None;
        }
        if !places.changed() {
            return false;
        }
        let mut all = std::mem::take(&mut self.favorites_pending);
        all.extend(places.changes);
        let mut full = None;
        // Vorgemerkte Durchsichtigkeit, Tasten und Update-Felder kommen mit (wie in
        // `try_persist_config`).
        let transparency = self
            .panel_transparency_pending
            .then(|| self.panel_transparency());
        let keys = self.pending_keys();
        let updates = self.pending_update_settings();
        let theme = self.pending_theme();
        let language = self.pending_language();
        let length_unit = self.pending_length_unit();
        let sketch_grid = self.pending_sketch_grid();
        let written = Config::update_at(&self.config_path, |c| {
            full = apply_changes(&all, &mut c.favorites);
            if let Some(t) = transparency {
                c.panel_transparency = t;
            }
            if let Some(k) = keys {
                c.keys = k;
            }
            if let Some(u) = updates {
                u.apply(c);
            }
            if let Some(t) = theme {
                c.theme = t;
            }
            if let Some(l) = language {
                c.language = l;
            }
            if let Some(u) = length_unit {
                c.length_unit = u;
            }
            if let Some((grid, snap)) = sketch_grid {
                c.sketch_grid = grid;
                c.sketch_snap = snap;
            }
        });
        match written {
            Ok(disk) => {
                self.config.favorites = disk.favorites;
                self.favorites_notice = full;
                self.panel_transparency_pending = false;
                self.keys_pending = false;
                self.update_settings_pending = false;
                self.theme_pending = false;
                self.language_pending = false;
                self.length_unit_pending = false;
                self.sketch_grid_pending = false;
                true
            }
            Err(_) => {
                self.config.favorites = places.favorites;
                self.favorites_pending = all;
                false
            }
        }
    }

    /// Schreibt für geänderte, gespeicherte Dokumente eine Autosicherung, wenn das Intervall
    /// seit der letzten abgelaufen ist. Gesichert wird der Dokumentstand; der Entwurf einer
    /// gerade offenen Skizze ist nicht darin (er kommt erst beim Schließen der Skizze ins
    /// Dokument). Tabs mit unbeantwortetem Angebot oder unlesbarer Sicherung werden
    /// übersprungen, damit deren Datei nicht überschrieben wird. Auch ein fehlgeschlagener
    /// Versuch zählt als Versuch: der nächste kommt erst nach dem Intervall.
    pub fn autosave_tick(&mut self, now: Instant) {
        let interval = self.autosave_interval;
        for t in &mut self.tabs {
            t.drop_stale_autosave();
            if t.read_only
                || !t.owns_autosave()
                || !t.is_dirty()
                || t.state.document.edit_count() == t.autosaved_edits
            {
                continue;
            }
            if now.saturating_duration_since(t.last_autosave) < interval {
                continue;
            }
            let Some(store) = &t.store else { continue };
            if store
                .write_autosave(t.based_on, &t.state.snapshot())
                .is_ok()
            {
                t.autosaved_edits = t.state.document.edit_count();
                t.autosave_written = true;
            }
            t.last_autosave = now;
        }
    }
}

/// Die Update-Felder der Konfiguration zum Übertragen in den Stand der Datei.
struct UpdateSettings {
    channel: String,
    check: bool,
    last_check: Option<u64>,
    skipped: Option<String>,
    pending: Option<PendingUpdate>,
    /// Ausführliches Protokoll (Einstellungen → Updates); fährt hier mit, damit es auf allen
    /// Schreibwegen mitgeht wie die Update-Felder.
    verbose: bool,
    /// „Zoomrichtung umkehren“ (Einstellungen → Tastenkürzel); fährt hier mit wie `verbose`.
    zoom_reversed: bool,
    /// Name für Zeichnungen (Einstellungen → Projekte); fährt hier mit wie `verbose`.
    author: Option<String>,
}

impl UpdateSettings {
    fn of(c: &Config) -> UpdateSettings {
        UpdateSettings {
            channel: c.update_channel.clone(),
            check: c.update_check,
            last_check: c.last_update_check,
            skipped: c.skipped_version.clone(),
            pending: c.update_pending.clone(),
            verbose: c.verbose_log,
            zoom_reversed: c.zoom_reversed,
            author: c.drawing_author.clone(),
        }
    }

    /// Schreibt alle Update-Felder in `c`.
    fn apply(self, c: &mut Config) {
        c.update_channel = self.channel;
        c.update_check = self.check;
        c.last_update_check = self.last_check;
        c.skipped_version = self.skipped;
        c.update_pending = self.pending;
        c.verbose_log = self.verbose;
        c.zoom_reversed = self.zoom_reversed;
        c.drawing_author = self.author;
    }
}

/// Wendet Favoriten-Änderungen der Reihe nach an; die erste Meldung (volle Liste) oder `None`.
fn apply_changes(changes: &[FavoriteChange], favorites: &mut Vec<PathBuf>) -> Option<String> {
    let mut first = None;
    for ch in changes {
        if let Err(e) = ch.apply(favorites) {
            first.get_or_insert(e);
        }
    }
    first
}

/// Gibt es nichts, was „Löschen“ träfe? Bei offener Skizze zählt nur die Skizzenauswahl, sonst die
/// Auswahl der Ansicht, ein gewählter Schritt oder Körper, die Auswahl der Zeitleiste und wie bei
/// der Taste Entf eine im Browser gewählte Skizzengruppe oder Analyse.
pub(crate) fn nothing_to_delete(state: &crate::state::AppState) -> bool {
    if let Some(se) = state.sketch_session.as_ref() {
        return se.selection.is_empty();
    }
    state.selection.is_empty()
        && state.selected_feature.is_none()
        && state.chosen_body().is_none()
        && state.selected_sketch_group().is_none()
        && state.selected_analysis_id().is_none()
        && crate::history_bar::effective_selection(state).is_empty()
}
