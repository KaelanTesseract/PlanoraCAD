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
    icons: Vec<Option<PathBuf>>,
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

/// Löst die Symbolschlüssel der Knoten zu Dateien im Paket des Plug-ins (`icons/`) auf; ohne
/// Datei gilt das Vorgabesymbol. Kein Netz.
fn resolve_icons(host: &PluginHost, id: &str, nodes: &[TreeNode]) -> Vec<Option<PathBuf>> {
    let dir = installed_entry(host, id)
        .and_then(|e| e.active.and_then(|a| e.found.get(a)))
        .map(|f| f.dir.join("icons"));
    let mut seen: BTreeMap<&str, Option<PathBuf>> = BTreeMap::new();
    nodes
        .iter()
        .map(|n| {
            let key = n.icon.as_deref()?;
            let dir = dir.as_ref()?;
            seen.entry(key)
                .or_insert_with(|| icon_file(dir, key))
                .clone()
        })
        .collect()
}

/// Das Verzeichnis des Pakets des laufenden Plug-ins `id` (Quelle der Bilder seiner Fläche).
pub fn package_dir(host: &PluginHost, id: &str) -> Option<PathBuf> {
    installed_entry(host, id)
        .and_then(|e| e.active.and_then(|a| e.found.get(a)))
        .map(|f| f.dir.clone())
}

/// Die Bilddatei zum Paketpfad `rel` (mit `/` getrennt, relativ zum Paket) unter `dir`. Pfade
/// aus dem Paket hinaus (absolut, `..`, `\`, `:`) und überlange Pfade werden abgelehnt; es muss
/// eine Datei sein.
pub fn package_image(dir: &Path, rel: &str) -> Option<PathBuf> {
    let plain = !rel.is_empty()
        && rel.len() <= 256
        && !rel.contains(['\\', ':'])
        && rel
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..");
    if !plain {
        return None;
    }
    let file = dir.join(rel);
    file.is_file().then_some(file)
}

/// Die Symboldatei zum Schlüssel `key` in `dir` (mit oder ohne `.png`); Schlüssel mit Pfadteilen
/// werden abgelehnt.
fn icon_file(dir: &Path, key: &str) -> Option<PathBuf> {
    let plain = !key.is_empty()
        && key.len() <= 256
        && !key.contains(['/', '\\', ':'])
        && key != "."
        && key != "..";
    if !plain {
        return None;
    }
    [key.to_string(), format!("{key}.png")]
        .into_iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// Das Symbol der Datei `path` als Textur (PNG, höchstens 256 × 256 Pixel); gemerkt je Datei.
/// Ohne lesbare Datei `None` (dann das Vorgabesymbol).
pub fn icon_texture(ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
    // Mit Änderungszeit und Größe: wird die Datei ersetzt (Update des Plug-ins), lädt sie neu.
    let stamp = std::fs::metadata(path)
        .ok()
        .map(|m| (m.len(), m.modified().ok()));
    let id = egui::Id::unique(("plugin-icon", path, stamp));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let tex = load_png(path).map(|img| {
        ctx.load_texture(
            format!("plugin-icon:{}", path.display()),
            img,
            egui::TextureOptions::LINEAR,
        )
    });
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// Liest ein PNG (Grenzen: 256 KiB Datei, 256 × 256 Pixel).
fn load_png(path: &Path) -> Option<egui::ColorImage> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 256 * 1024 {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let info = reader.info();
    if info.width > 256 || info.height > 256 {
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
    fn icon_keys_cannot_leave_the_icons_folder() {
        let dir = std::env::temp_dir().join(format!("planora-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("stern.png"), b"x").unwrap();
        std::fs::write(dir.join("roh"), b"x").unwrap();
        assert_eq!(icon_file(&dir, "stern"), Some(dir.join("stern.png")));
        assert_eq!(icon_file(&dir, "roh"), Some(dir.join("roh")));
        for bad in ["", "..", ".", "../stern", "a/b", r"a\b", "c:stern", "fehlt"] {
            assert_eq!(icon_file(&dir, bad), None, "{bad}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
        assert!(load_png(&ok).is_some());
        std::fs::write(dir.join("kaputt.png"), b"kein png").unwrap();
        assert!(load_png(&dir.join("kaputt.png")).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
