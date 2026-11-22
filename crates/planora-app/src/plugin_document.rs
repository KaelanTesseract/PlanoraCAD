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
//!   Abschnitte (nur `Arc`-Kopien) und ob er sich gerade ändern lässt. `document_get` liest daraus,
//!   in einer Transaktion samt deren Änderung.
//! * `begin` merkt sich je Plug-in den Tab und den Textschlüssel, `set`/`remove` die Änderung
//!   (geprüft wie im Dokument: beschädigt, nur lesbar, Grenzen). `commit` prüft, dass derselbe Tab
//!   noch aktiv ist, legt die Änderung als fertigen Schritt ab und trägt sie in den Stand ein
//!   (ein weiteres `get` im selben Aufruf sieht sie).
//! * [`apply_commits`] nimmt die fertigen Schritte gleich nach dem Aufruf heraus und macht aus
//!   jedem genau einen Rückgängig-Schritt im Tab aus `begin`, benannt mit dem übersetzten Text
//!   des Plug-ins.
//!
//! Der `Mutex` wird nie über einen Aufruf des Plug-ins hinweg gehalten, und der Stand kennt weder
//! egui noch die Tabs selbst.

use crate::workspace::{Prompt, Workspace};
use planora_feature::{
    MAX_SECTION_BYTES, MAX_SECTIONS_TOTAL_BYTES, PluginSection, SectionData, Snapshot,
};
use planora_i18n::tr;
use planora_plugin_host::runtime::{DocumentEvent, Section};
use planora_plugin_host::{EntryState, HostServices, PluginHost};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Die Abschnitte eines Dokuments (Kennung → Abschnitt).
type Sections = BTreeMap<String, Arc<PluginSection>>;

/// Der aktive Tab, wie ihn die Plug-ins sehen.
struct Active {
    tab: u64,
    sections: Sections,
    /// Warum sich der Tab gerade nicht ändern lässt (alte Version, offene Skizze, …).
    blocked: Option<String>,
}

/// Eine offene Transaktion eines Plug-ins.
struct Open {
    tab: u64,
    label_key: String,
    /// `None`: noch nichts geändert; `Some(None)`: entfernen; `Some(Some(s))`: setzen.
    change: Option<Option<PluginSection>>,
}

/// Ein übernommenes `commit`, das der Arbeitsbereich als Schritt anlegt.
struct Commit {
    tab: u64,
    plugin: String,
    label_key: String,
    section: Option<PluginSection>,
}

#[derive(Default)]
struct Bridge {
    active: Option<Active>,
    open: BTreeMap<String, Open>,
    done: Vec<Commit>,
}

fn lock(b: &Mutex<Bridge>) -> MutexGuard<'_, Bridge> {
    // Ein Panik-Abbruch mitten in einem Dienst lässt den Stand gültig (nur Kopien und Listen).
    b.lock().unwrap_or_else(|e| e.into_inner())
}

/// Der Teil des Arbeitsbereichs: gemeinsamer Stand mit den Diensten, wartende Ereignisse und der
/// zuletzt gemeldete Tab (für `switched`).
#[derive(Default)]
pub struct PluginDocument {
    shared: Arc<Mutex<Bridge>>,
    events: Vec<DocumentEvent>,
    seen_tab: Option<u64>,
}

impl PluginDocument {
    /// Die Dienste für [`PluginHost::set_services`]; sie teilen den Stand mit diesem Objekt.
    pub fn services(&self) -> DocServices {
        DocServices {
            shared: self.shared.clone(),
        }
    }

    /// Merkt ein Ereignis für alle laufenden Plug-ins (`opened`, `closed`); zugestellt wird es in
    /// [`sync`].
    pub fn queue(&mut self, e: DocumentEvent) {
        self.events.push(e);
    }
}

/// Die Dienste des Programms für die Plug-ins (beim Host).
pub struct DocServices {
    shared: Arc<Mutex<Bridge>>,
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

impl Bridge {
    /// Die offene Transaktion von `plugin`.
    fn open_mut(&mut self, plugin: &str) -> Result<&mut Open, String> {
        self.open
            .get_mut(plugin)
            .ok_or_else(|| tr!("plugin-transaction-not-open"))
    }

    /// Darf `plugin` seinen Abschnitt im aktiven Tab ändern? Nein, wenn er beschädigt oder nur
    /// lesbar ist.
    fn writable(&self, plugin: &str) -> Result<(), String> {
        let Some(s) = self.active.as_ref().and_then(|a| a.sections.get(plugin)) else {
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

    /// Passt ein neuer Abschnitt von `plugin` mit `len` Bytes neben die anderen (Summe wie im
    /// Dokument: fremde beschädigte zählen höchstens mit 64 MiB)?
    fn fits(&self, plugin: &str, len: u64) -> Result<(), String> {
        if len > MAX_SECTION_BYTES {
            return Err(tr!(
                "feature-plugin-section-too-big",
                id = plugin.to_string()
            ));
        }
        let others: u64 = self
            .active
            .iter()
            .flat_map(|a| a.sections.iter())
            .filter(|(k, _)| k.as_str() != plugin)
            .map(|(_, v)| v.len().min(MAX_SECTION_BYTES))
            .sum();
        if others.saturating_add(len) > MAX_SECTIONS_TOTAL_BYTES {
            return Err(tr!("feature-plugin-total-too-big"));
        }
        Ok(())
    }
}

impl HostServices for DocServices {
    fn document_get(&mut self, plugin: &str) -> Option<Section> {
        let b = lock(&self.shared);
        let active = b.active.as_ref()?;
        if let Some(open) = b.open.get(plugin)
            && open.tab == active.tab
            && let Some(change) = &open.change
        {
            return change.as_ref().and_then(as_section);
        }
        active.sections.get(plugin).and_then(|s| as_section(s))
    }

    fn document_begin(&mut self, plugin: &str, label_key: &str) -> Result<(), String> {
        let mut b = lock(&self.shared);
        let Some(active) = &b.active else {
            return Err(tr!("plugin-doc-none"));
        };
        if let Some(why) = &active.blocked {
            return Err(why.clone());
        }
        let tab = active.tab;
        b.open.insert(
            plugin.to_string(),
            Open {
                tab,
                label_key: label_key.to_string(),
                change: None,
            },
        );
        Ok(())
    }

    fn document_set(&mut self, plugin: &str, section: Section) -> Result<(), String> {
        let mut b = lock(&self.shared);
        b.open_mut(plugin)?;
        b.writable(plugin)?;
        b.fits(plugin, section.bytes.len() as u64)?;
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
        if let Some(why) = &active.blocked {
            return Err(why.clone());
        }
        let Some(section) = open.change else {
            return Ok(());
        };
        match &section {
            Some(s) => active
                .sections
                .insert(plugin.to_string(), Arc::new(s.clone())),
            None => active.sections.remove(plugin),
        };
        b.done.push(Commit {
            tab: open.tab,
            plugin: plugin.to_string(),
            label_key: open.label_key,
            section,
        });
        Ok(())
    }

    fn document_rollback(&mut self, plugin: &str) {
        lock(&self.shared).open.remove(plugin);
    }

    fn files_read(&mut self, _plugin: &str, _handle: u64) -> Result<Vec<u8>, String> {
        // Dateien aus dem Datei-Dialog folgen mit Task 8.
        Err(tr!("plugin-service-unavailable"))
    }

    fn files_write(&mut self, _plugin: &str, _handle: u64, _bytes: &[u8]) -> Result<(), String> {
        Err(tr!("plugin-service-unavailable"))
    }
}

/// Legt den aktiven Tab für die Dienste bereit (vor jedem Aufruf der Plug-ins und nach jedem
/// Wechsel des Tabs). Offene Transaktionen bleiben; ihr `commit` scheitert, wenn ihr Tab nicht
/// mehr der aktive ist.
pub fn publish(ws: &mut Workspace) {
    let tab = ws.active_tab();
    let active = Active {
        tab: tab.id,
        sections: tab.state.document.plugin_sections().clone(),
        blocked: tab.plugin_block(),
    };
    lock(&ws.plugins.document.shared).active = Some(active);
}

/// Macht aus jedem übernommenen `commit` genau einen Rückgängig-Schritt im Tab aus `begin`,
/// benannt mit dem Text des Plug-ins in der Sprache des Programms. Ist der Tab inzwischen fort,
/// entfällt der Schritt; scheitert er, steht der Grund in der Statuszeile des Tabs.
pub fn apply_commits(ws: &mut Workspace) {
    let done = std::mem::take(&mut lock(&ws.plugins.document.shared).done);
    if done.is_empty() {
        return;
    }
    let language = planora_i18n::current();
    for c in done {
        let label = ws.plugins.host.text(&c.plugin, language.id(), &c.label_key);
        let Some(i) = ws.tab_index(c.tab) else {
            continue;
        };
        let tab = &mut ws.tabs[i];
        if let Err(e) = tab.apply_plugin_change(&c.plugin, c.section, label, false) {
            tab.state.message = Some(e);
        }
    }
    publish(ws);
}

/// Führt einen Befehl eines Plug-ins aus (wie das Menü „Zusatzmodule“): vorher den aktiven Tab
/// bereitlegen, danach die Schritte anlegen.
pub fn run_command(ws: &mut Workspace, plugin: &str, command: &str) {
    publish(ws);
    ws.plugins.host.run_command(plugin, command);
    apply_commits(ws);
}

/// Die Kennungen der laufenden Plug-ins.
fn running(host: &PluginHost) -> Vec<String> {
    host.entries()
        .iter()
        .filter(|e| e.state == EntryState::Running)
        .map(|e| e.id.clone())
        .collect()
}

/// Ein Durchgang je Bild (vor und nach [`crate::plugins::Plugins::frame`]): Schritte anlegen,
/// den aktiven Tab bereitlegen, Ereignisse zustellen (`opened`/`closed` und `switched` an alle
/// laufenden Plug-ins, `changed-by-undo` an das betroffene, wenn es läuft), die Baumknoten des
/// aktiven Tabs auffrischen und einen Wunsch „Daten entfernen …“ zur Rückfrage machen.
pub fn sync(ws: &mut Workspace) {
    apply_commits(ws);
    publish(ws);
    let active = ws.active_tab().id;
    let mut events = std::mem::take(&mut ws.plugins.document.events);
    let seen = ws.plugins.document.seen_tab.replace(active);
    // Öffnen und Schließen wechseln den Tab mit; dann zählt nur ihr eigenes Ereignis.
    if events.is_empty() && seen.is_some_and(|t| t != active) {
        events.push(DocumentEvent::Switched);
    }
    if !events.is_empty() {
        let ids = running(&ws.plugins.host);
        for e in events {
            for id in &ids {
                ws.plugins.host.deliver_document_event(id, e);
            }
        }
    }
    let mut undone = Vec::new();
    for t in &mut ws.tabs {
        undone.extend(std::mem::take(&mut t.plugin_undone));
    }
    for id in undone {
        if running(&ws.plugins.host).contains(&id) {
            ws.plugins
                .host
                .deliver_document_event(&id, DocumentEvent::ChangedByUndo);
        }
    }
    refresh_tree(ws);
    take_removal_request(ws);
}

/// Ein Knoten eines Plug-ins im Modellbrowser (Task 4: nur die grauen Knoten fehlender
/// Plug-ins; Task 6 ergänzt die Bäume laufender Plug-ins).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginTreeNode {
    pub plugin: String,
    /// Beschriftung der Zeile (bei einem fehlenden Plug-in „{id} (nicht installiert)“).
    pub label: String,
    /// Das Plug-in ist nicht installiert: grau, Rechtsklick „Daten entfernen …“.
    pub missing: bool,
    /// Größe der Daten in Bytes (für die Rückfrage).
    pub size: u64,
}

/// Ist das Plug-in installiert (gleich ob es läuft)?
fn installed(host: &PluginHost, id: &str) -> bool {
    host.entries()
        .iter()
        .any(|e| e.id == id && !e.found.is_empty())
}

/// Die Knoten der Plug-ins für die Abschnitte eines Dokuments.
pub fn tree_nodes(host: &PluginHost, sections: &Sections) -> Vec<PluginTreeNode> {
    sections
        .iter()
        .filter(|(id, _)| !installed(host, id))
        .map(|(id, s)| PluginTreeNode {
            plugin: id.clone(),
            label: tr!("plugin-tree-missing", id = id.clone()),
            missing: true,
            size: s.len(),
        })
        .collect()
}

/// Frischt die Plug-in-Knoten des aktiven Tabs auf (nach Öffnen, Schritt, Rückgängig, Wechsel).
fn refresh_tree(ws: &mut Workspace) {
    let nodes = tree_nodes(
        &ws.plugins.host,
        ws.active_tab().state.document.plugin_sections(),
    );
    let state = &mut ws.active_tab_mut().state;
    if state.plugin_nodes != nodes {
        state.plugin_nodes = nodes;
    }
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
/// Versionen behalten sie). Ein Fehler kommt in die Statuszeile.
pub fn remove_data(ws: &mut Workspace, tab: u64, id: &str) {
    let Some(i) = ws.tab_index(tab) else {
        return;
    };
    let label = tr!("plugin-data-remove-step", id = id.to_string());
    let t = &mut ws.tabs[i];
    if let Err(e) = t.apply_plugin_change(id, None, label, true) {
        t.state.message = Some(e);
    }
    publish(ws);
}

/// Prüft die Abschnitte eines geladenen Stands, bevor daraus ein Tab mit Verlauf wird: Daten
/// fehlender Plug-ins und beschädigte Daten bekommen einen Hinweis; ein älteres Schema stellt das
/// laufende Plug-in um (`section-upgrade`); scheitert das oder ist das Schema neuer als das des
/// Plug-ins (`document-schema` im Manifest), wird der Abschnitt nur lesbar und bleibt unverändert.
/// `true`, wenn ein Abschnitt umgestellt wurde (das Dokument gilt dann als geändert).
pub fn prepare_sections(
    host: &mut PluginHost,
    snapshot: &mut Snapshot,
    notes: &mut Vec<String>,
) -> bool {
    let mut upgraded = false;
    let ids: Vec<String> = snapshot.plugin_sections.keys().cloned().collect();
    for id in ids {
        let Some(entry) = host
            .entries()
            .iter()
            .find(|e| e.id == id && !e.found.is_empty())
        else {
            notes.push(tr!("plugin-doc-missing", name = id.clone()));
            continue;
        };
        let name = crate::plugins::entry_name(entry);
        let target = entry
            .active
            .or(Some(0))
            .and_then(|a| entry.found.get(a))
            .and_then(|f| f.manifest.document_schema);
        let section = snapshot.plugin_sections[&id].clone();
        let SectionData::Loaded { bytes, .. } = &section.data else {
            notes.push(tr!("plugin-doc-damaged", name = name));
            continue;
        };
        let Some(target) = target else {
            continue;
        };
        let note = if section.schema > target {
            tr!("plugin-doc-newer", name = name)
        } else if section.schema < target {
            match host.upgrade_section(&id, section.schema, bytes.to_vec()) {
                Ok(new) => {
                    snapshot
                        .plugin_sections
                        .insert(id.clone(), Arc::new(PluginSection::new(target, new)));
                    upgraded = true;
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
    upgraded
}
