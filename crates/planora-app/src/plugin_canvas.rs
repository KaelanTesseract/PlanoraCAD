//! Die Zeichenflächen der Plug-ins im laufenden Programm (Plug-ins Etappe 3, Task 6): je Tab und
//! Arbeitsbereich ein [`CanvasStore`], gefüllt aus den Aufrufen `canvas.*` des Plug-ins.
//!
//! Wie bei den Dokumentdiensten ([`crate::plugin_document`]) ruft der Host [`HostServices`]
//! synchron aus einem Aufruf des Plug-ins heraus, während der Arbeitsbereich belegt ist. Darum
//! liegt der Stand hinter einem `Arc<Mutex<…>>` ([`CanvasShared`]), den Arbeitsbereich und
//! Dienste teilen. Der Mutex wird nie über einen Aufruf des Plug-ins hinweg gehalten.
//!
//! Ziel eines Aufrufs ist immer der aktive Tab ([`CanvasShared::set_active_tab`], gesetzt von
//! [`crate::plugin_document::sync`]). Die Speicher sind reiner Zwischenspeicher: nie im
//! `Snapshot`, nie in der Datei.

use crate::canvas::registry::{WsRef, intern};
use crate::canvas::store::{CanvasError, CanvasStore, LayerColor, LayerInfo};
use crate::msg::Msg;
use planora_i18n::tr;
use planora_plugin_api::draw::ColorRole as DrawRole;
use planora_plugin_host::canvas::CanvasCall;
use planora_plugin_host::runtime::{ColorRole, LayerColor as HostColor, LayerInfo as HostLayer};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

/// Der gemeinsame Stand: der aktive Tab, die Speicher je (Tab, Arbeitsbereich) und der Hinweis am
/// Zeiger je Plug-in (schon übersetzt).
#[derive(Default)]
pub struct CanvasBridge {
    pub active_tab: Option<u64>,
    pub stores: HashMap<(u64, WsRef), CanvasStore>,
    pub cursor_hint: BTreeMap<String, String>,
}

/// Der Stand, geteilt zwischen Arbeitsbereich und Diensten.
#[derive(Clone, Default)]
pub struct CanvasShared(Arc<Mutex<CanvasBridge>>);

fn role(r: ColorRole) -> DrawRole {
    match r {
        ColorRole::Foreground => DrawRole::Foreground,
        ColorRole::Muted => DrawRole::Muted,
        ColorRole::Selection => DrawRole::Selection,
        ColorRole::Highlight => DrawRole::Highlight,
        ColorRole::Grid => DrawRole::Grid,
        ColorRole::Warning => DrawRole::Warning,
        ColorRole::Error => DrawRole::Error,
    }
}

/// Die Ebene des Hosts als Ebene des Speichers. `rgba` ist wie im Byteformat der Elemente
/// ([`planora_plugin_api::draw`]) die Zahl der Bytes R, G, B, A in dieser Reihenfolge
/// (little-endian: R ist das niedrigste Byte). `label` bleibt der Schlüssel; übersetzt wird beim
/// Anzeigen.
fn layer_info(l: HostLayer) -> LayerInfo {
    LayerInfo {
        id: l.id,
        label: l.label_key,
        order: l.order,
        visible: l.visible,
        selectable: l.selectable,
        color: match l.color {
            HostColor::Role(r) => LayerColor::Role(role(r)),
            HostColor::Rgba(v) => LayerColor::Rgba(v.to_le_bytes()),
        },
    }
}

impl CanvasShared {
    fn lock(&self) -> MutexGuard<'_, CanvasBridge> {
        // Ein Abbruch mitten in einer Änderung lässt nur Zwischenspeicher zurück.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Setzt den Tab, an den die Aufrufe der Plug-ins gehen.
    pub fn set_active_tab(&self, tab: u64) {
        self.lock().active_tab = Some(tab);
    }

    /// Vergisst alle Speicher eines geschlossenen Tabs.
    pub fn forget_tab(&self, tab: u64) {
        let mut b = self.lock();
        b.stores.retain(|(t, _), _| *t != tab);
        if b.active_tab == Some(tab) {
            b.active_tab = None;
        }
    }

    /// Arbeitet auf dem Speicher von (Tab, Arbeitsbereich); er entsteht bei Bedarf leer.
    pub fn with_store<T>(&self, tab: u64, w: WsRef, f: impl FnOnce(&mut CanvasStore) -> T) -> T {
        f(self.lock().stores.entry((tab, w)).or_default())
    }

    /// Der Hinweis am Zeiger, den `plugin` zuletzt gesetzt hat.
    pub fn cursor_hint(&self, plugin: &str) -> Option<String> {
        self.lock().cursor_hint.get(plugin).cloned()
    }

    /// Setzt einen Aufruf des Plug-ins `plugin` im aktiven Tab um.
    pub fn apply(&self, plugin: &str, call: CanvasCall) -> Result<(), String> {
        let mut b = self.lock();
        let Some(tab) = b.active_tab else {
            return Err(tr!("plugin-doc-none"));
        };
        // Der Hinweis gehört zum Plug-in, nicht zu einem Arbeitsbereich.
        if let CanvasCall::SetCursorHint { text } = call {
            match text {
                Some(t) => b.cursor_hint.insert(plugin.to_string(), t),
                None => b.cursor_hint.remove(plugin),
            };
            return Ok(());
        }
        let Some(workspace) = call.workspace().map(str::to_string) else {
            return Ok(());
        };
        let w = intern(plugin, &workspace);
        let s = b.stores.entry((tab, w)).or_default();
        let r: Result<(), CanvasError> = match call {
            CanvasCall::Upsert {
                layer, elements, ..
            } => s.upsert(&layer, elements),
            CanvasCall::Remove { layer, ids, .. } => {
                s.remove(&layer, &ids);
                Ok(())
            }
            CanvasCall::ClearLayer { layer, .. } => {
                s.clear_layer(&layer);
                Ok(())
            }
            CanvasCall::SetLayers { layers, .. } => {
                s.set_layers(layers.into_iter().map(layer_info).collect());
                Ok(())
            }
            CanvasCall::SetSnapPoints { layer, points, .. } => {
                s.set_snap_points(&layer, points);
                Ok(())
            }
            CanvasCall::SetDragLayer { ids, .. } => {
                s.set_drag_layer(&ids);
                Ok(())
            }
            CanvasCall::SetSelection { ids, .. } => {
                s.set_selection(&ids);
                Ok(())
            }
            CanvasCall::FitView { .. } => {
                s.fit_pending = true;
                Ok(())
            }
            CanvasCall::SetGrid { spacing, .. } => s.set_grid(spacing),
            CanvasCall::WantHover { on, .. } => {
                s.hover = on;
                Ok(())
            }
            CanvasCall::BeginTool { .. } => {
                s.tool = true;
                Ok(())
            }
            CanvasCall::EndTool { .. } => {
                s.tool = false;
                Ok(())
            }
            CanvasCall::SetCursorHint { .. } => Ok(()),
        };
        r.map_err(|e| Msg::from(e).text())
    }
}
