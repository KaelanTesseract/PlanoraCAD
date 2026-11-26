//! Symbole der Plug-ins: Auflösung zur besten Datei je Design (hell/dunkel) und Maßstab (1×/2×)
//! und die Textur dazu. Dateien liegen im Ordner `icons/` des Pakets: `<name>.png`,
//! `<name>-dark.png`, `<name>@2x.png`, `<name>-dark@2x.png`. Fehlt eine Variante, gilt die
//! nächstbeste. Kein Netz.

use std::path::PathBuf;

use planora_plugin_host::PluginHost;

/// Ab diesem Maßstab (Pixel je Punkt) gelten die `@2x`-Dateien als bessere Wahl.
pub const HI_DPI: f32 = 1.5;

/// Ein Symbol eines Plug-ins: Ordner `icons/` seines Pakets und Schlüssel (mit oder ohne `.png`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IconRef {
    pub dir: PathBuf,
    pub key: String,
}

/// Der Schlüssel ohne `.png`-Endung, wenn er gültig ist: nicht leer, höchstens 256 Bytes und
/// ohne `/`, `\`, `:` oder `.` (so verlässt er den Ordner nicht; auch `.` und `..` fallen weg).
fn base_key(key: &str) -> Option<&str> {
    let base = key.strip_suffix(".png").unwrap_or(key);
    let ok = !base.is_empty() && base.len() <= 256 && !base.contains(['/', '\\', ':', '.']);
    ok.then_some(base)
}

/// Die Dateinamen in der Reihenfolge der Wahl (die erste vorhandene gilt).
fn candidates(base: &str, dark: bool, pixels_per_point: f32) -> Vec<String> {
    let hi = pixels_per_point >= HI_DPI;
    let order: &[&str] = match (dark, hi) {
        (false, false) => &["", "@2x"],
        (false, true) => &["@2x", ""],
        (true, false) => &["-dark", "-dark@2x", "", "@2x"],
        (true, true) => &["-dark@2x", "-dark", "@2x", ""],
    };
    let mut out: Vec<String> = order.iter().map(|s| format!("{base}{s}.png")).collect();
    // Zuletzt die Datei ohne Endung (wie früher).
    out.push(base.to_string());
    out
}

/// Die beste vorhandene Datei für Design und Maßstab; `None` bei ungültigem Schlüssel oder ohne
/// Datei (dann gilt das Vorgabesymbol).
pub fn resolve(icon: &IconRef, dark: bool, pixels_per_point: f32) -> Option<PathBuf> {
    let base = base_key(&icon.key)?;
    candidates(base, dark, pixels_per_point)
        .into_iter()
        .map(|n| icon.dir.join(n))
        .find(|p| p.is_file())
}

/// Wie [`resolve`], als Textur (gemerkt je Datei und Stand).
pub fn texture(ctx: &egui::Context, icon: &IconRef, dark: bool) -> Option<egui::TextureHandle> {
    let file = resolve(icon, dark, ctx.pixels_per_point())?;
    crate::plugin_tree::icon_texture(ctx, &file)
}

/// Das Symbol `key` des laufenden Plug-ins `plugin` (Paketordner aus
/// [`crate::plugin_tree::package_dir`]); `None` bei ungültigem Schlüssel.
pub fn icon_ref(host: &PluginHost, plugin: &str, key: &str) -> Option<IconRef> {
    base_key(key)?;
    let dir = crate::plugin_tree::package_dir(host, plugin)?.join("icons");
    Some(IconRef {
        dir,
        key: key.to_string(),
    })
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
        for bad in ["../x", "a/b", r"a\b", "c:", ".", "..", "", ".png"] {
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

    #[test]
    fn hi_dpi_allows_512() {
        let dir = tmp_icons(&[]);
        std::fs::write(dir.join("stern@2x.png"), png(512, 512)).unwrap();
        std::fs::write(dir.join("alt.png"), png(512, 512)).unwrap();
        std::fs::write(dir.join("gross@2x.png"), png(513, 512)).unwrap();
        let ctx = egui::Context::default();
        let r = |key: &str| IconRef {
            dir: dir.clone(),
            key: key.into(),
        };
        // 512×512 als einfache Datei lädt nicht, als @2x (ab 1,5 Pixel je Punkt) schon.
        assert!(texture(&ctx, &r("alt"), false).is_none());
        ctx.set_pixels_per_point(2.0);
        assert!(texture(&ctx, &r("stern"), false).is_some());
        assert!(texture(&ctx, &r("gross"), false).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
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
        assert!(texture(&ctx, &r, false).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
