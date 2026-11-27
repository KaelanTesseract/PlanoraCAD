//! Die Laufzeit der Plug-ins: lädt eine WebAssembly-Komponente, führt ihre Aufrufe aus und hält sie in
//! Grenzen.
//!
//! Drei Fassungen des Vertrags: 0.4 (`wit-0.4/plugin.wit`), 0.3 (`wit-0.3/plugin.wit`) und 0.2
//! (`wit/plugin.wit`). Die öffentlichen Typen sind die 0.4-Typen; eine 0.3-Instanz wird über
//! `compat_0_3` angeschlossen, eine 0.2-Instanz über `compat` und dann `compat_0_3`, und beide
//! rufen dieselben Programmdienste.
//!
//! Abschottung: Das Plug-in sieht nur die Schnittstellen aus `plugin.wit` und ein leeres WASI (keine
//! Ordner, keine Umgebungsvariablen, kein Netz und keine Sockets, Wanduhr fest auf 0, Monotonuhr auf
//! 1 ms gerundet; höchstens [`MAX_RESOURCES`] Ressourcen).
//! Jeder Aufruf hat eine Frist (Epochen-Unterbrechung im 10-ms-Takt), der Arbeitsspeicher ist begrenzt.
//! Werte aus dem Plug-in werden vor dem Kopieren begrenzt (`raw`): die Aufrufe mit Listen und Texten
//! heben roh, die Ergebnisse der Exporte über [`Begrenzt`].
//! Nach einem Ausfall (Absturz, Frist, Speichergrenze) wird die Instanz nicht mehr ausgeführt.

use crate::bindings::v0_2::planora::plugin as p2;
use crate::bindings::v0_3::planora::plugin as p3;
use crate::bindings::v0_4::planora::plugin::{
    canvas, clipboard, document, files, folder, i18n, log, model, net, rights, settings, types, ui,
};
use crate::bindings::{v0_2, v0_3, v0_4};
use crate::canvas::{CanvasCall, MAX_LAYERS};
use crate::compat::liste;
use crate::manifest::Manifest;
use crate::raw::{
    self, Begrenzt, Budget, MAX_DIALOG_BYTES, RawDialog, RawFieldKind, RawFieldKind02, RawFilter,
    RawKind, RawLayer, RawSection,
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::io::AsyncWrite;
/// Eine übersetzte Plug-in-Komponente (aus `places::load_component`).
pub use wasmtime::component::Component;
use wasmtime::component::Resource;
use wasmtime::component::{HasSelf, Linker, ResourceTable, WasmList, WasmStr};
use wasmtime::{
    AsContext, ResourceLimiter, Store, StoreContextMut, Trap, UpdateDeadline, format_err,
};
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::clocks::{HostMonotonicClock, HostWallClock};
use wasmtime_wasi::p2::{DynPollable, OutputStream, Pollable, StreamError, subscribe};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

pub use crate::bindings::v0_4::planora::plugin::types::{
    CanvasEvent, ClipTarget, ColorRole, Column, Command, CommandContext, Dialog, DialogEvent,
    DocumentEvent, Environment, Field, FieldKind, FieldValue, FileFilter, FileMode, HostInfo,
    HttpResponse, KeyEvent, LayerColor, LayerInfo, LengthUnit, Level, MenuItem, MenuKind,
    Modifiers, MouseButton, NumberField, OptionItem, PickKind, Picked, Placement, Pointer, Profile,
    Registration, RequestResult, Right, Row, Section, Segment, SketchInfo, SnapKind, Status,
    StatusButton, StatusLevel, Theme, ToolEnd, ToolbarGroup, TreeEvent, TreeNode, Unit, ViewInfo,
    Workspace,
};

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
/// So viel hebt das Programm höchstens aus dem Ergebnis von `init` eines 0.4-Plug-ins (die größte
/// gültige Anmeldung mit [`MAX_PLACES`] Plätzen je Befehl und einem Einstellungsdialog bis
/// [`SETTINGS_DIALOG_BYTES`], plus [`REST`]; die einzelnen Grenzen prüft danach
/// `check_registration`).
const INIT_BYTES: usize =
    registration_bytes(size_of::<Command>(), MAX_PLACES, SETTINGS_DIALOG_BYTES) + REST;
/// Dasselbe für 0.2- und 0.3-Plug-ins: ohne Plätze und Einstellungen, also wie bisher (die Grenze
/// der älteren Fassungen wächst nicht mit 0.4).
const INIT_BYTES_0_3: usize = registration_bytes(size_of::<p3::types::Command>(), 0, 0) + REST;
/// So viel hebt das Programm höchstens aus `context-menu`: die größte gültige Antwort
/// ([`MAX_MENU_ITEMS`] Einträge mit Texten an der Grenze) plus [`REST`]; die Einzelheiten prüft
/// danach `check_menu`.
const MAX_MENU_BYTES: usize = MAX_MENU_ITEMS * (size_of::<MenuItem>() + MAX_COMMAND_STRING) + REST;
/// So viel hebt das Programm höchstens aus `section-upgrade` (ein größeres Ergebnis bis hierhin
/// kommt als Fehlertext zurück, darüber ist es ein Ausfall).
const UPGRADE_BYTES: usize = MAX_BYTES + REST;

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

/// Die Fassung des Vertrags, mit der eine Instanz gebunden ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiVersion {
    /// `planora:plugin@0.2.0`.
    V0_2,
    /// `planora:plugin@0.3.0`.
    V0_3,
    /// `planora:plugin@0.4.0`.
    V0_4,
}

impl ApiVersion {
    /// Die Fassung zu einem `api`-Eintrag des Manifests (`None`: nicht unterstützt).
    fn parse(api: &str) -> Option<ApiVersion> {
        match api {
            "0.2" => Some(ApiVersion::V0_2),
            "0.3" => Some(ApiVersion::V0_3),
            "0.4" => Some(ApiVersion::V0_4),
            _ => None,
        }
    }

    /// Die Fassung als Text, wie im Manifest (`"0.2"`, `"0.3"`, `"0.4"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ApiVersion::V0_2 => "0.2",
            ApiVersion::V0_3 => "0.3",
            ApiVersion::V0_4 => "0.4",
        }
    }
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

    // Vertrag 0.2. Ohne Umsetzung antworten die synchronen Aufrufe mit einem Fehler, und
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
    /// `document.begin`; `text` ist die Übersetzung von `label_key` in der Sprache des Plug-ins
    /// (`None`, wenn seine Sprachdateien den Schlüssel nicht kennen).
    fn document_begin(&mut self, _label_key: &str, _text: Option<String>) -> Result<(), String> {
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
    /// `model.sketches`.
    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>, String> {
        Err(unavailable())
    }
    /// `model.profiles`.
    fn model_profiles(&mut self, _sketch: u64) -> Result<Vec<Profile>, String> {
        Err(unavailable())
    }

    // Vertrag 0.3.

    /// Ein Aufruf an die Zeichenfläche, Bytes schon gelesen (`canvas.*`).
    fn canvas(&mut self, _call: CanvasCall) -> Result<(), String> {
        Err(unavailable())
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

/// Die Wanduhr des Plug-ins steht fest auf 0 (1970), damit es keine Uhrzeit erfährt.
struct FesteWanduhr;

impl HostWallClock for FesteWanduhr {
    fn resolution(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn now(&self) -> Duration {
        Duration::ZERO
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
const TABLE_ELEMENT_BYTES: usize = 16;
/// Höchstzahl der Kern-Instanzen, Speicher und Tabellen eines Plug-ins (eine Rust-Komponente braucht
/// wenige; viel mehr deutet auf ein präpariertes Paket hin).
const MAX_INSTANCES: usize = 32;
const MAX_MEMORIES: usize = 8;
const MAX_TABLES: usize = 8;

/// Die Ressourcengrenze eines Plug-ins: der Arbeitsspeicher gilt für das ganze Plug-in, also für alle
/// linearen Speicher zusammen plus die Tabellen (je Element [`TABLE_ELEMENT_BYTES`] Bytes). Wird ein
/// Wachstum verweigert, merkt sich `oom` das, und der Aufruf bricht mit einem Trap ab.
struct Grenzen {
    limit: usize,
    memory_bytes: usize,
    table_bytes: usize,
    oom: bool,
}

impl Grenzen {
    fn new(memory_mb: u32) -> Grenzen {
        Grenzen {
            limit: (memory_mb as usize) << 20,
            memory_bytes: 0,
            table_bytes: 0,
            oom: false,
        }
    }

    fn deny(&mut self) -> wasmtime::Result<bool> {
        self.oom = true;
        Err(format_err!("Arbeitsspeichergrenze des Plug-ins erreicht"))
    }
}

impl ResourceLimiter for Grenzen {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let neu = self
            .memory_bytes
            .saturating_sub(current)
            .saturating_add(desired);
        if neu.saturating_add(self.table_bytes) > self.limit {
            return self.deny();
        }
        self.memory_bytes = neu;
        Ok(true)
    }

    fn memory_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.oom = true;
        Err(format_err!("Arbeitsspeichergrenze des Plug-ins erreicht"))
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let alt = current.saturating_mul(TABLE_ELEMENT_BYTES);
        let neu = self
            .table_bytes
            .saturating_sub(alt)
            .saturating_add(desired.saturating_mul(TABLE_ELEMENT_BYTES));
        if neu.saturating_add(self.memory_bytes) > self.limit {
            return self.deny();
        }
        self.table_bytes = neu;
        Ok(true)
    }

    fn table_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.oom = true;
        Err(format_err!("Arbeitsspeichergrenze des Plug-ins erreicht"))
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
struct Warten(std::time::Instant);

#[async_trait::async_trait]
impl Pollable for Warten {
    async fn ready(&mut self) {
        tokio::time::sleep_until(tokio::time::Instant::from_std(self.0)).await;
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
    let r = state.table.push(Warten(now + wait))?;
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

/// Rückruf, wenn die Epochen-Frist abläuft: Steht die Frist (`State::deadline`, um die Zeit in
/// Programmdiensten verlängert) noch aus, läuft das Plug-in um die restlichen Takte weiter, sonst
/// bricht der Aufruf mit `Trap::Interrupt` ab.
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
    /// Die feste Obergrenze des laufenden Aufrufs (Beginn plus [`CallKind::max_wall`]).
    hard_deadline: std::time::Instant,
    /// Gesamte Zeit in Programmdiensten seit dem Start der Instanz (für das Zustell-Budget).
    service_time: Duration,
    texts: PluginTexts,
    language: String,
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
        let t = std::time::Instant::now();
        let r = f(&mut *self.host);
        let dauer = t.elapsed();
        self.service_time += dauer;
        self.deadline = (self.deadline + dauer).min(self.hard_deadline);
        r
    }

    /// Setzt die Fristen für einen neuen Aufruf der Art `kind`.
    fn fristen(&mut self, kind: CallKind) {
        let now = std::time::Instant::now();
        self.deadline = now + TICK * kind.ticks() as u32;
        self.hard_deadline = now + kind.max_wall();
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
// (`roh_binden_0_4`), die den Schlüssel vor dem Kopieren begrenzt.
impl settings::Host for State {
    fn get(&mut self, key: String) -> Option<String> {
        self.dienst(|h| h.settings_get(&key))
    }
}

// Zwischenablage (0.4): nur schreiben. Gebunden ist die rohe Fassung (`roh_binden_0_4`), die den
// Text vor dem Kopieren auf [`MAX_CLIPBOARD`] prüft.
impl clipboard::Host for State {
    fn write_text(&mut self, text: String) -> Result<(), String> {
        self.dienst(|h| h.clipboard_write(&text))
    }
}

impl document::Host for State {
    fn get(&mut self) -> Option<Section> {
        self.dienst(|h| h.document_get())
    }

    fn begin(&mut self, label_key: String) -> Result<(), String> {
        // Der Text des Schritts wird jetzt übersetzt, solange das Plug-in läuft.
        let text = if label_key.is_empty() {
            None
        } else {
            self.texts.lookup(&self.language, &label_key, &[])
        };
        self.dienst(|h| h.document_begin(&label_key, text))
    }

    fn set(&mut self, s: Section) -> Result<(), String> {
        self.dienst(|h| h.document_set(s))
    }

    fn remove(&mut self) -> Result<(), String> {
        self.dienst(|h| h.document_remove())
    }

    fn commit(&mut self) -> Result<(), String> {
        self.dienst(|h| h.document_commit())
    }

    fn rollback(&mut self) {
        self.dienst(|h| h.document_rollback());
    }
}

impl files::Host for State {
    fn read(&mut self, h: u64) -> Result<Vec<u8>, String> {
        self.dienst(|host| host.files_read(h))
    }

    fn write(&mut self, h: u64, bytes: Vec<u8>) -> Result<(), String> {
        self.dienst(|host| host.files_write(h, &bytes))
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
}

impl model::Host for State {
    fn sketches(&mut self) -> Result<Vec<SketchInfo>, String> {
        self.dienst(|h| h.model_sketches())
    }

    fn profiles(&mut self, sketch: u64) -> Result<Vec<Profile>, String> {
        self.dienst(|h| h.model_profiles(sketch))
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

// Zeichenfläche (ab 0.3). Diese Fassungen mit fertig gehobenen Werten überschreibt
// `canvas_roh_binden_at` mit rohen, die vor dem Kopieren prüfen; sie rechnen gleich.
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

// Vertrag 0.3: dieselben Dienste, die Werte über `compat_0_3` gewandelt (Spiegel der
// 0.4-Umsetzung).

impl p3::types::Host for State {}

impl p3::log::Host for State {
    fn write(&mut self, level: p3::types::Level, text: String) {
        log::Host::write(self, level.into(), text);
    }
}

impl p3::i18n::Host for State {
    fn text(&mut self, key: String, args: Vec<(String, String)>) -> String {
        i18n::Host::text(self, key, args)
    }
}

impl p3::ui::Host for State {
    fn message(&mut self, level: p3::types::Level, text: String) {
        ui::Host::message(self, level.into(), text);
    }

    fn open_dialog(&mut self, d: p3::types::Dialog) -> Result<(), String> {
        ui::Host::open_dialog(self, d.into())
    }

    fn close_dialog(&mut self, id: String) {
        ui::Host::close_dialog(self, id);
    }

    fn choose_file(
        &mut self,
        mode: p3::types::FileMode,
        filters: Vec<p3::types::FileFilter>,
        suggested: String,
    ) -> u64 {
        ui::Host::choose_file(self, mode.into(), liste(filters), suggested)
    }
}

impl p3::document::Host for State {
    fn get(&mut self) -> Option<p3::types::Section> {
        document::Host::get(self).map(Into::into)
    }

    fn begin(&mut self, label_key: String) -> Result<(), String> {
        document::Host::begin(self, label_key)
    }

    fn set(&mut self, s: p3::types::Section) -> Result<(), String> {
        document::Host::set(self, s.into())
    }

    fn remove(&mut self) -> Result<(), String> {
        document::Host::remove(self)
    }

    fn commit(&mut self) -> Result<(), String> {
        document::Host::commit(self)
    }

    fn rollback(&mut self) {
        document::Host::rollback(self);
    }
}

impl p3::files::Host for State {
    fn read(&mut self, h: u64) -> Result<Vec<u8>, String> {
        files::Host::read(self, h)
    }

    fn write(&mut self, h: u64, bytes: Vec<u8>) -> Result<(), String> {
        files::Host::write(self, h, bytes)
    }
}

impl p3::folder::Host for State {
    fn list(&mut self, rel: String) -> Result<Vec<String>, String> {
        folder::Host::list(self, rel)
    }

    fn read(&mut self, rel: String) -> Result<Vec<u8>, String> {
        folder::Host::read(self, rel)
    }

    fn write(&mut self, rel: String, bytes: Vec<u8>) -> Result<(), String> {
        folder::Host::write(self, rel, bytes)
    }
}

impl p3::model::Host for State {
    fn sketches(&mut self) -> Result<Vec<p3::types::SketchInfo>, String> {
        model::Host::sketches(self).map(liste)
    }

    fn profiles(&mut self, sketch: u64) -> Result<Vec<p3::types::Profile>, String> {
        model::Host::profiles(self, sketch).map(liste)
    }
}

impl p3::rights::Host for State {
    fn request(&mut self, r: p3::types::Right) -> u64 {
        rights::Host::request(self, r.into())
    }

    fn granted(&mut self, r: p3::types::Right) -> bool {
        rights::Host::granted(self, r.into())
    }
}

impl p3::net::Host for State {
    fn get(&mut self, url: String) -> Result<u64, String> {
        net::Host::get(self, url)
    }
}

impl p3::canvas::Host for State {
    fn upsert(
        &mut self,
        workspace: String,
        layer: String,
        elements: Vec<u8>,
    ) -> Result<(), String> {
        canvas::Host::upsert(self, workspace, layer, elements)
    }

    fn remove(&mut self, workspace: String, layer: String, ids: Vec<u8>) -> Result<(), String> {
        canvas::Host::remove(self, workspace, layer, ids)
    }

    fn clear_layer(&mut self, workspace: String, layer: String) -> Result<(), String> {
        canvas::Host::clear_layer(self, workspace, layer)
    }

    fn set_layers(
        &mut self,
        workspace: String,
        layers: Vec<p3::types::LayerInfo>,
    ) -> Result<(), String> {
        canvas::Host::set_layers(self, workspace, liste(layers))
    }

    fn set_snap_points(
        &mut self,
        workspace: String,
        layer: String,
        points: Vec<u8>,
    ) -> Result<(), String> {
        canvas::Host::set_snap_points(self, workspace, layer, points)
    }

    fn set_drag_layer(&mut self, workspace: String, ids: Vec<u8>) -> Result<(), String> {
        canvas::Host::set_drag_layer(self, workspace, ids)
    }

    fn set_selection(&mut self, workspace: String, ids: Vec<u8>) -> Result<(), String> {
        canvas::Host::set_selection(self, workspace, ids)
    }

    fn set_cursor_hint(&mut self, text_key: String) {
        canvas::Host::set_cursor_hint(self, text_key);
    }

    fn fit_view(&mut self, workspace: String) {
        canvas::Host::fit_view(self, workspace);
    }

    fn set_grid(&mut self, workspace: String, spacing: f64) -> Result<(), String> {
        canvas::Host::set_grid(self, workspace, spacing)
    }

    fn want_hover(&mut self, workspace: String, on: bool) {
        canvas::Host::want_hover(self, workspace, on);
    }

    fn begin_tool(&mut self, workspace: String) -> Result<(), String> {
        canvas::Host::begin_tool(self, workspace)
    }

    fn end_tool(&mut self, workspace: String) {
        canvas::Host::end_tool(self, workspace);
    }
}

// Vertrag 0.2: dieselben Dienste, die Werte über `compat` gewandelt (Spiegel der 0.3-Spiegel).

impl p2::types::Host for State {}

impl p2::log::Host for State {
    fn write(&mut self, level: p2::types::Level, text: String) {
        p3::log::Host::write(self, level.into(), text);
    }
}

impl p2::i18n::Host for State {
    fn text(&mut self, key: String, args: Vec<(String, String)>) -> String {
        p3::i18n::Host::text(self, key, args)
    }
}

impl p2::ui::Host for State {
    fn message(&mut self, level: p2::types::Level, text: String) {
        p3::ui::Host::message(self, level.into(), text);
    }

    fn open_dialog(&mut self, d: p2::types::Dialog) -> Result<(), String> {
        p3::ui::Host::open_dialog(self, d.into())
    }

    fn close_dialog(&mut self, id: String) {
        p3::ui::Host::close_dialog(self, id);
    }

    fn choose_file(
        &mut self,
        mode: p2::types::FileMode,
        filters: Vec<p2::types::FileFilter>,
        suggested: String,
    ) -> u64 {
        p3::ui::Host::choose_file(self, mode.into(), liste(filters), suggested)
    }
}

impl p2::document::Host for State {
    fn get(&mut self) -> Option<p2::types::Section> {
        p3::document::Host::get(self).map(Into::into)
    }

    fn begin(&mut self, label_key: String) -> Result<(), String> {
        p3::document::Host::begin(self, label_key)
    }

    fn set(&mut self, s: p2::types::Section) -> Result<(), String> {
        p3::document::Host::set(self, s.into())
    }

    fn remove(&mut self) -> Result<(), String> {
        p3::document::Host::remove(self)
    }

    fn commit(&mut self) -> Result<(), String> {
        p3::document::Host::commit(self)
    }

    fn rollback(&mut self) {
        p3::document::Host::rollback(self);
    }
}

impl p2::files::Host for State {
    fn read(&mut self, h: u64) -> Result<Vec<u8>, String> {
        p3::files::Host::read(self, h)
    }

    fn write(&mut self, h: u64, bytes: Vec<u8>) -> Result<(), String> {
        p3::files::Host::write(self, h, bytes)
    }
}

impl p2::folder::Host for State {
    fn list(&mut self, rel: String) -> Result<Vec<String>, String> {
        p3::folder::Host::list(self, rel)
    }

    fn read(&mut self, rel: String) -> Result<Vec<u8>, String> {
        p3::folder::Host::read(self, rel)
    }

    fn write(&mut self, rel: String, bytes: Vec<u8>) -> Result<(), String> {
        p3::folder::Host::write(self, rel, bytes)
    }
}

impl p2::model::Host for State {
    fn sketches(&mut self) -> Result<Vec<p2::types::SketchInfo>, String> {
        p3::model::Host::sketches(self).map(liste)
    }

    fn profiles(&mut self, sketch: u64) -> Result<Vec<p2::types::Profile>, String> {
        p3::model::Host::profiles(self, sketch).map(liste)
    }
}

impl p2::rights::Host for State {
    fn request(&mut self, r: p2::types::Right) -> u64 {
        p3::rights::Host::request(self, r.into())
    }

    fn granted(&mut self, r: p2::types::Right) -> bool {
        p3::rights::Host::granted(self, r.into())
    }
}

impl p2::net::Host for State {
    fn get(&mut self, url: String) -> Result<u64, String> {
        p3::net::Host::get(self, url)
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

/// Die Laufzeit: übersetzt Plug-ins und startet Instanzen. Der Taktgeber läuft, solange die Engine oder
/// eine ihrer Instanzen lebt.
pub struct Engine {
    inner: wasmtime::Engine,
    ticker: Arc<Ticker>,
}

impl Engine {
    /// Richtet die Laufzeit ein (Cranelift, Komponentenmodell, Epochen-Unterbrechung).
    pub fn new() -> Result<Engine, PluginError> {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        config.epoch_interruption(true);
        let inner = wasmtime::Engine::new(&config)
            .map_err(|e| PluginError::Load(tr!("plugin-runtime-failed", error = e.to_string())))?;
        let ticker = Arc::new(Ticker::start(inner.clone())?);
        Ok(Engine { inner, ticker })
    }

    /// Die wasmtime-Engine (für den Zwischenspeicher in `places`).
    pub(crate) fn wasmtime(&self) -> &wasmtime::Engine {
        &self.inner
    }

    /// Prüft die Schnittstellenversion des Manifests (die einzige Stelle dafür) und gibt die
    /// Fassung zurück, mit der die Instanz gebunden wird.
    pub(crate) fn check_api(manifest: &Manifest) -> Result<ApiVersion, PluginError> {
        let supported = planora_plugin_api::SUPPORTED_APIS.contains(&manifest.api.as_str());
        match ApiVersion::parse(&manifest.api) {
            Some(api) if supported => Ok(api),
            _ => Err(PluginError::Load(tr!(
                "plugin-api-mismatch",
                plugin = &manifest.name,
                wanted = &manifest.api,
                have = planora_plugin_api::SUPPORTED_APIS.join(", ")
            ))),
        }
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
        Self::check_api(manifest)?;
        let component = Component::new(&self.inner, wasm).map_err(|e| {
            PluginError::Load(tr!(
                "plugin-load-failed",
                plugin = &manifest.name,
                error = format!("{e:#}")
            ))
        })?;
        self.instantiate_component(manifest, &component, languages, host)
    }

    /// Legt eine Instanz aus einer schon übersetzten Komponente an (siehe `places::load_component`).
    pub fn instantiate_component(
        &self,
        manifest: &Manifest,
        component: &Component,
        languages: &BTreeMap<String, String>,
        host: Box<dyn HostCalls>,
    ) -> Result<Instance, PluginError> {
        let api = Self::check_api(manifest)?;
        let setup = |e: wasmtime::Error| {
            PluginError::Load(tr!(
                "plugin-setup-failed",
                plugin = &manifest.name,
                error = format!("{e:#}")
            ))
        };
        let mut linker = Linker::<State>::new(&self.inner);
        linker.allow_shadowing(true);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(setup)?;
        clock_with_deadline(&mut linker).map_err(setup)?;
        linker.allow_shadowing(false);
        // Je Fassung ein eigener Linker mit genau ihren Schnittstellen.
        match api {
            ApiVersion::V0_2 => {
                v0_2::Plugin::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)
                    .and_then(|()| roh_binden::<RawFieldKind02>(&mut linker, "0.2.0"))
            }
            ApiVersion::V0_3 => {
                v0_3::Plugin::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)
                    .and_then(|()| roh_binden::<RawFieldKind>(&mut linker, "0.3.0"))
                    .and_then(|()| canvas_roh_binden_at(&mut linker, "0.3.0"))
            }
            ApiVersion::V0_4 => {
                v0_4::Plugin::add_to_linker::<State, HasSelf<State>>(&mut linker, |s| s)
                    .and_then(|()| roh_binden::<RawFieldKind>(&mut linker, "0.4.0"))
                    .and_then(|()| canvas_roh_binden_at(&mut linker, "0.4.0"))
                    .and_then(|()| roh_binden_0_4(&mut linker))
            }
        }
        .map_err(setup)?;

        let stdout = Ausgabe::default();
        let stderr = Ausgabe::default();
        // Leeres WASI: keine Ordner, keine Umgebung, keine Argumente, kein Netz.
        let start = std::time::Instant::now();
        let wasi = WasiCtxBuilder::new()
            .stdout(stdout.clone())
            .stderr(stderr.clone())
            .wall_clock(FesteWanduhr)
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
            limits: Grenzen::new(manifest.memory_mb),
            start,
            deadline: start + TICK * CallKind::Command.ticks() as u32,
            hard_deadline: start + CallKind::Command.max_wall(),
            service_time: Duration::ZERO,
            texts: PluginTexts::new(languages),
            language: "en".to_string(),
        };
        let mut store = Store::new(&self.inner, state);
        store.limiter(|s| &mut s.limits);
        // Die äußerste Schranke für jedes Heben aus dem Plug-in (siehe `raw::HOSTCALL_BYTES`).
        store.set_hostcall_fuel(raw::HOSTCALL_BYTES);
        store.epoch_deadline_callback(|ctx| Ok(frist_verlaengern(ctx.data().deadline)));
        // Auch das Einrichten der Instanz hat eine Frist (ein Start-Abschnitt könnte endlos laufen).
        store.set_epoch_deadline(CallKind::Command.ticks());
        let welt = linker.instantiate(&mut store, component).and_then(|inst| {
            let welt = match api {
                ApiVersion::V0_2 => v0_2::Plugin::new(&mut store, &inst).map(Welt::V2),
                ApiVersion::V0_3 => v0_3::Plugin::new(&mut store, &inst).map(Welt::V3),
                ApiVersion::V0_4 => v0_4::Plugin::new(&mut store, &inst).map(Welt::V4),
            };
            welt.map(|w| (inst, w))
        });
        let (inst, welt) = match welt {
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
            welt,
            dead: false,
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
        let max = (bytes >> 20).max(1).to_string();
        let text = match was {
            Ergebnis::Baum => tr!("plugin-tree-too-large-bytes", max = max),
            Ergebnis::Fehlertext => tr!("plugin-error-text-too-large", max = max),
            Ergebnis::Anmeldung | Ergebnis::Abschnitt | Ergebnis::Menue => {
                tr!("plugin-result-too-large", max = max)
            }
        };
        format_err!("{text}")
    }
}

/// Ein Fehler des Plug-ins (Text aus `result<_, string>`), gekürzt auf [`MAX_TEXT`].
fn fehler(text: String) -> PluginError {
    PluginError::Plugin(raw::clip_to(&text, MAX_TEXT))
}

/// Ein Pfad im freigegebenen Ordner, höchstens [`MAX_PATH`] Bytes; ein längerer ergibt den Fehler
/// von `check_rel_path` (mit gekürztem Pfad), ohne kopiert zu werden.
fn pfad(s: &mut StoreContextMut<'_, State>, rel: &WasmStr) -> Result<String, String> {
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
/// `ui.open-dialog`, `ui.close-dialog`, `ui.choose-file`, `document.begin`, `document.set`,
/// `files.write`, `folder.list`, `folder.read`, `folder.write` und `net.get`. Danach rufen sie
/// dieselben Dienste wie die übrigen (`State` als 0.4-Host; die Typen passen auf jede Fassung, weil
/// wasmtime nach Namen und Form prüft). `K` ist die Feldart der Fassung. Die Zeichenfläche (ab 0.3)
/// bindet [`canvas_roh_binden_at`].
fn roh_binden<K: RawKind>(linker: &mut Linker<State>, version: &str) -> wasmtime::Result<()> {
    let name = |i: &str| format!("planora:plugin/{i}@{version}");
    linker.allow_shadowing(true);
    {
        let mut i = linker.instance(&name("log"))?;
        i.func_wrap(
            "write",
            |mut s: StoreContextMut<'_, State>, (level, text): (Level, WasmStr)| {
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
            |mut s: StoreContextMut<'_, State>, (level, text): (Level, WasmStr)| {
                let text = raw::text_clipped(&mut s, &text, MAX_TEXT);
                ui::Host::message(s.data_mut(), level, text);
                Ok(())
            },
        )?;
        i.func_wrap(
            "open-dialog",
            |mut s: StoreContextMut<'_, State>, (d,): (RawDialog<K>,)| {
                let mut budget = Budget::new(MAX_DIALOG_BYTES);
                let r = raw::lift_dialog(&mut s, &d, &mut budget)
                    .and_then(|d| ui::Host::open_dialog(s.data_mut(), d));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "close-dialog",
            |mut s: StoreContextMut<'_, State>, (id,): (WasmStr,)| {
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
             (mode, filters, suggested): (FileMode, WasmList<RawFilter>, WasmStr)| {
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
        i.func_wrap(
            "begin",
            |mut s: StoreContextMut<'_, State>, (label_key,): (WasmStr,)| {
                let too_long = || {
                    tr!(
                        "plugin-command-string-too-long",
                        max = MAX_COMMAND_STRING.to_string()
                    )
                };
                let r = raw::text(&mut s, &label_key, MAX_COMMAND_STRING, &too_long)
                    .and_then(|k| document::Host::begin(s.data_mut(), k));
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
    }
    {
        let mut i = linker.instance(&name("folder"))?;
        i.func_wrap(
            "list",
            |mut s: StoreContextMut<'_, State>, (rel,): (WasmStr,)| {
                let r = pfad(&mut s, &rel).and_then(|rel| folder::Host::list(s.data_mut(), rel));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "read",
            |mut s: StoreContextMut<'_, State>, (rel,): (WasmStr,)| {
                let r = pfad(&mut s, &rel).and_then(|rel| folder::Host::read(s.data_mut(), rel));
                Ok((r,))
            },
        )?;
        i.func_wrap(
            "write",
            |mut s: StoreContextMut<'_, State>, (rel, bytes): (WasmStr, WasmList<u8>)| {
                let r = pfad(&mut s, &rel).and_then(|rel| {
                    let bytes = raw::bytes(&mut s, &bytes, MAX_BYTES)?;
                    folder::Host::write(s.data_mut(), rel, bytes)
                });
                Ok((r,))
            },
        )?;
    }
    {
        let mut i = linker.instance(&name("net"))?;
        i.func_wrap(
            "get",
            |mut s: StoreContextMut<'_, State>, (url,): (WasmStr,)| {
                let too_long = || tr!("plugin-url-too-long", max = MAX_URL_LEN.to_string());
                let r = raw::text(&mut s, &url, MAX_URL_LEN, &too_long)
                    .and_then(|url| net::Host::get(s.data_mut(), url));
                Ok((r,))
            },
        )?;
    }
    linker.allow_shadowing(false);
    Ok(())
}

/// Ersetzt die neuen Aufrufe von Vertrag 0.4 (`ui.status`, `ui.progress`, `ui.progress-done`,
/// `settings.get`, `clipboard.write-text`) durch rohe Fassungen: Schlüssel und Befehle höchstens [`MAX_COMMAND_STRING`]
/// Bytes, die Argumente einer Meldung mit allen Texten höchstens [`I18N_BYTES`] (wie `i18n.text`)
/// – vor dem Kopieren geprüft. Ein zu großer Wert kommt nicht an; das Protokoll nennt den Grund.
/// Ein zu langer Schlüssel in `settings.get` gehört zu keiner Einstellung (`none`).
fn roh_binden_0_4(linker: &mut Linker<State>) -> wasmtime::Result<()> {
    linker.allow_shadowing(true);
    let mut i = linker.instance("planora:plugin/ui@0.4.0")?;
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
         (key, label_key, fraction): (WasmStr, WasmStr, Option<f32>)| {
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
        |mut s: StoreContextMut<'_, State>, (key,): (WasmStr,)| {
            // Ein längerer Schlüssel gehört zu keinem Balken: nichts zu entfernen.
            if let Ok(key) = raw::text(&mut s, &key, MAX_COMMAND_STRING, &String::new) {
                ui::Host::progress_done(s.data_mut(), key);
            }
            Ok(())
        },
    )?;
    let mut i = linker.instance("planora:plugin/settings@0.4.0")?;
    i.func_wrap(
        "get",
        |mut s: StoreContextMut<'_, State>, (key,): (WasmStr,)| {
            // Schlüssel sind höchstens so lang (`settings::check_settings`).
            let value = raw::text(&mut s, &key, MAX_COMMAND_STRING, &String::new)
                .ok()
                .and_then(|key| settings::Host::get(s.data_mut(), key));
            Ok((value,))
        },
    )?;
    let mut i = linker.instance("planora:plugin/clipboard@0.4.0")?;
    i.func_wrap(
        "write-text",
        |mut s: StoreContextMut<'_, State>, (text,): (WasmStr,)| {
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
fn bereich(s: &mut StoreContextMut<'_, State>, w: &WasmStr) -> Result<String, String> {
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
fn kennung(s: &mut StoreContextMut<'_, State>, t: &WasmStr) -> Result<String, String> {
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

/// Ersetzt die Aufrufe von `canvas` (ab Vertrag 0.3; `version` wie `"0.3.0"`) durch rohe
/// Fassungen: Texte höchstens [`MAX_COMMAND_STRING`] Bytes, Bytes höchstens [`MAX_CALL_BYTES`] und
/// direkt im Speicher des Plug-ins gelesen, Ebenen höchstens [`MAX_LAYERS`] – alles vor dem
/// Kopieren geprüft.
fn canvas_roh_binden_at(linker: &mut Linker<State>, version: &str) -> wasmtime::Result<()> {
    type S<'a> = StoreContextMut<'a, State>;
    linker.allow_shadowing(true);
    let mut i = linker.instance(&format!("planora:plugin/canvas@{version}"))?;
    i.func_wrap(
        "upsert",
        |mut s: S<'_>, (w, l, bytes): (WasmStr, WasmStr, WasmList<u8>)| {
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
        |mut s: S<'_>, (w, l, bytes): (WasmStr, WasmStr, WasmList<u8>)| {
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
    i.func_wrap("clear-layer", |mut s: S<'_>, (w, l): (WasmStr, WasmStr)| {
        let mut r = || {
            let workspace = bereich(&mut s, &w)?;
            let layer = kennung(&mut s, &l)?;
            s.data_mut()
                .canvas(CanvasCall::ClearLayer { workspace, layer })
        };
        Ok((r(),))
    })?;
    i.func_wrap(
        "set-layers",
        |mut s: S<'_>, (w, layers): (WasmStr, WasmList<RawLayer>)| {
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
        |mut s: S<'_>, (w, l, bytes): (WasmStr, WasmStr, WasmList<u8>)| {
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
        |mut s: S<'_>, (w, bytes): (WasmStr, WasmList<u8>)| {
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
        |mut s: S<'_>, (w, bytes): (WasmStr, WasmList<u8>)| {
            let mut r = || {
                let workspace = bereich(&mut s, &w)?;
                let ids = roh_zeichen(&s, &bytes, draw::read_ids)?;
                s.data_mut()
                    .canvas(CanvasCall::SetSelection { workspace, ids })
            };
            Ok((r(),))
        },
    )?;
    i.func_wrap("set-cursor-hint", |mut s: S<'_>, (key,): (WasmStr,)| {
        // Ein längerer Schlüssel hat keine Übersetzung: ohne Wirkung.
        if let Ok(key) = kennung(&mut s, &key) {
            s.data_mut().cursor_hint(&key);
        }
        Ok(())
    })?;
    i.func_wrap("fit-view", |mut s: S<'_>, (w,): (WasmStr,)| {
        if let Ok(workspace) = bereich(&mut s, &w) {
            let _ = s.data_mut().canvas(CanvasCall::FitView { workspace });
        }
        Ok(())
    })?;
    i.func_wrap("set-grid", |mut s: S<'_>, (w, spacing): (WasmStr, f64)| {
        let mut r = || {
            let workspace = bereich(&mut s, &w)?;
            let spacing = rasterweite(spacing)?;
            s.data_mut()
                .canvas(CanvasCall::SetGrid { workspace, spacing })
        };
        Ok((r(),))
    })?;
    i.func_wrap("want-hover", |mut s: S<'_>, (w, on): (WasmStr, bool)| {
        if let Ok(workspace) = bereich(&mut s, &w) {
            let _ = s.data_mut().canvas(CanvasCall::WantHover { workspace, on });
        }
        Ok(())
    })?;
    i.func_wrap("begin-tool", |mut s: S<'_>, (w,): (WasmStr,)| {
        let r = bereich(&mut s, &w)
            .and_then(|workspace| s.data_mut().canvas(CanvasCall::BeginTool { workspace }));
        Ok((r,))
    })?;
    i.func_wrap("end-tool", |mut s: S<'_>, (w,): (WasmStr,)| {
        if let Ok(workspace) = bereich(&mut s, &w) {
            let _ = s.data_mut().canvas(CanvasCall::EndTool { workspace });
        }
        Ok(())
    })?;
    linker.allow_shadowing(false);
    Ok(())
}

/// Ordnet einen Fehler der Laufzeit ein. `oom` ist die Fahne der Speichergrenze.
fn classify(e: &wasmtime::Error, oom: bool) -> PluginError {
    if oom {
        return PluginError::OutOfMemory;
    }
    if e.downcast_ref::<Trap>() == Some(&Trap::Interrupt) {
        return PluginError::Timeout;
    }
    PluginError::Trap(format!("{e:#}"))
}

/// Die gebundene Welt einer Instanz: Vertrag 0.2, 0.3 oder 0.4.
// Je Instanz genau eine Welt; die Größe der Fälle spielt keine Rolle.
#[allow(clippy::large_enum_variant)]
enum Welt {
    V2(v0_2::Plugin),
    V3(v0_3::Plugin),
    V4(v0_4::Plugin),
}

/// Eine laufende Plug-in-Instanz. Nach einem Ausfall ist sie „tot“: jeder weitere Aufruf gibt
/// `Err(Load(_))` zurück, ohne WebAssembly auszuführen.
pub struct Instance {
    store: Store<State>,
    /// Die Komponente (für die Exporte, deren Ergebnis [`Begrenzt`] gehoben wird).
    inst: wasmtime::component::Instance,
    welt: Welt,
    dead: bool,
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
    /// Führt einen Aufruf mit Frist aus und ordnet den Ausgang ein.
    fn call<T>(
        &mut self,
        kind: CallKind,
        f: impl FnOnce(&Welt, &mut Store<State>) -> wasmtime::Result<T>,
    ) -> Result<T, PluginError> {
        if self.dead {
            return Err(PluginError::Load(
                "Das Plug-in ist ausgefallen und wird nicht mehr aufgerufen.".to_string(),
            ));
        }
        self.store.set_epoch_deadline(kind.ticks());
        self.store.data_mut().fristen(kind);
        let result = f(&self.welt, &mut self.store);
        self.forward_output();
        result.map_err(|e| {
            self.dead = true;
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

    /// Die Fassung des Vertrags, mit der die Instanz gebunden ist.
    pub fn api(&self) -> ApiVersion {
        match self.welt {
            Welt::V2(_) => ApiVersion::V0_2,
            Welt::V3(_) => ApiVersion::V0_3,
            Welt::V4(_) => ApiVersion::V0_4,
        }
    }

    /// Startet das Plug-in und holt seine Befehle ab (Frist: Befehl). `info.api_version` wird auf
    /// die Fassung gesetzt, mit der die Instanz gebunden ist.
    pub fn init(&mut self, mut info: HostInfo) -> Result<Registration, PluginError> {
        info.api_version = self.api().as_str().to_string();
        self.store.data_mut().language = info.language.clone();
        let inst = self.inst;
        self.call(CallKind::Command, |w, s| match w {
            Welt::V2(_) => {
                let info = p2::types::HostInfo::from(p3::types::HostInfo::from(info.clone()));
                let f = inst.get_typed_func::<
                    (&p2::types::HostInfo,),
                    (Begrenzt<Result<p2::types::Registration, String>, INIT_BYTES_0_3>,),
                >(&mut *s, "init")?;
                let (Begrenzt(r),) = f
                    .call(&mut *s, (&info,))
                    .map_err(zu_gross(Ergebnis::Anmeldung))?;
                Ok(r.map(|r| p3::types::Registration::from(r).into()))
            }
            Welt::V3(_) => {
                let info = p3::types::HostInfo::from(info.clone());
                let f = inst.get_typed_func::<
                    (&p3::types::HostInfo,),
                    (Begrenzt<Result<p3::types::Registration, String>, INIT_BYTES_0_3>,),
                >(&mut *s, "init")?;
                let (Begrenzt(r),) = f
                    .call(&mut *s, (&info,))
                    .map_err(zu_gross(Ergebnis::Anmeldung))?;
                Ok(r.map(Into::into))
            }
            Welt::V4(_) => {
                let f = inst.get_typed_func::<
                    (&HostInfo,),
                    (Begrenzt<Result<Registration, String>, INIT_BYTES>,),
                >(&mut *s, "init")?;
                let (Begrenzt(r),) = f
                    .call(&mut *s, (&info,))
                    .map_err(zu_gross(Ergebnis::Anmeldung))?;
                Ok(r)
            }
        })?
        .map_err(fehler)
    }

    /// Führt einen Befehl aus (Frist: Befehl).
    pub fn run_command(&mut self, id: &str) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Command, |_, s| {
            let f = inst.get_typed_func::<(&str,), (Begrenzt<Result<(), String>, ERROR_BYTES>,)>(
                &mut *s,
                "run-command",
            )?;
            let (Begrenzt(r),) = f
                .call(&mut *s, (id,))
                .map_err(zu_gross(Ergebnis::Fehlertext))?;
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Meldet ein Ereignis eines Dialogs (Frist: Oberfläche).
    pub fn handle_dialog(&mut self, id: &str, ev: DialogEvent) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |w, s| {
            let (Begrenzt(r),) = match w {
                Welt::V2(_) => {
                    let ev = p2::types::DialogEvent::from(p3::types::DialogEvent::from(ev));
                    inst.get_typed_func::<
                        (&str, &p2::types::DialogEvent),
                        (Begrenzt<Result<(), String>, ERROR_BYTES>,),
                    >(&mut *s, "handle-dialog")?
                    .call(&mut *s, (id, &ev))
                    .map_err(zu_gross(Ergebnis::Fehlertext))?
                }
                // `dialog-event` ist in 0.3 und 0.4 gleich.
                Welt::V3(_) | Welt::V4(_) => inst
                    .get_typed_func::<
                        (&str, &DialogEvent),
                        (Begrenzt<Result<(), String>, ERROR_BYTES>,),
                    >(&mut *s, "handle-dialog")?
                    .call(&mut *s, (id, &ev))
                    .map_err(zu_gross(Ergebnis::Fehlertext))?,
            };
            Ok(r)
        })?
        .map_err(fehler)
    }

    /// Liefert das Ergebnis eines Antrags (Recht oder Netzabfrage) ab (Frist: Oberfläche).
    pub fn on_result(&mut self, id: u64, r: RequestResult) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(p) => {
                let r = p2::types::RequestResult::from(p3::types::RequestResult::from(r));
                p.call_on_result(s, id, &r)
            }
            Welt::V3(p) => p.call_on_result(s, id, &r.into()),
            Welt::V4(p) => p.call_on_result(s, id, &r),
        })
    }

    /// Meldet ein Ereignis des Dokuments (Frist: Oberfläche).
    pub fn on_document(&mut self, e: DocumentEvent) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(p) => p.call_on_document(s, p3::types::DocumentEvent::from(e).into()),
            Welt::V3(p) => p.call_on_document(s, e.into()),
            Welt::V4(p) => p.call_on_document(s, e),
        })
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
    /// größerer Baum ist ein Ausfall). `tree-node` ist in 0.2 und 0.3 gleich; 0.4 hat dazu den
    /// Tooltip.
    pub fn tree(&mut self) -> Result<Vec<TreeNode>, PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(_) | Welt::V3(_) => {
                let f = inst
                    .get_typed_func::<(), (Begrenzt<Vec<p3::types::TreeNode>, MAX_TREE_BYTES>,)>(
                        &mut *s, "tree",
                    )?;
                let (Begrenzt(nodes),) = f.call(&mut *s, ()).map_err(zu_gross(Ergebnis::Baum))?;
                Ok(liste(nodes))
            }
            Welt::V4(_) => {
                let f = inst.get_typed_func::<(), (Begrenzt<Vec<TreeNode>, MAX_TREE_BYTES>,)>(
                    &mut *s, "tree",
                )?;
                let (Begrenzt(nodes),) = f.call(&mut *s, ()).map_err(zu_gross(Ergebnis::Baum))?;
                Ok(nodes)
            }
        })
    }

    /// Meldet ein Ereignis eines Baumknotens (Frist: Oberfläche).
    pub fn on_tree(&mut self, node: &str, e: TreeEvent) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(p) => {
                let e = p2::types::TreeEvent::from(p3::types::TreeEvent::from(e));
                p.call_on_tree(s, node, &e)
            }
            Welt::V3(p) => p.call_on_tree(s, node, &e.into()),
            Welt::V4(p) => p.call_on_tree(s, node, &e),
        })
    }

    /// Meldet geänderte Skizzen (Frist: Oberfläche).
    pub fn on_model(&mut self, changed: &[u64]) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(p) => p.call_on_model(s, changed),
            Welt::V3(p) => p.call_on_model(s, changed),
            Welt::V4(p) => p.call_on_model(s, changed),
        })
    }

    /// Meldet ein Ereignis der Zeichenfläche eines Arbeitsbereichs (Frist: Oberfläche). Bei 0.2
    /// ohne Wirkung.
    pub fn on_canvas(&mut self, workspace: &str, e: &CanvasEvent) -> Result<(), PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(_) => Ok(Ok(())),
            // `canvas-event` ist in 0.3 und 0.4 gleich.
            Welt::V3(_) | Welt::V4(_) => {
                let f = inst.get_typed_func::<
                    (&str, &CanvasEvent),
                    (Begrenzt<Result<(), String>, ERROR_BYTES>,),
                >(&mut *s, "on-canvas")?;
                let (Begrenzt(r),) = f
                    .call(&mut *s, (workspace, e))
                    .map_err(zu_gross(Ergebnis::Fehlertext))?;
                Ok(r)
            }
        })?
        .map_err(fehler)
    }

    /// Holt den Baum eines Arbeitsbereichs (Frist: Oberfläche; ungeprüft bis auf
    /// [`MAX_TREE_BYTES`] wie [`tree`](Self::tree)). Bei 0.2 leer.
    pub fn workspace_tree(&mut self, workspace: &str) -> Result<Vec<TreeNode>, PluginError> {
        let inst = self.inst;
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(_) => Ok(Vec::new()),
            Welt::V3(_) => {
                let f = inst.get_typed_func::<
                    (&str,),
                    (Begrenzt<Vec<p3::types::TreeNode>, MAX_TREE_BYTES>,),
                >(&mut *s, "workspace-tree")?;
                let (Begrenzt(nodes),) = f
                    .call(&mut *s, (workspace,))
                    .map_err(zu_gross(Ergebnis::Baum))?;
                Ok(liste(nodes))
            }
            Welt::V4(_) => {
                let f = inst
                    .get_typed_func::<(&str,), (Begrenzt<Vec<TreeNode>, MAX_TREE_BYTES>,)>(
                        &mut *s,
                        "workspace-tree",
                    )?;
                let (Begrenzt(nodes),) = f
                    .call(&mut *s, (workspace,))
                    .map_err(zu_gross(Ergebnis::Baum))?;
                Ok(nodes)
            }
        })
    }

    /// Meldet ein Ereignis eines Knotens im Baum eines Arbeitsbereichs (Frist: Oberfläche). Bei
    /// 0.2 ohne Wirkung.
    pub fn on_workspace_tree(
        &mut self,
        workspace: &str,
        node: &str,
        e: TreeEvent,
    ) -> Result<(), PluginError> {
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(_) => Ok(()),
            Welt::V3(p) => p.call_on_workspace_tree(s, workspace, node, &e.into()),
            Welt::V4(p) => p.call_on_workspace_tree(s, workspace, node, &e),
        })
    }

    // Neu in 0.4. 0.2 und 0.3 bekommen nichts Neues: ohne Aufruf des Plug-ins `Ok` bzw. leer
    // (`run_command_in` führt dort `run-command` aus).

    /// Führt einen Befehl mit Arbeitsbereich und Ziel aus (Frist: Befehl). Bei 0.2 und 0.3 über
    /// `run-command(id)` ohne den Kontext.
    pub fn run_command_in(&mut self, id: &str, ctx: &CommandContext) -> Result<(), PluginError> {
        if !matches!(self.welt, Welt::V4(_)) {
            return self.run_command(id);
        }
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
    /// Bei 0.2 und 0.3 leer.
    pub fn context_menu(
        &mut self,
        workspace: &str,
        at: (f64, f64),
        ids: &[u64],
    ) -> Result<Vec<MenuItem>, PluginError> {
        if !matches!(self.welt, Welt::V4(_)) {
            return Ok(Vec::new());
        }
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

    /// Holt den Tooltip eines Elements der Zeichenfläche (Frist: Oberfläche). Bei 0.2 und 0.3
    /// keiner. Die Antwort wird vor dem Kopieren auf [`ERROR_BYTES`] begrenzt; gekürzt wird erst
    /// der Host ([`crate::PluginHost::tooltip`]).
    pub fn tooltip(&mut self, workspace: &str, id: u64) -> Result<Option<String>, PluginError> {
        if !matches!(self.welt, Welt::V4(_)) {
            return Ok(None);
        }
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

    /// Meldet geänderte Einstellungen (Frist: Oberfläche). Bei 0.2 und 0.3 ohne Wirkung.
    pub fn on_settings(&mut self, changed: &[String]) -> Result<(), PluginError> {
        if !matches!(self.welt, Welt::V4(_)) {
            return Ok(());
        }
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V4(p) => p.call_on_settings(s, changed),
            Welt::V2(_) | Welt::V3(_) => Ok(()),
        })
    }

    /// Meldet eine geänderte Umgebung (Design, Einheit, Dezimalzeichen, Sprache; Frist:
    /// Oberfläche). Bei 0.2 und 0.3 ohne Wirkung.
    pub fn on_environment(&mut self, e: &Environment) -> Result<(), PluginError> {
        // Die Sprache gilt ab jetzt auch für `i18n.text`, `ui.status` und `ui.progress`, bei
        // jeder Fassung (0.2 und 0.3 bekommen nur diese Sprache, keinen Aufruf).
        self.store.data_mut().language = e.language.clone();
        if !matches!(self.welt, Welt::V4(_)) {
            return Ok(());
        }
        self.call(CallKind::Ui, |w, s| match w {
            Welt::V4(p) => p.call_on_environment(s, e),
            Welt::V2(_) | Welt::V3(_) => Ok(()),
        })
    }

    /// Fügt Text aus der Zwischenablage in `t` ein (Frist: Oberfläche). Bei 0.2 und 0.3 ohne
    /// Wirkung.
    pub fn on_paste(&mut self, t: &ClipTarget, text: &str) -> Result<(), PluginError> {
        if !matches!(self.welt, Welt::V4(_)) {
            return Ok(());
        }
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

    /// Kopiert aus `t` in die Zwischenablage (Frist: Oberfläche). Bei 0.2 und 0.3 ohne Wirkung.
    pub fn on_copy(&mut self, t: &ClipTarget) -> Result<(), PluginError> {
        self.zwischenablage(t, "on-copy")
    }

    /// Schneidet aus `t` in die Zwischenablage aus (Frist: Oberfläche). Bei 0.2 und 0.3 ohne
    /// Wirkung.
    pub fn on_cut(&mut self, t: &ClipTarget) -> Result<(), PluginError> {
        self.zwischenablage(t, "on-cut")
    }

    fn zwischenablage(&mut self, t: &ClipTarget, name: &'static str) -> Result<(), PluginError> {
        if !matches!(self.welt, Welt::V4(_)) {
            return Ok(());
        }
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

    /// Beendet das Plug-in (Frist: Oberfläche). Fehler werden nur protokolliert.
    pub fn shutdown(&mut self) {
        let r = self.call(CallKind::Ui, |w, s| match w {
            Welt::V2(p) => p.call_shutdown(s),
            Welt::V3(p) => p.call_shutdown(s),
            Welt::V4(p) => p.call_shutdown(s),
        });
        if let Err(e) = r {
            self.store
                .data_mut()
                .host
                .log(Level::Error, &format!("On shutdown: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_versions_match_supported_list() {
        // Jede Fassung aus `SUPPORTED_APIS` hat eine Welt, und die neueste ist `API_VERSION`.
        for api in planora_plugin_api::SUPPORTED_APIS {
            assert_eq!(ApiVersion::parse(api).map(ApiVersion::as_str), Some(*api));
        }
        assert_eq!(
            ApiVersion::parse(planora_plugin_api::API_VERSION),
            Some(ApiVersion::V0_4)
        );
        assert_eq!(ApiVersion::parse("0.1"), None);
    }

    #[test]
    fn init_budget_grows_only_for_0_4() {
        // 0.2 und 0.3 behalten ihre Grenze (unter 3 MiB); nur 0.4 bekommt Plätze und den
        // Einstellungsdialog dazu.
        const { assert!(INIT_BYTES_0_3 < 3 << 20) };
        const { assert!(INIT_BYTES > INIT_BYTES_0_3 + SETTINGS_DIALOG_BYTES) };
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
        const { assert!(INIT_BYTES < INIT_BYTES_0_3 + MAX_DIALOG_BYTES) };
    }

    #[test]
    fn limiter_sums_memories_and_tables() {
        let mut g = Grenzen::new(1); // 1 MiB
        assert!(g.memory_growing(0, 400 << 10, None).unwrap());
        // Ein zweiter Speicher zählt mit.
        assert!(g.memory_growing(0, 400 << 10, None).unwrap());
        // Wachstum eines Speichers zählt nur den Zuwachs.
        assert!(g.memory_growing(400 << 10, 420 << 10, None).unwrap());
        assert!(!g.oom);
        // 220 KiB Tabelle passen nicht mehr (400 + 420 + 220 > 1024 KiB).
        assert!(
            g.table_growing(0, (220 << 10) / TABLE_ELEMENT_BYTES, None)
                .is_err()
        );
        assert!(g.oom);
    }

    #[test]
    fn limiter_denies_huge_table() {
        let mut g = Grenzen::new(64);
        assert!(g.table_growing(0, 10_000, None).unwrap());
        assert!(g.table_growing(10_000, 100_000_000, None).is_err());
        assert!(g.oom);
        assert_eq!(
            classify(&format_err!("egal"), g.oom),
            PluginError::OutOfMemory
        );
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
    fn limiter_caps_counts() {
        let g = Grenzen::new(64);
        assert_eq!((g.instances(), g.memories(), g.tables()), (32, 8, 8));
    }
}
