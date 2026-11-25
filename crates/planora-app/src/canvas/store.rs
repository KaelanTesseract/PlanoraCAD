//! Der Ebenenspeicher eines Arbeitsbereichs in einem Tab: was das Plug-in über `canvas.*`
//! gezeichnet hat. Reiner Zwischenspeicher des Programms (nie im `Snapshot`, kein Dateiformat).
//!
//! Jede Änderung erhöht `revision` des Speichers und der berührten Ebene; Ansicht und
//! Zwischenspeicher der Netze bauen nur neu, wenn sich die Nummer ändert. Elemente mit Kennung 0
//! sind „nicht wählbar“ und liegen ohne Kennung in der Ebene (`anonymous`); alle anderen sind über
//! ihre Kennung ansprechbar, und eine Kennung gibt es im ganzen Arbeitsbereich nur einmal.

use crate::msg::Msg;
use planora_plugin_api::draw::{self, Element};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub use planora_plugin_api::draw::MAX_WORKSPACE_ELEMENTS;

/// Farbe einer Ebene: Rolle des Themas oder feste Farbe (R, G, B, A).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerColor {
    Role(draw::ColorRole),
    Rgba([u8; 4]),
}

/// Die Angaben zu einer Ebene.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerInfo {
    pub id: String,
    /// Beschriftung. Die Umwandlung aus dem Host nimmt hier den `label-key` des Plug-ins; übersetzt
    /// wird beim Anzeigen (mit den Sprachdateien des Plug-ins).
    pub label: String,
    pub order: i32,
    pub visible: bool,
    pub selectable: bool,
    pub color: LayerColor,
}

impl LayerInfo {
    /// Vorgaben einer Ebene, die nur durch `upsert` entsteht.
    fn fresh(id: &str, order: i32) -> LayerInfo {
        LayerInfo {
            id: id.to_string(),
            label: id.to_string(),
            order,
            visible: true,
            selectable: true,
            color: LayerColor::Role(draw::ColorRole::Foreground),
        }
    }
}

/// Eine Ebene mit ihren Elementen.
#[derive(Clone, Debug)]
pub struct Layer {
    pub info: LayerInfo,
    /// Elemente mit Kennung (≠ 0), nach Kennung geordnet.
    pub elements: BTreeMap<u64, Element>,
    /// Elemente ohne Kennung (0), in Einfüge-Reihenfolge.
    pub anonymous: Vec<Element>,
    pub revision: u64,
}

impl Layer {
    fn new(info: LayerInfo) -> Layer {
        Layer {
            info,
            elements: BTreeMap::new(),
            anonymous: Vec::new(),
            revision: 0,
        }
    }

    fn len(&self) -> usize {
        self.elements.len() + self.anonymous.len()
    }
}

/// Fehler einer Änderung am Speicher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanvasError {
    /// Die Kennung gehört schon einem Element in einer anderen Ebene.
    DuplicateId(u64),
    /// Mehr als `max` Elemente im Arbeitsbereich.
    TooMany { max: usize },
    /// Die Rasterweite ist keine Zahl größer als 0.
    BadGrid,
}

impl From<CanvasError> for Msg {
    fn from(e: CanvasError) -> Msg {
        match e {
            CanvasError::DuplicateId(id) => {
                crate::msg!("plugin-canvas-duplicate-id", id = id.to_string())
            }
            CanvasError::TooMany { max } => {
                crate::msg!("plugin-canvas-too-many-elements", max = max.to_string())
            }
            CanvasError::BadGrid => crate::msg!("plugin-canvas-bad-grid"),
        }
    }
}

/// Alles, was ein Arbeitsbereich in einem Tab zeigt und merkt.
#[derive(Debug)]
pub struct CanvasStore {
    layers: Vec<Layer>,
    /// Kennung → Index in `layers`.
    owner: HashMap<u64, usize>,
    snap: BTreeMap<String, Vec<[f64; 2]>>,
    pub selection: BTreeSet<u64>,
    pub drag_layer: Vec<u64>,
    pub grid_mm: f64,
    /// Zeigerbewegungen auch ohne Werkzeug melden.
    pub hover: bool,
    /// Ein Werkzeug des Plug-ins läuft.
    pub tool: bool,
    /// Beim nächsten Bild alles einpassen.
    pub fit_pending: bool,
    total: usize,
    pub revision: u64,
}

impl Default for CanvasStore {
    fn default() -> Self {
        CanvasStore {
            layers: Vec::new(),
            owner: HashMap::new(),
            snap: BTreeMap::new(),
            selection: BTreeSet::new(),
            drag_layer: Vec::new(),
            grid_mm: 1.0,
            hover: false,
            tool: false,
            fit_pending: false,
            total: 0,
            revision: 0,
        }
    }
}

impl CanvasStore {
    fn bump(&mut self) {
        self.revision += 1;
    }

    fn index(&self, layer: &str) -> Option<usize> {
        self.layers.iter().position(|l| l.info.id == layer)
    }

    fn rebuild_owner(&mut self) {
        self.owner.clear();
        for (i, l) in self.layers.iter().enumerate() {
            for id in l.elements.keys() {
                self.owner.insert(*id, i);
            }
        }
    }

    fn selectable(&self, id: u64) -> bool {
        id != 0
            && self
                .owner
                .get(&id)
                .is_some_and(|i| self.layers[*i].info.visible && self.layers[*i].info.selectable)
    }

    /// Wirft aus der Auswahl, was nicht (mehr) wählbar ist.
    fn prune_selection(&mut self) {
        let keep: BTreeSet<u64> = self
            .selection
            .iter()
            .copied()
            .filter(|id| self.selectable(*id))
            .collect();
        self.selection = keep;
    }

    /// Fügt Elemente ein oder ersetzt sie (gleiche Kennung). Ganz oder gar nicht: scheitert die
    /// Prüfung, bleibt alles wie es war (auch eine neue Ebene entsteht dann nicht).
    pub fn upsert(&mut self, layer: &str, els: Vec<Element>) -> Result<(), CanvasError> {
        let at = self.index(layer);
        let mut fresh_ids = HashSet::new();
        let mut anonymous = 0usize;
        let mut replaced = 0usize;
        for e in &els {
            if e.id == 0 {
                anonymous += 1;
                continue;
            }
            match (self.owner.get(&e.id), at) {
                (Some(o), Some(a)) if *o == a => {
                    if fresh_ids.insert(e.id) {
                        replaced += 1;
                    }
                }
                (Some(_), _) => return Err(CanvasError::DuplicateId(e.id)),
                (None, _) => {
                    fresh_ids.insert(e.id);
                }
            }
        }
        // Ersetzte Elemente zählen nicht doppelt.
        let total = self.total + fresh_ids.len() - replaced + anonymous;
        if total > MAX_WORKSPACE_ELEMENTS {
            return Err(CanvasError::TooMany {
                max: MAX_WORKSPACE_ELEMENTS,
            });
        }
        let at = at.unwrap_or_else(|| {
            let order = self
                .layers
                .iter()
                .map(|l| l.info.order)
                .max()
                .map_or(0, |o| o.saturating_add(1));
            self.layers.push(Layer::new(LayerInfo::fresh(layer, order)));
            self.layers.len() - 1
        });
        let l = &mut self.layers[at];
        for e in els {
            if e.id == 0 {
                l.anonymous.push(e);
            } else {
                self.owner.insert(e.id, at);
                l.elements.insert(e.id, e);
            }
        }
        l.revision += 1;
        self.total = total;
        self.bump();
        Ok(())
    }

    /// Entfernt Elemente einer Ebene (Kennung 0 und fremde Kennungen bleiben unberührt).
    pub fn remove(&mut self, layer: &str, ids: &[u64]) {
        let Some(at) = self.index(layer) else {
            return;
        };
        let mut gone = 0;
        for id in ids {
            if *id != 0 && self.owner.get(id) == Some(&at) {
                self.layers[at].elements.remove(id);
                self.owner.remove(id);
                gone += 1;
            }
        }
        if gone > 0 {
            self.total -= gone;
            self.layers[at].revision += 1;
            self.prune_selection();
            self.bump();
        }
    }

    /// Leert eine Ebene (die Ebene selbst bleibt).
    pub fn clear_layer(&mut self, layer: &str) {
        let Some(at) = self.index(layer) else {
            return;
        };
        let l = &mut self.layers[at];
        if l.len() == 0 {
            return;
        }
        for id in l.elements.keys() {
            self.owner.remove(id);
        }
        self.total -= l.len();
        l.elements.clear();
        l.anonymous.clear();
        l.revision += 1;
        self.prune_selection();
        self.bump();
    }

    /// Legt die Angaben der genannten Ebenen fest (Name, Reihenfolge, sichtbar, wählbar, Farbe);
    /// sie stehen danach nach `order` geordnet (bei Gleichstand wie geliefert). Elemente und
    /// Fangpunkte bleiben, auch die von Ebenen, die nicht genannt sind: diese behalten ihre
    /// bisherigen Angaben und folgen den genannten in ihrer bisherigen Reihenfolge. Entfernen ist
    /// Sache von `clear_layer` und `remove`. Eine Kennung doppelt in der Liste zählt nur beim
    /// ersten Mal.
    pub fn set_layers(&mut self, infos: Vec<LayerInfo>) {
        let mut old: Vec<Option<Layer>> = std::mem::take(&mut self.layers)
            .into_iter()
            .map(Some)
            .collect();
        let mut seen = HashSet::new();
        let mut layers = Vec::with_capacity(infos.len());
        for info in infos {
            if !seen.insert(info.id.clone()) {
                continue;
            }
            let found = old
                .iter_mut()
                .find(|l| l.as_ref().is_some_and(|l| l.info.id == info.id))
                .and_then(Option::take);
            let mut l = found.unwrap_or_else(|| Layer::new(info.clone()));
            if l.info != info {
                l.info = info;
                l.revision += 1;
            }
            layers.push(l);
        }
        // Stabil: bei gleicher `order` bleibt die gelieferte Reihenfolge.
        layers.sort_by_key(|l| l.info.order);
        layers.extend(old.into_iter().flatten());
        self.layers = layers;
        self.rebuild_owner();
        self.prune_selection();
        self.bump();
    }

    /// Die Fangpunkte einer Ebene (leer: keine).
    pub fn set_snap_points(&mut self, layer: &str, p: Vec<[f64; 2]>) {
        if p.is_empty() {
            self.snap.remove(layer);
        } else {
            self.snap.insert(layer.to_string(), p);
        }
        self.bump();
    }

    /// Die Fangpunkte aller sichtbaren Ebenen.
    pub fn snap_points(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.snap.iter().flat_map(|(k, p)| {
            let vis = self.index(k).is_none_or(|i| self.layers[i].info.visible);
            p.iter().copied().filter(move |_| vis)
        })
    }

    /// Setzt die Auswahl auf die vorhandenen, wählbaren und sichtbaren Elemente aus `ids`.
    /// `true`, wenn sich die Auswahl dadurch ändert.
    pub fn set_selection(&mut self, ids: &[u64]) -> bool {
        let new: BTreeSet<u64> = ids
            .iter()
            .copied()
            .filter(|id| self.selectable(*id))
            .collect();
        if new == self.selection {
            return false;
        }
        self.selection = new;
        self.bump();
        true
    }

    /// Die Zieh-Ebene des Plug-ins: Elemente, die beim Ziehen der Auswahl mitwandern (etwa
    /// Luftlinien); gemeldet wird nur die Auswahl ([`super::drag`]).
    pub fn set_drag_layer(&mut self, ids: &[u64]) {
        if self.drag_layer != ids {
            self.drag_layer = ids.to_vec();
            self.bump();
        }
    }

    /// Die Rasterweite in mm (endlich, größer als 0).
    pub fn set_grid(&mut self, mm: f64) -> Result<(), CanvasError> {
        if !mm.is_finite() || mm <= 0.0 {
            return Err(CanvasError::BadGrid);
        }
        if self.grid_mm != mm {
            self.grid_mm = mm;
            self.bump();
        }
        Ok(())
    }

    /// Umgebendes Rechteck `[min, max]` aller Elemente sichtbarer Ebenen.
    pub fn bounds(&self) -> Option<[[f64; 2]; 2]> {
        let mut out: Option<[[f64; 2]; 2]> = None;
        for l in self.layers.iter().filter(|l| l.info.visible) {
            for e in l.elements.values().chain(&l.anonymous) {
                let b = e.bounds();
                out = Some(match out {
                    None => b,
                    Some(o) => [
                        [o[0][0].min(b[0][0]), o[0][1].min(b[0][1])],
                        [o[1][0].max(b[1][0]), o[1][1].max(b[1][1])],
                    ],
                });
            }
        }
        out
    }

    /// Das Element mit dieser Kennung samt seiner Ebene (Kennung 0 gibt es nicht).
    pub fn element(&self, id: u64) -> Option<(&Layer, &Element)> {
        let l = &self.layers[*self.owner.get(&id)?];
        l.elements.get(&id).map(|e| (l, e))
    }

    /// Die Ebenen in Zeichenreihenfolge.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// Anzahl aller Elemente (auch ohne Kennung).
    pub fn len(&self) -> usize {
        self.total
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }
}
