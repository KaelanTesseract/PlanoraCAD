//! Plug-ins Etappe 7, Task 14: das Fenster „Protokoll – <Plug-in>“ (wie die Ausgabe von
//! „Skripts und Add-Ins“ in Fusion). Je Plug-in (Zustandsschlüssel) ein eigenes Fenster, geöffnet
//! über „Protokoll …“ in den Details des Fensters „Zusatzmodule“. Oben Mindeststufe, Suchfeld,
//! „Leeren“ und „Kopieren“; darunter die Zeilen, die neueste unten (rollt mit).

use crate::dialog::{Dialog, DialogSize, close_label};
use crate::plugin_log::{LEVELS, level_rank, level_text, line};
use crate::plugins::Plugins;
use crate::theme;
use planora_i18n::tr;
use planora_plugin_host::runtime::Level;

/// Ein offenes Protokollfenster.
#[derive(Clone, Debug, PartialEq)]
pub struct LogWindow {
    /// Zustandsschlüssel des Plug-ins (`dev/<id>` für eine Entwicklungsfassung).
    pub key: String,
    /// Gezeigt ab dieser Stufe.
    pub min: Level,
    /// Suchtext (leer: alles).
    pub search: String,
}

/// Höhe der Zeilenliste (Punkte).
const LIST_H: f32 = 360.0;

/// „Protokoll …“ in den Details.
pub fn open_label() -> String {
    tr!("plugin-log-open")
}

/// Titel des Fensters zum Schlüssel `key`.
pub fn title(plugins: &Plugins, key: &str) -> String {
    match key.strip_prefix("dev/") {
        Some(id) => tr!("plugin-log-title-dev", plugin = plugins.plugin_name(id)),
        None => tr!("plugin-log-title", plugin = plugins.plugin_name(key)),
    }
}

/// Kennung des Fensters zum Schlüssel `key`.
pub(crate) fn window_id(key: &str) -> egui::Id {
    egui::Id::unique(("planora_plugin_log", key))
}

/// Öffnet das Protokoll zu `key` (ist es schon offen, bleibt es, wie es ist).
pub fn open(plugins: &mut Plugins, key: &str) {
    if !plugins.log_windows.iter().any(|w| w.key == key) {
        plugins.log_windows.push(LogWindow {
            key: key.to_string(),
            min: Level::Info,
            search: String::new(),
        });
    }
}

/// Was im Fenster gedrückt wurde (ausgeführt nach dem Zeichnen).
enum Action {
    Clear,
    Copy,
}

/// Zeichnet alle offenen Protokollfenster. `true`, wenn etwas gedrückt wurde.
pub fn show(ctx: &egui::Context, plugins: &mut Plugins) -> bool {
    let mut windows = std::mem::take(&mut plugins.log_windows);
    let mut acted = false;
    windows.retain_mut(|w| {
        let (keep, act) = show_one(ctx, plugins, w);
        acted |= act;
        keep
    });
    // Während des Zeichnens neu geöffnete (nicht möglich, aber sicher) hinten anhängen.
    windows.append(&mut plugins.log_windows);
    plugins.log_windows = windows;
    acted
}

/// Ein Fenster; `(offen lassen, gedrückt)`.
fn show_one(ctx: &egui::Context, plugins: &mut Plugins, w: &mut LogWindow) -> (bool, bool) {
    let (mut open, mut close, mut esc) = (true, false, false);
    let title = title(plugins, &w.key);
    let mut min = w.min;
    let mut search = w.search.clone();
    let log = &plugins.log;
    let key = w.key.clone();
    let response = Dialog::new(title, DialogSize::Wide)
        .dock_key("plugin_log")
        .id(window_id(&key))
        .center_on_open()
        .open(&mut open)
        .show_with_footer(
            ctx,
            |ui| {
                // Abgedockt kann dieser Teil in einem Bild mehrmals laufen: es gilt der letzte.
                let mut actions = Vec::new();
                esc |= crate::window_escape::pressed_for(ui, window_id(&key));
                ui.horizontal(|ui| {
                    ui.label(tr!("plugin-log-min-level"));
                    egui::ComboBox::from_id_salt(("planora_plugin_log_level", &key))
                        .selected_text(level_text(min))
                        .show_ui(ui, |ui| {
                            for l in LEVELS {
                                if ui.selectable_label(l == min, level_text(l)).clicked() {
                                    min = l;
                                }
                            }
                        });
                    ui.add_space(theme::SPACE_2);
                    theme::text_field(
                        ui,
                        egui::TextEdit::singleline(&mut search)
                            .hint_text(tr!("plugin-log-search"))
                            .desired_width(200.0),
                    );
                    if ui.button(tr!("plugin-log-clear")).clicked() {
                        actions.push(Action::Clear);
                    }
                    if ui.button(tr!("plugin-log-copy")).clicked() {
                        actions.push(Action::Copy);
                    }
                });
                ui.add_space(theme::SPACE_2);
                let rows = log.filtered(&key, min, &search);
                let dark = ui.visuals().dark_mode;
                let palette = theme::palette(dark);
                let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
                let width = ui.available_width();
                if rows.is_empty() {
                    ui.weak(tr!("plugin-log-empty"));
                }
                egui::ScrollArea::vertical()
                    .id_salt(("planora_plugin_log_rows", &key))
                    .max_height(LIST_H)
                    .auto_shrink([false, true])
                    .stick_to_bottom(true)
                    .show_rows(ui, row_h, rows.len(), |ui, range| {
                        ui.set_width(width);
                        for e in &rows[range] {
                            let text = egui::RichText::new(line(e)).monospace();
                            let text = match level_rank(e.level) {
                                2 => text.color(palette.error),
                                1 => text.color(palette.warning),
                                _ => text,
                            };
                            ui.add(egui::Label::new(text).extend());
                        }
                    });
                actions
            },
            |ui| {
                if ui.button(close_label()).clicked() {
                    close = true;
                }
            },
        );
    let actions = response.and_then(|r| r.inner).unwrap_or_default();
    let acted = !actions.is_empty() || min != w.min || search != w.search;
    for a in actions {
        match a {
            Action::Clear => plugins.log.clear(&key),
            Action::Copy => ctx.copy_text(plugins.log.copy_text(&key, min, &search)),
        }
    }
    w.min = min;
    w.search = search;
    (open && !close && !esc, acted)
}
