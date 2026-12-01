//! Vorschau in einem Plug-in-Dialog (Plug-ins Etappe 3, Task 14): `preview(id, höhe, bytes)` zeigt
//! Zeichenbefehle wie die Zeichenfläche, aber in einer eigenen kleinen Welt. Die Ansicht passt
//! sich jedes Bild ein; es gibt kein Fangen, Ziehen, Wählen und kein Ereignis ans Plug-in.
//!
//! Das Netz wird erst beim ersten Zeichnen gebaut (dann kennt es das Thema und baut nicht
//! zweimal) und danach nur neu, wenn die Bytes ersetzt werden ([`PreviewCache::new`]) oder das
//! Thema oder der Maßstab wechseln, nicht je Bild.

use super::mesh::{self, LayerCache};
use super::store::CanvasStore;
use super::view;
use super::xform::CanvasXform;
use egui::{Sense, Stroke, StrokeKind, Ui, vec2};
use planora_plugin_api::draw;
use planora_plugin_host::MAX_PREVIEW_ELEMENTS;
use std::path::PathBuf;
use std::time::Instant;

/// Name der einen Ebene in der kleinen Welt.
const LAYER: &str = "vorschau";

/// Die kleine Welt einer Vorschau samt Netz.
#[derive(Debug)]
pub struct PreviewCache {
    /// Zählt den Inhalt: 1 beim ersten Bau, danach je Ersetzen der Bytes eins mehr.
    pub revision: u64,
    pub store: CanvasStore,
    pub cache: LayerCache,
    /// Wie oft die Welt neu gebaut wurde (Tests prüfen damit, dass der Zwischenspeicher hält).
    pub builds: u32,
}

impl PreviewCache {
    /// Baut die Welt aus den Zeichenbefehlen `bytes`; der Host hat sie beim Öffnen geprüft, ein
    /// Fehler ergibt trotzdem nur eine leere Vorschau. `previous` ist die Vorschau, die ersetzt
    /// wird: Sie zählt `builds` und `revision` weiter.
    pub fn new(bytes: &[u8], previous: Option<&PreviewCache>) -> PreviewCache {
        let mut store = CanvasStore::default();
        if let Ok(mut els) = draw::read_elements(bytes, MAX_PREVIEW_ELEMENTS) {
            // Ohne Kennung: Die Vorschau wählt nichts, doppelte Kennungen sind kein Fehler.
            for e in &mut els {
                e.id = 0;
            }
            let _ = store.upsert(LAYER, els);
        }
        // Noch kein Netz: Es entsteht beim ersten Zeichnen, gleich für das richtige Thema.
        let cache = LayerCache::default();
        PreviewCache {
            revision: previous.map_or(1, |p| p.revision + 1),
            store,
            cache,
            builds: previous.map_or(1, |p| p.builds + 1),
        }
    }
}

/// Zeichnet die Vorschau, `width` Punkte breit (die Breite der Wertespalte des Dialogs, wie die
/// übrigen Felder) und `height` hoch. Passt die Ansicht ein; reagiert auf nichts.
pub fn show(
    ui: &mut Ui,
    width: f32,
    height: f32,
    p: &mut PreviewCache,
    package_dir: Option<&PathBuf>,
) {
    let size = vec2(width.max(40.0), height.max(1.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let dark = ui.visuals().dark_mode;
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
        StrokeKind::Inside,
    );
    let Some(bounds) = p.store.bounds() else {
        return;
    };
    let mut x = CanvasXform::default();
    x.fit(rect, bounds);
    p.cache.set_dark(dark);
    p.cache.update(&p.store, x.px_per_mm, Instant::now());
    if let Some(wait) = p.cache.pending() {
        ui.ctx().request_repaint_after(wait);
    }
    let ctx = ui.ctx().clone();
    mesh::paint(&painter, &p.cache, &p.store, &x, rect, &|path| {
        view::image_of(&ctx, package_dir, path)
    });
}
