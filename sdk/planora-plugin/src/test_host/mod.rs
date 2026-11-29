//! Der Test-Host: ein nachgebauter Host im Speicher, damit Plug-in-Autoren `cargo test` ohne
//! PlanoraCAD laufen lassen können (Feature `test-host`).
//!
//! ```ignore
//! use planora_plugin::test_host::TestHost;
//! use planora_plugin::types::{CommandContext, DialogEvent};
//!
//! let mut host = TestHost::new();
//! host.start(MeinPlugin::default()).unwrap();
//! host.run_command("hallo", CommandContext { workspace: None, target: None }).unwrap();
//! assert_eq!(host.dialogs()[0].id, "hallo");
//! host.press_ok("hallo").unwrap();
//! assert_eq!(host.status().unwrap().text_key, "status-fertig");
//! ```
//!
//! Der Test steuert wie der Nutzer (Befehl ausführen, Dialogfeld setzen, OK drücken, im Modell
//! wählen, Baum-Ereignisse senden, Rechte erteilen, Netz- und Dateiantworten geben) und prüft
//! danach, was das Plug-in getan hat. Grenzen und feste Fehlerkennungen kommen aus
//! [`crate::limits`], wie im Programm; was der Test-Host nicht nachbildet, steht in
//! [`NOT_EMULATED`].
//!
//! Während jedes Aufrufs des Plug-ins steht der Zustand dieses Test-Hosts in einem
//! `thread_local!`: Tests laufen parallel in eigenen Fäden, jeder `TestHost` hat seine eigene
//! Instanz des Plug-ins. Ein Import außerhalb eines Aufrufs endet mit einer Panik.

pub(crate) mod calls;
mod daten;
mod dokument;
mod texte;
mod ui;

use crate::Plugin;
use crate::Result;
use crate::limits::{CODES, LIMITS};
use crate::text::with_text;
use crate::types::{
    Area, BodyInfo, BodyProps, BodyRecipe, CanvasEvent, ClipTarget, CommandContext, Dialog,
    DialogEvent, DocState, DocumentEvent, Environment, FieldKind, FieldValue, FileFilter, FileMode,
    HostInfo, HttpResponse, JobId, JobOutcome, LayerInfo, LengthUnit, Level, MenuItem, PickKind,
    Picked, Profile, Registration, RequestId, RequestResult, Right, Section, SketchInfo, Status,
    Theme, TreeEvent, TreeNode, Watch,
};
use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use crate::types::Status as StatusMessage;

/// Was der Test-Host nicht wie das Programm nachbildet (die Doku nennt die Liste).
pub const NOT_EMULATED: &[&str] = &[
    "Manifest (plugin.toml): wird nicht gelesen; Rechte, net-hosts und Befehlsplätze prüft der Test-Host nicht, data-mb setzt der Test (TestHost::with_data_mb, Vorgabe 1024)",
    "Netz: keine Verbindung; Antworten gibt der Test (TestHost::answer_net); geprüft werden nur Länge und https, nicht net-hosts, Port, Zugangsdaten und höchstens 4 gleichzeitige Anfragen",
    "Fluent: Nachrichten, Terme, Textwerte, Variablen und Auswahl; Pluralregeln nur wie im Deutschen und Englischen (one bei genau 1), keine Funktionen (NUMBER, DATETIME)",
    "Dialoge: geprüft wird nur die Gesamtgröße (max-dialog-bytes); die Grenzen je Feld, Auswahl, Tabelle und Datei-Dialog folgen mit dem Gleichheitstest (Task 6)",
    "Zahlenfelder: Formeln und Einheiten werden nicht ausgewertet",
    "Kürzen langer Meldungen, Protokolleinträge und Statustexte (4 KiB)",
    "Postfach des Programms: Größe der Warteschlange, Byte-Grenzen und Fristen der Aufrufe",
    "Ausfälle: Absturz, Frist, Speichergrenze und Neustart des Plug-ins",
    "Mehrere Dokumente (Tabs): es gibt ein Dokument; Öffnen, Wechseln und Schließen per TestHost::document_event",
    "Wiederherstellen (Redo) und Abschnitte anderer Plug-ins (max-sections-total-bytes)",
    "Daten- und freigegebener Ordner: Verweise und Junctions, Groß- und Kleinschreibung der Dateisysteme, Zwischendateien auf der Platte",
    "Jobs, Modell, Körper und Zeichenfläche: Teil 2 des Test-Hosts (bis dahin unsupported)",
];

/// Höchstens so viele Ergebnisse (`on-result`) stellt der Test-Host nacheinander zu; mehr deutet
/// auf ein Plug-in, das in `on-result` endlos neu fragt.
const MAX_ZUSTELLUNGEN: usize = 10_000;

/// Platz im eigenen Datenordner, wenn der Test nichts setzt: die Vorgabe von `data-mb` im
/// Manifest (MB).
const DATA_MB_VORGABE: u32 = 1024;

/// Eine Grenze aus [`crate::limits::LIMITS`].
pub(crate) fn grenze(name: &str) -> u64 {
    LIMITS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| *v)
        .unwrap_or_else(|| panic!("planora_plugin::limits kennt die Grenze {name} nicht"))
}

/// Eine Grenze aus [`crate::limits::LIMITS`] als `usize`.
pub(crate) fn grenze_usize(name: &str) -> usize {
    usize::try_from(grenze(name)).unwrap_or(usize::MAX)
}

/// Eine feste Fehlerkennung aus [`crate::limits::CODES`].
pub(crate) fn kennung(code: &str) -> &'static str {
    CODES
        .iter()
        .find(|c| **c == code)
        .copied()
        .unwrap_or_else(|| panic!("planora_plugin::limits kennt die Kennung {code} nicht"))
}

/// Die Art eines Aufrufs des Plug-ins wie im Programm: lesend (Schreiben schlägt fehl) oder
/// schreibend, und ob der Nutzer ihn ausgelöst hat (nur dann geht die Zwischenablage).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Art {
    pub(crate) lesen: bool,
    pub(crate) nutzer: bool,
}

const LESEN: Art = Art {
    lesen: true,
    nutzer: false,
};
const SCHREIBEN: Art = Art {
    lesen: false,
    nutzer: false,
};
const NUTZER: Art = Art {
    lesen: false,
    nutzer: true,
};

/// Eine Anfrage, die auf den Nutzer wartet.
#[derive(Clone, Debug)]
pub(crate) enum Wartend {
    /// `rights.request` für ein Recht ohne Entscheidung.
    Recht(RequestId, Right),
    /// `net.get`, solange das Recht `net` nicht entschieden ist.
    Netz(RequestId, String),
}

/// Ein offener Dialog und seine Werte (wie im Programm: Werte je Feld, beim erneuten Öffnen
/// behält ein Feld gleicher Kennung und Art seinen Wert).
pub(crate) struct OffenerDialog {
    pub(crate) werte: BTreeMap<String, FieldValue>,
}

/// Eine Datei aus dem Datei-Dialog.
#[derive(Default)]
pub(crate) struct Datei {
    pub(crate) bytes: Vec<u8>,
}

/// Ein Schritt im Verlauf: Text und der Abschnitt vor dem Schritt.
pub(crate) struct Schritt {
    pub(crate) label: String,
    pub(crate) vorher: Option<Section>,
}

/// Das aktive Dokument.
pub(crate) struct Dokument {
    pub(crate) id: u64,
    pub(crate) abschnitt: Option<Section>,
    pub(crate) section_rev: u64,
    pub(crate) model_rev: u64,
    pub(crate) verlauf: Vec<Schritt>,
}

impl Dokument {
    fn neu(id: u64) -> Dokument {
        Dokument {
            id,
            abschnitt: None,
            section_rev: 0,
            model_rev: 0,
            verlauf: Vec::new(),
        }
    }
}

/// Ein offener Schritt (`document.begin`/`begin-long`).
pub(crate) struct Transaktion {
    pub(crate) label: String,
    pub(crate) lang: bool,
    /// Das Dokument, in dem der Schritt begann.
    pub(crate) dokument: u64,
    /// `None`: nichts geändert; `Some(None)`: Abschnitt entfernt.
    pub(crate) aenderung: Option<Option<Section>>,
}

/// Der Zustand des Test-Hosts: alles, was die Importe lesen und schreiben.
pub(crate) struct Zustand {
    pub(crate) sprache: String,
    pub(crate) texte: texte::PluginTexte,
    pub(crate) rechte: [Option<bool>; 4],
    pub(crate) aufruf: Option<Art>,
    // Oberfläche
    pub(crate) dialoge: Vec<Dialog>,
    pub(crate) dialog_werte: Vec<OffenerDialog>,
    pub(crate) status: Option<Status>,
    pub(crate) fortschritt: BTreeMap<String, Option<f32>>,
    pub(crate) protokoll: Vec<(Level, String)>,
    pub(crate) meldungen: Vec<(Level, String)>,
    pub(crate) einstellungen: BTreeMap<String, String>,
    pub(crate) zwischenablage: Option<String>,
    // Anfragen und Ergebnisse
    pub(crate) naechste_anfrage: RequestId,
    pub(crate) zustellungen: VecDeque<(RequestId, RequestResult)>,
    pub(crate) wartend: Vec<Wartend>,
    pub(crate) netz_antworten: BTreeMap<String, std::result::Result<HttpResponse, String>>,
    pub(crate) netz_offen: Vec<(RequestId, String)>,
    pub(crate) datei_antwort: Option<Option<Vec<u8>>>,
    pub(crate) datei_offen: Option<RequestId>,
    pub(crate) dateien: BTreeMap<u64, Datei>,
    pub(crate) naechster_griff: u64,
    // Ordner: der Temp-Ordner des Test-Hosts und darin die Bereiche und der freigegebene Ordner
    pub(crate) wurzel: PathBuf,
    pub(crate) data: PathBuf,
    pub(crate) cache: PathBuf,
    pub(crate) folder: PathBuf,
    pub(crate) data_grenze: u64,
    /// Offene Anhänge (`append` bis `finish`) je Ziel (`data/…`, `cache/…`, `folder/…`, Griff).
    pub(crate) anhaenge: BTreeMap<String, Vec<u8>>,
    // Dokument
    pub(crate) dokument: Option<Dokument>,
    pub(crate) naechstes_dokument: u64,
    pub(crate) transaktion: Option<Transaktion>,
    /// Stehen die Programmdienste bereit (Dokument, Dateien, Ordner)? Während `init` nicht, wie
    /// im Programm.
    pub(crate) dienste: bool,
}

/// Index eines Rechts in [`Zustand::rechte`].
fn recht_index(r: Right) -> usize {
    match r {
        Right::Net => 0,
        Right::FsFolder => 1,
        Right::ModelRead => 2,
        Right::ModelWrite => 3,
    }
}

/// Die Kennung eines Rechts wie im Manifest.
pub(crate) fn recht_name(r: Right) -> &'static str {
    match r {
        Right::Net => "net",
        Right::FsFolder => "fs-folder",
        Right::ModelRead => "model-read",
        Right::ModelWrite => "model-write",
    }
}

impl Zustand {
    /// Die Entscheidung über ein Recht (`None`: noch nicht gefragt).
    pub(crate) fn recht(&self, r: Right) -> Option<bool> {
        self.rechte[recht_index(r)]
    }

    /// Fehler, wenn `r` nicht erteilt ist.
    pub(crate) fn recht_noetig(&self, r: Right) -> Result<()> {
        if self.recht(r) == Some(true) {
            return Ok(());
        }
        Err(texte::t("recht-fehlt", &[("right", recht_name(r))]))
    }

    /// Fehler, wenn die Programmdienste fehlen (während `init`), mit dem Text des Programms.
    pub(crate) fn dienste_noetig(&self) -> Result<()> {
        if !self.dienste {
            return Err(texte::t("dienst-fehlt", &[]));
        }
        Ok(())
    }

    /// Fehler, wenn der laufende Aufruf nur lesen darf.
    pub(crate) fn schreibbar(&self) -> Result<()> {
        if self.aufruf.is_some_and(|a| a.lesen) {
            return Err(texte::t("nur-lesen", &[]));
        }
        Ok(())
    }

    /// Eine neue Kennung für eine Anfrage.
    pub(crate) fn anfrage(&mut self) -> RequestId {
        self.naechste_anfrage += 1;
        self.naechste_anfrage
    }

    /// Ende eines Aufrufs: Ein kurzer Schritt ohne `commit` wird verworfen, ein langer bleibt
    /// offen (wie im Programm).
    fn aufruf_ende(&mut self) {
        self.aufruf = None;
        if self.transaktion.as_ref().is_some_and(|t| !t.lang) {
            self.transaktion = None;
        }
    }
}

thread_local! {
    /// Der Zustand des Test-Hosts, dessen Plug-in in diesem Faden gerade läuft.
    static AKTIV: RefCell<Option<Box<Zustand>>> = const { RefCell::new(None) };
}

/// Läuft in diesem Faden gerade ein Aufruf eines Test-Hosts?
fn aktiv() -> bool {
    AKTIV.with(|a| a.try_borrow().is_ok_and(|a| a.is_some()))
}

/// Legt den Zustand nach dem Import zurück, auch wenn er mit einer Panik endet.
struct Zuruecklegen(Option<Box<Zustand>>);

impl Drop for Zuruecklegen {
    fn drop(&mut self) {
        if let Some(z) = self.0.take() {
            AKTIV.with(|a| *a.borrow_mut() = Some(z));
        }
    }
}

/// Ruft `f` mit dem Test-Host des laufenden Aufrufs; außerhalb eines Aufrufs eine Panik.
pub(crate) fn with_current<R>(f: impl FnOnce(&mut dyn calls::Calls) -> R) -> R {
    // Der Zustand wird für die Dauer des Imports herausgenommen: Ein Import ruft nie das
    // Plug-in, darum kann nichts anderes gleichzeitig daran.
    let z = AKTIV.with(|a| a.borrow_mut().take());
    let Some(z) = z else {
        panic!("{}", texte::t("ausserhalb", &[("name", "?")]));
    };
    let mut halter = Zuruecklegen(Some(z));
    let z = halter.0.as_deref_mut();
    f(z.expect("Zustand liegt bereit"))
}

/// Wie [`with_current`], mit dem Namen des Imports in der Panik außerhalb eines Aufrufs.
#[track_caller]
pub(crate) fn with_import<R>(
    schnittstelle: &str,
    funktion: &str,
    f: impl FnOnce(&mut dyn calls::Calls) -> R,
) -> R {
    if !aktiv() {
        let name = format!("{schnittstelle}::{funktion}");
        panic!("{}", texte::t("ausserhalb", &[("name", &name)]));
    }
    with_current(f)
}

/// Das Plug-in ohne seinen Typ: je Export eine Methode (das Merkmal [`Plugin`] verlangt
/// `Default` und lässt sich darum nicht als `dyn` halten). Einige Exporte (Jobs, Modell,
/// Zeichenfläche, Zwischenablage, Umgebung) treibt erst Teil 2 des Test-Hosts an.
#[allow(dead_code)]
trait Instanz: Any {
    fn init(&mut self, info: HostInfo) -> Result<Registration>;
    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<()>;
    fn on_result(&mut self, id: RequestId, result: RequestResult);
    fn shutdown(&mut self);
    fn on_document(&mut self, e: DocumentEvent);
    fn section_upgrade(&mut self, old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>>;
    fn tree(&mut self) -> Vec<TreeNode>;
    fn on_tree(&mut self, node: String, e: TreeEvent);
    fn on_model(&mut self, changed: Vec<u64>);
    fn on_canvas(&mut self, workspace: String, e: CanvasEvent) -> Result<()>;
    fn workspace_tree(&mut self, workspace: String) -> Vec<TreeNode>;
    fn on_workspace_tree(&mut self, workspace: String, node: String, e: TreeEvent);
    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<()>;
    fn context_menu(&mut self, workspace: String, at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem>;
    fn tooltip(&mut self, workspace: String, id: u64) -> Option<String>;
    fn on_settings(&mut self, changed: Vec<String>);
    fn on_environment(&mut self, e: Environment);
    fn on_paste(&mut self, target: ClipTarget, text: String) -> Result<()>;
    fn on_copy(&mut self, target: ClipTarget) -> Result<()>;
    fn on_cut(&mut self, target: ClipTarget) -> Result<()>;
    fn run_job(&mut self, kind: String, input: Vec<u8>) -> Result<Vec<u8>>;
    fn on_job(&mut self, id: JobId, outcome: JobOutcome);
    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<()>;
    /// Eine frische Instanz desselben Typs (ohne `init`, wie für einen Job).
    fn frisch(&self) -> Box<dyn Instanz>;
    fn als_any(&self) -> &dyn Any;
    fn als_any_mut(&mut self) -> &mut dyn Any;
}

impl<P: Plugin> Instanz for P {
    fn init(&mut self, info: HostInfo) -> Result<Registration> {
        Plugin::init(self, info)
    }
    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<()> {
        Plugin::handle_dialog(self, id, event)
    }
    fn on_result(&mut self, id: RequestId, result: RequestResult) {
        Plugin::on_result(self, id, result)
    }
    fn shutdown(&mut self) {
        Plugin::shutdown(self)
    }
    fn on_document(&mut self, e: DocumentEvent) {
        Plugin::on_document(self, e)
    }
    fn section_upgrade(&mut self, old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>> {
        Plugin::section_upgrade(self, old_schema, bytes)
    }
    fn tree(&mut self) -> Vec<TreeNode> {
        Plugin::tree(self)
    }
    fn on_tree(&mut self, node: String, e: TreeEvent) {
        Plugin::on_tree(self, node, e)
    }
    fn on_model(&mut self, changed: Vec<u64>) {
        Plugin::on_model(self, changed)
    }
    fn on_canvas(&mut self, workspace: String, e: CanvasEvent) -> Result<()> {
        Plugin::on_canvas(self, workspace, e)
    }
    fn workspace_tree(&mut self, workspace: String) -> Vec<TreeNode> {
        Plugin::workspace_tree(self, workspace)
    }
    fn on_workspace_tree(&mut self, workspace: String, node: String, e: TreeEvent) {
        Plugin::on_workspace_tree(self, workspace, node, e)
    }
    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<()> {
        Plugin::run_command_in(self, id, ctx)
    }
    fn context_menu(&mut self, workspace: String, at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem> {
        Plugin::context_menu(self, workspace, at, ids)
    }
    fn tooltip(&mut self, workspace: String, id: u64) -> Option<String> {
        Plugin::tooltip(self, workspace, id)
    }
    fn on_settings(&mut self, changed: Vec<String>) {
        Plugin::on_settings(self, changed)
    }
    fn on_environment(&mut self, e: Environment) {
        Plugin::on_environment(self, e)
    }
    fn on_paste(&mut self, target: ClipTarget, text: String) -> Result<()> {
        Plugin::on_paste(self, target, text)
    }
    fn on_copy(&mut self, target: ClipTarget) -> Result<()> {
        Plugin::on_copy(self, target)
    }
    fn on_cut(&mut self, target: ClipTarget) -> Result<()> {
        Plugin::on_cut(self, target)
    }
    fn run_job(&mut self, kind: String, input: Vec<u8>) -> Result<Vec<u8>> {
        Plugin::run_job(self, kind, input)
    }
    fn on_job(&mut self, id: JobId, outcome: JobOutcome) {
        Plugin::on_job(self, id, outcome)
    }
    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<()> {
        Plugin::on_edit_body(self, body, params)
    }
    fn frisch(&self) -> Box<dyn Instanz> {
        Box::new(P::default())
    }
    fn als_any(&self) -> &dyn Any {
        self
    }
    fn als_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Zähler für die Namen der Temp-Ordner (je Prozess).
static ORDNER_ZAEHLER: AtomicU64 = AtomicU64::new(0);

/// Ein nachgebauter PlanoraCAD-Host für `cargo test` (siehe Moduldoku).
pub struct TestHost {
    /// `None` nur während eines Aufrufs (dann steht er in `AKTIV`).
    zustand: Option<Box<Zustand>>,
    /// Die Instanz des Plug-ins (`None` vor `start` und während eines Aufrufs).
    plugin: Option<Box<dyn Instanz>>,
    gestartet: bool,
    registrierung: Option<Registration>,
    /// Der zuletzt gelesene Baum (`tree`).
    baum: Vec<TreeNode>,
}

impl Default for TestHost {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TestHost {
    fn drop(&mut self) {
        if let Some(z) = &self.zustand {
            let _ = std::fs::remove_dir_all(&z.wurzel);
        }
    }
}

/// Legt den Zustand und das Plug-in nach einem Aufruf zurück, auch nach einer Panik.
struct Aufruf<'a> {
    zustand: &'a mut Option<Box<Zustand>>,
}

impl Drop for Aufruf<'_> {
    fn drop(&mut self) {
        let z = AKTIV.with(|a| a.borrow_mut().take());
        if let Some(mut z) = z {
            z.aufruf_ende();
            *self.zustand = Some(z);
        }
    }
}

impl TestHost {
    /// Ein Test-Host mit Sprache `en`, hellem Design und Einheit mm; Rechte unentschieden, ein
    /// leeres Dokument offen, eigener Temp-Ordner für Daten und den freigegebenen Ordner.
    pub fn new() -> TestHost {
        let n = ORDNER_ZAEHLER.fetch_add(1, Ordering::Relaxed);
        let wurzel =
            std::env::temp_dir().join(format!("planora-test-host-{}-{n}", std::process::id()));
        // Ein Rest eines früheren Laufs mit derselben Prozessnummer.
        let _ = std::fs::remove_dir_all(&wurzel);
        for teil in ["data", "cache", "folder"] {
            std::fs::create_dir_all(wurzel.join(teil))
                .unwrap_or_else(|e| panic!("TestHost: {}: {e}", wurzel.display()));
        }
        let zustand = Zustand {
            sprache: "en".to_string(),
            texte: texte::PluginTexte::default(),
            rechte: [None; 4],
            aufruf: None,
            dialoge: Vec::new(),
            dialog_werte: Vec::new(),
            status: None,
            fortschritt: BTreeMap::new(),
            protokoll: Vec::new(),
            meldungen: Vec::new(),
            einstellungen: BTreeMap::new(),
            zwischenablage: None,
            naechste_anfrage: 0,
            zustellungen: VecDeque::new(),
            wartend: Vec::new(),
            netz_antworten: BTreeMap::new(),
            netz_offen: Vec::new(),
            datei_antwort: None,
            datei_offen: None,
            dateien: BTreeMap::new(),
            naechster_griff: 0,
            data: wurzel.join("data"),
            cache: wurzel.join("cache"),
            folder: wurzel.join("folder"),
            wurzel,
            data_grenze: u64::from(DATA_MB_VORGABE) << 20,
            anhaenge: BTreeMap::new(),
            dokument: Some(Dokument::neu(1)),
            naechstes_dokument: 2,
            transaktion: None,
            dienste: false,
        };
        TestHost {
            zustand: Some(Box::new(zustand)),
            plugin: None,
            gestartet: false,
            registrierung: None,
            baum: Vec::new(),
        }
    }

    /// Die Sprache des Programms (für `host-info` und `i18n.text`).
    pub fn with_language(mut self, lang: &str) -> TestHost {
        self.z_mut().sprache = lang.to_string();
        self
    }

    /// Eine Fluent-Datei des Plug-ins für `lang` (wie `languages/<lang>.ftl`).
    pub fn with_texts(mut self, lang: &str, ftl: &str) -> TestHost {
        self.z_mut().texte.add(lang, ftl);
        self
    }

    /// Platz im eigenen Datenordner in MB (wie `data-mb` im Manifest).
    pub fn with_data_mb(mut self, mb: u32) -> TestHost {
        self.z_mut().data_grenze = u64::from(mb) << 20;
        self
    }

    fn z(&self) -> &Zustand {
        self.zustand
            .as_deref()
            .unwrap_or_else(|| panic!("{}", texte::t("verschachtelt", &[])))
    }

    fn z_mut(&mut self) -> &mut Zustand {
        self.zustand
            .as_deref_mut()
            .unwrap_or_else(|| panic!("{}", texte::t("verschachtelt", &[])))
    }

    /// Ruft das Plug-in mit dem Zustand dieses Hosts im Faden.
    fn aufruf<R>(&mut self, art: Art, f: impl FnOnce(&mut dyn Instanz) -> R) -> R {
        let Some(mut plugin) = self.plugin.take() else {
            panic!("{}", texte::t("nicht-gestartet", &[]));
        };
        let r = {
            let mut z = self
                .zustand
                .take()
                .unwrap_or_else(|| panic!("{}", texte::t("verschachtelt", &[])));
            z.aufruf = Some(art);
            AKTIV.with(|a| {
                let mut a = a.borrow_mut();
                assert!(a.is_none(), "{}", texte::t("verschachtelt", &[]));
                *a = Some(z);
            });
            let _zurueck = Aufruf {
                zustand: &mut self.zustand,
            };
            f(&mut *plugin)
        };
        self.plugin = Some(plugin);
        r
    }

    /// Stellt die Ergebnisse der Anfragen zu (`on-result`), bis keine mehr warten.
    fn zustellen(&mut self) {
        if self.plugin.is_none() {
            return;
        }
        for _ in 0..MAX_ZUSTELLUNGEN {
            let Some((id, result)) = self.z_mut().zustellungen.pop_front() else {
                return;
            };
            self.aufruf(SCHREIBEN, |p| p.on_result(id, result));
        }
        let max = MAX_ZUSTELLUNGEN.to_string();
        panic!("{}", texte::t("endlos", &[("max", &max)]));
    }

    fn gestartet_pruefen(&self) {
        assert!(self.gestartet, "{}", texte::t("nicht-gestartet", &[]));
    }

    /// Startet das Plug-in (`init`) und gibt seine Anmeldung zurück.
    pub fn start<P: Plugin>(&mut self, plugin: P) -> Result<Registration> {
        assert!(!self.gestartet, "{}", texte::t("schon-gestartet", &[]));
        self.plugin = Some(Box::new(plugin));
        let info = {
            let z = self.z();
            HostInfo {
                api_version: crate::API_VERSION.to_string(),
                program_version: format!("test-host {}", env!("CARGO_PKG_VERSION")),
                language: z.sprache.clone(),
                theme: Theme::Light,
                unit: LengthUnit::Mm,
                decimal: dezimal(&z.sprache).to_string(),
                settings: z
                    .einstellungen
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            }
        };
        // `init` ist im Programm nicht schreibgeschützt (etwa für den eigenen Datenordner) und
        // kein Aufruf des Nutzers.
        // Während `init` fehlen wie im Programm die Programmdienste (Dokument, Dateien, Ordner).
        self.z_mut().dienste = false;
        let r = self.aufruf(SCHREIBEN, |p| p.init(info));
        self.z_mut().dienste = true;
        match &r {
            Ok(reg) => {
                self.gestartet = true;
                self.registrierung = Some(reg.clone());
                self.zustellen();
            }
            Err(_) => self.plugin = None,
        }
        r
    }

    /// Die Instanz des Plug-ins (zum Prüfen seines Zustands); `None` vor `start` oder bei einem
    /// anderen Typ.
    pub fn plugin<P: Plugin>(&self) -> Option<&P> {
        self.plugin.as_ref()?.als_any().downcast_ref()
    }

    /// Wie [`Self::plugin`], veränderlich.
    pub fn plugin_mut<P: Plugin>(&mut self) -> Option<&mut P> {
        self.plugin.as_mut()?.als_any_mut().downcast_mut()
    }

    /// Die Anmeldung aus `init`.
    pub fn registration(&self) -> Option<&Registration> {
        self.registrierung.as_ref()
    }

    /// Der Nutzer erteilt das Recht `r` (auch als Antwort auf eine wartende Nachfrage).
    pub fn grant(&mut self, r: Right) {
        self.entscheiden(r, true);
    }

    /// Der Nutzer verweigert das Recht `r` (auch als Antwort auf eine wartende Nachfrage).
    pub fn deny(&mut self, r: Right) {
        self.entscheiden(r, false);
    }

    fn entscheiden(&mut self, r: Right, erlaubt: bool) {
        let z = self.z_mut();
        z.rechte[recht_index(r)] = Some(erlaubt);
        let wartend = std::mem::take(&mut z.wartend);
        for w in wartend {
            match w {
                Wartend::Recht(id, wr) if recht_index(wr) == recht_index(r) => {
                    let e = if erlaubt {
                        RequestResult::Granted
                    } else {
                        RequestResult::Denied
                    };
                    z.zustellungen.push_back((id, e));
                }
                Wartend::Netz(id, url) if r == Right::Net => {
                    if erlaubt {
                        z.netz_offen.push((id, url));
                    } else {
                        z.zustellungen.push_back((id, RequestResult::Denied));
                    }
                }
                other => z.wartend.push(other),
            }
        }
        z.netz_beantworten();
        self.zustellen();
    }

    /// Die Antwort auf `net.get(url)` (auch für Anfragen, die schon warten). `Err` kommt als
    /// `request-result::failed`.
    pub fn answer_net(&mut self, url: &str, answer: std::result::Result<HttpResponse, String>) {
        let z = self.z_mut();
        z.netz_antworten.insert(url.to_string(), answer);
        z.netz_beantworten();
        self.zustellen();
    }

    /// Die Antwort auf das nächste `ui.choose-file` (oder das wartende): `Some(bytes)` wählt eine
    /// Datei mit diesem Inhalt (beim Speichern: Anfangsinhalt), `None` bricht ab.
    pub fn answer_file(&mut self, chosen: Option<Vec<u8>>) {
        let z = self.z_mut();
        match z.datei_offen.take() {
            Some(id) => z.datei_zustellen(id, chosen),
            None => z.datei_antwort = Some(chosen),
        }
        self.zustellen();
    }

    /// Der Inhalt einer Datei aus dem Datei-Dialog (Griff aus `request-result::file`).
    pub fn file(&self, handle: u64) -> Option<&[u8]> {
        self.z().dateien.get(&handle).map(|d| d.bytes.as_slice())
    }

    /// Der Nutzer ruft den Befehl `id` auf.
    pub fn run_command(&mut self, id: &str, ctx: CommandContext) -> Result<()> {
        self.gestartet_pruefen();
        let bekannt = self
            .registrierung
            .as_ref()
            .is_some_and(|r| r.commands.iter().any(|c| c.id == id));
        if !bekannt {
            return Err(texte::t("befehl-fehlt", &[("id", id)]));
        }
        let id = id.to_string();
        let r = self.aufruf(NUTZER, |p| p.run_command_in(id, ctx));
        self.zustellen();
        r
    }

    /// Ein Ereignis des offenen Dialogs `dialog`, wie es das Programm schickt: `changed`
    /// übernimmt den Wert, `ok` und `cancel` schließen den Dialog vorher.
    pub fn dialog_event(&mut self, dialog: &str, ev: DialogEvent) -> Result<()> {
        self.gestartet_pruefen();
        let Some(i) = self.z().dialoge.iter().position(|d| d.id == dialog) else {
            return Err(texte::t("dialog-fehlt", &[("id", dialog)]));
        };
        match &ev {
            DialogEvent::Changed((feld, wert)) => {
                self.feld_pruefen(i, feld, wert)?;
                self.z_mut().dialog_werte[i]
                    .werte
                    .insert(feld.clone(), wert.clone());
            }
            DialogEvent::Ok(_) | DialogEvent::Cancel => {
                let z = self.z_mut();
                z.dialoge.remove(i);
                z.dialog_werte.remove(i);
            }
        }
        let dialog = dialog.to_string();
        let r = self.aufruf(NUTZER, |p| p.handle_dialog(dialog, ev));
        self.zustellen();
        r
    }

    /// Passt `wert` zum Feld `feld` des Dialogs `i`?
    fn feld_pruefen(&self, i: usize, feld: &str, wert: &FieldValue) -> Result<()> {
        let d = &self.z().dialoge[i];
        let Some(f) = d.fields.iter().find(|f| f.id == feld) else {
            return Err(texte::t(
                "feld-fehlt",
                &[("dialog", &d.id), ("field", feld)],
            ));
        };
        let passt = match (&f.kind, wert) {
            (FieldKind::Text(_), FieldValue::Text(_))
            | (FieldKind::Number(_), FieldValue::Number(_))
            | (FieldKind::Toggle(_), FieldValue::Toggle(_))
            | (FieldKind::Choice(_) | FieldKind::Buttons(_), FieldValue::Choice(_))
            | (FieldKind::Table(_), FieldValue::Table(_)) => true,
            (FieldKind::Pick(k), FieldValue::Picked(p)) => matches!(
                (k, p),
                (PickKind::Sketch, Picked::Sketch(_))
                    | (PickKind::Profile, Picked::Profile(_))
                    | (PickKind::Body, Picked::Body(_))
                    | (_, Picked::None)
            ),
            _ => false,
        };
        if !passt {
            return Err(texte::t("feld-art", &[("field", feld)]));
        }
        Ok(())
    }

    /// Der Nutzer setzt das Feld `field` des Dialogs `dialog` (`changed`).
    pub fn set_field(&mut self, dialog: &str, field: &str, value: FieldValue) -> Result<()> {
        if matches!(value, FieldValue::Picked(_)) {
            return self.pick_value(dialog, field, value);
        }
        self.dialog_event(dialog, DialogEvent::Changed((field.to_string(), value)))
    }

    /// Der Nutzer wählt im Modell für das Wahlfeld `field` (braucht `model-read` wie im
    /// Programm).
    pub fn pick(&mut self, dialog: &str, field: &str, picked: Picked) -> Result<()> {
        self.pick_value(dialog, field, FieldValue::Picked(picked))
    }

    /// Der Nutzer wählt den Körper `body` für das Wahlfeld `field` (Körper wählen).
    pub fn pick_body(&mut self, dialog: &str, field: &str, body: u64) -> Result<()> {
        self.pick(dialog, field, Picked::Body(body))
    }

    fn pick_value(&mut self, dialog: &str, field: &str, value: FieldValue) -> Result<()> {
        if self.z().recht(Right::ModelRead) != Some(true) {
            return Err(texte::t("wahl-recht", &[]));
        }
        self.dialog_event(dialog, DialogEvent::Changed((field.to_string(), value)))
    }

    /// Der Nutzer drückt „OK“: `ok` mit den Werten aller Felder.
    pub fn press_ok(&mut self, dialog: &str) -> Result<()> {
        let Some(i) = self.z().dialoge.iter().position(|d| d.id == dialog) else {
            return Err(texte::t("dialog-fehlt", &[("id", dialog)]));
        };
        let z = self.z();
        let werte = z.dialoge[i]
            .fields
            .iter()
            .filter_map(|f| {
                z.dialog_werte[i]
                    .werte
                    .get(&f.id)
                    .map(|v| (f.id.clone(), v.clone()))
            })
            .collect();
        self.dialog_event(dialog, DialogEvent::Ok(werte))
    }

    /// Der Nutzer drückt „Abbrechen“ (oder schließt den Dialog).
    pub fn press_cancel(&mut self, dialog: &str) -> Result<()> {
        self.dialog_event(dialog, DialogEvent::Cancel)
    }

    /// Die offenen Dialoge in der Reihenfolge des Öffnens.
    pub fn dialogs(&self) -> &[Dialog] {
        &self.z().dialoge
    }

    /// Der aktuelle Wert eines Felds eines offenen Dialogs.
    pub fn field(&self, dialog: &str, field: &str) -> Option<&FieldValue> {
        let z = self.z();
        let i = z.dialoge.iter().position(|d| d.id == dialog)?;
        z.dialog_werte[i].werte.get(field)
    }

    /// Die letzte Meldung in der Statuszeile.
    pub fn status(&self) -> Option<&StatusMessage> {
        self.z().status.as_ref()
    }

    /// Der Fortschrittsbalken `key`: `None` kein Balken, `Some(None)` unbestimmt, sonst der
    /// Anteil (auf 0 bis 1 begrenzt).
    pub fn progress(&self, key: &str) -> Option<Option<f32>> {
        self.z().fortschritt.get(key).copied()
    }

    /// Das Protokoll (`log.write`).
    pub fn log(&self) -> &[(Level, String)] {
        &self.z().protokoll
    }

    /// Die Meldungen an den Nutzer (`ui.message`).
    pub fn messages(&self) -> &[(Level, String)] {
        &self.z().meldungen
    }

    /// Der Nutzer ändert eine Einstellung des Plug-ins; bei neuem Wert folgt `on-settings`.
    pub fn set_setting(&mut self, key: &str, value: &str) {
        let max = grenze_usize("max-setting-value");
        if value.len() > max {
            let max = max.to_string();
            panic!(
                "{}",
                texte::t("einstellung-lang", &[("key", key), ("max", &max)])
            );
        }
        let z = self.z_mut();
        if z.einstellungen.get(key).map(String::as_str) == Some(value) {
            return;
        }
        z.einstellungen.insert(key.to_string(), value.to_string());
        if self.gestartet {
            let changed = vec![key.to_string()];
            self.aufruf(LESEN, |p| p.on_settings(changed));
            self.zustellen();
        }
    }

    /// Was das Plug-in zuletzt in die Zwischenablage schrieb.
    pub fn clipboard(&self) -> Option<&str> {
        self.z().zwischenablage.as_deref()
    }

    /// Der Bereich `data` des eigenen Datenordners (eigener Temp-Ordner, beim Drop gelöscht).
    pub fn data_dir(&self) -> &Path {
        self.z().bereich(Area::Data)
    }

    /// Der Bereich `cache` des eigenen Datenordners.
    pub fn cache_dir(&self) -> &Path {
        self.z().bereich(Area::Cache)
    }

    /// Der freigegebene Ordner (`folder`, Recht `fs-folder`): Der Test legt hier Dateien ab und
    /// liest, was das Plug-in schrieb.
    pub fn folder_dir(&self) -> &Path {
        self.z().ordner()
    }

    /// Der Abschnitt des Plug-ins im Dokument (ohne offenen Schritt).
    pub fn section(&self) -> Option<&Section> {
        self.z().dokument.as_ref()?.abschnitt.as_ref()
    }

    /// Kennung und Stand des Dokuments wie `document.state` (`None`: kein Dokument).
    pub fn document_state(&self) -> Option<DocState> {
        self.z().zustand_dokument()
    }

    /// Die Texte der Schritte im Verlauf, ältester zuerst (übersetzt wie im Programm, ohne Text
    /// der Schlüssel selbst).
    pub fn undo_labels(&self) -> Vec<String> {
        self.z()
            .dokument
            .as_ref()
            .map(|d| d.verlauf.iter().map(|s| s.label.clone()).collect())
            .unwrap_or_default()
    }

    /// Der Nutzer macht den letzten Schritt rückgängig; danach `on-document(changed-by-undo)`.
    /// `false`, wenn es keinen gibt.
    pub fn undo(&mut self) -> bool {
        if !self.z_mut().rueckgaengig() {
            return false;
        }
        if self.gestartet {
            self.aufruf(LESEN, |p| p.on_document(DocumentEvent::ChangedByUndo));
            self.zustellen();
        }
        true
    }

    /// Ein Ereignis des Dokuments: `opened` und `switched` machen ein neues, leeres Dokument
    /// aktiv, `closed` lässt keins offen; ein offener langer Schritt wird dabei verworfen
    /// (`step-cancelled` folgt). Danach `on-document`.
    pub fn document_event(&mut self, e: DocumentEvent) {
        let verworfen = self.z_mut().dokument_ereignis(e);
        if !self.gestartet {
            return;
        }
        self.aufruf(LESEN, |p| p.on_document(e));
        if verworfen {
            self.aufruf(LESEN, |p| p.on_document(DocumentEvent::StepCancelled));
        }
        self.zustellen();
    }

    /// Der Baum des Plug-ins (`tree`), geprüft auf die Grenzen; über den Grenzen ein Eintrag im
    /// Protokoll und ein leerer Baum.
    pub fn tree(&mut self) -> Vec<TreeNode> {
        self.gestartet_pruefen();
        let nodes = self.aufruf(LESEN, |p| p.tree());
        self.zustellen();
        let nodes = self.baum_pruefen(nodes);
        self.baum = nodes.clone();
        nodes
    }

    /// Der Baum eines Arbeitsbereichs (`workspace-tree`).
    pub fn workspace_tree(&mut self, workspace: &str) -> Result<Vec<TreeNode>> {
        self.arbeitsbereich_pruefen(workspace)?;
        let w = workspace.to_string();
        let nodes = self.aufruf(LESEN, |p| p.workspace_tree(w));
        self.zustellen();
        Ok(self.baum_pruefen(nodes))
    }

    fn arbeitsbereich_pruefen(&self, workspace: &str) -> Result<()> {
        self.gestartet_pruefen();
        let bekannt = self
            .registrierung
            .as_ref()
            .is_some_and(|r| r.workspaces.iter().any(|w| w.id == workspace));
        if !bekannt {
            return Err(texte::t("arbeitsbereich-fehlt", &[("id", workspace)]));
        }
        Ok(())
    }

    fn baum_pruefen(&mut self, nodes: Vec<TreeNode>) -> Vec<TreeNode> {
        let max_knoten = grenze_usize("max-tree-nodes");
        let max_befehle = grenze_usize("max-tree-commands");
        let max_text = grenze_usize("max-tree-string");
        let zu_viel = nodes.len() > max_knoten
            || nodes.iter().any(|n| {
                n.commands.len() > max_befehle
                    || n.id.len() > max_text
                    || n.label.len() > max_text
                    || n.commands.iter().any(|c| c.len() > max_text)
            });
        if zu_viel {
            let text = texte::t("baum-grenze", &[]);
            self.z_mut().protokoll.push((Level::Warning, text));
            return Vec::new();
        }
        nodes
    }

    /// Ein Ereignis eines Baumknotens, wie der Nutzer es auslöst (der Knoten muss im Baum stehen,
    /// ein Befehl am Knoten). Auswählen liest nur, Sichtbarkeit und Befehle dürfen schreiben.
    pub fn tree_event(&mut self, node: &str, e: TreeEvent) -> Result<()> {
        let nodes = self.tree();
        knoten_pruefen(&nodes, node, &e)?;
        let art = if matches!(e, TreeEvent::Select) {
            LESEN
        } else {
            SCHREIBEN
        };
        let node = node.to_string();
        self.aufruf(art, |p| p.on_tree(node, e));
        self.zustellen();
        Ok(())
    }

    /// Ein Ereignis eines Knotens im Baum des Arbeitsbereichs `workspace`.
    pub fn workspace_tree_event(
        &mut self,
        workspace: &str,
        node: &str,
        e: TreeEvent,
    ) -> Result<()> {
        let nodes = self.workspace_tree(workspace)?;
        knoten_pruefen(&nodes, node, &e)?;
        let art = if matches!(e, TreeEvent::Select) {
            LESEN
        } else {
            SCHREIBEN
        };
        let (w, node) = (workspace.to_string(), node.to_string());
        self.aufruf(art, |p| p.on_workspace_tree(w, node, e));
        self.zustellen();
        Ok(())
    }
}

/// Steht der Knoten im Baum und hat er den Befehl des Ereignisses?
fn knoten_pruefen(nodes: &[TreeNode], node: &str, e: &TreeEvent) -> Result<()> {
    let Some(n) = nodes.iter().find(|n| n.id == node) else {
        return Err(texte::t("knoten-fehlt", &[("id", node)]));
    };
    if let TreeEvent::Command(c) = e
        && !n.commands.iter().any(|x| x == c)
    {
        return Err(texte::t("knoten-befehl", &[("id", node), ("command", c)]));
    }
    Ok(())
}

/// Das Dezimalzeichen zur Sprache (Komma im Deutschen, sonst Punkt).
fn dezimal(sprache: &str) -> &'static str {
    if sprache
        .get(..2)
        .is_some_and(|l| l.eq_ignore_ascii_case("de"))
    {
        ","
    } else {
        "."
    }
}

/// Fehler „im Test-Host noch nicht nachgebildet“ (Teil 2) mit der Kennung `unsupported`.
fn teil_2(name: &str) -> String {
    with_text(
        kennung("unsupported"),
        &texte::t("teil-2", &[("name", name)]),
    )
}

impl calls::Calls for Zustand {
    fn log_write(&mut self, level: Level, text: &str) {
        self.protokoll.push((level, text.to_string()));
    }
    fn i18n_text(&mut self, key: &str, args: &[(String, String)]) -> String {
        self.texte.text(&self.sprache, key, args)
    }
    fn ui_message(&mut self, level: Level, text: &str) {
        self.meldungen.push((level, text.to_string()));
    }
    fn ui_open_dialog(&mut self, d: &Dialog) -> Result<()> {
        self.dialog_oeffnen(d)
    }
    fn ui_close_dialog(&mut self, id: &str) {
        self.dialog_schliessen(id);
    }
    fn ui_choose_file(
        &mut self,
        mode: FileMode,
        filters: &[FileFilter],
        suggested: &str,
    ) -> RequestId {
        self.datei_waehlen(mode, filters, suggested)
    }
    fn ui_status(&mut self, s: &Status) {
        self.status = Some(s.clone());
    }
    fn ui_progress(&mut self, key: &str, _label_key: &str, fraction: Option<f32>) {
        let anteil = fraction.filter(|f| !f.is_nan()).map(|f| f.clamp(0.0, 1.0));
        self.fortschritt.insert(key.to_string(), anteil);
    }
    fn ui_progress_done(&mut self, key: &str) {
        self.fortschritt.remove(key);
    }
    fn rights_request(&mut self, r: Right) -> RequestId {
        self.recht_anfragen(r)
    }
    fn rights_granted(&mut self, r: Right) -> bool {
        self.recht(r) == Some(true)
    }
    fn net_get(&mut self, url: &str) -> Result<RequestId> {
        self.netz_abrufen(url)
    }
    fn document_get(&mut self) -> Option<Section> {
        self.abschnitt_lesen()
    }
    fn document_begin(&mut self, label_key: &str, args: &[(String, String)]) -> Result<()> {
        self.schritt_beginnen(label_key, args, false)
    }
    fn document_begin_long(&mut self, label_key: &str, args: &[(String, String)]) -> Result<()> {
        self.schritt_beginnen(label_key, args, true)
    }
    fn document_set(&mut self, s: &Section) -> Result<()> {
        self.abschnitt_setzen(Some(s))
    }
    fn document_remove(&mut self) -> Result<()> {
        self.abschnitt_setzen(None)
    }
    fn document_commit(&mut self) -> Result<()> {
        self.schritt_abschliessen()
    }
    fn document_rollback(&mut self) {
        self.transaktion = None;
    }
    fn document_state(&mut self) -> Option<DocState> {
        self.zustand_dokument()
    }
    fn files_read(&mut self, h: u64) -> Result<Vec<u8>> {
        self.datei_lesen(h)
    }
    fn files_write(&mut self, h: u64, bytes: &[u8]) -> Result<()> {
        self.datei_schreiben(h, bytes)
    }
    fn files_size(&mut self, h: u64) -> Result<u64> {
        self.datei(h).map(|d| d.bytes.len() as u64)
    }
    fn files_read_at(&mut self, h: u64, offset: u64, len: u32) -> Result<Vec<u8>> {
        self.datei_lesen_ab(h, offset, len)
    }
    fn files_append(&mut self, h: u64, bytes: &[u8]) -> Result<()> {
        self.datei_anhaengen(h, bytes)
    }
    fn files_finish(&mut self, h: u64) -> Result<()> {
        self.datei_abschliessen(h)
    }
    fn files_abort(&mut self, h: u64) {
        self.anhaenge.remove(&daten::griff_ziel(h));
    }
    fn folder_list(&mut self, rel: &str) -> Result<Vec<String>> {
        self.ordner_liste(rel)
    }
    fn folder_read(&mut self, rel: &str) -> Result<Vec<u8>> {
        self.ordner_lesen(rel)
    }
    fn folder_write(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        self.ordner_schreiben(rel, bytes)
    }
    fn folder_size(&mut self, rel: &str) -> Result<u64> {
        self.ordner_groesse(rel)
    }
    fn folder_read_at(&mut self, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>> {
        self.ordner_lesen_ab(rel, offset, len)
    }
    fn folder_append(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        self.ordner_anhaengen(rel, bytes)
    }
    fn folder_finish(&mut self, rel: &str) -> Result<()> {
        self.ordner_abschliessen(rel)
    }
    fn folder_abort(&mut self, rel: &str) {
        self.ordner_verwerfen(rel);
    }
    fn data_list(&mut self, a: Area, rel: &str) -> Result<Vec<String>> {
        self.daten_liste(a, rel)
    }
    fn data_size(&mut self, a: Area, rel: &str) -> Result<u64> {
        self.daten_groesse(a, rel)
    }
    fn data_read(&mut self, a: Area, rel: &str) -> Result<Vec<u8>> {
        self.daten_lesen(a, rel)
    }
    fn data_read_at(&mut self, a: Area, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>> {
        self.daten_lesen_ab(a, rel, offset, len)
    }
    fn data_write(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()> {
        self.daten_schreiben(a, rel, bytes)
    }
    fn data_append(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()> {
        self.daten_anhaengen(a, rel, bytes)
    }
    fn data_finish(&mut self, a: Area, rel: &str) -> Result<()> {
        self.daten_abschliessen(a, rel)
    }
    fn data_abort(&mut self, a: Area, rel: &str) {
        self.daten_verwerfen(a, rel);
    }
    fn data_remove(&mut self, a: Area, rel: &str) -> Result<()> {
        self.daten_entfernen(a, rel)
    }
    fn data_usage(&mut self) -> u64 {
        self.belegt()
    }

    // Teil 2 (Jobs, Modell, Körper, Zeichenfläche): bis dahin `unsupported`.
    fn job_start(
        &mut self,
        _kind: &str,
        _input: &[u8],
        _label_key: &str,
        _label_args: &[(String, String)],
        _watch: Watch,
    ) -> Result<JobId> {
        Err(teil_2("job.start"))
    }
    fn job_cancel(&mut self, _id: JobId) {}
    fn job_ctx_progress(&mut self, _fraction: Option<f32>) {}
    fn job_ctx_cancelled(&mut self) -> bool {
        false
    }
    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>> {
        Err(teil_2("model.sketches"))
    }
    fn model_profiles(&mut self, _sketch: u64) -> Result<Vec<Profile>> {
        Err(teil_2("model.profiles"))
    }
    fn model_bodies(&mut self) -> Result<Vec<BodyInfo>> {
        Err(teil_2("model.bodies"))
    }
    fn model_distance(&mut self, _a: u64, _b: u64) -> Result<f64> {
        Err(teil_2("model.distance"))
    }
    fn model_interference(&mut self, _a: u64, _b: u64) -> Result<f64> {
        Err(teil_2("model.interference"))
    }
    fn model_highlight(&mut self, _bodies: &[u64]) {}
    fn model_profile(&mut self, _sketch: u64, _key: &str) -> Result<Option<Profile>> {
        Err(teil_2("model.profile"))
    }
    fn bodies_insert(
        &mut self,
        _recipe: &BodyRecipe,
        _props: &BodyProps,
        _params: &[u8],
    ) -> Result<u64> {
        Err(teil_2("bodies.insert"))
    }
    fn bodies_replace(
        &mut self,
        _body: u64,
        _recipe: &BodyRecipe,
        _props: &BodyProps,
        _params: &[u8],
    ) -> Result<()> {
        Err(teil_2("bodies.replace"))
    }
    fn bodies_remove(&mut self, _body: u64) -> Result<()> {
        Err(teil_2("bodies.remove"))
    }
    fn bodies_own(&mut self) -> Result<Vec<BodyInfo>> {
        Err(teil_2("bodies.own"))
    }
    fn canvas_upsert(&mut self, _workspace: &str, _layer: &str, _elements: &[u8]) -> Result<()> {
        Err(teil_2("canvas.upsert"))
    }
    fn canvas_remove(&mut self, _workspace: &str, _layer: &str, _ids: &[u8]) -> Result<()> {
        Err(teil_2("canvas.remove"))
    }
    fn canvas_clear_layer(&mut self, _workspace: &str, _layer: &str) -> Result<()> {
        Err(teil_2("canvas.clear-layer"))
    }
    fn canvas_set_layers(&mut self, _workspace: &str, _layers: &[LayerInfo]) -> Result<()> {
        Err(teil_2("canvas.set-layers"))
    }
    fn canvas_set_snap_points(
        &mut self,
        _workspace: &str,
        _layer: &str,
        _points: &[u8],
    ) -> Result<()> {
        Err(teil_2("canvas.set-snap-points"))
    }
    fn canvas_set_drag_layer(&mut self, _workspace: &str, _ids: &[u8]) -> Result<()> {
        Err(teil_2("canvas.set-drag-layer"))
    }
    fn canvas_set_selection(&mut self, _workspace: &str, _ids: &[u8]) -> Result<()> {
        Err(teil_2("canvas.set-selection"))
    }
    fn canvas_set_cursor_hint(&mut self, _text_key: &str) {}
    fn canvas_fit_view(&mut self, _workspace: &str) {}
    fn canvas_set_grid(&mut self, _workspace: &str, _spacing: f64) -> Result<()> {
        Err(teil_2("canvas.set-grid"))
    }
    fn canvas_want_hover(&mut self, _workspace: &str, _on: bool) {}
    fn canvas_begin_tool(&mut self, _workspace: &str) -> Result<()> {
        Err(teil_2("canvas.begin-tool"))
    }
    fn canvas_end_tool(&mut self, _workspace: &str) {}
    fn settings_get(&mut self, key: &str) -> Option<String> {
        self.einstellungen.get(key).cloned()
    }
    fn clipboard_write_text(&mut self, text: &str) -> Result<()> {
        self.zwischenablage_schreiben(text)
    }
}
