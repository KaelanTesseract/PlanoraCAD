//! Plug-ins im Programm (Plug-ins Etappe 1, Task 5): verteilt die Ereignisse des
//! [`PluginHost`] auf das Programm. Meldungen kommen in die Statuszeile des aktiven Tabs
//! („<Plug-in-Name>: <Text>“), Protokolleinträge ins Programm-Protokoll, Rechte-Nachfragen
//! warten in einer Reihe (immer nur eine offen, [`crate::plugin_prompts::show_ask`]),
//! Netzanfragen laufen als [`Job`] im Hintergrund, ausgefallene Plug-ins zeigen die Fehlerleiste.
//! Dazu das Untermenü Datei → „Zusatzmodule“ mit den Befehlen aller laufenden Plug-ins.
//!
//! Kein Aufruf hier wartet: der Host kehrt sofort zurück, das Netz läuft nur in Aufträgen.
//! Die Dialoge der Plug-ins ([`Plugins::dialogs`]) zeichnet [`crate::plugin_dialog`]; ihre
//! Ereignisse gehen hier an den Host.
//!
//! Task 7: Installieren, Entfernen und die Verwaltung (Handtest W1: im eigenen Fenster
//! „Zusatzmodule“, [`crate::addins_window`]). Ein Paket wird in
//! einem [`Job`] gelesen (bis 64 MiB samt Entpacken, das soll das Bild nicht anhalten) und dann
//! als [`InstallOffer`] im Installationsdialog angeboten; der Dialog liest selbst nichts, so kann
//! ein zweiter Weg (Repo-Link) ihm ebenso ein fertiges Paket geben ([`Plugins::offer_install`]).
//!
//! Task 8: Installieren und Aktualisieren über den Repo-Link. „Holen“ lädt Release-Liste und
//! Paket in einem [`Job`] ([`crate::plugin_repo`]) und zeigt dann denselben Installationsdialog;
//! installiert wird erst mit „Installieren“, samt `herkunft.json`. Plug-ins mit Herkunft (nur vom
//! Nutzer installierte, nie mitgelieferte) werden auf Updates geprüft ([`Plugins::check_updates`],
//! beim Start täglich über [`Plugins::auto_check`]); die Prüfung holt nur die Release-Liste. Das
//! Paket eines Updates wird erst geladen, wenn der Nutzer „Aktualisieren“ öffnet
//! ([`Plugins::open_update`]); dann zeigt der Dialog die neu verlangten Rechte.
//!
//! Etappe 2, Task 8: der Datei-Dialog für Plug-ins und das Ordner-Recht
//! ([`crate::plugin_files`]); die Nachfrage zu `fs-folder` wählt den Ordner gleich mit.

use crate::app::MenuRequest;
use crate::diag;
use crate::jobs::{Job, Poll};
use crate::plugin_catalog::{Catalog, Detail};
use crate::plugin_dialog;
pub use crate::plugin_dialog::OpenPluginDialog;
use crate::plugin_files::{FileRequest, FilesShared, FolderGrant};
use crate::plugin_log::LogKind;
use crate::plugin_prompts::{self, BannerAction, BannerLine, FolderAsk, UpdateChoice, UpdateView};
pub use crate::plugin_prompts::{InstallChoice, InstallOffer};
use crate::plugin_repo::{self, Fetched};
pub use crate::plugin_repo::{RepoFetch, check_downloaded};
use crate::plugin_status::StatusEntry;
use crate::state::{ModelPick, ModelPickKind, ModelPicked, OtherModes};
use crate::theme;
use crate::workspace::Workspace;
use planora_i18n::tr;
use planora_plugin_host::command_places::CommandPlace;
use planora_plugin_host::data;
use planora_plugin_host::dev::resolve_dev_dir;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::{MAX_PACKAGE, Package, PackageError};
use planora_plugin_host::places::{self as plugin_places, Origin, Places, Provenance};
use planora_plugin_host::rights::{Answer, Rights, Source};
use planora_plugin_host::runtime::{CommandContext, Watch};
use planora_plugin_host::runtime::{
    DialogEvent, HttpResponse, Level, PickKind, Picked, RequestResult,
};
use planora_plugin_host::{
    DocState, EntryState, FailKind, FinishedJob, HostEvent, JobOutcome, PluginEntry, PluginHost,
    PluginState,
};
use planora_project::config::{Config, PluginConfig};
use planora_update::Channel;
use planora_update::catalog::CatalogEntry;
use planora_update::check::due;
use planora_update::plugin_source::{PluginRelease, RepoLink, is_newer, parse_repo_link};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Größte Antwort einer Netzanfrage eines Plug-ins (Bytes); eine größere zählt als Fehler.
pub const NET_MAX_BYTES: u64 = 16 << 20;
/// Zeitgrenze einer ganzen Netzanfrage eines Plug-ins.
pub const NET_TIMEOUT: Duration = Duration::from_secs(30);

/// So viele Ergebnisse fertiger Jobs warten je Plug-in höchstens auf die Zustellung
/// ([`Plugins::hold_finished`]); ein weiteres macht aus dem ältesten `cancelled`. Mehr Einträge
/// (auch `cancelled`) entstehen nicht: Der Host lehnt `start` vorher mit `too-many-jobs` ab
/// ([`planora_plugin_host::jobs::MAX_UNDELIVERED`]).
pub const MAX_HELD_RESULTS: usize = planora_plugin_host::jobs::MAX_UNDELIVERED;
/// So viele fertige Jobs gehen je Bild höchstens an `on-job` ([`deliver_jobs`]); der Rest folgt
/// in den nächsten Bildern, damit ein langer Rückstau die Oberfläche nicht anhält.
pub const MAX_DELIVERIES_PER_FRAME: usize = 16;
/// So viele Ergebnisbytes warten je Plug-in höchstens auf die Zustellung (256 MiB); darüber
/// wird ebenso das älteste Ergebnis zu `cancelled`.
pub const MAX_HELD_BYTES: usize = 256 << 20;

/// Ein GET mit Größen- und Zeitgrenze: (Status, Inhalt) oder ein Fehlertext. Läuft im
/// Arbeitsthread eines [`Job`]; Tests setzen in [`Plugins::fetch`] eine Nachbildung.
pub type NetFetch = fn(&str) -> Result<(u16, Vec<u8>), String>;

/// Der echte Netzweg: [`planora_update::get_limited`] mit den Grenzen für Plug-ins, ohne
/// Weiterleitungen, genau mit der Adresse des Plug-ins.
pub fn default_fetch(url: &str) -> Result<(u16, Vec<u8>), String> {
    planora_update::get_limited(url, NET_MAX_BYTES, NET_TIMEOUT)
}

/// Der echte Netzweg für Repo-Links: [`planora_update::plugin_source::download`] (jede
/// Weiterleitung geprüft, höchstens fünf, `timeout` für alles zusammen).
pub fn default_repo_fetch(
    url: &str,
    max: u64,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    planora_update::plugin_source::download(url, max, timeout)
}

/// Woher eine Meldung aus `ui.status` kam (E4-028): Nur dort weicht ein reiner Hinweis `info`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageOrigin {
    /// Aus keinem bestimmten Tab (Befehl, Job, Dialog): es gilt das aktive Tab.
    #[default]
    Active,
    /// Aus einer Fläche des Tabs mit dieser Kennung im Hauptfenster.
    Tab(u64),
    /// Aus einer Fläche in einem eigenen Fenster: kein Tab des Hauptfensters.
    Window,
}

/// Ein gefundenes Update eines Plug-ins mit Repo-Link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginUpdate {
    pub id: String,
    /// Die laufende Version.
    pub from: semver::Version,
    pub to: PluginRelease,
    /// Rechte, die das neue Paket zusätzlich verlangt; erst bekannt, wenn das Paket geladen ist
    /// (vorher leer).
    pub new_rights: BTreeSet<Right>,
}

/// Der Update-Kanal aus der Konfiguration (unbekannt: stabil).
fn channel_of(config: &Config) -> Channel {
    Channel::from_id(&config.update_channel).unwrap_or(Channel::Stable)
}

/// Ein Auftrag „Nach Updates suchen“ eines Plug-ins.
type CheckJob = (String, Job<Result<Option<PluginRelease>, String>>);
/// Ein Auftrag „Paket des Updates laden“ eines Plug-ins.
type DownloadJob = (String, Job<Result<Package, String>>);

/// Eine wartende Rechte-Nachfrage ([`HostEvent::Ask`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptRequest {
    pub plugin: String,
    pub generation: u64,
    pub request: u64,
    pub right: Right,
    /// Der Zustandsschlüssel der fragenden Instanz (`dev/<id>` oder `<id>`), beim Eintreffen
    /// der Nachfrage festgehalten: Wechselt der Eintrag bis zur Antwort zwischen
    /// Entwicklungsordner und installiertem Stand, landet ein Ordner trotzdem bei dem Stand,
    /// der gefragt hat.
    pub state_key: String,
}

/// Eine Zeile der Fehlerleiste: ein ausgefallenes Plug-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureBanner {
    pub plugin: String,
    /// Zu oft ausgefallen: bleibt bis zum Programmneustart aus (kein „Neu starten“).
    pub stopped: bool,
}

/// Ein laufender Netz-Auftrag: Plug-in, Generation, Anfrage und der Auftrag selbst.
/// Zählung der Belegung eines Datenordners: Plug-in und (Fehler beim Leeren, (Daten, Zwischenspeicher)).
type UsageJob = (String, Job<(Option<String>, (u64, u64))>);

pub type NetJob = (String, u64, u64, Job<Result<(u16, Vec<u8>), String>>);

/// Die Plug-ins des Programms und was sie gerade vom Programm wollen.
pub struct Plugins {
    pub host: PluginHost,
    /// Gemerkte Symbole für den Umschalter der Arbeitsbereiche (kein Suchen je Bild).
    pub icons: crate::plugin_icons::IconCache,
    /// Wartende Rechte-Nachfragen; gezeigt wird nur die vorderste.
    pub prompts: VecDeque<PromptRequest>,
    /// Offene Dialoge der Plug-ins (öffnen, ersetzen, schließen; gezeichnet in [`Plugins::frame`]).
    pub dialogs: Vec<OpenPluginDialog>,
    /// Der offene Einstellungsdialog eines Plug-ins (aus dem Fenster „Zusatzmodule“; gezeichnet
    /// in [`show`], siehe [`crate::plugin_settings`]).
    pub settings: Option<crate::plugin_settings::SettingsDialog>,
    /// Parameter des aktiven Dokuments für die Formeln der Dialoge (legt [`show`] in jedem Bild
    /// mit offenem Dialog bereit).
    pub dialog_scope: planora_feature::ParamScope,
    /// Im aktiven Tab ist eine Skizze offen: „Im Modell wählen“ ist dann gesperrt.
    pub sketch_open: bool,
    /// Der Plug-in-Dialog (Plug-in, Dialog-Id) im Hauptfenster, in den der Nutzer zuletzt geklickt
    /// hat: ihm gehören Kopieren, Ausschneiden und Einfügen, solange kein Textfeld und keine
    /// Plug-in-Fläche die Tastatur hat (von `show_dialogs` je Bild nachgeführt).
    pub dialog_focus: Option<(String, String)>,
    /// Texte, die Plug-ins in die Zwischenablage des Systems schreiben wollen (`ctx.copy_text` in
    /// [`Plugins::frame`]).
    clipboard_out: Vec<String>,
    pub net_jobs: Vec<NetJob>,
    pub banners: Vec<FailureBanner>,
    /// Der Netzweg (Vorgabe [`default_fetch`]).
    pub fetch: NetFetch,
    /// Meldungen für die Statuszeile, noch nicht an einen Tab gegeben ([`show`]).
    messages: Vec<(Level, String)>,
    /// Verlauf, Statusmeldungen und Fortschrittsbalken aller Plug-ins (Statuszeile).
    pub status: crate::plugin_status::StatusLog,
    /// Die jüngste Meldung des letzten [`Plugins::update`] kam aus `ui.status`: [`show`] nimmt
    /// dann die ältere `ui.message` aus der Statuszeile (die jüngste gewinnt).
    status_newest: bool,
    /// Woher die jüngste Meldung aus `ui.status` kam (gilt mit `status_newest`, [`show`]).
    status_origin: MessageOrigin,
    /// Herkunft der Meldungen aus `ui.status`, die noch beim Host liegen: ihr Bereich in der
    /// Zählung [`PluginHost::pending_statuses`] ([`Plugins::note_origin`]); das nächste
    /// [`Plugins::update`] ordnet sie zu und leert die Liste.
    status_origins: Vec<(std::ops::Range<usize>, MessageOrigin)>,
    /// Im laufenden [`Plugins::update`] beendete Jobs (Plug-in, Id): Wartet ihr Ergebnis noch,
    /// bleibt ihr Balken stehen, sonst verschwindet er.
    ended_jobs: Vec<(String, u64)>,
    /// Zeit der Oberfläche im laufenden Bild (Sekunden; Zeitpunkt neuer Meldungen).
    now: f64,
    /// Die neueste Generation je Plug-in aus seinen Ereignissen: ältere Nachfragen und Aufträge
    /// gehören zu einer beendeten Instanz.
    generations: BTreeMap<String, u64>,
    /// Das Paket im Installationsdialog (gezeichnet in [`Plugins::frame`]).
    pub install: Option<InstallOffer>,
    /// Ein Paket wird gerade gelesen ([`Plugins::read_package`]): Paket und Pfad oder ein Fehler.
    reading: Option<Job<Result<(Package, PathBuf), String>>>,
    /// Belegung der eigenen Datenordner (Daten, Zwischenspeicher) je Plug-in, im Hintergrund
    /// gezählt ([`Plugins::request_usage`]); die Verwaltung zeigt nur diesen Stand.
    data_usage: BTreeMap<String, (u64, u64)>,
    /// Laufende Zählungen (nach „Zwischenspeicher leeren“ mit dessen Fehler).
    usage_jobs: Vec<UsageJob>,
    /// Zählt Änderungen, nach denen die gezeigte Belegung veraltet sein kann (Installieren,
    /// Ein- und Ausschalten, Entfernen): das Fenster zählt dann neu (E5-021).
    usage_epoch: u64,
    /// Hinweis im Fenster „Zusatzmodule“ (Lesen, Installieren, Entfernen oder
    /// Speichern misslang); die nächste Handlung dort leert ihn.
    pub note: Option<String>,
    /// Der Netzweg für Repo-Links (Vorgabe [`default_repo_fetch`]; Tests setzen eine Nachbildung).
    pub repo_fetch: RepoFetch,
    /// Text im Feld „Repo-Link“ (Abschnitt „Plug-ins“).
    pub link_text: String,
    /// Update-Kanal (aus `config.update_channel`, je Bild in [`Plugins::frame`] übernommen).
    pub channel: Channel,
    /// „Holen“ läuft ([`Plugins::install_from_link`]).
    fetching: Option<Job<Result<Fetched, String>>>,
    /// Laufende Prüfungen auf Updates und Downloads gefundener Updates.
    checks: Vec<CheckJob>,
    downloads: Vec<DownloadJob>,
    /// Die laufende Prüfung kam vom Nutzer: Fehler und „kein Update“ in [`Plugins::note`].
    manual_check: bool,
    updates: Vec<PluginUpdate>,
    /// Geladene, geprüfte Pakete der Updates (Kennung → Paket).
    update_packages: BTreeMap<String, Package>,
    /// Kennung des Plug-ins im Aktualisieren-Dialog.
    pub update_dialog: Option<String>,
    /// Der Hinweis „Für N Plug-ins gibt es Updates.“ ist zu zeigen (bis „Anzeigen“ oder
    /// „Schließen“).
    notice: bool,
    /// „Anzeigen“ gedrückt: das Programm öffnet das Fenster „Zusatzmodule“
    /// ([`Plugins::take_show_window`]).
    show_window: bool,
    /// Herkunft der vom Nutzer installierten Plug-ins mit `herkunft.json` (Kennung → Herkunft).
    provenance: BTreeMap<String, Provenance>,
    /// `config` wurde außerhalb von [`Plugins::frame`] geändert (Zeitpunkt der Prüfung): beim
    /// nächsten Bild speichern.
    config_dirty: bool,
    /// Der Plug-in-Katalog (Zwischenspeicher in `plugin-cache/katalog/`; ohne Fundorte keiner).
    pub catalog: Catalog,
    /// Das laufende „Holen“ geht auf einen Eintrag des Katalogs ([`Plugins::install_from_catalog`]).
    fetch_from_catalog: bool,
    /// Zuletzt im Fenster gezeigter Katalog: sein Stand ([`Catalog::generation`]) und der Eintrag
    /// in den Details (Kennung, Repo-Adresse), falls einer gezeigt war ([`Plugins::settled`]).
    catalog_shown: Option<(u64, Option<(String, String)>)>,
    /// Die Dokument-Dienste der Plug-ins (gemeinsamer Stand mit dem Host, Ereignisse).
    pub document: crate::plugin_document::PluginDocument,
    /// Wartende Datei-Dialoge der Plug-ins; gezeigt wird nur der vorderste.
    pub file_requests: VecDeque<FileRequest>,
    /// Stand der Nachfrage zu `fs-folder` (gewählter Ordner, Haken „auch schreiben“).
    pub folder_ask: FolderAsk,
    /// Fertige Jobs in der Reihenfolge ihres Endes, noch nicht an `on-job` zugestellt
    /// ([`deliver_jobs`]; zurückgestellt, solange ihr Plug-in einen langen Schritt offen hat).
    finished_jobs: VecDeque<FinishedJob>,
    /// Seit dem letzten Bild kam Fortschritt oder das Ende eines Jobs (der Balken in der
    /// Statuszeile änderte sich). Die Statuszeile ist dann schon gezeichnet ([`show`] läuft nach
    /// den Feldern): ohne neues Bild bliebe der alte Balken bis zur nächsten Eingabe stehen.
    jobs_moved: bool,
    /// Gemerkte Entwicklungsordner, die sich nicht laden ließen (Ordner, Grund): sie stehen als
    /// Eintrag mit Grund in der Verwaltung und bleiben gemerkt („Neu laden“ versucht es wieder).
    dev_failures: Vec<(PathBuf, String)>,
    /// Dateiüberwachung der Entwicklungs-Plug-ins („Bei Änderung neu laden“).
    dev_watch: crate::plugin_watch::DevWatch,
    /// Die Uhr der Dateiüberwachung in [`Plugins::frame`] (Vorgabe `Instant::now`; Tests
    /// setzen eine eigene, um [`crate::plugin_watch::POLL`] und `SETTLE` nicht abzuwarten).
    pub dev_clock: fn() -> std::time::Instant,
    /// Das Protokoll je Plug-in (Zustandsschlüssel; nur im Speicher, Task 14).
    pub log: crate::plugin_log::PluginLog,
    /// Die offenen Protokollfenster, je Plug-in eins ([`crate::plugin_log_window`]).
    pub log_windows: Vec<crate::plugin_log_window::LogWindow>,
}

impl Default for Plugins {
    fn default() -> Self {
        Plugins::empty()
    }
}

/// Der gespeicherte Zustand aller Plug-ins aus der Konfiguration.
pub fn states_from_config(config: &Config) -> BTreeMap<String, PluginState> {
    config
        .plugins
        .iter()
        .map(|(id, c)| {
            (
                id.clone(),
                PluginState {
                    enabled: c.enabled,
                    rights: rights_with_folder(c),
                    author: c.author.clone(),
                    net_hosts: c.net_hosts.clone(),
                    source: c.source.clone(),
                    settings: c.settings.clone(),
                },
            )
        })
        .collect()
}

/// Die gespeicherten Rechte eines Plug-ins: ein „erlaubt“ für `fs-folder` gilt nur mit Ordner
/// (sonst wird wieder gefragt).
fn rights_with_folder(c: &PluginConfig) -> BTreeMap<String, String> {
    let mut rights = c.rights.clone();
    let id = Right::FsFolder.id();
    if c.folder.is_none() && rights.get(id).is_some_and(|g| g == "allowed") {
        rights.remove(id);
    }
    rights
}

/// Die Ordner aus der Konfiguration (nur zu einem erlaubten `fs-folder`) in den Stand der Dienste.
fn load_folders(config: &Config, files: &FilesShared) {
    for (id, c) in &config.plugins {
        if let Some(root) = &c.folder
            && c.rights
                .get(Right::FsFolder.id())
                .is_some_and(|g| g == "allowed")
        {
            files.set_folder(
                id,
                FolderGrant {
                    root: root.clone(),
                    write: c.folder_write,
                    saved: true,
                },
            );
        }
    }
}

/// Schreibt den Zustand des Hosts nach `config.plugins` (Plug-ins mit Vorgabewerten fallen weg;
/// die Einstellungen, auch ausgeschalteter Plug-ins, bleiben),
/// mit dem freigegebenen Ordner, solange `fs-folder` erlaubt ist; ein gespeicherter Ordner ohne
/// Erlaubnis fällt auch aus `files` weg.
pub fn write_states(host: &PluginHost, files: &FilesShared, config: &mut Config) {
    config.plugins = host
        .plugin_states()
        .into_iter()
        .map(|(id, s)| {
            let allowed = s
                .rights
                .get(Right::FsFolder.id())
                .is_some_and(|g| g == "allowed");
            let grant = files.folder(&id).filter(|g| g.saved);
            if grant.is_some() && !allowed {
                files.clear_folder(&id);
            }
            let grant = grant.filter(|_| allowed);
            (
                id,
                PluginConfig {
                    enabled: s.enabled,
                    rights: s.rights,
                    author: s.author,
                    net_hosts: s.net_hosts,
                    source: s.source,
                    folder: grant.as_ref().map(|g| g.root.clone()),
                    folder_write: grant.is_some_and(|g| g.write),
                    settings: s.settings,
                },
            )
        })
        .collect();
}

/// Liest das Paket `path` (im Arbeitsthread eines [`Job`]); ein zu großes wird gar nicht erst
/// gelesen.
fn read_package_file(path: &Path) -> Result<Package, String> {
    let failed = |e: String| tr!("plugin-package-read-failed", error = e);
    let size = std::fs::metadata(path)
        .map_err(|e| failed(e.to_string()))?
        .len();
    if size > MAX_PACKAGE {
        return Err(failed(planora_plugin_host::texts::coded(
            &PackageError::TooLarge,
        )));
    }
    let data = std::fs::read(path).map_err(|e| failed(e.to_string()))?;
    Package::read(&data).map_err(|e| failed(planora_plugin_host::texts::coded(&e)))
}

/// Fehlertext, wenn ein Auftrag zum Repo-Link verloren ging.
fn aborted() -> String {
    tr!(
        "plugin-link-network",
        detail = tr!("plugin-package-read-aborted")
    )
}

/// Die Antwort auf eine Rechte-Nachfrage im Protokoll („erlaubt“, „nur diesmal“, „abgelehnt“).
pub fn answer_text(a: Answer) -> String {
    match a {
        Answer::Allow => tr!("plugin-log-answer-allow"),
        Answer::Once => tr!("plugin-log-answer-once"),
        Answer::Deny => tr!("plugin-log-answer-deny"),
    }
}

/// Der Anzeigename eines Plug-ins (aus dem Manifest des aktiven Fundorts, sonst die Kennung).
pub fn entry_name(e: &PluginEntry) -> String {
    e.active
        .or(if e.found.is_empty() { None } else { Some(0) })
        .map_or_else(|| e.id.clone(), |a| e.found[a].manifest.name.clone())
}

/// Ein Befehl im Menü „Zusatzmodule“: (Befehl, Beschriftung, angemeldeter Arbeitsbereich).
type AddinCommand = (String, String, Option<String>);

impl Plugins {
    /// Plug-ins aus den Fundorten `places`; startet alle eingeschalteten im Hintergrund (mit der
    /// Sprache des Programms und dem Stand aus `config.plugins`).
    pub fn new(places: Places, config: &Config) -> Plugins {
        let catalog_dir = places.cache.join("katalog");
        let mut host = PluginHost::new(places);
        // Umgebung vor dem Start: `host-info` stimmt ab dem ersten `init`.
        host.set_environment(environment(config.dark()));
        let states = states_from_config(config);
        host.start_all(&states);
        // Ohne Pfade (siehe `diag`): fehlt im Protokoll ein Plug-in, steht hier, was der Start sah.
        let entries = host.entries();
        let installed = entries
            .iter()
            .filter(|e| e.found.iter().any(|f| f.origin == Origin::User))
            .count();
        let off = entries
            .iter()
            .filter(|e| states.get(&e.state_key()).is_some_and(|s| !s.enabled))
            .count();
        diag::info(&format!(
            "Plug-ins found: {} (installed: {installed}, switched off: {off})",
            entries.len()
        ));
        let mut plugins = Plugins::with_host(host);
        load_folders(config, &plugins.document.files);
        plugins.channel = channel_of(config);
        plugins.catalog = Catalog::new(catalog_dir);
        // Entwicklermodus: alle gemerkten Ordner laden; was nicht geht, steht als Eintrag mit
        // Grund in der Verwaltung (kein Abbruch, der Ordner bleibt gemerkt).
        if config.plugin_dev.enabled {
            plugins.load_dev_dirs(&config.plugin_dev.folders);
        }
        plugins
    }

    /// Ohne Fundorte und ohne Plug-ins (Vorgabe des [`Workspace`], damit Tests nie die echten
    /// Ordner lesen).
    pub fn empty() -> Plugins {
        Plugins::with_host(PluginHost::new(Places {
            bundled: Vec::new(),
            user: PathBuf::new(),
            cache: PathBuf::new(),
        }))
    }

    fn with_host(host: PluginHost) -> Plugins {
        let mut plugins = Plugins {
            host,
            icons: Default::default(),
            prompts: VecDeque::new(),
            settings: None,
            dialogs: Vec::new(),
            dialog_scope: planora_feature::ParamScope::default(),
            sketch_open: false,
            dialog_focus: None,
            clipboard_out: Vec::new(),
            net_jobs: Vec::new(),
            banners: Vec::new(),
            fetch: default_fetch,
            messages: Vec::new(),
            status: Default::default(),
            status_newest: false,
            status_origin: MessageOrigin::Active,
            status_origins: Vec::new(),
            ended_jobs: Vec::new(),
            now: 0.0,
            generations: BTreeMap::new(),
            install: None,
            reading: None,
            data_usage: BTreeMap::new(),
            usage_jobs: Vec::new(),
            usage_epoch: 0,
            note: None,
            repo_fetch: default_repo_fetch,
            link_text: String::new(),
            channel: Channel::Stable,
            fetching: None,
            checks: Vec::new(),
            downloads: Vec::new(),
            manual_check: false,
            updates: Vec::new(),
            update_packages: BTreeMap::new(),
            update_dialog: None,
            notice: false,
            show_window: false,
            provenance: BTreeMap::new(),
            config_dirty: false,
            catalog: Catalog::new(PathBuf::new()),
            fetch_from_catalog: false,
            catalog_shown: None,
            document: Default::default(),
            file_requests: VecDeque::new(),
            folder_ask: FolderAsk::default(),
            finished_jobs: VecDeque::new(),
            jobs_moved: false,
            dev_failures: Vec::new(),
            dev_watch: crate::plugin_watch::DevWatch::new(),
            dev_clock: std::time::Instant::now,
            log: crate::plugin_log::PluginLog::default(),
            log_windows: Vec::new(),
        };
        let services = plugins.document.services();
        plugins.host.set_services(Box::new(services));
        // Jobs lesen Dateigriffe über denselben Stand (aus ihren eigenen Fäden).
        plugins
            .host
            .set_job_files(std::sync::Arc::new(plugins.document.files.clone()));
        plugins.refresh_provenance();
        plugins
    }

    /// Liest `herkunft.json` der vom Nutzer installierten Plug-ins neu (nach jedem Neusuchen).
    fn refresh_provenance(&mut self) {
        self.provenance = self
            .host
            .entries()
            .iter()
            .filter_map(|e| {
                let user = e.found.iter().find(|f| f.origin == Origin::User)?;
                Some((e.id.clone(), plugin_places::read_provenance(&user.dir)?))
            })
            .collect();
    }

    /// Der Repo-Link des vom Nutzer installierten Plug-ins `id` (aus `herkunft.json`).
    pub fn source_link(&self, id: &str) -> Option<RepoLink> {
        parse_repo_link(&self.provenance.get(id)?.link).ok()
    }

    /// Eine Warnung des Programms zu `plugin` in der Statuszeile (und im Verlauf der Meldungen).
    pub fn warn(&mut self, plugin: &str, text: String) {
        self.status.push(StatusEntry {
            plugin: plugin.to_string(),
            level: planora_plugin_host::runtime::StatusLevel::Warning,
            text,
            at: self.now,
            expires_s: crate::plugin_status::SHOWN_S as u32,
            button: None,
        });
        self.status_newest = true;
        self.status_origin = MessageOrigin::Active;
    }

    /// Der Anzeigename des Plug-ins `id` (die Kennung, wenn es unbekannt ist).
    pub fn plugin_name(&self, id: &str) -> String {
        self.entry(id).map_or_else(|| id.to_string(), entry_name)
    }

    /// Nimmt `id` die Zwischenablage an (`on-copy`, `on-cut`, `on-paste`)? Jedes Plug-in des
    /// Vertrags 0.5 exportiert sie, darum zählt nur, ob es **läuft** (`Running`); ein geladenes,
    /// angehaltenes, ausgefallenes oder abgeschaltetes Plug-in bekommt nichts.
    pub fn has_clipboard(&self, id: &str) -> bool {
        self.entry(id)
            .is_some_and(|e| e.state == EntryState::Running)
    }

    pub fn entry(&self, id: &str) -> Option<&PluginEntry> {
        self.host.entries().iter().find(|e| e.id == id)
    }

    /// Die Rechner aus dem Manifest des Plug-ins `id` (für die Nachfrage zu `net`).
    fn net_hosts(&self, id: &str) -> Vec<String> {
        self.entry(id)
            .and_then(|e| e.active.map(|a| e.found[a].manifest.net_hosts.clone()))
            .unwrap_or_default()
    }

    /// Holt die Ereignisse des Hosts ab und verteilt sie, holt fertige Netz-Aufträge ab und
    /// räumt Nachfragen, Dialoge und Aufträge beendeter Instanzen weg. `true`, wenn sich
    /// `config.plugins` geändert hat (dann speichern, siehe [`show`]).
    pub fn update(&mut self, config: &mut Config) -> bool {
        let mut changed = false;
        // Die Meldungen aus `ui.status` zählen wie in [`PluginHost::pending_statuses`].
        let origins = std::mem::take(&mut self.status_origins);
        let mut k = 0;
        for event in self.host.poll() {
            if matches!(event, HostEvent::Status { .. }) {
                self.status_origin = origins
                    .iter()
                    .find(|(r, _)| r.contains(&k))
                    .map_or(MessageOrigin::Active, |(_, o)| *o);
                k += 1;
            }
            changed |= self.handle(event, config);
        }
        // Fertige Jobs gehen erst in [`deliver_jobs`] an das Plug-in (mit Zugriff auf die Tabs).
        let finished = self.host.take_finished_jobs();
        self.hold_finished(finished);
        self.poll_net();
        self.prune();
        // Der Balken eines beendeten Jobs bleibt, solange sein Ergebnis noch wartet (E5-038);
        // er verschwindet mit der Zustellung ([`deliver_jobs`]).
        for (plugin, id) in std::mem::take(&mut self.ended_jobs) {
            if self
                .finished_jobs
                .iter()
                .any(|j| j.plugin == plugin && j.id == id)
            {
                self.status.job_waits(&plugin, id);
            } else {
                self.status.job_ended(&plugin, id);
            }
        }
        changed
    }

    /// Die Zählung der Meldungen aus `ui.status` beim Host vor einem Aufruf (für
    /// [`Plugins::note_origin`]).
    pub fn status_mark(&self) -> usize {
        self.host.pending_statuses()
    }

    /// Die Meldungen aus `ui.status` seit `mark` ([`Plugins::status_mark`]) kamen aus `origin`.
    /// Bei verschachtelten Aufrufen gilt die zuerst vermerkte (innere) Herkunft.
    pub fn note_origin(&mut self, mark: usize, origin: MessageOrigin) {
        let end = self.host.pending_statuses();
        if end > mark {
            self.status_origins.push((mark..end, origin));
        }
    }

    fn handle(&mut self, event: HostEvent, config: &mut Config) -> bool {
        match event {
            HostEvent::Message {
                plugin,
                level,
                text,
            } => {
                // Die Statuszeile zeigt je Bild nur die letzte Meldung; ins Protokoll kommt jede.
                let line = format!("Plug-in {plugin}: {text}");
                match level {
                    Level::Info => diag::info(&line),
                    Level::Warning => diag::warn(&line),
                    Level::Error => diag::fehler(&line),
                }
                // Fehlermeldungen des Plug-ins stehen auch in seinem Protokoll.
                if level == Level::Error {
                    self.log_push(&plugin, level, LogKind::Error, text.clone());
                }
                let name = self.plugin_name(&plugin);
                let text = tr!("plugin-message", plugin = name, text = text);
                // Angezeigt über `state.message` ([`show`]), dazu in den Verlauf.
                self.status.push_message(StatusEntry {
                    plugin,
                    level: crate::plugin_status::level_of(level),
                    text: text.clone(),
                    at: self.now,
                    expires_s: 0,
                    button: None,
                });
                self.status_newest = false;
                self.messages.push((level, text));
            }
            HostEvent::Status { plugin, status } => {
                let name = self.plugin_name(&plugin);
                self.status.push(StatusEntry {
                    text: tr!("plugin-message", plugin = name, text = status.text),
                    plugin,
                    level: status.level,
                    at: self.now,
                    expires_s: status.expires_s,
                    button: status.button,
                });
                self.status_newest = true;
            }
            HostEvent::Progress {
                plugin,
                key,
                label,
                fraction,
            } => self.status.progress(&plugin, &key, label, fraction),
            HostEvent::ProgressDone { plugin, key } => self.status.progress_done(&plugin, &key),
            HostEvent::ClipboardWrite { text, .. } => self.clipboard_out.push(text),
            HostEvent::Log {
                plugin,
                level,
                text,
            } => self.log_push(&plugin, level, LogKind::Plugin, text),
            // Der Stacktrace eines Absturzes (nur Entwicklungs-Plug-ins): ins Protokoll des
            // Plug-ins (unter `dev/<id>`) und in die Protokolldatei (`log_push`).
            HostEvent::Trace { plugin, text } => {
                self.log_push(&plugin, Level::Error, LogKind::Trace, text)
            }
            HostEvent::OpenDialog { plugin, dialog } => {
                match self
                    .dialogs
                    .iter_mut()
                    .find(|d| d.plugin == plugin && d.spec.id == dialog.id)
                {
                    // Gleiche id: neue Felder, Werte gleicher Feld-id bleiben.
                    Some(open) => open.reopen(dialog),
                    None => self.dialogs.push(OpenPluginDialog::new(plugin, dialog)),
                }
            }
            HostEvent::ChooseFile {
                plugin,
                generation,
                request,
                mode,
                filters,
                suggested,
            } => {
                self.note_generation(&plugin, generation);
                // Beschriftungen der Filter aus den Sprachdateien des Plug-ins.
                let language = planora_i18n::current().id().to_string();
                let host = &self.host;
                let label = |key: &str| host.text(&plugin, &language, key);
                let r = FileRequest::new(
                    plugin.clone(),
                    generation,
                    request,
                    mode,
                    &filters,
                    &label,
                    &suggested,
                    crate::file_chooser::default_dir(),
                );
                self.file_requests.push_back(r);
            }
            HostEvent::CloseDialog { plugin, id } => {
                self.dialogs
                    .retain(|d| !(d.plugin == plugin && d.spec.id == id));
            }
            HostEvent::Ask {
                plugin,
                generation,
                request,
                right,
            } => {
                self.note_generation(&plugin, generation);
                let state_key = self.host.state_key(&plugin);
                self.prompts.push_back(PromptRequest {
                    plugin,
                    generation,
                    request,
                    right,
                    state_key,
                });
            }
            HostEvent::Net {
                plugin,
                generation,
                request,
                url,
            } => {
                self.note_generation(&plugin, generation);
                let fetch = self.fetch;
                // Genau die Adresse des Plug-ins (vom Host gegen das Manifest geprüft).
                let job = Job::spawn(move |_| fetch(&url));
                self.net_jobs.push((plugin, generation, request, job));
            }
            HostEvent::Failed {
                plugin,
                reason,
                kind,
            } => {
                let kind = match kind {
                    FailKind::Timeout => LogKind::Timeout,
                    FailKind::Crash => LogKind::Crash,
                    FailKind::Error => LogKind::Error,
                };
                // Abstürze schreibt `log_push` in die Protokolldatei, die übrigen wie bisher hier.
                if !kind.to_diag() {
                    diag::warn(&format!("Plug-in {plugin} failed: {reason}"));
                }
                self.log_push(&plugin, Level::Error, kind, reason);
                self.forget(&plugin);
                let stopped = self
                    .entry(&plugin)
                    .is_some_and(|e| e.state == EntryState::Stopped);
                match self.banners.iter_mut().find(|b| b.plugin == plugin) {
                    Some(b) => b.stopped = stopped,
                    None => self.banners.push(FailureBanner { plugin, stopped }),
                }
            }
            HostEvent::Changed => {
                self.sync_file_keys();
                self.sync_dev_folders(config);
                write_states(&self.host, &self.document.files, config);
                return true;
            }
            // Balken mit „Abbrechen“ in der Statuszeile; das Ergebnis stellt [`deliver_jobs`] zu.
            HostEvent::JobProgress {
                plugin,
                id,
                label,
                fraction,
                queued,
            } => {
                self.status
                    .job_progress(&plugin, id, label, fraction, queued);
                self.jobs_moved = true;
            }
            HostEvent::JobEnded { plugin, id } => {
                // Balken weg oder (Ergebnis wartet) stehen lassen: am Ende von `update`.
                self.ended_jobs.push((plugin, id));
                self.jobs_moved = true;
            }
        }
        false
    }

    /// Wie viele fertige Jobs noch auf die Zustellung warten.
    pub fn waiting_jobs(&self) -> usize {
        self.finished_jobs.len()
    }

    /// Die fertigen Jobs, die noch auf die Zustellung warten (in der Reihenfolge ihres Endes).
    pub fn waiting(&self) -> impl Iterator<Item = &FinishedJob> {
        self.finished_jobs.iter()
    }

    /// Reiht fertige Jobs zur Zustellung ein ([`deliver_jobs`]). Je Plug-in warten höchstens
    /// [`MAX_HELD_RESULTS`] Ergebnisse mit zusammen höchstens [`MAX_HELD_BYTES`] Bytes (E5-036,
    /// E5-046): darüber wird das älteste zu `cancelled` – zugestellt wird es weiter in seiner
    /// Reihenfolge, sobald es darf – und ins Protokoll des Plug-ins geschrieben. Eine Zeitgrenze
    /// gibt es nicht (Fusion bricht laufende Befehle auch nicht nach Zeit ab).
    pub fn hold_finished(&mut self, jobs: impl IntoIterator<Item = FinishedJob>) {
        let mut plugins = BTreeSet::new();
        for job in jobs {
            plugins.insert(job.plugin.clone());
            self.finished_jobs.push_back(job);
        }
        for plugin in plugins {
            self.limit_held(&plugin);
        }
    }

    /// Hält die Obergrenzen von [`Plugins::hold_finished`] für `plugin` ein.
    fn limit_held(&mut self, plugin: &str) {
        let held = |j: &FinishedJob| j.plugin == plugin && result_bytes(&j.outcome).is_some();
        loop {
            let (n, bytes) = self.finished_jobs.iter().filter(|j| held(j)).fold(
                (0usize, 0usize),
                |(n, b), j| {
                    let len = result_bytes(&j.outcome).unwrap_or(0);
                    (n + 1, b.saturating_add(len))
                },
            );
            if n <= MAX_HELD_RESULTS && bytes <= MAX_HELD_BYTES {
                return;
            }
            let Some(oldest) = self.finished_jobs.iter_mut().find(|j| held(j)) else {
                return;
            };
            oldest.outcome = JobOutcome::Cancelled;
            let text = tr!(
                "plugin-job-result-dropped",
                id = oldest.id.to_string(),
                count = MAX_HELD_RESULTS.to_string(),
                mib = (MAX_HELD_BYTES >> 20).to_string()
            );
            self.log_push(plugin, Level::Warning, LogKind::Plugin, text);
        }
    }

    /// Die neueste Generation (Instanz) des Plug-ins `id` aus seinen Ereignissen; 0 ohne Ereignis.
    pub fn generation(&self, id: &str) -> u64 {
        self.generations.get(id).copied().unwrap_or(0)
    }

    /// Merkt die neueste Generation eines Plug-ins; mit einer neuen fallen Nachfragen und
    /// Aufträge der alten weg.
    fn note_generation(&mut self, plugin: &str, generation: u64) {
        let newest = self.generations.entry(plugin.to_string()).or_insert(0);
        if generation > *newest {
            *newest = generation;
            self.prompts
                .retain(|p| p.plugin != plugin || p.generation >= generation);
            self.net_jobs
                .retain(|(p, g, _, _)| p != plugin || *g >= generation);
            self.file_requests
                .retain(|r| r.plugin != plugin || r.generation >= generation);
            // Griffe und ein Ordner „Nur diesmal“ gehörten der alten Instanz; offene Anhänge
            // nur, wenn sie einer älteren Generation gehören (die neue kann schon angehängt haben).
            self.document.files.forget_older(plugin, generation);
            // Die Antworten der alten Instanz auf `tooltip` gelten nicht mehr.
            self.document.canvas.forget_plugin_tooltips(plugin);
        }
    }

    /// Ein Eintrag im Protokoll des Plug-ins `id` (unter seinem Zustandsschlüssel); Einträge
    /// des Plug-ins, Abstürze und Aufrufstapel gehen dazu in die Protokolldatei.
    pub fn log_push(&mut self, id: &str, level: Level, kind: LogKind, text: String) {
        if kind.to_diag() {
            let line = match kind {
                LogKind::Crash => format!("Plug-in {id} crashed: {text}"),
                LogKind::Trace => format!("Plug-in {id} stack: {text}"),
                _ => format!("Plug-in {id}: {text}"),
            };
            match level {
                Level::Info => diag::info(&line),
                Level::Warning => diag::warn(&line),
                Level::Error => diag::fehler(&line),
            }
        }
        let key = self.host.state_key(id);
        self.log.push(&key, level, kind, text);
    }

    /// Protokolliert eine Rechte-Entscheidung (Recht und Antwort).
    fn log_right(&mut self, id: &str, right: Right, answer: &str) {
        let text = tr!("plugin-log-right", right = right.id(), answer = answer);
        self.log_push(id, Level::Info, LogKind::Right, text);
    }

    /// Vergisst Nachfragen, Dialoge und Netz-Aufträge des Plug-ins `plugin` (seine Instanz ist
    /// fort). Ein fallengelassener Auftrag bricht ab.
    fn forget(&mut self, plugin: &str) {
        self.prompts.retain(|p| p.plugin != plugin);
        self.dialogs.retain(|d| d.plugin != plugin);
        self.net_jobs.retain(|(p, ..)| p != plugin);
        self.file_requests.retain(|r| r.plugin != plugin);
        self.document.files.forget_instance(plugin);
        self.document.canvas.forget_plugin_tooltips(plugin);
        self.status.plugin_stopped(plugin);
    }

    /// Nachfragen und Dialoge gelten nur für laufende Plug-ins, Aufträge ebenso; Balken und
    /// Knöpfe im Verlauf auch.
    fn prune(&mut self) {
        let running: Vec<String> = self
            .host
            .entries()
            .iter()
            .filter(|e| e.state == EntryState::Running)
            .map(|e| e.id.clone())
            .collect();
        let alive = |id: &str| running.iter().any(|r| r == id);
        self.prompts.retain(|p| alive(&p.plugin));
        self.dialogs.retain(|d| alive(&d.plugin));
        self.net_jobs.retain(|(p, ..)| alive(p));
        self.file_requests.retain(|r| alive(&r.plugin));
        // Wartende Ergebnisse gehören der Instanz, die den Job gestartet hat (E5-037).
        let host = &self.host;
        self.finished_jobs
            .retain(|j| host.generation(&j.plugin) == Some(j.generation));
        for id in self.status.plugins() {
            if !alive(&id) {
                self.status.plugin_stopped(&id);
            }
        }
    }

    /// Fertige Netz-Aufträge an den Host (eine Antwort mit jedem Statuscode ist `Http`).
    fn poll_net(&mut self) {
        let mut i = 0;
        while i < self.net_jobs.len() {
            let result = match self.net_jobs[i].3.poll() {
                Poll::Pending => {
                    i += 1;
                    continue;
                }
                Poll::Ready(Ok((status, body))) => {
                    RequestResult::Http(HttpResponse { status, body })
                }
                Poll::Ready(Err(e)) => RequestResult::Failed(e),
                Poll::Lost => RequestResult::Failed("network request aborted".to_string()),
            };
            let (plugin, generation, request, _) = self.net_jobs.remove(i);
            self.host.net_result(&plugin, generation, request, result);
        }
    }

    /// Beantwortet die vorderste Nachfrage (der Host verwirft eine Antwort an eine beendete
    /// Instanz still). Gespeichert wird nach dem `Changed` beim nächsten [`Plugins::update`].
    ///
    /// Zu `fs-folder` gilt der Ordner aus [`Plugins::folder_ask`]: ohne gewählten Ordner bleiben
    /// „Erlauben“ und „Nur diesmal“ ohne Wirkung ([`Plugins::answer_folder`]).
    pub fn answer(&mut self, a: Answer) {
        if self
            .prompts
            .front()
            .is_some_and(|p| p.right == Right::FsFolder)
        {
            let (folder, write) = (self.folder_ask.folder.clone(), self.folder_ask.write);
            self.answer_folder(a, folder, write);
            return;
        }
        if let Some(p) = self.prompts.pop_front() {
            self.log_right(&p.plugin, p.right, &answer_text(a));
            self.host.answer(&p.plugin, p.generation, p.request, a);
        }
    }

    /// Beantwortet die vorderste Nachfrage zu `fs-folder` mit dem Ordner `folder` und dem Haken
    /// „auch schreiben“: „Erlauben“ merkt beides für die Konfiguration, „Nur diesmal“ nur für
    /// diese Instanz, „Ablehnen“ vergisst einen Ordner. Ohne Ordner wirken „Erlauben“ und „Nur
    /// diesmal“ nicht (die Nachfrage bleibt); ist die vorderste Nachfrage eine andere, nichts.
    pub fn answer_folder(&mut self, a: Answer, folder: Option<PathBuf>, write: bool) {
        let Some(p) = self.prompts.front().filter(|p| p.right == Right::FsFolder) else {
            return;
        };
        // Der Ordner gehört dem Stand der Instanz, die gefragt hat (`dev/<id>` getrennt von
        // `<id>`), festgehalten beim Eintreffen der Nachfrage.
        let key = p.state_key.clone();
        let files = &self.document.files;
        match (a, folder) {
            (Answer::Deny, _) => files.clear_folder(&key),
            (_, None) => return,
            (_, Some(root)) => {
                let root = std::path::absolute(&root).unwrap_or(root);
                files.set_folder(
                    &key,
                    FolderGrant {
                        root,
                        write,
                        saved: a == Answer::Allow,
                    },
                );
            }
        }
        self.folder_ask = FolderAsk::default();
        if let Some(p) = self.prompts.pop_front() {
            self.log_right(&p.plugin, p.right, &answer_text(a));
            self.host.answer(&p.plugin, p.generation, p.request, a);
        }
    }

    /// Nimmt die Entscheidung über `right` zurück (beim nächsten Gebrauch wird wieder gefragt);
    /// bei `fs-folder` fällt auch der Ordner weg. Gespeichert wird nach dem `Changed`.
    pub fn revoke(&mut self, id: &str, right: Right) {
        let mut hatte = self.host.has_decision(id, right);
        if right == Right::FsFolder {
            let key = self.host.state_key(id);
            hatte |= self.document.files.folder(&key).is_some();
            self.document.files.clear_folder(&key);
        }
        // Ohne gewährtes (oder abgelehntes) Recht gibt es nichts zurückzunehmen: kein Eintrag.
        if hatte {
            self.log_right(id, right, &tr!("plugin-log-answer-revoke"));
        }
        self.host.revoke(id, right);
    }

    /// Der für `fs-folder` freigegebene Ordner des Plug-ins `id` (gespeichert oder „Nur
    /// diesmal“).
    pub fn folder_grant(&self, id: &str) -> Option<FolderGrant> {
        self.document.files.folder(&self.host.state_key(id))
    }

    /// Der vorderste wartende Datei-Dialog.
    pub fn file_request(&self) -> Option<&FileRequest> {
        self.file_requests.front()
    }

    /// Beendet den vordersten Datei-Dialog: mit einer Datei bekommt das Plug-in einen neuen Griff
    /// (`file(griff)`), ohne `cancelled`. Gehört die Anfrage nicht mehr zur laufenden Instanz,
    /// wird kein Griff vergeben (der Host verwirft die Antwort).
    pub fn finish_file(&mut self, path: Option<PathBuf>) {
        let Some(r) = self.file_requests.pop_front() else {
            return;
        };
        let current = self.host.generation(&r.plugin) == Some(r.generation);
        let handle = path
            .filter(|_| current)
            .map(|p| self.document.files.register(&r.plugin, p, r.mode));
        self.host
            .file_chosen(&r.plugin, r.generation, r.request, handle);
    }

    /// Startet ein Plug-in neu; seine Nachfragen, Dialoge, Aufträge und seine Zeile der
    /// Fehlerleiste fallen weg.
    pub fn restart(&mut self, id: &str) {
        self.forget(id);
        self.banners.retain(|b| b.plugin != id);
        self.host.restart(id);
    }

    // -----------------------------------------------------------------------------------------
    // Entwicklermodus (Plug-ins Etappe 7, Task 12; wie „Skripts und Add-Ins“ in Fusion)
    // -----------------------------------------------------------------------------------------

    /// Schaltet den Entwicklermodus ein oder aus (`config.plugin_dev.enabled`). Ein lädt alle
    /// gemerkten Ordner, aus entlädt alle Entwicklungs-Plug-ins (ein installiertes derselben
    /// Kennung läuft wieder); die Ordner bleiben gemerkt. Gespeichert wird beim Aufrufer.
    pub fn set_dev_mode(&mut self, on: bool, config: &mut Config) {
        config.plugin_dev.enabled = on;
        if on {
            let folders = config.plugin_dev.folders.clone();
            self.load_dev_dirs(&folders);
        } else {
            for id in self.dev_ids() {
                self.forget(&id);
                self.banners.retain(|b| b.plugin != id);
                self.host.remove_dev(&id);
                self.dev_watch.untrack(&id);
            }
            self.dev_failures.clear();
        }
        self.sync_file_keys();
    }

    /// „Aus Ordner laden…“: nimmt den Ordner `chosen` in den Entwicklermodus (aufgelöst wie
    /// [`resolve_dev_dir`], auch aus dem Ordner der Kiste), lädt ihn und merkt den aufgelösten
    /// Pfad in `config.plugin_dev.folders` (nur den Pfad; ein Ordner derselben Kennung, den er
    /// ersetzt, fällt weg). Gibt die Kennung zurück; ohne Entwicklermodus oder bei einem Fehler
    /// den Grund, und nichts wird gemerkt.
    pub fn load_dev_folder(
        &mut self,
        chosen: PathBuf,
        config: &mut Config,
    ) -> Result<String, String> {
        if !config.plugin_dev.enabled {
            return Err(tr!("plugin-dev-mode-off"));
        }
        let dir = resolve_dev_dir(&chosen)?;
        let before = self.host.dev_dirs();
        // Der Stand vor dem Laden (L-E7-010).
        let vorher = crate::plugin_watch::file_stamp(&dir.join("plugin.wasm"));
        let id = self.host.add_dev(dir.clone())?;
        let after = self.host.dev_dirs();
        config
            .plugin_dev
            .folders
            .retain(|f| after.contains(f) || !before.contains(f));
        if !config.plugin_dev.folders.contains(&dir) {
            config.plugin_dev.folders.push(dir.clone());
        }
        self.dev_failures.retain(|(d, _)| *d != dir);
        // Die vorige Instanz (installiert oder ein älterer Stand) ist fort.
        self.forget(&id);
        self.banners.retain(|b| b.plugin != id);
        self.watch_dev(&id, vorher);
        self.sync_file_keys();
        Ok(id)
    }

    /// „Neu laden“ des Entwicklungs-Plug-ins `id`: wie [`Plugins::restart`] fallen Nachfragen,
    /// Dialoge, Aufträge und ein offener langer Schritt weg (es bleibt kein Verlaufsschritt), dann
    /// liest der Host das Manifest neu und startet neu. Wirkt nur auf Entwicklungs-Plug-ins.
    pub fn reload_dev(&mut self, id: &str) {
        if !self.dev_ids().iter().any(|d| d == id) {
            return;
        }
        self.forget(id);
        self.banners.retain(|b| b.plugin != id);
        let vorher = self.dev_stamp(id);
        self.host.reload(id);
        self.watch_dev(id, vorher);
        self.sync_file_keys();
    }

    /// Der Stand der `plugin.wasm` von `id` jetzt, vor dem Laden: was während des Ladens noch
    /// geschrieben wird, weicht davon ab und lädt noch einmal (L-E7-010).
    fn dev_stamp(&self, id: &str) -> Option<crate::plugin_watch::Stamp> {
        let wasm = self.dev_dir(id)?.join("plugin.wasm");
        crate::plugin_watch::file_stamp(&wasm)
    }

    /// Nimmt das Entwicklungs-Plug-in `id` in die Dateiüberwachung auf, mit dem Stand `vorher`
    /// der `plugin.wasm` (genommen, bevor das Laden begann).
    fn watch_dev(&mut self, id: &str, vorher: Option<crate::plugin_watch::Stamp>) {
        if let Some(dir) = self.dev_dir(id) {
            self.dev_watch.track(id, dir.join("plugin.wasm"), vorher);
        }
    }

    /// „Neu laden“ aller Entwicklungs-Plug-ins (Taste [`crate::keymap::Action::PluginReload`]);
    /// Ordner, die sich nicht laden ließen, werden noch einmal versucht. Ohne Entwicklermodus
    /// ist keins geladen: dann tut es nichts.
    pub fn reload_all_dev(&mut self) {
        for id in self.dev_ids() {
            self.reload_dev(&id);
        }
        let failed: Vec<PathBuf> = std::mem::take(&mut self.dev_failures)
            .into_iter()
            .map(|(d, _)| d)
            .collect();
        self.load_dev_dirs(&failed);
    }

    /// „Entfernen“ eines Entwicklungs-Plug-ins: es wird nur vergessen (nichts gelöscht, sein
    /// Stand unter `dev/<id>` bleibt); ein installiertes derselben Kennung läuft wieder.
    pub fn remove_dev_folder(&mut self, id: &str, config: &mut Config) {
        let dir = self.dev_dir(id);
        self.forget(id);
        self.banners.retain(|b| b.plugin != id);
        self.host.remove_dev(id);
        self.dev_watch.untrack(id);
        if let Some(dir) = dir {
            config.plugin_dev.folders.retain(|f| *f != dir);
        }
        self.sync_file_keys();
    }

    /// „Entfernen“ eines gemerkten Ordners, der sich nicht laden ließ: nur vergessen.
    pub fn forget_dev_failure(&mut self, dir: &Path, config: &mut Config) {
        self.dev_failures.retain(|(d, _)| d != dir);
        config.plugin_dev.folders.retain(|f| f != dir);
    }

    /// „Neu laden“ eines gemerkten Ordners, der sich nicht laden ließ: noch ein Versuch.
    pub fn retry_dev_failure(&mut self, dir: &Path) {
        self.load_dev_dirs(&[dir.to_path_buf()]);
    }

    /// Gemerkte Entwicklungsordner, die sich nicht laden ließen (Ordner, Grund).
    pub fn dev_failures(&self) -> &[(PathBuf, String)] {
        &self.dev_failures
    }

    /// Der Entwicklungsordner des Plug-ins `id` (wie gemerkt), falls es einen gibt.
    pub fn dev_dir(&self, id: &str) -> Option<PathBuf> {
        self.entry(id)?
            .found
            .iter()
            .find(|f| f.origin == Origin::Dev)
            .map(|f| f.dir.clone())
    }

    /// Gibt es zum Entwicklungs-Plug-in `id` dieselbe Kennung auch installiert (oder
    /// mitgeliefert)? Dann gilt der Hinweis „Eigene Daten, Einstellungen und Rechte; …“.
    pub fn dev_shares_id(&self, id: &str) -> bool {
        self.entry(id).is_some_and(|e| {
            e.found.iter().any(|f| f.origin == Origin::Dev)
                && e.found.iter().any(|f| f.origin != Origin::Dev)
        })
    }

    /// Die Kennungen aller Einträge mit Entwicklungsordner.
    fn dev_ids(&self) -> Vec<String> {
        self.host
            .entries()
            .iter()
            .filter(|e| e.found.iter().any(|f| f.origin == Origin::Dev))
            .map(|e| e.id.clone())
            .collect()
    }

    /// Lädt die Ordner `dirs` in den Entwicklermodus; ein Fehler kommt je Ordner als Eintrag mit
    /// Grund in [`Plugins::dev_failures`] (kein Abbruch).
    fn load_dev_dirs(&mut self, dirs: &[PathBuf]) {
        for dir in dirs {
            self.dev_failures.retain(|(d, _)| d != dir);
            let vorher = crate::plugin_watch::file_stamp(&dir.join("plugin.wasm"));
            match self.host.add_dev(dir.clone()) {
                Ok(id) => {
                    self.forget(&id);
                    self.banners.retain(|b| b.plugin != id);
                    self.watch_dev(&id, vorher);
                }
                Err(reason) => {
                    diag::warn(&format!(
                        "Development plug-in could not be loaded: {reason}"
                    ));
                    self.dev_failures.push((dir.clone(), reason));
                }
            }
        }
        self.sync_file_keys();
    }

    /// Sagt den Diensten, welche Kennungen gerade als Entwicklungs-Plug-in laufen (ihre
    /// Ordnerfreigabe liegt unter `dev/<id>`, Ruling 25).
    fn sync_file_keys(&self) {
        let keys = self
            .host
            .entries()
            .iter()
            .filter(|e| e.is_dev())
            .map(|e| (e.id.clone(), e.state_key()))
            .collect();
        self.document.files.set_dev_keys(keys);
    }

    /// Hat der Host einen Entwicklungsordner ersetzt (dieselbe Kennung nach einer geänderten
    /// Kennung im Manifest), fällt er auch aus den gemerkten Ordnern.
    fn sync_dev_folders(&self, config: &mut Config) {
        if !config.plugin_dev.enabled {
            return;
        }
        let dirs = self.host.dev_dirs();
        config
            .plugin_dev
            .folders
            .retain(|f| dirs.contains(f) || self.dev_failures.iter().any(|(d, _)| d == f));
    }

    /// Schaltet ein Plug-in ein oder aus; ausgeschaltet fallen seine Nachfragen, Dialoge und
    /// Aufträge weg. Gespeichert wird nach dem `Changed` beim nächsten [`Plugins::update`].
    pub fn set_enabled(&mut self, id: &str, on: bool) {
        if !on {
            self.forget(id);
        }
        self.host.set_enabled(id, on);
        self.usage_epoch += 1;
    }

    /// Der Stand der Belegungsanzeige: ändert er sich, ist die gezählte Belegung veraltet.
    pub fn usage_epoch(&self) -> u64 {
        self.usage_epoch
    }

    /// Holt für den Katalogeintrag `entry` im Hintergrund die neueste Version und die verlangten
    /// Rechte aus seinem Repo (K-003; [`Catalog::request_details`]).
    pub fn request_catalog_details(&mut self, entry: &CatalogEntry) {
        let (fetch, channel) = (self.repo_fetch, self.channel);
        self.catalog.request_details(entry, fetch, channel);
    }

    /// Das Fenster hat den Katalog gezeigt, mit `entry` in den Details (oder ohne Eintrag): holt
    /// dessen Details ([`Plugins::request_catalog_details`]) und merkt sich, was gezeigt war.
    pub fn catalog_shown(&mut self, entry: Option<&CatalogEntry>) {
        if let Some(e) = entry {
            self.request_catalog_details(e);
        }
        let key = entry.map(|e| (e.id.clone(), e.repo.web_url()));
        self.catalog_shown = Some((self.catalog.generation(), key));
    }

    /// Fester Ruhezustand für Tests: Der Katalog ist geladen (kein Holen läuft) und vom Fenster
    /// in diesem Stand gezeigt, die Details des gezeigten Eintrags sind da (oder es war keiner
    /// gezeigt), und weder „Holen“ noch eine Prüfung auf Updates läuft.
    #[doc(hidden)]
    pub fn settled(&self) -> bool {
        let shown = self
            .catalog_shown
            .as_ref()
            .is_some_and(|(generation, key)| {
                *generation == self.catalog.generation()
                    && key.as_ref().is_none_or(|(id, repo)| {
                        matches!(
                            self.catalog.detail(id, repo),
                            Some(Detail::Known(_) | Detail::Unavailable(_))
                        )
                    })
            });
        shown
            && !self.catalog.is_loading()
            && !self.catalog.is_loading_details()
            && !self.is_fetching()
            && !self.is_checking()
    }

    /// Liest das Paket `path` im Hintergrund; ist es gelesen, erscheint der Installationsdialog
    /// (ein Fehler steht in [`Plugins::note`]). Ein noch laufendes Lesen wird verworfen.
    pub fn read_package(&mut self, path: PathBuf) {
        self.note = None;
        self.install = None;
        self.reading = Some(Job::spawn(move |_| {
            read_package_file(&path).map(|pkg| (pkg, path))
        }));
    }

    /// Wird gerade ein Paket gelesen?
    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Bietet ein fertig gelesenes Paket im Installationsdialog an; `source` ist die Herkunft für
    /// die Anzeige (Pfad der Datei, später der Repo-Link). Gibt es die Kennung schon, fragt der
    /// Dialog nach dem Ersetzen (mit der Version des laufenden, sonst des ersten Fundorts).
    /// Je verlangtem Recht steht im Dialog, was nach dem Installieren gilt
    /// ([`Rights::carry_over`] gegen den laufenden Fundort; neu installiert: nichts). Aus einer
    /// Datei (ohne Herkunft); über den Repo-Link siehe [`Plugins::offer_install_from`].
    pub fn offer_install(&mut self, package: Package, source: Option<String>) {
        self.offer_install_from(package, source, None);
    }

    /// Lehnt ein Paket mit fremdem `api` ab: Meldung in [`Plugins::note`], `true`.
    fn reject_incompatible(&mut self, package: &Package) -> bool {
        let Some(text) = plugin_places::api_incompatible(&package.manifest.api) else {
            return false;
        };
        self.note = Some(text);
        true
    }

    /// Wie [`Plugins::offer_install`], mit der Herkunft `provenance` (über den Repo-Link geholt):
    /// Rechte bleiben nur bei gleicher Herkunft ([`Source`]).
    pub fn offer_install_from(
        &mut self,
        package: Package,
        source: Option<String>,
        provenance: Option<Provenance>,
    ) {
        // Fremde Fassung der Schnittstelle: gar nicht erst anbieten.
        if self.reject_incompatible(&package) {
            return;
        }
        let new_source = provenance
            .as_ref()
            .map_or(Source::File, |p| Source::link(&p.link));
        let existing = self
            .entry(&package.manifest.id)
            .filter(|e| !e.found.is_empty());
        let replaces = self.existing_version(&package.manifest.id);
        // Älter als die mitgelieferte Version: der Dialog warnt (auch über den Repo-Link).
        let older_than_bundled =
            self.older_than_bundled(&package.manifest.id, &package.manifest.version);
        let carried = existing.map_or_else(Rights::default, |e| {
            let old = e
                .active
                .map(|a| (&e.found[a].manifest, e.found[a].source()));
            e.rights.carry_over(
                old.as_ref().map(|(m, s)| (*m, s)),
                &package.manifest,
                &new_source,
            )
        });
        let grants = package
            .manifest
            .rights
            .iter()
            .map(|&r| (r, carried.state(r)))
            .collect();
        let available = package
            .manifest
            .rights
            .iter()
            .copied()
            .filter(|&r| self.host.right_available(r))
            .collect();
        self.install = Some(InstallOffer {
            package,
            source,
            replaces,
            older_than_bundled,
            grants,
            provenance,
            available,
        });
    }

    /// Die Version, die bei der Kennung `id` gerade gilt (die des laufenden, sonst des ersten
    /// Fundorts); `None`, wenn es sie nicht gibt.
    fn existing_version(&self, id: &str) -> Option<String> {
        let e = self.entry(id).filter(|e| !e.found.is_empty())?;
        Some(e.found[e.active.unwrap_or(0)].manifest.version.to_string())
    }

    /// Die mitgelieferte Version von `id`, wenn `version` älter ist (Herabstufen unter die
    /// mitgelieferte Fassung); sonst `None`.
    fn older_than_bundled(&self, id: &str, version: &semver::Version) -> Option<String> {
        let e = self.entry(id)?;
        let bundled = e.found.iter().find(|f| f.origin == Origin::Bundled)?;
        (*version < bundled.manifest.version).then(|| bundled.manifest.version.to_string())
    }

    /// Installiert das angebotene Paket für den Nutzer und sucht die Fundorte neu
    /// ([`PluginHost::rescan`] mit dem Stand aus `config`): ein neues Plug-in startet ohne
    /// Neustart. Gibt es die Kennung noch nicht, beginnt es ohne Rechte (ein alter Eintrag in
    /// `config.plugins` fällt weg); ersetzt es eine vorhandene, bleiben Rechte nur nach
    /// [`Rights::carry_over`], und es startet neu, auch bei gleicher Version
    /// ([`PluginHost::replaced`]). `false` (Hinweis in [`Plugins::note`]), wenn es misslang;
    /// ohne Angebot nichts.
    /// Über den Repo-Link geholt, kommt `herkunft.json` dazu. Danach steht der Stand gleich in
    /// `config.plugins` (keine veralteten Rechte, auch nicht für ein Bild).
    pub fn install_offered(&mut self, config: &mut Config) -> bool {
        let Some(offer) = self.install.take() else {
            return false;
        };
        // Hat sich der vorhandene Stand seit dem Angebot geändert (anderes Paket eingespielt oder
        // entfernt), stimmt die Frage „A ersetzen durch B?“ nicht mehr: neu fragen statt installieren.
        if self.existing_version(&offer.package.manifest.id) != offer.replaces {
            self.offer_install_from(offer.package, offer.source, offer.provenance);
            return false;
        }
        self.install_package(&offer.package, offer.provenance.as_ref(), config)
    }

    /// Gemeinsamer Teil von [`Plugins::install_offered`] und [`Plugins::apply_update`].
    fn install_package(
        &mut self,
        package: &Package,
        provenance: Option<&Provenance>,
        config: &mut Config,
    ) -> bool {
        self.note = None;
        let id = package.manifest.id.clone();
        let entry = self.entry(&id);
        // Läuft eine Entwicklungskopie derselben Kennung, bleibt sie, wie sie ist: kein Neustart,
        // keine Rechte-Übernahme (der installierte Stand gleicht seine Rechte beim Zurückwechseln
        // über den gespeicherten Autor und die Herkunft ab).
        let dev_running = entry.is_some_and(|e| e.is_dev());
        // Neu ist die Installation, wenn es außer einem Entwicklungsordner keinen Fundort gibt.
        let fresh = !entry.is_some_and(|e| e.found.iter().any(|f| f.origin != Origin::Dev));
        let old = entry
            .filter(|_| !dev_running)
            .and_then(|e| e.active.map(|a| e.found[a].clone()));
        if let Err(e) = plugin_places::install(self.host.places(), package, provenance) {
            self.note = Some(tr!("plugin-install-failed", error = e.to_string()));
            return false;
        }
        // Ein alter Ordner, der sich nicht löschen ließ, kostet die Installation nicht.
        if let Some(left) = plugin_places::stale_old(self.host.places(), &id) {
            diag::warn(&format!(
                "Plug-in {id}: old folder could not be removed: {}",
                left.display()
            ));
        }
        if fresh {
            config.plugins.remove(&id);
            self.host.forget_state(&id);
            self.document.files.clear_folder(&id);
        }
        // Eine laufende Entwicklungskopie derselben Kennung bleibt, wie sie ist (Dialoge,
        // Nachfragen, lange Schritte).
        if !dev_running {
            self.forget(&id);
        }
        self.host.rescan(&states_from_config(config));
        // Eine frühere Ablehnung dieser Kennung im Katalog gilt nicht mehr (E5-009).
        self.catalog.clear_incompatible(&id);
        self.usage_epoch += 1;
        if !fresh && !dev_running {
            self.host.replaced(&id, old.as_ref());
        }
        write_states(&self.host, &self.document.files, config);
        self.drop_update(&id);
        self.refresh_provenance();
        true
    }

    /// Entfernt das vom Nutzer installierte Plug-in `id` mit seinem ganzen gespeicherten Stand
    /// (`config.plugins[id]`, Rechte und Schalter) und sucht die Fundorte neu; ein
    /// mitgeliefertes derselben Kennung läuft danach ohne Rechte. `false` (Hinweis in
    /// [`Plugins::note`]), wenn es misslang.
    pub fn remove(&mut self, id: &str, config: &mut Config) -> bool {
        self.note = None;
        // Beendet die Instanz und löscht auch den eigenen Datenordner (ein Update behält ihn).
        if let Err(e) = self.host.uninstall(id) {
            self.note = Some(tr!("plugin-remove-failed", error = e.to_string()));
            return false;
        }
        self.data_usage.remove(id);
        self.usage_jobs.retain(|(p, _)| p != id);
        self.usage_epoch += 1;
        // Das Protokoll des entfernten Plug-ins (Schlüssel `<id>`, nicht der der Entwicklungskopie
        // `dev/<id>`) gehört zu ihm und geht mit.
        self.log.clear(id);
        config.plugins.remove(id);
        self.host.forget_state(id);
        // Nur der Ordner des installierten (`<id>`); der einer Entwicklungskopie (`dev/<id>`)
        // bleibt (Ruling 25).
        self.document.files.clear_folder(id);
        // Läuft eine Entwicklungskopie derselben Kennung weiter, behält sie Dateigriffe,
        // Nachfragen und Hinweise.
        if !self.host.entries().iter().any(|e| e.id == id && e.is_dev()) {
            self.forget(id);
            self.banners.retain(|b| b.plugin != id);
        }
        self.host.rescan(&states_from_config(config));
        self.drop_update(id);
        self.refresh_provenance();
        true
    }

    /// „Holen“: prüft den Link (ein ungültiger steht gleich in [`Plugins::note`]) und holt im
    /// Hintergrund das neueste Release im Kanal samt Paket; dann erscheint der
    /// Installationsdialog (Quelle: der Link), ein Fehler steht in [`Plugins::note`]. Ein noch
    /// laufendes Holen wird verworfen.
    pub fn install_from_link(&mut self, text: &str) {
        self.fetch_from_catalog = false;
        self.start_fetch(text, None);
    }

    /// Wie [`Plugins::install_from_link`] für einen Eintrag des Katalogs: dieselbe Adresse
    /// (`repo.web_url()`), in der Herkunft aber als „aus dem Katalog“ vermerkt. Das Paket muss
    /// die Kennung des Eintrags tragen, sonst gibt es nur einen Hinweis.
    pub fn install_from_catalog(&mut self, entry: &CatalogEntry) {
        self.fetch_from_catalog = true;
        self.note = None;
        self.install = None;
        self.fetching = None;
        // Haben die Details das Paket schon geholt, wird es nicht noch einmal heruntergeladen.
        if let Some(f) = self
            .catalog
            .fetched(&entry.id, &entry.repo.web_url())
            .cloned()
        {
            self.finish_fetch(f);
            return;
        }
        self.start_fetch(&entry.repo.web_url(), Some(entry.id.clone()));
    }

    /// `expected_id`: Kennung, die das geholte Paket tragen muss.
    fn start_fetch(&mut self, text: &str, expected_id: Option<String>) {
        self.note = None;
        self.install = None;
        self.fetching = None;
        let link = match parse_repo_link(text) {
            Ok(l) => l,
            Err(e) => {
                self.note = Some(e);
                return;
            }
        };
        let (fetch, channel) = (self.repo_fetch, self.channel);
        self.fetching = Some(Job::spawn(move |_| {
            plugin_repo::fetch_for_install(fetch, link, channel, expected_id.as_deref())
        }));
    }

    /// Liegt ein Fenster davor, das Esc selbst liest (Rechte-Nachfrage, Dateiwahl, Installieren,
    /// Aktualisieren, Einstellungen eines Plug-ins)?
    pub(crate) fn takes_escape(&self) -> bool {
        !self.prompts.is_empty()
            || !self.file_requests.is_empty()
            || self.install.is_some()
            || self.update_dialog.is_some()
            || self.settings.is_some()
    }

    /// Läuft „Holen“?
    pub fn is_fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// „Abbrechen“ beim Holen: das Ergebnis wird verworfen.
    pub fn cancel_fetch(&mut self) {
        self.fetching = None;
    }

    /// Holt das Ergebnis von „Holen“ ab.
    fn poll_fetching(&mut self) {
        let Some(job) = &self.fetching else {
            return;
        };
        let result = match job.poll() {
            Poll::Pending => return,
            Poll::Ready(r) => r,
            Poll::Lost => Err(aborted()),
        };
        self.fetching = None;
        match result {
            Ok(f) => self.finish_fetch(f),
            Err(e) => self.note = Some(e),
        }
    }

    /// Ein geholtes Paket: bei Ablehnung merkt die Katalogzeile die Meldung, sonst folgt der
    /// Installationsdialog.
    fn finish_fetch(&mut self, f: Fetched) {
        if self.fetch_from_catalog
            && let Some(text) = plugin_places::api_incompatible(&f.package.manifest.api)
        {
            // Der Katalog kennt das `api` erst jetzt: die Zeile merkt sich die Ablehnung.
            self.catalog.mark_incompatible(
                &f.package.manifest.id,
                &f.package.manifest.version.to_string(),
                text,
            );
        }
        let link = f.link.web_url();
        let provenance = Provenance {
            link: link.clone(),
            tag: f.release.tag,
            catalog: self.fetch_from_catalog,
        };
        self.offer_install_from(f.package, Some(link), Some(provenance));
    }

    /// Sucht für jedes vom Nutzer installierte Plug-in mit `herkunft.json` im Hintergrund nach
    /// einem Update (mitgelieferte nie). `manual`: vom Nutzer gewünscht, dann stehen Fehler und
    /// „Kein Update gefunden.“ in [`Plugins::note`] (sonst nur im Protokoll).
    pub fn check_updates(&mut self, manual: bool) {
        if manual {
            self.note = None;
            self.manual_check = true;
        }
        let ids: Vec<String> = self.provenance.keys().cloned().collect();
        for id in ids {
            self.check_one(&id);
        }
    }

    /// Startet die Prüfung für `id` (nicht, wenn für `id` schon eine läuft).
    fn check_one(&mut self, id: &str) {
        let running =
            self.checks.iter().any(|(i, _)| i == id) || self.downloads.iter().any(|(i, _)| i == id);
        if running {
            return;
        }
        let Some(link) = self.source_link(id) else {
            return;
        };
        let Some(installed) = self.installed_version(id) else {
            return;
        };
        let (fetch, channel) = (self.repo_fetch, self.channel);
        let job =
            Job::spawn(move |_| plugin_repo::check_release(fetch, &link, &installed, channel));
        self.checks.push((id.to_string(), job));
    }

    /// Die laufende Version von `id`.
    fn installed_version(&self, id: &str) -> Option<semver::Version> {
        let e = self.entry(id)?;
        e.active.map(|a| e.found[a].manifest.version.clone())
    }

    /// Läuft eine Prüfung auf Updates oder der Download eines Updates?
    pub fn is_checking(&self) -> bool {
        !self.checks.is_empty() || !self.downloads.is_empty()
    }

    /// Die gefundenen Updates (auch solche, deren Paket noch geladen wird).
    pub fn updates(&self) -> &[PluginUpdate] {
        &self.updates
    }

    /// Das Update von `id`, wenn sein Paket geladen und geprüft ist (dann lässt es sich
    /// einspielen).
    pub fn ready_update(&self, id: &str) -> Option<&PluginUpdate> {
        self.update_packages.get(id)?;
        self.updates.iter().find(|u| u.id == id)
    }

    /// Das gefundene Update von `id` (auch, wenn sein Paket noch nicht geladen ist).
    pub fn found_update(&self, id: &str) -> Option<&PluginUpdate> {
        self.updates.iter().find(|u| u.id == id)
    }

    /// Öffnet den Aktualisieren-Dialog für ein gefundenes Update von `id`. Erst jetzt wird sein
    /// Paket geladen (der Dialog zeigt solange „Wird geholt…“); ist es schon da, gleich mit
    /// Notizen und neuen Rechten.
    pub fn open_update(&mut self, id: &str) {
        let Some(update) = self.found_update(id).cloned() else {
            return;
        };
        self.update_dialog = Some(id.to_string());
        let loading = self.downloads.iter().any(|(i, _)| i == id);
        if self.update_packages.contains_key(id) || loading {
            return;
        }
        let fetch = self.repo_fetch;
        let installed = id.to_string();
        let release = update.to;
        let job =
            Job::spawn(move |_| plugin_repo::fetch_package(fetch, &release, Some(&installed)));
        self.downloads.push((id.to_string(), job));
    }

    /// Spielt das geladene Update von `id` ein (wie „Installieren“ beim Ersetzen: gleicher Autor
    /// und gleiche Herkunft behalten die Rechte nach [`Rights::carry_over`], neue Rechte werden
    /// beim ersten Gebrauch gefragt; es startet neu) und schreibt den Stand nach `config.plugins`.
    /// `false` ohne geladenes Update, wenn es nicht mehr höher ist als die installierte Version
    /// (dann fällt es weg) oder wenn es misslang (Hinweis in [`Plugins::note`]).
    pub fn apply_update(&mut self, id: &str, config: &mut Config) -> bool {
        self.update_dialog = None;
        let Some((link, catalog)) = self.provenance.get(id).map(|p| (p.link.clone(), p.catalog))
        else {
            return false;
        };
        let Some(update) = self.ready_update(id).cloned() else {
            return false;
        };
        // Inzwischen gleich alt oder neuer installiert (etwa über eine Datei): kein Herabstufen.
        if !self
            .installed_version(id)
            .is_some_and(|v| is_newer(&update.to.version, &v))
        {
            self.drop_update(id);
            return false;
        }
        let Some(package) = self.update_packages.remove(id) else {
            return false;
        };
        let provenance = Provenance {
            link,
            tag: update.to.tag,
            catalog,
        };
        self.install_package(&package, Some(&provenance), config)
    }

    /// Prüft beim Start, wenn `config.update_check` an ist und die letzte Prüfung mindestens
    /// einen Tag her ist ([`due`]), alle Plug-ins mit Link auf Updates und merkt den Zeitpunkt in
    /// `config.last_plugin_check` (gespeichert mit dem nächsten Bild). `true`, wenn geprüft wird.
    /// Unabhängig davon wird der Katalog geholt, wenn sein Stand mindestens einen Tag alt ist
    /// (auch ohne installierte Plug-ins; nur mit Zwischenspeicher, also nie in [`Plugins::empty`]).
    pub fn auto_check(&mut self, config: &mut Config, now: u64) -> bool {
        if self.catalog.has_cache()
            && due(now, self.catalog.fetched_at(), config.update_check, false)
        {
            self.catalog.request(self.repo_fetch, now, false);
        }
        if self.provenance.is_empty()
            || !due(now, config.last_plugin_check, config.update_check, false)
        {
            return false;
        }
        self.channel = channel_of(config);
        self.check_updates(false);
        config.last_plugin_check = Some(now);
        self.config_dirty = true;
        true
    }

    /// „Anzeigen“ im Hinweis auf Updates wurde gedrückt (einmal abholen).
    pub fn take_show_window(&mut self) -> bool {
        std::mem::take(&mut self.show_window)
    }

    /// Vergisst ein Update von `id` (eingespielt, entfernt, keines mehr oder Fehler).
    fn drop_update(&mut self, id: &str) {
        self.updates.retain(|u| u.id != id);
        self.update_packages.remove(id);
        if self.update_dialog.as_deref() == Some(id) {
            self.update_dialog = None;
        }
    }

    /// Ein Fehler einer Prüfung: vom Nutzer gewünscht in [`Plugins::note`], sonst ins Protokoll.
    fn report(&mut self, id: &str, e: String) {
        if self.manual_check {
            self.note = Some(e);
        } else {
            diag::warn(&format!("Plug-in {id}: update check failed: {e}"));
        }
    }

    /// Holt fertige Prüfungen (nur die Release-Liste) und Downloads (erst nach „Aktualisieren“
    /// geöffnet) ab. Ein Update zählt nur, wenn es nach semver-Vorrang höher ist als die gerade
    /// installierte Version (beim Abholen erneut geprüft: inzwischen kann eine andere installiert
    /// sein). `true`, wenn etwas fertig wurde.
    fn poll_checks(&mut self) -> bool {
        let mut acted = false;
        let mut i = 0;
        while i < self.checks.len() {
            let result = match self.checks[i].1.poll() {
                Poll::Pending => {
                    i += 1;
                    continue;
                }
                Poll::Ready(r) => r,
                Poll::Lost => Err(aborted()),
            };
            acted = true;
            let (id, _) = self.checks.remove(i);
            self.drop_update(&id);
            match result {
                Ok(Some(release)) => {
                    let Some(from) = self.installed_version(&id) else {
                        continue;
                    };
                    if !is_newer(&release.version, &from) {
                        continue;
                    }
                    self.updates.push(PluginUpdate {
                        id,
                        from,
                        to: release,
                        new_rights: BTreeSet::new(),
                    });
                    self.notice = true;
                }
                Ok(None) => {}
                Err(e) => self.report(&id, e),
            }
        }
        let mut i = 0;
        while i < self.downloads.len() {
            let result = match self.downloads[i].1.poll() {
                Poll::Pending => {
                    i += 1;
                    continue;
                }
                Poll::Ready(r) => r,
                Poll::Lost => Err(aborted()),
            };
            acted = true;
            let (id, _) = self.downloads.remove(i);
            match result {
                Ok(pkg) => {
                    let old: BTreeSet<Right> = self
                        .entry(&id)
                        .and_then(|e| e.active.map(|a| e.found[a].manifest.rights.clone()))
                        .unwrap_or_default();
                    if let Some(u) = self.updates.iter_mut().find(|u| u.id == id) {
                        u.new_rights = pkg.manifest.rights.difference(&old).copied().collect();
                        self.update_packages.insert(id, pkg);
                    }
                }
                Err(e) => {
                    // Vom Nutzer angestoßen: der Fehler steht im Abschnitt „Plug-ins“.
                    self.drop_update(&id);
                    self.note = Some(e);
                }
            }
        }
        if self.manual_check && self.checks.is_empty() {
            self.manual_check = false;
            if self.updates.is_empty() && self.note.is_none() {
                self.note = Some(tr!("plugin-check-none"));
            }
        }
        acted
    }

    /// Was der Aktualisieren-Dialog für `id` zeigt (ohne gefundenes Update nichts). Solange das
    /// Paket noch geladen wird, nur die Versionen und „Wird geholt…“.
    fn update_view(&self, id: &str) -> Option<UpdateView> {
        let u = self.found_update(id)?;
        let pkg = self.update_packages.get(id);
        Some(UpdateView {
            name: self.plugin_name(id),
            from: u.from.to_string(),
            to: u.to.version.to_string(),
            loading: pkg.is_none(),
            notes: pkg.map_or_else(String::new, |_| u.to.notes.clone()),
            new_rights: u.new_rights.iter().copied().collect(),
            hosts: pkg.map_or_else(Vec::new, |p| p.manifest.net_hosts.clone()),
            older_than_bundled: self.older_than_bundled(id, &u.to.version),
        })
    }

    /// Zählt die Belegung des Datenordners von `id` im Hintergrund (eine laufende Zählung
    /// für `id` genügt); das Ergebnis steht danach in [`Plugins::data_usage`].
    pub fn request_usage(&mut self, id: &str) {
        // Gezählt und gemerkt je Zustandsschlüssel: Dev-Kopie und installiertes getrennt.
        let plugin = self.host.state_key(id);
        if self.usage_jobs.iter().any(|(p, _)| *p == plugin) {
            return;
        }
        let root = self.host.places().data();
        let key = plugin.clone();
        let job = Job::spawn(move |_| (None, data::usage_in(&root, &plugin)));
        self.usage_jobs.push((key, job));
    }

    /// „Zwischenspeicher leeren“: im Hintergrund leeren (läuft das Plug-in, über seinen
    /// Datenordner, der dann auch offene Anhänge darin verwirft), dann neu zählen. Ein Fehler
    /// steht danach in [`Plugins::note`].
    pub fn clear_cache(&mut self, id: &str) {
        let plugin = self.host.state_key(id);
        // Eine ältere Zählung käme zu spät und mit dem alten Stand.
        self.usage_jobs.retain(|(p, _)| *p != plugin);
        let root = self.host.places().data();
        let running = self.host.data_folder(id);
        let key = plugin.clone();
        let job = Job::spawn(move |_| {
            let cleared = match running {
                Some(d) => d.clear_cache(),
                None => data::clear_cache_in(&root, &plugin),
            };
            (cleared.err(), data::usage_in(&root, &plugin))
        });
        self.usage_jobs.push((key, job));
    }

    /// Die zuletzt gezählte Belegung (Daten, Zwischenspeicher) des Datenordners von `id` (des
    /// laufenden Stands: Dev-Kopie oder installiert).
    pub fn data_usage(&self, id: &str) -> Option<(u64, u64)> {
        self.data_usage.get(&self.host.state_key(id)).copied()
    }

    /// Läuft noch eine Zählung der Belegung?
    pub fn is_counting_usage(&self) -> bool {
        !self.usage_jobs.is_empty()
    }

    /// Holt fertige Zählungen ab; `true`, wenn eine fertig wurde.
    fn poll_usage(&mut self) -> bool {
        let mut done = false;
        let mut i = 0;
        while i < self.usage_jobs.len() {
            let (id, job) = &self.usage_jobs[i];
            let result = match job.poll() {
                Poll::Pending => {
                    i += 1;
                    continue;
                }
                Poll::Ready(r) => Some(r),
                Poll::Lost => None,
            };
            let id = id.clone();
            self.usage_jobs.remove(i);
            done = true;
            if let Some((error, usage)) = result {
                if let Some(e) = error {
                    self.note = Some(tr!("plugin-data-clear-failed", error = e));
                }
                self.data_usage.insert(id, usage);
            }
        }
        done
    }

    /// Holt ein fertig gelesenes Paket ab und bietet es an (Fehler in [`Plugins::note`]).
    fn poll_reading(&mut self) {
        let Some(job) = &self.reading else {
            return;
        };
        let result = match job.poll() {
            Poll::Pending => return,
            Poll::Ready(r) => r,
            Poll::Lost => Err(tr!(
                "plugin-package-read-failed",
                error = tr!("plugin-package-read-aborted")
            )),
        };
        self.reading = None;
        match result {
            Ok((pkg, path)) => self.offer_install(pkg, Some(path.display().to_string())),
            Err(e) => self.note = Some(e),
        }
    }

    /// Die Meldungen für die Statuszeile seit dem letzten Abholen.
    pub fn take_messages(&mut self) -> Vec<(Level, String)> {
        std::mem::take(&mut self.messages)
    }

    /// Zeichnet die offenen Dialoge (Texte in der aktuellen Sprache aus den Sprachdateien ihres
    /// Plug-ins) und meldet ihre Ereignisse an den Host; nach `ok` und `cancel` ist der Dialog
    /// zu, bevor das Plug-in davon erfährt. `true`, wenn ein Ereignis gemeldet wurde.
    fn show_dialogs(&mut self, ctx: &egui::Context) -> bool {
        let language = planora_i18n::current().id().to_string();
        let mut events = Vec::new();
        let was_picking: Vec<bool> = self.dialogs.iter().map(|d| d.picking.is_some()).collect();
        for d in &mut self.dialogs {
            let host = &self.host;
            let plugin = d.plugin.clone();
            let texts = |key: &str| host.text(&plugin, &language, key);
            let dir = crate::plugin_tree::package_dir(host, &plugin);
            let env = plugin_dialog::DialogEnv {
                scope: &self.dialog_scope,
                model_read: host.allowed_now(&plugin, Right::ModelRead),
                sketch_open: self.sketch_open,
                package_dir: dir.as_ref(),
            };
            if let Some(ev) = plugin_dialog::show(ctx, d, &texts, &env) {
                events.push((d.plugin.clone(), d.spec.id.clone(), ev));
            }
        }
        // Nur ein Dialog wählt im Modell: Beginnt einer neu, enden die übrigen ohne Ergebnis.
        let started = self
            .dialogs
            .iter()
            .zip(&was_picking)
            .position(|(d, was)| d.picking.is_some() && !was);
        if let Some(i) = started {
            for (j, d) in self.dialogs.iter_mut().enumerate() {
                if j != i {
                    d.cancel_pick();
                }
            }
        }
        let acted = !events.is_empty();
        for (plugin, id, ev) in events {
            if matches!(ev, DialogEvent::Ok(_) | DialogEvent::Cancel) {
                self.dialogs
                    .retain(|d| !(d.plugin == plugin && d.spec.id == id));
            }
            // Fällt das Plug-in dabei aus, räumt das `Failed` beim nächsten `poll` seine
            // übrigen Dialoge weg.
            self.host.dialog_event(&plugin, &id, ev);
        }
        // Abgedockte Dialoge haben ihre Ereignisse im eigenen Fenster genommen.
        let detached: Vec<(String, String, Vec<egui::Event>)> = self
            .dialogs
            .iter_mut()
            .filter(|d| !d.clip_events.is_empty())
            .map(|d| {
                (
                    d.plugin.clone(),
                    d.spec.id.clone(),
                    std::mem::take(&mut d.clip_events),
                )
            })
            .collect();
        let sent = !detached.is_empty();
        for (plugin, id, list) in detached {
            for e in list {
                self.send_clip(&plugin, &id, e);
            }
        }
        self.dialog_clipboard(ctx) || acted || sent
    }

    /// Der Plug-in-Dialog im Hauptfenster, in den der Nutzer zuletzt geklickt hat (ohne dass seither
    /// außerhalb geklickt wurde), hat den Fokus für die Zwischenablage, solange kein Textfeld und
    /// keine Plug-in-Fläche die Tastatur hat; ihm gehören dann `Copy`, `Cut` und `Paste(text)` des
    /// Fensters (`on-copy`, `on-cut`, `on-paste`). Ein Klick auf die 3D-Ansicht, den Baum oder ein
    /// Feld nimmt ihm den Fokus. Felder im Dialog behalten ihr eigenes Kopieren und Einfügen;
    /// abgedockte Dialoge nehmen die Ereignisse ihres Fensters selbst
    /// ([`plugin_dialog::OpenPluginDialog::clip_events`]). `true`, wenn etwas gemeldet wurde.
    fn dialog_clipboard(&mut self, ctx: &egui::Context) -> bool {
        // Wo der Nutzer zuletzt hineingedrückt hat.
        let presses: Vec<egui::Pos2> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::PointerButton {
                        pos, pressed: true, ..
                    } => Some(*pos),
                    _ => None,
                })
                .collect()
        });
        for pos in presses {
            let layer = ctx.layer_id_at(pos);
            self.dialog_focus = self
                .dialogs
                .iter()
                .find(|d| {
                    let id = d.window_id();
                    layer == Some(egui::LayerId::new(egui::Order::Foreground, id))
                        && !crate::dialog::shown_detached(ctx, id)
                })
                .map(|d| (d.plugin.clone(), d.spec.id.clone()));
        }
        // Ein geschlossener Dialog hat keinen Fokus mehr.
        if let Some((plugin, id)) = &self.dialog_focus
            && !self
                .dialogs
                .iter()
                .any(|d| &d.plugin == plugin && &d.spec.id == id)
        {
            self.dialog_focus = None;
        }
        let typing = crate::viewport::typing(ctx);
        let focus = if typing || crate::keymap::clipboard_keys::canvas_focus(ctx) {
            None
        } else {
            self.dialog_focus.clone()
        };
        crate::keymap::clipboard_keys::set_dialog_focus(ctx, focus.is_some());
        let Some((plugin, id)) = focus else {
            return false;
        };
        // Die Ereignisse des Fensters; was dem Dialog gehört, geht aus der Eingabe, damit es
        // niemand ein zweites Mal liest.
        let taken: Vec<egui::Event> = ctx.input_mut(|i| {
            let (mine, rest) = std::mem::take(&mut i.events).into_iter().partition(|e| {
                matches!(
                    e,
                    egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
                )
            });
            i.events = rest;
            mine
        });
        let acted = !taken.is_empty();
        for e in taken {
            self.send_clip(&plugin, &id, e);
        }
        acted
    }

    /// Schickt ein Ereignis der Zwischenablage an den Dialog `id` von `plugin`.
    fn send_clip(&mut self, plugin: &str, id: &str, e: egui::Event) {
        let target = || planora_plugin_host::runtime::ClipTarget::Dialog(id.to_string());
        match e {
            egui::Event::Copy => self.host.copy(plugin, target()),
            egui::Event::Cut => self.host.cut(plugin, target()),
            egui::Event::Paste(text) => self.host.paste(plugin, target(), &text),
            _ => {}
        }
    }

    /// Was gerade ein Dialog im Modell wählt (Skizze, Profil oder Körper).
    pub fn pick_kind(&self) -> Option<PickKind> {
        self.dialogs.iter().find_map(OpenPluginDialog::pick_kind)
    }

    /// Ergebnis des Wahlmodus der 3D-Ansicht an den wählenden Dialog: gewählt meldet `changed`
    /// an das Plug-in, ein Abbruch beendet nur das Wählen (der alte Wert bleibt).
    pub fn finish_pick(&mut self, done: ModelPicked) {
        let Some(d) = self.dialogs.iter_mut().find(|d| d.picking.is_some()) else {
            return;
        };
        let picked = match done {
            ModelPicked::Cancelled => {
                d.cancel_pick();
                return;
            }
            ModelPicked::Sketch(id) => Picked::Sketch(id.0),
            ModelPicked::Profile(id, i, key) => Picked::Profile((id.0, i as u32, key)),
            ModelPicked::Body(id) => Picked::Body(id.0),
        };
        if let Some(ev) = d.finish_pick(picked) {
            let (plugin, id) = (d.plugin.clone(), d.spec.id.clone());
            self.host.dialog_event(&plugin, &id, ev);
        }
    }

    /// Ein Bild: [`Plugins::update`], dann die vorderste Nachfrage, die offenen Dialoge und
    /// die Fehlerleiste.
    /// `true`, wenn sich `config.plugins` geändert hat.
    /// `prompt_open`: eine Rückfrage des Arbeitsbereichs ist offen, „Installieren“ ist solange
    /// gesperrt (eine wartende „Entfernen“-Rückfrage träfe sonst das gerade installierte).
    pub fn frame(
        &mut self,
        ctx: &egui::Context,
        config: &mut Config,
        prompt_open: bool,
        places: &mut crate::places::Places,
    ) -> bool {
        self.channel = channel_of(config);
        self.now = ctx.input(|i| i.time);
        let mut changed = self.update(config) | std::mem::take(&mut self.config_dirty);
        // Was Plug-ins nach einem Befehl, Ereignis, Kopieren oder Ausschneiden in die
        // Zwischenablage geschrieben haben (der jüngste Text gilt).
        if let Some(text) = self.clipboard_out.pop() {
            ctx.copy_text(text);
        }
        self.clipboard_out.clear();
        let mut acted = changed || !self.messages.is_empty();
        // „Bei Änderung neu laden“: nur mit Entwicklermodus und `auto_reload` wird überhaupt
        // nach den Dateien gefragt.
        let watching = config.plugin_dev.enabled && config.plugin_dev.auto_reload;
        if watching {
            let due = self
                .dev_watch
                .tick((self.dev_clock)(), &crate::plugin_watch::probe);
            for id in &due {
                self.reload_dev(id);
            }
            for id in self.dev_watch.take_notices() {
                let text = tr!("plugin-dev-mtime-unreadable");
                self.log_push(&id, Level::Warning, LogKind::Plugin, text);
                acted = true;
            }
            acted |= !due.is_empty();
        }
        let was_reading = self.is_reading();
        self.poll_reading();
        acted |= was_reading && !self.is_reading();
        let was_fetching = self.is_fetching();
        self.poll_fetching();
        acted |= was_fetching && !self.is_fetching();
        acted |= self.poll_checks();
        acted |= self.poll_usage();
        acted |= self.catalog.poll();
        // Eine Rechte-Nachfrage oder Dateiwahl liegt über Installieren/Aktualisieren: Esc gehört
        // zuerst ihr (die oberste Rückfrage zuerst).
        let escape_ok = self.prompts.is_empty() && self.file_requests.is_empty();
        if let Some(offer) = &self.install
            && let Some(choice) = plugin_prompts::show_install(ctx, offer, prompt_open, escape_ok)
        {
            match choice {
                InstallChoice::Install => changed |= self.install_offered(config),
                InstallChoice::Cancel => self.install = None,
            }
            acted = true;
        }
        if let Some(id) = self.update_dialog.clone() {
            match self.update_view(&id) {
                None => self.update_dialog = None,
                Some(view) => {
                    if let Some(choice) =
                        plugin_prompts::show_update(ctx, &view, prompt_open, escape_ok)
                    {
                        match choice {
                            UpdateChoice::Update => changed |= self.apply_update(&id, config),
                            UpdateChoice::Cancel => self.update_dialog = None,
                        }
                        acted = true;
                    }
                }
            }
        }
        if let Some(p) = self.prompts.front().cloned() {
            let name = self.plugin_name(&p.plugin);
            let hosts = self.net_hosts(&p.plugin);
            let answer = if p.right == Right::FsFolder {
                let key = (p.plugin.clone(), p.generation, p.request);
                if self.folder_ask.key.as_ref() != Some(&key) {
                    self.folder_ask = FolderAsk::for_request(key);
                }
                plugin_prompts::show_ask_folder(ctx, &name, &mut self.folder_ask, places)
            } else {
                plugin_prompts::show_ask(ctx, &name, p.right, &hosts)
            };
            if let Some(a) = answer {
                self.answer(a);
                acted = true;
            }
        } else if !self.file_requests.is_empty() {
            // Der Datei-Dialog erst ohne offene Nachfrage (beide sind feste Fenster in der Mitte).
            let name = self.plugin_name(&self.file_requests[0].plugin);
            let r = &mut self.file_requests[0];
            let title = r.title(&name);
            if let Some(path) = plugin_prompts::show_file_request(ctx, &title, r, places) {
                self.finish_file(path);
                acted = true;
            }
        }
        // Nach der Nachfrage: deren Esc (Ablehnen) bricht nicht zugleich einen Dialog ab.
        acted |= self.show_dialogs(ctx);
        acted |= crate::plugin_log_window::show(ctx, self);
        let names: Vec<String> = self
            .banners
            .iter()
            .map(|b| self.plugin_name(&b.plugin))
            .collect();
        let lines: Vec<BannerLine<'_>> = self
            .banners
            .iter()
            .zip(&names)
            .map(|(b, name)| BannerLine {
                id: &b.plugin,
                name,
                stopped: b.stopped,
            })
            .collect();
        let ready = if self.notice { self.updates.len() } else { 0 };
        match plugin_prompts::show_banners(ctx, &lines, ready) {
            Some(BannerAction::Restart(id)) => {
                self.restart(&id);
                acted = true;
            }
            Some(BannerAction::Close(id)) => self.banners.retain(|b| b.plugin != id),
            Some(BannerAction::ShowUpdates) => {
                self.notice = false;
                self.show_window = true;
                acted = true;
            }
            Some(BannerAction::CloseUpdates) => self.notice = false,
            None => {}
        }
        // Ein geänderter Balken (Fortschritt, Ende) zeigt sich erst im nächsten Bild.
        acted |= std::mem::take(&mut self.jobs_moved);
        // Antworten und Ergebnisse erreichen das Plug-in erst beim nächsten `poll`.
        if acted {
            ctx.request_repaint();
        }
        let loading = self
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading);
        // Auch fertige Ergebnisse, die erst beim nächsten `poll` an das Plug-in gehen (sonst warteten
        // sie im Leerlauf bis zur nächsten Eingabe).
        if loading
            || !self.net_jobs.is_empty()
            || self.host.has_pending()
            || self.is_reading()
            || self.is_fetching()
            || self.is_checking()
            || self.is_counting_usage()
            || self.catalog.is_loading()
            || self.catalog.is_loading_details()
        {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // Ein Plug-in, dessen Laden gescheitert ist, bleibt überwacht, hält aber das Neuzeichnen
        // je Sekunde nicht in Gang: ein Hintergrundfaden weckt die Oberfläche nur, wenn sich der
        // Stand seiner `.wasm` ändert (L-E7-011).
        {
            let failed = |id: &str| {
                watching
                    && self.host.entries().iter().any(|e| {
                        e.id == id && e.is_dev() && matches!(e.state, EntryState::Failed(_))
                    })
            };
            let c = ctx.clone();
            let repaint: std::sync::Arc<dyn Fn() + Send + Sync> =
                std::sync::Arc::new(move || c.request_repaint());
            // `failed` borgt den Host; der Faden bekommt nur Pfade und Stände.
            let key_failed: Vec<String> = self
                .host
                .entries()
                .iter()
                .filter(|e| failed(&e.id))
                .map(|e| e.id.clone())
                .collect();
            self.dev_watch
                .watch_failed(&|id| key_failed.iter().any(|k| k == id), repaint);
        }
        if watching
            && self.dev_watch.wants_repaint(&|id| {
                self.host
                    .entries()
                    .iter()
                    .any(|e| e.id == id && e.is_dev() && !matches!(e.state, EntryState::Failed(_)))
            })
        {
            ctx.request_repaint_after(crate::plugin_watch::POLL);
        }
        // Eine Antwort in diesem Bild ändert `config.plugins` erst nach dem nächsten `poll`; nach
        // dem Installieren wird gleich gespeichert.
        changed
    }

    /// Untermenü Datei → „Zusatzmodule“: „Verwalten …“ (öffnet das Fenster „Zusatzmodule“),
    /// dann die Befehle aller laufenden Plug-ins nach Plug-in-Name; ein Plug-in mit
    /// mehr als einem Befehl bekommt ein Untermenü. Ein gewählter Befehl läuft sofort.
    /// `manage`: „Verwalten …“ ist wählbar (nicht bei offener Rückfrage, wie „Einstellungen“).
    ///
    /// Der Aufruf selbst gehört dem Aufrufer (`plugin_document::run_command_in`: ein Befehl, ein
    /// Rückgängig-Schritt): geliefert wird die Wahl als (Plug-in, Befehl, angemeldeter
    /// Arbeitsbereich des Befehls). `locked` ist der Grund einer Sperre des Dokuments (wie bei den
    /// Befehlen an den anderen Plätzen: die Einträge sind dann gedämpft).
    pub fn addins_menu(
        &mut self,
        ui: &mut egui::Ui,
        manage: bool,
        locked: Option<&str>,
    ) -> (MenuRequest, Option<(String, String, Option<String>)>) {
        let mut request = MenuRequest::None;
        let addins = egui::Button::new(tr!("menu-file-addins-manage"));
        if theme::entry(ui, manage, addins)
            .on_disabled_hover_text(tr!("menu-answer-prompt-first"))
            .clicked()
        {
            request = MenuRequest::Addins;
            ui.close();
        }
        // (Name, Plug-in) → (Befehl, Beschriftung).
        let mut groups: BTreeMap<(String, String), Vec<AddinCommand>> = BTreeMap::new();
        // Nur Befehle, die an `menu.addins` stehen; die anderen Plätze haben ihre eigenen Menüs.
        for c in self
            .host
            .commands()
            .into_iter()
            .filter(|c| c.places.contains(&CommandPlace::MenuAddins))
        {
            groups
                .entry((self.plugin_name(&c.plugin), c.plugin))
                .or_default()
                .push((c.command, c.label, c.workspace));
        }
        if !groups.is_empty() {
            ui.separator();
        }
        let mut run = None;
        for ((name, plugin), commands) in &groups {
            let mut entry = |ui: &mut egui::Ui, (command, label, workspace): &AddinCommand| {
                let r = theme::entry(ui, locked.is_none(), egui::Button::new(label));
                let r = match locked {
                    Some(why) => r.on_disabled_hover_text(why),
                    None => r,
                };
                if r.clicked() {
                    run = Some((plugin.clone(), command.clone(), workspace.clone()));
                    ui.close();
                }
            };
            if let [only] = commands.as_slice() {
                entry(ui, only);
            } else {
                let r = ui.add_enabled_ui(locked.is_none(), |ui| {
                    crate::icons::submenu(ui, name.clone(), |ui| {
                        for c in commands {
                            entry(ui, c);
                        }
                    });
                });
                if let Some(why) = locked {
                    r.response.on_disabled_hover_text(why);
                }
            }
        }
        (request, run)
    }
}

/// Die Umgebung für Plug-ins (`host-info`, `on-environment`): Design (`dark`), Längeneinheit und
/// Sprache samt Dezimalzeichen des Programms.
pub fn environment(dark: bool) -> planora_plugin_host::runtime::Environment {
    use planora_plugin_host::runtime::{Environment, LengthUnit, Theme};
    let lang = planora_i18n::current();
    Environment {
        theme: if dark { Theme::Dark } else { Theme::Light },
        unit: match planora_i18n::current_unit() {
            // Die Plug-in-Schnittstelle kennt nur mm und Zoll; cm und m gelten dort als metrisch.
            planora_i18n::DisplayUnit::Millimeter
            | planora_i18n::DisplayUnit::Zentimeter
            | planora_i18n::DisplayUnit::Meter => LengthUnit::Mm,
            planora_i18n::DisplayUnit::Zoll => LengthUnit::Inch,
        },
        decimal: lang.decimal().to_string(),
        language: lang.id().to_string(),
    }
}

/// Ein Bild der Plug-ins im Programm ([`Plugins::frame`]): Meldungen in die Statuszeile des
/// aktiven Tabs (der Arbeitsbereich hat immer einen), geänderter Zustand wird gleich gespeichert
/// ([`Workspace::try_persist_config`]; misslingt das, später mit dem nächsten Schreiben).
pub fn show(ctx: &egui::Context, ws: &mut Workspace) {
    // Bilder und Symbole der Plug-ins: Nur ein neuer Stand der Pakete (Start, Update) prüft die
    // gemerkten Dateien (Restpunkte Task 13, E2-027/E2-028).
    crate::plugin_tree::note_package_stand(
        ctx,
        crate::plugin_tree::package_stand(&ws.plugins.host),
    );
    // Umgebung (Design, Einheit, Sprache) höchstens einmal je Bild melden; die Tooltips und die
    // Baumknoten der Plug-ins können danach anders lauten.
    if ws.plugins.host.deliver_environment() {
        ws.plugins.document.canvas.clear_tooltips();
        ws.plugins.document.tree.invalidate_all();
    }
    // Dokument-Dienste: vorher den aktiven Tab bereitlegen und Ereignisse zustellen, danach die
    // übernommenen `commit`s als Schritte anlegen (crate::plugin_document).
    crate::plugin_document::sync(ws);
    model_pick_before(ws);
    let prompt_open = ws.prompt.is_some();
    let mut places = ws.places();
    let changed = ws
        .plugins
        .frame(ctx, &mut ws.config, prompt_open, &mut places);
    ws.save_places(places);
    if changed {
        ws.plugins_pending = true;
        ws.try_persist_config();
    }
    // Fertige Jobs gleich nach `poll` (in `frame`) zustellen; zurückgestellte bald erneut.
    let waiting = ws.plugins.waiting_jobs();
    if deliver_jobs(ws) {
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    // Ein zugestelltes Ergebnis ändert Dokument und Verlauf nach der Zeichenfläche: erst das
    // nächste Bild zeigt es (sonst erst nach der nächsten Eingabe, Handtest Etappe 5).
    if ws.plugins.waiting_jobs() < waiting {
        ctx.request_repaint();
    }
    model_pick_after(ws);
    crate::plugin_settings::show(ctx, ws);
    crate::plugin_document::sync(ws);
    // Die Ereignisse sind abgeholt (`frame`): Ein Bearbeiten ohne Offenes endet.
    crate::plugin_bodies::after_poll(ws);
    // Geänderte Skizzen höchstens einmal je Bild melden (`on-model`, crate::plugin_model).
    if crate::plugin_model::watch(ws) {
        ctx.request_repaint();
    }
    sync_keys(ws);
    // Die Anzeige zeigt die jüngste Meldung: `ui.message` über `state.message`, kam danach
    // noch eine aus `ui.status`, zeigt die Statuszeile diese (crate::plugin_status).
    if let Some((level, last)) = ws.plugins.take_messages().pop() {
        let state = &mut ws.active_tab_mut().state;
        state.plugin_message = Some((last.clone(), level));
        state.message = Some(last);
    }
    // Eine Meldung eines Plug-ins und ein reiner Hinweis weichen; eine Meldung des Programms
    // bleibt stehen (sie geht jeder Plug-in-Meldung vor).
    if std::mem::take(&mut ws.plugins.status_newest) {
        let state = &mut ws.active_tab_mut().state;
        let from_plugin = matches!(
            (&state.message, &state.plugin_message),
            (Some(m), Some((t, _))) if m == t
        );
        if from_plugin {
            state.plugin_message = None;
            state.message = None;
        }
        // Ein reiner Hinweis des Programms (`info`, etwa „Rückgängig: …“) weicht der jüngeren
        // Meldung ebenso (Handtest F4); Wahlmodus, Skizze und Fehler gehen weiter vor. Das gilt
        // nur im Tab bzw. Fenster, aus dem sie kommt (E4-028): eine Fläche in einem eigenen
        // Fenster lässt den Hinweis des Hauptfensters stehen.
        let tab = match std::mem::take(&mut ws.plugins.status_origin) {
            MessageOrigin::Active => Some(ws.active_tab().id),
            MessageOrigin::Tab(id) => Some(id),
            MessageOrigin::Window => None,
        };
        if let Some(i) = tab.and_then(|id| ws.tab_index(id)) {
            let state = &mut ws.tabs[i].state;
            state.info = None;
            state.info_outlives_step = false;
        }
    }
}

/// Die Bytes eines wartenden Ergebnisses (Inhalt oder Fehlertext); `None` für `cancelled` und
/// `stale`, die nichts mehr tragen und bei [`MAX_HELD_RESULTS`] nicht zählen.
fn result_bytes(outcome: &JobOutcome) -> Option<usize> {
    match outcome {
        JobOutcome::Done(b) => Some(b.len()),
        JobOutcome::Failed(t) | JobOutcome::Crashed(t) => Some(t.len()),
        JobOutcome::Cancelled | JobOutcome::Stale => None,
    }
}

/// Der Ausgang, den das Plug-in für `job` bekommt, wenn `now` der Stand des aktiven Tabs bei der
/// Zustellung ist (ohne Dokument `None`). Nur `done` wird zu `stale`: bei `watch section` ein
/// anderes aktives Dokument oder ein anderer Zähler des eigenen Abschnitts, bei `watch document`
/// ein anderes aktives Dokument oder ein anderer Zähler des Dokuments; `watch none` bleibt `done`.
/// Ein Tab-Wechsel hin und zurück ändert keinen Zähler.
pub fn job_outcome(job: &FinishedJob, now: Option<DocState>) -> JobOutcome {
    if !matches!(job.outcome, JobOutcome::Done(_)) {
        return job.outcome.clone();
    }
    let same = |a: &DocState, b: &DocState| match job.watch {
        Watch::None => true,
        Watch::Section => a.doc == b.doc && a.section == b.section,
        Watch::Document => a.doc == b.doc && a.model == b.model,
    };
    let fresh = match (job.watch, job.started, now) {
        (Watch::None, _, _) => true,
        (_, Some(a), Some(b)) => same(&a, &b),
        // Ohne Dokument beim Start oder jetzt: nichts, worauf das Ergebnis noch passt.
        _ => false,
    };
    if fresh {
        job.outcome.clone()
    } else {
        JobOutcome::Stale
    }
}

/// Stellt die fertigen Jobs zu (jedes Bild nach `poll`, in der Reihenfolge ihres Endes): hat ihr
/// Plug-in einen langen Schritt offen, wartet der Job (und jeder spätere desselben Plug-ins) bis
/// zu einem späteren Bild. Ist das aktive Tab für Plug-ins gesperrt (eine Skizze offen, ein
/// Wahlmodus, eine alte Version, ein Export – `DocTab::plugin_block`), warten alle: ein
/// `document.begin` in `on-job` schlüge fehl, und das Ergebnis ginge verloren. Sonst prüft es den
/// Stand **jetzt** ([`job_outcome`]) und ruft `on-job` mit den Diensten des aktiven Tabs; ein
/// `commit` darin wird ein eigener Rückgängig-Schritt. `true`, wenn Jobs zurückgestellt bleiben
/// (dann bald noch einmal versuchen).
pub fn deliver_jobs(ws: &mut Workspace) -> bool {
    use planora_plugin_host::HostServices as _;
    if ws.plugins.finished_jobs.is_empty() {
        return false;
    }
    if ws.active_tab().plugin_block().is_some() {
        return true;
    }
    let jobs = std::mem::take(&mut ws.plugins.finished_jobs);
    let mut held: VecDeque<FinishedJob> = VecDeque::new();
    let mut delivered = 0;
    for job in jobs {
        // Neu nach jeder Zustellung: ein `on-job` kann selbst einen langen Schritt beginnen. Nach
        // [`MAX_DELIVERIES_PER_FRAME`] Zustellungen warten die übrigen bis zum nächsten Bild.
        if delivered >= MAX_DELIVERIES_PER_FRAME
            || held.iter().any(|h| h.plugin == job.plugin)
            || ws.plugins.host.has_long_step(&job.plugin)
        {
            held.push_back(job);
            continue;
        }
        delivered += 1;
        crate::plugin_document::publish(ws);
        let now = ws.plugins.document.services().document_state(&job.plugin);
        let outcome = job_outcome(&job, now);
        let (plugin, id) = (job.plugin.clone(), job.id);
        ws.plugins.host.deliver_job(job, outcome);
        // Erst jetzt ist der Job ganz fertig: sein Balken verschwindet (E5-038).
        ws.plugins.status.job_ended(&plugin, id);
        ws.plugins.jobs_moved = true;
        crate::plugin_document::apply_commits(ws);
    }
    // Während der Zustellung kam nichts hinzu (`poll` läuft nur in `Plugins::update`).
    ws.plugins.finished_jobs = held;
    !ws.plugins.finished_jobs.is_empty()
}

/// Was im Tab `tab` außer „Im Modell wählen“ läuft ([`OtherModes`]).
pub fn other_modes(tab: &crate::workspace::DocTab) -> OtherModes {
    let s = &tab.state;
    let bits = [
        tab.dialog_open(),
        s.pending_pick.is_some(),
        s.profile_pick.is_some(),
        s.plane_pick.is_some(),
        s.calibrate.is_some(),
        s.insert_dialog_open,
        s.sketch_session.is_some(),
    ]
    .iter()
    .enumerate()
    .fold(0u32, |acc, (i, on)| acc | (u32::from(*on) << i));
    OtherModes {
        bits,
        tool: s
            .sketch_session
            .as_ref()
            .map(|session| std::mem::discriminant(&session.tool)),
    }
}

/// Beginnt „Im Modell wählen“, enden die übrigen Wahlmodi des Tabs wie mit Esc: „Skizze
/// erstellen“/„Skizzenebene neu festlegen“, die Profilwahl (mit ihrem Fenster „Extrudieren“,
/// „Drehen“ oder „Bearbeiten“), das Auswahlfeld eines Ebenen-Fensters (mit dem Fenster) und
/// „Kalibrieren“. Eine offene Skizze bleibt; dann ist der Wahlknopf ohnehin gesperrt.
fn end_other_picks(tab: &mut crate::workspace::DocTab) {
    tab.state.cancel_pending_pick();
    if tab.state.profile_pick.take().is_some() {
        if tab
            .dialog
            .as_ref()
            .is_some_and(|d| d.profile_choice().is_some())
        {
            tab.dialog = None;
        }
        if tab
            .feature_dialog
            .as_ref()
            .is_some_and(crate::feature_dialog::FeatureDialog::picks_profiles)
        {
            tab.feature_dialog = None;
        }
    }
    if tab.state.plane_pick.take().is_some() {
        tab.close_construct_dialog();
        // Auch die Querschnittanalyse wählt über `plane_pick`; ihre Vorschau endet mit dem Fenster.
        tab.section_dialog = None;
        tab.state.section_live = None;
    }
    if tab.state.calibrate.is_some() {
        tab.state.cancel_calibrate();
    }
}

/// Beendet „Im Modell wählen“ ohne Ergebnis: in allen Dialogen und allen Tabs.
fn end_model_pick(ws: &mut Workspace) {
    for d in &mut ws.plugins.dialogs {
        d.cancel_pick();
    }
    for t in &mut ws.tabs {
        if t.state.model_pick.take().is_some() {
            t.state.set_hover(None);
        }
    }
}

/// Vor den Dialogen: Hat seit dem letzten Bild ein anderer Befehl, Wahlmodus oder ein
/// Skizzenwerkzeug begonnen oder wurde der Tab gewechselt, endet „Im Modell wählen“ ohne
/// Ereignis (der neue Befehl bekommt die Klicks). Sonst das Ergebnis der 3D-Ansicht abholen und
/// dem wählenden Dialog geben. Dazu die Parameter des aktiven Dokuments für die Formeln.
fn model_pick_before(ws: &mut Workspace) {
    let active = ws.active_tab().id;
    let elsewhere = ws
        .tabs
        .iter()
        .any(|t| t.id != active && t.state.model_pick.is_some());
    let now = other_modes(ws.active_tab());
    let started = ws
        .active_tab()
        .state
        .model_pick
        .as_ref()
        .is_some_and(|p| now.started_since(p.others));
    if elsewhere || started {
        end_model_pick(ws);
    } else if let Some(p) = ws.active_tab_mut().state.model_pick.as_mut() {
        p.others = now;
    }
    let state = &mut ws.active_tab_mut().state;
    if let Some(done) = state.model_pick.as_ref().and_then(|p| p.done.clone()) {
        state.model_pick = None;
        ws.plugins.finish_pick(done);
    }
    if !ws.plugins.dialogs.is_empty() {
        ws.plugins.dialog_scope = ws.active_tab().state.document.param_scope();
    }
    ws.plugins.sketch_open = ws.active_tab().state.sketch_session.is_some();
}

/// Nach den Dialogen: Wählt ein Dialog im Modell, steht der Wahlmodus im aktiven Tab (bei
/// einem Wechsel zwischen Skizze und Profil neu, mit dem jetzigen Stand der übrigen Modi);
/// sonst ist er in keinem Tab mehr.
fn model_pick_after(ws: &mut Workspace) {
    let kind = ws.plugins.pick_kind().map(|k| match k {
        PickKind::Profile => ModelPickKind::Profile,
        PickKind::Body => ModelPickKind::Body,
        _ => ModelPickKind::Sketch,
    });
    match kind {
        None => end_model_pick(ws),
        Some(profile) => {
            let tab = ws.active_tab_mut();
            if tab.state.model_pick.as_ref().map(|p| p.kind) != Some(profile) {
                // Der neueste Wahlmodus gewinnt: die übrigen enden wie mit Esc.
                end_other_picks(tab);
                let mut pick = ModelPick::new(profile);
                pick.others = other_modes(tab);
                tab.state.model_pick = Some(pick);
            }
        }
    }
}

/// Meldet die Befehle der laufenden Plug-ins mit ihrem vorgeschlagenen Kürzel an die
/// Tastenbelegung ([`crate::keymap::Keymap::sync_plugin_commands`]; rechnet nur bei einer
/// Änderung). Der Vorschlag steht nie in der Konfiguration, nur was der Nutzer ändert. Ein Befehl
/// eines Arbeitsbereichs wird mit `"<plug-in>/<arbeitsbereich>"` angemeldet und gilt nur dort;
/// zwei Arbeitsbereiche dürfen dieselbe Taste für verschiedene Befehle haben.
pub fn sync_keys(ws: &mut Workspace) {
    let cmds: Vec<crate::keymap::PluginSeen> = ws
        .plugins
        .host
        .commands()
        .into_iter()
        // Ein Befehl am Platz `hidden` steht auch nicht in der Tastenbelegung.
        .filter(|c| !c.places.contains(&CommandPlace::Hidden))
        .map(|c| {
            let scope = c.workspace.map(|w| format!("{}/{w}", c.plugin));
            (c.full_id, c.shortcut, scope)
        })
        .collect();
    ws.keymap.sync_plugin_commands(&cmds);
}

/// Führt die Befehle aus, deren Taste gedrückt wurde (volle Ids aus
/// [`crate::keymap::dispatch::pressed_plugin_in`]); ein Befehl, den es nicht mehr gibt, tut nichts.
/// Wie jeder Befehl beendet er ein laufendes Werkzeug mit `tool-ended(switched)`
/// ([`crate::plugin_document::run_command`]).
pub fn run_keys(ws: &mut Workspace, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let cmds = ws.plugins.host.commands();
    for id in ids {
        if let Some(c) = cmds.iter().find(|c| c.full_id == *id) {
            let ctx = CommandContext {
                workspace: c.workspace.clone(),
                target: None,
            };
            crate::plugin_document::run_command_in(ws, &c.plugin, &c.command, ctx);
        }
    }
}

/// Speichert den Stand der Plug-ins gleich (nach Schalter, Zurücknehmen, Entfernen im Fenster
/// „Zusatzmodule“): `config.plugins` aus dem Host, vormerken, schreiben. Misslingt das Schreiben,
/// steht ein Hinweis in [`Plugins::note`] (der Stand gilt für die Sitzung und kommt mit dem
/// nächsten gelungenen Schreiben in die Datei).
pub fn persist(ws: &mut Workspace) -> bool {
    write_states(&ws.plugins.host, &ws.plugins.document.files, &mut ws.config);
    ws.plugins_pending = true;
    let written = ws.try_persist_config();
    if !written {
        ws.plugins.note = Some(tr!("plugin-settings-not-saved"));
    }
    written
}

/// Entfernt das vom Nutzer installierte Plug-in `id` (nach der Rückfrage „Plug-in X entfernen?“)
/// und speichert den Stand.
pub fn remove(ws: &mut Workspace, id: &str) {
    if ws.plugins.remove(id, &mut ws.config) {
        persist(ws);
    }
}
