//! Die Laufzeit der Plug-ins: lädt eine WebAssembly-Komponente, führt ihre Aufrufe aus und hält sie in
//! Grenzen.
//!
//! Eine Fassung des Vertrags: 1.1 (`wit/plugin.wit`). Sie nimmt nur Neues dazu (Typen und
//! Funktionen), darum binden 1.0-Komponenten (`@1.0.0`) unverändert gegen diesen Linker.
//!
//! Abschottung: Das Plug-in sieht nur die Schnittstellen aus `plugin.wit` und ein leeres WASI (keine
//! Ordner, keine Umgebungsvariablen, kein Netz und keine Sockets, Wanduhr fest auf 0, Monotonuhr auf
//! 1 ms gerundet; höchstens [`MAX_RESOURCES`] Ressourcen).
//! Jeder Aufruf hat eine Frist (Epochen-Unterbrechung im 10-ms-Takt), der Arbeitsspeicher ist begrenzt.
//! Werte aus dem Plug-in werden vor dem Kopieren begrenzt (`raw`): die Aufrufe mit Listen und Texten
//! heben roh, die Ergebnisse der Exporte über [`Begrenzt`].
//! Nach einem Ausfall (Absturz, Frist, Speichergrenze) wird die Instanz nicht mehr ausgeführt.
//!
//! Hintergrund-Aufgaben (0.5): [`Engine::instantiate_job`] legt aus derselben übersetzten Komponente
//! eine eigene Instanz an (eigener `Store`, eigener Speicher auf dem gemeinsamen
//! [`Speicherkonto`], kein `init`); [`Instance::run_job`] ruft dort `run-job` ohne Frist. Der Rückruf
//! der Epochen-Frist prüft alle [`JOB_TICKS`] Takte das [`JobSignal`]: hart beendet oder
//! [`crate::jobs::CANCEL_GRACE`] nach dem Abbruch ist der Aufruf zu Ende (`Trap::Interrupt`). Jeder
//! `Store` hat seine eigene Frist; die Jobs berühren die der Hauptinstanz nicht.

use crate::bindings::v1;
use crate::bindings::v1::planora::plugin::{
    bodies, canvas, clipboard, data, document, files, folder, i18n, job, job_ctx, log, model, net,
    rights, settings, types, ui,
};
use crate::canvas::{CanvasCall, MAX_LAYERS};
use crate::manifest::Manifest;
use crate::raw::{
    self, Begrenzt, Budget, MAX_DIALOG_BYTES, RawBodyProps, RawBodyRecipe, RawCompoundRecipe,
    RawDialog, RawFilter, RawLayer, RawSection, WasmText,
};
use crate::rights::MAX_URL_LEN;
use crate::services::{MAX_BYTES, MAX_PATH, MAX_TREE_BYTES, unavailable};
use crate::settings::{MAX_SETTING_VALUE, MAX_SETTINGS};
use crate::texts::PluginTexts;
use crate::{
    MAX_CLIPBOARD, MAX_COMMAND_STRING, MAX_COMMANDS, MAX_DIALOG_STRING, MAX_GROUP_BUTTONS,
    MAX_MENU_ITEMS, MAX_PLACES, MAX_TEXT, MAX_TOOLBAR_GROUPS, MAX_WORKSPACES,
};
use bytes::Bytes;
use planora_i18n::tr;
use planora_plugin_api::draw::{self, DrawError, MAX_CALL_BYTES, MAX_WORKSPACE_ELEMENTS};
use std::collections::BTreeMap;
use std::mem::size_of;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::io::AsyncWrite;
/// Eine übersetzte Plug-in-Komponente (aus `places::load_component`).
pub use wasmtime::component::Component;
use wasmtime::component::Resource;
use wasmtime::component::{HasSelf, Linker, ResourceTable, WasmList};
use wasmtime::{
    AsContext, ResourceLimiter, Store, StoreContextMut, Trap, UpdateDeadline, format_err,
};
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::clocks::{HostMonotonicClock, HostWallClock};
use wasmtime_wasi::p2::{DynPollable, OutputStream, Pollable, StreamError, subscribe};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

pub use crate::bindings::v1::planora::plugin::types::{
    Area, BodyInfo, BodyProps, BodyRecipe, CanvasEvent, ClipTarget, ColorRole, Column, Command,
    CommandContext, Dialog, DialogEvent, DocState, DocumentEvent, Environment, ExtrudeDirection,
    ExtrudeRecipe, Field, FieldKind, FieldValue, FileFilter, FileMode, HostInfo, HttpResponse,
    JobId, JobOutcome, KeyEvent, LayerColor, LayerInfo, LengthUnit, Level, MenuItem, MenuKind,
    MeshRecipe, Modifiers, MouseButton, NumberField, OptionItem, PickKind, Picked, Placement,
    Pointer, Pose, Profile, Registration, RequestResult, RevolveRecipe, Right, Row, Section,
    Segment, SketchInfo, SnapKind, Status, StatusButton, StatusLevel, StepRecipe, Theme, ToolEnd,
    ToolbarGroup, TreeEvent, TreeNode, Unit, ViewInfo, Watch, Workspace,
};

/// Die Typen der Verbund-Anleitung (Vertrag 1.1, Schnittstelle `bodies`).
pub use crate::bindings::v1::planora::plugin::bodies::{
    BlendStep, CompoundRecipe, CompoundStep, Copies, EdgePick, FaceKind, FacePick, GridCopies,
    Shape, ShapeStep, StepOp, TaperedExtrude,
};

/// Die Fassung des Vertrags in den Namen der Schnittstellen (`planora:plugin/<name>@1.1.0`).
/// wasmtime bindet Importe `@1.0.0` derselben Schnittstelle auch dagegen (gleicher Major).
pub const VERTRAG: &str = "1.1.0";

/// Eine Meldung für die Statuszeile (`ui.status`), wie sie beim Programm ankommt: Text und
/// Knopfbeschriftung schon in der Sprache des Plug-ins übersetzt (je höchstens [`MAX_TEXT`] Bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct StatusText {
    pub level: StatusLevel,
    pub text: String,
    /// Ablaufzeit in Sekunden; 0: bis zur nächsten Meldung.
    pub expires_s: u32,
    /// Knopf: (Beschriftung, Befehls-Id).
    pub button: Option<(String, String)>,
}

/// Länge eines Takts der Epochen-Uhr.
const TICK: Duration = Duration::from_millis(10);
/// Frist für Aufrufe, die nur die Oberfläche bedienen (200 ms).
const UI_TICKS: u64 = 20;
/// Frist für Befehle und `init` (5 s).
const COMMAND_TICKS: u64 = 500;
/// Höchste Wanduhrzeit eines Oberflächenaufrufs samt Zeit in Programmdiensten.
const MAX_UI_WALL: Duration = Duration::from_secs(2);
/// Höchste Wanduhrzeit eines Befehls (auch `init`, `section-upgrade`) samt Zeit in Programmdiensten.
const MAX_COMMAND_WALL: Duration = Duration::from_secs(30);
/// Mehr Ausgabe (stdout/stderr) als das merkt sich die Laufzeit zwischen zwei Aufrufen nicht.
const OUTPUT_CAP: usize = 64 << 10;
/// So oft (in Takten zu 10 ms) prüft ein Job, ob er abgebrochen oder hart beendet ist.
pub const JOB_TICKS: u64 = 2;
/// „Keine Frist“ für `run-job`: so weit in der Zukunft liegt sie (zehn Jahre).
const OHNE_FRIST: Duration = Duration::from_secs(10 * 365 * 24 * 3600);

/// Fester Rest über einer Grenze, bis zu dem ein Ergebnis noch gehoben wird (1 MiB).
const REST: usize = 1 << 20;
/// So viel hebt das Programm höchstens aus einem Fehlertext eines Exports (`result<_, string>`);
/// danach wird er auf [`MAX_TEXT`] gekürzt. Ein längerer Text ist ein Ausfall.
const ERROR_BYTES: usize = REST;
/// So viel hebt das Programm höchstens aus `i18n.text` (Schlüssel und Argumente zusammen).
const I18N_BYTES: usize = REST;
/// Die größte gültige Anmeldung (`init`) im Programm: Befehle (Größe des Programmtyps `befehl`, je
/// höchstens `plaetze` Plätze) und Arbeitsbereiche mit allen Texten an der Grenze, jede Liste mit
/// der Größe ihrer Programmtypen, dazu der Einstellungsdialog bis `einstellungen` Bytes.
const fn registration_bytes(befehl: usize, plaetze: usize, einstellungen: usize) -> usize {
    let text = MAX_COMMAND_STRING;
    let plaetze = plaetze * (size_of::<String>() + text);
    let befehle = MAX_COMMANDS * (befehl + 5 * text + plaetze);
    let gruppe =
        size_of::<ToolbarGroup>() + 2 * text + MAX_GROUP_BUTTONS * (size_of::<String>() + text);
    let bereich = size_of::<Workspace>() + 3 * text + MAX_TOOLBAR_GROUPS * gruppe;
    befehle + MAX_WORKSPACES * bereich + einstellungen
}
/// Die größte Datenmenge des Einstellungsdialogs in der Anmeldung, aus den Grenzen der
/// Einstellungen: [`MAX_SETTINGS`] Felder (Größe des Programmtyps), je Feld Kennung und
/// Beschriftung an der Grenze eines Dialogtexts ([`MAX_DIALOG_STRING`]) und bis
/// [`MAX_SETTING_VALUE`] Bytes weitere Texte (Vorgabe, Einträge, Zellen), dazu Kennung und Titel
/// (zusammen gut 1,2 MiB statt der vollen [`MAX_DIALOG_BYTES`] eines Dialogs).
const SETTINGS_DIALOG_BYTES: usize = MAX_SETTINGS
    * (size_of::<Field>() + 2 * MAX_DIALOG_STRING + MAX_SETTING_VALUE)
    + 2 * MAX_DIALOG_STRING;
/// So viel hebt das Programm höchstens aus dem Ergebnis von `init` (die größte
/// gültige Anmeldung mit [`MAX_PLACES`] Plätzen je Befehl und einem Einstellungsdialog bis
/// [`SETTINGS_DIALOG_BYTES`], plus [`REST`]; die einzelnen Grenzen prüft danach
/// `check_registration`).
const INIT_BYTES: usize =
    registration_bytes(size_of::<Command>(), MAX_PLACES, SETTINGS_DIALOG_BYTES) + REST;
/// So viel hebt das Programm höchstens aus `context-menu`: die größte gültige Antwort
/// ([`MAX_MENU_ITEMS`] Einträge mit Texten an der Grenze) plus [`REST`]; die Einzelheiten prüft
/// danach `check_menu`.
const MAX_MENU_BYTES: usize = MAX_MENU_ITEMS * (size_of::<MenuItem>() + MAX_COMMAND_STRING) + REST;
/// So viel hebt das Programm höchstens aus `section-upgrade` (ein größeres Ergebnis bis hierhin
/// kommt als Fehlertext zurück, darüber ist es ein Ausfall).
const UPGRADE_BYTES: usize = MAX_BYTES + REST;
/// So viel hebt das Programm höchstens aus dem Ergebnis von `run-job`; über [`MAX_BYTES`] ist es
/// ein Absturz des Jobs.
const JOB_BYTES: usize = MAX_BYTES + REST;

/// Warum ein Aufruf nicht zum Ergebnis kam (Meldungen in der Sprache des Programms).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginError {
    /// Das Plug-in ließ sich nicht laden oder die Instanz ist nach einem Ausfall nicht mehr benutzbar.
    #[error("{0}")]
    Load(String),
    /// Das Plug-in ist abgestürzt (WebAssembly-Trap).
    #[error("{}", tr!("plugin-error-trap", error = .0))]
    Trap(String),
    /// Das Plug-in hat seine Frist überschritten.
    #[error("{}", tr!("plugin-error-timeout"))]
    Timeout,
    /// Das Plug-in wollte mehr Arbeitsspeicher, als das Manifest erlaubt.
    #[error("{}", tr!("plugin-error-out-of-memory"))]
    OutOfMemory,
    /// Das Plug-in hat selbst einen Fehler gemeldet (Text aus `result::err`); kein Ausfall.
    #[error("{0}")]
    Plugin(String),
}

/// Welche Frist ein Aufruf hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    /// Bedienung der Oberfläche: 20 Takte (200 ms).
    Ui,
    /// Befehle und Start: 500 Takte (5 s).
    Command,
}

impl CallKind {
    /// Die Frist in Takten zu 10 ms.
    pub fn ticks(self) -> u64 {
        match self {
            CallKind::Ui => UI_TICKS,
            CallKind::Command => COMMAND_TICKS,
        }
    }

    /// Länger als das dauert ein Aufruf auch mit Zeit in Programmdiensten nicht (Wanduhr): 2 s
    /// für die Oberfläche, 30 s für Befehle, `init` und `section-upgrade`.
    pub fn max_wall(self) -> Duration {
        match self {
            CallKind::Ui => MAX_UI_WALL,
            CallKind::Command => MAX_COMMAND_WALL,
        }
    }
}

/// Was die Laufzeit vom Programm braucht. `i18n.text` beantwortet die Laufzeit selbst.
pub trait HostCalls: Send {
    /// Ein Protokolleintrag des Plug-ins (auch seine Ausgabe auf stdout/stderr).
    fn log(&mut self, level: Level, text: &str);
    /// Eine Meldung an den Nutzer.
    fn message(&mut self, level: Level, text: &str);
    /// Eine Meldung für die Statuszeile (`ui.status`, Vertrag 0.4), Texte schon übersetzt.
    fn status(&mut self, _s: StatusText) {}
    /// Ein Fortschrittsbalken (`ui.progress`, Vertrag 0.4): Beschriftung schon übersetzt, Anteil
    /// in [0, 1] oder `None` (unbestimmt).
    fn progress(&mut self, _key: &str, _label: &str, _fraction: Option<f32>) {}
    /// Der Balken `key` ist fertig (`ui.progress-done`, Vertrag 0.4).
    fn progress_done(&mut self, _key: &str) {}
    /// `clipboard.write-text` (Vertrag 0.4); ohne Umsetzung nicht verfügbar. Länge und
    /// Nutzeraufruf prüft der Host.
    fn clipboard_write(&mut self, _text: &str) -> Result<(), String> {
        Err(unavailable())
    }
    /// Der gespeicherte Wert der Einstellung `key` (`settings.get`, Vertrag 0.4).
    fn settings_get(&self, _key: &str) -> Option<String> {
        None
    }
    /// Ein Dialog soll geöffnet werden.
    fn open_dialog(&mut self, d: Dialog) -> Result<(), String>;
    /// Ein Dialog soll geschlossen werden.
    fn close_dialog(&mut self, id: &str);
    /// Das Plug-in bittet um ein Recht; die Kennung des Antrags kommt später in `on_result` zurück.
    fn request_right(&mut self, r: Right) -> u64;
    /// Ist das Recht schon erteilt?
    fn right_granted(&self, r: Right) -> bool;
    /// Eine HTTP-Abfrage; das Ergebnis kommt später in `on_result` zurück.
    fn net_get(&mut self, url: &str) -> Result<u64, String>;

    // Ohne Umsetzung antworten die synchronen Aufrufe mit einem Fehler, und
    // `choose_file` gibt die Kennung 0 zurück (es kommt nie ein Ergebnis). Die Zeit in den
    // synchronen Aufrufen zählt nicht zur Frist des Plug-ins.

    /// Der Datei-Dialog des Programms; das Ergebnis (`file` oder `cancelled`) kommt später in
    /// `on_result` zurück.
    fn choose_file(&mut self, _mode: FileMode, _filters: Vec<FileFilter>, _suggested: &str) -> u64 {
        0
    }
    /// Der Datei-Dialog wird abgelehnt, bevor seine Filter kopiert sind (zu viele oder zu lange):
    /// das Ergebnis `failed(reason)` kommt später in `on_result` zurück.
    fn choose_file_refused(&mut self, _reason: String) -> u64 {
        0
    }
    /// `document.get`.
    fn document_get(&mut self) -> Option<Section> {
        None
    }
    /// `document.state`: Kennung und Stand des aktiven Dokuments.
    fn document_state(&mut self) -> Option<DocState> {
        None
    }
    /// `document.begin`; `text` ist die Übersetzung von `label_key` in der Sprache des Plug-ins
    /// (`None`, wenn seine Sprachdateien den Schlüssel nicht kennen), mit den Argumenten eingesetzt.
    /// `long` (`document.begin-long`): Der Schritt bleibt über das Ende des Aufrufs offen.
    fn document_begin(
        &mut self,
        _label_key: &str,
        _text: Option<String>,
        _long: bool,
    ) -> Result<(), String> {
        Err(unavailable())
    }
    /// `document.set`.
    fn document_set(&mut self, _s: Section) -> Result<(), String> {
        Err(unavailable())
    }
    /// `document.remove`.
    fn document_remove(&mut self) -> Result<(), String> {
        Err(unavailable())
    }
    /// `document.commit`.
    fn document_commit(&mut self) -> Result<(), String> {
        Err(unavailable())
    }
    /// `document.rollback`.
    fn document_rollback(&mut self) {}
    /// `files.read`.
    fn files_read(&mut self, _handle: u64) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// `files.write`.
    fn files_write(&mut self, _handle: u64, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// `files.size` (Vertrag 0.5).
    fn files_size(&mut self, _handle: u64) -> Result<u64, String> {
        Err(unavailable())
    }
    /// `files.read-at` (Vertrag 0.5).
    fn files_read_at(&mut self, _handle: u64, _offset: u64, _len: u32) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// `files.append` (Vertrag 0.5).
    fn files_append(&mut self, _handle: u64, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// `files.finish` (Vertrag 0.5).
    fn files_finish(&mut self, _handle: u64) -> Result<(), String> {
        Err(unavailable())
    }
    /// `files.abort` (Vertrag 0.5).
    fn files_abort(&mut self, _handle: u64) {}
    /// `folder.size` (Vertrag 0.5).
    fn folder_size(&mut self, _rel: &str) -> Result<u64, String> {
        Err(unavailable())
    }
    /// `folder.read-at` (Vertrag 0.5).
    fn folder_read_at(&mut self, _rel: &str, _offset: u64, _len: u32) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// `folder.append` (Vertrag 0.5).
    fn folder_append(&mut self, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// `folder.finish` (Vertrag 0.5).
    fn folder_finish(&mut self, _rel: &str) -> Result<(), String> {
        Err(unavailable())
    }
    /// `folder.abort` (Vertrag 0.5).
    fn folder_abort(&mut self, _rel: &str) {}
    /// `folder.list`.
    fn folder_list(&mut self, _rel: &str) -> Result<Vec<String>, String> {
        Err(unavailable())
    }
    /// `folder.read`.
    fn folder_read(&mut self, _rel: &str) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// `folder.write`.
    fn folder_write(&mut self, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// `data.list` (Vertrag 0.5, eigener Datenordner; kein Recht nötig).
    fn data_list(&mut self, _a: Area, _rel: &str) -> Result<Vec<String>, String> {
        Err(unavailable())
    }
    /// `data.size`.
    fn data_size(&mut self, _a: Area, _rel: &str) -> Result<u64, String> {
        Err(unavailable())
    }
    /// `data.read`.
    fn data_read(&mut self, _a: Area, _rel: &str) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// `data.read-at`.
    fn data_read_at(
        &mut self,
        _a: Area,
        _rel: &str,
        _offset: u64,
        _len: u32,
    ) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// `data.write`.
    fn data_write(&mut self, _a: Area, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// `data.append`.
    fn data_append(&mut self, _a: Area, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// `data.finish`.
    fn data_finish(&mut self, _a: Area, _rel: &str) -> Result<(), String> {
        Err(unavailable())
    }
    /// `data.abort`.
    fn data_abort(&mut self, _a: Area, _rel: &str) {}
    /// `data.remove`.
    fn data_remove(&mut self, _a: Area, _rel: &str) -> Result<(), String> {
        Err(unavailable())
    }
    /// `data.usage`.
    fn data_usage(&mut self) -> u64 {
        0
    }
    /// Die harte Frist des laufenden Aufrufs, vor jedem Dienst gemeldet (`until` ist Beginn des
    /// Aufrufs plus [`CallKind::max_wall`]: 2 s für die Oberfläche, 30 s für Befehle). Ein Dienst,
    /// der in einer Schleife arbeitet (Abfragen über viele Elemente des Modells), prüft sie selbst
    /// und bricht ab, sobald sie erreicht ist: während eines Dienstes kann die Epochen-Frist das
    /// Plug-in nicht unterbrechen, sie greift erst danach. Eine einzelne, unteilbare Rechnung
    /// bleibt unteilbar.
    fn service_until(&mut self, _until: std::time::Instant) {}
    /// `model.sketches`.
    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>, String> {
        Err(unavailable())
    }
    /// `model.profiles`.
    fn model_profiles(&mut self, _sketch: u64) -> Result<Vec<Profile>, String> {
        Err(unavailable())
    }
    /// `model.bodies` (Vertrag 0.6): die sichtbaren Körper je Ersteller.
    fn model_bodies(&mut self) -> Result<Vec<BodyInfo>, String> {
        Err(unavailable())
    }
    /// `model.distance` (Vertrag 0.6); `until` ist die harte Frist des Aufrufs, die die Rechnung
    /// beendet.
    fn model_distance(
        &mut self,
        _a: u64,
        _b: u64,
        _until: std::time::Instant,
    ) -> Result<f64, String> {
        Err(unavailable())
    }
    /// `model.interference` (Vertrag 0.6); `until` wie bei `model_distance`.
    fn model_interference(
        &mut self,
        _a: u64,
        _b: u64,
        _until: std::time::Instant,
    ) -> Result<f64, String> {
        Err(unavailable())
    }
    /// `model.highlight` (Vertrag 0.6): ersetzt die Hervorhebung des Plug-ins.
    fn model_highlight(&mut self, _bodies: &[u64]) {}
    /// `model.profile` (Vertrag 0.6).
    fn model_profile(&mut self, _sketch: u64, _key: &str) -> Result<Option<Profile>, String> {
        Err(unavailable())
    }
    /// `bodies.insert` (Vertrag 0.6): Bauanleitung und Werte schon roh gehoben und begrenzt
    /// (`raw::lift_body`); die Werte gehen ohne Kopie an das Programm.
    fn bodies_insert(
        &mut self,
        _recipe: BodyRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        Err(unavailable())
    }
    /// `bodies.replace` (Vertrag 0.6), gehoben wie `bodies.insert`.
    fn bodies_replace(
        &mut self,
        _body: u64,
        _recipe: BodyRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<(), String> {
        Err(unavailable())
    }
    /// `bodies.insert-compound` (Vertrag 1.1): die Verbund-Anleitung schon roh gehoben und
    /// begrenzt (`raw::lift_compound`, dasselbe Budget und dieselbe Punktezählung wie
    /// `bodies.insert`).
    fn bodies_insert_compound(
        &mut self,
        _recipe: CompoundRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        Err(unavailable())
    }
    /// `bodies.replace-compound` (Vertrag 1.1), gehoben wie `bodies.insert-compound`.
    fn bodies_replace_compound(
        &mut self,
        _body: u64,
        _recipe: CompoundRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<(), String> {
        Err(unavailable())
    }
    /// Vorprüfung von `bodies.insert`/`replace` vor dem Heben (billig, nichts kopiert): erst
    /// schreibender Aufruf, Recht `model-write` und offener Schritt, dann `params` höchstens
    /// `MAX_BODY_PARAMS`, dann passen `bytes` ([`raw::body_size`]) noch in das Byte-Budget des
    /// Schritts (`step-too-large`, Ruling 21). Dieselbe Reihenfolge wie die Doku.
    fn bodies_check(&mut self, _params: usize, _bytes: usize) -> Result<(), String> {
        Err(unavailable())
    }
    /// Zählt `bytes` einer übernommenen Körper-Änderung zum Budget des offenen Schritts.
    fn bodies_spent(&mut self, _bytes: usize) {}
    /// `bodies.remove` (Vertrag 0.6).
    fn bodies_remove(&mut self, _body: u64) -> Result<(), String> {
        Err(unavailable())
    }
    /// `bodies.own` (Vertrag 0.6).
    fn bodies_own(&mut self) -> Result<Vec<BodyInfo>, String> {
        Err(unavailable())
    }

    /// Ein Aufruf an die Zeichenfläche, Bytes schon gelesen (`canvas.*`).
    fn canvas(&mut self, _call: CanvasCall) -> Result<(), String> {
        Err(unavailable())
    }

    /// `job.start` (Vertrag 0.5): `label` ist schon in der Sprache des Plug-ins übersetzt,
    /// `language` die Sprache der Instanz (gilt auch für die Job-Instanz).
    fn job_start(
        &mut self,
        _kind: String,
        _input: Vec<u8>,
        _label: String,
        _watch: Watch,
        _language: &str,
    ) -> Result<JobId, String> {
        Err(unavailable())
    }
    /// `job.cancel`.
    fn job_cancel(&mut self, _id: JobId) {}
    /// `job-ctx.progress` (nur in einer Job-Instanz; sonst ohne Wirkung), Anteil schon begrenzt.
    fn job_progress(&mut self, _fraction: Option<f32>) {}
    /// `job-ctx.cancelled` (außerhalb eines Jobs immer `false`).
    fn job_cancelled(&mut self) -> bool {
        false
    }
}

/// Das Merkmal eines laufenden Jobs, geteilt zwischen dem Host und dem Faden des Jobs: abgebrochen
/// (seit wann) und hart beendet.
#[derive(Default)]
pub struct JobSignal {
    abbruch: Mutex<Option<std::time::Instant>>,
    hart: AtomicBool,
}

impl JobSignal {
    pub fn new() -> Arc<JobSignal> {
        Arc::new(JobSignal::default())
    }

    /// Bricht ab: `job-ctx.cancelled` meldet es; ist der Job nach
    /// [`crate::jobs::CANCEL_GRACE`] nicht zurück, endet er hart. Ein zweiter Abbruch verlängert
    /// nichts.
    pub fn cancel(&self) {
        let mut a = self.abbruch.lock().unwrap_or_else(|e| e.into_inner());
        a.get_or_insert_with(std::time::Instant::now);
    }

    /// Beendet den Job hart (beim nächsten Prüfen, spätestens nach [`JOB_TICKS`] Takten).
    pub fn kill(&self) {
        self.hart.store(true, Ordering::Release);
    }

    /// Wurde abgebrochen oder hart beendet?
    pub fn cancelled(&self) -> bool {
        self.killed()
            || self
                .abbruch
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
    }

    /// Wurde hart beendet?
    pub fn killed(&self) -> bool {
        self.hart.load(Ordering::Acquire)
    }

    /// Muss der Job jetzt enden (hart beendet oder die Gnadenfrist nach dem Abbruch ist um)?
    pub fn should_stop(&self) -> bool {
        self.killed()
            || self
                .abbruch
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some_and(|t| t.elapsed() >= crate::jobs::CANCEL_GRACE)
    }
}

/// Zwischenspeicher für die Ausgabe des Plug-ins (stdout oder stderr), bis die Laufzeit sie an
/// [`HostCalls::log`] weitergibt.
#[derive(Clone, Default)]
struct Ausgabe(Arc<Mutex<Vec<u8>>>);

impl Ausgabe {
    fn append(&self, bytes: &[u8]) {
        let mut buf = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let platz = OUTPUT_CAP.saturating_sub(buf.len());
        buf.extend_from_slice(&bytes[..bytes.len().min(platz)]);
    }

    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl IsTerminal for Ausgabe {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdoutStream for Ausgabe {
    fn async_stream(&self) -> Box<dyn AsyncWrite + Send + Sync> {
        Box::new(self.clone())
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(self.clone())
    }
}

impl AsyncWrite for Ausgabe {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.append(buf);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl OutputStream for Ausgabe {
    fn write(&mut self, bytes: Bytes) -> Result<(), StreamError> {
        self.append(&bytes);
        Ok(())
    }

    fn flush(&mut self) -> Result<(), StreamError> {
        Ok(())
    }

    fn check_write(&mut self) -> Result<usize, StreamError> {
        Ok(OUTPUT_CAP)
    }
}

#[async_trait::async_trait]
impl Pollable for Ausgabe {
    async fn ready(&mut self) {}
}

/// Die Wanduhr des Plug-ins: die echte Zeit (UTC) seit der UNIX-Epoche, auf ganze Sekunden
/// abgeschnitten (die Auflösung ist 1 s, eine feinere Uhr verriete zu viel).
struct Wanduhr;

impl HostWallClock for Wanduhr {
    fn resolution(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn now(&self) -> Duration {
        let seit = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or(Duration::ZERO);
        Duration::from_secs(seit.as_secs())
    }
}

/// Die Monotonuhr des Plug-ins läuft ab dem Start der Instanz, auf 1 ms gerundet (gegen Zeitmessung
/// im Mikrosekundenbereich).
struct GrobeMonotonuhr(std::time::Instant);

impl HostMonotonicClock for GrobeMonotonuhr {
    fn resolution(&self) -> u64 {
        1_000_000
    }

    fn now(&self) -> u64 {
        let ms = self.0.elapsed().as_millis();
        u64::try_from(ms.saturating_mul(1_000_000)).unwrap_or(u64::MAX)
    }
}

/// Bytes, die ein Tabellenelement für die Speichergrenze zählt (ein Zeiger plus Verwaltung).
const TABLE_ELEMENT_BYTES: u64 = 16;
/// Höchstzahl der Kern-Instanzen, Speicher und Tabellen eines Plug-ins (eine Rust-Komponente braucht
/// wenige; viel mehr deutet auf ein präpariertes Paket hin).
const MAX_INSTANCES: usize = 32;
const MAX_MEMORIES: usize = 8;
const MAX_TABLES: usize = 8;

/// Das gemeinsame Speicherkonto eines Plug-ins: alle Instanzen desselben Plug-ins (Hauptinstanz und
/// später die Job-Instanzen, auch auf anderen Threads) buchen ihren Speicher auf dieses eine Konto.
/// Die Grenze (`memory-mb`) gilt für die Summe. Gerechnet wird in `u64`.
pub struct Speicherkonto {
    grenze: u64,
    belegt: AtomicU64,
}

impl Speicherkonto {
    /// Legt ein leeres Konto mit der Grenze `memory_mb` MiB an.
    pub fn new(memory_mb: u32) -> Arc<Speicherkonto> {
        Arc::new(Speicherkonto {
            grenze: u64::from(memory_mb) << 20,
            belegt: AtomicU64::new(0),
        })
    }

    /// Bucht `delta` Bytes, wenn die Summe die Grenze nicht überschreitet; sonst `false` und
    /// nichts gebucht. Atomar (Vergleichen-und-Tauschen), auch bei mehreren Threads.
    fn buchen(&self, delta: u64) -> bool {
        let mut alt = self.belegt.load(Ordering::Acquire);
        loop {
            let Some(neu) = alt.checked_add(delta).filter(|n| *n <= self.grenze) else {
                return false;
            };
            match self
                .belegt
                .compare_exchange_weak(alt, neu, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return true,
                Err(jetzt) => alt = jetzt,
            }
        }
    }

    /// Gibt `delta` Bytes zurück (nie unter 0).
    fn freigeben(&self, delta: u64) {
        let _ = self
            .belegt
            .try_update(Ordering::AcqRel, Ordering::Acquire, |b| {
                debug_assert!(b >= delta, "mehr freigegeben als gebucht");
                Some(b.saturating_sub(delta))
            });
    }

    /// Die zurzeit gebuchten Bytes.
    pub fn belegt(&self) -> u64 {
        self.belegt.load(Ordering::Acquire)
    }
}

/// Die Ressourcengrenze einer Instanz: Sie bucht den Speicher (alle linearen Speicher, auch den
/// Anfangsspeicher, plus die Tabellen mit je [`TABLE_ELEMENT_BYTES`] Bytes je Element) auf das
/// gemeinsame [`Speicherkonto`] des Plug-ins und gibt beim Drop alles zurück. Wird ein Wachstum
/// verweigert, merkt sich `oom` das, und der Aufruf bricht mit einem Trap ab.
struct Grenzen {
    konto: Arc<Speicherkonto>,
    /// Was diese Instanz selbst auf dem Konto hat.
    memory_bytes: u64,
    table_bytes: u64,
    oom: bool,
    /// Das zuletzt gebuchte Wachstum (Speicher oder Tabelle, alt, neu): scheitert es danach in
    /// wasmtime (`*_grow_failed`), wird es zurückgebucht.
    offen: Option<(Wachstum, u64, u64)>,
}

/// Was zuletzt gewachsen ist (für das Zurückbuchen eines gescheiterten Wachstums).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wachstum {
    Speicher,
    Tabelle,
}

impl Grenzen {
    fn new(konto: Arc<Speicherkonto>) -> Grenzen {
        Grenzen {
            konto,
            memory_bytes: 0,
            table_bytes: 0,
            oom: false,
            offen: None,
        }
    }

    /// Bucht das gescheiterte Wachstum `art` zurück (das Konto und der eigene Stand wie vorher).
    fn zurueckbuchen(&mut self, art: Wachstum) {
        let Some((a, alt, neu)) = self.offen.take() else {
            return;
        };
        if a != art {
            return;
        }
        self.umbuchen(neu, alt);
        let stand = match art {
            Wachstum::Speicher => &mut self.memory_bytes,
            Wachstum::Tabelle => &mut self.table_bytes,
        };
        *stand = stand.saturating_sub(neu).saturating_add(alt);
    }

    fn deny(&mut self) -> wasmtime::Result<bool> {
        // Ein abgewiesenes Wachstum ist nicht gebucht: nichts zum Zurückbuchen.
        self.offen = None;
        self.oom = true;
        Err(format_err!("plug-in memory limit reached"))
    }

    /// Bucht den Wechsel von `alt` auf `neu` Bytes; `false`, wenn das Konto voll ist.
    fn umbuchen(&self, alt: u64, neu: u64) -> bool {
        if neu >= alt {
            self.konto.buchen(neu - alt)
        } else {
            self.konto.freigeben(alt - neu);
            true
        }
    }
}

impl Drop for Grenzen {
    fn drop(&mut self) {
        self.konto.freigeben(self.memory_bytes + self.table_bytes);
    }
}

impl ResourceLimiter for Grenzen {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let (alt, neu) = (current as u64, desired as u64);
        if !self.umbuchen(alt, neu) {
            return self.deny();
        }
        self.memory_bytes = self.memory_bytes.saturating_sub(alt).saturating_add(neu);
        self.offen = Some((Wachstum::Speicher, alt, neu));
        Ok(true)
    }

    fn memory_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.zurueckbuchen(Wachstum::Speicher);
        self.oom = true;
        Err(format_err!("plug-in memory limit reached"))
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let alt = (current as u64).saturating_mul(TABLE_ELEMENT_BYTES);
        let neu = (desired as u64).saturating_mul(TABLE_ELEMENT_BYTES);
        if !self.umbuchen(alt, neu) {
            return self.deny();
        }
        self.table_bytes = self.table_bytes.saturating_sub(alt).saturating_add(neu);
        self.offen = Some((Wachstum::Tabelle, alt, neu));
        Ok(true)
    }

    fn table_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.zurueckbuchen(Wachstum::Tabelle);
        self.oom = true;
        Err(format_err!("plug-in memory limit reached"))
    }

    fn instances(&self) -> usize {
        MAX_INSTANCES
    }

    fn memories(&self) -> usize {
        MAX_MEMORIES
    }

    fn tables(&self) -> usize {
        MAX_TABLES
    }
}

/// Eine Wartezeit des Plug-ins (`wasi:clocks/monotonic-clock.subscribe-*`), die in die Frist passt.
/// In einem Job endet sie früher, wenn der Job enden muss (die Epochen-Frist greift nur in
/// WebAssembly-Code, nie, während der Host wartet).
struct Warten(std::time::Instant, Option<Arc<JobSignal>>);

#[async_trait::async_trait]
impl Pollable for Warten {
    async fn ready(&mut self) {
        let Some(signal) = &self.1 else {
            tokio::time::sleep_until(tokio::time::Instant::from_std(self.0)).await;
            return;
        };
        loop {
            let now = std::time::Instant::now();
            if signal.should_stop() || now >= self.0 {
                return;
            }
            let bis = self.0.min(now + TICK * JOB_TICKS as u32);
            tokio::time::sleep_until(tokio::time::Instant::from_std(bis)).await;
        }
    }
}

/// Legt eine Wartezeit an. Länger als der Rest der Frist darf sie nicht dauern: sonst wäre der Aufruf
/// ohnehin nicht rechtzeitig fertig, und die Laufzeit bricht gleich mit `Trap::Interrupt` ab (die
/// Epochen-Unterbrechung greift nur in WebAssembly-Code, nie, während der Host wartet).
fn warten(state: &mut State, wait: Duration) -> wasmtime::Result<(Resource<DynPollable>,)> {
    let now = std::time::Instant::now();
    if wait > state.deadline.saturating_duration_since(now) {
        return Err(Trap::Interrupt.into());
    }
    let r = state.table.push(Warten(now + wait, state.job.clone()))?;
    Ok((subscribe(&mut state.table, r)?,))
}

/// Ersetzt die Wartefunktionen der Monotonuhr durch [`warten`].
fn clock_with_deadline(linker: &mut Linker<State>) -> wasmtime::Result<()> {
    let mut inst = linker.instance("wasi:clocks/monotonic-clock@0.2.12")?;
    inst.func_wrap(
        "subscribe-duration",
        |mut c: StoreContextMut<'_, State>, (ns,): (u64,)| {
            warten(c.data_mut(), Duration::from_nanos(ns))
        },
    )?;
    inst.func_wrap(
        "subscribe-instant",
        |mut c: StoreContextMut<'_, State>, (when,): (u64,)| {
            let state = c.data_mut();
            let now = GrobeMonotonuhr(state.start).now();
            warten(state, Duration::from_nanos(when.saturating_sub(now)))
        },
    )?;
    Ok(())
}

/// So viele Bytes kopiert der Host höchstens aus einem Schreibaufruf (`output-stream.write`) des
/// Plug-ins; der Rest wird gekürzt (wie [`Ausgabe`] selbst nur [`OUTPUT_CAP`] Bytes aufhebt).
const WRITE_COPY: usize = OUTPUT_CAP;
/// Mehr als 4096 Bytes nimmt `blocking-write-and-flush` nicht an (Vorgabe von WASI, ein Fehler
/// des Plug-ins); gelesen werden dafür ein Byte mehr, damit wasmtime-wasi den Fehler selbst meldet.
const BLOCKING_COPY: usize = 4096 + 1;

/// Die Bytes eines Schreibaufrufs, höchstens `grenze` davon. Die Liste wird roh gehoben: ohne
/// Kopie, nur ihre Länge zählt zum Brennstoff (128 MiB). Die Kopie ist so höchstens `grenze`
/// Bytes groß statt bis zu 128 MiB (wie bei der Standard-Bindung von wasmtime-wasi).
fn schreibbytes(s: &StoreContextMut<'_, State>, bytes: &WasmList<u8>, grenze: usize) -> Vec<u8> {
    let alle = bytes.as_le_slice(s);
    alle[..alle.len().min(grenze)].to_vec()
}

/// Ersetzt die Schreibaufrufe der Ausgabeströme (`wasi:io/streams`) durch Fassungen, die die Liste
/// vor dem Kopieren auf [`WRITE_COPY`] bzw. [`BLOCKING_COPY`] Bytes kürzen (sonst hebt wasmtime-wasi
/// sie ganz in einen `Vec`, bis zur äußersten Schranke [`raw::HOSTCALL_BYTES`] von 128 MiB je
/// Aufruf). Die anderen Aufrufe von WASI nehmen keine Listen oder Texte aus dem Plug-in an
/// (Dateien, Sockets und Umgebung sind leer oder verweigert).
fn streams_with_cap(linker: &mut Linker<State>) -> wasmtime::Result<()> {
    use wasmtime_wasi::p2::bindings::sync::io::streams::{
        Host, HostOutputStream, OutputStream as Ziel, StreamError as WasiFehler,
    };
    type Antwort = wasmtime::Result<(Result<(), WasiFehler>,)>;
    fn umsetzen(table: &mut ResourceTable, r: Result<(), StreamError>) -> Antwort {
        match r {
            Ok(()) => Ok((Ok(()),)),
            Err(e) => Ok((Err(Host::convert_stream_error(table, e)?),)),
        }
    }
    let mut inst = linker.instance("wasi:io/streams@0.2.12")?;
    inst.func_wrap(
        "[method]output-stream.write",
        |mut c: StoreContextMut<'_, State>,
         (stream, bytes): (Resource<Ziel>, WasmList<u8>)|
         -> Antwort {
            let kopie = schreibbytes(&c, &bytes, WRITE_COPY);
            let table = &mut c.data_mut().table;
            let r = HostOutputStream::write(table, stream, kopie);
            umsetzen(table, r)
        },
    )?;
    inst.func_wrap(
        "[method]output-stream.blocking-write-and-flush",
        |mut c: StoreContextMut<'_, State>,
         (stream, bytes): (Resource<Ziel>, WasmList<u8>)|
         -> Antwort {
            let kopie = schreibbytes(&c, &bytes, BLOCKING_COPY);
            let table = &mut c.data_mut().table;
            let r = HostOutputStream::blocking_write_and_flush(table, stream, kopie);
            umsetzen(table, r)
        },
    )?;
    Ok(())
}

/// Rückruf, wenn die Epochen-Frist abläuft: Steht die Frist (`State::deadline`, um die Zeit in
/// Programmdiensten verlängert) noch aus, läuft das Plug-in um die restlichen Takte weiter, sonst
/// bricht der Aufruf mit `Trap::Interrupt` ab.
/// Der Rückruf der Epochen-Frist für den Zustand `s`: In einem Job zuerst das [`JobSignal`], und
/// höchstens [`JOB_TICKS`] Takte bis zum nächsten Prüfen.
fn frist(s: &State) -> UpdateDeadline {
    let Some(signal) = &s.job else {
        return frist_verlaengern(s.deadline);
    };
    if signal.should_stop() {
        return UpdateDeadline::Interrupt;
    }
    match frist_verlaengern(s.deadline) {
        UpdateDeadline::Continue(n) => UpdateDeadline::Continue(n.min(JOB_TICKS)),
        other => other,
    }
}

fn frist_verlaengern(deadline: std::time::Instant) -> UpdateDeadline {
    let rest = deadline.saturating_duration_since(std::time::Instant::now());
    if rest.is_zero() {
        return UpdateDeadline::Interrupt;
    }
    let takte = rest.as_nanos().div_ceil(TICK.as_nanos());
    UpdateDeadline::Continue(u64::try_from(takte).unwrap_or(u64::MAX).max(1))
}

/// Höchstzahl der Einträge in der Ressourcentabelle einer Instanz (Streams, Wartezeiten, …). Eine
/// Rust-Komponente braucht wenige; ein Plug-in, das in einer Schleife Ressourcen anlegt, ohne sie
/// freizugeben, bekommt danach einen Fehler und bricht mit einem Trap ab (ein Ausfall).
const MAX_RESOURCES: usize = 4096;

/// Eine leere Ressourcentabelle mit [`MAX_RESOURCES`] als Obergrenze.
fn resource_table() -> ResourceTable {
    let mut table = ResourceTable::new();
    table.set_max_capacity(MAX_RESOURCES);
    table
}

/// Der Zustand eines Plug-ins im `Store`.
struct State {
    host: Box<dyn HostCalls>,
    wasi: WasiCtx,
    table: ResourceTable,
    limits: Grenzen,
    /// Start der Instanz (Nullpunkt der Monotonuhr).
    start: std::time::Instant,
    /// Wann die Frist des laufenden Aufrufs abläuft (für Wartezeiten des Plug-ins); um die Zeit in
    /// Programmdiensten verlängert, aber nie über `hard_deadline` hinaus.
    deadline: std::time::Instant,
    /// Die feste Obergrenze des laufenden Aufrufs (Beginn plus [`CallKind::max_wall`]; baut der
    /// Aufruf in einem offenen Schritt einen Verbund, die eines Befehls, siehe
    /// [`State::compound_deadline`]).
    hard_deadline: std::time::Instant,
    /// Beginn und Art des laufenden Aufrufs ([`State::fristen`]); `None` in einem Job (keine Frist).
    /// Daran hängt die feste Grenze jeder Verlängerung: Beginn plus Wanduhr eines Befehls.
    call: Option<(std::time::Instant, CallKind)>,
    /// Hat die Frist des laufenden Aufrufs für einen Verbund-Bau die eines Befehls bekommen? Dann
    /// setzen `commit`/`rollback` sie auf die der Aufrufart zurück.
    step_extended: bool,
    /// Hat das Plug-in einen Dokumentschritt offen (`begin`/`begin-long` bis `commit`/`rollback`)?
    /// Ein gewöhnlicher Schritt endet mit dem Aufruf, ein langer nicht.
    step_open: bool,
    /// Hat das Plug-in einen langen Schritt offen (`begin-long`, bis `commit`/`rollback` oder
    /// `step-cancelled`)? Er bleibt über das Ende des Aufrufs offen.
    long_step: bool,
    /// Gesamte Zeit in Programmdiensten seit dem Start der Instanz (für das Zustell-Budget).
    service_time: Duration,
    texts: PluginTexts,
    language: String,
    /// Nur in einer Job-Instanz: ihr Merkmal (Abbruch, hartes Ende).
    job: Option<Arc<JobSignal>>,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl State {
    /// Führt einen Aufruf ins Programm aus, dessen Dauer nicht zur Frist zählt: die Frist wird um
    /// die gebrauchte Zeit verlängert (die Epochen-Frist folgt über [`frist_verlaengern`]).
    /// Die Gutschrift endet an `hard_deadline`: wer teure Dienste in einer Schleife ruft, wird
    /// dort unterbrochen (eine Zeitüberschreitung).
    fn dienst<T>(&mut self, f: impl FnOnce(&mut dyn HostCalls) -> T) -> T {
        self.host.service_until(self.hard_deadline);
        let t = std::time::Instant::now();
        let r = f(&mut *self.host);
        let dauer = t.elapsed();
        self.service_time += dauer;
        self.deadline = (self.deadline + dauer).min(self.hard_deadline);
        r
    }

    /// Die feste Grenze jeder Verlängerung im laufenden Aufruf: sein Beginn plus die Wanduhr
    /// eines Befehls (30 s). `None` in einem Job (dort gibt es keine Frist).
    fn step_limit(&self) -> Option<std::time::Instant> {
        self.call
            .map(|(start, _)| start + CallKind::Command.max_wall())
    }

    /// Ein Verbund-Bau in einem offenen Schritt hat die Frist eines Befehls (Task 13, I1;
    /// Gesamtreview C1): Baut ein Aufruf, auch einer der Oberfläche (Dialogknopf, `on-result`,
    /// Werkzeug-Ereignis in einem langen Schritt), mit `insert-compound`/`replace-compound` einen
    /// Verbund, gelten für ihn die Wanduhr-Grenze und das Takt-Budget eines Befehls, beide
    /// gezählt ab dem **Beginn des Aufrufs**. Die Grenze ist fest: Wiederholte Bauten verschieben
    /// sie nicht, eine Schleife aus `begin`, Bau und `commit` endet spätestens dort. Nie kürzer
    /// als die bisherige Frist; ohne offenen Schritt (der Bau scheitert dann ohnehin) und in einem
    /// Job (ohne Frist) bleibt alles, wie es ist.
    fn compound_deadline(&mut self) {
        let (Some(limit), Some((start, _))) = (self.step_limit(), self.call) else {
            return;
        };
        if !self.step_open {
            return;
        }
        self.hard_deadline = self.hard_deadline.max(limit);
        let takte = (start + TICK * CallKind::Command.ticks() as u32).min(self.hard_deadline);
        self.deadline = self.deadline.max(takte);
        self.step_extended = true;
    }

    /// Endet ein Schritt (`commit`, `rollback`), dessen Verbund-Bau die Frist verlängert hat,
    /// gelten wieder die Fristen der Aufrufart, gezählt ab jetzt (der Bau selbst zählt nicht
    /// mit), aber nie über die feste Grenze des Aufrufs hinaus ([`Self::step_limit`]).
    fn step_ended(&mut self) {
        self.step_open = false;
        self.long_step = false;
        if !std::mem::take(&mut self.step_extended) {
            return;
        }
        let (Some(limit), Some((_, kind))) = (self.step_limit(), self.call) else {
            return;
        };
        let now = std::time::Instant::now();
        self.hard_deadline = (now + kind.max_wall()).min(limit);
        self.deadline = (now + TICK * kind.ticks() as u32).min(self.hard_deadline);
    }

    /// Setzt die Fristen für einen neuen Aufruf der Art `kind`. Ein gewöhnlicher Schritt des
    /// vorigen Aufrufs ist zu Ende (das Programm hat ihn zurückgerollt), ein langer bleibt offen.
    fn fristen(&mut self, kind: CallKind) {
        let now = std::time::Instant::now();
        self.deadline = now + TICK * kind.ticks() as u32;
        self.hard_deadline = now + kind.max_wall();
        self.call = Some((now, kind));
        self.step_extended = false;
        self.step_open = self.long_step;
    }

    /// Reicht einen Aufruf an die Zeichenfläche weiter (die Zeit zählt nicht zur Frist).
    fn canvas(&mut self, call: CanvasCall) -> Result<(), String> {
        self.dienst(|h| h.canvas(call))
    }

    /// Der Hinweis am Zeiger, jetzt in der Sprache des Plug-ins übersetzt (wie `document.begin`);
    /// ein leerer Schlüssel nimmt den Hinweis weg, ein unbekannter erscheint als Schlüssel.
    fn cursor_hint(&mut self, text_key: &str) {
        let text = (!text_key.is_empty()).then(|| {
            self.texts
                .lookup(&self.language, text_key, &[])
                .unwrap_or_else(|| text_key.to_string())
        });
        let _ = self.canvas(CanvasCall::SetCursorHint { text });
    }
}

/// Der Fehler zu ungültigen Zeichendaten (`plugin-canvas-bad-bytes`).
fn zeichendaten(e: DrawError) -> String {
    tr!("plugin-canvas-bad-bytes", error = e.to_string())
}

/// Liest Zeichendaten (Elemente, Kennungen oder Punkte) mit `lesen`; vorher die Länge gegen
/// [`MAX_CALL_BYTES`].
fn zeichenbytes<T>(
    bytes: &[u8],
    lesen: impl FnOnce(&[u8], usize) -> Result<T, DrawError>,
) -> Result<T, String> {
    if bytes.len() > MAX_CALL_BYTES {
        return Err(zeichendaten(DrawError::TooLarge {
            len: bytes.len(),
            max: MAX_CALL_BYTES,
        }));
    }
    lesen(bytes, MAX_WORKSPACE_ELEMENTS).map_err(zeichendaten)
}

/// Prüft die Rasterweite: endlich und größer als 0.
fn rasterweite(spacing: f64) -> Result<f64, String> {
    if spacing.is_finite() && spacing > 0.0 {
        Ok(spacing)
    } else {
        Err(tr!("plugin-canvas-bad-grid"))
    }
}

/// Prüft die Ebenen (höchstens [`MAX_LAYERS`], Texte höchstens [`MAX_COMMAND_STRING`] Bytes).
fn ebenen(layers: Vec<LayerInfo>) -> Result<Vec<LayerInfo>, String> {
    if layers.len() > MAX_LAYERS {
        return Err(zu_viele_ebenen());
    }
    if layers
        .iter()
        .any(|l| l.id.len() > MAX_COMMAND_STRING || l.label_key.len() > MAX_COMMAND_STRING)
    {
        return Err(zu_lang());
    }
    Ok(layers)
}

fn zu_viele_ebenen() -> String {
    tr!(
        "plugin-canvas-too-many-layers",
        max = MAX_LAYERS.to_string()
    )
}

/// „Zeichenkette zu lang“ (höchstens [`MAX_COMMAND_STRING`] Bytes).
fn zu_lang() -> String {
    tr!(
        "plugin-command-string-too-long",
        max = MAX_COMMAND_STRING.to_string()
    )
}

impl types::Host for State {}

impl log::Host for State {
    fn write(&mut self, level: Level, text: String) {
        self.host.log(level, &text);
    }
}

impl i18n::Host for State {
    fn text(&mut self, key: String, args: Vec<(String, String)>) -> String {
        self.texts.text(&self.language, &key, &args)
    }
}

impl ui::Host for State {
    fn message(&mut self, level: Level, text: String) {
        self.host.message(level, &text);
    }

    fn open_dialog(&mut self, d: Dialog) -> Result<(), String> {
        self.host.open_dialog(d)
    }

    fn close_dialog(&mut self, id: String) {
        self.host.close_dialog(&id);
    }

    fn choose_file(&mut self, mode: FileMode, filters: Vec<FileFilter>, suggested: String) -> u64 {
        self.host.choose_file(mode, filters, &suggested)
    }

    // Statuszeile und Fortschritt (0.4): die Texte in der Sprache des Plug-ins (wie
    // `i18n.text`), gekürzt auf [`MAX_TEXT`].
    fn status(&mut self, s: Status) {
        let text = raw::clip_to(
            &self.texts.text(&self.language, &s.text_key, &s.args),
            MAX_TEXT,
        );
        let button = s.button.map(|b| {
            let label = self.texts.text(&self.language, &b.label_key, &[]);
            (raw::clip_to(&label, MAX_TEXT), b.command)
        });
        self.host.status(StatusText {
            level: s.level,
            text,
            expires_s: s.expires,
            button,
        });
    }

    fn progress(&mut self, key: String, label_key: String, fraction: Option<f32>) {
        let label = raw::clip_to(&self.texts.text(&self.language, &label_key, &[]), MAX_TEXT);
        self.host.progress(&key, &label, anteil(fraction));
    }

    fn progress_done(&mut self, key: String) {
        self.host.progress_done(&key);
    }
}

/// Der Anteil eines Balkens auf [0, 1] begrenzt; `NaN` ist unbestimmt.
fn anteil(fraction: Option<f32>) -> Option<f32> {
    fraction.filter(|f| !f.is_nan()).map(|f| f.clamp(0.0, 1.0))
}

// Einstellungen (0.4): der gespeicherte Wert aus dem Postfach. Gebunden ist die rohe Fassung
// (`roh_binden_ui`), die den Schlüssel vor dem Kopieren begrenzt.
impl settings::Host for State {
    fn get(&mut self, key: String) -> Option<String> {
        self.dienst(|h| h.settings_get(&key))
    }
}

// Zwischenablage (0.4): nur schreiben. Gebunden ist die rohe Fassung (`roh_binden_ui`), die den
// Text vor dem Kopieren auf [`MAX_CLIPBOARD`] prüft.
impl clipboard::Host for State {
    fn write_text(&mut self, text: String) -> Result<(), String> {
        self.dienst(|h| h.clipboard_write(&text))
    }
}

impl State {
    /// `document.begin`/`begin-long`: Der Text des Schritts wird mit den Argumenten übersetzt wie
    /// bei `i18n.text`, solange das Plug-in läuft; kennen die Sprachdateien den Schlüssel nicht,
    /// gilt die Regel des Hosts (Name des Plug-ins und Schlüssel).
    fn begin_step(
        &mut self,
        label_key: String,
        args: Vec<(String, String)>,
        long: bool,
    ) -> Result<(), String> {
        let text = if label_key.is_empty() {
            None
        } else {
            self.texts.lookup(&self.language, &label_key, &args)
        };
        let r = self.dienst(|h| h.document_begin(&label_key, text, long));
        if r.is_ok() {
            self.long_step = long;
            self.step_open = true;
        }
        r
    }
}

impl document::Host for State {
    fn get(&mut self) -> Option<Section> {
        self.dienst(|h| h.document_get())
    }

    fn begin(&mut self, label_key: String, args: Vec<(String, String)>) -> Result<(), String> {
        self.begin_step(label_key, args, false)
    }

    fn set(&mut self, s: Section) -> Result<(), String> {
        self.dienst(|h| h.document_set(s))
    }

    fn remove(&mut self) -> Result<(), String> {
        self.dienst(|h| h.document_remove())
    }

    fn commit(&mut self) -> Result<(), String> {
        let r = self.dienst(|h| h.document_commit());
        if r.is_ok() {
            self.step_ended();
        }
        r
    }

    fn rollback(&mut self) {
        self.dienst(|h| h.document_rollback());
        self.step_ended();
    }

    // Ein langer Schritt bleibt über das Ende des Aufrufs hinaus offen (0.5).
    fn begin_long(&mut self, label_key: String, args: Vec<(String, String)>) -> Result<(), String> {
        self.begin_step(label_key, args, true)
    }

    fn state(&mut self) -> Option<DocState> {
        self.dienst(|h| h.document_state())
    }
}

impl files::Host for State {
    fn read(&mut self, h: u64) -> Result<Vec<u8>, String> {
        self.dienst(|host| host.files_read(h))
    }

    fn write(&mut self, h: u64, bytes: Vec<u8>) -> Result<(), String> {
        self.dienst(|host| host.files_write(h, &bytes))
    }

    fn size(&mut self, h: u64) -> Result<u64, String> {
        self.dienst(|host| host.files_size(h))
    }

    fn read_at(&mut self, h: u64, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        self.dienst(|host| host.files_read_at(h, offset, len))
    }

    fn append(&mut self, h: u64, bytes: Vec<u8>) -> Result<(), String> {
        self.dienst(|host| host.files_append(h, &bytes))
    }

    fn finish(&mut self, h: u64) -> Result<(), String> {
        self.dienst(|host| host.files_finish(h))
    }

    fn abort(&mut self, h: u64) {
        self.dienst(|host| host.files_abort(h))
    }
}

impl folder::Host for State {
    fn list(&mut self, rel: String) -> Result<Vec<String>, String> {
        self.dienst(|h| h.folder_list(&rel))
    }

    fn read(&mut self, rel: String) -> Result<Vec<u8>, String> {
        self.dienst(|h| h.folder_read(&rel))
    }

    fn write(&mut self, rel: String, bytes: Vec<u8>) -> Result<(), String> {
        self.dienst(|h| h.folder_write(&rel, &bytes))
    }

    fn size(&mut self, rel: String) -> Result<u64, String> {
        self.dienst(|h| h.folder_size(&rel))
    }

    fn read_at(&mut self, rel: String, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        self.dienst(|h| h.folder_read_at(&rel, offset, len))
    }

    fn append(&mut self, rel: String, bytes: Vec<u8>) -> Result<(), String> {
        self.dienst(|h| h.folder_append(&rel, &bytes))
    }

    fn finish(&mut self, rel: String) -> Result<(), String> {
        self.dienst(|h| h.folder_finish(&rel))
    }

    fn abort(&mut self, rel: String) {
        self.dienst(|h| h.folder_abort(&rel))
    }
}

// Eigener Datenordner (0.5): an den Host weitergereicht (die Zeit zählt nicht zur Frist).
impl data::Host for State {
    fn list(&mut self, a: Area, rel: String) -> Result<Vec<String>, String> {
        self.dienst(|h| h.data_list(a, &rel))
    }

    fn size(&mut self, a: Area, rel: String) -> Result<u64, String> {
        self.dienst(|h| h.data_size(a, &rel))
    }

    fn read(&mut self, a: Area, rel: String) -> Result<Vec<u8>, String> {
        self.dienst(|h| h.data_read(a, &rel))
    }

    fn read_at(&mut self, a: Area, rel: String, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        self.dienst(|h| h.data_read_at(a, &rel, offset, len))
    }

    fn write(&mut self, a: Area, rel: String, bytes: Vec<u8>) -> Result<(), String> {
        self.dienst(|h| h.data_write(a, &rel, &bytes))
    }

    fn append(&mut self, a: Area, rel: String, bytes: Vec<u8>) -> Result<(), String> {
        self.dienst(|h| h.data_append(a, &rel, &bytes))
    }

    fn finish(&mut self, a: Area, rel: String) -> Result<(), String> {
        self.dienst(|h| h.data_finish(a, &rel))
    }

    fn abort(&mut self, a: Area, rel: String) {
        self.dienst(|h| h.data_abort(a, &rel))
    }

    fn remove(&mut self, a: Area, rel: String) -> Result<(), String> {
        self.dienst(|h| h.data_remove(a, &rel))
    }

    fn usage(&mut self) -> u64 {
        self.dienst(|h| h.data_usage())
    }
}

// Hintergrund-Aufgaben (0.5): an den Host weitergereicht. Gebunden ist für `start` die rohe
// Fassung (`roh_binden`), die Art, Eingabe und Text vor dem Kopieren begrenzt.
impl job::Host for State {
    fn start(
        &mut self,
        kind: String,
        input: Vec<u8>,
        label_key: String,
        label_args: Vec<(String, String)>,
        watch: Watch,
    ) -> Result<JobId, String> {
        // Der Text der Statuszeile in der Sprache des Plug-ins (wie `ui.progress`).
        let label = raw::clip_to(
            &self.texts.text(&self.language, &label_key, &label_args),
            MAX_TEXT,
        );
        let language = self.language.clone();
        self.dienst(|h| h.job_start(kind, input, label, watch, &language))
    }

    fn cancel(&mut self, id: JobId) {
        self.host.job_cancel(id);
    }
}

impl job_ctx::Host for State {
    fn progress(&mut self, fraction: Option<f32>) {
        self.host.job_progress(anteil(fraction));
    }

    fn cancelled(&mut self) -> bool {
        self.host.job_cancelled()
    }
}

impl model::Host for State {
    fn sketches(&mut self) -> Result<Vec<SketchInfo>, String> {
        self.dienst(|h| h.model_sketches())
    }

    fn profiles(&mut self, sketch: u64) -> Result<Vec<Profile>, String> {
        self.dienst(|h| h.model_profiles(sketch))
    }

    fn bodies(&mut self) -> Result<Vec<BodyInfo>, String> {
        self.dienst(|h| h.model_bodies())
    }

    fn distance(&mut self, a: u64, b: u64) -> Result<f64, String> {
        let until = self.hard_deadline;
        self.dienst(|h| h.model_distance(a, b, until))
    }

    fn interference(&mut self, a: u64, b: u64) -> Result<f64, String> {
        let until = self.hard_deadline;
        self.dienst(|h| h.model_interference(a, b, until))
    }

    fn highlight(&mut self, bodies: Vec<u64>) {
        self.dienst(|h| h.model_highlight(&bodies))
    }

    fn profile(&mut self, sketch: u64, key: String) -> Result<Option<Profile>, String> {
        if key.len() > crate::services::MAX_PROFILE_KEY_BYTES {
            return Ok(None);
        }
        self.dienst(|h| h.model_profile(sketch, &key))
    }
}

impl bodies::Host for State {
    fn insert(
        &mut self,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<u64, String> {
        self.dienst(|h| h.bodies_insert(recipe, props, params))
    }

    fn replace(
        &mut self,
        body: u64,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(), String> {
        self.dienst(|h| h.bodies_replace(body, recipe, props, params))
    }

    fn remove(&mut self, body: u64) -> Result<(), String> {
        self.dienst(|h| h.bodies_remove(body))
    }

    fn own(&mut self) -> Result<Vec<BodyInfo>, String> {
        self.dienst(|h| h.bodies_own())
    }

    fn insert_compound(
        &mut self,
        recipe: CompoundRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<u64, String> {
        self.compound_deadline();
        self.dienst(|h| h.bodies_insert_compound(recipe, props, params))
    }

    fn replace_compound(
        &mut self,
        body: u64,
        recipe: CompoundRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(), String> {
        self.compound_deadline();
        self.dienst(|h| h.bodies_replace_compound(body, recipe, props, params))
    }
}

impl rights::Host for State {
    fn request(&mut self, r: Right) -> u64 {
        self.host.request_right(r)
    }

    fn granted(&mut self, r: Right) -> bool {
        self.host.right_granted(r)
    }
}

impl net::Host for State {
    fn get(&mut self, url: String) -> Result<u64, String> {
        self.host.net_get(&url)
    }
}

// Zeichenfläche (0.3). Diese Fassungen mit fertig gehobenen Werten überschreibt
// `roh_binden_canvas` mit rohen, die vor dem Kopieren prüfen; sie rechnen gleich.
impl canvas::Host for State {
    fn upsert(
        &mut self,
        workspace: String,
        layer: String,
        elements: Vec<u8>,
    ) -> Result<(), String> {
        let elements = zeichenbytes(&elements, draw::read_elements)?;
        self.canvas(CanvasCall::Upsert {
            workspace,
            layer,
            elements,
        })
    }

    fn remove(&mut self, workspace: String, layer: String, ids: Vec<u8>) -> Result<(), String> {
        let ids = zeichenbytes(&ids, draw::read_ids)?;
        self.canvas(CanvasCall::Remove {
            workspace,
            layer,
            ids,
        })
    }

    fn clear_layer(&mut self, workspace: String, layer: String) -> Result<(), String> {
        self.canvas(CanvasCall::ClearLayer { workspace, layer })
    }

    fn set_layers(&mut self, workspace: String, layers: Vec<LayerInfo>) -> Result<(), String> {
        let layers = ebenen(layers)?;
        self.canvas(CanvasCall::SetLayers { workspace, layers })
    }

    fn set_snap_points(
        &mut self,
        workspace: String,
        layer: String,
        points: Vec<u8>,
    ) -> Result<(), String> {
        let points = zeichenbytes(&points, draw::read_points)?;
        self.canvas(CanvasCall::SetSnapPoints {
            workspace,
            layer,
            points,
        })
    }

    fn set_drag_layer(&mut self, workspace: String, ids: Vec<u8>) -> Result<(), String> {
        let ids = zeichenbytes(&ids, draw::read_ids)?;
        self.canvas(CanvasCall::SetDragLayer { workspace, ids })
    }

    fn set_selection(&mut self, workspace: String, ids: Vec<u8>) -> Result<(), String> {
        let ids = zeichenbytes(&ids, draw::read_ids)?;
        self.canvas(CanvasCall::SetSelection { workspace, ids })
    }

    fn set_cursor_hint(&mut self, text_key: String) {
        self.cursor_hint(&text_key);
    }

    fn fit_view(&mut self, workspace: String) {
        let _ = self.canvas(CanvasCall::FitView { workspace });
    }

    fn set_grid(&mut self, workspace: String, spacing: f64) -> Result<(), String> {
        let spacing = rasterweite(spacing)?;
        self.canvas(CanvasCall::SetGrid { workspace, spacing })
    }

    fn want_hover(&mut self, workspace: String, on: bool) {
        let _ = self.canvas(CanvasCall::WantHover { workspace, on });
    }

    fn begin_tool(&mut self, workspace: String) -> Result<(), String> {
        self.canvas(CanvasCall::BeginTool { workspace })
    }

    fn end_tool(&mut self, workspace: String) {
        let _ = self.canvas(CanvasCall::EndTool { workspace });
    }
}

/// Der Epochen-Taktgeber: erhöht alle 10 ms die Epoche der Engine, bis er fallen gelassen wird.
struct Ticker {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Ticker {
    fn start(engine: wasmtime::Engine) -> Result<Ticker, PluginError> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("plugin-epochen".into())
            .spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    std::thread::sleep(TICK);
                    engine.increment_epoch();
                }
            })
            .map_err(|e| PluginError::Load(tr!("plugin-ticker-failed", error = e.to_string())))?;
        Ok(Ticker {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Die Meldung „Schnittstelle passt nicht“: `von` bis `bis` ist, was das Programm lädt (ein
/// einzelner Wert, wenn beide gleich sind).
fn api_mismatch_text(plugin: &str, wanted: &str, von: &str, bis: &str) -> String {
    tr!(
        "plugin-api-mismatch",
        plugin = plugin,
        wanted = wanted,
        from = von,
        to = bis,
        range = if von == bis { "one" } else { "many" }
    )
}

/// Die Laufzeit: übersetzt Plug-ins und startet Instanzen. Der Taktgeber läuft, solange die Engine oder
/// eine ihrer Instanzen lebt.
pub struct Engine {
    inner: wasmtime::Engine,
    ticker: Arc<Ticker>,
}

impl Engine {
    /// Richtet die Laufzeit ein (Cranelift, Komponentenmodell, Epochen-Unterbrechung). Ohne
    /// Debug-Angaben im Stacktrace: ein Absturz eines installierten Plug-ins baut keinen
    /// addr2line-Kontext aus den DWARF-Angaben (siehe [`Engine::new_dev`]).
    pub fn new() -> Result<Engine, PluginError> {
        Self::mit_namen_im_stacktrace(false)
    }

    /// Die Laufzeit für Entwicklungs-Plug-ins: wie [`Engine::new`], aber ein Absturz trägt
    /// Funktionsnamen, Datei und Zeile im Stacktrace (siehe [`backtrace_of`]); das kostet bei
    /// jedem Trap einen addr2line-Kontext. Komponenten sind an ihre Engine gebunden: ein
    /// Entwicklungs-Plug-in wird mit dieser Laufzeit übersetzt und gestartet, ohne Zwischenspeicher.
    pub fn new_dev() -> Result<Engine, PluginError> {
        Self::mit_namen_im_stacktrace(true)
    }

    fn mit_namen_im_stacktrace(namen: bool) -> Result<Engine, PluginError> {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        config.epoch_interruption(true);
        // Achtung: Diese Einstellung gehört zum Engine-Hash des Zwischenspeichers der übersetzten
        // Plug-ins; beim ersten Start mit dieser Fassung werden die zwischengespeicherten Module
        // deshalb einmal neu übersetzt.
        config.wasm_backtrace_details(if namen {
            wasmtime::WasmBacktraceDetails::Enable
        } else {
            wasmtime::WasmBacktraceDetails::Disable
        });
        let inner = wasmtime::Engine::new(&config)
            .map_err(|e| PluginError::Load(tr!("plugin-runtime-failed", error = e.to_string())))?;
        let ticker = Arc::new(Ticker::start(inner.clone())?);
        Ok(Engine { inner, ticker })
    }

    /// Die wasmtime-Engine (für den Zwischenspeicher in `places`).
    pub(crate) fn wasmtime(&self) -> &wasmtime::Engine {
        &self.inner
    }

    /// Prüft die Schnittstellenversion des Manifests (die einzige Stelle dafür): es lädt, was
    /// `planora_plugin_package::api_supported` annimmt (gleicher Major, Minor höchstens der des Programms).
    pub(crate) fn check_api(manifest: &Manifest) -> Result<(), PluginError> {
        if planora_plugin_package::api_supported(&manifest.api) {
            return Ok(());
        }
        // Geladen wird jede Fassung desselben Majors bis zum Minor des Programms: `<Major>.0` bis
        // [`planora_plugin_api::API_VERSION`] (heute „1.0“ bis „1.1“).
        let von = format!("{}.0", planora_plugin_package::API_MAJOR);
        Err(PluginError::Load(api_mismatch_text(
            &manifest.name,
            &manifest.api,
            &von,
            planora_plugin_api::API_VERSION,
        )))
    }

    /// Die Komponente darf nicht gegen einen neueren Minor des Vertrags gebaut sein, als ihr `api`
    /// im Manifest nennt (`planora:plugin/…@1.1.0` mit `api = "1.0"`): sonst könnte ein Programm 1.0
    /// sie laden und scheiterte erst beim Binden mit einem rohen Linker-Fehler.
    fn check_vertrag(&self, manifest: &Manifest, component: &Component) -> Result<(), PluginError> {
        let minor_von = |v: &str| v.split('.').nth(1).and_then(|m| m.parse::<u32>().ok());
        let Some(erlaubt) = minor_von(&manifest.api) else {
            return Ok(());
        };
        for (name, _) in component.component_type().imports(&self.inner) {
            let Some(rest) = name.strip_prefix("planora:plugin/") else {
                continue;
            };
            let Some((_, version)) = rest.split_once('@') else {
                continue;
            };
            if minor_von(version).is_some_and(|m| m > erlaubt) {
                let mut teile = version.split('.');
                let vertrag = format!(
                    "{}.{}",
                    teile.next().unwrap_or_default(),
                    teile.next().unwrap_or_default()
                );
                return Err(PluginError::Load(tr!(
                    "plugin-contract-newer",
                    plugin = &manifest.name,
                    contract = vertrag,
                    api = &manifest.api
                )));
            }
        }
        Ok(())
    }

    /// Übersetzt `wasm` und legt eine Instanz an. `languages` sind die Sprachdateien des Pakets
    /// (`Package::languages`), `host` nimmt die Aufrufe des Plug-ins entgegen.
    pub fn instantiate(
        &self,
        manifest: &Manifest,
        wasm: &[u8],
        languages: &BTreeMap<String, String>,
        host: Box<dyn HostCalls>,
    ) -> Result<Instance, PluginError> {
        let component = self.compile(manifest, wasm)?;
        self.instantiate_component(manifest, &component, languages, host)
    }

    /// Übersetzt `wasm` (ohne Zwischenspeicher; der Host nimmt `places::load_component`).
    pub fn compile(&self, manifest: &Manifest, wasm: &[u8]) -> Result<Component, PluginError> {
        Self::check_api(manifest)?;
        Component::new(&self.inner, wasm).map_err(|e| {
            PluginError::Load(tr!(
                "plugin-load-failed",
                plugin = &manifest.name,
                error = format!("{e:#}")
            ))
        })
    }

    /// Alles, was ein Plug-in importieren kann: WASI (`wasmtime_wasi::p2`, die Uhr mit Frist) und
    /// die Schnittstellen des Vertrags (die mit Listen und Texten roh).
    fn linker(&self) -> wasmtime::Result<Linker<State>> {
        let mut linker = Linker::<State>::new(&self.inner);
        linker.allow_shadowing(true);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
        clock_with_deadline(&mut linker)?;
        streams_with_cap(&mut linker)?;
        linker.allow_shadowing(false);
        v1::Plugin::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)?;
        roh_binden(&mut linker)?;
        Ok(linker)
    }

    /// Legt eine Instanz aus einer schon übersetzten Komponente an (siehe `places::load_component`).
    pub fn instantiate_component(
        &self,
        manifest: &Manifest,
        component: &Component,
        languages: &BTreeMap<String, String>,
        host: Box<dyn HostCalls>,
    ) -> Result<Instance, PluginError> {
        let konto = Speicherkonto::new(manifest.memory_mb);
        self.anlegen(manifest, component, languages, host, konto, None)
    }

    /// Legt eine Job-Instanz an: dieselbe übersetzte Komponente, eigener `Store` mit frischem
    /// Speicher, gebucht auf `konto` (das Konto der Hauptinstanz, [`Instance::konto`]); kein `init`.
    /// Passt schon der Anfangsspeicher nicht ins Budget, ist das [`PluginError::OutOfMemory`].
    #[allow(clippy::too_many_arguments)]
    pub fn instantiate_job(
        &self,
        manifest: &Manifest,
        component: &Component,
        languages: &BTreeMap<String, String>,
        language: &str,
        konto: Arc<Speicherkonto>,
        host: Box<dyn HostCalls>,
        signal: Arc<JobSignal>,
    ) -> Result<Instance, PluginError> {
        let mut inst = self.anlegen(manifest, component, languages, host, konto, Some(signal))?;
        inst.store.data_mut().language = language.to_string();
        Ok(inst)
    }

    fn anlegen(
        &self,
        manifest: &Manifest,
        component: &Component,
        languages: &BTreeMap<String, String>,
        host: Box<dyn HostCalls>,
        konto: Arc<Speicherkonto>,
        job: Option<Arc<JobSignal>>,
    ) -> Result<Instance, PluginError> {
        Self::check_api(manifest)?;
        self.check_vertrag(manifest, component)?;
        let setup = |e: wasmtime::Error| {
            PluginError::Load(tr!(
                "plugin-setup-failed",
                plugin = &manifest.name,
                error = format!("{e:#}")
            ))
        };
        let linker = self.linker().map_err(setup)?;

        let stdout = Ausgabe::default();
        let stderr = Ausgabe::default();
        // Leeres WASI: keine Ordner, keine Umgebung, keine Argumente, kein Netz.
        let start = std::time::Instant::now();
        let wasi = WasiCtxBuilder::new()
            .stdout(stdout.clone())
            .stderr(stderr.clone())
            .wall_clock(Wanduhr)
            .monotonic_clock(GrobeMonotonuhr(start))
            // Keine Sockets und keine Namensauflösung (wasi:sockets): `create-tcp-socket` und
            // `create-udp-socket` geben `access-denied` zurück, ohne ein OS-Socket anzulegen.
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false)
            .build();
        let state = State {
            host,
            wasi,
            table: resource_table(),
            limits: Grenzen::new(konto),
            start,
            deadline: start + TICK * CallKind::Command.ticks() as u32,
            hard_deadline: start + CallKind::Command.max_wall(),
            call: Some((start, CallKind::Command)),
            step_extended: false,
            step_open: false,
            long_step: false,
            service_time: Duration::ZERO,
            texts: PluginTexts::new(languages),
            language: "en".to_string(),
            job,
        };
        let mut store = Store::new(&self.inner, state);
        store.limiter(|s| &mut s.limits);
        // Die äußerste Schranke für jedes Heben aus dem Plug-in (siehe `raw::HOSTCALL_BYTES`).
        store.set_hostcall_fuel(raw::HOSTCALL_BYTES);
        store.epoch_deadline_callback(|ctx| Ok(frist(ctx.data())));
        // Auch das Einrichten der Instanz hat eine Frist (ein Start-Abschnitt könnte endlos laufen).
        store.set_epoch_deadline(CallKind::Command.ticks());
        let welt = linker
            .instantiate(&mut store, component)
            .and_then(|inst| v1::Plugin::new(&mut store, &inst).map(|w| (inst, w)));
        let (inst, plugin) = match welt {
            Ok(w) => w,
            Err(e) => {
                return Err(match classify(&e, store.data().limits.oom) {
                    PluginError::Trap(_) => setup(e),
                    other => other,
                });
            }
        };
        Ok(Instance {
            store,
            inst,
            plugin,
            dead: false,
            last_trace: Vec::new(),
            trace_dev: false,
            stdout,
            stderr,
            _ticker: Arc::clone(&self.ticker),
        })
    }
}

/// Was ein Export zurückgibt (für den Grund, wenn sein Ergebnis über der Grenze liegt).
#[derive(Clone, Copy)]
enum Ergebnis {
    Anmeldung,
    Fehlertext,
    Abschnitt,
    Baum,
    Menue,
}

/// Macht aus einem Ergebnis über seiner Grenze ([`raw::Zuviel`]) den Grund des Ausfalls, der die
/// Grenze nennt (etwa „Der Baum ist größer als 16 MiB.“); andere Fehler bleiben.
fn zu_gross(was: Ergebnis) -> impl FnOnce(wasmtime::Error) -> wasmtime::Error {
    move |e| {
        let Some(raw::Zuviel(bytes)) = e.downcast_ref::<raw::Zuviel>() else {
            return e;
        };
        format_err!("{}", zu_gross_text(was, *bytes))
    }
}

/// Der Grund zu einem Ergebnis über seiner Grenze. `bytes` ist die Grenze des Hebens (mit
/// [`REST`]); ein Abschnitt (`section-upgrade`, `run-job`) nennt dagegen die Grenze des Vertrags
/// ([`MAX_BYTES`], 64 MiB), nicht die 65 MiB, bis zu denen er noch gehoben wird.
fn zu_gross_text(was: Ergebnis, bytes: usize) -> String {
    let mib = |b: usize| (b >> 20).max(1).to_string();
    match was {
        Ergebnis::Baum => tr!("plugin-tree-too-large-bytes", max = mib(bytes)),
        Ergebnis::Fehlertext => tr!("plugin-error-text-too-large", max = mib(bytes)),
        Ergebnis::Abschnitt => tr!("plugin-result-too-large", max = mib(MAX_BYTES)),
        Ergebnis::Anmeldung | Ergebnis::Menue => {
            tr!("plugin-result-too-large", max = mib(bytes))
        }
    }
}

/// Ein Fehler des Plug-ins (Text aus `result<_, string>`), gekürzt auf [`MAX_TEXT`].
fn fehler(text: String) -> PluginError {
    PluginError::Plugin(raw::clip_to(&text, MAX_TEXT))
}

/// Ein Pfad im freigegebenen Ordner, höchstens [`MAX_PATH`] Bytes; ein längerer ergibt den Fehler
/// von `check_rel_path` (mit gekürztem Pfad), ohne kopiert zu werden.
fn pfad(s: &mut StoreContextMut<'_, State>, rel: &WasmText) -> Result<String, String> {
    // Leer heißt hier: zu lang (ungültige Daten melden sich mit eigenem Text).
    raw::text(s, rel, MAX_PATH, &String::new).map_err(|e| {
        if e.is_empty() {
            tr!(
                "plugin-folder-bad-path",
                path = raw::text_clipped(s, rel, 64)
            )
        } else {
            e
        }
    })
}

/// Ersetzt die Aufrufe mit Listen und Texten aus `add_to_linker` durch rohe Fassungen, die vor dem
/// Kopieren zählen und messen (siehe `raw`): `log.write`, `i18n.text`, `ui.message`,
/// `ui.open-dialog`, `ui.close-dialog`, `ui.choose-file`, `document.begin`,
/// `document.begin-long`, `document.set`, `files.write`, `files.append`, `folder.*`,
/// `net.get`, `job.start` und `bodies.insert`/`replace`. Danach rufen sie dieselben Dienste wie
/// die übrigen (`State` als Host; wasmtime prüft nach Namen und Form). Dazu kommen
/// [`roh_binden_canvas`] und [`roh_binden_ui`].
fn roh_binden(linker: &mut Linker<State>) -> wasmtime::Result<()> {
    let name = |i: &str| format!("planora:plugin/{i}@{VERTRAG}");
    linker.allow_shadowing(true);
    {
        let mut i = linker.instance(&name("log"))?;
        i.func_wrap(
            "write",
            |mut s: StoreContextMut<'_, State>, (level, text): (Level, WasmText)| {
                let text = raw::text_clipped(&mut s, &text, MAX_TEXT);
                log::Host::write(s.data_mut(), level, text);
                Ok(())
            },
        )?;
    }
    {
        let mut i = linker.instance(&name("i18n"))?;
        i.func_wrap(
            "text",
            |mut s: StoreContextMut<'_, State>,
             (Begrenzt(key), args): (Begrenzt<String, I18N_BYTES>, Vec<(String, String)>)| {
                Ok((i18n::Host::text(s.data_mut(), key, args),))
            },
        )?;
    }
    {
        let mut i = linker.instance(&name("ui"))?;
        i.func_wrap(
            "message",
            |mut s: StoreContextMut<'_, State>, (level, text): (Level, WasmText)| {
                let text = raw::text_clipped(&mut s, &text, MAX_TEXT);
                ui::Host::message(s.data_mut(), level, text);
                Ok(())
            },
        )?;
        i.func_wrap(
            "open-dialog",
            |mut s: StoreContextMut<'_, State>, (d,): (RawDialog,)| {
                let mut budget = Budget::new(MAX_DIALOG_BYTES);
                let r = raw::lift_dialog(&mut s, &d, &mut budget)
                    .and_then(|d| ui::Host::open_dialog(s.data_mut(), d));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "close-dialog",
            |mut s: StoreContextMut<'_, State>, (id,): (WasmText,)| {
                // Eine längere Kennung hat kein Dialog (`check_dialog`): nichts zu schließen.
                if let Ok(id) = raw::text(&mut s, &id, MAX_DIALOG_STRING, &String::new) {
                    ui::Host::close_dialog(s.data_mut(), id);
                }
                Ok(())
            },
        )?;
        i.func_wrap(
            "choose-file",
            |mut s: StoreContextMut<'_, State>,
             (mode, filters, suggested): (FileMode, WasmList<RawFilter>, WasmText)| {
                let request = match raw::lift_filters(&mut s, &filters, &suggested) {
                    Ok((filters, suggested)) => {
                        ui::Host::choose_file(s.data_mut(), mode, filters, suggested)
                    }
                    Err(reason) => s.data_mut().host.choose_file_refused(reason),
                };
                Ok((request,))
            },
        )?;
    }
    {
        let mut i = linker.instance(&name("document"))?;
        // Schlüssel und Argumente des Schritt-Texts: geprüft vor dem Kopieren (wie `i18n.text`).
        i.func_wrap(
            "begin",
            |mut s: StoreContextMut<'_, State>,
             (label_key, args): (WasmText, WasmList<(WasmText, WasmText)>)| {
                let r = raw::lift_label(&mut s, &label_key, &args, I18N_BYTES)
                    .and_then(|(k, a)| document::Host::begin(s.data_mut(), k, a));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "begin-long",
            |mut s: StoreContextMut<'_, State>,
             (label_key, args): (WasmText, WasmList<(WasmText, WasmText)>)| {
                let r = raw::lift_label(&mut s, &label_key, &args, I18N_BYTES)
                    .and_then(|(k, a)| document::Host::begin_long(s.data_mut(), k, a));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "set",
            |mut s: StoreContextMut<'_, State>, (section,): (RawSection,)| {
                let r = raw::section(&mut s, &section)
                    .and_then(|section| document::Host::set(s.data_mut(), section));
                Ok((r,))
            },
        )?;
    }
    {
        let mut i = linker.instance(&name("files"))?;
        i.func_wrap(
            "write",
            |mut s: StoreContextMut<'_, State>, (h, bytes): (u64, WasmList<u8>)| {
                let r = raw::bytes(&mut s, &bytes, MAX_BYTES)
                    .and_then(|bytes| files::Host::write(s.data_mut(), h, bytes));
                Ok((r,))
            },
        )?;
        // Ein Stück höchstens `MAX_BYTES`, geprüft vor dem Kopieren (wie `write`).
        i.func_wrap(
            "append",
            |mut s: StoreContextMut<'_, State>, (h, bytes): (u64, WasmList<u8>)| {
                let r = raw::bytes(&mut s, &bytes, MAX_BYTES)
                    .and_then(|bytes| files::Host::append(s.data_mut(), h, bytes));
                Ok((r,))
            },
        )?;
    }
    {
        let mut i = linker.instance(&name("folder"))?;
        i.func_wrap(
            "list",
            |mut s: StoreContextMut<'_, State>, (rel,): (WasmText,)| {
                let r = pfad(&mut s, &rel).and_then(|rel| folder::Host::list(s.data_mut(), rel));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "read",
            |mut s: StoreContextMut<'_, State>, (rel,): (WasmText,)| {
                let r = pfad(&mut s, &rel).and_then(|rel| folder::Host::read(s.data_mut(), rel));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "write",
            |mut s: StoreContextMut<'_, State>, (rel, bytes): (WasmText, WasmList<u8>)| {
                let r = pfad(&mut s, &rel).and_then(|rel| {
                    let bytes = raw::bytes(&mut s, &bytes, MAX_BYTES)?;
                    folder::Host::write(s.data_mut(), rel, bytes)
                });
                Ok((r,))
            },
        )?;
        // Die Stück-Aufrufe (0.5): Pfad höchstens `MAX_PATH`, ein Stück höchstens `MAX_BYTES`,
        // beides vor dem Kopieren geprüft.
        i.func_wrap(
            "size",
            |mut s: StoreContextMut<'_, State>, (rel,): (WasmText,)| {
                let r = pfad(&mut s, &rel).and_then(|rel| folder::Host::size(s.data_mut(), rel));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "read-at",
            |mut s: StoreContextMut<'_, State>, (rel, offset, len): (WasmText, u64, u32)| {
                let r = pfad(&mut s, &rel)
                    .and_then(|rel| folder::Host::read_at(s.data_mut(), rel, offset, len));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "append",
            |mut s: StoreContextMut<'_, State>, (rel, bytes): (WasmText, WasmList<u8>)| {
                let r = pfad(&mut s, &rel).and_then(|rel| {
                    let bytes = raw::bytes(&mut s, &bytes, MAX_BYTES)?;
                    folder::Host::append(s.data_mut(), rel, bytes)
                });
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "finish",
            |mut s: StoreContextMut<'_, State>, (rel,): (WasmText,)| {
                let r = pfad(&mut s, &rel).and_then(|rel| folder::Host::finish(s.data_mut(), rel));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "abort",
            |mut s: StoreContextMut<'_, State>, (rel,): (WasmText,)| {
                // Ein zu langer Pfad gehört zu keinem Anhang: nichts zu verwerfen.
                if let Ok(rel) = pfad(&mut s, &rel) {
                    folder::Host::abort(s.data_mut(), rel);
                }
                Ok(())
            },
        )?;
    }
    {
        let mut i = linker.instance(&name("net"))?;
        i.func_wrap(
            "get",
            |mut s: StoreContextMut<'_, State>, (url,): (WasmText,)| {
                let too_long = || tr!("plugin-url-too-long", max = MAX_URL_LEN.to_string());
                let r = raw::text(&mut s, &url, MAX_URL_LEN, &too_long)
                    .and_then(|url| net::Host::get(s.data_mut(), url));
                Ok((r,))
            },
        )?;
    }
    {
        // `job.start` (0.5): Art höchstens `MAX_COMMAND_STRING`, Eingabe höchstens `MAX_BYTES`,
        // Text wie `document.begin` – alles vor dem Kopieren geprüft.
        let mut i = linker.instance(&name("job"))?;
        i.func_wrap(
            "start",
            |mut s: StoreContextMut<'_, State>,
             (kind, input, label_key, args, watch): (
                WasmText,
                WasmList<u8>,
                WasmText,
                WasmList<(WasmText, WasmText)>,
                Watch,
            )| {
                let too_long = || {
                    tr!(
                        "plugin-command-string-too-long",
                        max = MAX_COMMAND_STRING.to_string()
                    )
                };
                let r = raw::text(&mut s, &kind, MAX_COMMAND_STRING, &too_long).and_then(|kind| {
                    let input = raw::bytes(&mut s, &input, MAX_BYTES)?;
                    let (k, a) = raw::lift_label(&mut s, &label_key, &args, I18N_BYTES)?;
                    job::Host::start(s.data_mut(), kind, input, k, a, watch)
                });
                Ok((r,))
            },
        )?;
    }
    {
        // `bodies.insert`/`replace` (0.6): Recht, Modus, Schritt und Byte-Budget des Schritts vor
        // dem Heben (`HostCalls::bodies_check`); `params`, Texte, STEP-Bytes, Netz und
        // Profilpunkte vor dem Kopieren begrenzt (`raw::lift_body`).
        let mut i = linker.instance(&name("bodies"))?;
        i.func_wrap(
            "insert",
            |mut s: StoreContextMut<'_, State>,
             (recipe, props, params): (RawBodyRecipe, RawBodyProps, WasmList<u8>)| {
                // Erst billig prüfen (Recht, Modus, Schritt, Budget), dann kopieren (Minor 1).
                let size = raw::body_size(&mut s, &recipe, &params);
                let r = s
                    .data_mut()
                    .host
                    .bodies_check(params.len(), size)
                    .and_then(|()| raw::lift_body(&mut s, &recipe, &props, &params))
                    .and_then(|(recipe, props, params)| {
                        bodies::Host::insert(s.data_mut(), recipe, props, params)
                    });
                if r.is_ok() {
                    s.data_mut().host.bodies_spent(size);
                }
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "replace",
            |mut s: StoreContextMut<'_, State>,
             (body, recipe, props, params): (u64, RawBodyRecipe, RawBodyProps, WasmList<u8>)| {
                let size = raw::body_size(&mut s, &recipe, &params);
                let r = s
                    .data_mut()
                    .host
                    .bodies_check(params.len(), size)
                    .and_then(|()| raw::lift_body(&mut s, &recipe, &props, &params))
                    .and_then(|(recipe, props, params)| {
                        bodies::Host::replace(s.data_mut(), body, recipe, props, params)
                    });
                if r.is_ok() {
                    s.data_mut().host.bodies_spent(size);
                }
                Ok((r,))
            },
        )?;
        // `bodies.insert-compound`/`replace-compound` (1.1): dieselbe Reihenfolge, dasselbe
        // Budget und dieselbe Punktezählung wie oben, nur über die ganze Anleitung
        // (`raw::compound_size`, `raw::lift_compound`). Ein Verbund belastet so nicht mehr als
        // mehrere einfache `insert`.
        i.func_wrap(
            "insert-compound",
            |mut s: StoreContextMut<'_, State>,
             (recipe, props, params): (RawCompoundRecipe, RawBodyProps, WasmList<u8>)| {
                let size = raw::compound_size(&mut s, &recipe, &params);
                let r = s
                    .data_mut()
                    .host
                    .bodies_check(params.len(), size)
                    .and_then(|()| raw::lift_compound(&mut s, &recipe, &props, &params))
                    .and_then(|(recipe, props, params)| {
                        bodies::Host::insert_compound(s.data_mut(), recipe, props, params)
                    });
                if r.is_ok() {
                    s.data_mut().host.bodies_spent(size);
                }
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "replace-compound",
            |mut s: StoreContextMut<'_, State>,
             (body, recipe, props, params): (
                u64,
                RawCompoundRecipe,
                RawBodyProps,
                WasmList<u8>,
            )| {
                let size = raw::compound_size(&mut s, &recipe, &params);
                let r = s
                    .data_mut()
                    .host
                    .bodies_check(params.len(), size)
                    .and_then(|()| raw::lift_compound(&mut s, &recipe, &props, &params))
                    .and_then(|(recipe, props, params)| {
                        bodies::Host::replace_compound(s.data_mut(), body, recipe, props, params)
                    });
                if r.is_ok() {
                    s.data_mut().host.bodies_spent(size);
                }
                Ok((r,))
            },
        )?;
    }
    linker.allow_shadowing(false);
    roh_binden_canvas(linker)?;
    roh_binden_ui(linker)
}

/// Ersetzt die Aufrufe aus Vertrag 0.4 (`ui.status`, `ui.progress`, `ui.progress-done`,
/// `settings.get`, `clipboard.write-text`) durch rohe Fassungen: Schlüssel und Befehle höchstens [`MAX_COMMAND_STRING`]
/// Bytes, die Argumente einer Meldung mit allen Texten höchstens [`I18N_BYTES`] (wie `i18n.text`)
/// – vor dem Kopieren geprüft. Ein zu großer Wert kommt nicht an; das Protokoll nennt den Grund.
/// Ein zu langer Schlüssel in `settings.get` gehört zu keiner Einstellung (`none`).
fn roh_binden_ui(linker: &mut Linker<State>) -> wasmtime::Result<()> {
    let name = |i: &str| format!("planora:plugin/{i}@{VERTRAG}");
    linker.allow_shadowing(true);
    let mut i = linker.instance(&name("ui"))?;
    i.func_wrap(
        "status",
        |mut s: StoreContextMut<'_, State>, (st,): (raw::RawStatus,)| {
            match raw::lift_status(&mut s, &st, I18N_BYTES) {
                Ok(st) => ui::Host::status(s.data_mut(), st),
                Err(reason) => s.data_mut().host.log(Level::Warning, &reason),
            }
            Ok(())
        },
    )?;
    i.func_wrap(
        "progress",
        |mut s: StoreContextMut<'_, State>,
         (key, label_key, fraction): (WasmText, WasmText, Option<f32>)| {
            let r = raw::text(&mut s, &key, MAX_COMMAND_STRING, &zu_lang).and_then(|key| {
                raw::text(&mut s, &label_key, MAX_COMMAND_STRING, &zu_lang).map(|l| (key, l))
            });
            match r {
                Ok((key, label_key)) => ui::Host::progress(s.data_mut(), key, label_key, fraction),
                Err(reason) => s.data_mut().host.log(Level::Warning, &reason),
            }
            Ok(())
        },
    )?;
    i.func_wrap(
        "progress-done",
        |mut s: StoreContextMut<'_, State>, (key,): (WasmText,)| {
            // Ein längerer Schlüssel gehört zu keinem Balken: nichts zu entfernen.
            if let Ok(key) = raw::text(&mut s, &key, MAX_COMMAND_STRING, &String::new) {
                ui::Host::progress_done(s.data_mut(), key);
            }
            Ok(())
        },
    )?;
    let mut i = linker.instance(&name("settings"))?;
    i.func_wrap(
        "get",
        |mut s: StoreContextMut<'_, State>, (key,): (WasmText,)| {
            // Schlüssel sind höchstens so lang (`settings::check_settings`).
            let value = raw::text(&mut s, &key, MAX_COMMAND_STRING, &String::new)
                .ok()
                .and_then(|key| settings::Host::get(s.data_mut(), key));
            Ok((value,))
        },
    )?;
    let mut i = linker.instance(&name("clipboard"))?;
    i.func_wrap(
        "write-text",
        |mut s: StoreContextMut<'_, State>, (text,): (WasmText,)| {
            // Zu langer Text: abgewiesen, ohne kopiert zu werden.
            let r = match raw::text(&mut s, &text, MAX_CLIPBOARD, &String::new) {
                Ok(text) => clipboard::Host::write_text(s.data_mut(), text),
                Err(reason) if reason.is_empty() => Err(tr!("plugin-clipboard-too-large")),
                Err(reason) => Err(reason),
            };
            Ok((r,))
        },
    )?;
    linker.allow_shadowing(false);
    Ok(())
}

/// Ein Arbeitsbereich eines Canvas-Aufrufs, höchstens [`MAX_COMMAND_STRING`] Bytes (so lang ist
/// höchstens ein angemeldeter); ein längerer ist unbekannt, ohne kopiert zu werden.
fn bereich(s: &mut StoreContextMut<'_, State>, w: &WasmText) -> Result<String, String> {
    // Leer heißt hier: zu lang (ungültige Daten melden sich mit eigenem Text).
    raw::text(s, w, MAX_COMMAND_STRING, &String::new).map_err(|e| {
        if e.is_empty() {
            tr!(
                "plugin-canvas-unknown-workspace",
                workspace = raw::text_clipped(s, w, 64)
            )
        } else {
            e
        }
    })
}

/// Eine Ebene oder ein Textschlüssel eines Canvas-Aufrufs, höchstens [`MAX_COMMAND_STRING`] Bytes.
fn kennung(s: &mut StoreContextMut<'_, State>, t: &WasmText) -> Result<String, String> {
    raw::text(s, t, MAX_COMMAND_STRING, &zu_lang)
}

/// Liest Zeichendaten direkt im Speicher des Plug-ins, ohne die Bytes zu kopieren (die Länge prüft
/// [`zeichenbytes`] vor dem Lesen gegen [`MAX_CALL_BYTES`]).
fn roh_zeichen<T>(
    s: &StoreContextMut<'_, State>,
    bytes: &WasmList<u8>,
    lesen: impl FnOnce(&[u8], usize) -> Result<T, DrawError>,
) -> Result<T, String> {
    zeichenbytes(bytes.as_le_slice(s.as_context()), lesen)
}

/// Ersetzt die Aufrufe von `canvas` durch rohe Fassungen: Texte höchstens [`MAX_COMMAND_STRING`] Bytes, Bytes höchstens [`MAX_CALL_BYTES`] und
/// direkt im Speicher des Plug-ins gelesen, Ebenen höchstens [`MAX_LAYERS`] – alles vor dem
/// Kopieren geprüft.
fn roh_binden_canvas(linker: &mut Linker<State>) -> wasmtime::Result<()> {
    type S<'a> = StoreContextMut<'a, State>;
    linker.allow_shadowing(true);
    let mut i = linker.instance(&format!("planora:plugin/canvas@{VERTRAG}"))?;
    i.func_wrap(
        "upsert",
        |mut s: S<'_>, (w, l, bytes): (WasmText, WasmText, WasmList<u8>)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let layer = kennung(&mut s, &l)?;
                let elements = roh_zeichen(&s, &bytes, draw::read_elements)?;
                s.data_mut().canvas(CanvasCall::Upsert {
                    workspace,
                    layer,
                    elements,
                })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap(
        "remove",
        |mut s: S<'_>, (w, l, bytes): (WasmText, WasmText, WasmList<u8>)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let layer = kennung(&mut s, &l)?;
                let ids = roh_zeichen(&s, &bytes, draw::read_ids)?;
                s.data_mut().canvas(CanvasCall::Remove {
                    workspace,
                    layer,
                    ids,
                })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap(
        "clear-layer",
        |mut s: S<'_>, (w, l): (WasmText, WasmText)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let layer = kennung(&mut s, &l)?;
                s.data_mut()
                    .canvas(CanvasCall::ClearLayer { workspace, layer })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap(
        "set-layers",
        |mut s: S<'_>, (w, layers): (WasmText, WasmList<RawLayer>)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let layers = raw::lift_layers(&mut s, &layers)?;
                s.data_mut()
                    .canvas(CanvasCall::SetLayers { workspace, layers })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap(
        "set-snap-points",
        |mut s: S<'_>, (w, l, bytes): (WasmText, WasmText, WasmList<u8>)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let layer = kennung(&mut s, &l)?;
                let points = roh_zeichen(&s, &bytes, draw::read_points)?;
                s.data_mut().canvas(CanvasCall::SetSnapPoints {
                    workspace,
                    layer,
                    points,
                })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap(
        "set-drag-layer",
        |mut s: S<'_>, (w, bytes): (WasmText, WasmList<u8>)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let ids = roh_zeichen(&s, &bytes, draw::read_ids)?;
                s.data_mut()
                    .canvas(CanvasCall::SetDragLayer { workspace, ids })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap(
        "set-selection",
        |mut s: S<'_>, (w, bytes): (WasmText, WasmList<u8>)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let ids = roh_zeichen(&s, &bytes, draw::read_ids)?;
                s.data_mut()
                    .canvas(CanvasCall::SetSelection { workspace, ids })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap("set-cursor-hint", |mut s: S<'_>, (key,): (WasmText,)| {
        // Ein längerer Schlüssel hat keine Übersetzung: ohne Wirkung.
        if let Ok(key) = kennung(&mut s, &key) {
            s.data_mut().cursor_hint(&key);
        }
        Ok(())
    })?;
    i.func_wrap("fit-view", |mut s: S<'_>, (w,): (WasmText,)| {
        if let Ok(workspace) = bereich(&mut s, &w) {
            let _ = s.data_mut().canvas(CanvasCall::FitView { workspace });
        }
        Ok(())
    })?;
    i.func_wrap("set-grid", |mut s: S<'_>, (w, spacing): (WasmText, f64)| {
        let mut r = || {
            let workspace = bereich(&mut s, &w)?;
            let spacing = rasterweite(spacing)?;
            s.data_mut()
                .canvas(CanvasCall::SetGrid { workspace, spacing })
        };
        Ok((r(),))
    })?;
    i.func_wrap("want-hover", |mut s: S<'_>, (w, on): (WasmText, bool)| {
        if let Ok(workspace) = bereich(&mut s, &w) {
            let _ = s.data_mut().canvas(CanvasCall::WantHover { workspace, on });
        }
        Ok(())
    })?;
    i.func_wrap("begin-tool", |mut s: S<'_>, (w,): (WasmText,)| {
        let r = bereich(&mut s, &w)
            .and_then(|workspace| s.data_mut().canvas(CanvasCall::BeginTool { workspace }));
        Ok((r,))
    })?;
    i.func_wrap("end-tool", |mut s: S<'_>, (w,): (WasmText,)| {
        if let Ok(workspace) = bereich(&mut s, &w) {
            let _ = s.data_mut().canvas(CanvasCall::EndTool { workspace });
        }
        Ok(())
    })?;
    linker.allow_shadowing(false);
    Ok(())
}

/// Ein Rahmen des Stacktraces eines Absturzes (jeder Wert, den die Debug-Angaben des Plug-ins
/// hergeben).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceFrame {
    pub function: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
}

/// Der Name einer Funktion ohne Rust-Verschlüsselung und Hash (`zahnrad::kontur`).
fn lesbar(name: &str) -> String {
    format!("{:#}", rustc_demangle::demangle(name))
}

/// Kürzt einen Pfad aus den Debug-Angaben auf `<Kiste>/src/<Datei>` (ohne Ordner des Entwicklers,
/// mit `/`); ohne `src`-Ordner bleibt nur der Dateiname.
fn kurzer_pfad(pfad: &str) -> String {
    let pfad = pfad.replace('\\', "/");
    let teile: Vec<&str> = pfad.split('/').filter(|t| !t.is_empty()).collect();
    match teile.iter().rposition(|t| *t == "src") {
        Some(i) => teile[i.saturating_sub(1)..].join("/"),
        None => teile.last().map_or_else(String::new, |t| (*t).to_string()),
    }
}

/// Die Rahmen des WebAssembly-Stacktraces im Fehler `e` (der oberste zuerst); leer, wenn der
/// Fehler keinen trägt. Eingebettete (inlined) Aufrufe ergeben je einen eigenen Rahmen.
pub fn backtrace_of(e: &wasmtime::Error) -> Vec<TraceFrame> {
    let Some(bt) = e.downcast_ref::<wasmtime::WasmBacktrace>() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for frame in bt.frames() {
        if frame.symbols().is_empty() {
            out.push(TraceFrame {
                function: frame.func_name().map(lesbar),
                file: None,
                line: None,
            });
            continue;
        }
        for symbol in frame.symbols() {
            out.push(TraceFrame {
                function: symbol.name().or_else(|| frame.func_name()).map(lesbar),
                file: symbol.file().map(kurzer_pfad),
                line: symbol.line(),
            });
        }
    }
    out
}

/// Der Stacktrace als Text, eine Zeile je Rahmen: `  3: zahnrad::kontur (src/lib.rs:231)`;
/// ohne Angaben `  0: <unbekannt>`.
pub fn format_trace(frames: &[TraceFrame]) -> String {
    let mut lines = Vec::with_capacity(frames.len());
    for (n, f) in frames.iter().enumerate() {
        let name = f.function.as_deref().unwrap_or("<unbekannt>");
        let mut line = format!("{n:>3}: {name}");
        match (&f.file, f.line) {
            (Some(file), Some(l)) => line.push_str(&format!(" ({file}:{l})")),
            (Some(file), None) => line.push_str(&format!(" ({file})")),
            _ => {}
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// Ordnet einen Fehler der Laufzeit ein. `oom` ist die Fahne der Speichergrenze.
fn classify(e: &wasmtime::Error, oom: bool) -> PluginError {
    if oom {
        return PluginError::OutOfMemory;
    }
    if e.downcast_ref::<Trap>() == Some(&Trap::Interrupt) {
        return PluginError::Timeout;
    }
    PluginError::Trap(kurze_meldung(e))
}

/// Die kurze Meldung eines Absturzes: die Ursachenkette ohne den WebAssembly-Stacktrace (der
/// steht, nur für Entwicklungs-Plug-ins, im [`HostEvent::Trace`](crate::HostEvent::Trace)).
fn kurze_meldung(e: &wasmtime::Error) -> String {
    e.chain()
        .map(|c| c.to_string())
        // Der Stacktrace hängt als eigene Ebene der Kette an (Anfang „error while executing at
        // wasm backtrace:“, mehrzeilig).
        .filter(|t| !t.contains("wasm backtrace:"))
        .collect::<Vec<_>>()
        .join(": ")
}

/// Eine laufende Plug-in-Instanz. Nach einem Ausfall ist sie „tot“: jeder weitere Aufruf gibt
/// `Err(Load(_))` zurück, ohne WebAssembly auszuführen.
pub struct Instance {
    store: Store<State>,
    /// Die Komponente (für die Exporte, deren Ergebnis [`Begrenzt`] gehoben wird).
    inst: wasmtime::component::Instance,
    /// Die Exporte der Welt (1.0).
    plugin: v1::Plugin,
    dead: bool,
    /// Der Stacktrace des letzten Absturzes (leer ohne Trap oder ohne Debug-Angaben).
    last_trace: Vec<TraceFrame>,
    /// Ob `last_trace` gefüllt wird (nur Entwicklungs-Plug-ins). Die teure Symbolisierung
    /// (addr2line-Kontext aus den DWARF-Angaben) macht wasmtime nur auf der Engine
    /// [`Engine::new_dev`]; auf der normalen Engine fehlen Namen, Datei und Zeile.
    trace_dev: bool,
    stdout: Ausgabe,
    stderr: Ausgabe,
    _ticker: Arc<Ticker>,
}

// Eine Instanz entsteht im Hintergrund (Übersetzen und `init`) und wird dann auf den
// Oberflächen-Thread gereicht: sie muss `Send` sein, die Engine zusätzlich `Sync`.
const _: () = {
    const fn send<T: Send>() {}
    const fn send_sync<T: Send + Sync>() {}
    send::<Instance>();
    send_sync::<Engine>();
};

impl Instance {
    /// Das Speicherkonto dieser Instanz (für die Job-Instanzen desselben Plug-ins, die darauf
    /// mitbuchen).
    pub fn konto(&self) -> Arc<Speicherkonto> {
        Arc::clone(&self.store.data().limits.konto)
    }

    /// Schaltet das Aufzeichnen des Stacktraces ein (Entwicklungs-Plug-ins).
    pub fn set_trace(&mut self, on: bool) {
        self.trace_dev = on;
    }

    /// Der Stacktrace des letzten Absturzes dieser Instanz (leer, wenn es keinen gab).
    pub fn last_trace(&self) -> &[TraceFrame] {
        &self.last_trace
    }

    /// Führt einen Aufruf mit Frist aus und ordnet den Ausgang ein.
    fn call<T>(
        &mut self,
        kind: CallKind,
        f: impl FnOnce(&v1::Plugin, &mut Store<State>) -> wasmtime::Result<T>,
    ) -> Result<T, PluginError> {
        if self.dead {
            return Err(PluginError::Load(
                "Das Plug-in ist ausgefallen und wird nicht mehr aufgerufen.".to_string(),
            ));
        }
        self.store.set_epoch_deadline(kind.ticks());
        self.store.data_mut().fristen(kind);
        let result = f(&self.plugin, &mut self.store);
        self.forward_output();
        result.map_err(|e| {
            self.dead = true;
            if self.trace_dev {
                self.last_trace = backtrace_of(&e);
            }
            classify(&e, self.store.data().limits.oom)
        })
    }

    /// Gesamte Zeit, die diese Instanz in Programmdiensten verbracht hat (zählt weder zur Frist noch
    /// zum Zustell-Budget des Hosts).
    pub fn service_time(&self) -> Duration {
        self.store.data().service_time
    }

    /// Gibt gesammelte Ausgabe des Plug-ins zeilenweise an `HostCalls::log` weiter.
    fn forward_output(&mut self) {
        for (buffer, level) in [(&self.stdout, Level::Info), (&self.stderr, Level::Warning)] {
            let bytes = buffer.take();
            if bytes.is_empty() {
                continue;
            }
            for line in String::from_utf8_lossy(&bytes).lines() {
                self.store.data_mut().host.log(level, line);
            }
        }
    }

    /// Startet das Plug-in und holt seine Befehle ab (Frist: Befehl). `info.api_version` wird auf
    /// die Fassung des Vertrags gesetzt ([`planora_plugin_api::API_VERSION`]).
    pub fn init(&mut self, mut info: HostInfo) -> Result<Registration, PluginError> {
        info.api_version = planora_plugin_api::API_VERSION.to_string();
        self.store.data_mut().language = info.language.clone();
        let inst = self.inst;
        self.call(CallKind::Command, |_, s| {
            let f = inst.get_typed_func::<
                (&HostInfo,),
                (Begrenzt<Result<Registration, String>, INIT_BYTES>,),
            >(&mut *s, "init")?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (&info,))
                .map_err(zu_gross(Ergebnis::Anmeldung))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Führt einen Befehl ohne Arbeitsbereich und Ziel aus (Frist: Befehl); wie
    /// [`run_command_in`](Self::run_command_in) mit leerem Kontext.
    pub fn run_command(&mut self, id: &str) -> Result<(), PluginError> {
        let ctx = CommandContext {
            workspace: None,
            target: None,
        };
        self.run_command_in(id, &ctx)
    }

    /// Meldet ein Ereignis eines Dialogs (Frist: Oberfläche).
    pub fn handle_dialog(&mut self, id: &str, ev: DialogEvent) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let (Begrenzt(r),) = inst
                .get_typed_func::<(&str, &DialogEvent), (Begrenzt<Result<(), String>, ERROR_BYTES>,)>(
                    &mut *s,
                    "handle-dialog",
                )?
                .call(&mut *s, (id, &ev))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Liefert das Ergebnis eines Antrags (Recht oder Netzabfrage) ab (Frist: Oberfläche).
    pub fn on_result(&mut self, id: u64, r: RequestResult) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |p, s| p.call_on_result(s, id, &r))
    }

    /// Meldet ein Ereignis des Dokuments (Frist: Oberfläche).
    pub fn on_document(&mut self, e: DocumentEvent) -> Result<(), PluginError> {
        if e == DocumentEvent::StepCancelled {
            // Der lange Schritt ist verworfen: Er ist nicht mehr offen.
            let state = self.store.data_mut();
            state.long_step = false;
            state.step_open = false;
        }
        self.call(CallKind::Ui, |p, s| p.call_on_document(s, e))
    }

    /// Hebt einen Abschnitt mit älterem Schema auf das aktuelle (Frist: Befehl).
    pub fn section_upgrade(
        &mut self,
        old_schema: u32,
        bytes: &[u8],
    ) -> Result<Vec<u8>, PluginError> {
        let inst = self.inst;
        self.call(CallKind::Command, |_, s| {
            let f = inst.get_typed_func::<
                (u32, &[u8]),
                (Begrenzt<Result<Vec<u8>, String>, UPGRADE_BYTES>,),
            >(&mut *s, "section-upgrade")?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (old_schema, bytes))
                .map_err(zu_gross(Ergebnis::Abschnitt))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Holt den Baum des Plug-ins (Frist: Oberfläche; ungeprüft bis auf [`MAX_TREE_BYTES`], ein
    /// größerer Baum ist ein Ausfall).
    pub fn tree(&mut self) -> Result<Vec<TreeNode>, PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let f = inst.get_typed_func::<(), (Begrenzt<Vec<TreeNode>, MAX_TREE_BYTES>,)>(
                &mut *s, "tree",
            )?;
            let (Begrenzt(nodes),) = f.call(&mut *s, ()).map_err(zu_gross(Ergebnis::Baum))?;
            Ok(nodes)
        })
    }

    /// Meldet ein Ereignis eines Baumknotens (Frist: Oberfläche).
    pub fn on_tree(&mut self, node: &str, e: TreeEvent) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |p, s| p.call_on_tree(s, node, &e))
    }

    /// Meldet geänderte Skizzen (Frist: Oberfläche).
    pub fn on_model(&mut self, changed: &[u64]) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |p, s| p.call_on_model(s, changed))
    }

    /// Meldet ein Ereignis der Zeichenfläche eines Arbeitsbereichs (Frist: Oberfläche).
    pub fn on_canvas(&mut self, workspace: &str, e: &CanvasEvent) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let f = inst.get_typed_func::<
                (&str, &CanvasEvent),
                (Begrenzt<Result<(), String>, ERROR_BYTES>,),
            >(&mut *s, "on-canvas")?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (workspace, e))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Holt den Baum eines Arbeitsbereichs (Frist: Oberfläche; ungeprüft bis auf
    /// [`MAX_TREE_BYTES`] wie [`tree`](Self::tree)).
    pub fn workspace_tree(&mut self, workspace: &str) -> Result<Vec<TreeNode>, PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let f = inst.get_typed_func::<(&str,), (Begrenzt<Vec<TreeNode>, MAX_TREE_BYTES>,)>(
                &mut *s,
                "workspace-tree",
            )?;
            let (Begrenzt(nodes),) = f
                .call(&mut *s, (workspace,))
                .map_err(zu_gross(Ergebnis::Baum))?;
            Ok(nodes)
        })
    }

    /// Meldet ein Ereignis eines Knotens im Baum eines Arbeitsbereichs (Frist: Oberfläche).
    pub fn on_workspace_tree(
        &mut self,
        workspace: &str,
        node: &str,
        e: TreeEvent,
    ) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |p, s| {
            p.call_on_workspace_tree(s, workspace, node, &e)
        })
    }

    /// Führt einen Befehl mit Arbeitsbereich und Ziel aus (Frist: Befehl).
    pub fn run_command_in(&mut self, id: &str, ctx: &CommandContext) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Command, |_, s| {
            let f = inst.get_typed_func::<(&str, &CommandContext), (
                Begrenzt<Result<(), String>, ERROR_BYTES>,
            )>(&mut *s, "run-command-in")?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (id, ctx))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Holt das Kontextmenü der Zeichenfläche an `at` für die Treffer `ids` (Frist: Oberfläche).
    pub fn context_menu(
        &mut self,
        workspace: &str,
        at: (f64, f64),
        ids: &[u64],
    ) -> Result<Vec<MenuItem>, PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let f = inst.get_typed_func::<
                (&str, (f64, f64), &[u64]),
                (Begrenzt<Vec<MenuItem>, MAX_MENU_BYTES>,),
            >(&mut *s, "context-menu")?;
            let (Begrenzt(items),) = f
                .call(&mut *s, (workspace, at, ids))
                .map_err(zu_gross(Ergebnis::Menue))?;
            Ok(items)
        })
    }

    /// Holt den Tooltip eines Elements der Zeichenfläche (Frist: Oberfläche). Die Antwort wird vor
    /// dem Kopieren auf [`ERROR_BYTES`] begrenzt; gekürzt wird erst der Host
    /// ([`crate::PluginHost::tooltip`]).
    pub fn tooltip(&mut self, workspace: &str, id: u64) -> Result<Option<String>, PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let f = inst.get_typed_func::<(&str, u64), (Begrenzt<Option<String>, ERROR_BYTES>,)>(
                &mut *s, "tooltip",
            )?;
            let (Begrenzt(text),) = f
                .call(&mut *s, (workspace, id))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(text)
        })
    }

    /// Meldet geänderte Einstellungen (Frist: Oberfläche).
    pub fn on_settings(&mut self, changed: &[String]) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |p, s| p.call_on_settings(s, changed))
    }

    /// Meldet eine geänderte Umgebung (Design, Einheit, Dezimalzeichen, Sprache; Frist:
    /// Oberfläche).
    pub fn on_environment(&mut self, e: &Environment) -> Result<(), PluginError> {
        // Die Sprache gilt ab jetzt auch für `i18n.text`, `ui.status` und `ui.progress`.
        self.store.data_mut().language = e.language.clone();
        self.call(CallKind::Ui, |p, s| p.call_on_environment(s, e))
    }

    /// Fügt Text aus der Zwischenablage in `t` ein (Frist: Oberfläche).
    pub fn on_paste(&mut self, t: &ClipTarget, text: &str) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let f = inst.get_typed_func::<(&ClipTarget, &str), (
                Begrenzt<Result<(), String>, ERROR_BYTES>,
            )>(&mut *s, "on-paste")?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (t, text))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Kopiert aus `t` in die Zwischenablage (Frist: Oberfläche).
    pub fn on_copy(&mut self, t: &ClipTarget) -> Result<(), PluginError> {
        self.zwischenablage(t, "on-copy")
    }

    /// Schneidet aus `t` in die Zwischenablage aus (Frist: Oberfläche).
    pub fn on_cut(&mut self, t: &ClipTarget) -> Result<(), PluginError> {
        self.zwischenablage(t, "on-cut")
    }

    fn zwischenablage(&mut self, t: &ClipTarget, name: &'static str) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |_, s| {
            let f = inst
                .get_typed_func::<(&ClipTarget,), (Begrenzt<Result<(), String>, ERROR_BYTES>,)>(
                    &mut *s, name,
                )?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (t,))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Ruft `run-job` in einer Job-Instanz ([`Engine::instantiate_job`]) ohne Frist; enden kann
    /// der Aufruf nur selbst oder über sein [`JobSignal`] (dann `PluginError::Timeout`). Das
    /// Ergebnis wird vor dem Kopieren auf [`JOB_BYTES`] begrenzt (größer: ein Absturz).
    pub fn run_job(
        &mut self,
        kind: &str,
        input: &[u8],
    ) -> Result<Result<Vec<u8>, String>, PluginError> {
        if self.dead {
            return Err(PluginError::Load(tr!("plugin-not-running")));
        }
        let now = std::time::Instant::now();
        let fern = now
            .checked_add(OHNE_FRIST)
            .unwrap_or(now + MAX_COMMAND_WALL);
        let state = self.store.data_mut();
        state.deadline = fern;
        state.hard_deadline = fern;
        state.call = None;
        state.step_extended = false;
        self.store.set_epoch_deadline(JOB_TICKS);
        let inst = self.inst;
        let s = &mut self.store;
        let result = inst
            .get_typed_func::<(&str, &[u8]), (Begrenzt<Result<Vec<u8>, String>, JOB_BYTES>,)>(
                &mut *s, "run-job",
            )
            .and_then(|f| {
                f.call(&mut *s, (kind, input))
                    .map_err(zu_gross(Ergebnis::Abschnitt))
            })
            .map(|(Begrenzt(r),)| r);
        self.forward_output();
        result.map_err(|e| {
            self.dead = true;
            classify(&e, self.store.data().limits.oom)
        })
    }

    /// Stellt das Ergebnis eines Jobs zu (`on-job`, Frist: Befehl).
    pub fn on_job(&mut self, id: JobId, outcome: &JobOutcome) -> Result<(), PluginError> {
        self.call(CallKind::Command, |p, s| p.call_on_job(s, id, outcome))
    }

    /// Ein Körper des Plug-ins wird bearbeitet (`on-edit-body`, Vertrag 0.6; Frist: Befehl).
    pub fn on_edit_body(&mut self, body: u64, params: &[u8]) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Command, |_, s| {
            let f = inst
                .get_typed_func::<(u64, &[u8]), (Begrenzt<Result<(), String>, ERROR_BYTES>,)>(
                    &mut *s,
                    "on-edit-body",
                )?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (body, params))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Beendet das Plug-in (Frist: Oberfläche). Fehler werden nur protokolliert. Danach ist die
    /// Instanz tot: weitere Aufrufe laufen nicht mehr im beendeten Plug-in.
    pub fn shutdown(&mut self) {
        let r = self.call(CallKind::Ui, |p, s| p.call_on_shutdown(s));
        if let Err(e) = r {
            self.store
                .data_mut()
                .host
                .log(Level::Error, &format!("On shutdown: {e}"));
        }
        self.dead = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_budget_holds_places_and_settings() {
        // Die Anmeldung trägt Plätze und den Einstellungsdialog und bleibt unter der äußersten
        // Schranke für jedes Heben.
        const {
            assert!(
                INIT_BYTES > registration_bytes(size_of::<Command>(), 0, 0) + SETTINGS_DIALOG_BYTES
            )
        };
        const { assert!(INIT_BYTES < raw::HOSTCALL_BYTES) };
    }

    #[test]
    fn settings_dialog_has_its_own_small_budget() {
        // Der Einstellungsdialog hebt nicht die volle Grenze eines Dialogs (16 MiB), sondern
        // höchstens 200 Felder mit Texten an der Grenze (unter 2 MiB).
        const { assert!(SETTINGS_DIALOG_BYTES < 2 << 20) };
        const {
            assert!(
                SETTINGS_DIALOG_BYTES >= MAX_SETTINGS * (MAX_SETTING_VALUE + 2 * MAX_DIALOG_STRING)
            )
        };
        const {
            assert!(
                INIT_BYTES
                    < registration_bytes(size_of::<Command>(), MAX_PLACES, 0)
                        + REST
                        + MAX_DIALOG_BYTES
            )
        };
    }

    #[test]
    fn pfade_im_stacktrace_sind_kurz() {
        assert_eq!(
            kurzer_pfad(r"D:\Entwicklung\zahnrad\src\lib.rs"),
            "zahnrad/src/lib.rs"
        );
        assert_eq!(
            kurzer_pfad("/rustc/abc/library/core/src/panicking.rs"),
            "core/src/panicking.rs"
        );
        assert_eq!(kurzer_pfad("/tmp/x.rs"), "x.rs");
        assert_eq!(
            lesbar("_RNvCs6hIvvYC4x82_11test_faelle12absturz_trap"),
            "test_faelle::absturz_trap"
        );
    }

    #[test]
    fn limiter_sums_memories_and_tables() {
        let mut g = Grenzen::new(Speicherkonto::new(1)); // 1 MiB
        assert!(g.memory_growing(0, 400 << 10, None).unwrap());
        // Ein zweiter Speicher zählt mit.
        assert!(g.memory_growing(0, 400 << 10, None).unwrap());
        // Wachstum eines Speichers zählt nur den Zuwachs.
        assert!(g.memory_growing(400 << 10, 420 << 10, None).unwrap());
        assert!(!g.oom);
        // 220 KiB Tabelle passen nicht mehr (400 + 420 + 220 > 1024 KiB).
        assert!(
            g.table_growing(0, (220usize << 10) / TABLE_ELEMENT_BYTES as usize, None)
                .is_err()
        );
        assert!(g.oom);
    }

    #[test]
    fn limiter_denies_huge_table() {
        let mut g = Grenzen::new(Speicherkonto::new(64));
        assert!(g.table_growing(0, 10_000, None).unwrap());
        assert!(g.table_growing(10_000, 100_000_000, None).is_err());
        assert!(g.oom);
        assert_eq!(
            classify(&format_err!("egal"), g.oom),
            PluginError::OutOfMemory
        );
    }

    /// Die drei Texte des Limiters sind interne Fehler (Protokoll, Stacktrace) und englisch wie
    /// die übrigen Fehler von wasmtime; der Nutzer sieht den übersetzten Text von `OutOfMemory`.
    #[test]
    fn limiter_error_texts_are_english() {
        let mut g = Grenzen::new(Speicherkonto::new(1));
        let e = g.memory_grow_failed(format_err!("x")).unwrap_err();
        assert_eq!(e.to_string(), "plug-in memory limit reached");
        let e = g.table_grow_failed(format_err!("x")).unwrap_err();
        assert_eq!(e.to_string(), "plug-in memory limit reached");
        let e = Grenzen::new(Speicherkonto::new(1)).deny().unwrap_err();
        assert_eq!(e.to_string(), "plug-in memory limit reached");
    }

    #[test]
    fn resource_table_is_capped() {
        let mut t = resource_table();
        assert_eq!(t.max_capacity(), MAX_RESOURCES);
        for _ in 0..MAX_RESOURCES {
            t.push(0u8).unwrap();
        }
        assert!(t.push(0u8).is_err(), "voll: ein Fehler, der zum Trap wird");
    }

    #[test]
    fn two_limiters_share_one_account() {
        let konto = Speicherkonto::new(1); // 1 MiB für beide zusammen
        let mut a = Grenzen::new(Arc::clone(&konto));
        let mut b = Grenzen::new(Arc::clone(&konto));
        assert!(a.memory_growing(0, 600 << 10, None).unwrap());
        // Die Summe ginge über die Grenze: der zweite wird abgewiesen, nichts gebucht.
        assert!(b.memory_growing(0, 600 << 10, None).is_err());
        assert!(b.oom && !a.oom);
        assert_eq!(konto.belegt(), 600 << 10);
        assert!(b.memory_growing(0, 424 << 10, None).unwrap());
        assert_eq!(konto.belegt(), 1 << 20);
        drop(a);
        assert_eq!(konto.belegt(), 424 << 10);
        drop(b);
        assert_eq!(konto.belegt(), 0);
    }

    #[test]
    fn failed_grow_gives_booking_back() {
        let konto = Speicherkonto::new(4);
        let mut g = Grenzen::new(Arc::clone(&konto));
        assert!(g.memory_growing(0, 1 << 20, None).unwrap());
        assert!(g.memory_growing(1 << 20, 3 << 20, None).unwrap());
        assert!(g.memory_grow_failed(format_err!("mmap")).is_err());
        assert_eq!((konto.belegt(), g.memory_bytes), (1 << 20, 1 << 20));
        assert!(g.table_growing(0, 1000, None).unwrap());
        assert!(g.table_grow_failed(format_err!("voll")).is_err());
        assert_eq!((konto.belegt(), g.table_bytes), (1 << 20, 0));
        // Abgewiesen und danach gescheitert: das frühere, gelungene Wachstum bleibt gebucht.
        assert!(g.memory_growing(1 << 20, 2 << 20, None).unwrap());
        assert!(g.memory_growing(2 << 20, 64 << 20, None).is_err());
        assert!(g.memory_grow_failed(format_err!("mmap")).is_err());
        assert_eq!((konto.belegt(), g.memory_bytes), (2 << 20, 2 << 20));
        drop(g);
        assert_eq!(konto.belegt(), 0);
    }

    #[test]
    fn limiter_caps_counts() {
        let g = Grenzen::new(Speicherkonto::new(64));
        assert_eq!((g.instances(), g.memories(), g.tables()), (32, 8, 8));
    }

    /// Die WASI-Schnittstellen aus den WIT-Dateien von wasmtime-wasi (`interface` je `package`),
    /// mit der Version des Pakets.
    fn wasi_aus_wit() -> Vec<(String, String)> {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let meta = std::process::Command::new(cargo)
            .args(["metadata", "--format-version", "1", "--manifest-path"])
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .output()
            .unwrap();
        assert!(meta.status.success());
        let meta: serde_json::Value = serde_json::from_slice(&meta.stdout).unwrap();
        let wasi = meta["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "wasmtime-wasi")
            .unwrap();
        let dir = std::path::Path::new(wasi["manifest_path"].as_str().unwrap())
            .parent()
            .unwrap()
            .join("src/p2/wit/deps");
        let mut out = Vec::new();
        for e in std::fs::read_dir(&dir).unwrap() {
            let text = std::fs::read_to_string(e.unwrap().path()).unwrap();
            let mut paket = None;
            for zeile in text.lines() {
                if let Some(p) = zeile.strip_prefix("package ") {
                    paket = Some(p.trim_end_matches(';').trim().to_string());
                } else if let Some(i) = zeile.strip_prefix("interface ") {
                    let p = paket.as_deref().unwrap();
                    let (name, version) = p.split_once('@').unwrap();
                    let i = i.trim_end_matches('{').trim();
                    out.push((format!("{name}/{i}"), version.to_string()));
                }
            }
        }
        out.sort();
        out
    }

    /// Der Linker des Hosts bietet genau die WASI-Schnittstellen an, die
    /// `planora_plugin_package::WASI_INTERFACES` nennt (und die `cargo planora check` erlaubt):
    /// jede aus der Liste, keine andere aus den WIT-Dateien von wasmtime-wasi.
    #[test]
    fn wasi_liste_gleich_dem_linker() {
        let engine = Engine::new().unwrap();
        let linker = engine.linker().unwrap();
        // Kennt der Linker den Namen schon, scheitert ein zweites Anlegen (ohne Überschreiben).
        let bietet = |name: &str| {
            let mut l = linker.clone();
            l.allow_shadowing(false);
            l.root().func_wrap(name, |_, (): ()| Ok(())).is_err()
        };
        let aus_wit = wasi_aus_wit();
        assert!(aus_wit.len() > 20, "{aus_wit:?}");
        let version = aus_wit[0].1.clone();
        let mut kandidaten: Vec<String> = aus_wit.iter().map(|(n, _)| n.clone()).collect();
        kandidaten.extend(
            planora_plugin_package::WASI_INTERFACES
                .iter()
                .map(|s| s.to_string()),
        );
        kandidaten.sort();
        kandidaten.dedup();
        for name in &kandidaten {
            let voll = format!("{name}@{version}");
            assert_eq!(
                bietet(&voll),
                planora_plugin_package::WASI_INTERFACES.contains(&name.as_str()),
                "{voll}"
            );
            assert_eq!(
                planora_plugin_package::wasi_import_ok(&voll),
                bietet(&voll),
                "{voll}"
            );
        }
        assert!(!bietet("wasi:http/types@0.2.0"));
        assert!(!bietet(&format!("wasi:cli/run@{version}")));
    }

    /// Die Importe des Vertrags aus der WIT-Datei: Schnittstelle → Funktionen (Namen ohne `%`).
    fn vertrag_importe() -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>> {
        let mut resolve = wit_parser::Resolve::default();
        let paket = resolve
            .push_str("plugin.wit", planora_plugin_api::WIT)
            .unwrap();
        let welt = resolve.select_world(&[paket], Some("plugin")).unwrap();
        let mut out = std::collections::BTreeMap::new();
        for item in resolve.worlds[welt].imports.values() {
            if let wit_parser::WorldItem::Interface { id, .. } = item {
                let i = &resolve.interfaces[*id];
                if !i.functions.is_empty() {
                    out.insert(
                        i.name.clone().unwrap(),
                        i.functions.keys().cloned().collect(),
                    );
                }
            }
        }
        out
    }

    /// Die Funktionen, die dieser Quelltext (ohne Tests) selbst in Instanzen des Vertrags
    /// anlegt (`func_wrap("…")` nach `instance(&name("…"))` bzw. `planora:plugin/…@`): die rohen
    /// Fassungen aus `roh_binden*`.
    fn rohe_bindungen() -> Vec<(String, String)> {
        let quelle = include_str!("runtime.rs");
        let quelle = &quelle[..quelle.find("#[cfg(test)]").unwrap()];
        let wort = |rest: &str| -> String {
            rest.chars()
                .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
                .collect()
        };
        let mut marken: Vec<(usize, Option<String>, Option<String>)> = Vec::new();
        for anfang in ["instance(&name(\"", "instance(&format!(\"planora:plugin/"] {
            for (i, _) in quelle.match_indices(anfang) {
                marken.push((i, Some(wort(&quelle[i + anfang.len()..])), None));
            }
        }
        for (i, _) in quelle.match_indices("func_wrap(") {
            let rest = quelle[i + "func_wrap(".len()..].trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                marken.push((i, None, Some(wort(rest))));
            }
        }
        marken.sort_by_key(|m| m.0);
        let mut instanz: Option<String> = None;
        let mut out = Vec::new();
        for (_, i, f) in marken {
            if let Some(i) = i {
                instanz = Some(i);
            } else if let (Some(i), Some(f)) = (&instanz, f) {
                out.push((i.clone(), f));
            }
        }
        out
    }

    /// Jede Funktion, die der Vertrag importiert, steht im Linker des Hosts (`add_to_linker` und
    /// die rohen Fassungen), und die rohen Fassungen legen keine an, die der Vertrag nicht kennt
    /// (Etappe 7, Task 18; sonst bliebe ein Tippfehler in `func_wrap` unbemerkt und die
    /// geprüfte Fassung wirkungslos).
    #[test]
    fn vertrag_importe_gleich_dem_linker() {
        let wit = vertrag_importe();
        assert_eq!(wit.len(), 16, "{wit:?}");
        // 75 Funktionen aus 1.0, dazu `bodies.insert-compound` und `replace-compound` (1.1).
        assert_eq!(wit.values().map(|f| f.len()).sum::<usize>(), 77);
        let engine = Engine::new().unwrap();
        let linker = engine.linker().unwrap();
        // Kennt der Linker die Funktion schon, scheitert ein zweites Anlegen (ohne Überschreiben).
        let bietet = |schnittstelle: &str, f: &str| {
            let mut l = linker.clone();
            l.allow_shadowing(false);
            let mut i = l
                .instance(&format!("planora:plugin/{schnittstelle}@{VERTRAG}"))
                .unwrap();
            i.func_wrap(f, |_, (): ()| Ok(())).is_err()
        };
        for (schnittstelle, funktionen) in &wit {
            for f in funktionen {
                assert!(
                    bietet(schnittstelle, f),
                    "{schnittstelle}.{f} fehlt im Linker"
                );
            }
            // Gegenprobe: ein Name, den es nicht gibt.
            assert!(!bietet(schnittstelle, "gibt-es-nicht"), "{schnittstelle}");
        }
        assert!(!bietet("gibt-es-nicht", "write"));
        let roh = rohe_bindungen();
        assert!(roh.len() > 30, "{roh:?}");
        for (schnittstelle, f) in &roh {
            assert!(
                wit.get(schnittstelle).is_some_and(|w| w.contains(f)),
                "roh gebunden, aber nicht im Vertrag: {schnittstelle}.{f}"
            );
        }
        // Die Fassungen, die das Kommentar von `roh_binden` nennt, sind wirklich roh.
        for (s, f) in [
            ("log", "write"),
            ("ui", "close-dialog"),
            ("canvas", "want-hover"),
            ("folder", "list"),
            ("bodies", "replace"),
        ] {
            assert!(
                roh.iter().any(|(a, b)| a == s && b == f),
                "{s}.{f} nicht roh: {roh:?}"
            );
        }
    }

    /// Eine Komponente, die nur das Kernmodul aus `abschnitte` enthält (Kopf und Abschnitte von
    /// Hand: Kennung, Länge als ein Byte, Inhalt).
    fn probe(abschnitte: &[(u8, &[u8])]) -> Vec<u8> {
        let mut modul = b"\0asm\x01\0\0\0".to_vec();
        for (id, inhalt) in abschnitte {
            modul.push(*id);
            modul.push(u8::try_from(inhalt.len()).unwrap());
            modul.extend_from_slice(inhalt);
        }
        let mut komponente = b"\0asm\x0d\0\x01\0".to_vec();
        komponente.push(1); // Abschnitt „Kernmodul“
        komponente.push(u8::try_from(modul.len()).unwrap());
        komponente.extend(modul);
        komponente
    }

    /// `HOST_FEATURES` (Paket, von `cargo planora check` benutzt) nimmt genau die Probe-Module,
    /// die `Component::new` der Engine des Hosts nimmt: Threads, GC und Exceptions nicht,
    /// Memory64, Tail-Call und mehrere Speicher schon (Etappe 7, Task 18). Jede Probe ist mit
    /// allen Erweiterungen gültig, sonst bewiese die Gleichheit nichts.
    #[test]
    fn host_features_gleich_wasmtime() {
        use planora_plugin_package::features::{HOST_FEATURES, WasmFeatures, validate};
        let typ: &[u8] = &[1, 0x60, 0, 0]; // eine Funktion () -> ()
        let proben: Vec<(&str, Vec<u8>, bool)> = vec![
            ("leer", probe(&[]), true),
            ("threads", probe(&[(5, &[1, 0x03, 1, 1])]), false),
            ("memory64", probe(&[(5, &[1, 0x04, 1])]), true),
            ("multi-memory", probe(&[(5, &[2, 0, 1, 0, 1])]), true),
            ("gc", probe(&[(1, &[1, 0x5f, 0])]), false),
            ("exceptions", probe(&[(1, typ), (13, &[1, 0, 0])]), false),
            (
                "tail-call",
                probe(&[(1, typ), (3, &[1, 0]), (10, &[1, 4, 0, 0x12, 0, 0x0b])]),
                true,
            ),
        ];
        let engine = Engine::new().unwrap();
        for (name, bytes, erwartet) in &proben {
            assert_eq!(
                validate(bytes, WasmFeatures::all()),
                Ok(()),
                "{name}: Probe kaputt"
            );
            let wasmtime = Component::new(&engine.inner, bytes);
            let paket = validate(bytes, HOST_FEATURES);
            assert_eq!(
                wasmtime.is_ok(),
                paket.is_ok(),
                "{name}: wasmtime {:?}, HOST_FEATURES {paket:?}",
                wasmtime.err().map(|e| format!("{e:#}"))
            );
            assert_eq!(paket.is_ok(), *erwartet, "{name}: {paket:?}");
        }
    }

    #[test]
    fn section_upgrade_message_names_64_mib() {
        // Gehoben wird bis `UPGRADE_BYTES` (64 MiB + 1 MiB Rest), genannt wird die Grenze des
        // Vertrags: 64 MiB (nicht 65).
        assert_eq!(UPGRADE_BYTES >> 20, 65);
        let erwartet = tr!("plugin-result-too-large", max = "64");
        assert_eq!(zu_gross_text(Ergebnis::Abschnitt, UPGRADE_BYTES), erwartet);
        assert_eq!(zu_gross_text(Ergebnis::Abschnitt, JOB_BYTES), erwartet);
        assert!(erwartet.contains("64 MiB"), "{erwartet}");
        // Die anderen Ergebnisse nennen weiter die Grenze, bis zu der gehoben wird.
        assert_eq!(
            zu_gross_text(Ergebnis::Baum, MAX_TREE_BYTES),
            tr!("plugin-tree-too-large-bytes", max = "16")
        );
    }

    #[test]
    fn api_mismatch_names_the_range() {
        // Ein einzelner Wert, solange der Minor 0 ist ...
        let eins = api_mismatch_text("p", "0.6", "1.0", "1.0");
        assert!(eins.contains("lädt 1.0."), "{eins}");
        assert!(!eins.contains(" bis "), "{eins}");
        // ... und ein Bereich ab 1.1: aus den beiden Grenzen, nicht aus einer festen Zahl.
        let bereich = api_mismatch_text("p", "2.0", "1.0", "1.3");
        assert!(bereich.contains("lädt 1.0 bis 1.3."), "{bereich}");
        // Die Grenzen im Betrieb sind die der Konstanten.
        let von = format!("{}.0", planora_plugin_package::API_MAJOR);
        let heute = api_mismatch_text("p", "0.6", &von, planora_plugin_api::API_VERSION);
        let bis = planora_plugin_api::API_VERSION;
        if von == bis {
            assert!(heute.contains(&format!("lädt {bis}.")), "{heute}");
        } else {
            assert!(heute.contains(&format!("lädt {von} bis {bis}.")), "{heute}");
        }
        assert!(planora_plugin_package::api_supported(&von));
        assert!(planora_plugin_package::api_supported(bis));
    }

    /// Ein Programm, das jeden Dokumentschritt annimmt (für die Fristtests am Zustand).
    struct SchrittHost;

    impl HostCalls for SchrittHost {
        fn log(&mut self, _level: Level, _text: &str) {}
        fn message(&mut self, _level: Level, _text: &str) {}
        fn open_dialog(&mut self, _d: Dialog) -> Result<(), String> {
            Ok(())
        }
        fn close_dialog(&mut self, _id: &str) {}
        fn request_right(&mut self, _r: Right) -> u64 {
            0
        }
        fn right_granted(&self, _r: Right) -> bool {
            false
        }
        fn net_get(&mut self, _url: &str) -> Result<u64, String> {
            Err(unavailable())
        }
        fn document_begin(
            &mut self,
            _label_key: &str,
            _label: Option<String>,
            _long: bool,
        ) -> Result<(), String> {
            Ok(())
        }
        fn document_set(&mut self, _s: Section) -> Result<(), String> {
            Ok(())
        }
        fn document_commit(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    /// Der Zustand einer Instanz ohne Plug-in, mit den Fristen eines Aufrufs der Art `kind`, der
    /// vor `vor` begonnen hat.
    fn zustand(kind: CallKind, vor: Duration) -> State {
        let mut s = State {
            host: Box::new(SchrittHost),
            wasi: WasiCtxBuilder::new().build(),
            table: resource_table(),
            limits: Grenzen::new(Speicherkonto::new(1)),
            start: std::time::Instant::now(),
            deadline: std::time::Instant::now(),
            hard_deadline: std::time::Instant::now(),
            call: None,
            step_extended: false,
            step_open: false,
            long_step: false,
            service_time: Duration::ZERO,
            texts: PluginTexts::new(&BTreeMap::new()),
            language: "en".to_string(),
            job: None,
        };
        s.fristen(kind);
        let zurueck = |t: std::time::Instant| t.checked_sub(vor).unwrap();
        s.deadline = zurueck(s.deadline);
        s.hard_deadline = zurueck(s.hard_deadline);
        s.call = s.call.map(|(t, k)| (zurueck(t), k));
        s
    }

    fn abschnitt() -> Section {
        Section {
            schema: 1,
            bytes: Vec::new(),
        }
    }

    fn aufrufbeginn(s: &State) -> std::time::Instant {
        s.call.unwrap().0
    }

    /// Gesamtreview C1: `document.begin` und `commit` verlängern die Frist nicht. Eine Schleife
    /// daraus in einem Aufruf der Oberfläche endet an dessen 2 s (früher schob jedes `begin` die
    /// harte Frist 30 s ab „jetzt“ weiter, ohne Ende).
    #[test]
    fn begin_commit_schleife_verlaengert_nicht() {
        let mut s = zustand(CallKind::Ui, Duration::from_millis(1900));
        // Geprüft wird die Wanduhr: Das Takt-Budget soll hier nicht vorher greifen.
        s.deadline = s.hard_deadline;
        let grenze = aufrufbeginn(&s) + CallKind::Ui.max_wall();
        let ende = std::time::Instant::now() + Duration::from_secs(5);
        let mut runden = 0;
        while !matches!(frist(&s), UpdateDeadline::Interrupt) {
            assert!(std::time::Instant::now() < ende, "die Schleife endet nicht");
            document::Host::begin(&mut s, "x".into(), Vec::new()).unwrap();
            document::Host::set(&mut s, abschnitt()).unwrap();
            document::Host::commit(&mut s).unwrap();
            assert!(s.hard_deadline <= grenze);
            runden += 1;
        }
        assert!(runden > 0);
        assert!(std::time::Instant::now() >= grenze - Duration::from_millis(50));
    }

    /// Gesamtreview C1: Eine Schleife aus `begin`, Verbund-Bau und `commit` bekommt die Frist
    /// eines Befehls, aber nur bis zur festen Grenze Aufrufbeginn plus 30 s; dort endet sie.
    #[test]
    fn verbund_schleife_endet_an_der_festen_grenze() {
        let vor = CallKind::Command.max_wall() - Duration::from_millis(300);
        let mut s = zustand(CallKind::Ui, vor);
        let grenze = aufrufbeginn(&s) + CallKind::Command.max_wall();
        // Ein früherer Bau im Aufruf hat die Frist schon verlängert (sonst wäre der Aufruf nach
        // 2 s zu Ende gewesen).
        document::Host::begin(&mut s, "x".into(), Vec::new()).unwrap();
        s.compound_deadline();
        document::Host::commit(&mut s).unwrap();
        let ende = std::time::Instant::now() + Duration::from_secs(5);
        let mut runden = 0;
        while !matches!(frist(&s), UpdateDeadline::Interrupt) {
            assert!(std::time::Instant::now() < ende, "die Schleife endet nicht");
            document::Host::begin(&mut s, "x".into(), Vec::new()).unwrap();
            s.compound_deadline();
            assert_eq!(s.hard_deadline, grenze);
            document::Host::commit(&mut s).unwrap();
            assert!(s.hard_deadline <= grenze);
            assert!(s.deadline <= s.hard_deadline);
            runden += 1;
        }
        assert!(runden > 0);
        assert!(std::time::Instant::now() >= grenze - Duration::from_millis(50));
    }

    /// Gesamtreview C1: Nach `commit` oder `rollback` eines Schritts mit Verbund-Bau gelten wieder
    /// die Fristen der Aufrufart, gezählt ab dem Ende des Schritts.
    #[test]
    fn nach_dem_schritt_gelten_die_kurzen_fristen() {
        for commit in [true, false] {
            let mut s = zustand(CallKind::Ui, Duration::ZERO);
            document::Host::begin(&mut s, "x".into(), Vec::new()).unwrap();
            s.compound_deadline();
            let start = aufrufbeginn(&s);
            assert_eq!(s.hard_deadline, start + CallKind::Command.max_wall());
            assert!(s.deadline >= start + TICK * CallKind::Command.ticks() as u32);
            let vorher = std::time::Instant::now();
            if commit {
                document::Host::commit(&mut s).unwrap();
            } else {
                document::Host::rollback(&mut s);
            }
            let nachher = std::time::Instant::now();
            assert!(s.hard_deadline >= vorher + CallKind::Ui.max_wall());
            assert!(s.hard_deadline <= nachher + CallKind::Ui.max_wall());
            assert!(s.deadline <= nachher + TICK * CallKind::Ui.ticks() as u32);
            assert!(!s.step_open && !s.step_extended);
        }
    }

    /// Gesamtreview C1: Ohne offenen Schritt, mit gewöhnlichem `set` in einem langen Schritt und
    /// in einem Job verlängert nichts die Frist.
    #[test]
    fn nur_ein_verbund_im_offenen_schritt_verlaengert() {
        // Kein Schritt offen: Der Bau scheitert ohnehin, die Frist bleibt.
        let mut s = zustand(CallKind::Ui, Duration::ZERO);
        let harte = s.hard_deadline;
        s.compound_deadline();
        assert_eq!(s.hard_deadline, harte);
        // Ein langer Schritt aus einem früheren Aufruf: `set` im Werkzeug-Ereignis bekommt die
        // 2 s der Oberfläche, erst ein Verbund-Bau die eines Befehls.
        document::Host::begin_long(&mut s, "x".into(), Vec::new()).unwrap();
        s.fristen(CallKind::Ui);
        assert!(s.step_open);
        let harte = s.hard_deadline;
        document::Host::set(&mut s, abschnitt()).unwrap();
        assert_eq!(s.hard_deadline, harte);
        s.compound_deadline();
        assert_eq!(
            s.hard_deadline,
            aufrufbeginn(&s) + CallKind::Command.max_wall()
        );
        // Ein gewöhnlicher Schritt endet mit dem Aufruf.
        let mut s = zustand(CallKind::Ui, Duration::ZERO);
        document::Host::begin(&mut s, "x".into(), Vec::new()).unwrap();
        s.fristen(CallKind::Ui);
        assert!(!s.step_open);
        // Ein Job hat keine Frist; ein Verbund-Bau kürzt sie nicht.
        let mut s = zustand(CallKind::Ui, Duration::ZERO);
        s.call = None;
        s.step_open = true;
        let fern = std::time::Instant::now() + Duration::from_secs(3600);
        s.deadline = fern;
        s.hard_deadline = fern;
        s.compound_deadline();
        document::Host::commit(&mut s).unwrap();
        assert_eq!((s.deadline, s.hard_deadline), (fern, fern));
    }
}
