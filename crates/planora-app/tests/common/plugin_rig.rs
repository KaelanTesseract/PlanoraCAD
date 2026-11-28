//! Die ganze App mit laufenden Plug-ins für Oberflächentests (aus `plugin_workspace.rs` gezogen).
//! Konfiguration und Projektordner liegen in Temp (nie in AppData).

use eframe::App as _;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::drawing_state::WorkArea;
use planora_app::plugins::{self, Plugins};
use planora_app::shell::ShellMode;
use planora_app::workspace::Workspace;
use planora_app::{fonts, shell_panels, theme};
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_project::config::Config;
use planora_project::library::Library;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);

/// Die Orte eines Rigs mit den Paketen `pakete` (Namen der Dateien in
/// `planora-plugin-host/tests/data`, ohne `.pcplugin`) als mitgeliefert installiert.
pub fn orte(root: &Path, pakete: &[&str]) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    for name in pakete {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../planora-plugin-host/tests/data")
            .join(format!("{name}.pcplugin"));
        let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
        plugin_places::install(&p, &pkg, None).unwrap();
    }
    p
}

/// Die ganze App mit laufendem `test-faelle`; mit `screen` auch mit echten Kindfenstern.
pub struct Rig {
    pub app: PlanoraApp,
    pub ctx: egui::Context,
    pub root: PathBuf,
    pub screen: Option<super::Screen>,
}

/// Die App mit `test-faelle`.
pub fn rig() -> Rig {
    rig_with("rig", None, Config::default())
}

/// Die App mit genau den Paketen `pakete`.
pub fn rig_mit(pakete: &[&str]) -> Rig {
    rig_pakete("rig-mit", pakete, None, Config::default())
}

/// Die App ohne Plug-ins.
pub fn rig_ohne_plugins() -> Rig {
    rig_pakete("rig-leer", &[], None, Config::default())
}

pub fn rig_with(name: &str, screen: Option<super::Screen>, config: Config) -> Rig {
    rig_pakete(name, &["test-faelle"], screen, config)
}

/// Die App mit den Paketen `pakete`; es wird gewartet, bis alle laufen.
pub fn rig_pakete(
    name: &str,
    pakete: &[&str],
    screen: Option<super::Screen>,
    config: Config,
) -> Rig {
    rig_angepasst(name, pakete, screen, config, &|_| {})
}

/// Die App mit `test-faelle`, dessen Manifest `model-read` verlangt; mit `erlaubt` ist es
/// dauerhaft erlaubt, sonst noch nicht beantwortet (das Recht gilt dann nicht).
pub fn rig_modellrecht(erlaubt: bool) -> Rig {
    const ID: &str = "planora.test-faelle";
    let mut config = Config::default();
    if erlaubt {
        config.plugins.insert(
            ID.to_string(),
            planora_project::config::PluginConfig {
                enabled: true,
                rights: std::collections::BTreeMap::from([(
                    "model-read".to_string(),
                    "allowed".to_string(),
                )]),
                author: Some("Dennis Guse".to_string()),
                net_hosts: Vec::new(),
                source: Some("file".to_string()),
                folder: None,
                folder_write: false,
                settings: Default::default(),
            },
        );
    }
    rig_angepasst(
        if erlaubt {
            "rig-recht"
        } else {
            "rig-ohne-recht"
        },
        &["test-faelle"],
        None,
        config,
        &|p| {
            let toml = p.user.join(ID).join("plugin.toml");
            let text = std::fs::read_to_string(&toml).unwrap();
            std::fs::write(
                &toml,
                text.replace("rights = [\"net\"]", "rights = [\"net\", \"model-read\"]"),
            )
            .unwrap();
        },
    )
}

/// Wie [`rig_pakete`]; `tweak` ändert die installierten Pakete vor dem Start.
pub fn rig_angepasst(
    name: &str,
    pakete: &[&str],
    screen: Option<super::Screen>,
    config: Config,
    tweak: &dyn Fn(&Places),
) -> Rig {
    planora_i18n::set_global(planora_i18n::german());
    let root = super::temp_root(&format!("planora-plugws-{name}"));
    let mut ws = Workspace::new(Some(Library::open(&root.join("projekte")).unwrap()), config);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    let orte = orte(&root.join("plugins"), pakete);
    tweak(&orte);
    ws.plugins = Plugins::new(orte, &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = screen
        .as_ref()
        .map_or_else(egui::Context::default, |s| s.ctx.clone());
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let start = Instant::now();
    loop {
        ctx.run_ui(raw(Vec::new()), |ui| plugins::show(ui.ctx(), &mut ws))
            .drop_without_applying_deltas();
        let entries = ws.plugins.host.entries();
        let up =
            entries.len() == pakete.len() && entries.iter().all(|e| e.state == EntryState::Running);
        if up {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut r = Rig {
        app: PlanoraApp::for_tests(ws),
        ctx,
        root,
        screen,
    };
    r.frame(Vec::new());
    r
}

pub fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    }
}

/// Was ein Bild an Text gezeichnet hat.
pub struct Shot(pub Vec<(String, Rect)>);

impl Shot {
    pub fn rect_of(&self, text: &str) -> Option<Rect> {
        self.0.iter().find(|(t, _)| t == text).map(|(_, r)| *r)
    }
}

pub fn texts(out: &egui::FullOutput) -> Shot {
    texts_of(&out.shapes)
}

pub fn texts_of(shapes: &[egui::epaint::ClippedShape]) -> Shot {
    pub fn walk(shape: &egui::epaint::Shape, s: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, s)),
            egui::epaint::Shape::Text(t) => s.push((
                t.galley.text().to_string(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut v);
    }
    Shot(v)
}

impl Rig {
    pub fn ws(&self) -> &Workspace {
        self.app.ws()
    }

    pub fn ws_mut(&mut self) -> &mut Workspace {
        self.app.ws_mut()
    }

    pub fn frame(&mut self, events: Vec<Event>) -> Shot {
        let mut f = eframe::Frame::_new_kittest();
        if let Some(s) = &mut self.screen {
            let app = &mut self.app;
            let (_, shapes) = s.frame_ui_shapes(events, &mut |ui| app.ui(ui, &mut f));
            return texts_of(&shapes);
        }
        let out = self.ctx.run_ui(raw(events), |ui| self.app.ui(ui, &mut f));
        let shot = texts(&out);
        out.drop_without_applying_deltas();
        shot
    }

    /// Mehrere Bilder, bis sich die Felder gesetzt haben.
    pub fn settle(&mut self) -> Shot {
        let mut last = self.frame(Vec::new());
        for _ in 0..4 {
            last = self.frame(Vec::new());
        }
        last
    }

    pub fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        let b = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        };
        self.frame(vec![b(true)]);
        self.frame(vec![b(false)]);
        self.frame(Vec::new());
    }

    pub fn area(&self) -> WorkArea {
        self.ws().active_tab().state.drawing_ui.area
    }

    pub fn mode(&self) -> ShellMode {
        shell_panels::mode_of(&self.ws().active_tab().state)
    }
}
