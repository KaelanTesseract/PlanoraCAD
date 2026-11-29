//! Die Zeichenfläche im Test-Host (`canvas.*`), je Dokument und Arbeitsbereich, wie im Programm.
//!
//! Reihenfolge der Prüfungen: erst die Bytes (Länge `MAX_CALL_BYTES`, Format, höchstens
//! `MAX_WORKSPACE_ELEMENTS`), Ebenenangaben und Rasterweite; dann der angemeldete
//! Arbeitsbereich (in `init` noch keiner), die Programmdienste und ein offenes Dokument. Lesende
//! Aufrufe dürfen zeichnen. Grenzen der Ablage: Kennungen eindeutig über die Ebenen,
//! `MAX_WORKSPACE_ELEMENTS` Elemente und `max-layers` Ebenen.

use super::texte::t;
use super::{MAX_COMMAND_STRING, TestHost, Zustand, grenze_usize};
use crate::Result;
use crate::draw::{self, DrawError, Element};
use crate::types::{CanvasEvent, ColorRole, LayerColor, LayerInfo, ToolEnd};
use std::collections::{BTreeMap, BTreeSet};

/// Eine Ebene mit ihren Elementen (Kennung 0: nicht wählbar, ohne Kennung abgelegt).
struct Ebene {
    info: LayerInfo,
    elemente: BTreeMap<u64, Element>,
    anonym: Vec<Element>,
}

impl Ebene {
    fn neu(info: LayerInfo) -> Ebene {
        Ebene {
            info,
            elemente: BTreeMap::new(),
            anonym: Vec::new(),
        }
    }

    fn anzahl(&self) -> usize {
        self.elemente.len() + self.anonym.len()
    }
}

/// Die Ablage eines Arbeitsbereichs.
#[derive(Default)]
pub(crate) struct Ablage {
    ebenen: Vec<Ebene>,
    gesamt: usize,
    auswahl: BTreeSet<u64>,
    fangpunkte: BTreeMap<String, Vec<[f64; 2]>>,
    pub(crate) werkzeug: bool,
}

/// Die Zeichenflächen eines Dokuments je Arbeitsbereich.
pub(crate) type Flaeche = BTreeMap<String, Ablage>;

/// Eine Ebene, die ein `upsert` neu anlegt: sichtbar, wählbar, Vordergrund.
fn frische_ebene(id: &str, order: i32) -> LayerInfo {
    LayerInfo {
        id: id.to_string(),
        label_key: id.to_string(),
        order,
        visible: true,
        selectable: true,
        color: LayerColor::Role(ColorRole::Foreground),
    }
}

fn zu_viele_ebenen() -> String {
    t(
        "zu-viele-ebenen",
        &[("max", &grenze_usize("max-layers").to_string())],
    )
}

impl Ablage {
    fn index(&self, layer: &str) -> Option<usize> {
        self.ebenen.iter().position(|l| l.info.id == layer)
    }

    fn besitzer(&self, id: u64) -> Option<usize> {
        self.ebenen
            .iter()
            .position(|l| l.elemente.contains_key(&id))
    }

    fn waehlbar(&self, id: u64) -> bool {
        id != 0
            && self
                .besitzer(id)
                .is_some_and(|i| self.ebenen[i].info.visible && self.ebenen[i].info.selectable)
    }

    fn auswahl_kuerzen(&mut self) {
        let alt = std::mem::take(&mut self.auswahl);
        self.auswahl = alt.into_iter().filter(|id| self.waehlbar(*id)).collect();
    }

    /// Ganz oder gar nicht: scheitert die Prüfung, bleibt alles wie es war.
    fn upsert(&mut self, layer: &str, els: Vec<Element>) -> Result<()> {
        let at = self.index(layer);
        let mut neu = BTreeSet::new();
        let mut anonym = 0usize;
        let mut ersetzt = 0usize;
        for e in &els {
            if e.id == 0 {
                anonym += 1;
                continue;
            }
            match (self.besitzer(e.id), at) {
                (Some(o), Some(a)) if o == a => {
                    if neu.insert(e.id) {
                        ersetzt += 1;
                    }
                }
                (Some(_), _) => {
                    return Err(t("kennung-doppelt", &[("id", &e.id.to_string())]));
                }
                (None, _) => {
                    neu.insert(e.id);
                }
            }
        }
        let gesamt = self.gesamt + neu.len() - ersetzt + anonym;
        if gesamt > draw::MAX_WORKSPACE_ELEMENTS {
            let max = draw::MAX_WORKSPACE_ELEMENTS.to_string();
            return Err(t("zu-viele-elemente", &[("max", &max)]));
        }
        if at.is_none() && self.ebenen.len() >= grenze_usize("max-layers") {
            return Err(zu_viele_ebenen());
        }
        let at = at.unwrap_or_else(|| {
            let order = self
                .ebenen
                .iter()
                .map(|l| l.info.order)
                .max()
                .map_or(0, |o| o.saturating_add(1));
            self.ebenen.push(Ebene::neu(frische_ebene(layer, order)));
            self.ebenen.len() - 1
        });
        let l = &mut self.ebenen[at];
        for e in els {
            if e.id == 0 {
                l.anonym.push(e);
            } else {
                l.elemente.insert(e.id, e);
            }
        }
        self.gesamt = gesamt;
        Ok(())
    }

    fn remove(&mut self, layer: &str, ids: &[u64]) {
        let Some(at) = self.index(layer) else {
            return;
        };
        for id in ids {
            if *id != 0 && self.ebenen[at].elemente.remove(id).is_some() {
                self.gesamt -= 1;
            }
        }
        self.auswahl_kuerzen();
    }

    fn clear_layer(&mut self, layer: &str) {
        let Some(at) = self.index(layer) else {
            return;
        };
        let l = &mut self.ebenen[at];
        self.gesamt -= l.anzahl();
        l.elemente.clear();
        l.anonym.clear();
        self.auswahl_kuerzen();
    }

    fn set_layers(&mut self, infos: Vec<LayerInfo>) -> Result<()> {
        let mut genannt = BTreeSet::new();
        let neu = infos
            .iter()
            .filter(|i| genannt.insert(i.id.clone()) && self.index(&i.id).is_none())
            .count();
        if self.ebenen.len() + neu > grenze_usize("max-layers") {
            return Err(zu_viele_ebenen());
        }
        let mut alt: Vec<Option<Ebene>> = std::mem::take(&mut self.ebenen)
            .into_iter()
            .map(Some)
            .collect();
        let mut gesehen = BTreeSet::new();
        let mut ebenen = Vec::with_capacity(infos.len());
        for info in infos {
            if !gesehen.insert(info.id.clone()) {
                continue;
            }
            let gefunden = alt
                .iter_mut()
                .find(|l| l.as_ref().is_some_and(|l| l.info.id == info.id))
                .and_then(Option::take);
            let mut l = gefunden.unwrap_or_else(|| Ebene::neu(info.clone()));
            l.info = info;
            ebenen.push(l);
        }
        // Stabil: bei gleicher `order` bleibt die gelieferte Reihenfolge.
        ebenen.sort_by_key(|l| l.info.order);
        ebenen.extend(alt.into_iter().flatten());
        self.ebenen = ebenen;
        self.auswahl_kuerzen();
        Ok(())
    }

    fn set_snap_points(&mut self, layer: &str, p: Vec<[f64; 2]>) -> Result<()> {
        let vorher = self.fangpunkte.get(layer).map_or(0, Vec::len);
        if !p.is_empty() && vorher == 0 && self.fangpunkte.len() >= grenze_usize("max-layers") {
            return Err(zu_viele_ebenen());
        }
        if p.is_empty() {
            self.fangpunkte.remove(layer);
        } else {
            self.fangpunkte.insert(layer.to_string(), p);
        }
        Ok(())
    }
}

/// Ein Aufruf der Zeichenfläche nach dem Lesen der Bytes. Zieh-Ebene, Einpassen, Raster und
/// Hover prüft der Test-Host nur (er zeichnet nicht).
enum Aufruf {
    Upsert(String, Vec<Element>),
    Remove(String, Vec<u64>),
    ClearLayer(String),
    SetLayers(Vec<LayerInfo>),
    SetSnapPoints(String, Vec<[f64; 2]>),
    Pruefen,
    SetSelection(Vec<u64>),
    BeginTool,
    EndTool,
}

/// Liest Zeichendaten mit `lesen`; vorher die Länge gegen `MAX_CALL_BYTES`.
pub(crate) fn zeichenbytes<T>(
    bytes: &[u8],
    lesen: impl FnOnce(&[u8], usize) -> std::result::Result<T, DrawError>,
) -> Result<T> {
    let fehler = |e: DrawError| t("zeichendaten", &[("error", &e.to_string())]);
    if bytes.len() > draw::MAX_CALL_BYTES {
        return Err(fehler(DrawError::TooLarge {
            len: bytes.len(),
            max: draw::MAX_CALL_BYTES,
        }));
    }
    lesen(bytes, draw::MAX_WORKSPACE_ELEMENTS).map_err(fehler)
}

/// Höchstens `max-layers` Ebenen, Kennung und Schlüssel höchstens `MAX_COMMAND_STRING` Bytes.
pub(crate) fn ebenen_pruefen(layers: &[LayerInfo]) -> Result<()> {
    if layers.len() > grenze_usize("max-layers") {
        return Err(zu_viele_ebenen());
    }
    if layers
        .iter()
        .any(|l| l.id.len() > MAX_COMMAND_STRING || l.label_key.len() > MAX_COMMAND_STRING)
    {
        let max = MAX_COMMAND_STRING.to_string();
        return Err(t("befehlstext-lang", &[("max", &max)]));
    }
    Ok(())
}

/// Die Texte eines Aufrufs vor allem anderen (im Programm vor dem Kopieren): ein Arbeitsbereich
/// über `MAX_COMMAND_STRING` Bytes ist unbekannt, eine längere Ebene zu lang.
pub(crate) fn texte_pruefen(workspace: &str, layer: Option<&str>) -> Result<()> {
    if workspace.len() > MAX_COMMAND_STRING {
        return Err(unbekannt(workspace));
    }
    if layer.is_some_and(|l| l.len() > MAX_COMMAND_STRING) {
        let max = MAX_COMMAND_STRING.to_string();
        return Err(t("befehlstext-lang", &[("max", &max)]));
    }
    Ok(())
}

/// „Arbeitsbereich nicht angemeldet“ (der Name auf 64 Zeichen gekürzt).
fn unbekannt(workspace: &str) -> String {
    let w: String = workspace.chars().take(64).collect();
    t("arbeitsbereich-unbekannt", &[("workspace", &w)])
}

/// Die Rasterweite: endlich und größer als 0.
pub(crate) fn raster_pruefen(spacing: f64) -> Result<()> {
    if spacing.is_finite() && spacing > 0.0 {
        Ok(())
    } else {
        Err(t("raster", &[]))
    }
}

impl Zustand {
    /// Führt einen Aufruf in der Ablage von `workspace` aus (Arbeitsbereich, Dienste, Dokument).
    fn flaeche(&mut self, workspace: &str, a: Aufruf) -> Result<()> {
        if !self.arbeitsbereiche.iter().any(|w| w == workspace) {
            return Err(unbekannt(workspace));
        }
        self.dienste_noetig()?;
        let Some(d) = self.dokument.as_mut() else {
            return Err(t("kein-dokument", &[]));
        };
        let s = d.flaeche.entry(workspace.to_string()).or_default();
        match a {
            Aufruf::Upsert(layer, els) => return s.upsert(&layer, els),
            Aufruf::Remove(layer, ids) => s.remove(&layer, &ids),
            Aufruf::ClearLayer(layer) => s.clear_layer(&layer),
            Aufruf::SetLayers(layers) => return s.set_layers(layers),
            Aufruf::SetSnapPoints(layer, p) => return s.set_snap_points(&layer, p),
            Aufruf::Pruefen => {}
            Aufruf::SetSelection(ids) => {
                let neu = ids.into_iter().filter(|id| s.waehlbar(*id)).collect();
                s.auswahl = neu;
            }
            Aufruf::BeginTool => s.werkzeug = true,
            Aufruf::EndTool => s.werkzeug = false,
        }
        Ok(())
    }

    pub(crate) fn flaeche_upsert(&mut self, ws: &str, layer: &str, bytes: &[u8]) -> Result<()> {
        texte_pruefen(ws, Some(layer))?;
        let els = zeichenbytes(bytes, draw::read_elements)?;
        self.flaeche(ws, Aufruf::Upsert(layer.to_string(), els))
    }

    pub(crate) fn flaeche_remove(&mut self, ws: &str, layer: &str, bytes: &[u8]) -> Result<()> {
        texte_pruefen(ws, Some(layer))?;
        let ids = zeichenbytes(bytes, draw::read_ids)?;
        self.flaeche(ws, Aufruf::Remove(layer.to_string(), ids))
    }

    pub(crate) fn flaeche_leeren(&mut self, ws: &str, layer: &str) -> Result<()> {
        texte_pruefen(ws, Some(layer))?;
        self.flaeche(ws, Aufruf::ClearLayer(layer.to_string()))
    }

    pub(crate) fn flaeche_ebenen(&mut self, ws: &str, layers: &[LayerInfo]) -> Result<()> {
        texte_pruefen(ws, None)?;
        ebenen_pruefen(layers)?;
        self.flaeche(ws, Aufruf::SetLayers(layers.to_vec()))
    }

    pub(crate) fn flaeche_fangpunkte(&mut self, ws: &str, layer: &str, b: &[u8]) -> Result<()> {
        texte_pruefen(ws, Some(layer))?;
        let p = zeichenbytes(b, draw::read_points)?;
        self.flaeche(ws, Aufruf::SetSnapPoints(layer.to_string(), p))
    }

    pub(crate) fn flaeche_ziehen(&mut self, ws: &str, bytes: &[u8]) -> Result<()> {
        texte_pruefen(ws, None)?;
        zeichenbytes(bytes, draw::read_ids)?;
        self.flaeche(ws, Aufruf::Pruefen)
    }

    pub(crate) fn flaeche_auswahl(&mut self, ws: &str, bytes: &[u8]) -> Result<()> {
        texte_pruefen(ws, None)?;
        let ids = zeichenbytes(bytes, draw::read_ids)?;
        self.flaeche(ws, Aufruf::SetSelection(ids))
    }

    pub(crate) fn flaeche_einpassen(&mut self, ws: &str) {
        let _ = self.flaeche(ws, Aufruf::Pruefen);
    }

    pub(crate) fn flaeche_raster(&mut self, ws: &str, spacing: f64) -> Result<()> {
        texte_pruefen(ws, None)?;
        raster_pruefen(spacing)?;
        self.flaeche(ws, Aufruf::Pruefen)
    }

    pub(crate) fn flaeche_hover(&mut self, ws: &str) {
        let _ = self.flaeche(ws, Aufruf::Pruefen);
    }

    pub(crate) fn flaeche_werkzeug(&mut self, ws: &str, an: bool) -> Result<()> {
        self.flaeche(
            ws,
            if an {
                Aufruf::BeginTool
            } else {
                Aufruf::EndTool
            },
        )
    }

    /// Der Hinweis am Zeiger (in der Sprache des Plug-ins; leer nimmt ihn weg). Er gehört zum
    /// Plug-in, nicht zu einem Arbeitsbereich, braucht aber die Programmdienste.
    pub(crate) fn flaeche_hinweis(&mut self, text_key: &str) {
        // Ein längerer Schlüssel hat keine Übersetzung: ohne Wirkung.
        if text_key.len() > MAX_COMMAND_STRING || self.dienste_noetig().is_err() {
            return;
        }
        self.zeigerhinweis = (!text_key.is_empty()).then(|| {
            self.texte
                .lookup(&self.sprache, text_key, &[])
                .unwrap_or_else(|| text_key.to_string())
        });
    }

    fn ablage(&self, workspace: &str) -> Option<&Ablage> {
        self.dokument.as_ref()?.flaeche.get(workspace)
    }
}

impl TestHost {
    /// Die Elemente der Ebene `layer` in der Zeichenfläche des Arbeitsbereichs `workspace` im
    /// offenen Dokument: die mit Kennung aufsteigend, danach die ohne Kennung (0).
    pub fn canvas_layer(&self, workspace: &str, layer: &str) -> Vec<draw::Element> {
        let Some(s) = self.z().ablage(workspace) else {
            return Vec::new();
        };
        let Some(l) = s.ebenen.iter().find(|l| l.info.id == layer) else {
            return Vec::new();
        };
        l.elemente.values().chain(&l.anonym).cloned().collect()
    }

    /// Ein Ereignis der Zeichenfläche des Arbeitsbereichs `workspace`, wie es das Programm
    /// schickt (`on-canvas`): Mit laufendem Werkzeug werden `escape` und `context` zu
    /// `tool-ended`, und `tool-ended` beendet das Werkzeug. `tool-ended(cancelled)` ist lesend;
    /// nur Klick, Taste, Esc, Kontextmenü und Ziehen sind Handlungen des Nutzers
    /// (Zwischenablage).
    pub fn canvas_event(&mut self, workspace: &str, e: CanvasEvent) -> Result<()> {
        self.arbeitsbereich_pruefen(workspace)?;
        let werkzeug = self.z().ablage(workspace).is_some_and(|s| s.werkzeug);
        let e = match e {
            CanvasEvent::Escape if werkzeug => CanvasEvent::ToolEnded(ToolEnd::Escape),
            CanvasEvent::Context(_) if werkzeug => CanvasEvent::ToolEnded(ToolEnd::Context),
            e => e,
        };
        if matches!(e, CanvasEvent::ToolEnded(_))
            && let Some(s) = self
                .z_mut()
                .dokument
                .as_mut()
                .and_then(|d| d.flaeche.get_mut(workspace))
        {
            s.werkzeug = false;
        }
        let art = if matches!(e, CanvasEvent::ToolEnded(ToolEnd::Cancelled)) {
            super::LESEN
        } else if matches!(
            e,
            CanvasEvent::PointerDown(_)
                | CanvasEvent::PointerUp(_)
                | CanvasEvent::Key(_)
                | CanvasEvent::Escape
                | CanvasEvent::Context(_)
                | CanvasEvent::DragFinished(_)
        ) {
            super::NUTZER
        } else {
            super::SCHREIBEN
        };
        let w = workspace.to_string();
        let r = self.aufruf(art, |p| p.on_canvas(w, e));
        self.zustellen();
        r
    }
}
