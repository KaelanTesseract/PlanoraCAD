//! Der Test-Host: ein nachgebauter Host im Speicher, damit Plug-in-Autoren `cargo test` ohne
//! PlanoraCAD laufen lassen können (Feature `test-host`).
//!
//! ```
//! use planora_plugin::test_host::TestHost;
//! use planora_plugin::types::{Command, CommandContext, Dialog, HostInfo, Registration};
//! use planora_plugin::{Plugin, Result, ui};
//!
//! #[derive(Default)]
//! struct MeinPlugin;
//!
//! impl Plugin for MeinPlugin {
//!     fn init(&mut self, _info: HostInfo) -> Result<Registration> {
//!         Ok(Registration {
//!             commands: vec![Command {
//!                 id: "hallo".into(),
//!                 label_key: "hallo-befehl".into(),
//!                 icon: None,
//!                 shortcut: None,
//!                 workspace: None,
//!                 places: Vec::new(),
//!             }],
//!             workspaces: Vec::new(),
//!             settings: None,
//!         })
//!     }
//!
//!     fn run_command_in(&mut self, _id: String, _ctx: CommandContext) -> Result<()> {
//!         ui::open_dialog(&Dialog {
//!             id: "hallo".into(),
//!             title_key: "hallo-titel".into(),
//!             fields: Vec::new(),
//!         })
//!     }
//! }
//!
//! let mut host = TestHost::new();
//! host.start(MeinPlugin::default()).unwrap();
//! host.run_command("hallo", CommandContext { workspace: None, target: None }).unwrap();
//! assert_eq!(host.dialogs()[0].id, "hallo");
//! host.press_ok("hallo").unwrap();
//! assert!(host.dialogs().is_empty());
//! ```
//!
//! Der Test steuert wie der Nutzer (Befehl ausführen, Dialogfeld setzen, OK drücken, im Modell
//! wählen, Körper bearbeiten, Baum-, Modell- und Zeichenflächen-Ereignisse senden, Rechte
//! erteilen, Netz- und Dateiantworten geben, einfügen, kopieren) und legt das Modell an
//! (Skizzen, Profile, Körper, Maße). Danach prüft er, was das Plug-in getan hat: Dialoge,
//! Status, Abschnitt und Schritte, Körper, Zeichenfläche und die Ausgänge seiner Jobs. Grenzen und feste Fehlerkennungen kommen aus
//! [`crate::limits`], wie im Programm; was der Test-Host nicht nachbildet, steht in
//! [`NOT_EMULATED`].
//!
//! Während jedes Aufrufs des Plug-ins steht der Zustand dieses Test-Hosts in einem
//! `thread_local!`: Tests laufen parallel in eigenen Fäden, jeder `TestHost` hat seine eigene
//! Instanz des Plug-ins. Ein Import außerhalb eines Aufrufs endet mit einer Panik.

pub(crate) mod calls;
mod daten;
mod dokument;
mod flaeche;
mod jobs;
mod koerper;
mod modell;
mod pruefen;
mod texte;
mod treiber;
mod ui;
mod verbund;

pub use koerper::TestBody;

use crate::Plugin;
use crate::Result;
use crate::limits::{CODES, LIMITS};
use crate::types::{
    Area, BodyInfo, BodyProps, BodyRecipe, CanvasEvent, ClipTarget, CommandContext, CompoundRecipe,
    Dialog, DialogEvent, DocState, DocumentEvent, Environment, FieldValue, FileFilter, FileMode,
    HostInfo, HttpResponse, JobId, JobOutcome, LayerInfo, LengthUnit, Level, MenuItem, Profile,
    Registration, RequestId, RequestResult, Right, Section, SketchInfo, Status, Theme, TreeEvent,
    TreeNode, Watch,
};
use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use crate::types::Status as StatusMessage;

/// Was der Test-Host nicht wie das Programm nachbildet (die Doku nennt die Liste).
pub const NOT_EMULATED: &[&str] = &[
    "Manifest (plugin.toml): wird nicht gelesen; Rechte, net-hosts und die Namen der Befehlsplätze prüft der Test-Host nicht, data-mb setzt der Test (TestHost::with_data_mb, Vorgabe data-mb aus planora_plugin::limits)",
    "Netz: keine Verbindung; Antworten gibt der Test (TestHost::answer_net) und sie kommen nach dem Aufruf, der fragte; geprüft werden Länge, https und höchstens max-net gleichzeitige Anfragen, nicht net-hosts, Port und Zugangsdaten",
    "Fluent: Nachrichten, Terme, Textwerte, Variablen und Auswahl; Pluralregeln nur wie im Deutschen und Englischen (one bei genau 1), keine Funktionen (NUMBER, DATETIME)",
    "Dialoge: max-dialog-bytes zählt der Test-Host über die Längen der Texte, Zellen und Vorschaubytes, das Programm über die Kopie in seinen Speicher (mit Verwaltungsbytes je Eintrag); die übrigen Grenzen je Feld, Auswahl, Tabelle, Vorschau und Datei-Dialog prüft er wie das Programm",
    "Zahlenfelder: Formeln und Einheiten werden nicht ausgewertet",
    "Kürzen auf max-text: Meldungen und Protokolleinträge ja, Fehlertexte des Plug-ins und übersetzte Status- und Knopftexte nicht (der Test-Host übersetzt die Statuszeile nicht)",
    "Byte-Budget der Argumente von Texten (Status, Schritte, i18n.text: Schlüssel und Werte zusammen 1 MiB): das Programm zählt die Kopie aus dem Speicher des Plug-ins, nativ nicht nachzubilden",
    "Postfach des Programms: Größe der Warteschlange, Byte-Grenzen und Fristen der Aufrufe",
    "Ausfälle: Absturz, Frist, Speichergrenze und Neustart des Plug-ins",
    "Mehrere Dokumente (Tabs): es gibt ein Dokument; Öffnen, Wechseln und Schließen per TestHost::document_event",
    "Wiederherstellen (Redo) und Abschnitte anderer Plug-ins (max-sections-total-bytes)",
    "Daten- und freigegebener Ordner: Verweise und Junctions, Groß- und Kleinschreibung der Dateisysteme, Zwischendateien auf der Platte (Anhänge hält der Test-Host im Speicher)",
    "Jobs: laufen nacheinander und synchron nach dem Aufruf, der sie startete, nie gleichzeitig mit dem Plug-in; bei offenem langem Schritt läuft der Job, nur on-job wartet bis zum Ende des Schritts (wie im Programm); die Job-Instanz ist frisch (ohne init), teilt aber die statischen Variablen des Prozesses; Abbruch des Nutzers über TestHost::cancel_job_after; crashed (Absturz, Speicher, harte Frist) kommt nur bei einem zu großen Ergebnis",
    "Modell: Skizzen, Profile, Körper, Hüllen, Abstände und Überschneidungen setzt der Test (add_sketch, add_profile, add_body, set_hull, set_distance, set_interference); ohne gesetzten Wert sind distance und interference unsupported; on-model nur über TestHost::model_changed; model.profile findet nur die gleiche Kennung (kein Wiederfinden); Grenzen der Ausgabe (Punkte, Bytes) und Abbruch an der Frist",
    "Körper: was nur der Kern weiß (Selbstschnitt und Lage der Schleifen im Profil, Gültigkeit des gebauten Körpers, Ausdehnung gedrehter Körper, STEP lesen und dessen Ausdehnung) prüft der Test-Host nicht; geprüft werden wie im Programm Segmente, Lücken und geschlossene Kontur, Wertebereich, Toleranz von Tiefe und Achse, Netz und die Ecken extrudierter Körper. Nicht nachgebildet sind außerdem die Summengrenze der STEP-Texte, in-use (Features des Nutzers auf dem Körper), die Hülle eines eingefügten Körpers (Nullhülle ohne Volumen) und die Bauanleitung von Körpern aus TestHost::add_body",
    "Zeichenfläche: Punkte, Fangpunkte und Textbytes je Arbeitsbereich; Darstellung, Fangen, Treffer, Ziehen, Raster, Hover und Einpassen; Tooltips im Zwischenspeicher; Hinweis auf langsame Ereignisse",
    "Einfügen über max-clipboard: das Programm schickt nichts an das Plug-in, TestHost::paste gibt dem Test einen Fehler zurück",
];

/// Höchstens so viele Ergebnisse (`on-result`) stellt der Test-Host nacheinander zu; mehr deutet
/// auf ein Plug-in, das in `on-result` endlos neu fragt.
const MAX_ZUSTELLUNGEN: usize = 10_000;

/// Höchstens so viele Bytes hat ein Text eines Befehls (Kennung, Schlüssel eines Schritts, Art
/// eines Jobs, Ebenen, Untermenüs, Arbeitsbereiche) im Programm (`max-command-string`).
pub(crate) fn max_befehlstext() -> usize {
    grenze_usize("max-command-string")
}

/// Die Kennung des Plug-ins, wenn der Test keine setzt (Besitzer seiner Körper).
const PLUGIN_ID_VORGABE: &str = "test.plugin";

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

/// Kürzt `text` auf höchstens `max` Bytes mit „…“ am Ende (wie das Programm).
pub(crate) fn kuerzen(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let punkte = '\u{2026}';
    let mut ende = max.saturating_sub(punkte.len_utf8());
    while !text.is_char_boundary(ende) {
        ende -= 1;
    }
    let mut out = text[..ende].to_string();
    out.push(punkte);
    out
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

/// Ein Schritt im Verlauf: Text und was er änderte.
pub(crate) struct Schritt {
    pub(crate) label: String,
    /// Der Abschnitt vor dem Schritt (`None`: der Schritt änderte ihn nicht).
    pub(crate) vorher: Option<Option<Section>>,
    /// Die Körper vor dem Schritt (`None`: der Schritt änderte keine).
    pub(crate) koerper_vorher: Option<Vec<koerper::Koerper>>,
}

/// Das aktive Dokument.
pub(crate) struct Dokument {
    pub(crate) id: u64,
    pub(crate) abschnitt: Option<Section>,
    pub(crate) section_rev: u64,
    pub(crate) model_rev: u64,
    pub(crate) verlauf: Vec<Schritt>,
    /// Skizzen und Körper.
    pub(crate) modell: modell::Modell,
    /// Die Zeichenflächen der Arbeitsbereiche.
    pub(crate) flaeche: flaeche::Flaeche,
}

impl Dokument {
    fn neu(id: u64) -> Dokument {
        Dokument {
            id,
            abschnitt: None,
            section_rev: 0,
            model_rev: 0,
            verlauf: Vec::new(),
            modell: modell::Modell::default(),
            flaeche: flaeche::Flaeche::default(),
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
    /// Die Änderungen an Körpern (`bodies.*`).
    pub(crate) koerper: Vec<koerper::Op>,
    /// Bytes der Körperdaten im Schritt (Budget `max-step-body-bytes`).
    pub(crate) koerper_bytes: usize,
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
    /// Die Balken aus `ui.progress` in der Reihenfolge des Anlegens (der älteste vorn).
    pub(crate) fortschritt: Vec<(String, Option<f32>)>,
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
    /// Offene Anhänge (`append` bis `finish`) je Ziel (`data/…`, `cache/…`, `folder/…`, Griff),
    /// mit ihrem Besitzer (Hauptinstanz oder Job) wie im Programm.
    pub(crate) anhaenge: BTreeMap<String, daten::Anhang>,
    // Dokument
    pub(crate) dokument: Option<Dokument>,
    pub(crate) naechstes_dokument: u64,
    pub(crate) transaktion: Option<Transaktion>,
    /// Stehen die Programmdienste bereit (Dokument, Dateien, Ordner)? Während `init` nicht, wie
    /// im Programm.
    pub(crate) dienste: bool,
    /// Die Kennung des Plug-ins (Besitzer seiner Körper).
    pub(crate) plugin_id: String,
    /// Die angemeldeten Arbeitsbereiche (erst nach `init`).
    pub(crate) arbeitsbereiche: Vec<String>,
    // Umgebung
    pub(crate) thema: Theme,
    pub(crate) einheit: LengthUnit,
    /// Das Dezimalzeichen, wenn die Umgebung es setzte (sonst nach der Sprache).
    pub(crate) dezimalzeichen: Option<String>,
    /// Der Hinweis am Zeiger (`canvas.set-cursor-hint`), übersetzt.
    pub(crate) zeigerhinweis: Option<String>,
    // Jobs
    pub(crate) jobs: VecDeque<jobs::Job>,
    pub(crate) letzter_job: JobId,
    pub(crate) abbruch_nach: Option<u32>,
    /// Der laufende Job (`run-job`); dann gehen die Importe an [`jobs::ImJob`].
    pub(crate) job_lauf: Option<jobs::JobLauf>,
    /// Der Job, dessen Aufruf eben endete.
    pub(crate) job_ende: Option<jobs::JobLauf>,
    /// Gelaufene Jobs, deren `on-job` noch aussteht (es wartet, solange ein langer Schritt
    /// offen ist).
    pub(crate) jobs_fertig: VecDeque<jobs::FertigerJob>,
    pub(crate) job_fortschritt: Vec<Option<f32>>,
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
            return Err(texte::dienst_fehlt());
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

    /// Ein zu langer Text eines Befehls in einem Aufruf ohne Ergebnis: eine Warnung im Protokoll
    /// (wie im Programm).
    fn befehlstext_zu_lang(&mut self) {
        let max = max_befehlstext().to_string();
        let text = texte::t("befehlstext-lang", &[("max", &max)]);
        self.protokoll.push((Level::Warning, text));
    }

    /// Eine neue Kennung für eine Anfrage.
    pub(crate) fn anfrage(&mut self) -> RequestId {
        self.naechste_anfrage += 1;
        self.naechste_anfrage
    }

    /// Das Dezimalzeichen: aus der Umgebung, sonst nach der Sprache.
    pub(crate) fn dezimal(&self) -> String {
        self.dezimalzeichen
            .clone()
            .unwrap_or_else(|| dezimal(&self.sprache).to_string())
    }

    /// Ende eines Aufrufs: Ein kurzer Schritt ohne `commit` wird verworfen, ein langer bleibt
    /// offen (wie im Programm). Endet ein Job, verfallen seine offenen Anhänge (nur seine).
    fn aufruf_ende(&mut self) {
        self.aufruf = None;
        if let Some(lauf) = self.job_lauf.take() {
            self.anhaenge.retain(|_, a| a.besitzer != Some(lauf.id));
            self.job_ende = Some(lauf);
            return;
        }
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
    let z = halter.0.as_deref_mut().expect("Zustand liegt bereit");
    // Im Job gelten die Importe des Jobs (wie `JobHost` im Programm).
    if z.job_lauf.is_some() {
        f(&mut jobs::ImJob(z))
    } else {
        f(z)
    }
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
/// `Default` und lässt sich darum nicht als `dyn` halten).
trait Instanz: Any {
    fn init(&mut self, info: HostInfo) -> Result<Registration>;
    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<()>;
    fn on_result(&mut self, id: RequestId, result: RequestResult);
    fn on_shutdown(&mut self);
    fn on_document(&mut self, e: DocumentEvent);
    /// Umschreiben alter Abschnitte treibt der Test-Host nicht an (ein Dokument, kein Laden).
    #[allow(dead_code)]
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
    fn on_shutdown(&mut self) {
        Plugin::on_shutdown(self)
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
    /// Stand der Hinweis auf ein gekürztes Kontextmenü schon im Protokoll (einmal je Start)?
    menue_gemeldet: bool,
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

/// Ruft `plugin` mit dem Zustand `zustand` im Faden (`zustand` ist danach wieder da, auch nach
/// einer Panik).
fn aufruf_in<R>(
    zustand: &mut Option<Box<Zustand>>,
    plugin: &mut dyn Instanz,
    art: Art,
    f: impl FnOnce(&mut dyn Instanz) -> R,
) -> R {
    let mut z = zustand
        .take()
        .unwrap_or_else(|| panic!("{}", texte::t("verschachtelt", &[])));
    z.aufruf = Some(art);
    AKTIV.with(|a| {
        let mut a = a.borrow_mut();
        assert!(a.is_none(), "{}", texte::t("verschachtelt", &[]));
        *a = Some(z);
    });
    let _zurueck = Aufruf { zustand };
    f(plugin)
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
            fortschritt: Vec::new(),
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
            data_grenze: grenze("data-mb") << 20,
            anhaenge: BTreeMap::new(),
            dokument: Some(Dokument::neu(1)),
            naechstes_dokument: 2,
            transaktion: None,
            dienste: false,
            plugin_id: PLUGIN_ID_VORGABE.to_string(),
            arbeitsbereiche: Vec::new(),
            thema: Theme::Light,
            einheit: LengthUnit::Mm,
            dezimalzeichen: None,
            zeigerhinweis: None,
            jobs: VecDeque::new(),
            letzter_job: 0,
            abbruch_nach: None,
            job_lauf: None,
            job_ende: None,
            jobs_fertig: VecDeque::new(),
            job_fortschritt: Vec::new(),
        };
        TestHost {
            zustand: Some(Box::new(zustand)),
            plugin: None,
            gestartet: false,
            registrierung: None,
            baum: Vec::new(),
            menue_gemeldet: false,
        }
    }

    /// Die Kennung des Plug-ins wie im Manifest (`id`), Vorgabe `test.plugin`: Seine Körper
    /// gehören ihr (`body-info.owner`), `bodies.own` liefert nur diese.
    pub fn with_plugin_id(mut self, id: &str) -> TestHost {
        self.z_mut().plugin_id = id.to_string();
        self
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
        let r = aufruf_in(&mut self.zustand, &mut *plugin, art, f);
        self.plugin = Some(plugin);
        r
    }

    /// Stellt die Ergebnisse der Anfragen zu (`on-result`) und lässt die gestarteten Jobs laufen
    /// (`run-job`, dann `on-job`), bis nichts mehr wartet.
    fn zustellen(&mut self) {
        if self.plugin.is_none() {
            return;
        }
        for _ in 0..MAX_ZUSTELLUNGEN {
            // Antworten auf Netzanfragen kommen erst nach dem Aufruf, der sie stellte.
            self.z_mut().netz_beantworten();
            if let Some((id, result)) = self.z_mut().zustellungen.pop_front() {
                self.aufruf(SCHREIBEN, |p| p.on_result(id, result));
                continue;
            }
            if !self.job_laufen() {
                return;
            }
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
                theme: z.thema,
                unit: z.einheit,
                decimal: z.dezimal(),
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
        // Die Anmeldung prüft das Programm nach `init`; eine ungültige lädt das Plug-in nicht.
        let r = r.and_then(|reg| pruefen::anmeldung(&reg).map(|()| reg));
        match &r {
            Ok(reg) => {
                self.gestartet = true;
                self.registrierung = Some(reg.clone());
                self.menue_gemeldet = false;
                self.z_mut().arbeitsbereiche =
                    reg.workspaces.iter().map(|w| w.id.clone()).collect();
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
                        z.netz_senden(id, url);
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

    /// Die letzte Meldung in der Statuszeile.
    pub fn status(&self) -> Option<&StatusMessage> {
        self.z().status.as_ref()
    }

    /// Der Fortschrittsbalken `key`: `None` kein Balken, `Some(None)` unbestimmt, sonst der
    /// Anteil (auf 0 bis 1 begrenzt).
    pub fn progress(&self, key: &str) -> Option<Option<f32>> {
        self.z()
            .fortschritt
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, f)| *f)
    }

    /// Das Protokoll (`log.write`).
    pub fn log(&self) -> &[(Level, String)] {
        &self.z().protokoll
    }

    /// Die Meldungen an den Nutzer (`ui.message`).
    pub fn messages(&self) -> &[(Level, String)] {
        &self.z().meldungen
    }

    /// Der Nutzer ändert eine Einstellung des Plug-ins; bei neuem Wert folgt `on-settings`. Über
    /// den Grenzen des Programms (`max-setting-value`, `max-settings`, `max-settings-total`,
    /// Kennung höchstens 256 Bytes) eine Panik: Das Programm würde nichts übernehmen.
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
        let mut neu = z.einstellungen.clone();
        neu.insert(key.to_string(), value.to_string());
        let gesamt: usize = neu.iter().map(|(k, v)| k.len() + v.len()).sum();
        if neu.len() > grenze_usize("max-settings")
            || gesamt > grenze_usize("max-settings-total")
            || key.len() > max_befehlstext()
        {
            let (count, total) = (
                grenze_usize("max-settings").to_string(),
                grenze_usize("max-settings-total").to_string(),
            );
            panic!(
                "{}",
                texte::t(
                    "einstellungen-gross",
                    &[("count", &count), ("total", &total)]
                )
            );
        }
        z.einstellungen = neu;
        if self.gestartet {
            let changed = vec![key.to_string()];
            self.aufruf(LESEN, |p| p.on_settings(changed));
            self.zustellen();
        }
    }

    /// Der Hinweis am Zeiger (`canvas.set-cursor-hint`, übersetzt), `None` ohne Hinweis.
    pub fn cursor_hint(&self) -> Option<&str> {
        self.z().zeigerhinweis.as_deref()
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

    /// Die Texte der Schritte im Verlauf, ältester zuerst. Der Text ist die Übersetzung des
    /// Schlüssels aus `document.begin` in der Sprache des Test-Hosts; fehlt sie, steht der
    /// Schlüssel selbst da (das Programm macht daraus „Name: Schlüssel“, der Test-Host nicht).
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

impl calls::Calls for Zustand {
    fn log_write(&mut self, level: Level, text: &str) {
        // Wie im Programm auf `max-text` Bytes gekürzt.
        let text = kuerzen(text, grenze_usize("max-text"));
        self.protokoll.push((level, text));
    }
    fn i18n_text(&mut self, key: &str, args: &[(String, String)]) -> String {
        self.texte.text(&self.sprache, key, args)
    }
    fn ui_message(&mut self, level: Level, text: &str) {
        let text = kuerzen(text, grenze_usize("max-text"));
        self.meldungen.push((level, text));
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
        // Wie im Programm: Schlüssel und Knopf höchstens `max-command-string` Bytes, sonst kommt
        // die Meldung nicht an und das Protokoll nennt den Grund.
        let max = max_befehlstext();
        let lang = s.text_key.len() > max
            || s.button
                .as_ref()
                .is_some_and(|b| b.label_key.len() > max || b.command.len() > max);
        if lang {
            self.befehlstext_zu_lang();
            return;
        }
        self.status = Some(s.clone());
    }
    fn ui_progress(&mut self, key: &str, label_key: &str, fraction: Option<f32>) {
        if key.len() > max_befehlstext() || label_key.len() > max_befehlstext() {
            self.befehlstext_zu_lang();
            return;
        }
        let anteil = fraction.filter(|f| !f.is_nan()).map(|f| f.clamp(0.0, 1.0));
        // Wie im Programm: ein bekannter Balken wird erneuert, ein neuer ist der jüngste; über
        // `max-bars` fällt der älteste weg.
        if let Some(b) = self.fortschritt.iter_mut().find(|(k, _)| k == key) {
            b.1 = anteil;
            return;
        }
        if self.fortschritt.len() >= grenze_usize("max-bars") {
            self.fortschritt.remove(0);
        }
        self.fortschritt.push((key.to_string(), anteil));
    }
    fn ui_progress_done(&mut self, key: &str) {
        // Ein längerer Schlüssel gehört zu keinem Balken.
        self.fortschritt.retain(|(k, _)| k != key);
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
        self.anhang_verwerfen(&daten::griff_ziel(h));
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

    // Jobs (`jobs.rs`); außerhalb eines Jobs meldet `job-ctx` nichts und ist nie abgebrochen.
    fn job_start(
        &mut self,
        kind: &str,
        input: &[u8],
        label_key: &str,
        label_args: &[(String, String)],
        watch: Watch,
    ) -> Result<JobId> {
        self.job_starten(kind, input, label_key, label_args, watch)
    }
    fn job_cancel(&mut self, id: JobId) {
        self.job_abbrechen(id);
    }
    fn job_ctx_progress(&mut self, _fraction: Option<f32>) {}
    fn job_ctx_cancelled(&mut self) -> bool {
        false
    }
    // Modell (`modell.rs`).
    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>> {
        self.modell_skizzen()
    }
    fn model_profiles(&mut self, sketch: u64) -> Result<Vec<Profile>> {
        self.modell_profile(sketch)
    }
    fn model_bodies(&mut self) -> Result<Vec<BodyInfo>> {
        self.modell_koerper()
    }
    fn model_distance(&mut self, a: u64, b: u64) -> Result<f64> {
        self.modell_abstand(a, b)
    }
    fn model_interference(&mut self, a: u64, b: u64) -> Result<f64> {
        self.modell_ueberschneidung(a, b)
    }
    fn model_highlight(&mut self, bodies: &[u64]) {
        self.modell_hervorheben(bodies);
    }
    fn model_profile(&mut self, sketch: u64, key: &str) -> Result<Option<Profile>> {
        self.modell_profil(sketch, key)
    }
    // Körper (`koerper.rs`).
    fn bodies_insert(
        &mut self,
        recipe: &BodyRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<u64> {
        self.koerper_einfuegen(recipe, props, params)
    }
    fn bodies_replace(
        &mut self,
        body: u64,
        recipe: &BodyRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<()> {
        self.koerper_ersetzen(body, recipe, props, params)
    }
    fn bodies_insert_compound(
        &mut self,
        recipe: &CompoundRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<u64> {
        self.verbund_einfuegen(recipe, props, params)
    }
    fn bodies_replace_compound(
        &mut self,
        body: u64,
        recipe: &CompoundRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<()> {
        self.verbund_ersetzen(body, recipe, props, params)
    }
    fn bodies_remove(&mut self, body: u64) -> Result<()> {
        self.koerper_entfernen(body)
    }
    fn bodies_own(&mut self) -> Result<Vec<BodyInfo>> {
        self.koerper_eigene()
    }
    // Zeichenfläche (`flaeche.rs`).
    fn canvas_upsert(&mut self, workspace: &str, layer: &str, elements: &[u8]) -> Result<()> {
        self.flaeche_upsert(workspace, layer, elements)
    }
    fn canvas_remove(&mut self, workspace: &str, layer: &str, ids: &[u8]) -> Result<()> {
        self.flaeche_remove(workspace, layer, ids)
    }
    fn canvas_clear_layer(&mut self, workspace: &str, layer: &str) -> Result<()> {
        self.flaeche_leeren(workspace, layer)
    }
    fn canvas_set_layers(&mut self, workspace: &str, layers: &[LayerInfo]) -> Result<()> {
        self.flaeche_ebenen(workspace, layers)
    }
    fn canvas_set_snap_points(
        &mut self,
        workspace: &str,
        layer: &str,
        points: &[u8],
    ) -> Result<()> {
        self.flaeche_fangpunkte(workspace, layer, points)
    }
    fn canvas_set_drag_layer(&mut self, workspace: &str, ids: &[u8]) -> Result<()> {
        self.flaeche_ziehen(workspace, ids)
    }
    fn canvas_set_selection(&mut self, workspace: &str, ids: &[u8]) -> Result<()> {
        self.flaeche_auswahl(workspace, ids)
    }
    fn canvas_set_cursor_hint(&mut self, text_key: &str) {
        self.flaeche_hinweis(text_key);
    }
    fn canvas_fit_view(&mut self, workspace: &str) {
        self.flaeche_einpassen(workspace);
    }
    fn canvas_set_grid(&mut self, workspace: &str, spacing: f64) -> Result<()> {
        self.flaeche_raster(workspace, spacing)
    }
    fn canvas_want_hover(&mut self, workspace: &str, _on: bool) {
        self.flaeche_hover(workspace);
    }
    fn canvas_begin_tool(&mut self, workspace: &str) -> Result<()> {
        self.flaeche_werkzeug(workspace, true)
    }
    fn canvas_end_tool(&mut self, workspace: &str) {
        let _ = self.flaeche_werkzeug(workspace, false);
    }
    fn settings_get(&mut self, key: &str) -> Option<String> {
        self.einstellungen.get(key).cloned()
    }
    fn clipboard_write_text(&mut self, text: &str) -> Result<()> {
        self.zwischenablage_schreiben(text)
    }
}
