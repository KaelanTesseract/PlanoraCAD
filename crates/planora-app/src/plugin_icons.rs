//! Symbole der Plug-ins: Auflösung zur besten Datei je Design (hell/dunkel) und Maßstab (1×/2×)
//! und die Textur dazu. Dateien liegen im Ordner `icons/` des Pakets: `<name>.png`,
//! `<name>-dark.png`, `<name>@2x.png`, `<name>-dark@2x.png`, jeweils auch als `.svg` (Restpunkte
//! Task 13, K-002; bei gleichem Namen gilt die Endung des Schlüssels, sonst PNG vor SVG). Fehlt
//! eine Variante, gilt die nächstbeste. Kein Netz, kein Verweis (symbolischer Link, Junction).
//!
//! SVG wird geprüft ([`planora_plugin_package::check_svg_icon`]: höchstens 256 KiB, nichts von
//! außen; Positivliste einfacher Formen, Verläufe nur über `fill`/`stroke`, Tiefe höchstens 32)
//! und mit `resvg` auf höchstens `max_px` × `max_px` Pixel gerastert ([`rasterize_svg`]).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use planora_plugin_host::PluginHost;

/// Ab diesem Maßstab (Pixel je Punkt) gelten die `@2x`-Dateien als bessere Wahl.
pub const HI_DPI: f32 = 1.5;

/// Ein Symbol eines Plug-ins: Ordner `icons/` seines Pakets und Schlüssel (mit oder ohne `.png`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IconRef {
    pub dir: PathBuf,
    pub key: String,
}

/// Der Schlüssel ohne `.png`- oder `.svg`-Endung, wenn er gültig ist: nicht leer, höchstens 256
/// Bytes und ohne `/`, `\`, `:` oder `.` (so verlässt er den Ordner nicht; auch `.` und `..`
/// fallen weg) und ohne die Endung `-dark` oder `@2x` (das wären Varianten eines anderen Symbols).
fn base_key(key: &str) -> Option<&str> {
    let base = key
        .strip_suffix(".png")
        .or_else(|| key.strip_suffix(".svg"))
        .unwrap_or(key);
    let variant = base.ends_with("-dark") || base.ends_with("@2x");
    let ok =
        !base.is_empty() && base.len() <= 256 && !base.contains(['/', '\\', ':', '.']) && !variant;
    ok.then_some(base)
}

/// Dateiendungen der Varianten (vor `.png`): hell 1×, hell 2×, dunkel 1×, dunkel 2×. Dazu kommt als
/// fünfte Stelle die Datei ohne Endung.
const SUFFIXES: [&str; 4] = ["", "@2x", "-dark", "-dark@2x"];
const RAW: usize = 4;

/// Die Stellen von `found` in der Reihenfolge der Wahl (die erste vorhandene gilt).
fn order(dark: bool, pixels_per_point: f32) -> &'static [usize] {
    match (dark, pixels_per_point >= HI_DPI) {
        (false, false) => &[0, 1, RAW],
        (false, true) => &[1, 0, RAW],
        (true, false) => &[2, 3, 0, 1, RAW],
        (true, true) => &[3, 2, 1, 0, RAW],
    }
}

/// Geladene Texturen je (Datei, größte Kantenlänge); `None`: nicht ladbar.
type TextureMemo = BTreeMap<(PathBuf, u32), Option<egui::TextureHandle>>;

/// Ein Symbol mit den vorhandenen Dateien. Die Dateien werden einmal beim Bauen gesucht
/// ([`Icon::new`]); das Zeichnen wählt nur noch unter ihnen und fasst die Platte nicht an.
#[derive(Clone)]
pub struct Icon {
    found: std::sync::Arc<[Option<PathBuf>; 5]>,
    /// Die Texturen je gewählter Datei (und Kantenlänge), einmal geladen: ein Treffer fasst die
    /// Platte nicht an. Das Symbol gilt je Generation des Plug-ins ([`IconCache`]), ein Update
    /// baut es neu.
    textures: std::sync::Arc<Mutex<TextureMemo>>,
    /// Wie oft eine Textur wirklich geladen wurde (für Tests).
    loads: std::sync::Arc<AtomicU32>,
}

impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Icon").field("found", &self.found).finish()
    }
}

impl PartialEq for Icon {
    fn eq(&self, other: &Self) -> bool {
        self.found == other.found
    }
}

impl Eq for Icon {}

impl Icon {
    /// Sucht die Varianten von `icon` im Ordner; `None` bei ungültigem Schlüssel oder ohne jede
    /// Datei (dann gilt das Vorgabesymbol, ohne dass später noch gesucht wird).
    pub fn new(icon: &IconRef) -> Option<Icon> {
        let base = base_key(&icon.key)?;
        let file = |n: String| {
            let p = icon.dir.join(&n);
            (p.is_file() && without_links(&icon.dir, &n)).then_some(p)
        };
        let exts = if icon.key.ends_with(".svg") {
            ["svg", "png"]
        } else {
            ["png", "svg"]
        };
        let mut found: [Option<PathBuf>; 5] = Default::default();
        for (i, suffix) in SUFFIXES.iter().enumerate() {
            found[i] = exts
                .iter()
                .find_map(|ext| file(format!("{base}{suffix}.{ext}")));
        }
        found[RAW] = file(base.to_string());
        found.iter().any(Option::is_some).then(|| Icon {
            found: found.into(),
            textures: Default::default(),
            loads: Default::default(),
        })
    }

    /// Die Datei für Design und Maßstab und die größte erlaubte Kantenlänge dazu: 512 nur für
    /// eine gewählte `@2x`-Variante, sonst 256. Ohne Platten-Zugriff.
    pub fn pick(&self, dark: bool, pixels_per_point: f32) -> Option<(&PathBuf, u32)> {
        let i = order(dark, pixels_per_point)
            .iter()
            .copied()
            .find(|i| self.found[*i].is_some())?;
        let max_px = if i == 1 || i == 3 { 512 } else { 256 };
        self.found[i].as_ref().map(|p| (p, max_px))
    }

    /// Wie oft eine Textur dieses Symbols von der Platte geladen oder geprüft wurde.
    pub fn loads(&self) -> u32 {
        self.loads.load(Ordering::Relaxed)
    }
}

/// Liegt die Datei `name` im Ordner `dir` ohne Verweis auf dem Weg? Geprüft vom Paketordner aus
/// (`dir` ist `icons/`, auch der Ordner selbst darf kein Verweis sein), mit dem Link-Helfer der
/// Plug-in-Ordner ([`crate::plugin_files::below_without_links`]).
fn without_links(dir: &std::path::Path, name: &str) -> bool {
    let read = crate::plugin_files::Use::Read;
    match (dir.parent(), dir.file_name().and_then(|n| n.to_str())) {
        (Some(root), Some(folder)) => {
            crate::plugin_files::below_without_links(root, &format!("{folder}/{name}"), read)
                .is_ok()
        }
        _ => crate::plugin_files::below_without_links(dir, name, read).is_ok(),
    }
}

/// Rastert ein SVG-Symbol nach der Prüfung ([`planora_plugin_package::check_svg_icon`]): auf die
/// doppelte eigene Größe (scharf bei 2× Maßstab), die längere Seite höchstens `max_px` Pixel.
/// Bilder werden nie geladen (auch keine eingebetteten), Schriften gibt es keine. `None`, wenn
/// die Prüfung oder das Lesen scheitert.
pub fn rasterize_svg(bytes: &[u8], max_px: u32) -> Option<egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    planora_plugin_package::check_svg_icon(bytes).ok()?;
    let opt = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        // Zusätzlich zur Prüfung: usvg selbst lässt nicht tiefer verschachteln.
        max_depth: planora_plugin_package::svg_icon::MAX_SVG_DEPTH as u32 + 1,
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_data(bytes, &opt).ok()?;
    let size = tree.size();
    let (w0, h0) = (size.width(), size.height());
    let long = w0.max(h0);
    if !(long.is_finite() && long > 0.0) {
        return None;
    }
    let scale = (long * 2.0).min(max_px as f32) / long;
    let px = |v: f32| ((v * scale).round() as u32).clamp(1, max_px);
    let (w, h) = (px(w0), px(h0));
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    let t = tiny_skia::Transform::from_scale(w as f32 / w0, h as f32 / h0);
    resvg::render(&tree, t, &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied(
        [w as usize, h as usize],
        pixmap.data(),
    ))
}

/// Die beste vorhandene Datei für Design und Maßstab; `None` bei ungültigem Schlüssel oder ohne
/// Datei. Sucht auf der Platte: nicht in jedem Bild aufrufen, dafür [`Icon`] bauen.
pub fn resolve(icon: &IconRef, dark: bool, pixels_per_point: f32) -> Option<PathBuf> {
    Icon::new(icon)?
        .pick(dark, pixels_per_point)
        .map(|(p, _)| p.clone())
}

/// Die Textur des Symbols für Design und Maßstab des Fensters (gemerkt je Datei und Stand).
pub fn texture(ctx: &egui::Context, icon: &Icon, dark: bool) -> Option<egui::TextureHandle> {
    let (file, max_px) = icon.pick(dark, ctx.pixels_per_point())?;
    let key = (file.clone(), max_px);
    let mut map = icon.textures.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = map.get(&key) {
        return hit.clone();
    }
    icon.loads.fetch_add(1, Ordering::Relaxed);
    let tex = crate::plugin_tree::icon_texture(ctx, file, max_px);
    map.insert(key, tex.clone());
    tex
}

/// Das Symbol `key` des laufenden Plug-ins `plugin` (Paketordner aus
/// [`crate::plugin_tree::package_dir`]), einmal gesucht; `None` bei ungültigem Schlüssel oder
/// ohne Datei.
pub fn icon_of(host: &PluginHost, plugin: &str, key: &str) -> Option<Icon> {
    base_key(key)?;
    let dir = crate::plugin_tree::package_dir(host, plugin)?.join("icons");
    Icon::new(&IconRef {
        dir,
        key: key.to_string(),
    })
}

/// Gemerkte Symbole je (Plug-in, Generation, Schlüssel), damit Listen, die in jedem Bild neu
/// gebaut werden (Umschalter der Arbeitsbereiche), nicht jedes Mal die Platte absuchen. Eine neue
/// Generation des Plug-ins (Neustart, Update) verwirft seine alten Einträge.
#[derive(Default)]
pub struct IconCache {
    map: Mutex<BTreeMap<(String, u64, String), Option<Icon>>>,
    probes: AtomicU32,
}

impl IconCache {
    /// Das Symbol `key` des laufenden Plug-ins `plugin`; gesucht wird nur beim ersten Mal je
    /// Generation (auch ein fehlendes Symbol wird gemerkt).
    pub fn get(&self, host: &PluginHost, plugin: &str, key: &str) -> Option<Icon> {
        let generation = host.generation(plugin)?;
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        let id = (plugin.to_string(), generation, key.to_string());
        if let Some(hit) = map.get(&id) {
            return hit.clone();
        }
        map.retain(|(p, g, _), _| p != plugin || *g == generation);
        self.probes.fetch_add(1, Ordering::Relaxed);
        let icon = icon_of(host, plugin, key);
        map.insert(id, icon.clone());
        icon
    }

    /// Wie oft die Platte abgesucht wurde (für Tests: Wiederholen kostet nichts).
    pub fn probes(&self) -> u32 {
        self.probes.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_icons(files: &[&str]) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "planora-plugin-icons-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for f in files {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        dir
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&vec![255; (w * h * 4) as usize])
            .unwrap();
        bytes
    }

    #[test]
    fn variants_fall_back() {
        let dir = tmp_icons(&["stern.png", "stern-dark.png", "stern@2x.png"]);
        let r = IconRef {
            dir: dir.clone(),
            key: "stern".into(),
        };
        assert_eq!(resolve(&r, false, 1.0), Some(dir.join("stern.png")));
        assert_eq!(resolve(&r, false, 2.0), Some(dir.join("stern@2x.png")));
        assert_eq!(resolve(&r, true, 1.0), Some(dir.join("stern-dark.png")));
        // Kein dark@2x: dann dark 1×.
        assert_eq!(resolve(&r, true, 1.5), Some(dir.join("stern-dark.png")));
        assert_eq!(
            resolve(
                &IconRef {
                    key: "stern.png".into(),
                    ..r.clone()
                },
                true,
                1.0
            ),
            Some(dir.join("stern-dark.png"))
        );
        for bad in [
            "../x",
            "a/b",
            r"a\b",
            "c:",
            ".",
            "..",
            "",
            ".png",
            "x-dark",
            "x@2x.png",
            "x-dark@2x",
        ] {
            let bad = IconRef {
                key: bad.into(),
                ..r.clone()
            };
            assert_eq!(resolve(&bad, false, 1.0), None, "{}", bad.key);
        }
        let long = IconRef {
            key: "a".repeat(257),
            ..r.clone()
        };
        assert_eq!(resolve(&long, false, 1.0), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn order_per_theme_and_scale() {
        let dir = tmp_icons(&[
            "k.png",
            "k-dark.png",
            "k@2x.png",
            "k-dark@2x.png",
            "roh",
            "nur-roh",
        ]);
        let at = |key: &str, dark, ppp| {
            resolve(
                &IconRef {
                    dir: dir.clone(),
                    key: key.into(),
                },
                dark,
                ppp,
            )
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        };
        assert_eq!(at("k", false, 1.0).as_deref(), Some("k.png"));
        assert_eq!(at("k", false, 1.5).as_deref(), Some("k@2x.png"));
        assert_eq!(at("k", true, 1.0).as_deref(), Some("k-dark.png"));
        assert_eq!(at("k", true, 2.0).as_deref(), Some("k-dark@2x.png"));
        // Datei ohne Endung als letzter Ausweg.
        assert_eq!(at("roh", true, 2.0).as_deref(), Some("roh"));
        assert_eq!(at("nur-roh", false, 1.0).as_deref(), Some("nur-roh"));
        assert_eq!(at("fehlt", false, 1.0), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn icon(dir: &std::path::Path, key: &str) -> Icon {
        Icon::new(&IconRef {
            dir: dir.to_path_buf(),
            key: key.into(),
        })
        .expect("Symbol")
    }

    #[test]
    fn hi_dpi_allows_512() {
        let dir = tmp_icons(&[]);
        std::fs::write(dir.join("stern@2x.png"), png(512, 512)).unwrap();
        std::fs::write(dir.join("alt.png"), png(512, 512)).unwrap();
        std::fs::write(dir.join("gross@2x.png"), png(513, 512)).unwrap();
        let ctx = egui::Context::default();
        // 512×512 als einfache Datei lädt nicht, als @2x (ab 1,5 Pixel je Punkt) schon.
        assert!(texture(&ctx, &icon(&dir, "alt"), false).is_none());
        ctx.set_pixels_per_point(2.0);
        assert!(texture(&ctx, &icon(&dir, "stern"), false).is_some());
        assert!(texture(&ctx, &icon(&dir, "gross"), false).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn texture_picks_the_variant_by_scale_and_theme() {
        let dir = tmp_icons(&[]);
        // k.png 2×2, k@2x.png 4×4: die Größe der Textur zeigt die gewählte Datei.
        std::fs::write(dir.join("k.png"), png(2, 2)).unwrap();
        std::fs::write(dir.join("k@2x.png"), png(4, 4)).unwrap();
        let k = icon(&dir, "k");
        let ctx = egui::Context::default();
        let scale = |ctx: &egui::Context, ppp: f32| {
            ctx.set_pixels_per_point(ppp);
            // Der Maßstab gilt erst mit dem nächsten Durchlauf.
            ctx.run_ui(egui::RawInput::default(), |_| {})
                .textures_delta
                .clear();
            assert_eq!(ctx.pixels_per_point(), ppp);
        };
        let size = |ctx: &egui::Context, dark| texture(ctx, &k, dark).unwrap().size()[0];
        assert_eq!(size(&ctx, false), 2);
        scale(&ctx, 2.0);
        assert_eq!(size(&ctx, false), 4);
        // Dunkel 2× ohne -dark-Dateien: die @2x-Datei.
        assert_eq!(size(&ctx, true), 4);
        scale(&ctx, 1.0);
        assert_eq!(size(&ctx, true), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn repeated_texture_calls_never_touch_the_disk() {
        let dir = tmp_icons(&[]);
        std::fs::write(dir.join("k.png"), png(2, 2)).unwrap();
        let k = icon(&dir, "k");
        let ctx = egui::Context::default();
        for _ in 0..5 {
            assert!(texture(&ctx, &k, false).is_some());
        }
        assert_eq!(k.loads(), 1);
        // Auch ohne die Datei bleibt die Textur im Symbol.
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(texture(&ctx, &k, false).is_some());
        assert_eq!(k.loads(), 1);
    }

    #[test]
    fn a_missing_icon_costs_no_probe_per_frame() {
        let dir = tmp_icons(&["k.png"]);
        // Ohne Datei: gar kein Symbol, also nichts, was je Bild gesucht würde.
        assert!(
            Icon::new(&IconRef {
                dir: dir.clone(),
                key: "fehlt".into()
            })
            .is_none()
        );
        // Mit Datei: Wählen berührt die Platte nicht (auch nach dem Löschen der Dateien).
        let k = icon(&dir, "k");
        std::fs::remove_dir_all(&dir).unwrap();
        for ppp in [1.0, 2.0] {
            for dark in [false, true] {
                assert_eq!(k.pick(dark, ppp).unwrap().0, &dir.join("k.png"));
            }
        }
    }

    #[test]
    fn big_files_never_load() {
        let dir = tmp_icons(&[]);
        // Über 256 KiB: rauschartige Pixel, damit die Datei groß bleibt.
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, 512, 512);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut x = 12345u32;
            let data: Vec<u8> = (0..512 * 512 * 4)
                .map(|_| {
                    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                    (x >> 24) as u8
                })
                .collect();
            enc.write_header().unwrap().write_image_data(&data).unwrap();
        }
        assert!(bytes.len() > 256 * 1024);
        std::fs::write(dir.join("riesig@2x.png"), &bytes).unwrap();
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(2.0);
        let r = IconRef {
            dir: dir.clone(),
            key: "riesig".into(),
        };
        assert!(resolve(&r, false, 2.0).is_some());
        assert!(texture(&ctx, &icon(&dir, "riesig"), false).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
