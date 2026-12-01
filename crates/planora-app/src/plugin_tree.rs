//! Plug-ins Etappe 2, Task 6: Baumknoten der Plug-ins im Modellbrowser.
//!
//! Jedes laufende Plug-in, dessen `tree()` mindestens einen Knoten liefert, bekommt eine
//! Wurzelzeile mit seinem Namen; darunter stehen seine Knoten. Die Knoten kommen aus einem
//! Zwischenspeicher je (Tab, Plug-in): `tree()` wird nur neu gerufen, wenn sich etwas geändert
//! haben kann (nach einem `commit` im Tab, nach Rückgängig/Wiederholen, das den Abschnitt des
//! Plug-ins ändert, nach einem Tab-Wechsel, nach Öffnen und Schließen, nach Start oder
//! Neustart des Plug-ins und nach Auge oder Befehl am Knoten), nie in jedem Bild. Ein Plug-in,
//! das nicht (mehr) läuft, verliert seine Knoten; der graue Knoten bleibt den nicht
//! installierten Plug-ins und den beschädigten Daten eines installierten Plug-ins
//! ([`crate::plugin_document::tree_nodes`]).

use crate::canvas::registry::{WsRef, name};
use crate::drawing_state::WorkArea;
use crate::plugin_document::{
    NodeCommand, PluginTreeNode, installed_entry, publish, removable, tree_nodes,
};
use crate::plugin_icons::Icon;
use crate::workspace::Workspace;
use planora_plugin_host::runtime::{TreeEvent, TreeNode};
use planora_plugin_host::{EntryState, PluginHost};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Was der Browser einem Plug-in über einen Knoten melden will (Klick, Auge, Befehl aus dem
/// Rechtsklick-Menü); [`deliver`] gibt es an das Plug-in.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRequest {
    pub plugin: String,
    /// Der Arbeitsbereich, zu dessen Baum der Knoten gehört (`None`: der Baum des Plug-ins im
    /// Modellbrowser).
    pub workspace: Option<String>,
    pub node: String,
    pub event: TreeEvent,
}

/// Die abgefragten Knoten eines Plug-ins mit den aufgelösten Symboldateien.
#[derive(Debug)]
struct Fetched {
    nodes: Vec<TreeNode>,
    icons: Vec<Option<Icon>>,
}

/// Wovon der fertige Knotenbaum eines Tabs abhängt: wenn das gleich bleibt, wird er nicht neu
/// gebaut.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BuildKey {
    tab: u64,
    version: u64,
    /// Der Plug-in-Arbeitsbereich des Tabs: zeigt der Browser dessen Baum statt der Plug-in-Bäume.
    area: Option<WsRef>,
    /// Kennung, Größe des Abschnitts und ob das Plug-in installiert ist (Beschriftung des Knotens).
    missing: Vec<(String, u64, bool)>,
    language: String,
}

/// Zwischenspeicher der Baumknoten (Teil von [`crate::plugin_document::PluginDocument`]).
#[derive(Default)]
pub struct PluginTree {
    /// Je (Tab, Plug-in, Arbeitsbereich); ohne Arbeitsbereich der Baum des Plug-ins.
    cache: BTreeMap<(u64, String, Option<String>), Fetched>,
    /// Laufende Plug-ins mit ihrer Generation beim letzten Durchgang (Start und Neustart).
    running: BTreeMap<String, u64>,
    /// Wie oft `tree()` gerufen wurde (für Tests).
    fetches: u64,
    /// Wächst mit jeder Änderung des Zwischenspeichers.
    version: u64,
    built: Option<BuildKey>,
}

impl PluginTree {
    /// Der Baum von `plugin` im Tab `tab` ist veraltet und wird beim nächsten Durchgang neu
    /// abgefragt (wenn das Tab aktiv ist).
    pub fn invalidate(&mut self, tab: u64, plugin: &str) {
        let before = self.cache.len();
        self.cache
            .retain(|(t, p, _), _| !(*t == tab && p == plugin));
        if self.cache.len() != before {
            self.version += 1;
        }
    }

    /// Alle Bäume aller Tabs sind veraltet (die Umgebung hat gewechselt: Beschriftungen).
    pub fn invalidate_all(&mut self) {
        if !self.cache.is_empty() {
            self.cache.clear();
            self.version += 1;
        }
    }

    /// Alle Bäume des Tabs sind veraltet.
    pub fn invalidate_tab(&mut self, tab: u64) {
        let before = self.cache.len();
        self.cache.retain(|(t, ..), _| *t != tab);
        if self.cache.len() != before {
            self.version += 1;
        }
    }

    /// Wie oft `tree()` bisher gerufen wurde.
    pub fn fetches(&self) -> u64 {
        self.fetches
    }
}

/// Gibt die Wünsche des Browsers an die Plug-ins: Auswählen (nur lesend), Sichtbarkeit und
/// Befehl (dürfen das Dokument ändern; ein `commit` wird danach als Schritt angelegt). Ein
/// Befehl, den das Plug-in nicht angemeldet hat, entfällt. Nach Auge und Befehl ist der Baum
/// des Plug-ins veraltet.
pub fn deliver(ws: &mut Workspace) {
    let requests = std::mem::take(&mut ws.active_tab_mut().state.plugin_tree_events);
    for r in requests {
        let running = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.id == r.plugin && e.state == EntryState::Running);
        if !running {
            continue;
        }
        if let TreeEvent::Command(c) = &r.event {
            let full = format!("{}.{c}", r.plugin);
            if !ws.plugins.host.commands().iter().any(|k| k.full_id == full) {
                continue;
            }
        }
        publish(ws);
        let select = r.event == TreeEvent::Select;
        match &r.workspace {
            Some(w) => ws
                .plugins
                .host
                .workspace_tree_event(&r.plugin, w, &r.node, r.event),
            None => ws.plugins.host.tree_event(&r.plugin, &r.node, r.event),
        }
        crate::plugin_document::apply_commits(ws);
        if !select {
            let tab = ws.active_tab().id;
            ws.plugins.document.tree.invalidate(tab, &r.plugin);
        }
    }
}

/// Ein Durchgang je Bild: Knoten ausgeschiedener oder neu gestarteter Plug-ins verwerfen, für
/// das aktive Tab fehlende Bäume abfragen und die Zeilen des Browsers bauen, wenn sich etwas
/// geändert hat. Setzt voraus, dass [`publish`] das aktive Tab bereitgelegt hat.
pub fn refresh(ws: &mut Workspace) {
    let tab = ws.active_tab().id;
    let open: BTreeSet<u64> = ws.tabs.iter().map(|t| t.id).collect();
    let now: BTreeMap<String, u64> = ws
        .plugins
        .host
        .entries()
        .iter()
        .filter(|e| e.state == EntryState::Running)
        .map(|e| (e.id.clone(), ws.plugins.generation(&e.id)))
        .collect();
    let plugins = &mut ws.plugins;
    let tree = &mut plugins.document.tree;
    // Geschlossene Tabs, nicht mehr laufende und neu gestartete Plug-ins: Knoten fort.
    let before = tree.cache.len();
    let old = std::mem::take(&mut tree.running);
    tree.cache.retain(|(t, p, _), _| {
        open.contains(t)
            && now
                .get(p)
                .is_some_and(|g| old.get(p).is_none_or(|o| o == g))
    });
    if tree.cache.len() != before {
        tree.version += 1;
    }
    tree.running = now.clone();
    // Fehlende Bäume des aktiven Tabs abfragen.
    for id in now.keys() {
        if tree.cache.contains_key(&(tab, id.clone(), None)) {
            continue;
        }
        // Ein Fehler (Grenze verletzt, Ausfall) zeigt keine Knoten; der Zwischenspeicher
        // verhindert, dass er jedes Bild neu auftritt.
        let nodes = plugins.host.tree(id).unwrap_or_default();
        tree.fetches += 1;
        let icons = resolve_icons(&plugins.host, id, &nodes);
        tree.cache
            .insert((tab, id.clone(), None), Fetched { nodes, icons });
        tree.version += 1;
    }
    // Der Baum des Arbeitsbereichs, den der Tab zeigt (nur der; die übrigen bleiben ungefragt).
    let area = match ws.active_tab().state.drawing_ui.area {
        WorkArea::Plugin(w) => name(w).map(|n| (w, n)),
        _ => None,
    };
    let plugins = &mut ws.plugins;
    let tree = &mut plugins.document.tree;
    if let Some((_, (plugin, workspace))) = &area {
        let key = (tab, plugin.clone(), Some(workspace.clone()));
        if now.contains_key(plugin) && !tree.cache.contains_key(&key) {
            let nodes = plugins
                .host
                .workspace_tree(plugin, workspace)
                .unwrap_or_default();
            tree.fetches += 1;
            let icons = resolve_icons(&plugins.host, plugin, &nodes);
            tree.cache.insert(key, Fetched { nodes, icons });
            tree.version += 1;
        }
    }
    let sections = ws.active_tab().state.document.plugin_sections();
    // Graue Knoten: Daten fehlender Plug-ins und beschädigte Daten installierter.
    let missing: Vec<(String, u64, bool)> = sections
        .iter()
        .filter(|(id, s)| removable(&ws.plugins.host, id, s))
        .map(|(id, s)| {
            (
                id.clone(),
                s.len(),
                installed_entry(&ws.plugins.host, id).is_some(),
            )
        })
        .collect();
    let key = BuildKey {
        tab,
        version: ws.plugins.document.tree.version,
        area: area.as_ref().map(|(w, _)| *w),
        missing,
        language: planora_i18n::current().id().to_string(),
    };
    if ws.plugins.document.tree.built.as_ref() == Some(&key) {
        return;
    }
    // Im Arbeitsbereich eines Plug-ins zeigt der Browser nur dessen Baum.
    let rows = match &area {
        Some((_, (plugin, workspace))) => workspace_rows(
            &ws.plugins.host,
            &ws.plugins.document.tree,
            tab,
            (plugin, workspace),
        ),
        None => {
            let mut rows = roots(&ws.plugins.host, &ws.plugins.document.tree, tab);
            rows.extend(tree_nodes(&ws.plugins.host, sections));
            rows
        }
    };
    ws.plugins.document.tree.built = Some(key);
    let state = &mut ws.active_tab_mut().state;
    if state.plugin_nodes != rows {
        state.plugin_nodes = rows;
    }
}

/// Die Zeilen der laufenden Plug-ins im Tab `tab`: je Plug-in mit mindestens einem Knoten die
/// Wurzel mit dem Namen, danach seine Knoten.
fn roots(host: &PluginHost, tree: &PluginTree, tab: u64) -> Vec<PluginTreeNode> {
    let commands = host.commands();
    let mut rows = Vec::new();
    for e in host.entries() {
        if e.state != EntryState::Running {
            continue;
        }
        let Some(f) = tree.cache.get(&(tab, e.id.clone(), None)) else {
            continue;
        };
        if f.nodes.is_empty() {
            continue;
        }
        rows.push(PluginTreeNode {
            plugin: e.id.clone(),
            label: crate::plugins::entry_name(e),
            fold: fold_key(&e.id, ""),
            root: true,
            has_children: true,
            ..Default::default()
        });
        push_nodes(&mut rows, e.id.as_str(), (&e.id, None), f, &commands, 1);
    }
    rows
}

/// Die Zeilen des Baums von `workspace` im Tab `tab`: nur die Knoten des Arbeitsbereichs, ohne
/// Wurzelzeile, die obersten in Tiefe 0.
fn workspace_rows(
    host: &PluginHost,
    tree: &PluginTree,
    tab: u64,
    (plugin, workspace): (&str, &str),
) -> Vec<PluginTreeNode> {
    let Some(f) = tree
        .cache
        .get(&(tab, plugin.to_string(), Some(workspace.to_string())))
    else {
        return Vec::new();
    };
    let commands = host.commands();
    let mut rows = Vec::new();
    push_nodes(
        &mut rows,
        plugin,
        (plugin, Some(workspace)),
        f,
        &commands,
        0,
    );
    rows
}

/// Hängt die Zeilen der Knoten `f` an `rows`; die obersten Knoten stehen in Tiefe `top`.
/// `owner` bestimmt den Schlüssel zum Auf- und Zuklappen (Plug-in, Arbeitsbereich).
fn push_nodes(
    rows: &mut Vec<PluginTreeNode>,
    plugin: &str,
    owner: (&str, Option<&str>),
    f: &Fetched,
    commands: &[planora_plugin_host::PluginCommand],
    top: u16,
) {
    let e_id = plugin;
    let key = match owner.1 {
        Some(w) => format!("{}/{w}", owner.0),
        None => owner.0.to_string(),
    };
    let parents: BTreeSet<&str> = f.nodes.iter().filter_map(|n| n.parent.as_deref()).collect();
    let mut depth: BTreeMap<&str, u16> = BTreeMap::new();
    for (n, icon) in f.nodes.iter().zip(&f.icons) {
        // Ein Kind vor seinem Elternknoten (oder ohne ihn) bräche die Reihenfolge: weglassen.
        // (Der Host lehnt solche Bäume schon ab; das hier ist die zweite Sicherung.)
        let d = match n.parent.as_deref() {
            None => top,
            Some(p) => match depth.get(p) {
                Some(p) => p + 1,
                None => continue,
            },
        };
        depth.insert(&n.id, d);
        let full = |c: &str| format!("{e_id}.{c}");
        rows.push(PluginTreeNode {
            plugin: e_id.to_string(),
            workspace: owner.1.map(str::to_string),
            label: n.label.clone(),
            node: Some(n.id.clone()),
            fold: fold_key(&key, &n.id),
            depth: d,
            has_children: parents.contains(n.id.as_str()),
            icon: icon.clone(),
            visible: n.visible,
            tooltip: n.tooltip.clone(),
            commands: n
                .commands
                .iter()
                .filter_map(|c| {
                    commands
                        .iter()
                        .find(|k| k.full_id == full(c))
                        .map(|k| NodeCommand {
                            command: k.command.clone(),
                            label: k.label.clone(),
                        })
                })
                .collect(),
            ..Default::default()
        });
    }
}

/// Schlüssel zum Auf- und Zuklappen eines Knotens (leere Knotenkennung: die Wurzel).
fn fold_key(plugin: &str, node: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (plugin, node).hash(&mut h);
    h.finish()
}

/// Löst die Symbolschlüssel der Knoten zu Symbolen im Paket des Plug-ins (`icons/`) auf; welche
/// Datei gilt (hell/dunkel, 1×/2×), entscheidet erst das Zeichnen. Ohne Datei gilt das
/// Vorgabesymbol. Kein Netz.
fn resolve_icons(host: &PluginHost, id: &str, nodes: &[TreeNode]) -> Vec<Option<Icon>> {
    nodes
        .iter()
        .map(|n| crate::plugin_icons::icon_of(host, id, n.icon.as_deref()?))
        .collect()
}

/// Das Verzeichnis des Pakets des laufenden Plug-ins `id` (Quelle der Bilder seiner Fläche).
pub fn package_dir(host: &PluginHost, id: &str) -> Option<PathBuf> {
    installed_entry(host, id)
        .and_then(|e| e.active.and_then(|a| e.found.get(a)))
        .map(|f| f.dir.clone())
}

/// Größte Bilddatei eines Plug-ins (PNG oder SVG, Symbole und Bilder der Fläche).
pub const MAX_IMAGE_BYTES: u64 = 256 * 1024;

/// Ist `rel` ein einfacher Paketpfad (mit `/` getrennt, relativ, ohne `..`, `\`, `:`, höchstens
/// 256 Bytes)? Ohne Plattenzugriff.
fn plain_rel(rel: &str) -> bool {
    !rel.is_empty()
        && rel.len() <= 256
        && !rel.contains(['\\', ':'])
        && rel
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Die Bilddatei zum Paketpfad `rel` (mit `/` getrennt, relativ zum Paket) unter `dir`. Pfade
/// aus dem Paket hinaus (absolut, `..`, `\`, `:`) und überlange Pfade werden abgelehnt; es muss
/// eine Datei sein, und kein Teil des Pfads darf ein Verweis sein (symbolischer Link, Junction):
/// derselbe Link-Helfer wie für den Ordner der Plug-ins
/// ([`crate::plugin_files::below_without_links`]). Fasst die Platte an: nicht je Bild rufen,
/// dafür [`crate::canvas::view::image_of`].
pub fn package_image(dir: &Path, rel: &str) -> Option<PathBuf> {
    if !plain_rel(rel) {
        return None;
    }
    crate::plugin_files::below_without_links(dir, rel, crate::plugin_files::Use::Read).ok()
}

/// Größe und Änderungszeit einer Datei: Ändert sich das, ist es eine andere Datei.
type Stamp = Option<(u64, Option<std::time::SystemTime>)>;

fn stamp_of(path: &Path) -> Stamp {
    std::fs::metadata(path)
        .ok()
        .map(|m| (m.len(), m.modified().ok()))
}

/// Eine geladene Textur mit dem Stempel ihrer Datei; `used`: im laufenden Paketstand gezeichnet.
struct Stored {
    stamp: Stamp,
    tex: Option<egui::TextureHandle>,
    used: bool,
}

/// Die Bilder der Plug-ins je (Datei, größte Kantenlänge) eines Fensters (im Speicher des
/// egui-Kontexts). Ein Treffer fasst die Platte nicht an. Erst ein neuer Stand der Pakete
/// ([`note_package_stand`]: Start, Neustart, Update eines Plug-ins) prüft die Dateien einmal:
/// Unveränderte, im alten Stand gezeichnete Bilder bleiben; geänderte, verschwundene und nicht
/// mehr gezeichnete fallen weg, ihre Texturen werden freigegeben (sobald niemand sonst sie hält).
#[derive(Default)]
struct ImageStore {
    stand: u64,
    entries: BTreeMap<(PathBuf, u32), Stored>,
    /// Plattenzugriffe je Datei (für Prüfungen).
    reads: BTreeMap<PathBuf, u32>,
}

type SharedStore = std::sync::Arc<std::sync::Mutex<ImageStore>>;

fn store(ctx: &egui::Context) -> SharedStore {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<SharedStore>(egui::Id::unique("plugin-images"))
            .clone()
    })
}

fn lock_store(s: &SharedStore) -> std::sync::MutexGuard<'_, ImageStore> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

/// Meldet den Stand der Plug-in-Pakete (in jedem Bild; wechselt mit jedem Start, Neustart und
/// Update eines Plug-ins). Nur ein neuer Stand prüft die gemerkten Bilder (siehe [`ImageStore`]).
pub fn note_package_stand(ctx: &egui::Context, stand: u64) {
    let s = store(ctx);
    let mut st = lock_store(&s);
    if st.stand == stand {
        return;
    }
    st.stand = stand;
    let ImageStore { entries, reads, .. } = &mut *st;
    entries.retain(|(path, _), e| {
        if !e.used {
            return false;
        }
        *reads.entry(path.clone()).or_default() += 1;
        stamp_of(path) == e.stamp
    });
    for e in entries.values_mut() {
        e.used = false;
    }
}

/// Der Stand der Plug-in-Pakete für [`note_package_stand`]: laufende Plug-ins mit Generation.
pub fn package_stand(host: &PluginHost) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for e in host.entries() {
        (&e.id, host.generation(&e.id)).hash(&mut h);
    }
    h.finish()
}

/// Für Prüfungen: Wie oft das Programm die Bilddatei `path` auf der Platte angefasst hat.
#[doc(hidden)]
pub fn icon_disk_reads(ctx: &egui::Context, path: &Path) -> u32 {
    let s = store(ctx);
    let st = lock_store(&s);
    st.reads.get(path).copied().unwrap_or(0)
}

/// Die Textur zur Datei `path` (Schlüssel) aus dem Speicher des Fensters; fehlt sie, lädt `load`
/// sie einmal (auch ein Fehlschlag wird gemerkt).
pub(crate) fn cached_texture(
    ctx: &egui::Context,
    path: &Path,
    max_px: u32,
    load: impl FnOnce() -> Option<egui::ColorImage>,
) -> Option<egui::TextureHandle> {
    let s = store(ctx);
    let mut st = lock_store(&s);
    let key = (path.to_path_buf(), max_px);
    if let Some(e) = st.entries.get_mut(&key) {
        e.used = true;
        return e.tex.clone();
    }
    *st.reads.entry(key.0.clone()).or_default() += 1;
    let stamp = stamp_of(path);
    let tex = load().map(|img| {
        ctx.load_texture(
            format!("plugin-icon:{}", path.display()),
            img,
            egui::TextureOptions::LINEAR,
        )
    });
    st.entries.insert(
        key,
        Stored {
            stamp,
            tex: tex.clone(),
            used: true,
        },
    );
    tex
}

/// Das Bild `rel` aus dem Paketordner `dir` als Textur (höchstens 256 × 256 Pixel): Pfadform
/// ohne Platte, danach aus dem Speicher; nur beim ersten Mal (und nach einem neuen Paketstand)
/// mit Verweisprüfung ([`package_image`]) von der Platte.
pub(crate) fn package_texture(
    ctx: &egui::Context,
    dir: &Path,
    rel: &str,
) -> Option<egui::TextureHandle> {
    if !plain_rel(rel) {
        return None;
    }
    cached_texture(ctx, &dir.join(rel), 256, || {
        load_image(&package_image(dir, rel)?, 256)
    })
}

/// Das Symbol der Datei `path` als Textur (PNG höchstens 256 × 256 Pixel, `@2x`-Dateien 512 ×
/// 512; SVG wird auf höchstens so viel gerastert); gemerkt je Datei und Paketstand.
/// Ohne lesbare Datei `None` (dann das Vorgabesymbol).
pub fn icon_texture(ctx: &egui::Context, path: &Path, max_px: u32) -> Option<egui::TextureHandle> {
    cached_texture(ctx, path, max_px, || load_image(path, max_px))
}

/// Liest ein Bild (höchstens [`MAX_IMAGE_BYTES`]): `.svg` wird gerastert
/// ([`crate::plugin_icons::rasterize_svg`]), sonst PNG mit höchstens `max_px` × `max_px` Pixeln.
fn load_image(path: &Path, max_px: u32) -> Option<egui::ColorImage> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return None;
    }
    let svg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if svg {
        crate::plugin_icons::rasterize_svg(&bytes, max_px)
    } else {
        decode_png(&bytes, max_px)
    }
}

/// Liest ein PNG mit höchstens `max_px` × `max_px` Pixeln.
fn decode_png(bytes: &[u8], max_px: u32) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let info = reader.info();
    if info.width > max_px || info.height > max_px {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (frame.width as usize, frame.height as usize);
    let data = &buf[..frame.buffer_size()];
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == w * h * 4).then(|| egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_icon_loads_within_limits() {
        let dir = std::env::temp_dir().join(format!("planora-png-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[255; 16]).unwrap();
        }
        let ok = dir.join("ok.png");
        std::fs::write(&ok, &bytes).unwrap();
        assert!(load_image(&ok, 256).is_some());
        std::fs::write(dir.join("kaputt.png"), b"kein png").unwrap();
        assert!(load_image(&dir.join("kaputt.png"), 256).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
