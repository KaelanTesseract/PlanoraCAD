//! Plug-in-Abschnitte im laufenden Programm (Plug-ins Etappe 2, Task 4): die Dienste
//! `document.*` für die Plug-ins, ein Rückgängig-Schritt je `commit`, Ereignisse an die Plug-ins
//! (Öffnen, Tab-Wechsel, Rückgängig, Schließen), Umstellen älterer Daten beim Öffnen und die
//! Daten fehlender Plug-ins (Hinweis, grauer Baumknoten, „Daten entfernen …“).
//!
//! **Vermittler.** Der Host ruft [`HostServices`] synchron aus einem Aufruf des Plug-ins heraus,
//! während der Arbeitsbereich mit `ws.plugins.host` belegt ist; an die Tabs kommen die Dienste
//! dann nicht heran. Darum teilen sich [`PluginDocument`] (beim Arbeitsbereich) und
//! [`DocServices`] (beim Host) einen kleinen Stand hinter einem `Mutex`:
//!
//! * [`publish`] legt vor jedem Aufruf der Plug-ins den aktiven Tab hinein: seine Kennung, seine
//!   Abschnitte (nur `Arc`-Kopien), die noch umzustellenden und ob er sich gerade ändern lässt.
//!   `document_get` liest daraus, in einer Transaktion samt deren Änderung.
//! * `begin` merkt sich je Plug-in den Tab und den fertigen Namen des Schritts (vom Host während
//!   des Aufrufs übersetzt), `set`/`remove` die Änderung (geprüft wie im Dokument: beschädigt, nur
//!   lesbar, Grenzen). `commit` prüft, dass derselbe Tab noch aktiv ist, legt die Änderung als
//!   fertigen Schritt ab und trägt sie in den Stand ein (ein weiteres `get` im selben Aufruf sieht
//!   sie).
//! * [`apply_commits`] nimmt die fertigen Schritte gleich nach dem Aufruf heraus und macht aus
//!   jedem genau einen Rückgängig-Schritt im Tab aus `begin`.
//!
//! Der `Mutex` wird nie über einen Aufruf des Plug-ins hinweg gehalten, und der Stand kennt weder
//! egui noch die Tabs selbst.
//!
//! **Umstellung ausstehend.** Läuft ein Plug-in beim Öffnen nicht (lädt, aus, ausgefallen), wird
//! sein Abschnitt mit älterem Schema vorgemerkt ([`crate::workspace::DocTab`]: `plugin_pending`):
//! gesperrt wie „nur lesbar“, `get()` liefert `none` (die alten Bytes hätten ein Schema, das das
//! Plug-in nicht mehr erwartet). Sobald es läuft, stellt [`sync`] um.

use crate::workspace::{Prompt, Workspace};
use planora_feature::plugin_codes as codes;
use planora_feature::{
    FeatureId, MAX_BODY_OPS, MAX_SECTION_BYTES, MAX_SECTIONS_TOTAL_BYTES, MeshTable, NewPluginBody,
    NewRecipe, PluginBodyOp, PluginSection, SectionData, Snapshot, StepShape, apply_mesh_effects,
    check_mesh_total, check_step_total, recipe_shape,
};
use planora_i18n::tr;
use planora_plugin_host::canvas::CanvasCall;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::runtime::{
    BodyInfo, BodyProps, BodyRecipe, CommandContext, CompoundRecipe, DocumentEvent, Profile,
    Section, SketchInfo, ToolEnd,
};
use planora_plugin_host::{DocState, EntryState, HostServices, PluginEntry, PluginHost};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Die Abschnitte eines Dokuments (Kennung → Abschnitt).
type Sections = BTreeMap<String, Arc<PluginSection>>;

/// Hülle und Volumen der Plug-in-Körper je (Tab, Kennung) mit dem Stand, aus dem sie stammen
/// (Kennung und Ergebnisstand jedes ihrer Körper).
type OwnCache = HashMap<(u64, u64), (Vec<(u64, u64)>, BodyInfo)>;

/// Die Körperangaben eines Tabs für die Dienste (Important 2): gerechnet nur, wenn sich der Stand
/// geändert hat (Schlüssel [`BodiesKey`]), nicht in jedem Bild.
struct TabBodies {
    key: BodiesKey,
    plugin_bodies: Vec<BodyTarget>,
    own: Vec<BodyInfo>,
    step_shapes: Vec<Arc<StepShape>>,
    mesh_table: MeshTable,
}

/// Stand, aus dem [`TabBodies`] stammt: Zähler des Tabs (`model_rev`), Änderungszähler des
/// Dokuments und ob ein Plug-in `model-write` hat (nur dann gibt es `own`).
type BodiesKey = (u64, u64, bool);

/// Ein Plug-in-Körper des Tabs, den sein Besitzer ersetzen oder entfernen kann.
#[derive(Clone)]
struct BodyTarget {
    id: u64,
    owner: String,
    /// `in-use: …`, wenn Features des Nutzers an ihm hängen (dann kein `remove`).
    in_use: Option<String>,
}

/// Der aktive Tab, wie ihn die Plug-ins sehen.
struct Active {
    tab: u64,
    sections: Sections,
    /// Abschnitte, deren Umstellung aussteht (gesperrt, `get()` = none).
    pending: BTreeSet<String>,
    /// Warum sich der Tab gerade nicht ändern lässt (alte Version, offene Skizze, …).
    blocked: Option<String>,
    /// Ein Schritt wird bearbeitet (Markersprung, Spec §4.10): der Grund und der Besitzer des
    /// bearbeiteten Plug-in-Körpers, der als einziger schreiben darf (Ruling F3).
    editing: Option<(String, Option<String>)>,
    /// Zähler des Tabs für `document.state` ([`DocTab::model_rev`](crate::workspace::DocTab)).
    model_rev: u64,
    /// Zähler der Abschnitte je Plug-in (`DocTab::section_revs`).
    section_revs: Arc<HashMap<String, u64>>,
    /// Die nächste freie Feature-Kennung des Tabs ([`planora_feature::Document::next_id`]):
    /// `begin` reserviert ab hier die Kennungen der eingefügten Körper.
    next_id: u64,
    /// Die Plug-in-Körper des Tabs, die ihr Besitzer noch ersetzen oder entfernen kann
    /// (Kennung, Besitzer; verrechnete fehlen, Ruling 1).
    plugin_bodies: Vec<BodyTarget>,
    /// Die Formen der STEP-Tabelle des Tabs: `insert`, `replace` und `commit` prüfen die
    /// Summengrenze wie das Dokument ([`planora_feature::check_step_total`]).
    step_shapes: Vec<Arc<StepShape>>,
    /// Netzbytes je Plug-in-Körper des Tabs: `insert`, `replace` und `commit` prüfen die
    /// Summengrenze der Plug-in-Netze wie das Dokument ([`planora_feature::check_mesh_total`]).
    mesh_table: MeshTable,
    /// Die sichtbaren Plug-in-Körper für `bodies.own` (nur, wenn ein Plug-in schreiben darf).
    own: Vec<BodyInfo>,
}

impl Active {
    /// Warum `plugin` den Tab gerade nicht ändern darf (`None`: es darf).
    fn block_for(&self, plugin: &str) -> Option<&String> {
        self.blocked.as_ref().or_else(|| {
            self.editing
                .as_ref()
                .filter(|(_, owner)| owner.as_deref() != Some(plugin))
                .map(|(why, _)| why)
        })
    }
}

/// Eine offene Transaktion eines Plug-ins.
struct Open {
    tab: u64,
    label: String,
    /// `None`: noch nichts geändert; `Some(None)`: entfernen; `Some(Some(s))`: setzen.
    change: Option<Option<PluginSection>>,
    /// Ein langer Schritt (`begin-long`): offen über das Ende des Aufrufs hinaus, bis `commit`,
    /// `rollback` oder [`cancel_long_steps`](PluginDocument::cancel_long_steps).
    long: bool,
    /// Die Körper-Änderungen des Schritts (`bodies.*`); sie verfallen mit dem Schritt.
    bodies: Vec<PluginBodyOp>,
    /// `next_id` des Tabs bei `begin`: Das n-te `insert` bekommt `first_id + n`.
    first_id: u64,
    /// `begin` ohne `label-key` (Name des Schritts dann aus dem Plug-in-Namen).
    label_key_empty: bool,
}

impl Open {
    /// Zahl der Einfügungen im Schritt.
    fn inserts(&self) -> u64 {
        self.bodies
            .iter()
            .filter(|op| matches!(op, PluginBodyOp::Insert { .. }))
            .count() as u64
    }
}

/// Ein übernommenes `commit`, das der Arbeitsbereich als Schritt anlegt.
struct Commit {
    tab: u64,
    plugin: String,
    label: String,
    /// `None`: Abschnitt unverändert; `Some(None)`: entfernen; `Some(Some(s))`: setzen.
    section: Option<Option<PluginSection>>,
    bodies: Vec<PluginBodyOp>,
    label_key_empty: bool,
}

#[derive(Default)]
struct Bridge {
    active: Option<Active>,
    open: BTreeMap<String, Open>,
    done: Vec<Commit>,
    /// Die Skizzen des aktiven Tabs für `model.*` ([`crate::plugin_model`]).
    model: crate::plugin_model::ModelCache,
    /// Die Hervorhebung je Plug-in (`model.highlight`, Ersteller-Kennungen): Jeder Aufruf ersetzt
    /// den Eintrag des Plug-ins, eine leere Liste löscht ihn; gezeigt wird die Vereinigung.
    highlight: BTreeMap<String, Vec<FeatureId>>,
    /// Der Tab, für den die Hervorhebung gilt; ein anderer aktiver Tab löscht sie.
    highlight_tab: Option<u64>,
}

fn lock(b: &Mutex<Bridge>) -> MutexGuard<'_, Bridge> {
    // Ein Panik-Abbruch mitten in einem Dienst lässt den Stand gültig (nur Kopien und Listen).
    b.lock().unwrap_or_else(|e| e.into_inner())
}

/// Arbeitet auf dem Modell-Speicher (nie über einen Aufruf eines Plug-ins hinweg).
pub(crate) fn with_model<T>(
    doc: &PluginDocument,
    f: impl FnOnce(&mut crate::plugin_model::ModelCache) -> T,
) -> T {
    f(&mut lock(&doc.shared).model)
}

/// Der Teil des Arbeitsbereichs: gemeinsamer Stand mit den Diensten, wartende Ereignisse und der
/// zuletzt gemeldete Tab (für `switched`).
#[derive(Default)]
pub struct PluginDocument {
    shared: Arc<Mutex<Bridge>>,
    events: Vec<DocumentEvent>,
    /// Plug-ins, deren langer Schritt verworfen wurde: `step-cancelled` in [`sync`].
    cancelled: Vec<String>,
    seen_tab: Option<u64>,
    /// Zwischenspeicher der Baumknoten je (Tab, Plug-in) ([`crate::plugin_tree`]).
    pub tree: crate::plugin_tree::PluginTree,
    /// Griffe aus dem Datei-Dialog und freigegebene Ordner ([`crate::plugin_files`]), geteilt mit
    /// den Diensten.
    pub files: crate::plugin_files::FilesShared,
    /// Die Ebenenspeicher der Zeichenflächen je Tab und Arbeitsbereich
    /// ([`crate::plugin_canvas`]), geteilt mit den Diensten.
    pub canvas: crate::plugin_canvas::CanvasShared,
    /// Hülle und Volumen der Plug-in-Körper je (Tab, Kennung) mit dem Stand, aus dem sie
    /// stammen (Ergebnisstände ihrer Körper): Vernetzt wird nur nach einer Änderung.
    own_cache: OwnCache,
    /// Die Körperangaben je Tab ([`publish_tab`]).
    tab_bodies: HashMap<u64, TabBodies>,
    /// Das `document-schema` je laufendem Plug-in, wie es zuletzt gesehen wurde: Ändert es sich
    /// (Update bei offenem Dokument), stehen die älteren Abschnitte zur Umstellung an
    /// ([`queue_updated_schemas`]).
    seen_schemas: HashMap<String, Option<u32>>,
    /// Wie oft [`publish_tab`] die Körperangaben neu gerechnet hat (für Prüfungen).
    body_scans: u64,
    /// Abbruchmarke für den Bau von Verbund-Körpern in `insert-compound`/`replace-compound`,
    /// geteilt mit den Diensten ([`PluginDocument::build_cancel`]).
    build_cancel: Arc<AtomicBool>,
    /// Tabs, in denen ein Plug-in eben `on-edit-body` bekam, dessen Ereignisse (etwa „Dialog
    /// öffnen“) der Host noch nicht abgeholt hat: Bis dahin gilt das Bearbeiten als offen
    /// ([`crate::plugin_bodies::settle_edits`]).
    pub(crate) edits_unpolled: BTreeSet<u64>,
}

impl PluginDocument {
    /// Für Prüfungen: wie oft die Körperangaben eines Tabs neu gerechnet wurden (ein
    /// unveränderter Stand rechnet nicht neu).
    #[doc(hidden)]
    pub fn body_scans(&self) -> u64 {
        self.body_scans
    }

    /// Die Dienste für [`PluginHost::set_services`]; sie teilen den Stand mit diesem Objekt.
    pub fn services(&self) -> DocServices {
        DocServices {
            shared: self.shared.clone(),
            files: self.files.clone(),
            canvas: self.canvas.clone(),
            until: None,
            build_cancel: self.build_cancel.clone(),
        }
    }

    /// Die Abbruchmarke des Verbund-Baus in `insert-compound`/`replace-compound`: Wer sie setzt,
    /// beendet den laufenden Bau; das Plug-in erhält `cancelled: …`, der Körper kommt nicht in
    /// den Schritt. Nach jedem Bau steht sie wieder auf „nicht abgebrochen“.
    pub fn build_cancel(&self) -> Arc<AtomicBool> {
        self.build_cancel.clone()
    }

    /// Für Prüfungen: eine kleinere Punktgrenze für `model.profiles` (Vorgabe
    /// [`crate::plugin_model::MAX_PROFILE_POINTS`]).
    #[doc(hidden)]
    pub fn set_model_point_limit(&self, n: usize) {
        lock(&self.shared).model.set_point_limit(n);
    }

    /// Merkt ein Ereignis für alle laufenden Plug-ins (`opened`, `closed`); zugestellt wird es in
    /// [`sync`].
    pub fn queue(&mut self, e: DocumentEvent) {
        self.events.push(e);
    }

    /// Verwirft die offenen langen Schritte (`begin-long`) im Tab `tab` (`None`: in allen Tabs)
    /// und liefert die betroffenen Plug-ins. Ihre Änderungen lagen noch nicht im Dokument; es
    /// bleibt kein Schritt zurück. Dem Host sagt es [`cancel_long_steps`] (die freie Funktion).
    pub fn cancel_long_steps(&mut self, tab: Option<u64>) -> Vec<String> {
        self.cancel_long_steps_except(tab, None)
    }

    /// Wie [`Self::cancel_long_steps`], nur bleibt der lange Schritt von `keep` offen.
    fn cancel_long_steps_except(&mut self, tab: Option<u64>, keep: Option<&str>) -> Vec<String> {
        let mut b = lock(&self.shared);
        let ids: Vec<String> = b
            .open
            .iter()
            .filter(|(id, o)| o.long && tab.is_none_or(|t| o.tab == t) && keep != Some(id.as_str()))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            b.open.remove(id);
        }
        ids
    }

    /// Hat `plugin` im Tab `tab` einen offenen Schritt (auch einen langen)?
    pub(crate) fn has_open_step(&self, plugin: &str, tab: u64) -> bool {
        lock(&self.shared)
            .open
            .get(plugin)
            .is_some_and(|o| o.tab == tab)
    }

    /// Die Tabs der offenen langen Schritte.
    fn long_step_tabs(&self) -> Vec<u64> {
        lock(&self.shared)
            .open
            .values()
            .filter(|o| o.long)
            .map(|o| o.tab)
            .collect()
    }
}

/// Verwirft die offenen langen Schritte im Tab `tab` (`None`: in allen) wie in Fusion, wo ein
/// offener Befehl abbricht: bei Rückgängig, Wiederholen, Tab-Wechsel, Tab schließen, Skizze
/// öffnen und Dokument neu laden. Der Host vergisst den Schritt sofort; die Plug-ins bekommen
/// `on-document(step-cancelled)` im nächsten [`sync`]. `true`, wenn einer verworfen wurde.
pub fn cancel_long_steps(ws: &mut Workspace, tab: Option<u64>) -> bool {
    cancel_long_steps_except(ws, tab, None)
}

/// Wie [`cancel_long_steps`], nur bleibt der lange Schritt von `keep` offen. Bearbeitete ein
/// abgebrochenes Plug-in gerade seinen Körper, endet das Bearbeiten (Ruling F2).
fn cancel_long_steps_except(ws: &mut Workspace, tab: Option<u64>, keep: Option<&str>) -> bool {
    let ids = ws.plugins.document.cancel_long_steps_except(tab, keep);
    for id in &ids {
        ws.plugins.host.long_step_cancelled(id);
    }
    let any = !ids.is_empty();
    ws.plugins.document.cancelled.extend(ids);
    if any {
        crate::plugin_bodies::settle_edits(ws);
    }
    any
}

/// Verwirft lange Schritte, deren Tab nicht mehr der aktive ist (gewechselt, geschlossen, auch
/// über Öffnen oder ein neues Tab) oder dessen Dokument sich für Plug-ins nicht mehr ändern lässt
/// ([`crate::workspace::DocTab::plugin_block`]: offene Skizze, Wahlmodus, alte Version, Export):
/// wie in Fusion beendet ein anderer Befehl den offenen. Läuft vor jedem Bereitlegen des Tabs
/// ([`publish_tab`], also vor jedem Aufruf der Plug-ins), nach jeder Tastenaktion
/// ([`crate::commands::run_action`]) und in jedem Bild ([`sync`]): kein Plug-in schreibt so in
/// einen Tab, den der Nutzer verlassen hat.
///
/// Gemeinsamer Aufrufpunkt für alles, was einen offenen langen Schritt beendet: Rückgängig und
/// Wiederholen rufen [`cancel_long_steps`] selbst auf (`history_step` in `app.rs`, vor dem
/// Verlauf); alles, was nur den Tab sperrt oder wechselt, ruft diese Funktion.
pub fn cancel_stale_long_steps(ws: &mut Workspace) {
    let t = ws.active_tab();
    let (active, blocked) = (t.id, t.plugin_block_base().is_some());
    // Während einer Bearbeitung (Spec §4.10) schreibt nur der Besitzer des bearbeiteten Körpers
    // (Ruling F3): Die langen Schritte der anderen enden.
    let editing = t.edit_block(None).is_some().then(|| t.edit_owner());
    for tab in ws.plugins.document.long_step_tabs() {
        if tab != active || blocked {
            cancel_long_steps(ws, Some(tab));
        } else if let Some(owner) = &editing {
            cancel_long_steps_except(ws, Some(tab), owner.as_deref());
        }
    }
}

/// So lange vor der harten Frist eines Plug-in-Aufrufs endet ein Verbund-Bau höchstens mit
/// `cancelled` (bei kurzen Fristen ein Zehntel der Restzeit, etwa 0,2 s bei den 2 s eines
/// Oberflächenaufrufs): Das Plug-in behält Zeit, den Fehler zu behandeln, statt an der Frist zu
/// scheitern.
pub(crate) const BUILD_DEADLINE_MARGIN: std::time::Duration = std::time::Duration::from_secs(2);

/// Nach wie langer Zeit ein Bau endet, wenn bis zur Frist noch `left` bleibt.
fn build_stop_after(left: std::time::Duration) -> std::time::Duration {
    left.saturating_sub(BUILD_DEADLINE_MARGIN.min(left / 10))
}

/// Führt `build` aus und setzt `cancel` kurz vor `until` ([`BUILD_DEADLINE_MARGIN`], ohne Frist:
/// nur `build`). Ist der Zeitpunkt schon vorbei, steht die Marke vor dem Bau.
fn with_build_deadline<T>(
    cancel: &AtomicBool,
    until: Option<std::time::Instant>,
    build: impl FnOnce() -> T,
) -> T {
    let Some(until) = until else {
        return build();
    };
    let wait = build_stop_after(until.saturating_duration_since(std::time::Instant::now()));
    if wait.is_zero() {
        cancel.store(true, Ordering::Relaxed);
        return build();
    }
    let (done, finished) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        // Ein Wächter wartet bis zum Zeitpunkt oder bis der Bau fertig ist (Sender fällt).
        // Ohne Wächter (Thread ließ sich nicht starten) läuft der Bau wie bisher bis zur Frist.
        let _watch = std::thread::Builder::new()
            .name("planora-bau-frist".into())
            .spawn_scoped(scope, move || {
                if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = finished.recv_timeout(wait)
                {
                    cancel.store(true, Ordering::Relaxed);
                }
            });
        let out = build();
        drop(done);
        out
    })
}

/// Die Dienste des Programms für die Plug-ins (beim Host).
pub struct DocServices {
    shared: Arc<Mutex<Bridge>>,
    files: crate::plugin_files::FilesShared,
    canvas: crate::plugin_canvas::CanvasShared,
    /// Die harte Frist des laufenden Aufrufs (`model_deadline`), die jede Modellabfrage
    /// beendet (`sketches`, `profiles`, `profile`, `bodies`, `distance`, `interference`).
    until: Option<std::time::Instant>,
    /// Abbruchmarke des Verbund-Baus ([`PluginDocument::build_cancel`]).
    build_cancel: Arc<AtomicBool>,
}

/// Der Abschnitt als Wert für das Plug-in; ein beschädigter ist keiner.
fn as_section(s: &PluginSection) -> Option<Section> {
    match &s.data {
        SectionData::Loaded { bytes, .. } => Some(Section {
            schema: s.schema,
            bytes: bytes.to_vec(),
        }),
        SectionData::Damaged { .. } => None,
    }
}

/// Länge eines geladenen Abschnitts; ein beschädigter zählt nicht (wie
/// `planora_feature::Document::set_plugin_section`).
fn loaded_len(s: &PluginSection) -> u64 {
    match &s.data {
        SectionData::Loaded { bytes, .. } => bytes.len() as u64,
        SectionData::Damaged { .. } => 0,
    }
}

/// Summe der anderen Abschnitte wie bei [`planora_feature::Document::set_plugin_section`]
/// (nur geladene zählen; die Größe eines beschädigten ist nicht vertrauenswürdig). Passt ein
/// Abschnitt von `id` mit `len` Bytes dazu?
fn fits(sections: &Sections, id: &str, len: u64) -> Result<(), String> {
    if len > MAX_SECTION_BYTES {
        return Err(tr!("feature-plugin-section-too-big", id = id.to_string()));
    }
    let others: u64 = sections
        .iter()
        .filter(|(k, _)| k.as_str() != id)
        .map(|(_, v)| loaded_len(v))
        .sum();
    if others.saturating_add(len) > MAX_SECTIONS_TOTAL_BYTES {
        return Err(tr!("feature-plugin-total-too-big"));
    }
    Ok(())
}

impl Bridge {
    /// Die offene Transaktion von `plugin`.
    fn open_mut(&mut self, plugin: &str) -> Result<&mut Open, String> {
        self.open
            .get_mut(plugin)
            .ok_or_else(|| tr!("plugin-transaction-not-open"))
    }

    /// Darf `plugin` seinen Abschnitt im aktiven Tab ändern? Nein, wenn die Umstellung aussteht
    /// oder er beschädigt oder nur lesbar ist.
    fn writable(&self, plugin: &str) -> Result<(), String> {
        let Some(active) = &self.active else {
            return Ok(());
        };
        if active.pending.contains(plugin) {
            return Err(tr!("plugin-doc-upgrade-pending", name = plugin.to_string()));
        }
        let Some(s) = active.sections.get(plugin) else {
            return Ok(());
        };
        if matches!(s.data, SectionData::Damaged { .. }) {
            Err(tr!("plugin-doc-damaged", name = plugin.to_string()))
        } else if s.read_only {
            Err(tr!("plugin-doc-read-only"))
        } else {
            Ok(())
        }
    }
}

/// Die offene Transaktion von `plugin` mit Platz für eine weitere Körper-Änderung (höchstens
/// [`MAX_BODY_OPS`] je Schritt, sonst `too-many-bodies`).
fn body_room<'a>(b: &'a mut Bridge, plugin: &str) -> Result<&'a mut Open, String> {
    let open = b.open_mut(plugin)?;
    if open.bodies.len() >= MAX_BODY_OPS {
        return Err(codes::TOO_MANY_BODIES.to_string());
    }
    Ok(open)
}

/// Darf `plugin` den Körper `body` ersetzen (`remove == false`) oder entfernen, nach den
/// Änderungen `ops` desselben Schritts? Ein `insert` aus `ops` ja; sonst muss er ein
/// Plug-in-Körper des Tabs sein (`unknown-body`), `plugin` gehören (`not-owner`) und zum Entfernen
/// frei von Features des Nutzers sein (`in-use: …`). Im Schritt schon entfernt ist er unbekannt.
fn check_target(
    targets: &[BodyTarget],
    ops: &[PluginBodyOp],
    plugin: &str,
    body: u64,
    remove: bool,
) -> Result<(), String> {
    let mut inserted = false;
    for op in ops {
        match op {
            PluginBodyOp::Remove { id } if id.0 == body => {
                return Err(codes::UNKNOWN_BODY.to_string());
            }
            PluginBodyOp::Insert { id, .. } if id.0 == body => inserted = true,
            _ => {}
        }
    }
    if inserted {
        return Ok(());
    }
    let Some(t) = targets.iter().find(|t| t.id == body) else {
        return Err(codes::UNKNOWN_BODY.to_string());
    };
    if t.owner != plugin {
        return Err(codes::NOT_OWNER.to_string());
    }
    match &t.in_use {
        Some(e) if remove => Err(e.clone()),
        _ => Ok(()),
    }
}

/// Wie [`body_room`] für `replace` und `remove` von `body` ([`check_target`]).
fn own_target<'a>(
    b: &'a mut Bridge,
    plugin: &str,
    body: u64,
    remove: bool,
) -> Result<&'a mut Open, String> {
    let targets = b
        .active
        .as_ref()
        .map(|a| a.plugin_bodies.clone())
        .unwrap_or_default();
    let open = body_room(b, plugin)?;
    check_target(&targets, &open.bodies, plugin, body, remove)?;
    Ok(open)
}

/// Die STEP-Formen, die die Änderungen `ops` (und `extra`) neu bringen.
fn new_shapes(ops: &[PluginBodyOp], extra: Option<&NewRecipe>) -> Vec<Arc<StepShape>> {
    ops.iter()
        .filter_map(|op| match op {
            PluginBodyOp::Insert { body, .. } | PluginBodyOp::Replace { body, .. } => {
                Some(&body.recipe)
            }
            PluginBodyOp::Remove { .. } => None,
        })
        .chain(extra)
        .filter_map(recipe_shape)
        .collect()
}

/// Summengrenze der STEP-Texte für die Änderungen von `plugin` und `extra` gegen die Tabelle
/// des Tabs (`invalid-recipe: …`, wie beim Anlegen).
fn step_room(b: &Bridge, plugin: &str, extra: Option<&NewRecipe>) -> Result<(), String> {
    let known = b.active.as_ref().map_or(&[][..], |a| &a.step_shapes[..]);
    let ops = b.open.get(plugin).map_or(&[][..], |o| &o.bodies[..]);
    check_step_total(known, &new_shapes(ops, extra)).map_err(crate::plugin_bodies::refusal)
}

/// Summengrenze der Plug-in-Netze im Dokument für die Änderungen des offenen Schritts von
/// `plugin` und die neue `op` (`step-too-large: …`, wie beim Anlegen).
fn mesh_room(b: &Bridge, plugin: &str, op: &PluginBodyOp) -> Result<(), String> {
    let Some(active) = b.active.as_ref() else {
        return Ok(());
    };
    let open = b.open.get(plugin).map_or(&[][..], |o| &o.bodies[..]);
    check_mesh_total(&active.mesh_table, open.iter().chain(std::iter::once(op)))
}

impl DocServices {
    /// Legt einen schon geprüften Körper (`check_body`/`check_compound_body`) im offenen
    /// Schritt an: Platz, Byte-Budget und Netze erneut unter der Sperre geprüft.
    fn insert_checked(
        &mut self,
        plugin: &str,
        name: String,
        body: NewPluginBody,
    ) -> Result<u64, String> {
        let mut b = lock(&self.shared);
        body_room(&mut b, plugin)?;
        step_room(&b, plugin, Some(&body.recipe))?;
        let open = body_room(&mut b, plugin)?;
        let id = open.first_id.saturating_add(open.inserts());
        let op = PluginBodyOp::Insert {
            id: FeatureId(id),
            name,
            body,
        };
        mesh_room(&b, plugin, &op)?;
        body_room(&mut b, plugin)?.bodies.push(op);
        Ok(id)
    }

    /// Ersetzt den eigenen Körper `body` durch einen schon geprüften (einfach oder Verbund, in
    /// beide Richtungen): das Feature bleibt dasselbe.
    fn replace_checked(
        &mut self,
        plugin: &str,
        body: u64,
        name: String,
        new: NewPluginBody,
    ) -> Result<(), String> {
        let mut b = lock(&self.shared);
        own_target(&mut b, plugin, body, false)?;
        step_room(&b, plugin, Some(&new.recipe))?;
        let op = PluginBodyOp::Replace {
            id: FeatureId(body),
            name,
            body: new,
        };
        mesh_room(&b, plugin, &op)?;
        own_target(&mut b, plugin, body, false)?.bodies.push(op);
        Ok(())
    }

    /// Prüft und baut einen Verbund-Körper mit der Abbruchmarke; danach gilt die Marke als
    /// verbraucht (ein später gesetztes Abbrechen trifft erst den nächsten Bau).
    fn check_compound(
        &mut self,
        recipe: CompoundRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(String, NewPluginBody), String> {
        // Vor der harten Frist des Aufrufs endet der Bau mit `cancelled` statt an der Frist.
        let until = self.until.take();
        let checked = with_build_deadline(&self.build_cancel, until, || {
            crate::plugin_bodies::check_compound_body(
                recipe,
                props,
                params,
                Some(&self.build_cancel),
            )
        });
        self.build_cancel.store(false, Ordering::Relaxed);
        checked
    }

    /// Die harte Frist des laufenden Aufrufs ([`HostServices::model_deadline`]) als Abfrage für
    /// die Rechnung; sie gilt nur für die eine Abfrage (danach ist sie verbraucht).
    fn take_deadline(&mut self) -> impl Fn() -> bool + use<> {
        let until = self.until.take();
        move || until.is_some_and(|t| std::time::Instant::now() >= t)
    }
}

impl HostServices for DocServices {
    /// `fs-folder` ([`crate::plugin_files`]), `model-read` ([`crate::plugin_model`]) und
    /// `model-write` ([`crate::plugin_bodies`]) setzt das Programm um.
    fn offers(&self, right: Right) -> bool {
        matches!(
            right,
            Right::FsFolder | Right::ModelRead | Right::ModelWrite
        )
    }

    fn model_sketches(&mut self, _plugin: &str) -> Result<Vec<SketchInfo>, String> {
        let cancel = self.take_deadline();
        lock(&self.shared).model.sketches(&cancel)
    }

    fn canvas(&mut self, plugin: &str, call: CanvasCall) -> Result<(), String> {
        self.canvas.apply(plugin, call)
    }

    fn model_profiles(&mut self, _plugin: &str, sketch: u64) -> Result<Vec<Profile>, String> {
        let cancel = self.take_deadline();
        lock(&self.shared).model.profiles(sketch, &cancel)
    }

    fn model_profile(
        &mut self,
        _plugin: &str,
        sketch: u64,
        key: &str,
    ) -> Result<Option<Profile>, String> {
        let cancel = self.take_deadline();
        lock(&self.shared).model.profile(sketch, key, &cancel)
    }

    fn model_bodies(&mut self, _plugin: &str) -> Result<Vec<BodyInfo>, String> {
        let cancel = self.take_deadline();
        let mut b = lock(&self.shared);
        if !b.model.has_document() {
            return Err(tr!("plugin-doc-none"));
        }
        b.model.bodies(&cancel)
    }

    fn model_deadline(&mut self, _plugin: &str, until: std::time::Instant) {
        self.until = Some(until);
    }

    fn model_distance(&mut self, _plugin: &str, a: u64, b: u64) -> Result<f64, String> {
        let cancel = self.take_deadline();
        let mut g = lock(&self.shared);
        if !g.model.has_document() {
            return Err(tr!("plugin-doc-none"));
        }
        g.model.distance(a, b, &cancel)
    }

    fn model_interference(&mut self, _plugin: &str, a: u64, b: u64) -> Result<f64, String> {
        let cancel = self.take_deadline();
        let mut g = lock(&self.shared);
        if !g.model.has_document() {
            return Err(tr!("plugin-doc-none"));
        }
        g.model.interference(a, b, &cancel)
    }

    fn model_highlight(&mut self, plugin: &str, bodies: Vec<u64>) {
        let mut b = lock(&self.shared);
        let Some(tab) = b.active.as_ref().map(|a| a.tab) else {
            return;
        };
        if b.highlight_tab != Some(tab) {
            b.highlight.clear();
            b.highlight_tab = Some(tab);
        }
        // Unbekannte Kennungen fallen weg.
        let mut ids: Vec<FeatureId> = bodies
            .into_iter()
            .filter(|id| b.model.has_body(*id))
            .map(FeatureId)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            b.highlight.remove(plugin);
        } else {
            b.highlight.insert(plugin.to_string(), ids);
        }
    }

    fn document_get(&mut self, plugin: &str) -> Option<Section> {
        let b = lock(&self.shared);
        let active = b.active.as_ref()?;
        if let Some(open) = b.open.get(plugin)
            && open.tab == active.tab
            && let Some(change) = &open.change
        {
            return change.as_ref().and_then(as_section);
        }
        if active.pending.contains(plugin) {
            return None;
        }
        active.sections.get(plugin).and_then(|s| as_section(s))
    }

    fn document_state(&mut self, plugin: &str) -> Option<DocState> {
        let b = lock(&self.shared);
        let active = b.active.as_ref()?;
        Some(DocState {
            doc: active.tab,
            section: active.section_revs.get(plugin).copied().unwrap_or(0),
            model: active.model_rev,
        })
    }

    fn document_begin(
        &mut self,
        plugin: &str,
        label_key: &str,
        label: &str,
        long: bool,
    ) -> Result<(), String> {
        let mut b = lock(&self.shared);
        if b.open.contains_key(plugin) {
            return Err(planora_plugin_host::TRANSACTION_OPEN.to_string());
        }
        let Some(active) = &b.active else {
            return Err(tr!("plugin-doc-none"));
        };
        if let Some(why) = active.block_for(plugin) {
            return Err(why.clone());
        }
        let (tab, first_id) = (active.tab, active.next_id);
        b.open.insert(
            plugin.to_string(),
            Open {
                tab,
                label: label.to_string(),
                change: None,
                long,
                bodies: Vec::new(),
                first_id,
                label_key_empty: label_key.is_empty(),
            },
        );
        Ok(())
    }

    fn document_set(&mut self, plugin: &str, section: Section) -> Result<(), String> {
        let mut b = lock(&self.shared);
        b.open_mut(plugin)?;
        b.writable(plugin)?;
        if let Some(active) = &b.active {
            fits(&active.sections, plugin, section.bytes.len() as u64)?;
        }
        let s = PluginSection::new(section.schema, section.bytes);
        b.open_mut(plugin)?.change = Some(Some(s));
        Ok(())
    }

    fn document_remove(&mut self, plugin: &str) -> Result<(), String> {
        let mut b = lock(&self.shared);
        b.open_mut(plugin)?;
        b.writable(plugin)?;
        b.open_mut(plugin)?.change = Some(None);
        Ok(())
    }

    fn document_commit(&mut self, plugin: &str) -> Result<(), String> {
        let mut b = lock(&self.shared);
        let open = b
            .open
            .remove(plugin)
            .ok_or_else(|| tr!("plugin-transaction-not-open"))?;
        let Some(active) = b.active.as_mut().filter(|a| a.tab == open.tab) else {
            // Tab gewechselt oder geschlossen: nichts wird geändert (Spec).
            return Err(tr!("plugin-doc-tab-changed"));
        };
        if let Some(why) = active.block_for(plugin) {
            return Err(why.clone());
        }
        if open.inserts() > 0 && active.next_id != open.first_id {
            // Seit `begin` kam ein Feature dazu: Die reservierten Kennungen stimmen nicht mehr,
            // nichts wird angelegt.
            return Err(codes::DOCUMENT_CHANGED.to_string());
        }
        if open.change.is_none() && open.bodies.is_empty() {
            return Ok(());
        }
        // Was seit `insert`/`replace`/`remove` am Dokument geschah (der Nutzer löscht das Ziel,
        // hängt ein Feature daran), lehnt `commit` hier ab, bevor etwas angelegt wird.
        for (i, op) in open.bodies.iter().enumerate() {
            let (id, remove) = match op {
                PluginBodyOp::Replace { id, .. } => (id.0, false),
                PluginBodyOp::Remove { id } => (id.0, true),
                PluginBodyOp::Insert { .. } => continue,
            };
            check_target(&active.plugin_bodies, &open.bodies[..i], plugin, id, remove)?;
        }
        let fresh = new_shapes(&open.bodies, None);
        check_step_total(&active.step_shapes, &fresh).map_err(crate::plugin_bodies::refusal)?;
        check_mesh_total(&active.mesh_table, &open.bodies)?;
        // Der Stand gilt sofort, auch bevor der Arbeitsbereich den Schritt anlegt
        // ([`apply_commits`]); der Tab zählt dort gleich (nur bei geändertem Abschnitt), und das
        // nächste `publish` übernimmt dann seine Zähler.
        let mut changed = !open.bodies.is_empty();
        if let Some(section) = &open.change {
            let differs = active.sections.get(plugin).map(|s| &**s) != section.as_ref();
            match section {
                Some(s) => active
                    .sections
                    .insert(plugin.to_string(), Arc::new(s.clone())),
                None => active.sections.remove(plugin),
            };
            if differs {
                *Arc::make_mut(&mut active.section_revs)
                    .entry(plugin.to_string())
                    .or_insert(0) += 1;
                changed = true;
            }
        }
        if changed {
            active.model_rev += 1;
        }
        // Die Körper eines nächsten Schritts im selben Aufruf bekommen Kennungen hinter diesen.
        active.next_id += open.inserts();
        for op in &open.bodies {
            match op {
                PluginBodyOp::Insert { id, .. } => active.plugin_bodies.push(BodyTarget {
                    id: id.0,
                    owner: plugin.to_string(),
                    in_use: None,
                }),
                PluginBodyOp::Remove { id } => active.plugin_bodies.retain(|t| t.id != id.0),
                PluginBodyOp::Replace { .. } => {}
            }
        }
        // Eine Form, die die Tabelle schon kennt, kommt nicht doppelt hinein (T6).
        planora_feature::merge_step_shapes(&mut active.step_shapes, fresh);
        apply_mesh_effects(&mut active.mesh_table, &open.bodies);
        b.done.push(Commit {
            tab: open.tab,
            plugin: plugin.to_string(),
            label: open.label,
            section: open.change,
            bodies: open.bodies,
            label_key_empty: open.label_key_empty,
        });
        Ok(())
    }

    fn document_rollback(&mut self, plugin: &str) {
        // Die Körper des Schritts liegen in `Open` und verfallen mit ihm.
        lock(&self.shared).open.remove(plugin);
    }

    fn bodies_insert(
        &mut self,
        plugin: &str,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<u64, String> {
        body_room(&mut lock(&self.shared), plugin)?;
        // Gebaut wird ohne Sperre (STEP lesen kann dauern).
        let (name, body) = crate::plugin_bodies::check_body(recipe, props, params)?;
        self.insert_checked(plugin, name, body)
    }

    fn bodies_replace(
        &mut self,
        plugin: &str,
        body: u64,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(), String> {
        own_target(&mut lock(&self.shared), plugin, body, false)?;
        let (name, new) = crate::plugin_bodies::check_body(recipe, props, params)?;
        self.replace_checked(plugin, body, name, new)
    }

    fn bodies_insert_compound(
        &mut self,
        plugin: &str,
        recipe: CompoundRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<u64, String> {
        body_room(&mut lock(&self.shared), plugin)?;
        // Gebaut wird ohne Sperre (ein Verbund kann dauern).
        let (name, body) = self.check_compound(recipe, props, params)?;
        self.insert_checked(plugin, name, body)
    }

    fn bodies_replace_compound(
        &mut self,
        plugin: &str,
        body: u64,
        recipe: CompoundRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(), String> {
        own_target(&mut lock(&self.shared), plugin, body, false)?;
        let (name, new) = self.check_compound(recipe, props, params)?;
        self.replace_checked(plugin, body, name, new)
    }

    fn bodies_remove(&mut self, plugin: &str, body: u64) -> Result<(), String> {
        let mut b = lock(&self.shared);
        own_target(&mut b, plugin, body, true)?
            .bodies
            .push(PluginBodyOp::Remove {
                id: FeatureId(body),
            });
        Ok(())
    }

    fn bodies_own(&mut self, plugin: &str) -> Result<Vec<BodyInfo>, String> {
        let b = lock(&self.shared);
        let active = b.active.as_ref().ok_or_else(|| tr!("plugin-doc-none"))?;
        Ok(active
            .own
            .iter()
            .filter(|i| i.owner.as_deref() == Some(plugin))
            .cloned()
            .collect())
    }

    fn files_read(&mut self, plugin: &str, handle: u64) -> Result<Vec<u8>, String> {
        self.files.read(plugin, handle)
    }

    fn files_write(&mut self, plugin: &str, handle: u64, bytes: &[u8]) -> Result<(), String> {
        self.files.write(plugin, handle, bytes)
    }

    fn folder_list(&mut self, plugin: &str, rel: &str) -> Result<Vec<String>, String> {
        self.files.folder_list(plugin, rel)
    }

    fn folder_read(&mut self, plugin: &str, rel: &str) -> Result<Vec<u8>, String> {
        self.files.folder_read(plugin, rel)
    }

    fn folder_write(&mut self, plugin: &str, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.files.folder_write(plugin, rel, bytes)
    }

    fn files_size(&mut self, plugin: &str, handle: u64) -> Result<u64, String> {
        self.files.size(plugin, handle)
    }

    fn files_read_at(
        &mut self,
        plugin: &str,
        handle: u64,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>, String> {
        self.files.read_at(plugin, handle, offset, len)
    }

    fn files_append(&mut self, plugin: &str, handle: u64, bytes: &[u8]) -> Result<(), String> {
        self.files.append(plugin, handle, bytes)
    }

    fn files_finish(&mut self, plugin: &str, handle: u64) -> Result<(), String> {
        self.files.finish(plugin, handle)
    }

    fn files_abort(&mut self, plugin: &str, handle: u64) {
        self.files.abort(plugin, handle);
    }

    fn folder_size(&mut self, plugin: &str, rel: &str) -> Result<u64, String> {
        self.files.folder_size(plugin, rel)
    }

    fn folder_read_at(
        &mut self,
        plugin: &str,
        rel: &str,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>, String> {
        self.files.folder_read_at(plugin, rel, offset, len)
    }

    fn folder_append(&mut self, plugin: &str, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.files.folder_append(plugin, rel, bytes)
    }

    fn folder_finish(&mut self, plugin: &str, rel: &str) -> Result<(), String> {
        self.files.folder_finish(plugin, rel)
    }

    fn folder_abort(&mut self, plugin: &str, rel: &str) {
        self.files.folder_abort(plugin, rel);
    }

    fn chunk_instance(&mut self, plugin: &str, generation: u64) {
        self.files.chunk_instance(plugin, generation);
    }
}

/// Legt den aktiven Tab für die Dienste bereit (vor jedem Aufruf der Plug-ins und nach jedem
/// Wechsel des Tabs). Offene Transaktionen bleiben; ihr `commit` scheitert, wenn ihr Tab nicht
/// mehr der aktive ist. Lange Schritte eines verlassenen Tabs oder bei offener Skizze verwirft es
/// vorher ([`cancel_long_steps`]).
pub fn publish(ws: &mut Workspace) {
    let tab = ws.active_tab().id;
    publish_tab(ws, tab);
}

/// Wie [`publish`] für den Tab `tab` (die Ereignisse der Fläche eines anderen Tabs,
/// [`crate::plugin_canvas::deliver`]): Dienste und Fläche gelten diesem Tab, bis wieder
/// [`publish`] läuft. Einen geschlossenen Tab gibt es nicht mehr; dann der aktive. Vorher
/// verwirft es lange Schritte, die nicht mehr zum aktiven, änderbaren Tab gehören
/// ([`cancel_stale_long_steps`]); das Plug-in bekommt `step-cancelled` statt eines Fehlers bei
/// `commit`.
pub fn publish_tab(ws: &mut Workspace, tab: u64) {
    cancel_stale_long_steps(ws);
    let i = ws.tab_index(tab).unwrap_or(ws.active);
    ws.tabs[i].sync_rev();
    let tab = &ws.tabs[i];
    let doc = &tab.state.document;
    let write = crate::plugin_model::wanted_right(&ws.plugins.host, Right::ModelWrite);
    let key = (tab.model_rev, doc.edit_count(), write);
    let pd = &mut ws.plugins.document;
    // Geschlossene Tabs fallen aus dem Zwischenspeicher.
    pd.tab_bodies
        .retain(|t, _| ws.tabs.iter().any(|tab| tab.id == *t));
    let fresh = pd.tab_bodies.get(&tab.id).is_some_and(|c| c.key == key);
    if !fresh {
        pd.body_scans += 1;
        let plugin_bodies: Vec<BodyTarget> = doc
            .plugin_bodies()
            .into_iter()
            .filter(|(id, _)| doc.plugin_body_stands(*id))
            .map(|(id, b)| BodyTarget {
                id: id.0,
                owner: b.owner.clone(),
                in_use: doc.plugin_body_in_use(id),
            })
            .collect();
        let own = if write {
            own_infos(
                &mut pd.own_cache,
                tab.id,
                doc,
                &plugin_bodies,
                tab.state
                    .edit_marker
                    .map(|_| (doc.marker(), tab.state.edit_return_marker())),
            )
        } else {
            Vec::new()
        };
        // Hat der Nutzer Körper eines Plug-ins gelöscht, umbenannt oder zurückgeholt, ist dessen
        // Baum veraltet.
        if let Some(old) = pd.tab_bodies.get(&tab.id) {
            let before = body_names(&old.plugin_bodies, &old.own);
            let now = body_names(&plugin_bodies, &own);
            let owners: std::collections::BTreeSet<&str> = before
                .symmetric_difference(&now)
                .map(|(o, ..)| *o)
                .collect();
            for owner in owners {
                pd.tree.invalidate(tab.id, owner);
            }
        }
        pd.tab_bodies.insert(
            tab.id,
            TabBodies {
                key,
                plugin_bodies,
                own,
                step_shapes: doc.step_shape_table(),
                mesh_table: doc.plugin_mesh_table(),
            },
        );
    }
    let cached = &pd.tab_bodies[&tab.id];
    let (plugin_bodies, own, step_shapes, mesh_table) = (
        cached.plugin_bodies.clone(),
        cached.own.clone(),
        cached.step_shapes.clone(),
        cached.mesh_table.clone(),
    );
    let active = Active {
        tab: tab.id,
        sections: doc.plugin_sections().clone(),
        pending: tab.plugin_pending.clone(),
        blocked: tab.plugin_block_base(),
        editing: tab.edit_block(None).map(|why| (why, tab.edit_owner())),
        model_rev: tab.model_rev,
        section_revs: Arc::clone(&tab.section_revs),
        next_id: doc.next_id(),
        plugin_bodies,
        step_shapes,
        mesh_table,
        own,
    };
    ws.plugins.document.canvas.set_active_tab(tab.id);
    let wanted = crate::plugin_model::wanted(&ws.plugins.host);
    let mut b = lock(&ws.plugins.document.shared);
    b.active = Some(active);
    // Das Modell nur abgleichen, wenn ein laufendes Plug-in `model-read` verlangt.
    if wanted {
        b.model.refresh(tab.id, &tab.state.document);
    } else {
        b.model.clear();
    }
}

/// Besitzer, Kennung und Name der Plug-in-Körper eines Tabs.
fn body_names<'a>(
    bodies: &'a [BodyTarget],
    own: &'a [BodyInfo],
) -> std::collections::BTreeSet<(&'a str, u64, Option<&'a str>)> {
    bodies
        .iter()
        .map(|b| {
            let name = own.iter().find(|i| i.id == b.id).map(|i| i.name.as_str());
            (b.owner.as_str(), b.id, name)
        })
        .collect()
}

/// Die Angaben für `bodies.own` im Tab `tab`: die sichtbaren Körper aus `bodies`
/// ([`crate::plugin_bodies::body_info`]). Hülle und Volumen kommen aus `cache`, solange sich die
/// Ergebnisstände ihrer Körper nicht geändert haben; Einträge anderer Körper des Tabs fallen weg.
/// Während einer Bearbeitung mit Markersprung (Spec §4.10) gelten Körper, die nur wegen des
/// Sprungs unberechnet sind (Index im Bereich `skipped`: ab dem vorübergehenden Marker bis vor den
/// Marker der Rückkehr), weiter mit ihren gemerkten Angaben. Ein Plug-in, das seine Liste mit
/// `bodies.own` abgleicht, verlöre sie sonst beim Bestätigen.
fn own_infos(
    cache: &mut OwnCache,
    tab: u64,
    doc: &planora_feature::Document,
    bodies: &[BodyTarget],
    skipped: Option<(usize, usize)>,
) -> Vec<BodyInfo> {
    cache.retain(|(t, id), _| *t != tab || bodies.iter().any(|b| b.id == *id));
    let mut out = Vec::new();
    for BodyTarget { id, .. } in bodies {
        let creator = FeatureId(*id);
        let key: Vec<(u64, u64)> = doc
            .bodies_of_creator(creator)
            .into_iter()
            .map(|r| (r.feature.0, doc.result_version(r.feature)))
            .collect();
        let name = doc.feature(creator).map(|f| f.name.clone());
        let jumped_over = skipped.is_some_and(|(from, to)| {
            doc.index_of(creator)
                .is_some_and(|i| (from..to).contains(&i))
        });
        let cached = cache
            .get(&(tab, *id))
            .filter(|(k, _)| *k == key)
            .map(|(_, info)| info.clone());
        let info = match cached {
            Some(info) => Some(info),
            None => {
                let info = crate::plugin_bodies::body_info(doc, creator);
                match &info {
                    Some(i) => {
                        cache.insert((tab, *id), (key, i.clone()));
                    }
                    None if jumped_over => {}
                    None => {
                        cache.remove(&(tab, *id));
                    }
                }
                info.or_else(|| {
                    jumped_over
                        .then(|| cache.get(&(tab, *id)).map(|(_, i)| i.clone()))
                        .flatten()
                })
            }
        };
        if let (Some(mut info), Some(name)) = (info, name) {
            info.name = name;
            out.push(info);
        }
    }
    out
}

/// Macht aus jedem übernommenen `commit` genau einen Rückgängig-Schritt im Tab aus `begin`,
/// benannt mit dem Namen aus `begin` (während des Aufrufs übersetzt). Ist der Tab inzwischen
/// fort, entfällt der Schritt; scheitert er, steht der Grund in der Statuszeile des Tabs.
pub fn apply_commits(ws: &mut Workspace) {
    let done = std::mem::take(&mut lock(&ws.plugins.document.shared).done);
    if done.is_empty() {
        return;
    }
    for c in done {
        let Some(i) = ws.tab_index(c.tab) else {
            continue;
        };
        let owner_name = installed_entry(&ws.plugins.host, &c.plugin)
            .and_then(|e| e.active.or(Some(0)).and_then(|a| e.found.get(a)))
            .map_or_else(|| c.plugin.clone(), |f| f.manifest.name.clone());
        let tab = &mut ws.tabs[i];
        let label = step_label(&tab.state.document, &c);
        // Ob der Schritt entstand, sagt der Tab selbst: `model_rev` taugt nicht, denn auch eine
        // offene Änderung, die dem Commit vorausgeht, wird dabei zum eigenen Schritt und zählt.
        let counted =
            match tab.apply_plugin_commit(&c.plugin, &owner_name, c.section, c.bodies, label) {
                Ok(counted) => counted,
                Err(e) => {
                    tab.state.message = Some(e);
                    false
                }
            };
        if !counted {
            // Der Dienst hat den Commit schon gezählt, der Tab nicht: nachzählen.
            tab.count_lost_commit(&c.plugin);
        }
        // Das Ergebnis des Plug-ins bestätigt das Bearbeiten seines Körpers: Der Marker kehrt
        // zurück (Spec §4.10, Ruling F2). Der Schritt trägt schon `m0`.
        if tab.edit_owner().as_deref() == Some(c.plugin.as_str()) {
            tab.state.end_edit_marker();
        }
        // Der Baum hängt vom Abschnitt ab: neu abfragen.
        ws.plugins.document.tree.invalidate(c.tab, &c.plugin);
    }
    publish(ws);
}

/// Der Name des Schritts: der aus `begin`; ohne `label-key` und bei genau einem `replace`
/// „<Name> bearbeiten“ (wie Fusion „Extrusion1 bearbeiten“) mit dem Namen des Körpers.
fn step_label(doc: &planora_feature::Document, c: &Commit) -> String {
    if c.label_key_empty
        && let [PluginBodyOp::Replace { id, name, .. }] = c.bodies.as_slice()
    {
        // Ein vom Nutzer gesetzter Name bleibt beim Ersetzen (Festlegung 4).
        let keeps = doc.plugin_body(*id).is_some_and(|b| b.user_set.name);
        let name = match doc.feature(*id) {
            Some(f) if keeps => f.name.clone(),
            _ => name.clone(),
        };
        return tr!("plugin-body-edit-step", name = name);
    }
    c.label.clone()
}

/// Führt einen Befehl eines Plug-ins aus (wie das Menü „Zusatzmodule“): vorher den aktiven Tab
/// bereitlegen, danach die Schritte anlegen. `ctx` nennt Arbeitsbereich und Ziel des Aufrufs;
/// der Aufruf wechselt keinen Arbeitsbereich.
pub fn run_command_in(ws: &mut Workspace, plugin: &str, command: &str, ctx: CommandContext) {
    // Ein anderer Befehl beendet ein laufendes Werkzeug zuerst (Werkzeugwechsel wie in Fusion).
    let tab = ws.active_tab().id;
    crate::plugin_canvas::end_tools(ws, tab, ToolEnd::Switched);
    crate::plugin_canvas::deliver(ws);
    publish(ws);
    ws.plugins.host.run_command_in(plugin, command, ctx);
    apply_commits(ws);
}

/// Wie [`run_command_in`] ohne Arbeitsbereich und Ziel.
pub fn run_command(ws: &mut Workspace, plugin: &str, command: &str) {
    run_command_in(
        ws,
        plugin,
        command,
        CommandContext {
            workspace: None,
            target: None,
        },
    );
}

/// Gibt die Hervorhebung der Plug-ins an die Tabs weiter: Einträge beendeter Plug-ins und die eines
/// anderen als des aktiven Tabs fallen weg; der aktive Tab zeigt die Vereinigung der übrigen, die
/// anderen Tabs nichts. Die Ansicht baut sich nur bei einer Änderung neu auf.
fn apply_highlight(ws: &mut Workspace) {
    let running = running(&ws.plugins.host);
    let active = ws.active_tab().id;
    let union: Vec<FeatureId> = {
        let mut b = lock(&ws.plugins.document.shared);
        b.highlight.retain(|id, _| running.contains(id));
        if b.highlight_tab != Some(active) {
            b.highlight.clear();
            b.highlight_tab = Some(active);
        }
        let mut all: Vec<FeatureId> = b.highlight.values().flatten().copied().collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    for tab in &mut ws.tabs {
        let want = if tab.id == active {
            union.clone()
        } else {
            Vec::new()
        };
        if tab.state.plugin_highlight != want {
            tab.state.plugin_highlight = want;
            tab.state.rebuild_scene();
        }
    }
}

/// Läuft das Plug-in?
fn is_running(host: &PluginHost, id: &str) -> bool {
    host.entries()
        .iter()
        .any(|e| e.id == id && e.state == EntryState::Running)
}

/// Die Kennungen der laufenden Plug-ins.
fn running(host: &PluginHost) -> Vec<String> {
    host.entries()
        .iter()
        .filter(|e| e.state == EntryState::Running)
        .map(|e| e.id.clone())
        .collect()
}

/// Liefert `on-document(recovered)` an Plug-ins, die nach „Neu starten“ eines Ausfalls wieder
/// laufen, wenn ein Dokument offen ist (vor jedem anderen Dokument-Ereignis). Ohne Dokument
/// verfällt der Merker.
pub fn deliver_recovered(ws: &mut Workspace) {
    let ids = ws.plugins.host.take_recovered();
    if ws.tabs.is_empty() {
        return;
    }
    for id in ids {
        ws.plugins
            .host
            .deliver_document_event(&id, DocumentEvent::Recovered);
    }
}

/// Ein Durchgang je Bild (vor und nach [`crate::plugins::Plugins::frame`]): Schritte anlegen,
/// ausstehende Umstellungen nachholen (auch die nach einem Update des Plug-ins bei offenem
/// Dokument), den aktiven Tab bereitlegen, `recovered` an Plug-ins zustellen, die nach einem
/// Ausfall wieder laufen ([`deliver_recovered`]), Ereignisse zustellen
/// (`opened`/`closed` und `switched` an alle laufenden Plug-ins, `changed-by-undo` an das
/// betroffene, wenn es läuft; `step-cancelled` an Plug-ins, deren langer Schritt verworfen
/// wurde ([`cancel_long_steps`]); vorher endet ein laufendes Werkzeug der Zeichenfläche nach
/// Rückgängig oder Tab-Wechsel mit `tool-ended(cancelled)`), die Baumknoten des aktiven Tabs
/// auffrischen und einen Wunsch „Daten entfernen …“ zur Rückfrage machen.
pub fn sync(ws: &mut Workspace) {
    apply_commits(ws);
    crate::plugin_canvas::sync_areas(ws);
    upgrade_pending(ws);
    publish(ws);
    apply_highlight(ws);
    deliver_recovered(ws);
    let active = ws.active_tab().id;
    let mut events = std::mem::take(&mut ws.plugins.document.events);
    let seen = ws.plugins.document.seen_tab.replace(active);
    // Öffnen und Schließen wechseln den Tab mit; dann zählt nur ihr eigenes Ereignis.
    if events.is_empty() && seen.is_some_and(|t| t != active) {
        events.push(DocumentEvent::Switched);
    }
    // Rückgängig, Wiederholen und ein Tab-Wechsel beenden ein laufendes Werkzeug ohne Ergebnis,
    // bevor `on-document` zugestellt wird.
    if let Some(old) = seen.filter(|t| *t != active) {
        crate::plugin_canvas::end_tools(ws, old, ToolEnd::Cancelled);
    }
    let jumped: Vec<u64> = ws
        .tabs
        .iter_mut()
        .filter_map(|t| std::mem::take(&mut t.history_jumped).then_some(t.id))
        .collect();
    for tab in jumped {
        crate::plugin_canvas::end_tools(ws, tab, ToolEnd::Cancelled);
    }
    crate::plugin_canvas::deliver(ws);
    if !events.is_empty() {
        // Öffnen, Schließen, Wechsel: die Plug-ins lesen das Dokument neu, ihr Baum auch.
        ws.plugins.document.tree.invalidate_tab(active);
        let ids = running(&ws.plugins.host);
        for e in events {
            for id in &ids {
                ws.plugins.host.deliver_document_event(id, e);
            }
        }
    }
    // Verworfene lange Schritte nach Öffnen, Schließen und Wechsel, die sie ausgelöst haben.
    for id in std::mem::take(&mut ws.plugins.document.cancelled) {
        if is_running(&ws.plugins.host, &id) {
            ws.plugins
                .host
                .deliver_document_event(&id, DocumentEvent::StepCancelled);
        }
    }
    let mut undone = Vec::new();
    for t in &mut ws.tabs {
        for id in std::mem::take(&mut t.plugin_undone) {
            ws.plugins.document.tree.invalidate(t.id, &id);
            undone.push(id);
        }
    }
    for id in undone {
        if is_running(&ws.plugins.host, &id) {
            ws.plugins
                .host
                .deliver_document_event(&id, DocumentEvent::ChangedByUndo);
        }
    }
    crate::plugin_tree::deliver(ws);
    crate::plugin_tree::refresh(ws);
    crate::plugin_places::deliver(ws);
    crate::plugin_places::refresh(ws);
    crate::plugin_look::refresh_owners(ws);
    take_removal_request(ws);
}

/// Das Schema der Dokument-Daten eines installierten Plug-ins (`document-schema`).
fn target_schema(entry: &PluginEntry) -> Option<u32> {
    entry
        .active
        .or(Some(0))
        .and_then(|a| entry.found.get(a))
        .and_then(|f| f.manifest.document_schema)
}

/// Das installierte Plug-in `id`.
pub(crate) fn installed_entry<'a>(host: &'a PluginHost, id: &str) -> Option<&'a PluginEntry> {
    host.entries()
        .iter()
        .find(|e| e.id == id && !e.found.is_empty())
}

/// Lässt das laufende Plug-in `id` den Abschnitt `section` auf `target` umstellen und prüft das
/// Ergebnis gegen die Grenzen neben den übrigen Abschnitten `sections`.
fn upgrade(
    host: &mut PluginHost,
    id: &str,
    section: &PluginSection,
    target: u32,
    sections: &Sections,
) -> Result<PluginSection, String> {
    let SectionData::Loaded { bytes, .. } = &section.data else {
        return Err(tr!("plugin-doc-damaged", name = id.to_string()));
    };
    let new = host.upgrade_section(id, section.schema, bytes.to_vec())?;
    fits(sections, id, new.len() as u64)?;
    Ok(PluginSection::new(target, new))
}

/// Holt ausstehende Umstellungen in allen Tabs nach, sobald ihr Plug-in läuft. Steht der Tab noch
/// auf dem Stand beim Öffnen, wird dieser ersetzt (Dokument gilt als geändert), sonst entsteht ein
/// eigener Rückgängig-Schritt; danach bekommt das Plug-in `changed-by-undo`. Scheitert das
/// Umstellen, bleibt der Abschnitt nur lesbar (Hinweis in der Statuszeile). Lässt sich der Tab
/// gerade nicht ändern (offene Skizze, …), wird es später versucht.
fn upgrade_pending(ws: &mut Workspace) {
    queue_updated_schemas(ws);
    for i in 0..ws.tabs.len() {
        let ids: Vec<String> = ws.tabs[i].plugin_pending.iter().cloned().collect();
        for id in ids {
            if !is_running(&ws.plugins.host, &id) || ws.tabs[i].plugin_upgrade_waits() {
                continue;
            }
            let tab = &mut ws.tabs[i];
            tab.plugin_pending.remove(&id);
            let Some(entry) = installed_entry(&ws.plugins.host, &id) else {
                continue;
            };
            let name = crate::plugins::entry_name(entry);
            let target = target_schema(entry);
            let sections = tab.state.document.plugin_sections().clone();
            let Some(section) = sections.get(&id).cloned() else {
                continue;
            };
            // Der Abschnitt bleibt gesperrt, wenn er sich nicht umstellen lässt; dann steht der
            // Grund in der Statuszeile (nie eine stille Sperre).
            let Some(target) = target else {
                tab.state.message = Some(tr!("plugin-doc-schema-gone", name = name));
                continue;
            };
            if section.schema > target {
                tab.state.message = Some(tr!("plugin-doc-newer", name = name));
                continue;
            }
            // Gleiches Schema (das Plug-in verlangt nach einem Update nichts Neues): nur die
            // Sperre fällt, die Bytes bleiben.
            // Auch nach einem Update gilt: Der Stand vor dem Schritt „umgestellt“ ist gesperrt.
            if !section.read_only {
                tab.lock_plugin_section(&id, target);
            }
            let result = if section.schema == target {
                match &section.data {
                    SectionData::Loaded { bytes, .. } => {
                        Ok(PluginSection::new(target, bytes.to_vec()))
                    }
                    SectionData::Damaged { .. } => {
                        Err(tr!("plugin-doc-damaged", name = id.clone()))
                    }
                }
            } else {
                upgrade(&mut ws.plugins.host, &id, &section, target, &sections)
            };
            let tab = &mut ws.tabs[i];
            let label = tr!("plugin-doc-upgraded", name = name.clone());
            match result.and_then(|new| tab.apply_plugin_upgrade(&id, new, label)) {
                Ok(()) => {
                    tab.plugin_undone.insert(id);
                }
                Err(e) => {
                    tab.state.message =
                        Some(tr!("plugin-doc-upgrade-failed", name = name, error = e));
                }
            }
        }
    }
}

/// Hat ein laufendes Plug-in nach einem Update ein anderes `document-schema` als beim letzten
/// Durchgang, stehen die älteren Abschnitte in den offenen Tabs zur Umstellung an, wie beim
/// Öffnen ([`prepare_sections`]): [`upgrade_pending`] holt sie nach. Dasselbe gilt bei jedem
/// neuen Start eines Plug-ins (erster Start in der Sitzung, nach Abschalten, Deinstallieren,
/// Ausfall): Gemerkt bleibt das Schema nur, solange das Plug-in läuft. So wird auch ein Abschnitt,
/// der beim Öffnen ohne Sperre blieb (Plug-in fehlte oder war aus), jetzt gesperrt und umgestellt;
/// ein Plug-in bekommt nie alte Bytes ungesperrt. Schon gesperrte bleiben beim neuen Start, wie
/// sie sind.
fn queue_updated_schemas(ws: &mut Workspace) {
    let now: Vec<(String, Option<u32>)> = ws
        .plugins
        .host
        .entries()
        .iter()
        .filter(|e| e.state == EntryState::Running)
        .map(|e| (e.id.clone(), target_schema(e)))
        .collect();
    // Was gerade nicht läuft, zählt beim nächsten Lauf als neuer Start.
    ws.plugins
        .document
        .seen_schemas
        .retain(|id, _| now.iter().any(|(n, _)| n == id));
    for (id, target) in now {
        let before = ws.plugins.document.seen_schemas.insert(id.clone(), target);
        let Some(new) = target else {
            continue;
        };
        if before == Some(target) {
            continue;
        }
        let first = before.is_none();
        for tab in &mut ws.tabs {
            // Auch Bilder im Verlauf, falls der aktuelle Stand den Abschnitt nicht (mehr) hat.
            tab.lock_past_sections(&id, new);
            // Bei einem neuen Start zählen nur ungesperrte Abschnitte: Ein gesperrter ist schon
            // vorgemerkt, beim Öffnen mit Grund gesperrt oder ein Ziel von Rückgängig nach einer
            // Umstellung; ihn umzustellen legte einen Schritt an und löschte den Wiederholen-Stapel.
            // Er bleibt bis zum Neuöffnen gesperrt.
            let older = tab.state.document.plugin_section(&id).is_some_and(|s| {
                matches!(s.data, SectionData::Loaded { .. })
                    && s.schema < new
                    && !(first && s.read_only)
            });
            if older {
                tab.plugin_pending.insert(id.clone());
            }
        }
    }
}

/// Ein Befehl am Knoten eines Plug-ins (Rechtsklick): Kennung im Plug-in und Beschriftung aus
/// der Registrierung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeCommand {
    pub command: String,
    pub label: String,
}

/// Eine Zeile eines Plug-ins im Modellbrowser: die Wurzel eines laufenden Plug-ins (sein
/// Name), darunter seine Knoten aus `tree()` in Anzeigereihenfolge, und die grauen Knoten
/// fehlender Plug-ins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginTreeNode {
    pub plugin: String,
    /// Der Arbeitsbereich, zu dessen Baum der Knoten gehört (`None`: Baum im Modellbrowser).
    pub workspace: Option<String>,
    /// Beschriftung der Zeile (bei einem fehlenden Plug-in „{id} (nicht installiert)“, bei
    /// beschädigten Daten „{Name} (Daten beschädigt)“).
    pub label: String,
    /// Das Plug-in ist nicht installiert oder seine Daten sind beschädigt: grau, Rechtsklick
    /// „Daten entfernen …“.
    pub missing: bool,
    /// Größe der Daten in Bytes (für die Rückfrage).
    pub size: u64,
    /// Wurzelknoten eines laufenden Plug-ins.
    pub root: bool,
    /// Kennung des Knotens im Plug-in (nur Knoten unter der Wurzel).
    pub node: Option<String>,
    /// Tiefe: Wurzel und graue Knoten 0, oberste Knoten des Plug-ins 1.
    pub depth: u16,
    /// Der Knoten hat Kinder (die folgenden Zeilen mit größerer Tiefe).
    pub has_children: bool,
    /// Symbol aus dem Paket des Plug-ins (`icons/`; die Datei wählt das Zeichnen nach Design und
    /// Maßstab), sonst das Vorgabesymbol.
    pub icon: Option<crate::plugin_icons::Icon>,
    /// Auge: `Some(sichtbar)`, sonst kein Auge.
    pub visible: Option<bool>,
    /// Befehle des Knotens, die das Plug-in angemeldet hat.
    pub commands: Vec<NodeCommand>,
    /// Schlüssel für Auf- und Zuklappen (aus Plug-in und Knoten, vorab berechnet).
    pub fold: u64,
    /// Der Tooltip der Zeile (Vertrag 0.4, `tree-node.tooltip`; kein Aufruf des Plug-ins).
    pub tooltip: Option<String>,
}

/// Ist das Plug-in installiert (gleich ob es läuft)?
fn installed(host: &PluginHost, id: &str) -> bool {
    installed_entry(host, id).is_some()
}

/// Darf der Nutzer den Abschnitt `id` mit „Daten entfernen …“ entfernen? Ja, wenn das Plug-in
/// fehlt oder die Daten beschädigt sind (dann kann auch das installierte Plug-in nichts mit
/// ihnen anfangen).
pub fn removable(host: &PluginHost, id: &str, s: &PluginSection) -> bool {
    !installed(host, id) || matches!(s.data, SectionData::Damaged { .. })
}

/// Die grauen Knoten für die Abschnitte eines Dokuments: Daten fehlender Plug-ins und
/// beschädigte Daten installierter.
pub fn tree_nodes(host: &PluginHost, sections: &Sections) -> Vec<PluginTreeNode> {
    sections
        .iter()
        .filter(|(id, s)| removable(host, id, s))
        .map(|(id, s)| PluginTreeNode {
            plugin: id.clone(),
            label: match installed_entry(host, id) {
                None => tr!("plugin-tree-missing", id = id.clone()),
                Some(e) => tr!("plugin-tree-damaged", name = crate::plugins::entry_name(e)),
            },
            missing: true,
            size: s.len(),
            ..Default::default()
        })
        .collect()
}

/// Rechtsklick „Daten entfernen …“ im Baum: Rückfrage mit Kennung und Größe (eine offene
/// Rückfrage hat Vorrang; der Wunsch verfällt dann).
fn take_removal_request(ws: &mut Workspace) {
    let tab = ws.active_tab().id;
    let Some(id) = ws.active_tab_mut().state.plugin_data_request.take() else {
        return;
    };
    let Some(size) = ws
        .active_tab()
        .state
        .document
        .plugin_section(&id)
        .map(|s| s.len())
    else {
        return;
    };
    if ws.prompt.is_none() {
        ws.prompt = Some(Prompt::RemovePluginData { tab, id, size });
    }
}

/// Text der Rückfrage „Daten entfernen …“: Kennung und Größe.
pub fn remove_data_text(id: &str, size: u64) -> String {
    tr!(
        "plugin-data-remove-ask",
        id = id.to_string(),
        size = crate::export_dialog::mb_text(size)
    )
}

/// Entfernt nach der Rückfrage die Daten von `id` aus Tab `tab` (ein Rückgängig-Schritt; frühere
/// Versionen behalten sie). Nur für ein fehlendes Plug-in oder beschädigte Daten: Ist das
/// Plug-in inzwischen installiert und sind die Daten heil, geschieht nichts. Ein Fehler kommt in
/// die Statuszeile.
pub fn remove_data(ws: &mut Workspace, tab: u64, id: &str) {
    let Some(i) = ws.tab_index(tab) else {
        return;
    };
    let ok = ws.tabs[i]
        .state
        .document
        .plugin_section(id)
        .is_some_and(|s| removable(&ws.plugins.host, id, s));
    if !ok {
        return;
    }
    let label = tr!("plugin-data-remove-step", id = id.to_string());
    let t = &mut ws.tabs[i];
    if let Err(e) = t.discard_plugin_data(id, label) {
        t.state.message = Some(e);
    }
    // Der Baum hängt vom Abschnitt ab: neu abfragen (wie in `apply_commits`).
    ws.plugins.document.tree.invalidate(tab, id);
    publish(ws);
}

/// Ergebnis von [`prepare_sections`].
#[derive(Debug, Default)]
pub struct Prepared {
    /// Ein Abschnitt wurde umgestellt (das Dokument gilt dann als geändert).
    pub upgraded: bool,
    /// Abschnitte, deren Plug-in noch nicht läuft: Umstellung ausstehend.
    pub pending: BTreeSet<String>,
}

/// Prüft die Abschnitte eines geladenen Stands, bevor daraus ein Tab mit Verlauf wird: Daten
/// fehlender Plug-ins und beschädigte Daten bekommen einen Hinweis; ein älteres Schema stellt das
/// laufende Plug-in um (`section-upgrade`); läuft es noch nicht, steht die Umstellung aus
/// (gesperrt, Hinweis). Scheitert das Umstellen, wird das Ergebnis zu groß oder ist das Schema
/// neuer als das des Plug-ins (`document-schema` im Manifest), wird der Abschnitt nur lesbar und
/// bleibt unverändert.
pub fn prepare_sections(
    host: &mut PluginHost,
    snapshot: &mut Snapshot,
    notes: &mut Vec<String>,
) -> Prepared {
    let mut out = Prepared::default();
    let ids: Vec<String> = snapshot.plugin_sections.keys().cloned().collect();
    for id in ids {
        let Some(entry) = installed_entry(host, &id) else {
            notes.push(tr!("plugin-doc-missing", name = id.clone()));
            continue;
        };
        let name = crate::plugins::entry_name(entry);
        let target = target_schema(entry);
        let running = entry.state == EntryState::Running;
        let section = snapshot.plugin_sections[&id].clone();
        if matches!(section.data, SectionData::Damaged { .. }) {
            notes.push(tr!("plugin-doc-damaged", name = name));
            continue;
        }
        let Some(target) = target else {
            continue;
        };
        let note = if section.schema > target {
            tr!("plugin-doc-newer", name = name)
        } else if section.schema < target && !running {
            out.pending.insert(id.clone());
            tr!("plugin-doc-upgrade-pending", name = name)
        } else if section.schema < target {
            match upgrade(host, &id, &section, target, &snapshot.plugin_sections) {
                Ok(new) => {
                    snapshot.plugin_sections.insert(id.clone(), Arc::new(new));
                    out.upgraded = true;
                    continue;
                }
                Err(e) => tr!("plugin-doc-upgrade-failed", name = name, error = e),
            }
        } else {
            continue;
        };
        notes.push(note);
        let mut locked = (*section).clone();
        locked.read_only = true;
        snapshot.plugin_sections.insert(id, Arc::new(locked));
    }
    out
}

#[cfg(test)]
mod build_deadline_tests {
    //! B4 (Task 13): Ein Verbund-Bau endet vor der harten Frist des Plug-in-Aufrufs.
    use super::{BUILD_DEADLINE_MARGIN, build_stop_after, with_build_deadline};
    use planora_compound::{
        CompoundRecipe, Copies, Direction, ErrorKind, Shape, ShapeStep, Step, StepOp,
    };
    use planora_kernel::{AnalyticKernel, Profile, ProfileLoop};
    use planora_math::{DVec2, DVec3, Frame};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    fn platte_mit_loechern(n: u32) -> CompoundRecipe {
        let size = 20.0 * f64::from(n);
        let schritt = |key: &str, op, frame, outer, depth, direction, copies| {
            Step::Shape(ShapeStep {
                key: String::from(key),
                op,
                shape: Shape::Extrude {
                    frame,
                    profile: Profile {
                        outer,
                        holes: vec![],
                    },
                    depth,
                    direction,
                    taper_deg: 0.0,
                },
                copies,
            })
        };
        CompoundRecipe {
            steps: vec![
                schritt(
                    "platte",
                    StepOp::New,
                    Frame::WORLD,
                    ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(size, size)),
                    10.0,
                    Direction::OneSide,
                    Copies::Once,
                ),
                schritt(
                    "loch",
                    StepOp::Cut,
                    Frame {
                        origin: DVec3::new(0.0, 0.0, 10.0),
                        ..Frame::WORLD
                    },
                    ProfileLoop::circle(DVec2::new(10.0, 10.0), 3.0),
                    5.0,
                    Direction::Reverse,
                    Copies::Grid {
                        count1: n,
                        count2: n,
                        step1: 20.0,
                        step2: 20.0,
                    },
                ),
            ],
        }
    }

    #[test]
    fn abstand_zur_frist() {
        let s = Duration::from_secs;
        // Befehl: 2 s vor der Frist; Oberflächenaufruf: ein Zehntel der Restzeit.
        assert_eq!(build_stop_after(s(30)), s(28));
        assert_eq!(build_stop_after(s(2)), Duration::from_millis(1800));
        assert_eq!(build_stop_after(Duration::ZERO), Duration::ZERO);
    }

    #[test]
    fn langer_bau_endet_vor_der_frist_mit_cancelled() {
        // Jeder Schritt dauert künstlich 30 s (endet beim Abbruch), unabhängig vom Kern.
        let _lang = planora_compound::delay_steps_for_tests(Duration::from_secs(30));
        let cancel = AtomicBool::new(false);
        let start = Instant::now();
        let until = start + Duration::from_secs(3);
        let r = with_build_deadline(&cancel, Some(until), || {
            planora_compound::build(
                &AnalyticKernel::default(),
                &platte_mit_loechern(1),
                Some(&cancel),
                None,
            )
        });
        let ende = Instant::now();
        let e = r.expect_err("abgebrochen");
        assert_eq!(e.kind, ErrorKind::Cancelled, "{e:?}");
        assert_eq!(e.step, 1, "im ersten Schritt");
        assert!(cancel.load(Ordering::Relaxed), "Marke gesetzt");
        assert!(ende < until, "vor der Frist: {:?}", ende - start);
        assert!(
            ende - start >= build_stop_after(Duration::from_secs(3)) - Duration::from_millis(50)
        );
    }

    #[test]
    fn frist_schon_nah_setzt_die_marke_vor_dem_bau() {
        let cancel = AtomicBool::new(false);
        let gesehen = with_build_deadline(&cancel, Some(Instant::now()), || {
            cancel.load(Ordering::Relaxed)
        });
        assert!(gesehen);
    }

    #[test]
    fn kurzer_bau_und_ohne_frist_lassen_die_marke_stehen() {
        let cancel = AtomicBool::new(false);
        let until = Instant::now() + BUILD_DEADLINE_MARGIN + Duration::from_millis(200);
        assert_eq!(with_build_deadline(&cancel, Some(until), || 7), 7);
        // Der Wächter ist beendet: Auch nach dem Zeitpunkt bleibt die Marke unberührt.
        std::thread::sleep(Duration::from_millis(300));
        assert!(!cancel.load(Ordering::Relaxed));
        assert_eq!(with_build_deadline(&cancel, None, || 8), 8);
        assert!(!cancel.load(Ordering::Relaxed));
    }
}
