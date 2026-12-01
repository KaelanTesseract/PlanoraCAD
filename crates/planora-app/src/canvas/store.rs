//! Der Ebenenspeicher eines Arbeitsbereichs in einem Tab: was das Plug-in über `canvas.*`
//! gezeichnet hat. Reiner Zwischenspeicher des Programms (nie im `Snapshot`, kein Dateiformat).
//!
//! Jede Änderung erhöht `revision` des Speichers und der berührten Ebene; Ansicht und
//! Zwischenspeicher der Netze bauen nur neu, wenn sich die Nummer ändert. Elemente mit Kennung 0
//! sind „nicht wählbar“ und liegen ohne Kennung in der Ebene (`anonymous`); alle anderen sind über
//! ihre Kennung ansprechbar, und eine Kennung gibt es im ganzen Arbeitsbereich nur einmal.
//!
//! Grenzen je Arbeitsbereich und Tab (jeder Tab hat seinen eigenen Speicher): höchstens
//! [`MAX_LAYERS`] Ebenen (auf jedem Weg, der eine anlegt: `upsert`, `set-layers`, Fangpunkte),
//! [`MAX_WORKSPACE_ELEMENTS`] Elemente, [`MAX_SNAP_POINTS`] Fangpunkte und zusammen
//! [`MAX_WORKSPACE_POINTS`] Punkte (Punkte der Elemente und Fangpunkte) und
//! [`MAX_WORKSPACE_TEXT_BYTES`] Bytes an Texten und Bildpfaden. Was eine Grenze
//! überschreiten würde, scheitert ganz und ändert nichts.

use crate::msg::Msg;
use planora_plugin_api::draw::{self, Element};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub use planora_plugin_api::draw::MAX_WORKSPACE_ELEMENTS;
pub use planora_plugin_host::canvas::MAX_LAYERS;

/// Höchstens so viele Fangpunkte je Arbeitsbereich (über alle Ebenen).
pub const MAX_SNAP_POINTS: usize = 1_000_000;

/// Höchstens so viele Punkte je Arbeitsbereich: Punkte der Elemente ([`point_count`]) und
/// Fangpunkte zusammen.
pub const MAX_WORKSPACE_POINTS: usize = 4_000_000;

/// Höchstens so viele Bytes an Texten und Bildpfaden je Arbeitsbereich und Tab ([`text_bytes`]).
pub const MAX_WORKSPACE_TEXT_BYTES: usize = 64 << 20;

/// Die Bytes eines Elements, die gegen [`MAX_WORKSPACE_TEXT_BYTES`] zählen: Länge von Text oder
/// Bildpfad, sonst 0.
pub fn text_bytes(e: &Element) -> usize {
    match &e.geometry {
        draw::Geometry::Text { text, .. } => text.len(),
        draw::Geometry::Image { path, .. } => path.len(),
        _ => 0,
    }
}

/// Die Punkte eines Elements, wie sie im Speicher stehen (Linie 2, Linienzug und Fläche je
/// Stützpunkt, Kreis, Bogen und Text 1, Bild 2).
pub fn point_count(e: &Element) -> usize {
    match &e.geometry {
        draw::Geometry::Line { .. } | draw::Geometry::Image { .. } => 2,
        draw::Geometry::Polyline { points, .. } => points.len(),
        draw::Geometry::Area { outer, holes } => {
            outer.len() + holes.iter().map(Vec::len).sum::<usize>()
        }
        draw::Geometry::Arc { .. }
        | draw::Geometry::Circle { .. }
        | draw::Geometry::Text { .. } => 1,
    }
}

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
    /// Mehr als `max` Ebenen im Arbeitsbereich.
    TooManyLayers { max: usize },
    /// Mehr als `max` Fangpunkte im Arbeitsbereich.
    TooManySnapPoints { max: usize },
    /// Mehr als `max` Punkte (Elemente und Fangpunkte) im Arbeitsbereich.
    TooManyPoints { max: usize },
    /// Mehr als `max` Bytes an Texten und Bildpfaden im Arbeitsbereich.
    TooMuchText { max: usize },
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
            CanvasError::TooManyLayers { max } => {
                crate::msg!("plugin-canvas-too-many-layers", max = max.to_string())
            }
            CanvasError::TooManySnapPoints { max } => {
                crate::msg!("plugin-canvas-too-many-snap-points", max = max.to_string())
            }
            CanvasError::TooManyPoints { max } => {
                crate::msg!("plugin-canvas-too-many-points", max = max.to_string())
            }
            CanvasError::TooMuchText { max } => {
                crate::msg!("plugin-canvas-too-much-text", max = max.to_string())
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
    /// Punkte aller Elemente ([`point_count`]).
    points: usize,
    /// Bytes der Texte und Bildpfade aller Elemente ([`text_bytes`]).
    text: usize,
    /// Fangpunkte aller Ebenen.
    snap_total: usize,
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
            points: 0,
            text: 0,
            snap_total: 0,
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
        if at.is_none() && self.layers.len() >= MAX_LAYERS {
            return Err(CanvasError::TooManyLayers { max: MAX_LAYERS });
        }
        // Punkte: je Kennung gilt das letzte Element der Liste; ersetzte verlieren ihre.
        let mut last: HashMap<u64, usize> = HashMap::new();
        let mut added = 0usize;
        for e in &els {
            if e.id == 0 {
                added += point_count(e);
            } else {
                last.insert(e.id, point_count(e));
            }
        }
        added += last.values().sum::<usize>();
        let gone: usize = at.map_or(0, |a| {
            last.keys()
                .filter_map(|id| self.layers[a].elements.get(id))
                .map(point_count)
                .sum()
        });
        let points = self.points + added - gone;
        if points + self.snap_total > MAX_WORKSPACE_POINTS {
            return Err(CanvasError::TooManyPoints {
                max: MAX_WORKSPACE_POINTS,
            });
        }
        // Text-Bytes: wie bei den Punkten; ersetzte Elemente geben ihre Bytes zurück.
        let mut last_text: HashMap<u64, usize> = HashMap::new();
        let mut added_text = 0usize;
        for e in &els {
            if e.id == 0 {
                added_text += text_bytes(e);
            } else {
                last_text.insert(e.id, text_bytes(e));
            }
        }
        added_text += last_text.values().sum::<usize>();
        let gone_text: usize = at.map_or(0, |a| {
            last_text
                .keys()
                .filter_map(|id| self.layers[a].elements.get(id))
                .map(text_bytes)
                .sum()
        });
        let text = self.text + added_text - gone_text;
        if text > MAX_WORKSPACE_TEXT_BYTES {
            return Err(CanvasError::TooMuchText {
                max: MAX_WORKSPACE_TEXT_BYTES,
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
        self.points = points;
        self.text = text;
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
                if let Some(e) = self.layers[at].elements.remove(id) {
                    self.points -= point_count(&e);
                    self.text -= text_bytes(&e);
                }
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
        self.points -= l
            .elements
            .values()
            .chain(&l.anonymous)
            .map(point_count)
            .sum::<usize>();
        self.text -= l
            .elements
            .values()
            .chain(&l.anonymous)
            .map(text_bytes)
            .sum::<usize>();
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
    /// ersten Mal. Kämen so mehr als [`MAX_LAYERS`] Ebenen zusammen, ändert sich nichts.
    pub fn set_layers(&mut self, infos: Vec<LayerInfo>) -> Result<(), CanvasError> {
        let mut named = HashSet::new();
        let new = infos
            .iter()
            .filter(|i| named.insert(i.id.as_str()) && self.index(&i.id).is_none())
            .count();
        if self.layers.len() + new > MAX_LAYERS {
            return Err(CanvasError::TooManyLayers { max: MAX_LAYERS });
        }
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
        Ok(())
    }

    /// Die Fangpunkte einer Ebene (leer: keine). Fangpunkte gibt es für höchstens
    /// [`MAX_LAYERS`] Ebenen, zusammen höchstens [`MAX_SNAP_POINTS`], und mit den Punkten der
    /// Elemente höchstens [`MAX_WORKSPACE_POINTS`]; sonst ändert sich nichts. Dieselben Punkte
    /// noch einmal ändern nichts (auch nicht die Revision).
    pub fn set_snap_points(&mut self, layer: &str, p: Vec<[f64; 2]>) -> Result<(), CanvasError> {
        // Bitgleich verglichen: `==` auf f64 hielte -0.0 und 0.0 für gleich.
        let bits = |q: &[f64; 2]| [q[0].to_bits(), q[1].to_bits()];
        let same = match self.snap.get(layer) {
            Some(old) => {
                old.len() == p.len() && old.iter().zip(&p).all(|(a, b)| bits(a) == bits(b))
            }
            None => p.is_empty(),
        };
        if same {
            return Ok(());
        }
        let before = self.snap.get(layer).map_or(0, Vec::len);
        let snap_total = self.snap_total - before + p.len();
        if !p.is_empty() && before == 0 && self.snap.len() >= MAX_LAYERS {
            return Err(CanvasError::TooManyLayers { max: MAX_LAYERS });
        }
        if snap_total > MAX_SNAP_POINTS {
            return Err(CanvasError::TooManySnapPoints {
                max: MAX_SNAP_POINTS,
            });
        }
        if self.points + snap_total > MAX_WORKSPACE_POINTS {
            return Err(CanvasError::TooManyPoints {
                max: MAX_WORKSPACE_POINTS,
            });
        }
        if p.is_empty() {
            self.snap.remove(layer);
        } else {
            self.snap.insert(layer.to_string(), p);
        }
        self.snap_total = snap_total;
        self.bump();
        Ok(())
    }

    /// Die Fangpunkte aller sichtbaren Ebenen.
    pub fn snap_points(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.snap_layers().flat_map(|(_, p)| p.iter().copied())
    }

    /// Die Fangpunkte je sichtbarer Ebene (Kennung der Ebene, Punkte).
    pub fn snap_layers(&self) -> impl Iterator<Item = (&str, &[[f64; 2]])> + '_ {
        self.snap
            .iter()
            .filter(|(k, _)| self.index(k).is_none_or(|i| self.layers[i].info.visible))
            .map(|(k, p)| (k.as_str(), p.as_slice()))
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
