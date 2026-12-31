use crate::addins_window::{AddinsTab, AddinsWindow};
use crate::align_dialog::AlignDialog;
use crate::axis_info::AxisCommand;
use crate::blend_dialog::BlendDialog;
use crate::catalog_hint::{self, HintAction};
use crate::construct_dialog::{ConstructDialog, ConstructMethod};
use crate::crash::{RunMarker, StartFinding};
use crate::crash_dialog::{self, CrashAction, CrashNotice};
use crate::create_dialog::CreateDialog;
use crate::drawing_dialog::drawing_menu;
use crate::drawing_state::WorkArea;
use crate::export_dialog::ExportDialog;
use crate::feature_dialog::FeatureDialog;
use crate::feedback::{ExplorerOpen, Personal, SystemOpen};
use crate::feedback_dialog::{self, FeedbackAction, FeedbackContext, FeedbackDialog};
use crate::file_chooser::default_dir;
use crate::icons::{self, Icon};
use crate::import_dialog::ImportDialog;
use crate::insert::canvas_dialog::CanvasDialog;
use crate::insert::dxf_dialog::DxfDialog;
use crate::insert::svg_dialog::SvgDialog;
use crate::install_mode::{self, InstallMode};
use crate::keymap::overview::{OverviewEvent, OverviewState};
use crate::keymap::{self, Action};
use crate::move_dialog::MoveDialog;
use crate::plane_dialog::PlaneCommand;
use crate::point_info::PointCommand;
use crate::project_actions::ProjectsUi;
use crate::projects_window::{ProjectsEvent, ProjectsWindow};
use crate::scale_dialog::ScaleDialog;
use crate::settings_window::{CheckHint, SettingsEvent, SettingsWindow};
use crate::shell::ShellState;
use crate::sketch_state::Tool;
use crate::state::{AppState, BodyKind, FontState, SketchRequest};
use crate::step_import_dialog::{self, StepImportDialog};
use crate::thread_choice::ThreadFolder;
use crate::update_check::{self, CheckRequest, CheckResult, NoNetwork, UpdateChecker};
use crate::update_dialog::{self, InstallView, UpdateAction, UpdateDialog};
use crate::update_install::{
    self, AfterUpdate, FailReason, InstallDecision, InstallState, Installer, LaunchError,
    LockedSetup, NoDownload, NoLaunch, SetupLauncher, ShellLauncher,
};
use crate::versions_panel::VersionsUi;
use crate::workspace::{Prompt, Workspace};
use crate::{
    about_dialog, browser, commands, drawing_view, fonts, parameter_dialog, prompts, shell_panels,
    sketch_panel, theme, viewport,
};
use planora_i18n::tr;
use planora_kernel::BoolOp;
use planora_plugin_host::command_places::CommandPlace;
use planora_project::config::WindowState;
use planora_render::gpu::{GpuScene, access_attempt, access_repaint_after, access_retry_repaint};
use planora_render::{Pick, ViewFace};
use planora_update::Update;
use planora_update::check::{CheckOutcome, HttpSource, NetError, ReleaseSource, due};
use planora_update::install::{
    DownloadPaths, Downloader, HttpDownloader, InstallError, discard_download,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Wie oft die App ohne Eingaben neu zeichnet, damit die Autosicherung auch im Leerlauf läuft.
const AUTOSAVE_REPAINT: Duration = Duration::from_secs(30);
/// Die Mitschrift im Laufmarker wird höchstens so oft erneuert ([`PlanoraApp::run_marker_tick`]).
pub const RUN_MARKER_EVERY: Duration = Duration::from_secs(1);

/// So lange wartet das Programmende ([`eframe::App::on_exit`]) höchstens auf eine gerade
/// entstehende Miniatur, damit sie noch gespeichert wird (danach wird nur ihre Marke entfernt).
pub const EXIT_WAIT: Duration = Duration::from_secs(2);

/// Menüeintrag „Datei → Projekte …“ (Kürzel [`Action::Projects`]).
pub fn projects_entry() -> String {
    tr!("menu-file-projects")
}
/// Hinweis, wenn Projekte oder Einstellungen nicht öffnen, weil gerade ein Export schreibt.
pub fn export_busy() -> String {
    tr!("menu-export-busy")
}
/// Menüeintrag „Datei → Einstellungen …“.
pub fn settings_entry() -> String {
    tr!("menu-file-settings")
}
/// Menüeintrag „Ansicht → Tastenkürzel …“ (Kürzel [`Action::ShowShortcuts`]).
pub fn view_shortcuts_entry() -> String {
    tr!("menu-view-shortcuts")
}
/// Menü „Hilfe“ (nach „Ansicht“).
pub fn help_menu_title() -> String {
    tr!("menu-help")
}
/// Menüeintrag „Hilfe → Rückmeldung …“ (Kürzel [`Action::FeedbackOpen`]).
pub fn feedback_entry() -> String {
    tr!("menu-help-feedback")
}
/// Menüeintrag „Hilfe → Häufige Probleme“ (öffnet [`crate::feedback::faq_url`] im Browser).
pub fn faq_entry() -> String {
    tr!("menu-help-faq")
}

/// Ob die Kartentextur der Zugänglichkeit freizugeben ist, aus (aktiver Tab, Modellansicht
/// gezeigt) des vorigen Bildes `prev` und dieses Bildes `now`: nur wenn das vorige Bild die
/// Modellansicht zeigte und nun ein anderer Tab aktiv oder die Modellansicht weg ist.
pub fn access_release_due(prev: (usize, bool), now: (usize, bool)) -> bool {
    prev.1 && (prev.0 != now.0 || !now.1)
}

/// Was die Menüs außer ihren eigenen Aktionen verlangen: das Fenster „Projekte“,
/// „Einstellungen“, „Zusatzmodule“, „Tastenkürzel“ oder „Rückmeldung“ öffnen (die Fenster gehören
/// der App, nicht dem Arbeitsbereich).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuRequest {
    #[default]
    None,
    Projects,
    Settings,
    /// Das Fenster „Zusatzmodule“ (Datei → Zusatzmodule → Verwalten …).
    Addins,
    Shortcuts,
    Feedback,
}

/// Die mitgelieferten Schriften, einmal je Prozess gelesen: Vorgabe der Apps in Tests, die
/// sonst je App die Schriftdateien läsen.
fn bundled_fonts() -> Arc<planora_text::FontLibrary> {
    static BUNDLED: std::sync::OnceLock<Arc<planora_text::FontLibrary>> =
        std::sync::OnceLock::new();
    BUNDLED
        .get_or_init(|| Arc::new(planora_text::FontLibrary::bundled_only()))
        .clone()
}

/// Öffnet keinen Ordner (Tests ohne eigene Nachbildung; im Programm [`ExplorerOpen`]).
struct NoFolderOpen;

impl SystemOpen for NoFolderOpen {
    fn open_folder(&self, _dir: &Path) -> bool {
        false
    }
}

pub struct PlanoraApp {
    pub(crate) ws: Workspace,
    /// Sichtbarkeit und Reiter der schwebenden Felder (`shell_panels`).
    pub(crate) shell: ShellState,
    /// Fenster „Projekte“: eines je App (nicht je Tab); sein Miniatur-Arbeiter lebt so lange wie
    /// die App und wird in [`eframe::App::on_exit`] geordnet beendet.
    pub(crate) projects: ProjectsWindow,
    /// Fenster „Einstellungen“.
    pub(crate) settings: SettingsWindow,
    /// Fenster „Zusatzmodule“ (Verwaltung der Plug-ins, [`crate::addins_window`]).
    pub(crate) addins: AddinsWindow,
    /// Fenster „Tastenkürzel“ (Übersicht, [`keymap::overview`]).
    pub(crate) overview: OverviewState,
    /// Fenster „Rückmeldung“ ([`feedback_dialog`]).
    pub(crate) feedback: FeedbackDialog,
    /// Ablage für das Bild vom Fenster (Rückruf der Anforderung, egui 0.37).
    shot_inbox: crate::feedback_shot::ShotInbox,
    /// Öffnet den Rückmeldungsordner: im Programm [`ExplorerOpen`], in Tests eine Nachbildung.
    system_open: Box<dyn SystemOpen>,
    pub(crate) versions_ui: VersionsUi,
    applied_dark: Option<bool>,
    /// Zuletzt an [`crate::diag::set_document`] gemeldeter Dokumentordner (für den Absturzbericht).
    /// Außen `None`: noch nichts gemeldet.
    reported_document: Option<Option<std::path::PathBuf>>,
    /// `ViewportCommand::Close` wurde nach freigegebenem Beenden schon geschickt.
    close_sent: bool,
    /// Quelle der Release-Liste: im Programm GitHub ([`HttpSource`]), in Tests eine Nachbildung.
    update_source: Arc<dyn ReleaseSource + Send + Sync>,
    /// Prüfung auf neue Versionen im Hintergrund.
    update_checker: UpdateChecker,
    /// Die Prüfung beim Start ist erledigt (gestartet oder nicht fällig).
    update_start_done: bool,
    /// Der Knopf „Jetzt nach Updates suchen“ kam, während schon eine Prüfung lief: deren
    /// Ergebnis zählt dann als manuell (mit Hinweis).
    update_manual_waiting: bool,
    /// Gefundenes Update, für die Meldung „Neue Version verfügbar“ vorgemerkt.
    pub(crate) pending_notice: Option<Update>,
    /// Meldung „Neue Version verfügbar“ ([`update_dialog`]).
    pub(crate) update_dialog: UpdateDialog,
    /// Download und Prüfung eines Updates im Hintergrund ([`update_install`]).
    pub(crate) installer: Installer,
    /// Download der Release-Dateien: im Programm [`HttpDownloader`], in Tests eine Nachbildung.
    downloader: Arc<dyn Downloader + Send + Sync>,
    /// Start des Installers: im Programm [`ShellLauncher`], in Tests eine Nachbildung.
    launcher: Arc<dyn SetupLauncher + Send + Sync>,
    /// Wie diese Fassung installiert ist ([`install_mode::detect`]); `None`: nicht installiert,
    /// dann bietet die Meldung nur die Download-Seite.
    install_mode: Option<InstallMode>,
    /// Ordner des Downloads ([`update_install::download_dir`]); `None` nur in Tests ohne
    /// eigenen Ordner (dann wird nichts geladen).
    download: Option<DownloadPaths>,
    /// Gibt es das automatische Aktualisieren hier? Im Programm `cfg!(windows)`.
    auto_install: bool,
    /// Schritt des Neustarts nach dem Download.
    pub(crate) restart: RestartPhase,
    /// Hinweis „Aktualisiert auf Version X“ nach einem Update (einmal).
    after_update: Option<AfterUpdate>,
    /// Ergebnis der zweiten Prüfung des Installers ([`RestartPhase::Verifying`]).
    reverify: Option<Receiver<Result<LockedSetup, InstallError>>>,
    /// Nur in Tests: die zweite Prüfung wartet, bis hier etwas ankommt
    /// ([`PlanoraApp::hold_reverify`]).
    reverify_gate: Option<Receiver<()>>,
    /// Größe, Lage und Zustand des Fensters im letzten Bild, in dem es zu sehen war
    /// ([`update_install::window_state`]); geht mit dem vorgemerkten Update an die neue Version.
    last_window: Option<WindowState>,
    /// Nummer des Bildes, in dem `ui` zum ersten Mal ganz durchlief
    /// (`egui::Context::cumulative_frame_nr`); ist die laufende Nummer größer, ist dieses Bild
    /// auch gezeichnet (eframe zeichnet nach dem Durchlauf, auch nach mehreren Durchgängen).
    first_frame: Option<u64>,
    /// Tasten aus abgedockten Feldern, die keine Aktion der Tastenbelegung waren (Esc, Enter,
    /// Entf der Ansichten): Sie gehen im nächsten Bild in die Eingabe des Hauptfensters, als
    /// hätte es den Fokus gehabt ([`PlanoraApp::shortcuts_from_children`]).
    keys_for_main: Vec<egui::Event>,
    /// Ein Teil von `keys_for_main` kam aus dem abgedockten Baum.
    keys_for_main_from_tree: bool,
    /// Stand der Rückfragen des Baums, als Tasten aus dem Baumfenster in die Eingabe des
    /// Hauptfensters gingen ([`PlanoraApp::feed_child_keys`]); was bis zum Ende des Bilds
    /// aufgeht, erscheint über dem Baumfenster ([`crate::browser::mark_tree_hosted`]).
    tree_keys_fed: Option<crate::browser::OpenTreePrompts>,
    /// Rückfrage nach einem Absturz oder unerwarteten Ende beim letzten Lauf
    /// ([`crash_dialog`]); wartet, bis nichts anderes ansteht ([`PlanoraApp::crash_notice_tick`]).
    crash_notice: Option<CrashNotice>,
    /// Hinweis auf den Katalog der Zusatzmodule beim ersten Start ([`crate::catalog_hint`]);
    /// wartet, bis nichts anderes ansteht ([`PlanoraApp::catalog_hint_tick`]).
    catalog_hint: CatalogHintState,
    /// Laufmarker dieser Instanz ([`crate::crash::start_run`]); [`eframe::App::on_exit`] löscht
    /// ihn.
    run_marker: Option<RunMarker>,
    /// Wann die Mitschrift zuletzt in den Laufmarker ging ([`PlanoraApp::run_marker_tick`]).
    run_marker_at: Option<Instant>,
    /// Programmfenster für das Speichern beim Schließen ([`crate::main_window`]).
    main_window: Option<planora_project::config::MainWindow>,
    /// Nur das Programm ([`PlanoraApp::new`]) speichert das Fenster beim Schließen; Tests
    /// nie (viele Test-Arbeitsbereiche zeigen auf die echte Konfiguration).
    remember_window: bool,
    /// Lage und „maximiert“ des gemerkten Fensters, die die ersten Bilder setzen
    /// ([`crate::main_window::place_step`]), und die Zahl der Versuche.
    start_place: Option<crate::main_window::Place>,
    place_tries: u8,
    /// (aktiver Tab, Modellansicht gezeigt) beim letzten `logic`, für [`access_release_due`].
    access_view: (usize, bool),
    /// Schriftliste für Skizzentext (Skizzen 8, Spec G4): im Programm ab dem Start im
    /// Hintergrund aufgebaut ([`crate::fonts_library::start`]), in Tests die mitgelieferten
    /// Schriften ([`PlanoraApp::set_font_state`]). Jedes Bild fragt sie ab.
    fonts: FontState,
}

/// Stand des Hinweises auf den Katalog der Zusatzmodule.
#[derive(Clone, Copy, Debug, Default)]
struct CatalogHintState {
    /// Der Hinweis darf erscheinen (nur im Programm, nicht in Tests ohne Aufforderung).
    enabled: bool,
    /// Das Fenster ist gerade offen.
    open: bool,
}

/// Schritt des Neustarts nach einem fertig geladenen und geprüften Update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RestartPhase {
    /// Kein Neustart begonnen (oder er wartet, bis nichts mehr offen ist).
    #[default]
    None,
    /// Die Rückfrage wegen ungespeicherter Arbeit läuft (wie beim Schließen).
    AwaitingPrompt,
    /// Der Installer wird unmittelbar vor dem Start noch einmal geprüft (im Hintergrund).
    Verifying,
    /// Der Installer läuft; das Programm beendet sich (sauber, wie beim Schließen), damit er die
    /// Dateien ersetzen kann.
    Exiting,
}

impl PlanoraApp {
    /// Meldet den Dokumentordner des aktiven Tabs für den Absturzbericht, nur bei Wechsel.
    fn report_document(&mut self) {
        let tab = self.ws.active_tab();
        let doc = tab
            .store
            .as_ref()
            .map(|s| s.dir().to_path_buf())
            .or_else(|| tab.source_dir.clone());
        if self.reported_document.as_ref() != Some(&doc) {
            crate::diag::set_document(doc.clone());
            self.reported_document = Some(doc);
        }
    }

    /// Das Programm. `marker` und `finding` aus [`crate::crash::start_run`] (vor dem Fenster
    /// ermittelt).
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        marker: Option<RunMarker>,
        finding: StartFinding,
    ) -> Self {
        crate::diag::info(&format!("Start PlanoraCAD {}", crate::RUNNING_VERSION));
        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .expect("PlanoraCAD needs the wgpu renderer");
        cc.egui_ctx.set_fonts(fonts::definitions());
        Self::setup_context(&cc.egui_ctx);
        // Gleich zu Beginn, damit die Liste möglichst früh da ist; der Start wartet nicht darauf.
        let font_state = crate::fonts_library::start(&cc.egui_ctx);
        // Ebenso die Laufwerke: Kämen sie erst nach dem Öffnen der ersten Dateiauswahl, bräche deren
        // Leiste um und die Knöpfe rutschten unter dem Zeiger weg.
        let _ = crate::places::system_drives();
        // Ob die Analyse (Zebra) genaue Normalen rechnet; der Dialog weist sonst darauf hin.
        let analysis_exact = GpuScene::install(
            render_state,
            {
                let ctx = cc.egui_ctx.clone();
                std::sync::Arc::new(move || ctx.request_repaint())
            },
            crate::RUNNING_VERSION,
        );
        crate::build_info::set_gpu(crate::build_info::gpu_from_adapter(
            &render_state.adapter.get_info(),
        ));
        let bi = crate::build_info::build_info();
        crate::diag::info(&crate::diag::in_english(|| bi.system_line()).replacen(':', "", 1));
        crate::diag::info(&format!(
            "Graphics card {}",
            crate::diag::in_english(|| bi.gpu_line())
        ));
        let running = crate::running_version();
        let install_mode = install_mode::detect(std::env::current_exe().ok().as_deref());
        crate::diag::info(match install_mode {
            Some(InstallMode::User) => "Installed for the current user",
            Some(InstallMode::AllUsers) => "Installed for all users",
            None => "Not installed",
        });

        let config = planora_project::config::Config::load();
        let root = config
            .root
            .clone()
            .unwrap_or_else(planora_project::config::Config::default_root);
        // Ist die Wurzel nicht nutzbar, startet die App ohne Bibliothek; Speichern fragt dann
        // zuerst nach einem Projektordner.
        let library = planora_project::library::Library::open(&root).ok();
        let mut ws = Workspace::new(library, config);
        ws.analysis_exact = analysis_exact;
        // Nur hier: Tests lesen und schreiben den echten Einstellungsordner nie.
        ws.thread_memory
            .set_file(Some(planora_project::custom_threads::custom_threads_path()));
        ws.analysis_limits =
            planora_render::analysis::AnalysisLimits::for_device(&render_state.device.limits());
        // Nur hier laufen die Plug-ins aus den Fundorten des Programms (Tests nehmen Temp-Ordner).
        ws.plugins =
            crate::plugins::Plugins::new(planora_plugin_host::places::Places::system(), &ws.config);
        // Nur hier geht das Programm ins Netz und startet den Installer; Tests bekommen
        // Nachbildungen.
        let source = Arc::new(HttpSource::new(&running));
        let mut ws = ws;
        ws.background_on = true;
        let mut app = Self::with_workspace(ws, source);
        app.fonts = font_state;
        app.downloader = Arc::new(HttpDownloader::new(&running));
        app.launcher = Arc::new(ShellLauncher);
        app.install_mode = install_mode;
        app.download = Some(DownloadPaths::in_dir(&update_install::download_dir()));
        app.system_open = Box::new(ExplorerOpen);
        app.run_update_startup();
        app.run_marker = marker;
        app.remember_window = true;
        // Bis zum ersten Bild gilt der gemerkte Stand (startet das Fenster maximiert, bleibt so
        // die normale Größe erhalten).
        app.main_window = app.ws.config.main_window;
        app.catalog_hint.enabled = true;
        app.set_start_finding(finding);
        app
    }

    /// Befund des Starts ([`crate::crash::start_run`]): bei einem Absturz oder unerwarteten Ende
    /// steht die Rückfrage an (Berichte im Ordner `abstuerze` neben der Konfiguration).
    #[doc(hidden)]
    pub fn set_start_finding(&mut self, finding: StartFinding) {
        let dir = self
            .ws
            .config_path
            .parent()
            .map(|d| d.join(crate::crash::CRASH_DIR))
            .unwrap_or_default();
        self.crash_notice = CrashNotice::from_finding(&finding, dir);
    }

    /// Setzt den Hinweis „Aktualisiert auf Version X“ (für Tests).
    #[doc(hidden)]
    pub fn set_after_update(&mut self, after: Option<AfterUpdate>) {
        self.after_update = after;
    }

    /// Setzt den Schritt des Neustarts (für Tests).
    #[doc(hidden)]
    pub fn set_restart_phase(&mut self, phase: RestartPhase) {
        self.restart = phase;
    }

    /// Zeigt den Hinweis auf den Katalog der Zusatzmodule einmal, solange `catalog_hint_shown`
    /// fehlt: erst nach dem ersten Bild und wenn nichts anderes ansteht (keine Rückfrage, keine
    /// Absturz-Rückfrage, kein Hinweis nach einem Update, kein gesperrter Neustart, kein
    /// anderes Fenster, nicht Projekte, nicht Zusatzmodule). Beide Wahlen speichern das Feld
    /// ([`Workspace::mark_catalog_hint_shown`]); „Katalog öffnen“ öffnet danach das Fenster
    /// „Zusatzmodule“ am Reiter Katalog.
    fn catalog_hint_tick(&mut self, ctx: &egui::Context, dark: bool) {
        if !self.catalog_hint.enabled || self.ws.config.catalog_hint_shown {
            return;
        }
        if !self.catalog_hint.open {
            let free = self.first_frame.is_some()
                && self.crash_notice.is_none()
                && self.ws.prompt.is_none()
                && self.after_update.is_none()
                && !self.restart_locked()
                && !self.windows_open()
                && !self.projects.is_open()
                && !self.addins.is_open();
            if !free {
                return;
            }
            self.catalog_hint.open = true;
        }
        let Some(action) = catalog_hint::show(ctx, dark) else {
            return;
        };
        self.catalog_hint.open = false;
        self.ws.mark_catalog_hint_shown();
        if action == HintAction::OpenCatalog {
            self.addins.open_at(AddinsTab::Catalog);
        }
    }

    /// Zeigt die Absturz-Rückfrage, sobald das erste Bild vorbei ist und nichts anderes ansteht:
    /// keine Rückfrage (die Autosicherungs-Frage kommt zuerst), kein Hinweis nach einem Update,
    /// kein gesperrter Neustart, kein anderes Fenster. Danach zählt sie selbst als Fenster ([`PlanoraApp::other_windows_open`]) und
    /// führt die Wahl aus.
    fn crash_notice_tick(&mut self, ctx: &egui::Context, dark: bool) {
        let Some(waiting) = self.crash_notice.as_ref().map(|n| !n.open) else {
            return;
        };
        if waiting {
            let free = self.first_frame.is_some()
                && self.ws.prompt.is_none()
                && self.after_update.is_none()
                && !self.restart_locked()
                && !self.windows_open()
                && !self.projects.is_open();
            if !free {
                return;
            }
            if let Some(n) = self.crash_notice.as_mut() {
                n.open = true;
            }
        }
        let Some(notice) = self.crash_notice.as_mut() else {
            return;
        };
        match crash_dialog::show(ctx, notice, dark) {
            None | Some(CrashAction::View) => {}
            Some(CrashAction::NotNow) => self.crash_notice = None,
            Some(CrashAction::Delete) => {
                notice.delete_reports();
                self.crash_notice = None;
            }
            Some(CrashAction::OpenFolder) => {
                let dir = notice.dir.clone();
                if !self.system_open.open_folder(&dir) {
                    crate::diag::warn("Could not open the crash report folder");
                }
            }
            Some(CrashAction::AsFeedback) => {
                // Erst das Fenster öffnen; nur wenn es wirklich offen ist, gelten die angebotenen
                // Berichte als erledigt (nach `abstuerze/gesendet`). Sonst bleibt die Rückfrage
                // stehen und die Berichte liegen. Das Fenster liest den Bericht beim Öffnen.
                let report = notice.reports.first().cloned();
                let mut info = self.feedback_context(ctx);
                info.from_crash = report.is_some();
                info.crash_report = report;
                open_feedback(
                    &mut self.ws,
                    &mut self.projects,
                    &mut self.settings,
                    &mut self.overview,
                    &mut self.feedback,
                    info,
                );
                if self.feedback.open
                    && let Some(n) = self.crash_notice.take()
                {
                    n.mark_sent();
                }
            }
        }
    }

    /// Einstellungen des egui-Kontexts, die nicht vom Aussehen abhängen. Kein Tastatur-Zoom
    /// (Strg und Plus oder Minus): Die Felder sind in Punkten auf die Prüfauflösung 1920 × 1080
    /// ausgelegt und müssen auch in kleineren Fenstern passen; ein Zoom ließe sie dort nicht mehr
    /// hineinpassen. Dazu Esc bei offener Auswahlliste ([`crate::popup_escape`]).
    #[doc(hidden)]
    pub fn setup_context(ctx: &egui::Context) {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        ctx.add_plugin(crate::popup_escape::PopupEscape);
    }

    fn with_workspace(ws: Workspace, update_source: Arc<dyn ReleaseSource + Send + Sync>) -> Self {
        // Der gespeicherte Schalter „Ausführliches Protokoll“ gilt ab dem Start (Umschalten:
        // `Workspace::set_verbose_log`).
        crate::diag::set_verbose(ws.verbose_log());
        planora_drawing::sheet_info::set_author(ws.drawing_author());
        Self {
            ws,
            shell: ShellState::default(),
            projects: ProjectsWindow::default(),
            settings: SettingsWindow::default(),
            addins: AddinsWindow::default(),
            overview: OverviewState::default(),
            feedback: FeedbackDialog::default(),
            shot_inbox: Default::default(),
            system_open: Box::new(NoFolderOpen),
            versions_ui: VersionsUi::default(),
            applied_dark: None,
            reported_document: None,
            close_sent: false,
            update_source,
            update_checker: UpdateChecker::default(),
            update_start_done: false,
            update_manual_waiting: false,
            pending_notice: None,
            update_dialog: UpdateDialog::default(),
            installer: Installer::default(),
            downloader: Arc::new(NoDownload),
            launcher: Arc::new(NoLaunch),
            // Tests gelten als „nur für mich“ installiert (die Meldung bietet „Jetzt
            // aktualisieren“), laden aber ohne eigenen Ordner nichts; das Programm setzt beides
            // in `new`.
            install_mode: Some(InstallMode::User),
            download: None,
            auto_install: cfg!(windows),
            restart: RestartPhase::None,
            after_update: None,
            reverify: None,
            reverify_gate: None,
            last_window: None,
            first_frame: None,
            keys_for_main: Vec::new(),
            keys_for_main_from_tree: false,
            tree_keys_fed: None,
            crash_notice: None,
            // Nur das Programm zeigt den Hinweis (in `new`); Tests schalten ihn bei Bedarf ein.
            catalog_hint: CatalogHintState::default(),
            run_marker: None,
            run_marker_at: None,
            main_window: None,
            remember_window: false,
            start_place: None,
            place_tries: 0,
            access_view: (0, false),
            // Tests hängen nie an Systemschriften (Spec G7); das Programm setzt in `new` den
            // Hintergrund-Start.
            fonts: FontState::Ready(bundled_fonts()),
        }
    }

    /// Setzt den Stand der Schriftliste (für Tests: Laden-Zustand mit eigenem Kanal oder eine
    /// fertige Liste).
    #[doc(hidden)]
    pub fn set_font_state(&mut self, fonts: FontState) {
        self.fonts = fonts;
    }

    /// Wie [`PlanoraApp::for_tests_with_updates`] mit Nachbildungen für Download und Start des
    /// Installers, dem Install-Modus `mode` und dem Download-Ordner `download_dir` (in einem
    /// Temp-Ordner, nie der echte).
    #[doc(hidden)]
    pub fn for_tests_with_install(
        ws: Workspace,
        source: Arc<dyn ReleaseSource + Send + Sync>,
        downloader: Arc<dyn Downloader + Send + Sync>,
        launcher: Arc<dyn SetupLauncher + Send + Sync>,
        mode: Option<InstallMode>,
        download_dir: PathBuf,
    ) -> Self {
        let mut app = Self::with_workspace(ws, source);
        app.downloader = downloader;
        app.launcher = launcher;
        app.install_mode = mode;
        app.download = Some(DownloadPaths::in_dir(&download_dir));
        app
    }

    /// Setzt den Install-Modus (für Tests; `None`: nicht installiert).
    #[doc(hidden)]
    pub fn set_install_mode(&mut self, mode: Option<InstallMode>) {
        self.install_mode = mode;
    }

    /// Hält die nächste zweite Prüfung des Installers an, bis über `gate` etwas kommt oder es
    /// geschlossen wird (für Tests der gesperrten Phase).
    #[doc(hidden)]
    pub fn hold_reverify(&mut self, gate: Receiver<()>) {
        self.reverify_gate = Some(gate);
    }

    /// Lage und „maximiert“ des gemerkten Fensters für die ersten Bilder (aus
    /// [`crate::main_window::at_start`]).
    pub fn set_start_place(&mut self, place: Option<crate::main_window::Place>) {
        self.start_place = place;
        self.place_tries = 0;
    }

    /// Setzt den Laufmarker dieser Instanz (für Tests des Programmendes nach einem Update).
    #[doc(hidden)]
    pub fn set_run_marker(&mut self, marker: Option<RunMarker>) {
        self.run_marker = marker;
    }

    /// Kartentextur der Zugänglichkeit: freigeben, wenn das vorige Bild die Modellansicht zeigte
    /// und nun ein anderer Tab aktiv oder die Modellansicht weg ist ([`access_release_due`]).
    /// Gibt einen Klick auf „Erneut versuchen“ an die Grafikkarte weiter und übernimmt deren
    /// Stand ([`crate::access_layers::set_gpu_status`]). Solange eine Zugänglichkeitsanalyse
    /// gezeichnet wird, kommt spätestens nach
    /// [`planora_render::gpu::ACCESS_RETRY_AFTER`] ein Bild (für den einen
    /// neuen Versuch nach einem Speicherfehler); nach dem zweiten Fehlschlag nicht mehr
    /// ([`access_repaint_after`]). Das sofortige Folgebild nach dem Neuversuch gibt es nur bei
    /// sichtbarem Fenster; minimiert bleibt der Zustand `Retry` stehen, bis wieder gemalt wird.
    fn access_tick(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let state = &self.ws.active_tab().state;
        let now = (self.ws.active, state.drawing_ui.area == WorkArea::Model);
        let render_state = frame.wgpu_render_state();
        if access_release_due(self.access_view, now)
            && let Some(render_state) = render_state
        {
            GpuScene::release_access(render_state);
        }
        self.access_view = now;
        let mut failure = None;
        if let Some(render_state) = render_state {
            let retry = crate::access_layers::take_retry_request(state);
            let (failed, layer_limit) = GpuScene::access_status(render_state, retry);
            failure = failed;
            crate::access_layers::set_gpu_status(
                state,
                crate::access_layers::AccessGpu {
                    layer_limit,
                    needs_retry: failed.filter(|f| f.needs_retry(f.key())).map(|f| f.key()),
                },
            );
        }
        if now.1
            && let Some(maps) = crate::access_layers::access_maps(state)
            && let Some(after) = access_repaint_after(failure.as_ref(), maps.key)
        {
            ctx.request_repaint_after(after);
            // Der eine neue Versuch läuft im Malen dieses Bildes: gleich danach noch ein Bild,
            // damit ein erneuter Fehlschlag den Knopf sofort zeigt und nicht erst nach 5 s.
            // Minimiert wird nicht gemalt: Der Zustand `Retry` bleibt stehen, bis wieder gemalt
            // wird, und es gibt keine Dauerschleife ([`access_retry_repaint`]).
            let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
            let attempt = access_attempt(failure.as_ref(), maps.key, Instant::now());
            if access_retry_repaint(attempt, minimized) {
                ctx.request_repaint();
            }
        }
    }

    /// Schreibt höchstens einmal je [`RUN_MARKER_EVERY`] die Mitschrift (Schritte, Protokoll,
    /// Dokument) in den Laufmarker, damit der nächste Start auch nach einem Ende ohne Bericht
    /// (`abort`, `__fastfail`, Beenden von außen) einen Bericht schreiben kann. Unverändertes
    /// schreibt [`RunMarker::refresh`] nicht noch einmal.
    pub fn run_marker_tick(&mut self, now: Instant) {
        let Some(marker) = self.run_marker.as_mut() else {
            return;
        };
        if self
            .run_marker_at
            .is_some_and(|t| now.saturating_duration_since(t) < RUN_MARKER_EVERY)
        {
            return;
        }
        if let Some(text) = crate::crash::current_run_snapshot() {
            marker.refresh(&text);
            self.run_marker_at = Some(now);
        }
    }

    /// Gibt es das automatische Aktualisieren (für Tests der Entscheidung ohne `cfg`)?
    #[doc(hidden)]
    pub fn set_auto_install_supported(&mut self, on: bool) {
        self.auto_install = on;
    }

    /// Download eines Updates (für Tests).
    #[doc(hidden)]
    pub fn installer(&self) -> &Installer {
        &self.installer
    }

    /// Schritt des Neustarts (für Tests).
    #[doc(hidden)]
    pub fn restart_phase(&self) -> RestartPhase {
        self.restart
    }

    /// Hinweis nach einem Update, solange er offen ist (für Tests).
    #[doc(hidden)]
    pub fn after_update(&self) -> Option<&AfterUpdate> {
        self.after_update.as_ref()
    }

    /// Beim Start wie im Programm ([`PlanoraApp::new`]): `update_pending` und einen
    /// liegengebliebenen Download wegräumen, nach einem gelungenen Update den Hinweis
    /// „Aktualisiert auf Version X“ vormerken ([`update_install::startup`]).
    #[doc(hidden)]
    pub fn run_update_startup(&mut self) {
        // Ohne Download-Ordner (Tests) ein Ordner, den es nicht gibt: nichts wegzuräumen.
        let download = self.download.clone().unwrap_or_else(|| {
            DownloadPaths::in_dir(&std::env::temp_dir().join("planora-kein-download-ordner"))
        });
        self.after_update =
            update_install::startup(&mut self.ws, &download, &crate::running_version());
    }

    /// Ist die Bedienung wegen des Neustarts gesperrt? Von der zweiten Prüfung des Installers
    /// bis zum Ende des Programms ([`RestartPhase::Verifying`], [`RestartPhase::Exiting`]).
    pub(crate) fn restart_locked(&self) -> bool {
        matches!(
            self.restart,
            RestartPhase::Verifying | RestartPhase::Exiting
        )
    }

    /// Ist die Bedienung gesperrt: beim Neustart ([`PlanoraApp::restart_locked`]) oder solange
    /// Verbund-Körper im Hintergrund entstehen ([`crate::compound_build`]; dann bleiben nur
    /// „Abbrechen“ und Esc im Fortschrittsfenster)? Keine Tastenkürzel, keine Tasten aus
    /// abgedockten Fenstern.
    pub fn input_locked(&self) -> bool {
        self.restart_locked() || self.ws.compound_build_running()
    }

    /// Gibt es Arbeit, die beim Beenden verloren ginge oder eine Antwort braucht? Ein geänderter
    /// Tab, ein Autosicherungs-Angebot oder eine offene Rückfrage.
    fn unsaved_work(&self) -> bool {
        self.ws.prompt.is_some()
            || self
                .ws
                .tabs
                .iter()
                .any(|t| t.is_dirty() || t.pending_autosave.is_some())
    }

    /// Entscheidung zu „Jetzt aktualisieren“ ([`update_install::decide`]).
    fn install_decision(&self) -> InstallDecision {
        update_install::decide(self.auto_install, self.install_mode)
    }

    /// „Jetzt aktualisieren“: je nach [`update_install::decide`] den Download starten oder den
    /// passenden Hinweis zeigen (nicht Windows: zusätzlich die Release-Seite öffnen; nicht
    /// installiert: nur die Release-Seite, die Meldung bietet dann gar nichts anderes an).
    fn begin_install(&mut self, ctx: &egui::Context) {
        let Some(update) = self.update_dialog.update.clone() else {
            return;
        };
        self.installer.set_repaint(ctx);
        match self.install_decision() {
            InstallDecision::Download => match self.download.clone() {
                Some(paths) => self
                    .installer
                    .start(&update, paths, Arc::clone(&self.downloader)),
                None => self.installer.fail(FailReason::NoFolder),
            },
            InstallDecision::OnlyWindows => {
                self.installer.fail(FailReason::OnlyWindows);
                open_release_page(ctx, &update);
            }
            InstallDecision::NotInstalled => open_release_page(ctx, &update),
        }
    }

    /// Hält gerade etwas den Neustart auf? Eine offene Rückfrage, ein Autosicherungs-Angebot, ein
    /// schreibender Export (in irgendeinem Tab), ein Fenster ([`PlanoraApp::windows_open`] ohne
    /// die Meldung des Updates selbst) oder das Fenster Projekte. Dann wartet das fertige Update
    /// ([`update_install::WAITING`]) und es wird in jedem Bild neu geprüft.
    fn restart_blocked(&self) -> bool {
        self.ws.prompt.is_some()
            || self.ws.tabs.iter().any(|t| {
                t.pending_autosave.is_some()
                    || t.export_dialog
                        .as_ref()
                        .is_some_and(|d| d.is_writing_file())
            })
            || self.other_windows_open()
            || self.projects.is_open()
    }

    /// Download und Neustart in jedem Bild (in `logic`, vor dem Schließen): Stand abholen; ist
    /// der Installer fertig und geprüft und hält nichts auf ([`PlanoraApp::restart_blocked`]),
    /// die Rückfrage wie beim Schließen stellen (`Workspace::request_quit`); danach den Installer
    /// noch einmal prüfen und starten ([`PlanoraApp::restart_now`]) oder bei „Abbrechen“ das
    /// Update verwerfen. Wartet nie.
    fn install_tick(&mut self, ctx: &egui::Context) {
        // Letzte sichtbare Lage des Fensters (ein minimiertes zählt nicht), für die neue Version.
        if let Some(w) = ctx.input(|i| update_install::window_state(i.viewport())) {
            self.last_window = Some(w);
        }
        self.install_step(ctx);
        // Die Rückfrage nennt das Update nur, solange sie für den Neustart gestellt ist.
        self.ws.quit_for_update = self.restart == RestartPhase::AwaitingPrompt;
    }

    /// Ein Schritt von [`PlanoraApp::install_tick`].
    fn install_step(&mut self, ctx: &egui::Context) {
        self.installer.poll();
        if self.restart == RestartPhase::None
            && *self.installer.state() == InstallState::ReadyToRestart
            && !self.restart_blocked()
        {
            self.restart = RestartPhase::AwaitingPrompt;
            // Dieselbe Rückfrage wie beim Schließen; ohne ungespeicherte Arbeit setzt sie
            // `quit` sofort.
            self.ws.request_quit();
        }
        match self.restart {
            RestartPhase::None | RestartPhase::Exiting => {}
            RestartPhase::AwaitingPrompt => {
                if self.ws.quit {
                    // Das Programm beendet sich erst, wenn der Installer läuft.
                    self.ws.quit = false;
                    self.start_reverify(ctx);
                } else if self.ws.prompt.is_none()
                    && self.ws.tabs.iter().any(|t| t.pending_autosave.is_some())
                {
                    // Ein Autosicherungs-Angebot kam dazwischen: das ist kein „Abbrechen“;
                    // warten, bis es beantwortet ist, dann neu fragen.
                    self.restart = RestartPhase::None;
                } else if self.ws.prompt.is_none() {
                    // „Abbrechen“ in der Rückfrage: Update abbrechen, Download löschen.
                    self.restart = RestartPhase::None;
                    self.installer.cancel();
                    self.update_dialog.apply(
                        &mut self.ws,
                        UpdateAction::CancelInstall,
                        update_check::now_unix(),
                    );
                }
            }
            RestartPhase::Verifying => {
                let result = match self.reverify.as_ref().map(Receiver::try_recv) {
                    Some(Ok(result)) => result.map_err(FailReason::Error),
                    Some(Err(TryRecvError::Empty)) => {
                        ctx.request_repaint_after(Duration::from_millis(50));
                        return;
                    }
                    Some(Err(TryRecvError::Disconnected)) | None => Err(FailReason::CheckAborted),
                };
                self.reverify = None;
                match result {
                    // Inzwischen ist neue Arbeit entstanden (die Sperre hält das eigentlich
                    // ab): noch ist nichts gestartet, also zurück zur Rückfrage; der Installer
                    // ist wieder frei.
                    Ok(_) if self.unsaved_work() => self.restart = RestartPhase::None,
                    Ok(locked) => {
                        self.restart_now(locked, self.last_window);
                    }
                    Err(e) => {
                        self.restart = RestartPhase::None;
                        if let Some(paths) = self.installer.paths() {
                            discard_download(paths);
                        }
                        self.installer.fail(e);
                    }
                }
            }
        }
    }

    /// Nach der Rückfrage: den Installer im Hintergrund noch einmal gegen die beim Download
    /// geprüfte Summe prüfen ([`update_install::reverify`]); weiter in
    /// [`RestartPhase::Verifying`].
    fn start_reverify(&mut self, ctx: &egui::Context) {
        let (Some(paths), Some(hex)) = (self.installer.paths(), self.installer.verified_sha256())
        else {
            self.restart = RestartPhase::None;
            self.installer
                .fail(FailReason::Error(InstallError::Checksum));
            return;
        };
        self.reverify = Some(update_install::reverify(
            paths.setup.clone(),
            hex.to_string(),
            Some(ctx.clone()),
            self.reverify_gate.take(),
        ));
        self.restart = RestartPhase::Verifying;
    }

    /// Nach der zweiten Prüfung: `update_pending` samt Fenster (`window`, für die neue Version)
    /// speichern (sonst nichts starten), Patchnotes für den Hinweis hinterlegen und den
    /// geprüften, bis dahin gesperrten Installer `locked` starten ([`LockedSetup::launch`]).
    /// Startet er, beendet sich das Programm ohne weitere Rückfrage ([`RestartPhase::Exiting`];
    /// `on_exit` räumt den Laufmarker wie immer weg, der Installer startet die neue Version). Sonst ([`PlanoraApp::launch_refused`]) läuft es weiter.
    fn restart_now(&mut self, locked: LockedSetup, window: Option<WindowState>) {
        self.restart = RestartPhase::None;
        let (Some(paths), Some(to), Some(mode)) = (
            self.installer.paths().cloned(),
            self.installer.target(),
            self.install_mode,
        ) else {
            self.installer.fail(FailReason::LaunchNotInstalled);
            return;
        };
        let from = crate::running_version();
        if !self
            .ws
            .set_pending_update_with_window(Some((from, to)), window)
        {
            let _ = self.ws.set_pending_update(None);
            drop(locked);
            discard_download(&paths);
            self.installer.fail(FailReason::PendingNotSaved);
            return;
        }
        if let Some(update) = &self.update_dialog.update
            && update.latest.version == to
        {
            update_install::write_notes(
                &update_install::notes_file(&self.ws),
                &to,
                &update.latest.notes,
            );
        }
        match locked.launch(&*self.launcher, mode) {
            Ok(()) => {
                crate::diag::info(&format!(
                    "Installer for version {to} started; its log: {} in the temp folder",
                    update_install::SETUP_LOG_NAME
                ));
                // Der Installer bleibt liegen (er braucht seine Datei); die neue Version räumt
                // ihn erst beim nächsten Start weg, weil das Setup dann meist noch läuft. Ohne weitere Rückfrage: `handle_close_request` schickt
                // `Close`.
                self.restart = RestartPhase::Exiting;
                self.ws.quit = true;
            }
            Err(e) => self.launch_refused(&paths, &e),
        }
    }

    /// Der Installer ist nicht gestartet (Admin-Abfrage abgelehnt oder ein Fehler): nichts
    /// vormerken, Download und Patchnotes löschen, die Meldung zeigen und die Version weiter
    /// anbieten. Das Programm läuft in der bisherigen Version weiter.
    fn launch_refused(&mut self, paths: &DownloadPaths, e: &LaunchError) {
        let reason = match e {
            LaunchError::Cancelled => FailReason::UpdateCancelled,
            LaunchError::Failed(detail) => FailReason::LaunchFailed(detail.clone()),
        };
        let why = match e {
            LaunchError::Cancelled => "admin prompt declined".to_string(),
            // Der Text kommt vom Betriebssystem (auf deutschem Windows deutsch) und gehört nur in die
            // Meldung; ins Protokoll (immer englisch) schreibt der Start den Code (`ShellLauncher`).
            LaunchError::Failed(_) => "installer could not be started".to_string(),
        };
        crate::diag::warn(&format!(
            "Update cancelled ({why}); installer log, if any: {} in the temp folder",
            update_install::SETUP_LOG_NAME
        ));
        let _ = self.ws.set_pending_update(None);
        let _ = std::fs::remove_file(update_install::notes_file(&self.ws));
        discard_download(paths);
        self.installer.fail(reason);
        if self.pending_notice.is_none() {
            self.pending_notice = self.update_dialog.update.clone();
        }
        self.update_dialog.installing = true;
        self.update_dialog.install_hidden = false;
    }

    /// Das Fenster „Einstellungen“ (für Tests).
    #[doc(hidden)]
    pub fn settings_window(&self) -> &SettingsWindow {
        &self.settings
    }

    /// Das Fenster „Einstellungen“, zum Ändern (für Tests).
    #[doc(hidden)]
    pub fn settings_window_mut(&mut self) -> &mut SettingsWindow {
        &mut self.settings
    }

    /// Das Fenster „Zusatzmodule“ (für Tests).
    #[doc(hidden)]
    pub fn addins_window(&self) -> &AddinsWindow {
        &self.addins
    }

    /// Das Fenster „Zusatzmodule“, zum Ändern (für Tests).
    #[doc(hidden)]
    pub fn addins_window_mut(&mut self) -> &mut AddinsWindow {
        &mut self.addins
    }

    /// App ohne Fenster und Renderer für die Oberflächentests; ohne Netz (die Prüfung auf
    /// Updates meldet immer „kein Netz“ und speichert nichts).
    #[doc(hidden)]
    pub fn for_tests(ws: Workspace) -> Self {
        Self::with_workspace(ws, Arc::new(NoNetwork))
    }

    /// Wie [`PlanoraApp::for_tests`] mit einer eigenen Quelle der Release-Liste.
    #[doc(hidden)]
    pub fn for_tests_with_updates(
        ws: Workspace,
        source: Arc<dyn ReleaseSource + Send + Sync>,
    ) -> Self {
        Self::with_workspace(ws, source)
    }

    /// Was die Meldung während eines Updates zeigt ([`install_view`]): während des gesperrten
    /// Neustarts nichts, sonst den Stand (auch während der Rückfrage: „wartet“); ein Fehler mit
    /// „Erneut versuchen“, wenn das helfen kann.
    #[doc(hidden)]
    pub fn notice_view(&self) -> InstallView<'_> {
        install_view(
            self.restart_locked(),
            self.installer.state(),
            self.retry_possible(),
        )
    }

    /// Kann „Erneut versuchen“ nach einem Fehler helfen? Nur wenn das Update hier geladen und
    /// installiert werden kann ([`update_install::decide`]).
    fn retry_possible(&self) -> bool {
        self.install_decision() == InstallDecision::Download
    }

    /// Kann die Meldung „Jetzt aktualisieren“ anbieten? Nicht bei einer nicht installierten
    /// Fassung (dann nur „Download-Seite öffnen“).
    fn installable(&self) -> bool {
        self.install_decision() != InstallDecision::NotInstalled
    }

    /// Vorgemerktes Update für die Meldung, zum Ändern (für Tests).
    #[doc(hidden)]
    pub fn pending_notice_mut(&mut self) -> &mut Option<Update> {
        &mut self.pending_notice
    }

    /// Vorgemerktes Update für die Meldung (für Tests).
    #[doc(hidden)]
    pub fn pending_notice(&self) -> Option<&Update> {
        self.pending_notice.as_ref()
    }

    /// Zustand der Meldung „Neue Version verfügbar“ (für Tests).
    #[doc(hidden)]
    pub fn update_dialog_mut(&mut self) -> &mut UpdateDialog {
        &mut self.update_dialog
    }

    /// Läuft gerade eine Prüfung auf Updates (für Tests)?
    #[doc(hidden)]
    pub fn update_check_running(&self) -> bool {
        self.update_checker.is_running()
    }

    /// Prüfung auf Updates in jedem Bild: im ersten Bild die Prüfung beim Start, wenn sie fällig
    /// ist ([`due`]: Schalter an, letzte Prüfung mindestens 24 Stunden her); danach ein fertiges
    /// Ergebnis abholen ([`PlanoraApp::apply_check_result`]). Wartet nie.
    fn update_tick(&mut self, ctx: &egui::Context) {
        if !self.update_start_done {
            self.update_start_done = true;
            self.update_checker.set_repaint(ctx);
            let enabled = self.ws.update_check_enabled();
            if due(
                update_check::now_unix(),
                self.ws.last_update_check(),
                enabled,
                false,
            ) {
                self.start_update_check(false);
            }
            // Plug-ins mit Repo-Link: höchstens einmal am Tag (gespeichert mit dem nächsten Bild).
            self.ws
                .plugins
                .auto_check(&mut self.ws.config, update_check::now_unix());
        }
        if let Some(result) = self.update_checker.poll() {
            self.apply_check_result(result);
        }
    }

    /// Startet eine Prüfung mit Kanal und übersprungener Version des Arbeitsbereichs. Läuft schon
    /// eine (etwa die beim Start), zählt deren Ergebnis bei `manual` als manuell.
    fn start_update_check(&mut self, manual: bool) {
        if manual {
            self.settings.set_check_hint(Some(CheckHint::Running));
        }
        if self.update_checker.is_running() {
            self.update_manual_waiting |= manual;
            return;
        }
        // Die Suche von Hand übergeht das Überspringen: sie zeigt auch eine übersprungene Version.
        let request = CheckRequest {
            running: crate::running_version(),
            channel: self.ws.update_channel(),
            skipped: if manual {
                None
            } else {
                self.ws.skipped_version()
            },
            manual,
        };
        self.update_checker
            .start(Arc::clone(&self.update_source), request);
    }

    /// Ergebnis einer Prüfung: Zeitpunkt merken (außer bei „kein Netz“ und Zeitüberschreitung,
    /// [`update_check::records_check`]; misslingt das Speichern, kommt er beim nächsten
    /// gelungenen Schreiben mit), ein Update für die Meldung vormerken. Nur nach dem Knopf ein
    /// Hinweis in den Einstellungen; die Prüfung beim Start meldet nie einen Fehler.
    fn apply_check_result(&mut self, result: CheckResult) {
        let waiting = std::mem::take(&mut self.update_manual_waiting);
        let manual = result.manual || waiting;
        if update_check::records_check(&result.outcome) {
            self.ws.set_last_update_check(result.at);
        }
        if !result.manual && waiting && self.ws.skipped_version().is_some() {
            // Der Knopf kam während der Prüfung beim Start, die das Überspringen beachtet hat:
            // ihr Ergebnis gilt nicht für den Knopf, also noch einmal ohne fragen.
            if let CheckOutcome::Available(update) = result.outcome {
                self.pending_notice = Some(*update);
            }
            self.start_update_check(true);
            return;
        }
        let hint = match result.outcome {
            CheckOutcome::Available(update) => {
                let hint = CheckHint::Found(update.latest.version);
                self.pending_notice = Some(*update);
                if manual {
                    // Von Hand gefunden: die Meldung kommt auch nach „Später“ wieder.
                    self.update_dialog.snooze_until = None;
                }
                hint
            }
            CheckOutcome::UpToDate => CheckHint::UpToDate,
            CheckOutcome::Failed(NetError::Unsupported) => CheckHint::Unsupported,
            CheckOutcome::Failed(_) => CheckHint::Failed,
        };
        if manual {
            self.settings.set_check_hint(Some(hint));
        }
    }

    /// Zeigt die Meldung von allein, wenn ein Update vorgemerkt ist, sie nicht nach „Später“
    /// oder „Jetzt aktualisieren“ ruht ([`UpdateDialog::may_auto_open`]) und nichts anderes offen
    /// ist: keine Rückfrage, kein Fenster ([`PlanoraApp::windows_open`]), nicht Projekte. Sonst
    /// wartet sie bis zum ersten Bild, in dem das gilt.
    fn auto_open_update_notice(&mut self) {
        let Some(update) = self.notice_update() else {
            return;
        };
        if self.update_dialog.may_auto_open(update_check::now_unix())
            && self.ws.prompt.is_none()
            && !self.windows_open()
            && !self.projects.is_open()
        {
            self.update_dialog.open_with(update);
        }
    }

    /// Das Update der Meldung: während eines Updates das gewählte, sonst das vorgemerkte.
    fn notice_update(&self) -> Option<Update> {
        if self.update_dialog.installing {
            self.update_dialog.update.clone()
        } else {
            self.pending_notice.clone()
        }
    }

    /// Klick auf den Hinweis in der Statuszeile („Update verfügbar“ oder der Stand eines
    /// laufenden Updates): öffnet die Meldung, auch nach „Später“ ([`open_update_notice`]).
    pub(crate) fn open_update_notice(&mut self) {
        if let Some(update) = self.notice_update() {
            open_update_notice(
                &mut self.ws,
                &mut self.projects,
                &mut self.settings,
                &mut self.overview,
                &mut self.update_dialog,
                &update,
            );
        }
    }

    /// Folgen einer Wahl in der Meldung über die Meldung hinaus: nach „Überspringen“ ist kein
    /// Update mehr vorgemerkt (kein Hinweis in der Statuszeile); „Jetzt aktualisieren“ startet
    /// den Download ([`PlanoraApp::begin_install`]), „Abbrechen“ bricht ihn ab, „Schließen“ nach
    /// einem Fehler setzt ihn zurück, „Download-Seite öffnen“ öffnet die Release-Seite.
    fn after_update_action(&mut self, ctx: &egui::Context, action: UpdateAction) {
        match action {
            UpdateAction::Skip => self.pending_notice = None,
            UpdateAction::InstallNow => self.begin_install(ctx),
            UpdateAction::Retry => {
                self.installer.reset();
                self.begin_install(ctx);
            }
            UpdateAction::CancelInstall => self.installer.cancel(),
            UpdateAction::CloseFailed => self.installer.reset(),
            UpdateAction::OpenDownloadPage => {
                if let Some(update) = &self.update_dialog.update {
                    open_release_page(ctx, update);
                }
            }
            UpdateAction::Later | UpdateAction::Hide => {}
        }
    }

    /// Esc oder ✕ der Meldung: wie [`UpdateDialog::close_action`].
    fn close_update_notice(&mut self, ctx: &egui::Context) {
        let failed = matches!(self.installer.state(), InstallState::Failed(_));
        let action = self.update_dialog.close_action(failed);
        self.update_dialog
            .apply(&mut self.ws, action, update_check::now_unix());
        self.after_update_action(ctx, action);
    }

    /// Die Meldung „Neue Version verfügbar“ in jedem Bild nach den übrigen Fenstern und vor den
    /// Rückfragen: erst die Regeln ([`enforce_update_rules`]), dann von allein öffnen, dann
    /// zeichnen. Danach einmal der Hinweis „Aktualisiert auf Version X“ (nicht während einer
    /// Rückfrage).
    fn show_update_notice(&mut self, ctx: &egui::Context) {
        enforce_update_rules(
            &self.ws,
            &self.projects,
            &self.settings,
            &self.overview,
            &self.feedback,
            &mut self.update_dialog,
        );
        self.auto_open_update_notice();
        // Dieselben Angaben wie `notice_view`, nur ohne `self` ganz zu borgen.
        let (locked, retry) = (self.restart_locked(), self.retry_possible());
        let view = install_view(locked, self.installer.state(), retry);
        let installable = self.installable();
        if let Some(action) = update_dialog::show(
            ctx,
            &mut self.ws,
            &mut self.update_dialog,
            view,
            installable,
        ) {
            self.after_update_action(ctx, action);
        }
        if self.ws.prompt.is_none()
            && update_dialog::show_after_update(ctx, &mut self.after_update)
                == Some(update_dialog::AfterUpdateAction::Feedback)
        {
            let info = self.feedback_context(ctx);
            open_feedback(
                &mut self.ws,
                &mut self.projects,
                &mut self.settings,
                &mut self.overview,
                &mut self.feedback,
                info,
            );
            // Der Hinweis geht erst zu, wenn die Rückmeldung wirklich offen ist (etwa nicht,
            // solange ein Export schreibt).
            if self.feedback.open {
                self.after_update = None;
            }
        }
    }

    /// Arbeitsbereich, nur lesend (für Tests).
    #[doc(hidden)]
    pub fn ws(&self) -> &Workspace {
        &self.ws
    }

    /// Schaltet den Hinweis auf den Katalog ein (für Tests).
    #[doc(hidden)]
    pub fn enable_catalog_hint(&mut self) {
        self.catalog_hint.enabled = true;
    }

    /// Arbeitsbereich (für Tests).
    #[doc(hidden)]
    pub fn ws_mut(&mut self) -> &mut Workspace {
        &mut self.ws
    }

    /// Arbeitsbereich, die Auswahl und Fenster der Aktionen im Fenster Projekte und der Zustand
    /// des Reiters Versionen (für Tests).
    #[doc(hidden)]
    pub fn panels_mut(&mut self) -> (&mut Workspace, &mut ProjectsUi, &mut VersionsUi) {
        (&mut self.ws, &mut self.projects.ui, &mut self.versions_ui)
    }

    /// Arbeitsbereich und die Fenster Projekte und Einstellungen (für Tests).
    #[doc(hidden)]
    pub fn windows_mut(&mut self) -> (&mut Workspace, &mut ProjectsWindow, &mut SettingsWindow) {
        (&mut self.ws, &mut self.projects, &mut self.settings)
    }

    /// Zustand des Fensters „Tastenkürzel“ (für Tests).
    #[doc(hidden)]
    pub fn overview_mut(&mut self) -> &mut OverviewState {
        &mut self.overview
    }

    /// Zustand der schwebenden Felder (für Tests).
    #[doc(hidden)]
    pub fn shell_mut(&mut self) -> &mut ShellState {
        &mut self.shell
    }

    /// Zustand des Fensters „Rückmeldung“ (für Tests).
    #[doc(hidden)]
    pub fn feedback_mut(&mut self) -> &mut FeedbackDialog {
        &mut self.feedback
    }

    /// Ersetzt den Dateimanager für den Rückmeldungsordner (für Tests: eine Nachbildung).
    #[doc(hidden)]
    pub fn set_system_open(&mut self, open: Box<dyn SystemOpen>) {
        self.system_open = open;
    }

    /// Wunsch aus einem Menü oder einer Taste ausführen.
    #[doc(hidden)]
    pub fn apply_menu_request(&mut self, ctx: &egui::Context, request: MenuRequest) {
        match request {
            MenuRequest::None => {}
            MenuRequest::Projects => {
                open_projects(&mut self.ws, &mut self.projects, &mut self.settings)
            }
            MenuRequest::Settings => {
                open_settings(&mut self.ws, &mut self.projects, &mut self.settings, false)
            }
            // Wie die Einstellungen nicht bei offener Rückfrage; ein offenes Fenster bleibt, wie
            // es ist.
            MenuRequest::Addins => {
                if self.ws.prompt.is_none() && !self.addins.is_open() {
                    self.addins.open();
                }
            }
            MenuRequest::Shortcuts => open_overview(
                &mut self.ws,
                &mut self.projects,
                &mut self.settings,
                &mut self.overview,
            ),
            MenuRequest::Feedback => {
                let info = self.feedback_context(ctx);
                open_feedback(
                    &mut self.ws,
                    &mut self.projects,
                    &mut self.settings,
                    &mut self.overview,
                    &mut self.feedback,
                    info,
                );
            }
        }
    }

    /// Schnappschuss für das Fenster „Rückmeldung“: Version, System, Grafikkarte,
    /// Bildschirmgröße (falls bekannt), die letzten Schritte und Protokollzeilen, was vor der
    /// Anzeige zu entfernen ist (Benutzer, Ordner der offenen Dokumente) und der Datenordner
    /// (Ordner der Konfigurationsdatei).
    fn feedback_context(&self, ctx: &egui::Context) -> FeedbackContext {
        let screen = ctx
            .input(|i| {
                let vp = i.viewport();
                vp.monitor_size
                    .map(|s| s * vp.native_pixels_per_point.unwrap_or(1.0))
            })
            .filter(|s| s.x >= 1.0 && s.y >= 1.0)
            .map(|s| (s.x.round() as u32, s.y.round() as u32));
        let mut documents: Vec<PathBuf> = Vec::new();
        for tab in &self.ws.tabs {
            let dirs = tab
                .store
                .as_ref()
                .map(|s| s.dir().to_path_buf())
                .into_iter()
                .chain(tab.source_dir.clone());
            for dir in dirs {
                let shown = PathBuf::from(crate::file_chooser::display_path(&dir));
                for p in [dir, shown] {
                    if !documents.contains(&p) {
                        documents.push(p);
                    }
                }
            }
        }
        FeedbackContext {
            info: crate::build_info::build_info(),
            screen,
            steps: crate::diag::recent_steps(),
            log: crate::diag::recent_lines(feedback_dialog::LOG_LINES),
            personal: Personal::from_env(documents),
            data_dir: self
                .ws
                .config_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            crash_report: None,
            from_crash: false,
        }
    }

    /// Bild vom Fenster für die Rückmeldung: anfordern, sobald das Fenster ein Bild lang weg
    /// war, und das Bild aus der Ablage holen, die der Rückruf füllt.
    fn feedback_shot(&mut self, ctx: &egui::Context) {
        use crate::feedback_shot::ShotStep;
        if let Some(img) = self.shot_inbox.take() {
            self.feedback.shot_received(img);
        }
        if self.feedback.shot_tick(std::time::Instant::now()) == ShotStep::RequestScreenshot {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                self.shot_inbox.request(ctx),
            ));
        }
    }

    /// Führt eine Aktion des Fensters „Rückmeldung“ aus: Browser und Zwischenablage über egui,
    /// den Ordner über den Dateimanager ([`SystemOpen`]).
    fn feedback_action(&mut self, ctx: &egui::Context, action: FeedbackAction) {
        match action {
            FeedbackAction::OpenBrowser(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            FeedbackAction::OpenFolder(dir) => {
                if !self.system_open.open_folder(&dir) {
                    crate::diag::warn("Could not open the feedback folder");
                }
            }
            FeedbackAction::Copy(text) => ctx.copy_text(text),
            FeedbackAction::Close => {}
        }
    }

    /// Tastenkürzel über die Tastenbelegung ([`Workspace::keymap`], Verteiler
    /// [`keymap::dispatch`]), ausgeführt wie Menü und Knöpfe über [`commands::run_key`]: Datei-
    /// Befehle, Rückgängig und Wiederholen, im Modell Skizze extrudieren, Verrunden,
    /// Sichtbarkeit, Löschen und Letzten Befehl wiederholen, in der offenen Skizze die Werkzeuge
    /// (L, R, C, P, Leertaste), „Konstruktion umschalten“ (X) und in der Zeichnung die Schalter
    /// „Maß“ und „Position“; Esc, Enter und Entf von Skizze und Zeichnung bleiben dort fest. Nur
    /// ohne aktives Eingabefeld (dort gehören die Tasten dem Feld; ein über Tab fokussierter
    /// Knopf zählt mit, die Leertaste drückt ihn), ohne offene Rückfrage (die sonst überschrieben
    /// würde) und nur im ersten Durchgang eines Bildes (ein verworfener Durchgang würde das
    /// Kürzel sonst zweimal ausführen). Der Marker der Verlaufsleiste und die Ansicht sperren
    /// nichts, auch nicht die Leertaste: Sie wird hier vor dem Aufbau der Bedienelemente
    /// verbraucht, der Marker bekommt also keinen Ersatzklick. Das Kürzel für Projekte öffnet das
    /// Fenster Projekte ([`open_projects`]), S die Übersicht der Tastenkürzel ([`open_overview`];
    /// der getippte Text der Taste wird sicherheitshalber verbraucht, damit er nicht im
    /// Suchfeld landet). Die Befehle von Modell, Skizze und Zeichnung sind wie Rückgängig
    /// gesperrt, solange ein Fenster offen ist ([`PlanoraApp::windows_open`]), und außerdem,
    /// solange das Fenster Projekte offen ist (sonst träfe Entf das Dokument dahinter); die
    /// Taste bleibt dann liegen. Ausgeführt wird in der Reihenfolge der Tabelle, Rückgängig und
    /// Wiederholen zuletzt; sie sind zusätzlich gesperrt, solange eine Maustaste gedrückt ist
    /// ([`PlanoraApp::undo_keys`]).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.current_pass_index() != 0 {
            return;
        }
        // Skizzen 10: Alt allein und Pfeil hoch gehalten (die Triade der 3D-Skizze); der Verfolger
        // muss jedes Bild sehen, auch wenn sonst gesperrt ist.
        keymap::dispatch::track_held_digits(ctx);
        self.triad_keys(ctx);
        // Strg+C/X/V gehören der Skizze nur, solange im aktiven Tab eine Skizze offen ist (auch
        // für die abgedockten Fenster).
        keymap::clipboard_keys::set_sketch_open(
            ctx,
            self.ws.active_tab().state.sketch_session.is_some(),
        );
        // Strg+C und Strg+V für Körper gelten auch aus den abgedockten Fenstern.
        let model = keymap::dispatch::current_area(&self.ws.active_tab().state)
            == keymap::Area::Model
            && self.ws.prompt.is_none()
            && !(self.windows_open() || self.projects.is_open());
        keymap::clipboard_keys::set_body_clip(ctx, model);
        keymap::clipboard_keys::set_canvas_clip(
            ctx,
            crate::plugin_canvas::clip_target(&self.ws).is_some(),
        );
        // Der Text für „Bearbeiten → Einfügen“ einer Plug-in-Fläche, vor den Tasten (er soll
        // nicht noch einmal als Strg+V zählen).
        crate::plugin_canvas::take_menu_paste(ctx, &mut self.ws);
        if self.ws.prompt.is_some() {
            return;
        }
        if viewport::typing(ctx) {
            // In einem Feld am Zeiger gehört alles dem Feld, nur Rückgängig und Wiederholen nehmen
            // wie sonst den letzten Skizzenschritt (das Textfeld sieht die Taste dann nicht).
            if viewport::draw_field_has_keyboard(ctx) {
                self.undo_keys(ctx);
            }
            self.fit_key_while_typing(ctx);
            return;
        }
        // Nur mit dem Feature `absturz-test` (nie in Release-Builds, nicht in der Übersicht der
        // Tastenkürzel): Strg+Umschalt+Alt+F12 löst absichtlich eine Panik aus.
        #[cfg(feature = "absturz-test")]
        {
            let mods = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT | egui::Modifiers::ALT;
            if ctx.input_mut(|i| i.consume_key(mods, egui::Key::F12)) {
                panic!("Crash test: triggered on purpose");
            }
        }
        let windows = self.windows_open() || self.projects.is_open();
        // Skizzenbemaßung: Tab schaltet Ø/R der Vorschau um, statt den Fokus weiterzugeben. Hier
        // vor dem Aufbau der Bedienelemente, sonst nähme schon das erste den Fokus.
        if !windows
            && let Some((se, sk)) = self.ws.active_tab_mut().state.session_sketch_mut()
            && se.tool == crate::sketch_state::Tool::Dimension
            && se.dim.plan.is_none()
            && !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            se.toggle_dimension_preview(sk);
        }
        let area = keymap::dispatch::current_area(&self.ws.active_tab().state);
        // Tab gehört der Triade nur, wenn sie zu sehen ist (3D-Skizze und Zeichenwerkzeug); sonst
        // bleibt er, wie er war (Gesamtprüfung).
        let triad_shown = self.triad_shown();
        let want = |a: Action| {
            !is_history_key(a)
                && a != Action::SketchLockZ
                && (!is_triad_cycle(a) || triad_shown)
                && (!windows
                    || a.area() == keymap::Area::All
                    || (is_fit(a) && self.only_tab_windows_open()))
        };
        let extra_area = keymap::dispatch::extra_area(&self.ws.active_tab().state);
        // Offene Skizze im Tab einer Plug-in-Fläche: Eingepasst wird die Fläche (ihr eigenes
        // „Einpassen“), nicht die 3D-Kamera, die dort nicht zu sehen ist.
        let canvas_sketch = extra_area == Some(keymap::Area::Canvas);
        let mut pressed = keymap::dispatch::pressed_if(ctx, &self.ws.keymap, area, |a| {
            want(a) && !(canvas_sketch && a == Action::SketchFit)
        });
        // Offene Skizze im Tab einer Plug-in-Fläche: danach die Tasten der Fläche, soweit die
        // Skizze sie nicht schon verbraucht hat.
        if let Some(extra) = extra_area {
            let more = keymap::dispatch::pressed_if(ctx, &self.ws.keymap, extra, |a| {
                a.area() == extra && want(a)
            });
            pressed.extend(more);
        }
        if pressed.contains(&Action::SketchTriadCycleHandle) {
            // Tab gehört der Triade, nicht dem Wechsel des Fokus (wie bei der Skizzenbemaßung).
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        // Der Text von Strg+V für `CanvasPaste` (nur dieses Bild).
        self.ws.paste_text = keymap::clipboard_keys::take_paste_text(ctx);
        self.run_pressed(ctx, &pressed, true);
        // Plug-in-Befehle: nach den Aktionen (sie nehmen ihre Tasten zuerst), nur angemeldete.
        let scope = keymap::dispatch::current_scope(&self.ws.active_tab().state);
        let plugin_keys = keymap::dispatch::pressed_plugin(ctx, &self.ws.keymap, scope.as_deref());
        crate::plugins::run_keys(&mut self.ws, &plugin_keys);
        self.undo_keys(ctx);
    }

    /// Sind höchstens Fenster des aktiven Tabs offen (Befehlsfenster), also keines, das vor dem
    /// Modell steht? Dann passt F6 die Ansicht ein, wie der Knopf der Navigationsleiste.
    fn only_tab_windows_open(&self) -> bool {
        !(self.update_dialog.open || self.projects.is_open() || self.app_windows_open())
    }

    /// Einpassen auch, während ein Feld eines Befehlsfensters die Tastatur hat (es öffnet mit dem
    /// Zeiger im ersten Feld): nur mit einer Funktionstaste, die nie Text ist.
    fn fit_key_while_typing(&mut self, ctx: &egui::Context) {
        // Im Tab einer Plug-in-Fläche ist die 3D-Kamera nicht zu sehen.
        let extra = keymap::dispatch::extra_area(&self.ws.active_tab().state);
        if !self.only_tab_windows_open() || extra == Some(keymap::Area::Canvas) {
            return;
        }
        let area = keymap::dispatch::current_area(&self.ws.active_tab().state);
        let pressed = keymap::dispatch::pressed_if(ctx, &self.ws.keymap, area, |a| {
            is_fit(a)
                && self.ws.keymap.bindings(a).iter().all(|b| match b {
                    keymap::Binding::Key(c) => (egui::Key::F1..=egui::Key::F35).contains(&c.key),
                    _ => true,
                })
        });
        self.run_pressed(ctx, &pressed, false);
    }

    /// Führt die gedrückten Aktionen in der Reihenfolge der Tabelle aus. `strip_text`: Öffnet
    /// eine davon ein Fenster mit Textfeld, wird der Text der Taste aus der Eingabe des
    /// Hauptfensters genommen (er soll nicht im neuen Feld landen).
    fn run_pressed(&mut self, ctx: &egui::Context, pressed: &[Action], strip_text: bool) {
        for &a in Action::ALL.iter().filter(|a| pressed.contains(a)) {
            let request = commands::run_key_pressed(&mut self.ws, a);
            // Die Befehlsbox (S) bekommt gleich ein Suchfeld mit Fokus: Das „s“ gehört nicht hinein.
            let opens_box = matches!(a, Action::CommandBox | Action::SketchCommandBox);
            if strip_text
                && (opens_box || matches!(request, MenuRequest::Shortcuts | MenuRequest::Feedback))
            {
                // Sicherheitshalber: der Text der Taste soll nicht im neuen Textfeld landen.
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
            }
            self.apply_menu_request(ctx, request);
        }
    }

    /// Speist die Tasten aus abgedockten Feldern, die im vorigen Bild keine Aktion waren, in die
    /// Eingabe des Hauptfensters: nach dessen Kürzeln (die Tastenbelegung sah sie schon im
    /// Feld, nichts wirkt doppelt), vor den Fenstern und Ansichten, die Esc, Enter und Entf fest
    /// lesen. Nicht, solange im Hauptfenster ein Eingabefeld die Tastatur hat (die Tasten gehörten
    /// sonst ihm) oder eine Rückfrage offen ist; dann verfallen sie.
    ///
    /// Wurde im vorigen Bild in einem abgedockten Fenster geklickt oder getippt, gibt das
    /// Hauptfenster zuerst seinen Tastaturfokus ab ([`viewport::release_keyboard`]). Während des
    /// Neustarts nach einem Update verfällt alles (nichts wirkt später veraltet nach).
    fn feed_child_keys(&mut self, ctx: &egui::Context) {
        let keys = std::mem::take(&mut self.keys_for_main);
        let from_tree = std::mem::take(&mut self.keys_for_main_from_tree);
        let touched = crate::detach::take_child_touched(ctx);
        if self.input_locked() {
            return;
        }
        if touched {
            viewport::release_keyboard(ctx);
        }
        if keys.is_empty() || self.ws.prompt.is_some() || viewport::typing(ctx) {
            return;
        }
        if from_tree {
            self.tree_keys_fed = Some(crate::browser::open_tree_prompts(
                &self.ws.active_tab().state,
            ));
        }
        ctx.input_mut(|i| i.events.extend(keys));
    }

    /// Tastenkürzel aus abgedockten Fenstern (Spec „Tastenkürzel aus abgedockten Fenstern“):
    /// Jedes abgedockte Fenster legt nach seinem Inhalt ab, was der nicht verbraucht hat
    /// ([`crate::detach::take_child_keys`]); hier, am Ende des Bilds, nachdem alle Fenster
    /// gezeichnet sind, wirken diese Tasten genau einmal mit denselben Sperren wie im
    /// Hauptfenster ([`PlanoraApp::shortcuts`]): nichts bei offener Rückfrage oder während ein
    /// Eingabefeld des Fensters die Tastatur hat; bei offenem Fenster (und in jedem abgedockten
    /// Dialog) nur die Kürzel mit Bereich „Überall“; Rückgängig und Wiederholen nur ohne offenes
    /// Fenster und ohne gedrückte Maustaste. Die Tabulatortaste der Skizzenbemaßung gilt nur im
    /// Hauptfenster (im abgedockten Fenster wandert der Fokus wie gewohnt). Ein Weg je Fenster:
    /// Das Hauptfenster liest seine eigene Eingabe in [`PlanoraApp::shortcuts`], die abgedockten
    /// Fenster kommen nur hierher.
    fn shortcuts_from_children(&mut self, ctx: &egui::Context) {
        let list = crate::detach::take_child_keys(ctx);
        if list.is_empty() || self.input_locked() {
            return;
        }
        let tree = crate::detach::viewport_id(crate::detach::Place::Tree);
        for mut keys in list {
            // Je Fenster neu: ein Kürzel des vorigen kann eine Rückfrage geöffnet haben.
            if self.ws.prompt.is_some() || keys.typing {
                continue;
            }
            // Die Fläche eines Arbeitsbereichs im eigenen Fenster (Task 13): ihre Tasten wirken
            // wie im Hauptfenster mit dieser Fläche, im Tab des Fensters (Bereich „Fläche“, die
            // Befehle dieses Arbeitsbereichs, die Werkzeuge dieses Tabs). Ist der Tab inzwischen
            // nicht mehr der aktive, verfallen sie.
            let canvas = crate::canvas::window::window_of(ctx, keys.viewport);
            if canvas.is_some_and(|(tab, _)| tab != self.ws.active_tab().id) {
                continue;
            }
            // Bereich und Arbeitsbereich dieses Fensters ausdrücklich (nicht über den Tab: bei
            // offener Skizze im Hauptfenster gälten sonst deren Tasten, etwa R oder Esc).
            let (area, scope) = keymap::dispatch::window_target(
                &self.ws.active_tab().state,
                canvas.map(|(_, w)| w),
            );
            let main_area = canvas.map(|(_, w)| {
                let state = &mut self.ws.active_tab_mut().state;
                state.canvas_ui.key_window = Some(w);
                std::mem::replace(&mut state.drawing_ui.area, WorkArea::Plugin(w))
            });
            // Rückfragen des Baums, die ein Kürzel aus dem Baumfenster öffnet (Entf), gehören
            // über das Baumfenster wie die aus seinen Zeilen.
            let from_tree = keys.viewport == tree;
            let before = crate::browser::open_tree_prompts(&self.ws.active_tab().state);
            let only_all =
                (keys.dialog && canvas.is_none()) || self.windows_open() || self.projects.is_open();
            let triad_shown = self.triad_shown();
            let pressed = keymap::dispatch::pressed_in(
                &mut keys.events,
                keys.focus,
                &self.ws.keymap,
                area,
                // Die Tasten der Triade (Skizzen 10) gelten nur im Hauptfenster: Z sperren
                // wirkt nur gehalten ([`PlanoraApp::triad_keys`]), Tab wandert im abgedockten
                // Fenster wie gewohnt mit dem Fokus.
                |a| {
                    !is_history_key(a)
                        && a != Action::SketchLockZ
                        && a != Action::SketchTriadCycleHandle
                        && (a != Action::SketchTriadCyclePlane || triad_shown)
                        && !(only_all && a.area() != keymap::Area::All)
                },
            );
            // Strg+C/X/V einer Fläche im eigenen Fenster gehen an genau diese Fläche.
            self.ws.paste_text = keys.paste.take();
            self.ws.clip_canvas = canvas.map(|(_, w)| w);
            self.run_pressed(ctx, &pressed, false);
            self.ws.clip_canvas = None;
            self.ws.paste_text = None;
            let plugin_keys = keymap::dispatch::pressed_plugin_in(
                &mut keys.events,
                keys.focus,
                &self.ws.keymap,
                scope.as_deref(),
            );
            crate::plugins::run_keys(&mut self.ws, &plugin_keys);
            let history = !self.windows_open() && !keys.pointer_down;
            if history {
                let pressed = keymap::dispatch::pressed_in(
                    &mut keys.events,
                    keys.focus,
                    &self.ws.keymap,
                    area,
                    is_history_key,
                );
                for a in [Action::Undo, Action::Redo] {
                    if pressed.contains(&a) {
                        commands::run_action(&mut self.ws, a);
                    }
                }
            }
            // Der Bereich des Hauptfensters zurück, außer eine Aktion hat ihn gewechselt; im Tab
            // des Fensters, auch wenn eine Aktion inzwischen einen anderen Tab vorn hat.
            if let (Some((tab, w)), Some(main)) = (canvas, main_area)
                && let Some(t) = self.ws.tabs.iter_mut().find(|t| t.id == tab)
            {
                t.state.canvas_ui.key_window = None;
                if t.state.drawing_ui.area == WorkArea::Plugin(w) {
                    t.state.drawing_ui.area = main;
                }
            }
            // Felder: der Rest (feste Tasten der Ansichten wie Esc, Enter, Entf) gehört dem
            // Hauptfenster. Dialoge verwerfen ihn (Esc und Enter haben sie selbst gelesen), das
            // Fenster einer Fläche auch (Esc hat die Fläche selbst gelesen; im Hauptfenster
            // träfe er sonst etwa die offene Skizze).
            // Rückgängig und Wiederholen bleiben nur liegen, wenn sie gesperrt waren; dann
            // wirken sie dort ebensowenig.
            if from_tree {
                crate::browser::mark_tree_hosted(ctx, &self.ws.active_tab().state, before);
            }
            if !keys.dialog && canvas.is_none() {
                self.keys_for_main_from_tree |= from_tree && !keys.events.is_empty();
                self.keys_for_main.append(&mut keys.events);
            }
            // Das Bild ist schon gezeichnet: das Ergebnis zeigt das nächste.
            ctx.request_repaint();
        }
    }

    /// Die Tasten der Triade der 3D-Skizze (Skizzen 10): Alt allein (oder was belegt ist) löst
    /// beim Loslassen seine Aktion aus ([`keymap::dispatch::tapped`]; Alt mit Ziehen, Rad oder
    /// Taste nicht), und „Z sperren“ gilt, solange seine Taste gehalten wird
    /// ([`keymap::dispatch::held`]). Beides nur bei offener Skizze und ohne Rückfrage, Fenster
    /// oder Eingabefeld; sonst fällt die Sperre. Die Felder am Zeiger (Länge, Winkel, Z-Abstand)
    /// sperren die Triade nicht: Sie haben beim Zeichnen fast immer die Tastatur (Task 11).
    fn triad_keys(&mut self, ctx: &egui::Context) {
        let triad_shown = self.triad_shown();
        let tap = keymap::dispatch::tapped(ctx);
        let free = self.ws.prompt.is_none()
            && (!viewport::typing(ctx) || viewport::draw_field_has_keyboard(ctx))
            && !self.windows_open()
            && !self.projects.is_open();
        let km = &self.ws.keymap;
        let held =
            free && keymap::dispatch::held(ctx, km, keymap::Area::Sketch, Action::SketchLockZ);
        let actions = match tap {
            Some(m) if free => keymap::dispatch::tap_actions(km, keymap::Area::Sketch, m),
            _ => Vec::new(),
        };
        let Some(se) = self.ws.active_tab_mut().state.sketch_session.as_mut() else {
            return;
        };
        se.triad.lock_z = held && actions.is_empty();
        // Ebene und Griff der Triade wechseln nur, wenn sie zu sehen ist; sonst geschieht nichts,
        // auch kein Eintrag in „Letzte Schritte“ (Gesamtprüfung).
        for a in actions
            .into_iter()
            .filter(|&a| !is_triad_cycle(a) || triad_shown)
        {
            commands::run_action(&mut self.ws, a);
        }
    }

    /// Ist die Triade der 3D-Skizze im aktiven Tab zu sehen (3D-Skizze und Zeichenwerkzeug,
    /// [`crate::sketch_triad::triad_visible`])? Nur dann gehören ihr Tab und Alt.
    fn triad_shown(&self) -> bool {
        let state = &self.ws.active_tab().state;
        match (state.sketch_session.as_ref(), state.session_sketch()) {
            (Some(se), Some(sk)) => crate::sketch_triad::triad_visible(se, sk),
            _ => false,
        }
    }

    /// Ist ein Fenster offen, das Rückgängig und die Befehle von Modell, Skizze und Zeichnung
    /// sperrt? Ein Fenster des Tabs ([`crate::workspace::DocTab::dialog_open`], auch Export und
    /// Import), „Über“, ein Fenster der Aktionen im Fenster Projekte („Neues Projekt“,
    /// „Umbenennen“, „Löschen“, …), ein Fenster des Reiters Versionen, das Fenster Einstellungen
    /// (es ist wie die Dateifenster ein Fenster mit Dateiauswahl) oder die Übersicht
    /// „Tastenkürzel“ (wie „Über“; S öffnet sie also nicht noch einmal) oder das Fenster
    /// „Rückmeldung“. Das Fenster Projekte
    /// selbst sperrt Rückgängig nicht (es ändert kein Dokument), wohl aber die Befehle der
    /// Bereiche (siehe [`PlanoraApp::shortcuts`]). Ebenso die Meldung „Neue Version verfügbar“.
    fn windows_open(&self) -> bool {
        self.update_dialog.open || self.other_windows_open()
    }

    /// [`PlanoraApp::windows_open`] ohne die Meldung „Neue Version verfügbar“ (die den Neustart
    /// nach einem Update nicht aufhält).
    fn other_windows_open(&self) -> bool {
        self.app_windows_open() || self.ws.active_tab().dialog_open()
    }

    /// Die Fenster des Programms ohne die des aktiven Tabs (und ohne „Neue Version verfügbar“).
    fn app_windows_open(&self) -> bool {
        self.ws.about_open
            || self.overview.open
            || self.feedback.open
            || self.after_update.is_some()
            || self.crash_notice.as_ref().is_some_and(|n| n.open)
            || self.catalog_hint.open
            || crate::project_actions::dialog_open(&self.projects.ui)
            || self.settings.is_open()
            || crate::versions_panel::has_pending(&self.versions_ui)
    }

    /// Ist außer dem Bearbeiten-Fenster des aktiven Tabs (Spec §4.10) nichts offen, darf
    /// Rückgängig es abbrechen ([`crate::workspace::DocTab::cancel_edit_window`]).
    fn only_edit_window_open(&self) -> bool {
        let tab = self.ws.active_tab();
        !self.update_dialog.open && !self.app_windows_open() && tab.edit_window_open() && {
            // Neben dem Bearbeiten-Fenster darf kein anderes Fenster des Tabs offen sein.
            let s = &tab.state;
            tab.dialog.is_none()
                && tab.blend_dialog.is_none()
                && tab.export_dialog.is_none()
                && tab.import_dialog.is_none()
                && tab.step_import_dialog.is_none()
                && tab.dxf_dialog.is_none()
                && tab.svg_dialog.is_none()
                && tab.drawing_dialog.is_none()
                && s.dimension_dialog.is_none()
                && s.sheet_dialog.is_none()
                && s.pending_delete.is_none()
                && s.pending_delete_drawing.is_none()
                && s.pending_delete_dimension.is_none()
                && s.rename_draft.is_none()
                && s.rename_drawing_draft.is_none()
        }
    }

    /// Rückgängig und Wiederholen (R8; Tasten laut Tastenbelegung). Gesperrt (die Tasten
    /// bleiben dann unverbraucht), solange ein Fenster offen ist ([`PlanoraApp::windows_open`])
    /// und solange eine Maustaste gedrückt ist: Mitten im Ziehen würde das halbe Ziehen sonst
    /// ein Schritt und gleich wieder zurückgenommen. Der Verteiler nimmt Umschalttasten genau,
    /// Strg+Umschalt+Z wird also nie zu Strg+Z. Gehaltene Tasten: jedes Bild mit
    /// (Wiederholungs-)Ereignis ist ein Schritt, mehrere Ereignisse desselben Kürzels in einem
    /// Bild zusammen nur einer (der Verteiler verbraucht sie alle). Kommen beide in einem Bild,
    /// erst Rückgängig, dann Wiederholen.
    fn undo_keys(&mut self, ctx: &egui::Context) {
        if self.only_edit_window_open() {
            // Spec §4.10: Strg+Z (und Strg+Y) bricht ein offenes Bearbeiten zuerst ab, wie
            // „Abbrechen“; der Verlauf bleibt in diesem Druck unberührt.
            let area = keymap::dispatch::current_area(&self.ws.active_tab().state);
            let pressed = keymap::dispatch::pressed_if(ctx, &self.ws.keymap, area, is_history_key);
            if pressed.contains(&Action::Undo) || pressed.contains(&Action::Redo) {
                self.ws.active_tab_mut().cancel_edit_window();
            }
            return;
        }
        if self.windows_open() {
            return;
        }
        if ctx.input(|i| i.pointer.any_down()) {
            // Ein Griffzug hat die Skizze nicht berührt: Rückgängig nimmt nur ihn zurück.
            let state = &self.ws.active_tab().state;
            if state
                .sketch_session
                .as_ref()
                .is_some_and(|se| se.grip_drag.is_some())
            {
                let area = keymap::dispatch::current_area(state);
                let pressed =
                    keymap::dispatch::pressed_if(ctx, &self.ws.keymap, area, is_history_key);
                if pressed.contains(&Action::Undo) {
                    self.ws.active_tab_mut().state.undo_sketch();
                }
            }
            return;
        }
        let area = keymap::dispatch::current_area(&self.ws.active_tab().state);
        let pressed = keymap::dispatch::pressed_if(ctx, &self.ws.keymap, area, is_history_key);
        for a in [Action::Undo, Action::Redo] {
            if pressed.contains(&a) {
                commands::run_action(&mut self.ws, a);
            }
        }
    }
}

/// Wechselt `a` Ebene oder Griff der Triade (Skizzen 10)?
fn is_triad_cycle(a: Action) -> bool {
    matches!(
        a,
        Action::SketchTriadCyclePlane | Action::SketchTriadCycleHandle
    )
}

/// Rückgängig oder Wiederholen: deren Tasten prüft [`PlanoraApp::undo_keys`] mit eigenen Sperren.
fn is_history_key(a: Action) -> bool {
    matches!(a, Action::Undo | Action::Redo)
}

/// Einpassen in Modell, Skizze und Zeichnung (F6): ändert nur die Ansicht.
fn is_fit(a: Action) -> bool {
    matches!(a, Action::ViewFit | Action::SketchFit | Action::DrawingFit)
}

/// Rückgängig im aktiven Tab (bei offener Skizze in der Skizze). Die Statuszeile nennt danach
/// den Schritt als Hinweis in normaler Farbe (`state.info`, „Rückgängig: Quader anlegen“) oder
/// sagt als Meldung, warum es nicht geht (etwa „Es gibt nichts rückgängig zu machen.“).
/// Schlägt das Zurückladen fehl, steht dort die Meldung von [`crate::workspace::DocTab::undo`];
/// hat der erreichte Stand ein fehlerhaftes Feature, dessen Fehler.
pub(crate) fn undo_active(ws: &mut Workspace) {
    history_step(ws, true);
}

/// Wiederholen im aktiven Tab; Meldung wie bei [`undo_active`].
pub(crate) fn redo_active(ws: &mut Workspace) {
    history_step(ws, false);
}

fn history_step(ws: &mut Workspace, undo: bool) {
    // Das Umbenennen einer Zeitleistengruppe in der Klammer ist ein laufender Befehl: Rückgängig
    // bricht es ab (ohne Spur, kein Verlaufsschritt); erst der nächste Druck springt.
    if ws
        .active_tab_mut()
        .state
        .timeline_group_rename
        .take()
        .is_some()
    {
        return;
    }
    // Ebenso das Umbenennen eines Auswahlsatzes in seiner Browserzeile (TP 8).
    if ws
        .active_tab_mut()
        .state
        .selection_set_rename
        .take()
        .is_some()
    {
        return;
    }
    // Eine Regel wie in Fusion: Rückgängig (und Wiederholen) bricht zuerst alles Laufende ab –
    // einen offenen langen Schritt eines Plug-ins (verworfen) und die Werkzeuge der Zeichenfläche
    // (`tool-ended(cancelled)`, nur lesend, hinterlässt nichts). Wurde etwas abgebrochen, endet
    // dieser Tastendruck dort, und der Verlauf bleibt unberührt; erst der nächste springt.
    let active = ws.active_tab().id;
    let long = crate::plugin_document::cancel_long_steps(ws, Some(active));
    let tools = crate::plugin_canvas::end_tools(
        ws,
        active,
        planora_plugin_host::runtime::ToolEnd::Cancelled,
    );
    crate::plugin_canvas::deliver(ws);
    // Endet damit das Bearbeiten eines Plug-in-Körpers, kehrt der Marker mit zurück
    // (`settle_edits` in beiden Abbrüchen, Ruling F2).
    if long || tools {
        return;
    }
    // Ebenso ein Bearbeiten eines Plug-in-Körpers, das noch offen ist (etwa im Dialog des
    // Plug-ins): Es ist ein laufender Befehl. Dieser Druck bricht es ab (Dialog zu, das Plug-in
    // bekommt seinen Abbruch, Marker zurück auf `m0`, kein Schritt). Die eingebauten
    // Bearbeiten-Fenster bricht schon `undo_keys` ab (`DocTab::cancel_edit_window`); die
    // Skizze hat ihren eigenen Verlauf.
    if crate::plugin_bodies::cancel_edit(ws) {
        return;
    }
    step_history(ws, undo);
}

/// Der Schritt im Verlauf des aktiven Tabs ([`history_step`] ohne das Ende der Werkzeuge).
fn step_history(ws: &mut Workspace, undo: bool) {
    let tab = ws.active_tab_mut();
    if tab.jump_ahead(undo) {
        return;
    }
    jump_history(tab, undo);
}

/// Der Sprung selbst; ein lange rechnender kommt erst hierher, wenn er fertig ist.
pub(crate) fn jump_history(tab: &mut crate::workspace::DocTab, undo: bool) {
    let blocked = if undo {
        tab.undo_blocked()
    } else {
        tab.redo_blocked()
    };
    if let Some(why) = blocked {
        tab.state.message = Some(why);
        tab.state.info = None;
        return;
    }
    // Alte Meldungen gehören zum alten Stand; was danach in `message` steht, kommt vom Sprung
    // (etwa „Rückgängig ist nicht möglich.“) und bleibt.
    tab.state.message = None;
    tab.state.info = None;
    tab.state.info_until = None;
    let (label, done, word) = if undo {
        (tab.undo_label(), tab.undo(), Action::Undo.label())
    } else {
        (tab.redo_label(), tab.redo(), Action::Redo.label())
    };
    // Landet der Sprung auf einem Stand mit fehlerhaftem Feature, zeigt die Statuszeile dessen
    // Fehler (Fehlerfarbe) statt des Hinweises; in der offenen Skizze steht der Hinweis hinter
    // der Zeile „Skizzen-Modus: …“, die dort vor Feature-Fehlern kommt.
    let shows_error = tab.state.message.is_some()
        || (tab.state.sketch_session.is_none()
            && crate::browser::status_text(&tab.state).is_some());
    if done.is_ok() && !shows_error {
        tab.state.info = Some(match label {
            Some(l) => format!("{word}: {l}"),
            None => word,
        });
    }
}

/// Kürzel oder Menü „Speichern“: fragt nach Kommentar (Dialog), Ort oder Zweig.
pub(crate) fn begin_save(ws: &mut Workspace, as_new: bool) {
    let tab = ws.active_tab();
    if tab.read_only {
        return;
    }
    let (id, has_store, name) = (tab.id, tab.store.is_some(), tab.name.clone());
    ws.prompt = Some(if as_new || !has_store {
        Prompt::SaveAs {
            tab: id,
            then: None,
            parent: Vec::new(),
            name,
            comment: String::new(),
        }
    } else {
        Prompt::SaveComment {
            tab: id,
            then: None,
            comment: String::new(),
            branch: None,
        }
    });
}

/// Datei → Exportieren … (auch über sein Kürzel): öffnet das Fenster, wenn es Körper gibt; eine
/// offene Skizze wird vorher beendet. Auch in schreibgeschützten Ansichten möglich.
pub(crate) fn open_export(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if tab.state.bodies.is_empty() || tab.state.try_close_sketch().is_err() {
        return;
    }
    tab.export_dialog = Some(ExportDialog::new(&tab.state));
}

/// Die Fenster mit Dateiauswahl des aktiven Tabs (Exportieren, Netz importieren, STEP
/// importieren): gemeinsamer zuletzt benutzter Ordner und gemeinsame Schnellzugriffe.
/// Geänderte Favoriten werden gleich gespeichert ([`Workspace::save_places`]).
#[doc(hidden)]
pub fn show_file_dialogs(ctx: &egui::Context, ws: &mut Workspace) {
    // Der Ordner der Dateiauswahl wird für die Fenster kurz herausgenommen.
    let mut exchange_dir = ws.exchange_dir.take();
    let mut places = ws.places();
    let tab = ws.active_tab_mut();
    if let Some(mut dialog) = tab.export_dialog.take()
        && dialog.show_in(ctx, &mut tab.state, &mut exchange_dir, &mut places)
    {
        tab.export_dialog = Some(dialog);
    }
    if let Some(mut dialog) = tab.import_dialog.take()
        && dialog.show_in(ctx, &mut tab.state, &mut exchange_dir, &mut places)
    {
        tab.import_dialog = Some(dialog);
    }
    if let Some(mut dialog) = tab.step_import_dialog.take()
        && dialog.show_in(ctx, &mut tab.state, &mut exchange_dir, &mut places)
    {
        tab.step_import_dialog = Some(dialog);
    }
    if let Some(mut dialog) = tab.dxf_dialog.take()
        && dialog.show(ctx, &mut tab.state, &mut exchange_dir, &mut places)
            == crate::insert::DialogAction::Open
    {
        tab.dxf_dialog = Some(dialog);
    }
    if let Some(mut dialog) = tab.svg_dialog.take()
        && dialog.show(ctx, &mut tab.state, &mut exchange_dir, &mut places)
            == crate::insert::DialogAction::Open
    {
        tab.svg_dialog = Some(dialog);
    }
    if let Some(mut dialog) = tab.canvas_dialog.take()
        && dialog.show(ctx, &mut tab.state, &mut exchange_dir, &mut places)
            == crate::insert::DialogAction::Open
    {
        tab.canvas_dialog = Some(dialog);
    }
    crate::sketch_dxf_dialog::show_open(ctx, &mut tab.state, &mut exchange_dir, &mut places);
    tab.state.insert_dialog_open = tab.dxf_dialog.is_some() || tab.svg_dialog.is_some();
    ws.exchange_dir = exchange_dir;
    ws.save_places(places);
}

/// Ist ein Dateifenster (Exportieren, Netz importieren, STEP importieren) des aktiven Tabs offen?
fn file_window_open(ws: &Workspace) -> bool {
    let tab = ws.active_tab();
    tab.export_dialog.is_some()
        || tab.import_dialog.is_some()
        || tab.step_import_dialog.is_some()
        || tab.dxf_dialog.is_some()
        || tab.svg_dialog.is_some()
        || tab.canvas_dialog.is_some()
        || tab.state.sketch_dxf_dialog.is_some()
}

/// P10: schließt die Dateifenster des aktiven Tabs für Projekte oder Einstellungen. Ein
/// schreibendes Exportfenster bleibt (sonst endete das Schreiben ohne Meldung); dann `false`,
/// das andere Fenster öffnet nicht und die Statuszeile sagt warum ([`export_busy()`]).
fn close_file_windows(ws: &mut Workspace) -> bool {
    let tab = ws.active_tab_mut();
    if tab
        .export_dialog
        .as_ref()
        .is_some_and(|d| d.is_writing_file())
    {
        tab.state.message = Some(export_busy());
        tab.state.info = None;
        return false;
    }
    tab.export_dialog = None;
    tab.state.sketch_dxf_dialog = None;
    tab.import_dialog = None;
    tab.step_import_dialog = None;
    if tab.dxf_dialog.take().is_some() {
        DxfDialog::finish(&mut tab.state);
    }
    if tab.svg_dialog.take().is_some() {
        SvgDialog::finish(&mut tab.state);
    }
    if tab.canvas_dialog.take().is_some() {
        CanvasDialog::finish(&mut tab.state);
    }
    true
}

/// Schließt das Fenster Projekte samt den Fenstern seiner Aktionen (sonst blieben sie unsichtbar
/// offen und sperrten Rückgängig).
fn close_projects(projects: &mut ProjectsWindow) {
    projects.ui.close_dialogs();
    if projects.is_open() {
        projects.close();
    }
}

/// P10: schließt die Dateifenster des aktiven Tabs (nicht ein schreibendes Export-Fenster; dann
/// bleibt Projekte zu) und Einstellungen; öffnet Projekte (der Stand wird neu gelesen).
pub fn open_projects(
    ws: &mut Workspace,
    projects: &mut ProjectsWindow,
    settings: &mut SettingsWindow,
) {
    if !close_file_windows(ws) {
        return;
    }
    settings.close();
    projects.open();
}

/// P10: wie [`open_projects`] für die Einstellungen; Projekte schließt dabei. Mit
/// `return_to_projects` (Knopf „Projektverzeichnis …“) öffnet das Schließen der Einstellungen
/// wieder Projekte. Bei offener Rückfrage öffnen die Einstellungen nicht: deren Pfade (etwa
/// „Dokument gesperrt“) gehören zum aktuellen Projektverzeichnis.
pub fn open_settings(
    ws: &mut Workspace,
    projects: &mut ProjectsWindow,
    settings: &mut SettingsWindow,
    return_to_projects: bool,
) {
    if ws.prompt.is_some() || !close_file_windows(ws) {
        return;
    }
    close_projects(projects);
    settings.open(return_to_projects);
}

/// Öffnet die Übersicht „Tastenkürzel“ (Menü Ansicht und Taste S) mit aktivem Suchfeld. Sie
/// steht für sich wie Projekte und Einstellungen (P10): diese und die Dateifenster des aktiven
/// Tabs schließen dabei (ein schreibendes Exportfenster bleibt, dann öffnet sie nicht,
/// [`export_busy()`]). Bei offener Rückfrage öffnet sie nicht (wie die Einstellungen).
pub fn open_overview(
    ws: &mut Workspace,
    projects: &mut ProjectsWindow,
    settings: &mut SettingsWindow,
    overview: &mut OverviewState,
) {
    if ws.prompt.is_some() || !close_file_windows(ws) {
        return;
    }
    close_projects(projects);
    settings.close();
    overview.open_focused();
}

/// Die Übersicht „Tastenkürzel“ schließt, sobald Projekte, Einstellungen oder ein Dateifenster
/// des aktiven Tabs offen ist (das zuletzt geöffnete Fenster gewinnt; die Übersicht öffnet sie
/// selbst zu, [`open_overview`]).
pub fn enforce_overview_rules(
    ws: &Workspace,
    projects: &ProjectsWindow,
    settings: &SettingsWindow,
    overview: &mut OverviewState,
) {
    if overview.open && (file_window_open(ws) || projects.is_open() || settings.is_open()) {
        overview.close();
    }
}

/// Öffnet das Fenster „Rückmeldung“ (Menü Hilfe und Strg+Umschalt+R) mit den Angaben
/// `ctx_info` (Schnappschuss beim Öffnen, [`FeedbackDialog::open_fresh`]). Es steht für sich wie
/// die Übersicht „Tastenkürzel“: Projekte, Einstellungen, die Übersicht, „Über“ und die
/// Dateifenster des aktiven Tabs schließen dabei (ein schreibendes Exportfenster bleibt, dann
/// öffnet es nicht, [`export_busy()`]). Bei offener Rückfrage öffnet es nicht. Ist es schon offen,
/// bleibt es, wie es ist (der getippte Text geht nicht verloren).
pub fn open_feedback(
    ws: &mut Workspace,
    projects: &mut ProjectsWindow,
    settings: &mut SettingsWindow,
    overview: &mut OverviewState,
    feedback: &mut FeedbackDialog,
    ctx_info: FeedbackContext,
) {
    if ws.prompt.is_some() || feedback.open || !close_file_windows(ws) {
        return;
    }
    close_projects(projects);
    settings.close();
    overview.close();
    ws.about_open = false;
    feedback.open_fresh(ctx_info);
}

/// Das Fenster „Rückmeldung“ schließt, sobald Projekte, Einstellungen, die Übersicht
/// „Tastenkürzel“, „Über“ oder ein Dateifenster des aktiven Tabs offen ist (das zuletzt
/// geöffnete Fenster gewinnt; die Rückmeldung schließt sie selbst zu, [`open_feedback`]).
pub fn enforce_feedback_rules(
    ws: &Workspace,
    projects: &ProjectsWindow,
    settings: &SettingsWindow,
    overview: &OverviewState,
    feedback: &mut FeedbackDialog,
) {
    if feedback.open
        && (file_window_open(ws)
            || projects.is_open()
            || settings.is_open()
            || overview.open
            || ws.about_open)
    {
        feedback.close();
    }
}

/// Was die Meldung während eines Updates zeigt: während des gesperrten Neustarts (`locked`)
/// nichts (der Kasten über allem sagt es), sonst den Stand des Downloads; ein Fehler mit „Erneut
/// versuchen“, wenn das helfen kann (`retry`).
fn install_view(locked: bool, state: &InstallState, retry: bool) -> InstallView<'_> {
    if locked {
        return InstallView::Restarting;
    }
    match state {
        InstallState::Idle => InstallView::Preparing,
        InstallState::Downloading { done, total } => InstallView::Downloading {
            done: *done,
            total: *total,
        },
        InstallState::ReadyToRestart => InstallView::Waiting,
        InstallState::Failed(reason) => InstallView::Failed { reason, retry },
    }
}

/// Öffnet die Release-Seite von `update` im Browser (über egui, das `webbrowser` benutzt).
fn open_release_page(ctx: &egui::Context, update: &Update) {
    ctx.open_url(egui::OpenUrl::new_tab(update_install::release_page(
        &update.latest.tag,
    )));
}

/// Öffnet die Meldung „Neue Version verfügbar“ für `update` (Klick auf den Hinweis in der
/// Statuszeile). Sie steht für sich wie die Übersicht der Tastenkürzel: Projekte, Einstellungen,
/// die Übersicht und die Dateifenster des aktiven Tabs schließen dabei (ein schreibendes
/// Exportfenster bleibt, dann öffnet sie nicht, [`export_busy()`]). Bei offener Rückfrage öffnet
/// sie nicht.
pub fn open_update_notice(
    ws: &mut Workspace,
    projects: &mut ProjectsWindow,
    settings: &mut SettingsWindow,
    overview: &mut OverviewState,
    notice: &mut UpdateDialog,
    update: &Update,
) {
    if ws.prompt.is_some() || !close_file_windows(ws) {
        return;
    }
    close_projects(projects);
    settings.close();
    overview.close();
    notice.open_with(update.clone());
}

/// Die Meldung „Neue Version verfügbar“ tritt zurück, sobald eine Rückfrage, Projekte,
/// Einstellungen, die Übersicht der Tastenkürzel oder ein Dateifenster des aktiven Tabs offen ist
/// (das zuletzt geöffnete Fenster gewinnt; die Meldung öffnet nur, wenn nichts davon offen ist,
/// oder schließt es selbst, [`open_update_notice`]). Das ist kein „Später“: Sie erscheint wieder,
/// sobald all das zu ist.
pub fn enforce_update_rules(
    ws: &Workspace,
    projects: &ProjectsWindow,
    settings: &SettingsWindow,
    overview: &OverviewState,
    feedback: &FeedbackDialog,
    notice: &mut UpdateDialog,
) {
    if notice.open
        && (ws.prompt.is_some()
            || file_window_open(ws)
            || projects.is_open()
            || settings.is_open()
            || overview.open
            || feedback.open)
    {
        notice.close();
    }
}

/// P10: Ist ein Dateifenster des aktiven Tabs offen (neu geöffnet oder nach einem Tabwechsel),
/// schließen Projekte und Einstellungen (die Dateifenster haben Vorrang, ohne Rückweg).
pub fn enforce_window_rules(
    ws: &Workspace,
    projects: &mut ProjectsWindow,
    settings: &mut SettingsWindow,
) {
    if file_window_open(ws) {
        close_projects(projects);
        settings.close();
    }
}

/// Die Fenster Projekte und Einstellungen; nach [`show_file_dialogs`], vor den Rückfragen. Erst
/// die Regeln ([`enforce_window_rules`]), dann Projekte (liest vor dem Zeichnen den Stand;
/// „Projektverzeichnis …“ führt mit Rückweg zu den Einstellungen), dann die Einstellungen mit den
/// Schnellzugriffen des Arbeitsbereichs (geänderte Favoriten werden gespeichert; Schließen mit
/// Rückweg öffnet wieder Projekte).
#[doc(hidden)]
pub fn show_windows(
    ctx: &egui::Context,
    ws: &mut Workspace,
    projects: &mut ProjectsWindow,
    settings: &mut SettingsWindow,
) {
    enforce_window_rules(ws, projects, settings);
    match projects.show(ctx, ws) {
        ProjectsEvent::OpenSettings => open_settings(ws, projects, settings, true),
        ProjectsEvent::None | ProjectsEvent::Closed => {}
    }
    if let SettingsEvent::Closed {
        return_to_projects: true,
    } = settings.show_in(ctx, ws)
    {
        open_projects(ws, projects, settings);
    }
}

/// Datei → Netz importieren …: öffnet das Fenster im zuletzt benutzten Ordner; eine offene
/// Skizze wird vorher beendet. Nicht in schreibgeschützten Ansichten.
pub(crate) fn open_import(ws: &mut Workspace) {
    let dir = ws.exchange_dir.clone().unwrap_or_else(default_dir);
    let tab = ws.active_tab_mut();
    if tab.read_only || !tab.start_insert() || tab.state.try_close_sketch().is_err() {
        return;
    }
    tab.state.cancel_pending_pick();
    // Die beiden Import-Fenster schließen einander aus (sie lägen sonst übereinander).
    tab.step_import_dialog = None;
    tab.import_dialog = Some(ImportDialog::new(dir));
}

/// Datei → STEP importieren …: wie [`open_import`]. Die offene Skizze wird schon hier beendet
/// (nicht erst beim Import), damit Rückgängig des Imports nur die Körper zurücknimmt.
pub(crate) fn open_step_import(ws: &mut Workspace) {
    let dir = ws.exchange_dir.clone().unwrap_or_else(default_dir);
    let tab = ws.active_tab_mut();
    if tab.read_only || !tab.start_insert() || tab.state.try_close_sketch().is_err() {
        return;
    }
    tab.state.cancel_pending_pick();
    tab.import_dialog = None;
    tab.step_import_dialog = Some(StepImportDialog::new(dir));
}

/// Einfügen → DXF einfügen … (auch über sein Kürzel): öffnet das Fenster im zuletzt benutzten
/// Ordner. Eine offene Skizze bleibt offen, dann wird in sie eingefügt. Nur ein Fenster wählt in
/// der Ansicht: ein Ebenen-Fenster, „Verrunden“ und der Wahlmodus „Skizzenebene neu festlegen“
/// schließen. Nicht in schreibgeschützten Ansichten.
pub(crate) fn open_insert_dxf(ws: &mut Workspace) {
    let dir = ws.exchange_dir.clone().unwrap_or_else(default_dir);
    let tab = ws.active_tab_mut();
    // Schon offen (etwa die Taste noch einmal): das Fenster bleibt, wie es ist.
    if tab.read_only || tab.dxf_dialog.is_some() {
        return;
    }
    // Die bearbeitete Skizze bleibt offen: In sie wird eingefügt, kein neuer Schritt entsteht.
    if tab.state.open_sketch_id().is_none() && !tab.start_insert() {
        return;
    }
    // Wie beim Ebenen-Fenster: andere Befehlsfenster schließen.
    tab.feature_dialog = None;
    tab.dialog = None;
    tab.close_construct_dialog();
    tab.close_blend_dialog();
    tab.state.cancel_pending_pick();
    tab.import_dialog = None;
    tab.step_import_dialog = None;
    if tab.svg_dialog.take().is_some() {
        SvgDialog::finish(&mut tab.state);
    }
    if tab.canvas_dialog.take().is_some() {
        CanvasDialog::finish(&mut tab.state);
    }
    tab.dxf_dialog = Some(DxfDialog::new(dir, &tab.state));
}

/// Öffnet das Fenster „SVG einfügen“ (Menü „Einfügen“, Taste), wie „DXF einfügen“: Eine offene
/// Skizze bleibt offen, dann wird in sie eingefügt; andere Befehlsfenster, die in der Ansicht
/// wählen, schließen. Nicht in schreibgeschützten Ansichten.
pub(crate) fn open_insert_svg(ws: &mut Workspace) {
    let dir = ws.exchange_dir.clone().unwrap_or_else(default_dir);
    let tab = ws.active_tab_mut();
    if tab.read_only || tab.svg_dialog.is_some() {
        return;
    }
    // Wie bei „DXF einfügen“.
    if tab.state.open_sketch_id().is_none() && !tab.start_insert() {
        return;
    }
    tab.feature_dialog = None;
    tab.dialog = None;
    tab.close_construct_dialog();
    tab.close_blend_dialog();
    tab.state.cancel_pending_pick();
    tab.import_dialog = None;
    tab.step_import_dialog = None;
    if tab.dxf_dialog.take().is_some() {
        DxfDialog::finish(&mut tab.state);
    }
    if tab.canvas_dialog.take().is_some() {
        CanvasDialog::finish(&mut tab.state);
    }
    tab.svg_dialog = Some(SvgDialog::new(dir, &tab.state));
}

/// Öffnet das Fenster „Leinwand“ (Menü „Einfügen“, Taste). Gesperrt, solange eine Skizze offen
/// ist (Meldung „Erst die Skizze fertig stellen“); andere Befehlsfenster, die in der Ansicht wählen,
/// schließen. Nicht in schreibgeschützten Ansichten.
pub(crate) fn open_insert_canvas(ws: &mut Workspace) {
    let dir = ws.exchange_dir.clone().unwrap_or_else(default_dir);
    let tab = ws.active_tab_mut();
    if tab.read_only || tab.canvas_dialog.as_ref().is_some_and(|d| d.edit.is_none()) {
        return;
    }
    if let Some(why) = tab.state.canvas_lock() {
        tab.state.message = Some(why);
        return;
    }
    if !tab.start_insert() {
        return;
    }
    tab.feature_dialog = None;
    tab.dialog = None;
    tab.close_construct_dialog();
    tab.close_blend_dialog();
    tab.state.cancel_pending_pick();
    tab.import_dialog = None;
    tab.step_import_dialog = None;
    if tab.dxf_dialog.take().is_some() {
        DxfDialog::finish(&mut tab.state);
    }
    if tab.svg_dialog.take().is_some() {
        SvgDialog::finish(&mut tab.state);
    }
    if tab.canvas_dialog.take().is_some() {
        CanvasDialog::finish(&mut tab.state);
    }
    tab.canvas_dialog = Some(CanvasDialog::new(dir, &tab.state));
}

/// Menü „Einfügen“ (Skizzen 9): „DXF einfügen …“, „SVG einfügen …“ und „Leinwand …“, je mit der
/// Taste aus der Belegung. „Leinwand …“ ist gesperrt, solange eine Skizze offen ist (Hinweis
/// „Erst die Skizze fertig stellen“).
#[doc(hidden)]
pub fn insert_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    let hint = |ws: &Workspace, a| keymap::shortcut_hint(&ws.keymap, a);
    let (dxf_keys, svg_keys, canvas_keys) = (
        hint(ws, Action::InsertDxf),
        hint(ws, Action::InsertSvg),
        hint(ws, Action::InsertCanvas),
    );
    for (action, label, keys) in [
        (Action::InsertDxf, tr!("menu-insert-dxf"), dxf_keys),
        (Action::InsertSvg, tr!("menu-insert-svg"), svg_keys),
        (Action::InsertCanvas, tr!("menu-insert-canvas"), canvas_keys),
    ] {
        let available = crate::command_catalog::availability(ws, action);
        if shortcut_button(ui, available.is_ok(), Icon::Import, &label, keys)
            .on_disabled_hover_text(available.err().unwrap_or_default())
            .clicked()
        {
            commands::run_action_from(ws, action, commands::Origin::Menu);
            ui.close();
        }
    }
    // Befehle der Plug-ins an `menu.insert`, gesperrt wie die Plug-in-Befehle überhaupt.
    let locked = crate::plugin_places::lock(ws);
    if let Some((plugin, command)) =
        crate::plugin_places::menu_entries(ui, ws, CommandPlace::MenuInsert, locked.as_deref())
    {
        crate::plugin_places::run(ws, &plugin, &command);
    }
}

/// Untermenü „Auswahlwerkzeuge“ (TP 8 E3, Spec §7): die Einträge aus
/// [`crate::select_tools::MENU`], gesperrt nach dem Katalog mit Grund als Hinweis.
fn select_tools_entries(ui: &mut egui::Ui, ws: &mut Workspace) {
    for &action in crate::select_tools::MENU {
        let keys = keymap::shortcut_hint(&ws.keymap, action);
        let available = crate::command_catalog::availability(ws, action);
        if shortcut_button(
            ui,
            available.is_ok(),
            Icon::ToolSelect,
            &action.label(),
            keys,
        )
        .on_disabled_hover_text(available.err().unwrap_or_default())
        .clicked()
        {
            commands::run_action_from(ws, action, commands::Origin::Menu);
            ui.close();
        }
    }
}

/// Menü „Auswählen“ (TP 8, Spec §5.4) wie in Fusion: die drei Werkzeuge der Ziehauswahl mit
/// Häkchen am aktiven, Untermenü „Auswahlwerkzeuge“ (Spec §7), Untermenü „Auswahlpriorität“ (Körper, Fläche, Kante; Häkchen an der
/// aktiven, erneut gewählt hebt sie auf) und Untermenü „Auswahlfilter“ (oben „Durch alles
/// wählen“ und „Alles auswählen“, dann je Art ein Häkchen). Alles gilt für alle Tabs und wird
/// nicht gespeichert.
#[doc(hidden)]
pub fn select_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    use crate::select_filter::{Priority, SelectTool};
    let tools = ws.active_tab().state.tools.clone();
    let hint = |ws: &Workspace, a| keymap::shortcut_hint(&ws.keymap, a);
    for (tool, action) in [
        (SelectTool::Window, Action::SelectWindow),
        (SelectTool::Freehand, Action::SelectFreehand),
        (SelectTool::Paint, Action::SelectPaint),
    ] {
        if check_entry(ui, tools.tool == tool, &action.label(), hint(ws, action)) {
            commands::run_action(ws, action);
            ui.close();
        }
    }
    ui.menu_button(tr!("menu-select-tools"), |ui| select_tools_entries(ui, ws));
    ui.separator();
    ui.menu_button(tr!("menu-select-priority"), |ui| {
        for (priority, action) in [
            (Priority::Body, Action::SelectPriorityBody),
            (Priority::Face, Action::SelectPriorityFace),
            (Priority::Edge, Action::SelectPriorityEdge),
        ] {
            let on = tools.priority == Some(priority);
            if check_entry(ui, on, &action.label(), hint(ws, action)) {
                commands::run_action(ws, action);
                ui.close();
            }
        }
    });
    ui.menu_button(tr!("menu-select-filters"), |ui| {
        select_filter_entries(ui, ws)
    });
}

/// Einträge des Untermenüs „Auswahlfilter“. Ein geänderter Filter hebt eine aktive Priorität auf
/// (der Nutzer stellt den Filter selbst ein); „Durch alles wählen“ ist keine Art und lässt sie.
fn select_filter_entries(ui: &mut egui::Ui, ws: &mut Workspace) {
    use crate::select_filter::SelectFilter;
    let tools = ws.active_tab().state.tools.clone();
    let through_keys = keymap::shortcut_hint(&ws.keymap, Action::SelectThrough);
    if check_entry(
        ui,
        tools.filter.through,
        &Action::SelectThrough.label(),
        through_keys,
    ) {
        commands::run_action(ws, Action::SelectThrough);
    }
    // „Alles auswählen“: alle Arten an (wie in Fusion ein Befehl, kein Schalter).
    if entry(ui, true, egui::Button::new(tr!("select-filter-all"))).clicked() {
        let mut next = tools.clone();
        next.set_priority(None);
        next.filter.all_on();
        ws.active_tab_mut().state.set_tools(next);
    }
    ui.separator();
    type Field = fn(&mut SelectFilter) -> &mut bool;
    let rows: [(String, Field); 9] = [
        (tr!("select-filter-bodies"), |f| &mut f.bodies),
        (tr!("select-filter-body-edges"), |f| &mut f.body_edges),
        (tr!("select-filter-body-faces"), |f| &mut f.body_faces),
        (tr!("select-filter-body-vertices"), |f| &mut f.body_vertices),
        (tr!("select-filter-canvas"), |f| &mut f.canvas),
        (tr!("select-filter-mesh-bodies"), |f| &mut f.mesh_bodies),
        (tr!("select-filter-sketch-curves"), |f| &mut f.sketch_curves),
        (tr!("select-filter-sketch-points"), |f| &mut f.sketch_points),
        (tr!("select-filter-construction"), |f| &mut f.construction),
    ];
    for (label, field) in rows {
        let mut filter = tools.filter;
        let on = *field(&mut filter);
        if check_entry(ui, on, &label, String::new()) {
            let mut next = tools.clone();
            *field(&mut next.filter) = !on;
            next.priority = None;
            next.saved = None;
            ws.active_tab_mut().state.set_tools(next);
        }
    }
}

/// Menüeintrag mit Häkchen und rechts der Taste `keys` (leer: keine); `true`, wenn angeklickt.
pub(crate) fn check_entry(ui: &mut egui::Ui, checked: bool, label: &str, keys: String) -> bool {
    ui.horizontal(|ui| {
        let mut on = checked;
        let clicked = ui.checkbox(&mut on, label).clicked();
        if !keys.is_empty() {
            ui.add_space(16.0);
            ui.label(egui::RichText::new(keys).font(theme::kbd_font()).weak());
        }
        clicked
    })
    .inner
}

/// Menüeintrag (gesperrt, wenn nicht `enabled`) mit sichtbarem Tastaturfokus: die Einträge haben
/// keinen Rand, der Fokus zeigt sich als 2-px-Ring in Akzentfarbe.
fn entry(ui: &mut egui::Ui, enabled: bool, widget: impl egui::Widget) -> egui::Response {
    theme::entry(ui, enabled, widget)
}

/// Menüeintrag: Symbol, Beschriftung und rechtsbündig die Taste `keys` (der Tastentext aus
/// [`keymap::shortcut_hint`], `kbd`-Schrift, schwach), jedes ein eigener Text; die Beschriftung
/// wird nicht mit Leerzeichen aufgefüllt. Ohne Taste (leerer Text) steht rechts nichts.
fn shortcut_button(
    ui: &mut egui::Ui,
    enabled: bool,
    icon: Icon,
    label: &str,
    keys: String,
) -> egui::Response {
    let mut button = icons::button(icon, label);
    if !keys.is_empty() {
        button = button.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    entry(ui, enabled, button)
}

/// Menü „Datei“. „Projekte …“ und „Einstellungen …“ öffnen Fenster der App: sie kommen als
/// [`MenuRequest`] zurück, der Aufrufer öffnet sie ([`open_projects`], [`open_settings`]).
#[doc(hidden)]
pub fn file_menu(ui: &mut egui::Ui, ws: &mut Workspace) -> MenuRequest {
    let read_only = ws.active_tab().read_only;
    let mut request = MenuRequest::None;
    let hint = |ws: &Workspace, a| keymap::shortcut_hint(&ws.keymap, a);
    let (new_keys, projects_keys, save_keys, export_keys, close_keys) = (
        hint(ws, Action::New),
        hint(ws, Action::Projects),
        hint(ws, Action::Save),
        hint(ws, Action::Export),
        hint(ws, Action::Close),
    );
    if shortcut_button(ui, true, Icon::New, &tr!("menu-file-new"), new_keys).clicked() {
        commands::run_action(ws, Action::New);
        ui.close();
    }
    if shortcut_button(ui, true, Icon::Projects, &projects_entry(), projects_keys).clicked() {
        request = MenuRequest::Projects;
        ui.close();
    }
    ui.separator();
    if shortcut_button(
        ui,
        crate::command_catalog::availability(ws, Action::Save).is_ok(),
        Icon::Save,
        &tr!("common-save"),
        save_keys,
    )
    .clicked()
    {
        commands::run_action(ws, Action::Save);
        ui.close();
    }
    if entry(
        ui,
        !read_only,
        icons::button(Icon::SaveAs, tr!("menu-file-save-as")),
    )
    .clicked()
    {
        commands::timed("Save as", || begin_save(ws, true));
        ui.close();
    }
    ui.separator();
    let export = crate::command_catalog::availability(ws, Action::Export);
    if shortcut_button(
        ui,
        export.is_ok(),
        Icon::Export,
        &tr!("menu-file-export"),
        export_keys,
    )
    .on_disabled_hover_text(export.err().unwrap_or_default())
    .clicked()
    {
        commands::run_action(ws, Action::Export);
        ui.close();
    }
    let import = crate::command_catalog::availability(ws, Action::ImportMesh);
    if entry(
        ui,
        import.is_ok(),
        icons::button(Icon::Import, tr!("menu-file-import-mesh")),
    )
    .on_disabled_hover_text(import.err().unwrap_or_default())
    .clicked()
    {
        commands::run_action_from(ws, Action::ImportMesh, commands::Origin::Menu);
        ui.close();
    }
    let import = crate::command_catalog::availability(ws, Action::ImportStep);
    if entry(
        ui,
        import.is_ok(),
        icons::button(Icon::Import, step_import_dialog::menu_label()),
    )
    .on_disabled_hover_text(import.err().unwrap_or_default())
    .clicked()
    {
        commands::run_action_from(ws, Action::ImportStep, commands::Origin::Menu);
        ui.close();
    }
    ui.separator();
    if shortcut_button(ui, true, Icon::Close, &tr!("menu-file-close"), close_keys).clicked() {
        commands::run_action(ws, Action::Close);
        ui.close();
    }
    // Plug-ins: „Verwalten …“ und die Befehle der laufenden Plug-ins (crate::plugins).
    icons::submenu(ui, tr!("menu-file-addins"), |ui| {
        let manage = ws.prompt.is_none();
        // Ein Befehl liest den aktiven Tab; sein `commit` wird gleich danach ein Schritt.
        crate::plugin_document::publish(ws);
        let locked = crate::plugin_places::lock(ws);
        let (r, choice) = ws.plugins.addins_menu(ui, manage, locked.as_deref());
        if let Some((plugin, command, workspace)) = choice {
            let ctx = planora_plugin_host::runtime::CommandContext {
                workspace,
                target: None,
            };
            crate::plugin_document::run_command_in(ws, &plugin, &command, ctx);
        }
        if r != MenuRequest::None {
            request = r;
        }
    });
    if entry(
        ui,
        ws.prompt.is_none(),
        icons::button(Icon::Settings, settings_entry()),
    )
    .on_disabled_hover_text(tr!("menu-answer-prompt-first"))
    .clicked()
    {
        request = MenuRequest::Settings;
        ui.close();
    }
    if entry(ui, true, icons::button(Icon::Quit, tr!("menu-file-quit"))).clicked() {
        // Ist Beenden freigegeben, schickt `handle_close_request` im nächsten Bild `Close`.
        commands::timed("Quit", || ws.request_quit());
        ui.close();
    }
    request
}

/// Menü „Hilfe“: „Rückmeldung …“ mit der Taste aus der Belegung (kommt als
/// [`MenuRequest::Feedback`] zurück, der Aufrufer öffnet das Fenster, [`open_feedback`]),
/// „Häufige Probleme“ (öffnet die Seite im Browser) und „Über PlanoraCAD“.
#[doc(hidden)]
pub fn help_menu(ui: &mut egui::Ui, ws: &mut Workspace) -> MenuRequest {
    let mut request = MenuRequest::None;
    let keys = keymap::shortcut_hint(&ws.keymap, Action::FeedbackOpen);
    if shortcut_button(ui, true, Icon::Feedback, &feedback_entry(), keys).clicked() {
        request = MenuRequest::Feedback;
        ui.close();
    }
    if entry(ui, true, icons::button(Icon::Help, faq_entry())).clicked() {
        ui.ctx()
            .open_url(egui::OpenUrl::new_tab(crate::feedback::faq_url()));
        ui.close();
    }
    ui.separator();
    if entry(ui, true, icons::button(Icon::About, about_dialog::title())).clicked() {
        commands::timed("About PlanoraCAD", || ws.about_open = true);
        ui.close();
    }
    request
}

/// Menüleiste im oberen Feld; „Ansicht“ blendet Versionen über den [`ShellState`] ein und aus.
/// Liefert den Wunsch aus „Datei“ ([`file_menu`]), „Ansicht“ und „Hilfe“ ([`help_menu`]).
#[doc(hidden)]
pub fn menu_bar(ui: &mut egui::Ui, ws: &mut Workspace, shell: &mut ShellState) -> MenuRequest {
    menu_bar_measured(ui, ws, shell).0
}

/// Platz für Abstand und Rahmen eines Menüs unter der Leiste (Punkte).
const MENU_FRAME: f32 = 28.0;

/// Rollt zu dem Eintrag dieses Menüs, den die Tastatur gerade erreicht hat.
fn scroll_to_new_focus(ui: &egui::Ui) {
    let Some(id) = ui.memory(|m| m.focused()) else {
        return;
    };
    if let Some(r) = ui.ctx().read_response(id)
        && r.gained_focus()
        && r.layer_id == ui.layer_id()
    {
        ui.scroll_to_rect(r.rect, None);
    }
}

/// Wie [`menu_bar`], dazu die Breite, die die Menüknöpfe selbst brauchen (die Leiste füllt sonst
/// die ganze verfügbare Breite).
pub(crate) fn menu_bar_measured(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    shell: &mut ShellState,
) -> (MenuRequest, f32) {
    let read_only = ws.active_tab().read_only;
    let mut request = MenuRequest::None;
    let mut width = 0.0;
    egui::MenuBar::new()
        .config(egui::containers::menu::MenuConfig::new().style(theme::menu_style))
        .ui(ui, |ui| {
            let start = ui.cursor().left();
            ui.menu_button(tr!("menu-file"), |ui| request = file_menu(ui, ws));
            ui.add_enabled_ui(!read_only, |ui| {
                ui.menu_button(tr!("menu-create"), |ui| create_menu(ui, ws));
            });
            ui.add_enabled_ui(!read_only, |ui| {
                ui.menu_button(tr!("menu-insert"), |ui| insert_menu(ui, ws));
            });
            // „Auswählen“ ändert nichts am Dokument: auch in alten Versionen bedienbar (TP 8).
            ui.menu_button(tr!("menu-select"), |ui| select_menu(ui, ws));
            // Zeichnungen lassen sich auch in alten Versionen öffnen, aber nicht anlegen.
            ui.menu_button(tr!("menu-drawing"), |ui| {
                let tab = ws.active_tab_mut();
                drawing_menu(ui, &mut tab.state, &mut tab.drawing_dialog, read_only);
            });
            // Bearbeiten ist auch in alten Versionen offen, aber nur „Physisches Material …“
            // (zum Ansehen) ist dort bedienbar.
            // Das längste Menü: In niedrigen Fenstern rollt es unter der Leiste, statt nach oben
            // unter den Zeiger zu rücken.
            let bar = ui.max_rect().bottom();
            ui.menu_button(tr!("menu-edit"), |ui| {
                let room = ui.ctx().content_rect().bottom() - bar - MENU_FRAME;
                // Ein Menü kennt beim ersten Bild seine Höhe noch nicht; ohne die Mindesthöhe
                // bliebe es bei wenigen Zeilen.
                let area = egui::ScrollArea::vertical()
                    .max_height(room)
                    .min_scrolled_height(room);
                theme::scroll_area(ui, area, |ui| {
                    edit_menu_with(ui, ws, read_only);
                    scroll_to_new_focus(ui);
                });
            });
            ui.add_enabled_ui(!read_only, |ui| {
                ui.menu_button(tr!("menu-construct"), |ui| construct_menu(ui, ws));
            });
            // „Prüfen“ ändert nichts: auch in alten Versionen bedienbar.
            ui.menu_button(tr!("menu-inspect"), |ui| inspect_menu(ui, ws));
            ui.menu_button(tr!("menu-view"), |ui| {
                if view_menu(ui, ws, shell) {
                    request = MenuRequest::Shortcuts;
                }
            });
            ui.menu_button(help_menu_title(), |ui| {
                let r = help_menu(ui, ws);
                if r != MenuRequest::None {
                    request = r;
                }
            });
            // Der Zeiger steht hinter dem letzten Knopf und einem Abstand.
            width = ui.cursor().left() - start - ui.spacing().item_spacing.x;
        });
    (request, width)
}

/// „Ansicht“: Versionen im rechten Feld (die Projekte stehen im Fenster „Projekte“).
fn shell_toggles(ui: &mut egui::Ui, shell: &mut ShellState) {
    let mut versions = shell.versions_visible;
    if ui
        .checkbox(
            &mut versions,
            (icons::atom(Icon::PanelVersions), tr!("menu-view-versions")),
        )
        .changed()
    {
        shell.set_versions_visible(versions);
    }
}

/// Körper, die sich über „Erzeugen“ (Menü und Befehlsfeld) anlegen lassen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateKind {
    Box,
    Cylinder,
    Sphere,
    Cone,
    Extrusion,
    Revolution,
    Hole,
    Thread,
}

impl CreateKind {
    pub const ALL: [CreateKind; 8] = [
        CreateKind::Box,
        CreateKind::Cylinder,
        CreateKind::Sphere,
        CreateKind::Cone,
        CreateKind::Extrusion,
        CreateKind::Revolution,
        CreateKind::Hole,
        CreateKind::Thread,
    ];

    /// Beschriftung im Menü (und Hinweistext im Befehlsfeld).
    pub fn label(self) -> String {
        match self {
            CreateKind::Box => tr!("menu-create-box"),
            CreateKind::Cylinder => tr!("menu-create-cylinder"),
            CreateKind::Sphere => tr!("menu-create-sphere"),
            CreateKind::Cone => tr!("menu-create-cone"),
            CreateKind::Extrusion => tr!("menu-create-extrude"),
            CreateKind::Revolution => tr!("menu-create-revolve"),
            CreateKind::Hole => tr!("menu-create-hole"),
            CreateKind::Thread => tr!("menu-create-thread"),
        }
    }

    /// Fester englischer Name im ausführlichen Protokoll („Command Create box: 2 ms“).
    pub fn command_name(self) -> &'static str {
        match self {
            CreateKind::Box => "Create box",
            CreateKind::Cylinder => "Create cylinder",
            CreateKind::Sphere => "Create sphere",
            CreateKind::Cone => "Create cone",
            CreateKind::Extrusion => "Extrude sketch",
            CreateKind::Revolution => "Revolve sketch",
            CreateKind::Hole => "Hole",
            CreateKind::Thread => "Thread",
        }
    }

    /// Die Aktion der Tastenbelegung zu diesem Befehl (Befehlskatalog); Vorgabetasten
    /// haben nur Skizze extrudieren (E) und Bohrung (H).
    pub fn action(self) -> Option<Action> {
        Some(match self {
            CreateKind::Box => Action::CreateBox,
            CreateKind::Cylinder => Action::CreateCylinder,
            CreateKind::Sphere => Action::CreateSphere,
            CreateKind::Cone => Action::CreateCone,
            CreateKind::Extrusion => Action::ExtrudeSketch,
            CreateKind::Revolution => Action::RevolveSketch,
            CreateKind::Hole => Action::Hole,
            CreateKind::Thread => Action::Thread,
        })
    }

    /// Symbol (wie im Menü).
    pub fn icon(self) -> icons::IconSource {
        icons::body_icon(match self {
            CreateKind::Box => BodyKind::Box,
            CreateKind::Cylinder => BodyKind::Cylinder,
            CreateKind::Sphere => BodyKind::Sphere,
            CreateKind::Cone => BodyKind::Cone,
            CreateKind::Extrusion => BodyKind::Extrusion,
            CreateKind::Revolution => BodyKind::Revolution,
            // Bohrung und Gewinde sind keine Körperart: das Symbol ihres Features.
            CreateKind::Hole => return icons::IconSource::Feature(icons::FeatureIcon::Hole),
            CreateKind::Thread => return icons::IconSource::Feature(icons::FeatureIcon::Thread),
        })
    }
}

/// Die Skizze für „Extrudieren“ und „Drehen“: die gewählte, sonst die geöffnete, sonst die letzte.
fn sketch_target(state: &AppState) -> Option<planora_feature::FeatureId> {
    let sketches = state.sketch_features();
    state
        .selected_feature
        .or(state.open_sketch_id())
        .filter(|id| sketches.iter().any(|(s, _)| s == id))
        .or(sketches.last().map(|(id, _)| *id))
}

/// Gewählte ebene Körperfläche oder Skizzenkurve, die „Extrudieren“ als Profil nimmt (TP 5a,
/// wie Fusion): Feature (Körper bzw. Skizze) und die Wahl.
pub fn extrude_pick(state: &AppState) -> Option<(planora_feature::FeatureId, Pick)> {
    match state.primary_pick()? {
        Pick::Face(f) if !state.is_mesh(f.body) => {
            let b = state.bodies.get(f.body)?;
            planora_sketch::plane_of_face(&b.solid, f.face)?;
            Some((b.source.feature, Pick::Face(f)))
        }
        Pick::SketchCurve { sketch, curve } => Some((sketch, Pick::SketchCurve { sketch, curve })),
        _ => None,
    }
}

/// Grund, warum `kind` gerade nicht geht (Menü und Befehlsfeld); `None`: erlaubt.
/// Extrusion und Drehung brauchen eine Skizze; freistehende Grundkörper gehen immer.
pub fn create_blocked(ws: &Workspace, kind: CreateKind) -> Option<String> {
    let state = &ws.active_tab().state;
    match kind {
        // Eine gewählte ebene Fläche oder Skizzenkurve ist selbst das Profil (wie Fusion).
        CreateKind::Extrusion if extrude_pick(state).is_some() => None,
        // Beim Drehen ist nur eine ebene Körperfläche selbst das Profil (Skizzenkurven gehen
        // dort nicht).
        CreateKind::Revolution if matches!(extrude_pick(state), Some((_, Pick::Face(_)))) => None,
        CreateKind::Extrusion | CreateKind::Revolution => sketch_target(state)
            .is_none()
            .then(|| tr!("menu-create-need-sketch")),
        // Beide gehen nicht bei offener Skizze und nicht in der Zeichnung; das Gewinde braucht dazu
        // einen Körper.
        CreateKind::Hole | CreateKind::Thread => match keymap::dispatch::current_area(state) {
            keymap::Area::Sketch => Some(crate::state::sketch_open_lock()),
            keymap::Area::Drawing | keymap::Area::Canvas => Some(tr!("catalog-not-in-drawing")),
            _ if kind == CreateKind::Thread => state.face_edit_blocked(),
            _ => None,
        },
        _ => None,
    }
}

/// Öffnet den Erzeugen-Dialog zu `kind` im aktiven Tab. Körper entstehen außerhalb des
/// Skizzen-Modus: eine offene Skizze wird vorher beendet. Wird der Entwurf abgelehnt, bleibt die
/// Skizze offen und der Dialog entfällt.
pub fn do_create(ws: &mut Workspace, kind: CreateKind) {
    let tab = ws.active_tab_mut();
    // Eine offene Skizze endet weiter unten: „Extrudieren“ und „Drehen“ nehmen sie als Ziel.
    if tab.state.open_sketch_id().is_none() && !tab.start_insert() {
        return;
    }
    let dialog = match kind {
        CreateKind::Box => CreateDialog::Box {
            x: 40.0,
            y: 30.0,
            z: 20.0,
        },
        CreateKind::Cylinder => CreateDialog::Cylinder {
            radius: 15.0,
            height: 30.0,
        },
        CreateKind::Sphere => CreateDialog::Sphere { radius: 20.0 },
        CreateKind::Cone => CreateDialog::Cone {
            radius: 20.0,
            height: 40.0,
        },
        // Das Fenster öffnet [`dialog_for_request`] noch im selben Bild.
        CreateKind::Hole => return tab.state.request_hole_dialog(),
        CreateKind::Thread => return open_thread(ws),
        CreateKind::Extrusion | CreateKind::Revolution => {
            let picked = extrude_pick(&tab.state)
                .filter(|(_, p)| kind == CreateKind::Extrusion || matches!(p, Pick::Face(_)));
            let Some(i) = picked.map_or_else(|| sketch_target(&tab.state), |(sk, _)| Some(sk))
            else {
                tab.state.info = Some(tr!("menu-create-need-sketch"));
                return;
            };
            if tab.state.try_close_sketch().is_err() {
                return;
            }
            // Die Profilwahl wählt in der Ansicht: ein Wahlmodus endet. Ein anderes Fenster mit
            // Profilwahl (Bearbeiten einer Extrusion oder Drehung) schließt sich dabei, ebenso
            // „Verschieben/Kopieren“, „Ausrichten“, Konstruktion, BKS und „Verrunden“: ein
            // Befehl zur Zeit.
            tab.state.cancel_pending_pick();
            tab.close_construct_dialog();
            tab.close_blend_dialog();
            if tab
                .feature_dialog
                .as_ref()
                .is_some_and(FeatureDialog::picks_profiles)
                && let Some(d) = tab.feature_dialog.take()
            {
                d.close_from_outside(&mut tab.state);
            }
            // Ein noch offenes Anlege-Fenster mit Profilwahl wird ersetzt: vorher aufräumen
            // (Griffe, Vorschau, Wahlmodus).
            if tab.dialog.as_ref().is_some_and(CreateDialog::picks_in_view) {
                crate::extrude_dialog::ExtrudeForm::finish(&mut tab.state);
            }
            tab.dialog = Some(if kind == CreateKind::Revolution {
                if picked.is_none() && tab.state.selected_feature == Some(i) {
                    CreateDialog::revolve_whole_sketch(&tab.state, i)
                } else {
                    CreateDialog::revolve_with(&tab.state, i, picked.map(|(_, p)| p))
                }
            } else if picked.is_none() && tab.state.selected_feature == Some(i) {
                // Ganze Skizze gewählt (Browser, Zeitleiste): alle Profile (Spec §4.2, A3).
                CreateDialog::extrude_whole_sketch(&tab.state, i)
            } else {
                CreateDialog::extrude_with(&tab.state, i, picked.map(|(_, p)| p))
            });
            return;
        }
    };
    if tab.state.try_close_sketch().is_ok() {
        // Ein anderer Befehl beendet einen Wahlmodus („Skizze erstellen“, „Skizzenebene neu
        // festlegen“) ohne Rest.
        tab.state.cancel_pending_pick();
        tab.dialog = Some(dialog);
    }
}

/// Öffnet den Dialog „Kombinieren“ mit vorgewählter Operation (Menü und Chips).
pub fn open_boolean(ws: &mut Workspace, op: BoolOp) {
    let name = match op {
        BoolOp::Union => "Union",
        BoolOp::Difference => "Subtract",
        BoolOp::Intersection => "Intersect",
    };
    commands::timed(name, || open_boolean_inner(ws, op));
}

fn open_boolean_inner(ws: &mut Workspace, op: BoolOp) {
    use crate::combine_dialog::CombineForm;
    let tab = ws.active_tab_mut();
    if !tab.start_insert() {
        return;
    }
    // Am Ende des Verlaufs kann ein Körper weniger da sein als während der Bearbeitung.
    if let Some(why) = tab.state.boolean_blocked() {
        tab.state.message = Some(why);
        return;
    }
    open_face_window(ws, |s| {
        CreateDialog::Combine(Box::new(CombineForm::new_create(s, op)))
    });
}

/// Öffnet den Dialog Verrunden (`chamfer == false`) oder Fase.
pub fn open_blend(ws: &mut Workspace, chamfer: bool) {
    let tab = ws.active_tab_mut();
    if tab.start_insert() && tab.state.try_close_sketch().is_ok() {
        // Nur ein Fenster wählt in der Ansicht: ein offenes Ebenen-Fenster schließt, ebenso
        // der Wahlmodus „Skizzenebene neu festlegen“.
        tab.close_construct_dialog();
        tab.dxf_dialog = None;
        tab.svg_dialog = None;
        tab.canvas_dialog = None;
        tab.state.plane_pick = None;
        tab.state.insert_preview = None;
        tab.state.insert_grips = None;
        tab.state.canvas_preview = None;
        tab.state.cancel_pending_pick();
        close_view_forms(tab);
        tab.blend_dialog = Some(if chamfer {
            BlendDialog::chamfer()
        } else {
            BlendDialog::fillet()
        });
    }
}

/// Schließt „Extrudieren“, „Drehen“, „Bohrung“ und „Schale“ (Anlegen und Bearbeiten) samt Vorschau,
/// Griffen und Hervorhebung: Nur ein Befehl wählt in der Ansicht.
pub(crate) fn close_view_forms(tab: &mut crate::workspace::DocTab) {
    let editing = tab.feature_dialog.as_ref();
    if editing.is_some_and(FeatureDialog::picks_profiles)
        && let Some(d) = tab.feature_dialog.take()
    {
        d.close_from_outside(&mut tab.state);
    }
    let creating = tab.dialog.as_ref();
    if creating.is_some_and(CreateDialog::picks_in_view) {
        tab.dialog = None;
        crate::extrude_dialog::ExtrudeForm::finish(&mut tab.state);
    }
    tab.state.profile_pick = None;
}

/// Öffnet das Fenster „Schale“ (TP 13). Es wählt in der Ansicht: Andere Fenster und Wahlmodi, die
/// das tun, enden vorher ohne Rest.
pub fn open_shell(ws: &mut Workspace) {
    open_face_window(ws, |s| {
        CreateDialog::Shell(Box::new(crate::shell_dialog::ShellForm::new_create(s)))
    });
}

/// Öffnet das Fenster „Fläche versetzen“ (TP 13 Etappe 2).
pub fn open_offset_face(ws: &mut Workspace) {
    use crate::offset_face_dialog::OffsetFaceForm;
    open_face_window(ws, |s| {
        CreateDialog::OffsetFace(Box::new(OffsetFaceForm::new_create(s)))
    });
}

/// Öffnet das Fenster „Gewinde“ (TP 11 Etappe 2).
pub fn open_thread(ws: &mut Workspace) {
    use crate::thread_dialog::ThreadForm;
    open_face_window(ws, |s| {
        CreateDialog::Thread(Box::new(ThreadForm::new_create(s)))
    });
}

/// Öffnet „Fläche versetzen“ mit „Versatztyp“ (aus „Drücken/Ziehen“).
pub fn open_press_pull_faces(ws: &mut Workspace) {
    use crate::offset_face_dialog::OffsetFaceForm;
    open_face_window(ws, |s| {
        CreateDialog::OffsetFace(Box::new(OffsetFaceForm::new_press_pull(s)))
    });
}

/// Öffnet „Extrudieren“ mit dem Profil, das im Fenster „Drücken/Ziehen“ angeklickt wurde.
pub fn open_press_pull_profile(ws: &mut Workspace, p: crate::state::ProfileHover) {
    open_face_window(ws, |s| {
        crate::extrude_dialog::ExtrudeForm::finish(s);
        CreateDialog::extrude_profile(s, p)
    });
}

/// Öffnet das Fenster „Drücken/Ziehen“, das nach der Auswahl fragt.
pub fn open_press_pull_ask(ws: &mut Workspace) {
    open_face_window(ws, |_| CreateDialog::PressPull);
}

/// Öffnet das Fenster „Fläche ersetzen“ (TP 13 Etappe 2).
pub fn open_replace_face(ws: &mut Workspace) {
    use crate::replace_face_dialog::ReplaceFaceForm;
    open_face_window(ws, |s| {
        CreateDialog::ReplaceFace(Box::new(ReplaceFaceForm::new_create(s)))
    });
}

/// Öffnet eines der Fenster „Körper teilen“, „Fläche teilen“, „Silhouette geteilt“ (TP 13 Etappe
/// 3) und „Verjüngung“ (Etappe 4).
pub fn open_split(ws: &mut Workspace, action: Action) {
    use crate::silhouette_dialog::SilhouetteForm;
    use crate::split_body_dialog::SplitBodyForm;
    use crate::split_face_dialog::SplitFaceForm;
    use crate::taper_dialog::TaperForm;
    open_face_window(ws, |s| match action {
        Action::SplitBody => CreateDialog::SplitBody(Box::new(SplitBodyForm::new_create(s))),
        Action::SplitFace => CreateDialog::SplitFace(Box::new(SplitFaceForm::new_create(s))),
        Action::Taper => CreateDialog::Taper(Box::new(TaperForm::new_create(s))),
        _ => CreateDialog::Silhouette(Box::new(SilhouetteForm::new_create(s))),
    });
}

/// Öffnet das Fenster „Anordnung“ oder „Spiegeln“ (TP 12) mit den gewählten Körpern.
pub fn open_pattern(ws: &mut Workspace, action: Action) {
    use crate::mirror_dialog::MirrorForm;
    use crate::pattern_dialog::{PatternForm, PatternType};
    open_face_window(ws, |s| {
        let kind = match action {
            Action::PatternRect => PatternType::Rect,
            Action::PatternCircle => PatternType::Circle,
            Action::PatternPath => PatternType::Path,
            _ => return CreateDialog::Mirror(Box::new(MirrorForm::new_create(s))),
        };
        CreateDialog::Pattern(Box::new(PatternForm::new_create(s, kind)))
    });
}

fn open_face_window(ws: &mut Workspace, form: impl FnOnce(&mut AppState) -> CreateDialog) {
    let tab = ws.active_tab_mut();
    if !tab.start_insert() || tab.state.try_close_sketch().is_err() {
        return;
    }
    tab.close_construct_dialog();
    tab.close_blend_dialog();
    tab.dxf_dialog = None;
    tab.svg_dialog = None;
    tab.canvas_dialog = None;
    tab.state.insert_preview = None;
    tab.state.insert_grips = None;
    tab.state.canvas_preview = None;
    tab.state.cancel_pending_pick();
    close_view_forms(tab);
    tab.state.plane_pick = None;
    tab.dialog = Some(form(&mut tab.state));
}

/// Öffnet das Fenster „Konstruktionsgeometrie“ mit vorgewählter Methode (Menü „Konstruieren“,
/// Taste; TP 7). Eine offene Skizze wird vorher beendet; andere Fenster, die in der Ansicht
/// wählen, schließen, ein schon offenes Fenster „Konstruktionsgeometrie“ ebenso (ohne Rest).
pub fn open_construct(ws: &mut Workspace, method: ConstructMethod) {
    let tab = ws.active_tab_mut();
    if make_room_for_construct(tab) {
        tab.construct_dialog = Some(ConstructDialog::new(method));
    }
}

/// Öffnet das Fenster „Benutzerkoordinatensystem (BKS)“ zum Anlegen (TP 7 E3), wie
/// [`open_construct`].
pub fn open_ucs(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if make_room_for_construct(tab) {
        tab.ucs_dialog = Some(crate::ucs_dialog::UcsDialog::new());
    }
}

/// Öffnet das Fenster „Verschieben/Kopieren“ (TP 9) mit den gewählten Körpern, wie
/// [`open_construct`].
pub fn open_move(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if make_room_for_construct(tab) {
        tab.state.move_dialog = Some(MoveDialog::new(&tab.state));
    }
}

/// Öffnet das Fenster „Ausrichten“ (TP 9), wie [`open_construct`]. Eine einzelne gewählte Fläche,
/// Kante oder Ecke füllt „Von“.
pub fn open_align(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if make_room_for_construct(tab) {
        tab.state.align_dialog = Some(AlignDialog::new(&tab.state));
    }
}

/// Öffnet das Fenster „Maßstab“ (TP 9) mit den gewählten Körpern, wie [`open_construct`].
pub fn open_scale(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if make_room_for_construct(tab) {
        tab.state.scale_dialog = Some(ScaleDialog::new(&tab.state));
    }
}

/// Fügt die kopierten Körper ein (ein eigener, sofort fertiger Schritt) und öffnet
/// „Verschieben/Kopieren“ mit den Kopien (Messung O13).
pub fn paste_bodies(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if tab.state.body_clipboard.is_empty() || tab.state.paste_is_void() {
        return;
    }
    if !make_room_for_construct(tab) {
        return;
    }
    // Einen Fehler zeigt die Statuszeile (`message`).
    let Ok(copies) = tab.state.paste_bodies() else {
        return;
    };
    if !copies.is_empty() {
        tab.state.move_dialog = Some(MoveDialog::after_paste(&tab.state, copies));
    }
}

/// Beendet eine Bearbeitung ([`crate::workspace::DocTab::start_insert`]) und eine offene Skizze
/// und schließt die Fenster, die in der Ansicht wählen; `false`, wenn das nicht geht (dann bleibt
/// alles, wie es ist).
fn make_room_for_construct(tab: &mut crate::workspace::DocTab) -> bool {
    if !tab.start_insert() || tab.state.try_close_sketch().is_err() {
        return false;
    }
    close_view_forms(tab);
    tab.feature_dialog = None;
    tab.close_hole_dialog();
    tab.close_blend_dialog();
    tab.state.cancel_pending_pick();
    tab.close_insert_dialogs();
    tab.close_construct_dialog();
    true
}

/// Öffnet das Fenster „Messen“ (Menü „Prüfen“, Taste I). Eine offene Skizze bleibt offen
/// (Messen geht auch dort); andere Fenster und Wahlmodi schließen wie beim Öffnen eines
/// Ebenen-Fensters. In der Zeichnung ohne Wirkung; ein schon offenes Fenster bleibt, wie es ist.
pub fn open_measure(ws: &mut Workspace) {
    let cfg = ws.config.measure.clone();
    let tab = ws.active_tab_mut();
    if matches!(
        tab.state.drawing_ui.area,
        crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
    ) || tab.measure_dialog.is_some()
    {
        return;
    }
    tab.close_blend_dialog();
    tab.close_dialogs();
    tab.state.profile_pick = None;
    tab.measure_dialog = Some(crate::measure_dialog::MeasureDialog::open(
        &mut tab.state,
        &cfg,
    ));
}

/// Menü „Prüfen“ (10a): „Messen …“ mit seiner Taste; in der Zeichnung gesperrt. „Schwerpunkt“
/// (10b) ist zusätzlich in alten Versionen gesperrt.
#[doc(hidden)]
pub fn inspect_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    let drawing = matches!(
        ws.active_tab().state.drawing_ui.area,
        crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
    );
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::Measure);
    let source = icons::IconSource::Font(icons::Icon::Distance);
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-measure"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::Measure).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::Measure);
        ui.close();
    }
    // Querschnittanalyse (10c): ohne Standardtaste wie in Fusion, zwischen „Messen“ und
    // „Schwerpunkt“. Legt eine Analyse an, ist also in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::SectionAnalysis);
    let source = icons::IconSource::Font(icons::Icon::SectionTool);
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-section"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::SectionAnalysis).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::SectionAnalysis);
        ui.close();
    }
    // Interferenz (Kollision): ohne Standardtaste wie in Fusion, nach „Querschnittanalyse“. Rechnet
    // nur, ändert das Dokument nicht; gesperrt in der Zeichnung und in alten Versionen wie die
    // anderen Prüfbefehle mit Körperauswahl.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::Interference);
    let source = icons::IconSource::Font(icons::Icon::Distance);
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-interference"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::Interference).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::Interference);
        ui.close();
    }
    // Zebra-Analyse (10e): ohne Standardtaste wie in Fusion, nach „Interferenz“. Legt eine
    // Analyse an, ist also in der Zeichnung und in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::ZebraAnalysis);
    let source = crate::zebra_dialog::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-zebra"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::ZebraAnalysis).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::ZebraAnalysis);
        ui.close();
    }
    // Entformschräge (10g): ohne Standardtaste wie in Fusion, nach „Zebra-Analyse“; legt eine
    // Analyse an, ist also in der Zeichnung und in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::DraftAnalysis);
    let source = crate::draft_dialog::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-draft"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::DraftAnalysis).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::DraftAnalysis);
        ui.close();
    }
    // Krümmungskarte (10f): ohne Standardtaste wie in Fusion, nach „Entformschräge“; legt eine
    // Analyse an, ist also in der Zeichnung und in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::CurvatureMap);
    let source = crate::curvature_map_dialog::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-curvature"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::CurvatureMap).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::CurvatureMap);
        ui.close();
    }
    // Minimalradius (10f): ohne Standardtaste wie in Fusion, nach „Krümmungskarte“; legt eine
    // Analyse an, ist also in der Zeichnung und in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::MinimumRadius);
    let source = crate::min_radius_dialog::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-min-radius"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::MinimumRadius).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::MinimumRadius);
        ui.close();
    }
    // Isokurvenanalyse (10h): ohne Standardtaste wie in Fusion, nach „Minimalradius“; legt eine
    // Analyse an, ist also in der Zeichnung und in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::IsocurveAnalysis);
    let source = crate::iso_dialog::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-isocurves"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::IsocurveAnalysis).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::IsocurveAnalysis);
        ui.close();
    }
    // Krümmungskammanalyse (10h): ohne Standardtaste wie in Fusion, nach „Isokurvenanalyse“;
    // legt eine Analyse an, ist also in der Zeichnung und in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::CurvatureCombAnalysis);
    let source = crate::comb_dialog::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-comb"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::CurvatureCombAnalysis).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::CurvatureCombAnalysis);
        ui.close();
    }
    // Zugänglichkeit (10g): ohne Standardtaste wie in Fusion, nach „Krümmungskammanalyse“; legt eine
    // Analyse an, ist also in der Zeichnung und in alten Versionen gesperrt.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::AccessibilityAnalysis);
    let source = crate::access_dialog::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-accessibility"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::AccessibilityAnalysis).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::AccessibilityAnalysis);
        ui.close();
    }
    // Schwerpunkt (10b): ohne Standardtaste; wie Fusion unter „Prüfen“ nach „Messen“. Legt eine
    // Analyse an, ist also in alten Versionen gesperrt wie die anderen Modellbefehle.
    let keys = keymap::shortcut_hint(&ws.keymap, keymap::Action::CenterOfMass);
    let source = crate::center_of_mass::menu_icon();
    if icons::source_entry_keys(
        ui,
        source,
        &tr!("menu-inspect-center-of-mass"),
        &keys,
        crate::command_catalog::availability(ws, keymap::Action::CenterOfMass).is_ok(),
    )
    .clicked()
    {
        commands::run_action(ws, keymap::Action::CenterOfMass);
        ui.close();
    }
    // Befehle der Plug-ins an `menu.inspect` (auch die mit `toolbar.inspect`: die Leiste hat
    // keine Gruppe „Prüfen“); in der Zeichnung gesperrt wie „Messen“.
    let locked = crate::plugin_places::lock(ws)
        .or_else(|| drawing.then(|| tr!("plugin-place-not-in-drawing")));
    if let Some((plugin, command)) =
        crate::plugin_places::menu_entries(ui, ws, CommandPlace::MenuInspect, locked.as_deref())
    {
        crate::plugin_places::run(ws, &plugin, &command);
    }
}

/// Menü „Konstruieren“ (Skizzen 6): wie in Fusion zuerst das Benutzerkoordinatensystem (TP 7 E3,
/// Abgleich E3.1), dann die Konstruktionsebenen, -achsen und -punkte, mit ihren Tasten aus der
/// Belegung.
#[doc(hidden)]
pub fn construct_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    let keys = keymap::shortcut_hint(&ws.keymap, Action::Ucs);
    if icons::source_entry_keys(
        ui,
        icons::IconSource::Ucs,
        &Action::Ucs.label(),
        &keys,
        true,
    )
    .clicked()
    {
        commands::run_action(ws, Action::Ucs);
        ui.close();
    }
    ui.separator();
    for cmd in PlaneCommand::ALL {
        let keys = keymap::shortcut_hint(&ws.keymap, cmd.action());
        if icons::source_entry_keys(ui, icons::IconSource::Plane(cmd), &cmd.label(), &keys, true)
            .clicked()
        {
            commands::run_action(ws, cmd.action());
            ui.close();
        }
    }
    // Die Konstruktionsachsen (TP 5c): wie in Fusion eigene Einträge nach den Ebenen, kein
    // Untermenü.
    ui.separator();
    for cmd in AxisCommand::ALL {
        let keys = keymap::shortcut_hint(&ws.keymap, cmd.action());
        if icons::source_entry_keys(ui, icons::IconSource::Axis, &cmd.label(), &keys, true)
            .clicked()
        {
            commands::run_action(ws, cmd.action());
            ui.close();
        }
    }
    // Die Konstruktionspunkte (TP 7 E2): wie in Fusion nach den Achsen.
    ui.separator();
    for cmd in PointCommand::ALL {
        let keys = keymap::shortcut_hint(&ws.keymap, cmd.action());
        if icons::source_entry_keys(
            ui,
            icons::IconSource::PointMethod(cmd),
            &cmd.label(),
            &keys,
            true,
        )
        .clicked()
        {
            commands::run_action(ws, cmd.action());
            ui.close();
        }
    }
}

/// Menü „Erzeugen“: Grundkörper, Skizzen und Körper aus Skizzen. „Skizze extrudieren …“ läuft
/// über [`commands::run_action`] und zeigt seine Taste.
#[doc(hidden)]
pub fn create_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    for kind in &CreateKind::ALL[..4] {
        let available = kind
            .action()
            .map_or(Ok(()), |a| crate::command_catalog::availability(ws, a));
        if icons::source_entry(ui, kind.icon(), &kind.label(), available.is_ok())
            .on_disabled_hover_text(available.err().unwrap_or_default())
            .clicked()
        {
            run_create(ws, *kind);
            ui.close();
        }
    }
    ui.separator();
    sketch_menu(ui, ws);
    sketch_kinds_menu(ui, ws);
    sketch_create_entries(ui, ws);
    ui.separator();
    // Körper aus Skizzen: die gewählte (sonst die geöffnete, sonst die letzte) Skizze; danach
    // Bohrung und Gewinde (wie in Fusion hinter „Drehen“).
    for kind in &CreateKind::ALL[4..] {
        let action = kind.action();
        let blocked = action
            .map_or(Ok(()), |a| crate::command_catalog::availability(ws, a))
            .err();
        let keys = action.map_or_else(String::new, |a| keymap::shortcut_hint(&ws.keymap, a));
        if icons::source_entry_keys(ui, kind.icon(), &kind.label(), &keys, blocked.is_none())
            .on_disabled_hover_text(blocked.unwrap_or_default())
            .clicked()
        {
            run_create(ws, *kind);
            ui.close();
        }
    }
    ui.separator();
    for action in [
        Action::PatternRect,
        Action::PatternCircle,
        Action::PatternPath,
        Action::MirrorBodies,
    ] {
        let free = crate::command_catalog::availability(ws, action);
        let keys = keymap::shortcut_hint(&ws.keymap, action);
        let (label, source) = icons::pattern_entry(action);
        if icons::source_entry_keys(ui, source, &label, &keys, free.is_ok())
            .on_disabled_hover_text(free.err().unwrap_or_default())
            .clicked()
        {
            commands::run_action_from(ws, action, commands::Origin::Menu);
            ui.close();
        }
    }
    // Befehle der Plug-ins an `menu.create` am Ende des Menüs.
    let locked = crate::plugin_places::lock(ws);
    if let Some((plugin, command)) =
        crate::plugin_places::menu_entries(ui, ws, CommandPlace::MenuCreate, locked.as_deref())
    {
        crate::plugin_places::run(ws, &plugin, &command);
    }
}

/// Erzeugen-Befehl aus Menü oder Befehlsfeld: über die Aktion des Befehls
/// ([`commands::run_action_from`], Herkunft Menü).
pub(crate) fn run_create(ws: &mut Workspace, kind: CreateKind) {
    if let Some(a) = kind.action() {
        commands::run_action_from(ws, a, commands::Origin::Menu);
    }
}

/// Der Körper wird angelegt (Fenster des Erzeugen-Dialogs); Teil von [`commands::run_action_from`].
pub(crate) fn create_with_log(ws: &mut Workspace, kind: CreateKind) {
    commands::timed(kind.command_name(), || do_create(ws, kind));
}

/// Verrunden (über [`commands::run_action`]) oder Fase aus Menü oder Befehlsfeld.
pub(crate) fn run_blend(ws: &mut Workspace, chamfer: bool) {
    let a = if chamfer {
        Action::Chamfer
    } else {
        Action::Fillet
    };
    commands::run_action_from(ws, a, commands::Origin::Menu);
}

/// Text des Menüeintrags „Rückgängig“: mit Aktionsnamen „Rückgängig: Quader anlegen“, ohne
/// Schritt nur „Rückgängig“.
pub fn undo_menu_text(label: Option<&str>) -> String {
    match label {
        Some(l) => tr!("menu-undo-with", label = l),
        None => Action::Undo.label(),
    }
}

/// Text des Menüeintrags „Wiederholen“ (wie [`undo_menu_text`]).
pub fn redo_menu_text(label: Option<&str>) -> String {
    match label {
        Some(l) => tr!("menu-redo-with", label = l),
        None => Action::Redo.label(),
    }
}

/// Menüeintrag „Bearbeiten → Parameter …“.
pub fn parameters_entry() -> String {
    tr!("menu-edit-parameters")
}

/// Warum „Kopieren“ bzw. „Einfügen“ (`action`) an Körpern gerade nichts täte; `None`, wenn es wie
/// die Taste wirkt. Bei offenem Fenster ruhen die Tasten des Modells, also auch der Eintrag.
fn body_clip_block(ws: &Workspace, action: Action) -> Option<String> {
    let why = crate::command_catalog::availability(ws, action).err();
    let tab = ws.active_tab();
    match why {
        Some(why) if why == commands::need_body() => Some(tr!("clip-needs-body-or-sketch")),
        None if tab.dialog_open() => Some(tr!("command-box-busy")),
        why => why,
    }
}

/// Menü „Bearbeiten“: Rückgängig, Wiederholen, Parameter, Boolesche Operationen, Verrunden und
/// Fase (Verrunden mit seiner Taste), Zum Ende der Zeitleiste.
#[doc(hidden)]
pub fn edit_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    // Rückgängig und Wiederholen: gesperrt mit Hilfetext, wenn es nichts zu tun gibt, in alten
    // Versionen und während des Exports. Ein offenes Fenster sperrt nicht, es wird geschlossen.
    let tab = ws.active_tab();
    let (undo_block, redo_block) = (
        crate::command_catalog::availability(ws, Action::Undo).err(),
        crate::command_catalog::availability(ws, Action::Redo).err(),
    );
    let undo_text = undo_menu_text(tab.undo_label().as_deref());
    let redo_text = redo_menu_text(tab.redo_label().as_deref());
    let undo_keys = keymap::shortcut_hint(&ws.keymap, Action::Undo);
    let redo_keys = keymap::shortcut_hint(&ws.keymap, Action::Redo);
    if shortcut_button(ui, undo_block.is_none(), Icon::Undo, &undo_text, undo_keys)
        .on_disabled_hover_text(undo_block.unwrap_or_default())
        .clicked()
    {
        commands::run_action(ws, Action::Undo);
        ui.close();
    }
    if shortcut_button(ui, redo_block.is_none(), Icon::Redo, &redo_text, redo_keys)
        .on_disabled_hover_text(redo_block.unwrap_or_default())
        .clicked()
    {
        commands::run_action(ws, Action::Redo);
        ui.close();
    }
    ui.separator();
    // Kopieren, Ausschneiden, Einfügen der Skizze (Skizzen 11b) oder der gezeigten Fläche eines
    // Plug-ins mit Zwischenablage (Handtest F6); sonst gelten Kopieren und Einfügen den Körpern
    // wie Strg+C und Strg+V (TP 9), und Ausschneiden ist gedämpft. Die Fläche braucht
    // dafür keinen Tastaturfokus; Ausschneiden und Einfügen ändern das Dokument und sind
    // gesperrt, solange Plug-ins es nicht ändern dürfen.
    let tab = ws.active_tab();
    let sketch_open = tab.state.sketch_session.is_some() && !tab.read_only;
    let canvas = (!sketch_open)
        .then(|| crate::plugin_canvas::clip_target(ws))
        .flatten();
    let canvas_lock = canvas.and_then(|_| crate::plugin_places::lock(ws));
    for (sketch_action, canvas_action, label) in [
        (
            Action::SketchCopy,
            Action::CanvasCopy,
            tr!("action-sketch-copy"),
        ),
        (
            Action::SketchCut,
            Action::CanvasCut,
            tr!("action-sketch-cut"),
        ),
        (
            Action::SketchPaste,
            Action::CanvasPaste,
            tr!("action-sketch-paste"),
        ),
    ] {
        let body_action = match sketch_action {
            _ if ws.active_tab().state.sketch_session.is_some() => None,
            Action::SketchCopy => Some(Action::BodyCopy),
            Action::SketchPaste => Some(Action::BodyPaste),
            _ => None,
        };
        let action = if canvas.is_some() {
            canvas_action
        } else {
            body_action.unwrap_or(sketch_action)
        };
        let keys = keymap::shortcut_hint(&ws.keymap, action);
        let mut button = egui::Button::new(label);
        if !keys.is_empty() {
            button = button.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
        }
        let changes = action != Action::CanvasCopy;
        let (enabled, why) = match canvas {
            Some(_) if changes && canvas_lock.is_some() => {
                (false, canvas_lock.clone().unwrap_or_default())
            }
            Some(_) => (true, String::new()),
            None if body_action.is_some() => match body_clip_block(ws, action) {
                Some(why) => (false, why),
                None => (true, String::new()),
            },
            None => (sketch_open, tr!("sketch-clip-needs-sketch")),
        };
        if entry(ui, enabled, button)
            .on_disabled_hover_text(why)
            .clicked()
        {
            match canvas {
                Some(w) if action == Action::CanvasPaste => {
                    crate::plugin_canvas::request_menu_paste(ui.ctx(), ws, w);
                }
                Some(w) => {
                    let clip = if action == Action::CanvasCopy {
                        crate::plugin_canvas::Clip::Copy
                    } else {
                        crate::plugin_canvas::Clip::Cut
                    };
                    crate::plugin_canvas::clipboard_to(ws, w, clip);
                }
                None => {
                    commands::run_action(ws, action);
                }
            }
            ui.close();
        }
    }
    ui.separator();
    // Parameter: gesperrt, solange eine Skizze offen ist (ihr Entwurf hängt an den alten Werten).
    let parameters = crate::command_catalog::availability(ws, Action::Parameters);
    if entry(
        ui,
        parameters.is_ok(),
        icons::button(Icon::Parameters, parameters_entry()),
    )
    .on_disabled_hover_text(parameters.err().unwrap_or_default())
    .clicked()
    {
        commands::run_action_from(ws, Action::Parameters, commands::Origin::Menu);
        ui.close();
    }
    // Keine Trennlinie: Im kleinsten Fenster (800 × 600) passt das Menü sonst nicht mehr ganz.
    // Boolesche Operationen brauchen zwei gewöhnliche Körper; Netz-Körper sind gesperrt.
    for (icon, label, action) in [
        (Icon::Union, tr!("menu-bool-union"), Action::BooleanUnion),
        (
            Icon::Subtract,
            tr!("menu-bool-subtract"),
            Action::BooleanSubtract,
        ),
        (
            Icon::Intersect,
            tr!("menu-bool-intersect"),
            Action::BooleanIntersect,
        ),
    ] {
        let boolean = crate::command_catalog::availability(ws, action);
        if entry(ui, boolean.is_ok(), icons::button(icon, label))
            .on_disabled_hover_text(boolean.clone().err().unwrap_or_default())
            .clicked()
        {
            commands::run_action_from(ws, action, commands::Origin::Menu);
            ui.close();
        }
    }
    ui.separator();
    for (label, source, chamfer) in icons::blend_entries() {
        let action = if chamfer {
            Action::Chamfer
        } else {
            Action::Fillet
        };
        let blend = crate::command_catalog::availability(ws, action);
        let keys = if chamfer {
            String::new()
        } else {
            keymap::shortcut_hint(&ws.keymap, Action::Fillet)
        };
        if icons::source_entry_keys(ui, source, &label, &keys, blend.is_ok())
            .on_disabled_hover_text(blend.clone().err().unwrap_or_default())
            .clicked()
        {
            run_blend(ws, chamfer);
            ui.close();
        }
    }
    for (action, (label, source)) in [
        (Action::PressPull, icons::press_pull_entry()),
        (Action::Shell, icons::shell_entry()),
        (Action::Taper, icons::taper_entry()),
        (Action::OffsetFace, icons::offset_face_entry()),
        (Action::ReplaceFace, icons::replace_face_entry()),
        (Action::MoveCopy, icons::move_copy_entry()),
        (Action::Align, icons::align_entry()),
        (Action::Scale, icons::scale_entry()),
        (Action::SplitFace, icons::split_face_entry()),
        (Action::SplitBody, icons::split_body_entry()),
        (Action::SilhouetteSplit, icons::silhouette_entry()),
    ] {
        let free = crate::command_catalog::availability(ws, action);
        let keys = keymap::shortcut_hint(&ws.keymap, action);
        if icons::source_entry_keys(ui, source, &label, &keys, free.is_ok())
            .on_disabled_hover_text(free.err().unwrap_or_default())
            .clicked()
        {
            commands::run_action_from(ws, action, commands::Origin::Menu);
            ui.close();
        }
    }
    // Fusion „Entfernen“ (TP 9): nimmt die gewählten Körper mit je einem Schritt weg.
    let remove = crate::command_catalog::availability(ws, Action::RemoveBody);
    if icons::source_entry_keys(
        ui,
        icons::IconSource::Font(Icon::Close),
        &Action::RemoveBody.label(),
        &keymap::shortcut_hint(&ws.keymap, Action::RemoveBody),
        remove.is_ok(),
    )
    .on_disabled_hover_text(remove.err().unwrap_or_default())
    .clicked()
    {
        commands::run_action_from(ws, Action::RemoveBody, commands::Origin::Menu);
        ui.close();
    }
    sketch_modify_menu(ui, ws);
    ui.separator();
    let tab = ws.active_tab_mut();
    let rolled_back = tab.state.document.marker() < tab.state.document.features().len();
    if entry(
        ui,
        rolled_back,
        icons::button(Icon::ToTimelineEnd, tr!("menu-edit-to-end")),
    )
    .on_disabled_hover_text(tr!("menu-edit-to-end-disabled"))
    .clicked()
    {
        commands::timed("Roll to end of timeline", || {
            crate::background::run(&mut tab.state, |state| {
                let _ = browser::roll_to_end(state);
            });
        });
        ui.close();
    }
}

/// Menü „Bearbeiten“ (Fusion „Ändern“): in alten Versionen sind alle Einträge gesperrt außer
/// „Physisches Material …“ (10b) und „Erscheinungsbild …“ (dort nur zum Ansehen, R3), die wie
/// in Fusion unten stehen. In der Zeichnung sind sie gesperrt.
#[doc(hidden)]
pub fn edit_menu_with(ui: &mut egui::Ui, ws: &mut Workspace, read_only: bool) {
    ui.add_enabled_ui(!read_only, |ui| edit_menu(ui, ws));
    ui.separator();
    let drawing = matches!(
        ws.active_tab().state.drawing_ui.area,
        crate::drawing_state::WorkArea::Drawing(_)
    );
    let km = &ws.keymap;
    if ui
        .add_enabled_ui(!drawing, |ui| {
            crate::material_dialog::material_entry(ui, km)
        })
        .inner
        .clicked()
    {
        commands::run_action(ws, Action::PhysicalMaterial);
        ui.close();
    }
    let km = &ws.keymap;
    if ui
        .add_enabled_ui(!drawing, |ui| {
            crate::appearance_dialog::appearance_entry(ui, km)
        })
        .inner
        .clicked()
    {
        commands::run_action(ws, Action::Appearance);
        ui.close();
    }
}

/// Menü „Ansicht“: Blickrichtungen, Einpassen, Design, „Tastenkürzel …“ (mit seiner Taste) und
/// Versionen. Liefert, ob „Tastenkürzel …“ gewählt wurde (das Fenster gehört der App).
pub fn view_menu(ui: &mut egui::Ui, ws: &mut Workspace, shell: &mut ShellState) -> bool {
    let mut shortcuts = false;
    let state = &mut ws.active_tab_mut().state;
    for face in ViewFace::ALL {
        if entry(ui, true, icons::button(Icon::ViewFace, face.label())).clicked() {
            commands::timed(&crate::diag::in_english(|| face.label()), || {
                state.set_view(face)
            });
            ui.close();
        }
    }
    if entry(ui, true, icons::button(Icon::ViewIso, tr!("menu-view-iso"))).clicked() {
        commands::timed("Isometric", || state.set_iso_view());
        ui.close();
    }
    ui.separator();
    if entry(
        ui,
        true,
        icons::button(Icon::FitAll, tr!("menu-view-fit-all")),
    )
    .clicked()
    {
        commands::timed("Fit all", || state.frame_all());
        ui.close();
    }
    ui.separator();
    view_navigation_entries(ui, ws);
    ui.separator();
    let dark = ws.active_tab().state.dark;
    let (icon, label) = if dark {
        (Icon::ThemeLight, tr!("menu-view-light"))
    } else {
        (Icon::ThemeDark, tr!("menu-view-dark"))
    };
    if entry(ui, true, icons::button(icon, label.as_str())).clicked() {
        commands::timed(if dark { "Light theme" } else { "Dark theme" }, || {
            ws.set_theme(!dark)
        });
        ui.close();
    }
    ui.separator();
    let keys = keymap::shortcut_hint(&ws.keymap, Action::ShowShortcuts);
    if shortcut_button(ui, true, Icon::Keyboard, &view_shortcuts_entry(), keys).clicked() {
        shortcuts = true;
        ui.close();
    }
    ui.separator();
    shell_toggles(ui, shell);
    shortcuts
}

/// Kamera ▸, Darstellungsstil ▸, Ansichtsfenster ▸, Fenster-Zoom, Blick auf und Start im Menü
/// „Ansicht“ (TP 8 E2): jeder Eintrag führt seine Aktion aus ([`commands::run_action`]), die
/// Tasten stehen rechts.
fn view_navigation_entries(ui: &mut egui::Ui, ws: &mut Workspace) {
    use crate::icons::{HandIcon, IconSource};
    let (style, mode) = {
        let pane = ws.active_tab().state.panes().active();
        (pane.style, pane.mode)
    };
    let mut chosen = None;
    icons::submenu(ui, tr!("menu-view-camera"), |ui| {
        chosen = chosen.or(crate::nav_bar::camera_entries(ui, &ws.keymap, mode));
    });
    icons::submenu(ui, tr!("menu-view-visual-style"), |ui| {
        chosen = chosen.or(crate::nav_bar::style_entries(ui, &ws.keymap, style));
    });
    icons::submenu(ui, tr!("menu-view-viewports"), |ui| {
        let panes = ws.active_tab().state.panes();
        chosen = chosen.or(crate::nav_bar::viewport_entries(ui, &ws.keymap, panes));
    });
    for (action, source, label) in [
        (
            Action::ViewWindowZoom,
            IconSource::Hand(HandIcon::NavWindowZoom),
            tr!("menu-view-window-zoom"),
        ),
        (
            Action::ViewLookAt,
            IconSource::Hand(HandIcon::LookAt),
            tr!("menu-view-look-at"),
        ),
        (
            Action::ViewHome,
            IconSource::Font(Icon::Home),
            tr!("menu-view-home"),
        ),
    ] {
        let keys = keymap::shortcut_hint(&ws.keymap, action);
        if icons::source_entry_keys(ui, source, &label, &keys, true).clicked() {
            chosen = Some(action);
            ui.close();
        }
    }
    if let Some(action) = chosen {
        commands::run_action(ws, action);
    }
}

/// Bei offener Skizze je Form mit Arten ein Untermenü: dieselben Einträge wie die Liste an der
/// Skizzenleiste, gewählt über die Aktion der Art.
fn sketch_kinds_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    if ws.active_tab().state.open_sketch_id().is_none() {
        return;
    }
    let tools = sketch_panel::TOOL_ORDER
        .into_iter()
        // Die Rundung und die Fasen stehen unter „Bearbeiten → Ändern“, die Muster direkt im
        // Menü (`sketch_create_entries`).
        .filter(|t| sketch_panel::has_flyout(*t) && !matches!(t, Tool::Fillet | Tool::Pattern));
    for tool in tools {
        icons::submenu(ui, sketch_panel::tool_label(tool), |ui| {
            // Der Kegelschnitt hat wie in Fusion einen eigenen Eintrag (`SKETCH_CREATE_ACTIONS`).
            let kinds = crate::sketch_kinds::ToolKind::of(tool)
                .iter()
                .filter(|k| **k != crate::sketch_kinds::ToolKind::Conic);
            for kind in kinds {
                let keys = keymap::shortcut_hint(&ws.keymap, kind.action());
                // Die Spline-Arten unterscheiden sich am Symbol.
                let source = if tool == Tool::Spline {
                    icons::sketch_kind_icon(*kind)
                } else {
                    icons::sketch_tool_icon(tool)
                };
                if icons::source_entry_keys(ui, source, &kind.label(), &keys, true)
                    .on_hover_text(kind.hint())
                    .clicked()
                {
                    commands::run_action(ws, kind.action());
                    ui.close();
                }
            }
        });
    }
}

/// Die Einträge des Menüs „Erzeugen“ bei offener Skizze ohne Untermenü (wie Fusion „Create“):
/// der Kegelschnitt, die drei Muster, die Skizzenbemaßung und Text (Skizzen 8, wie in Fusion nicht in
/// der Leiste).
pub const SKETCH_CREATE_ACTIONS: [Action; 6] = [
    Action::SketchConic,
    Action::SketchPatternRect,
    Action::SketchPatternCircular,
    Action::SketchPatternPath,
    Action::SketchDimension,
    Action::SketchText,
];

/// Bei offener Skizze [`SKETCH_CREATE_ACTIONS`] mit Symbol, Taste und Hinweis, gewählt über die
/// Aktion wie in der Leiste.
fn sketch_create_entries(ui: &mut egui::Ui, ws: &mut Workspace) {
    if ws.active_tab().state.open_sketch_id().is_none() {
        return;
    }
    for action in SKETCH_CREATE_ACTIONS {
        let (source, hint) = match action.sketch_kind() {
            Some(kind) => (icons::sketch_kind_icon(kind), kind.hint()),
            None => {
                let tool = action.sketch_tool().unwrap_or(Tool::Dimension);
                (icons::sketch_tool_icon(tool), sketch_panel::tool_hint(tool))
            }
        };
        let keys = keymap::shortcut_hint(&ws.keymap, action);
        if icons::source_entry_keys(ui, source, &action.label(), &keys, true)
            .on_hover_text(hint)
            .clicked()
        {
            commands::run_action(ws, action);
            ui.close();
        }
    }
}

/// Die Werkzeuge im Untermenü „Ändern“ nach Rundung und Fasen (Versatz wie in Fusions „Modify“).
pub const SKETCH_MODIFY_TOOLS: [Tool; 4] =
    [Tool::Offset, Tool::MoveCopy, Tool::Scale, Tool::BlendCurve];

/// Die Werkzeuge, die das Untermenü „Ändern“ für die offene Skizze zeigt: [`SKETCH_MODIFY_TOOLS`],
/// in einer 3D-Skizze ohne die Übergangskurve (Ruling H1-5, wie Fusion: nur in 2D-Skizzen).
pub fn sketch_modify_tools(ws: &Workspace) -> Vec<Tool> {
    let three_d = ws
        .active_tab()
        .state
        .session_sketch()
        .is_some_and(|sk| sk.three_d);
    SKETCH_MODIFY_TOOLS
        .into_iter()
        .filter(|&t| !(three_d && t == Tool::BlendCurve))
        .collect()
}

/// Bei offener Skizze das Untermenü „Ändern“ im Menü „Bearbeiten“: Skizzenrundung, die drei
/// Fasen, Versatz, Verschieben/Kopieren und Skizzenmaßstab.
fn sketch_modify_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    if ws.active_tab().state.open_sketch_id().is_none() {
        return;
    }
    ui.separator();
    icons::submenu(ui, tr!("menu-sketch-modify"), |ui| {
        let kinds = crate::sketch_kinds::ToolKind::of(Tool::Fillet)
            .iter()
            .map(|k| (k.action(), icons::sketch_kind_icon(*k), k.hint()));
        let tools = sketch_modify_tools(ws).into_iter().map(|t| {
            let action = Action::for_sketch_tool(t).unwrap_or(Action::SketchMoveCopy);
            (
                action,
                icons::sketch_tool_icon(t),
                sketch_panel::tool_hint(t),
            )
        });
        for (action, source, hint) in kinds.chain(tools) {
            let keys = keymap::shortcut_hint(&ws.keymap, action);
            if icons::source_entry_keys(ui, source, &action.label(), &keys, true)
                .on_hover_text(hint)
                .clicked()
            {
                commands::run_action(ws, action);
                ui.close();
            }
        }
        // Fusion „Text auflösen“ (Skizzen 8, Spec C9): alle gewählten Texte in einem Schritt;
        // wartet auf die Schriftliste (Spec G4).
        let state = &ws.active_tab().state;
        let loading = state.fonts().is_none();
        let has_text = state
            .sketch_session
            .as_ref()
            .zip(state.session_sketch())
            .is_some_and(|(se, sk)| !se.selected_texts(sk).is_empty());
        let action = Action::SketchTextExplode;
        let keys = keymap::shortcut_hint(&ws.keymap, action);
        if icons::source_entry_keys(
            ui,
            icons::IconSource::Hand(icons::HandIcon::ExplodeText),
            &action.label(),
            &keys,
            has_text && !loading,
        )
        .on_hover_text(tr!("sketch-text-explode-hint"))
        .on_disabled_hover_text(if loading {
            tr!("sketch-text-fonts-loading")
        } else {
            tr!("sketch-text-select-first")
        })
        .clicked()
        {
            commands::run_action(ws, action);
            ui.close();
        }
    });
}

/// Eintrag „Skizze erstellen“ im Menü „Erzeugen“ (wie Fusion „Create Sketch“, ohne Untermenü):
/// derselbe Weg wie Taste und Knopf im Befehlsfeld ([`Action::CreateSketch`]).
fn sketch_menu(ui: &mut egui::Ui, ws: &mut Workspace) {
    let label = Action::CreateSketch.label();
    let keys = keymap::shortcut_hint(&ws.keymap, Action::CreateSketch);
    if shortcut_button(ui, true, Icon::SketchOnPlane, &label, keys).clicked() {
        commands::run_action(ws, Action::CreateSketch);
        ui.close();
    }
}

/// Schließen des Fensters (Titelleiste, Alt+F4, Taskleiste – auch minimiert): erst nach
/// Rückfrage bei ungespeicherten Änderungen oder offenem Autosicherungs-Angebot. Dann wird das
/// Schließen abgebrochen und das Fenster wieder hervorgeholt, damit die Rückfrage sichtbar ist.
/// Ist das Beenden freigegeben (`ws.quit`, z. B. nach „Verwerfen“ in der letzten Rückfrage),
/// schickt die Funktion selbst einmal `Close` (`close_sent` merkt sich das).
///
/// Läuft in `App::logic`, also vor jedem Bild und auch bei minimiertem Fenster. Mehrfaches
/// Aufrufen mit derselben Schließanfrage (mehrere Durchgänge eines Bildes, oder erst minimiert,
/// dann sichtbar) ist harmlos: `request_quit` setzt dieselbe Rückfrage noch einmal.
pub fn handle_close_request(ctx: &egui::Context, ws: &mut Workspace, close_sent: &mut bool) {
    if ctx.input(|i| i.viewport().close_requested()) {
        if !ws.quit && !ws.request_quit() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if ctx.input(|i| i.viewport().minimized == Some(true)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    } else if ws.quit && !*close_sent {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        *close_sent = true;
    }
}

/// Fenster zum Erzeugen gibt es nur außerhalb des Skizzen-Modus: Wird eine Skizze
/// geöffnet (Menü, Doppelklick im Browser), werden offene Dialoge verworfen.
pub fn drop_dialogs_in_sketch_mode(state: &AppState, create: &mut Option<CreateDialog>) {
    if state.sketch_session.is_some() {
        *create = None;
    }
}

/// Ohne offenen Dialog mit Profilwahl (Extrudieren, Drehen, Bearbeiten einer Extrusion oder
/// Rotation) zeigt die 3D-Ansicht keine Profile zum Anklicken.
pub fn clear_profile_pick_without_dialog(tab: &mut crate::workspace::DocTab) {
    let picking = tab.dialog.as_ref().is_some_and(CreateDialog::picks_in_view)
        || tab
            .feature_dialog
            .as_ref()
            .is_some_and(FeatureDialog::picks_profiles);
    if !picking {
        tab.state.profile_pick = None;
    }
    // Das Fenster „Extrudieren“ ist auf einem anderen Weg zu (Rückgängig, anderer Befehl):
    // sein Wahlmodus endet mit ihm.
    let extruding = matches!(
        tab.dialog,
        Some(
            CreateDialog::Extrude(_)
                | CreateDialog::Revolve(_)
                | CreateDialog::Hole(_)
                | CreateDialog::Shell(_)
                | CreateDialog::OffsetFace(_)
                | CreateDialog::ReplaceFace(_)
                | CreateDialog::Combine(_)
                | CreateDialog::SplitBody(_)
                | CreateDialog::SplitFace(_)
                | CreateDialog::Taper(_)
                | CreateDialog::Silhouette(_)
                | CreateDialog::Pattern(_)
                | CreateDialog::Mirror(_)
                | CreateDialog::PressPull
                | CreateDialog::Thread(_)
        )
    ) || tab.feature_dialog.as_ref().is_some_and(|d| {
        d.extrude_form().is_some()
            || d.revolve_form().is_some()
            || d.hole_form().is_some()
            || d.shell_form().is_some()
            || d.edits_faces()
    }) || tab.state.moving_faces();
    if !extruding {
        crate::extrude_dialog::ExtrudeForm::finish(&mut tab.state);
    }
}

/// Setzt einen Dialogwunsch aus dem Browser (Kontextmenü einer Skizze) in den passenden Dialog um
/// und löscht ihn. Der Browser hat die offene Skizze dann bereits beendet.
/// Der Dialog wählt Profile in der Ansicht: ein laufender Wahlmodus endet.
pub fn dialog_for_request(state: &mut AppState) -> Option<CreateDialog> {
    let request = state.sketch_request.take()?;
    state.cancel_pending_pick();
    match request {
        SketchRequest::Extrude(i) => Some(CreateDialog::extrude_sketch(state, i)),
        SketchRequest::Revolve(i) => Some(CreateDialog::revolve_sketch(state, i)),
        SketchRequest::Hole => {
            state.reload_threads();
            Some(CreateDialog::hole(state))
        }
    }
}

impl eframe::App for PlanoraApp {
    /// Nur mit dem Feature `fernsteuerung-test` (nie in Release-Builds): Im ferngesteuerten Test
    /// zählen echte Maus und Tastatur nicht.
    #[cfg(feature = "fernsteuerung-test")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if matches!(crate::remote_test::addr_from_env(), Ok(Some(_))) {
            crate::remote_test::block_real_input(raw_input);
        }
    }

    /// Läuft vor jedem `ui` und – anders als `ui` – auch bei minimiertem oder verdecktem Fenster
    /// (eframe plant dann gedrosselte Wiederholungen ein). Deshalb stehen hier das Schließen
    /// und die Autosicherung.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Vor dem Schließen: Nach der Rückfrage zum Neustart steht `quit`, das Programm darf
        // sich erst beenden, nachdem der Installer gestartet ist (dann setzt `Exiting` `quit`).
        self.install_tick(ctx);
        if self.restart_locked() && !self.ws.quit && ctx.input(|i| i.viewport().close_requested()) {
            // Während des Neustarts beendet sich das Programm gleich selbst (oder läuft weiter,
            // falls der Installer nicht startet); eine Rückfrage jetzt könnte unbeantwortet verloren gehen.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else {
            handle_close_request(ctx, &mut self.ws, &mut self.close_sent);
        }
        self.ws.autosave_tick(Instant::now());
        self.run_marker_tick(Instant::now());
        if let Some(place) = self.start_place {
            let tries = self.place_tries;
            let (cmds, done) =
                ctx.input(|i| crate::main_window::place_step(place, i.viewport(), tries));
            for c in cmds {
                ctx.send_viewport_cmd(c);
            }
            if done {
                self.start_place = None;
            } else {
                self.place_tries += 1;
                ctx.request_repaint();
            }
        }
        // Erst nach dem Platzieren verfolgen (Zwischenstände zählen nicht).
        if self.start_place.is_none() {
            let prev = self.main_window;
            self.main_window = ctx.input(|i| crate::main_window::track(prev, i.viewport()));
        }
        self.access_tick(ctx, frame);
        ctx.request_repaint_after(AUTOSAVE_REPAINT);
    }

    /// Programmende: der Miniatur-Arbeiter des Fensters Projekte nimmt nichts mehr an; eine gerade
    /// entstehende Miniatur bekommt höchstens [`EXIT_WAIT`], um noch gespeichert zu werden.
    /// (Ohne diesen Aufruf, etwa bei bloßem Fallenlassen, wartet der Arbeiter nur
    /// [`crate::thumbnail_worker::DROP_WAIT`].)
    fn on_exit(&mut self) {
        // Spec „Speichern“: beim Beenden einmal den letzten Stand der abgedockten Fenster.
        self.ws.detach.save_if_dirty(&self.ws.config_path);
        // Programmfenster für den nächsten Start (wie Fusion).
        if let Some(w) = self.main_window.filter(|_| self.remember_window) {
            crate::main_window::save(&self.ws.config_path, w);
        }
        self.projects.shutdown(EXIT_WAIT);
        // Nach allem Speichern: Plug-ins beenden (`on-shutdown`, je Plug-in mit Frist) und die
        // Sperren der offenen Dokumente lösen, auf beiden Wegen. Das harte Ende unten überspränge
        // die Destruktoren, die das sonst täten; auf dem normalen Weg finden sie nichts mehr.
        crate::exit::release(&mut self.ws);
        // Sauberes Ende: der Laufmarker geht (ein Absturz lässt ihn liegen).
        if let Some(marker) = self.run_marker.take() {
            marker.finish();
        }
        // Was nach einem Schreibfehler noch im Speicher wartet, kommt jetzt in die Datei.
        crate::diag::flush();
        // Steckt der Hintergrund-Faden noch im Kaltbau der Analyse-Pipelines, endet das Programm
        // hier sofort (alles ist gespeichert); sonst wartete der Abbau bis zu einer Minute auf
        // den Treiber.
        crate::exit::finish(planora_render::prepare_exit(), |code| {
            crate::exit::hard_exit(code)
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.ws.take_background_escape(&ctx);
        prompts::take_escape(&ctx, &mut self.ws);
        let tab = self.ws.active_tab();
        let front = self.projects.is_open()
            || self.settings.is_open()
            || tab.export_dialog.is_some()
            || tab.import_dialog.is_some()
            || tab.step_import_dialog.is_some();
        if self.ws.prompt.is_none() {
            // Das zuletzt geöffnete Protokoll zuerst.
            let mut beside = Vec::new();
            if self.ws.about_open {
                beside.push(about_dialog::window_id());
            }
            let logs = self.ws.plugins.log_windows.iter().rev();
            beside.extend(logs.map(|w| crate::plugin_log_window::window_id(&w.key)));
            if self.addins.is_open() {
                beside.push(crate::addins_window::window_id());
            }
            let owner = crate::window_escape::owner(&ctx, front, &beside);
            let held = self.ws.plugins.takes_escape();
            crate::window_escape::reserve(&ctx, owner, held);
        }
        // Esc räumt am Bildende auch die Meldung unten links weg, die schon vorher dort stand.
        let dismiss = (!crate::viewport::typing(&ctx)
            && ctx.input(|i| i.key_pressed(egui::Key::Escape)))
        .then(|| {
            let tab = self.ws.active_tab();
            (tab.id, tab.state.message.clone())
        });
        // Der Abdock-Zustand liegt für dieses Bild in `ctx.data`, damit jeder `Dialog` ihn
        // erreicht; am Ende kommt er zurück nach `ws.detach`.
        crate::detach::install(&ctx, &mut self.ws.detach);
        let dark = self.ws.active_tab().state.dark;
        if self.applied_dark != Some(dark) {
            theme::apply(&ctx, dark);
            self.applied_dark = Some(dark);
        }
        self.report_document();

        self.update_tick(&ctx);
        // Schon vor der Statuszeile, damit sie im Bild, in dem die Meldung erscheint, nicht
        // „Update verfügbar“ zeigt.
        self.auto_open_update_notice();
        // Laufender Befehl (TP 8 E3): eine Anfrage OK/Abbrechen gilt ab hier ein Bild lang für
        // den zuletzt begonnenen Befehl, vor Tasten, Werkzeugen und Dialogen.
        self.ws.active_tab_mut().state.begin_running_frame(&ctx);
        // Markierungsmenü (TP 8 E3): Tabwechsel oder ein neues Fenster schließt es; Esc schließt
        // nur das Menü, vor Tasten, Werkzeugen und Dialogen.
        {
            let windows =
                self.windows_open() || self.projects.is_open() || self.ws.prompt.is_some();
            crate::marking_menu::view::close_on_change(&mut self.ws, windows);
        }
        crate::marking_menu::view::take_escape(&ctx, &mut self.ws.active_tab_mut().state);
        // Esc schließt das Fenster nach „Klicken und Halten“ und sonst nichts (4831).
        crate::hold_menu::take_escape(&ctx, &mut self.ws.active_tab_mut().state);
        // Esc einer laufenden Ziehauswahl bricht nur sie ab, vor Tasten und Dialogen (TP 8).
        crate::select_drag::take_escape(&ctx, &mut self.ws.active_tab_mut().state);
        // Esc beendet ein Navigationswerkzeug und lässt einen offenen Befehl stehen (TP 8 E2).
        crate::nav_tool::take_escape(&ctx, &mut self.ws.active_tab_mut().state);
        if !self.input_locked() {
            self.shortcuts(&ctx);
        }
        self.feed_child_keys(&ctx);
        // Befehlsbox (S, TP 8 E3): vor den Fenstern und Ansichten, die Esc, Enter und Pfeile fest
        // lesen; ein davor offenes Fenster schließt sie.
        if !self.input_locked() {
            let windows = self.windows_open() || self.projects.is_open();
            let request = crate::command_box::show(&ctx, &mut self.ws, windows);
            self.apply_menu_request(&ctx, request);
        }
        // Esc der Übersicht vor den Ansichten (weder Auswahl noch Skizze sollen es sehen).
        keymap::overview::take_escape(&ctx, &mut self.overview, self.ws.prompt.is_some());
        feedback_dialog::take_escape(&ctx, &mut self.feedback, self.ws.prompt.is_some());
        // Esc der Meldung wirkt wie „Später“ (nie wie „Überspringen“), während eines Updates wie
        // ✕ ([`UpdateDialog::close_action`]).
        if update_dialog::take_escape(&ctx, &self.update_dialog, self.ws.prompt.is_some()) {
            self.close_update_notice(&ctx);
        }
        // Das Fenster „Parameter“ vor allen übrigen Bereichen: Übernimmt es eine Zeile, weil ein
        // Klick das Feld verlassen hat, wird die Änderung ein eigener Schritt, bevor die Ansicht
        // im selben Bild mit einem Ziehen beginnt (sonst ein gemeinsamer Schritt). Ein Fenster
        // schwebt ohnehin über den Feldern.
        parameter_dialog::show_in_tab(&ctx, self.ws.active_tab_mut());
        // „Messen“ vor der Ansicht: Esc schließt es, bevor die Ansicht es sieht.
        crate::measure_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Physisches Material“ ebenfalls vor Browser und Ansicht: Es legt die Nutzlast beim
        // Ziehen ab, die beide im selben Bild lesen.
        crate::material_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Erscheinungsbild“ aus demselben Grund vor Browser und Ansicht.
        crate::appearance_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Eigenschaften“: Wünsche aus Browser und Ansicht des letzten Bilds; setzt auch die
        // Genauigkeit des Eigenschaftenfelds.
        // Eine Mehrfachauswahl, deren Körper inzwischen anders gewählt wurde, verfällt (R4).
        self.ws.active_tab_mut().state.expire_body_selection();
        crate::properties_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Schwerpunkt“: Wünsche aus dem Browser (Bearbeiten) und das Befehlsfenster.
        crate::center_of_mass::show_in_ws(&ctx, &mut self.ws);
        // „Nach Name wählen“ und „Auswahl nach Größe“ (Auswahlwerkzeuge).
        crate::select_tools::show_in_ws(&ctx, &mut self.ws);
        // „Interferenz“: Eingabefenster, Hintergrundauftrag und Ergebnis.
        crate::interference::show_in_ws(&ctx, &mut self.ws);
        // „Zebra-Analyse“: Wünsche aus dem Browser (Bearbeiten), das Befehlsfenster und seine
        // Vorschau (vor der Ansicht, die sie im selben Bild zeichnet).
        crate::zebra_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Krümmungskarte“: ebenso.
        crate::curvature_map_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Minimalradius“: ebenso.
        crate::min_radius_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Isokurvenanalyse“: ebenso.
        crate::iso_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Krümmungskammanalyse“: ebenso.
        crate::comb_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Entformschräge“: ebenso.
        crate::draft_dialog::show_in_ws(&ctx, &mut self.ws);
        // „Zugänglichkeit“: ebenso.
        crate::access_dialog::show_in_ws(&ctx, &mut self.ws);
        // Im Skizzen-Modus gibt es keinen Zeichnungsbereich: die Skizze braucht die 3D-Ansicht.
        let tab = self.ws.active_tab_mut();
        if tab.state.document_name != tab.name {
            tab.state.document_name.clone_from(&tab.name);
        }
        let state = &mut tab.state;
        if state.sketch_session.is_some() {
            state.drawing_ui.area = WorkArea::Model;
        }
        // Welche Plug-in-Flächen in eigenen Fenstern stehen (gemerkt in `config.json`, nur mit
        // laufendem Plug-in): vor den Feldern (Umschalter) und dem Arbeitsbereich.
        crate::canvas::window::sync(&ctx, &mut self.ws);
        {
            let tab = self.ws.active_tab_mut();
            tab.state.read_only_view = tab.read_only;
        }

        // Zuerst die schwebenden Felder (Menü und Tabs, Baum, Eigenschaften | Versionen, Befehle,
        // Status, Hinweis); sie liefern die freie Fläche zwischen sich. Der Modus folgt aus dem
        // Tab (`shell_panels::mode_of`): mit offener Skizze ohne Baum, Eigenschaften und Befehle,
        // deren Stelle die Skizzenfelder von `sketch_panel::show` (weiter unten) einnehmen. Menü und Tabs sind bei
        // offener Rückfrage gesperrt, Baum und Eigenschaften in alten Versionen.
        let free = shell_panels::show_fields(&ctx, self);
        crate::dialog::set_view_area(&ctx, free);
        // Darunter der Arbeitsbereich über das ganze Fenster: das Modell mit der Bildmitte in der
        // freien Fläche, ebenso das Blatt der Zeichnung (über das ganze Fenster gemalt, in die
        // freie Fläche eingepasst; Werkzeug-, Ansichts- und Hinweisfeld zeichnet `show_with`).
        let enabled = !self.ws.active_tab().read_only;
        // Mausgesten der Ansichten aus der Tastenbelegung (siehe `keymap::mouse`).
        keymap::mouse::set_current(&ctx, &self.ws.keymap);
        keymap::mouse::set_zoom_reversed(&ctx, self.ws.zoom_reversed());
        self.ws.active_tab_mut().forget_pick_hint();
        // Die Fläche eines Plug-in-Arbeitsbereichs: Speicher und Bilder kommen vom Plug-in.
        let shared = self.ws.plugins.document.canvas.clone();
        let tab_id = self.ws.active_tab().id;
        let package_dir = self
            .ws
            .active_tab()
            .state
            .canvas_workspace()
            .and_then(crate::canvas::registry::name)
            .and_then(|(p, _)| crate::plugin_tree::package_dir(&self.ws.plugins.host, &p));
        crate::canvas::view::set_package_dir(&ctx, package_dir);
        // Rückfall ohne Speicherpuffer: die Analyse braucht die Eckenwerte (TP 10 Paket 3); dazu
        // die Grenzen der Grafikkarte (Grad, Steuerpunkte, Puffer).
        let limits = planora_render::analysis::AnalysisLimits {
            vertex_evals: !self.ws.analysis_exact,
            ..self.ws.analysis_limits
        };
        // Hat in diesem Bild (Leiste, Menü, Browser, Fenster) ein anderer Befehl begonnen, endet
        // ein Navigationswerkzeug vor der Ansicht: Ihr nächster Klick gehört schon dem Befehl.
        self.ws.active_tab_mut().watch_nav_tool();
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let state = &mut self.ws.active_tab_mut().state;
            state.zebra_memo.limits = limits;
            match state.drawing_ui.area {
                WorkArea::Model => viewport::show_in(ui, state, Some(free)),
                WorkArea::Drawing(_) => drawing_view::show_with(ui, state, enabled),
                WorkArea::Plugin(w) => {
                    crate::canvas::view::show_in(ui, state, &shared, w, tab_id, enabled);
                }
            }
        });
        // Die Flächen in eigenen Fenstern (Task 13), gleich danach: ihre Ereignisse gehen mit.
        crate::canvas::window::show_all(&ctx, &mut self.ws);
        // Was die Fläche gemeldet hat, geht nach dem Malen an das Plug-in.
        crate::plugin_canvas::deliver(&mut self.ws);

        // Die Felder (Tab-Leiste, Menü) können den aktiven Tab gewechselt haben; ab hier gilt der
        // aktive Tab dieses Bilds. (Das Fenster Projekte öffnet Dokumente erst weiter unten.)
        let tab = self.ws.active_tab_mut();
        // Der Baum kann eine Bearbeitung beendet haben; ihre Fenster schließen, bevor sie sich
        // noch einmal zeigen.
        tab.close_left_edit();
        if tab.state.sketch_request.is_some() {
            if tab.start_insert() {
                // Wie beim Menüeintrag schließen die anderen Fenster, die in der Ansicht wählen.
                close_view_forms(tab);
                tab.close_construct_dialog();
                tab.close_blend_dialog();
            } else {
                tab.state.sketch_request = None;
            }
        }
        if let Some(dialog) = dialog_for_request(&mut tab.state) {
            // „Extrudieren …“ und „Drehen …“ im Kontextmenü des Baums zählen wie der Menüeintrag;
            // „Bohrung“ wird hier gemerkt, weil ihr Fenster erst jetzt offen ist.
            let action = match dialog {
                CreateDialog::Hole(_) => Action::Hole,
                CreateDialog::RevolveSketch { .. } | CreateDialog::Revolve(_) => {
                    Action::RevolveSketch
                }
                _ => Action::ExtrudeSketch,
            };
            // Ein offenes Fenster, das in der Ansicht wählt (Anlegen oder Bearbeiten), schließt
            // mit Griffen, Vorschau und Punktwahl: ein Befehl zur Zeit.
            if tab
                .feature_dialog
                .as_ref()
                .is_some_and(FeatureDialog::picks_profiles)
                && let Some(d) = tab.feature_dialog.take()
            {
                d.close_from_outside(&mut tab.state);
            }
            if tab.dialog.as_ref().is_some_and(CreateDialog::picks_in_view) {
                crate::extrude_dialog::ExtrudeForm::finish(&mut tab.state);
            }
            if action == Action::Hole {
                // „Konstruktionsgeometrie“, „BKS“ und „Verrunden“/„Fase“ nähmen sonst dieselben
                // Klicks.
                tab.close_construct_dialog();
                tab.close_blend_dialog();
            }
            tab.dialog = Some(dialog);
            commands::track(&mut self.ws, action);
        }
        // „Verschieben/Kopieren“ im Kontextmenü eines Körpers: wie der Menüeintrag, und bevor ein
        // schon offenes Fenster seine alte Auswahl wieder zeigt.
        if std::mem::take(&mut self.ws.active_tab_mut().state.move_request) {
            commands::run_action_from(&mut self.ws, Action::MoveCopy, commands::Origin::Menu);
        }
        if std::mem::take(&mut self.ws.active_tab_mut().state.align_request) {
            commands::run_action_from(&mut self.ws, Action::Align, commands::Origin::Menu);
        }
        if std::mem::take(&mut self.ws.active_tab_mut().state.scale_request) {
            commands::run_action_from(&mut self.ws, Action::Scale, commands::Origin::Menu);
        }
        // Im Fenster „Drücken/Ziehen“ wurde gewählt: Jetzt gehört ein anderes Fenster dazu.
        if std::mem::take(&mut self.ws.active_tab_mut().state.press_pull_picked) {
            crate::press_pull::open(&mut self.ws);
        }
        // Plug-in-Körper bearbeiten geht über den Besitzer (`on-edit-body`).
        crate::plugin_bodies::deliver_edits(&mut self.ws);
        let dir = self.ws.exchange_dir.clone();
        let tab = self.ws.active_tab_mut();
        if let Some(id) = tab.state.edit_request.take() {
            tab.open_edit_in(id, dir);
        }
        // Ein eben begonnener Wahlmodus (Browser, Verlaufsleiste) schließt im selben Bild, bevor
        // sie sich zeigen, die Fenster, die in der Ansicht wählen: Profilwahl von Extrudieren/
        // Drehen, Ebenen-Fenster, „Verrunden“/„Fase“. Nur einer wählt in der Ansicht.
        tab.exclude_pick_modes();
        drop_dialogs_in_sketch_mode(&tab.state, &mut tab.dialog);
        // In einer alten Version lässt sich nichts ändern: das Fenster „Blattangaben“ (mit dem
        // Knopf für das Stücklistenblatt) gibt es dort nicht.
        if tab.read_only {
            tab.state.sheet_dialog = None;
        }
        if tab.state.sketch_session.is_some() {
            tab.feature_dialog = None;
            tab.blend_dialog = None;
            tab.close_construct_dialog();
            // Beim Schreiben einer STEP-Datei oder Zeichnung bleibt das Fenster, damit nichts ohne
            // Meldung endet.
            if tab
                .export_dialog
                .as_ref()
                .is_some_and(|d| !d.is_writing_file())
            {
                tab.export_dialog = None;
            }
            tab.import_dialog = None;
            tab.step_import_dialog = None;
            tab.drawing_dialog = None;
            tab.state.dimension_dialog = None;
            tab.state.sheet_dialog = None;
        }
        sketch_panel::show(&ctx, &mut tab.state);
        if let Some(mut dialog) = tab.dialog.take()
            && dialog.show(&ctx, &mut tab.state)
        {
            tab.dialog = Some(dialog);
        }
        // Auf jedem Weg geschlossen (Rückgängig, Skizze, Tab): die getippten Texte vergessen.
        if tab.dialog.is_none() {
            CreateDialog::forget_texts(&ctx, tab.state.instance);
        }
        if let Some(mut dialog) = tab.feature_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
        {
            tab.feature_dialog = Some(dialog);
        }
        if let Some(ThreadFolder::Open(dir)) = &tab.state.thread_folder {
            let opened = self.system_open.open_folder(dir);
            tab.state.thread_folder = (!opened).then_some(ThreadFolder::Failed);
            // Die Meldung zeigt das Fenster im nächsten Bild.
            ctx.request_repaint();
        }
        clear_profile_pick_without_dialog(tab);
        if let Some(mut dialog) = tab.blend_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
        {
            tab.blend_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.drawing_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
        {
            tab.drawing_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.state.dimension_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
            && tab.state.dimension_dialog.is_none()
        {
            tab.state.dimension_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.state.sheet_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
            && tab.state.sheet_dialog.is_none()
        {
            tab.state.sheet_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.construct_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
        {
            tab.construct_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.ucs_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
        {
            tab.ucs_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.state.move_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
            && tab.state.move_dialog.is_none()
        {
            tab.state.move_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.state.align_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
            && tab.state.align_dialog.is_none()
        {
            tab.state.align_dialog = Some(dialog);
        }
        if let Some(mut dialog) = tab.state.scale_dialog.take()
            && dialog.show(&ctx, &mut tab.state)
            && tab.state.scale_dialog.is_none()
        {
            tab.state.scale_dialog = Some(dialog);
        }
        // Ohne Fenster (auch wenn ein anderer Befehl es ohne `finish` schloss) zeigt die
        // Ansicht das bearbeitete Feature wieder und keine Fangpunkte mehr.
        if tab.ucs_dialog.is_none() {
            tab.state.ucs_grip = None;
        }
        if !tab.state.moving_window_open() {
            tab.state.move_preview = None;
        }
        if tab.ucs_dialog.is_none() && !tab.state.moving_window_open() {
            tab.state.snap_pick = None;
        }
        if tab.construct_dialog.is_none()
            && tab.ucs_dialog.is_none()
            && !tab.state.moving_window_open()
        {
            tab.state.construct_editing = None;
        }
        // „Querschnittanalyse“ (10c): nach der Ansicht, die Esc für den Griff nimmt (wie die
        // Ebenen-Fenster); setzt auch Wünsche aus dem Browser (Bearbeiten) um.
        crate::section_analysis::show_in_tab(&ctx, tab);
        // Skizzen 10: „Auf Fläche projizieren“ und „Schnittkurve“ der offenen Skizze.
        crate::surface_project_dialog::show_open(&ctx, &mut tab.state);
        // Skizzen 11a: „Krümmungsanzeige einrichten“.
        crate::curvature_dialog::show_open(&ctx, &mut tab.state);
        // Skizzen 11a: „Verlorene Projektionen verwalten“.
        crate::lost_projections_dialog::show_open(&ctx, &mut tab.state);
        // Die Fenster „DXF einfügen“ und „SVG einfügen“ nutzen denselben Wahlmodus (sie zeichnen
        // erst danach).
        if tab.construct_dialog.is_none()
            && tab.ucs_dialog.is_none()
            && !tab.state.moving_window_open()
            && tab.dxf_dialog.is_none()
            && tab.svg_dialog.is_none()
            && tab.canvas_dialog.is_none()
            && tab.section_dialog.is_none()
            // Das Fenster „Extrudieren“ beendet seinen Wahlmodus selbst.
            && !tab.state.extrude_view_pick
            && tab.state.plane_pick.is_some()
        {
            ConstructDialog::finish(&mut tab.state);
        }
        if tab.blend_dialog.is_none() && tab.state.edge_picking {
            tab.state.edge_picking = false;
            tab.state.clear_edge_marks();
        }
        // Ein geschlossenes Fenster eines wiederholbaren Befehls: gemerkt, wenn ausgeführt.
        commands::observe(&mut self.ws);

        show_file_dialogs(&ctx, &mut self.ws);
        show_windows(&ctx, &mut self.ws, &mut self.projects, &mut self.settings);
        // „Zusatzmodule“ steht für sich (Plug-ins verwalten), neben Projekten und Einstellungen.
        self.addins.show_in(&ctx, &mut self.ws);
        if self.settings.take_check_request() {
            self.start_update_check(true);
        }
        if self.settings.take_notice_request() {
            self.open_update_notice();
        }
        enforce_overview_rules(&self.ws, &self.projects, &self.settings, &mut self.overview);
        if keymap::overview::show(&ctx, &self.ws, &mut self.overview) == OverviewEvent::OpenSettings
        {
            open_settings(&mut self.ws, &mut self.projects, &mut self.settings, false);
        }
        enforce_feedback_rules(
            &self.ws,
            &self.projects,
            &self.settings,
            &self.overview,
            &mut self.feedback,
        );
        self.feedback_shot(&ctx);
        if self.feedback.hides_for_shot() {
            // Bild vom Fenster: das Fenster „Rückmeldung“ ist auf dem Bild nicht zu sehen.
            ctx.request_repaint();
        } else if let Some(action) =
            feedback_dialog::show(&ctx, &mut self.feedback, dark, self.ws.prompt.is_some())
        {
            self.feedback_action(&ctx, action);
        }
        self.ws.refresh_prompts();
        // Nach `refresh_prompts`: eine gerade entstandene Rückfrage hält die Meldung schon in
        // diesem Bild zurück.
        self.show_update_notice(&ctx);
        self.crash_notice_tick(&ctx, dark);
        self.catalog_hint_tick(&ctx, dark);
        about_dialog::show(&ctx, &mut self.ws.about_open);
        prompts::show(&ctx, &mut self.ws);
        // Plug-ins: Ereignisse, Netz-Aufträge, Rechte-Nachfrage und Fehlerleiste.
        crate::plugins::show(&ctx, &mut self.ws);
        // „Anzeigen“ im Hinweis auf Plug-in-Updates: das Fenster „Zusatzmodule“.
        if self.ws.plugins.take_show_window() {
            self.apply_menu_request(&ctx, MenuRequest::Addins);
        }
        // Nach allen Feldern und Dialogen (auch abgedockten): deren unverbrauchte Tasten; vor den
        // Schritten für Rückgängig, damit eine Änderung im selben Bild ein Schritt wird.
        self.shortcuts_from_children(&ctx);
        // Nach allen Dialogen: die gezeigten Befehlsfenster dieses Bilds übernehmen (TP 8 E3).
        self.ws.active_tab_mut().state.end_running_frame(&ctx);
        // Weitergereichte Tasten aus dem Baumfenster (dieses Bild): eine dadurch geöffnete
        // Rückfrage des Baums erscheint über dem Baumfenster.
        if let Some(before) = self.tree_keys_fed.take() {
            crate::browser::mark_tree_hosted(&ctx, &self.ws.active_tab().state, before);
        }
        if self.restart_locked() {
            // Über allem: sperrt die Bedienung, bis der Installer gestartet ist und sich das Programm
            // beendet (oder der Start scheitert und das Programm weiterläuft).
            egui::Modal::new(egui::Id::unique("planora_update_restart"))
                .show(&ctx, |ui| ui.label(update_install::restart_box()));
        }

        // Änderungen am Dokument werden Schritte für Rückgängig (R3, R4): erst wenn keine
        // Maustaste mehr gedrückt ist und kein Eingabefeld die Tastatur hat, damit Ziehen und
        // Tippen je ein Schritt sind. Vor `remember_keyboard_focus` zählt dabei auch das vorige
        // Bild; das verschiebt den Schritt nach Enter nur um ein Bild (beides ein Schritt).
        if self.ws.active_tab().state.list_request.is_some() {
            ctx.request_repaint();
        }
        self.ws.serve_menu_commands();
        self.ws.serve_background(&ctx);
        // Verbund-Körper im Hintergrund bauen (vor den Schritten: ein Befehl wird erst danach einer).
        self.ws.serve_compound_builds(&ctx);
        let gesture = ctx.input(|i| i.pointer.any_down())
            || viewport::typing_for_history(&ctx)
            || crate::history_bar::is_playing(&ctx);
        self.ws.observe_history(gesture);
        // Nach den Schritten: Sobald die Schriftliste da ist, setzen die Tabs ihre Texte neu
        // (Spec G4), ohne Rückgängig-Schritt. Das Bild ist dann schon gezeichnet: Neu gesetzte
        // Texte, neue Warnungen und der nicht mehr wartende Abschnitt „Text“ brauchen ein weiteres.
        if let Some(lib) = self.fonts.poll() {
            let lib = lib.clone();
            if self.ws.apply_fonts(&lib) {
                ctx.request_repaint();
            }
        }
        viewport::remember_keyboard_focus(&ctx);
        if self.ws.quit && !self.close_sent {
            // Beenden ist freigegeben (Menü oder letzte Rückfrage): `logic` des nächsten Bildes
            // schickt `Close`.
            ctx.request_repaint();
        }
        if self.first_frame.is_none() {
            self.first_frame = Some(ctx.cumulative_frame_nr());
        }
        crate::detach::uninstall(&ctx, &mut self.ws.detach);
        if let Some((id, Some(old))) = dismiss {
            let tab = self.ws.active_tab_mut();
            if tab.id == id && tab.state.message.as_ref() == Some(&old) {
                tab.state.message = None;
                ctx.request_repaint();
            }
        }
        // Abdock-Zustand nur bei Änderung schreiben; ein Fehler bricht nichts ab, die Änderung
        // bleibt aber vorgemerkt.
        self.ws.detach.save_if_dirty(&self.ws.config_path);
    }
}
