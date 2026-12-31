//! Fenster „Zusatzmodule“ (Datei → Zusatzmodule → Verwalten …; Vorbild Fusion „Skripte und
//! Zusatzmodule“): die Verwaltung der Plug-ins in einem eigenen, abdockbaren Fenster.
//!
//! Oben „Aus Datei…“ und das Feld „Repo-Link“ mit „Holen“, darunter ein Hinweis
//! ([`Plugins::note`]) und der Ordner der installierten Plug-ins. Links die Liste (je Plug-in
//! Schalter, Name und Zustand; ein Klick auf den Namen wählt), rechts alles zum gewählten:
//! Version, Herkunft, Zustand, Autor, Lizenz, Beschreibung, die verlangten Rechte mit ihrem
//! Stand und „Zurücknehmen“ (gleich sichtbar, ohne Aufklappen), Quelle und Updates bei einem
//! Repo-Link, „Entfernen“ bei installierten und nicht aktive Fundorte grau darunter.
//! Schalter und „Zurücknehmen“ werden gleich gespeichert ([`app_plugins::persist`]),
//! „Entfernen“ fragt erst nach.
//!
//! Oben zwei Reiter: „Installiert“ (die Ansicht oben) und „Katalog“ (Plug-in-Katalog, siehe
//! [`crate::plugin_catalog`]): Suchfeld und Kategorie, links die Liste mit Symbol, Name und
//! Kategorie, rechts die Details mit „Installieren“, „Installiert“ bzw. „Aktualisieren auf …“.
//! Der Wechsel auf „Katalog“ holt den Katalog (nicht öfter als dessen Wartezeit erlaubt).
//!
//! Entwicklermodus (Plug-ins Etappe 7, Task 12; wie „Skripts und Add-Ins“ in Fusion): nur bei
//! eingeschaltetem Schalter in den Einstellungen steht „Aus Ordner laden…“ in der Werkzeugleiste
//! (merkt nur den Pfad). Liste und Details zeigen „Entwicklung“ und den Pfad, die Details dazu
//! „Neu laden“, „Bei Änderung neu laden“ und „Entfernen“ (nur vergessen); gibt es dieselbe
//! Kennung installiert, den Hinweis [`dev_same_id_text`].

use crate::dialog::{Dialog, DialogSize, close_label};
use crate::file_chooser::{self, ChooserAction, FileChooser, display_path};
use crate::local_time::unix_time_text;
use crate::places::Places;
use crate::plugin_catalog::{CatalogState, Detail, StaleReason, Symbol, Symbols};
use crate::plugin_prompts::{grant_text_available, origin_text, right_name, state_text};
use crate::plugins::{self as app_plugins, Plugins, entry_name};
use crate::theme;
use crate::update_check::now_unix;
use crate::workspace::{Prompt, Workspace};
use planora_i18n::tr;
use planora_plugin_host::licenses::license_ok;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::places::Origin;
use planora_plugin_host::{EntryState, PluginEntry};
use planora_update::catalog::{CatalogEntry, MAX_SYMBOL_BYTES};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// „Aus Ordner laden…“ (nur im Entwicklermodus).
pub fn load_folder_label() -> String {
    tr!("plugin-dev-load-folder")
}

/// „Neu laden“ eines Entwicklungs-Plug-ins.
pub fn reload_label() -> String {
    tr!("plugin-dev-reload")
}

/// „Bei Änderung neu laden“ (für alle Entwicklungs-Plug-ins).
pub fn auto_reload_label() -> String {
    tr!("plugin-dev-auto-reload")
}

/// Hinweis bei gleicher Kennung von Entwicklungs-Plug-in und installiertem.
pub fn dev_same_id_text() -> String {
    tr!("plugin-dev-same-id")
}

/// Titel des Fensters.
pub fn title() -> String {
    tr!("addins-title")
}
/// Überschrift der Liste.
pub fn list_title() -> String {
    tr!("settings-section-plugins")
}
/// Knopf „Aus Datei…“ (Plug-in aus einer Paketdatei installieren).
pub fn install_plugin_label() -> String {
    tr!("plugin-install-from-file")
}
/// Knopf „Nach Updates suchen“ eines Plug-ins mit Repo-Link.
pub fn check_updates_label() -> String {
    tr!("plugin-check-updates")
}
/// Knopf „Aktualisieren auf { $version }“.
pub fn update_to_label(version: &str) -> String {
    tr!("plugin-update-to", version = version)
}
/// Knopf „Entfernen“ eines installierten Plug-ins; „Installiertes entfernen“, wenn unter
/// derselben Kennung auch ein Entwicklungsordner geladen ist (`dev_twin`), damit die zwei
/// Knöpfe in den Details nicht gleich heißen.
pub fn remove_plugin_label(dev_twin: bool) -> String {
    if dev_twin {
        tr!("plugin-settings-remove-installed")
    } else {
        tr!("plugin-settings-remove")
    }
}

/// Knopf „Aus Entwicklermodus entfernen“ eines Entwicklungs-Plug-ins (oder eines gemerkten
/// Ordners, der sich nicht laden ließ): vergisst nur den Ordner, löscht nichts.
pub fn remove_dev_label() -> String {
    tr!("plugin-dev-remove-from-dev")
}
/// Knopf „Einstellungen …“ beim gewählten, laufenden Plug-in mit Einstellungsdialog.
pub fn settings_label() -> String {
    tr!("addins-settings")
}
/// Knopf „Zurücknehmen“ eines entschiedenen Rechts.
pub fn revoke_label() -> String {
    tr!("plugin-right-revoke")
}
/// Knopf „Zwischenspeicher leeren“ (eigener Datenordner des Plug-ins).
pub fn clear_cache_label() -> String {
    tr!("plugin-clear-cache")
}
/// Zeile „Daten: 12,0 MB · Zwischenspeicher: 300,0 MB“ (Größen wie bei den Daten im Dokument).
pub fn usage_text(data: u64, cache: u64) -> String {
    tr!(
        "plugin-data-usage",
        data = crate::export_dialog::mb_text(data),
        cache = crate::export_dialog::mb_text(cache)
    )
}
/// Zeile eines nicht aktiven Fundorts: „installiert 0.1.0: überdeckt von Version 0.2.0“.
pub fn shadowed_text(origin: Origin, version: &str, active: &str) -> String {
    tr!(
        "plugin-settings-shadowed",
        origin = origin_text(origin),
        version = version,
        active = active
    )
}

/// Die Reiter des Fensters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AddinsTab {
    /// Die installierten Plug-ins (Liste und Details).
    #[default]
    Installed,
    /// Der Plug-in-Katalog.
    Catalog,
}

/// Id des Fensters (auch abgedockt).
const WINDOW_ID: &str = "planora_addins_window";

/// Kennung des Fensters.
pub(crate) fn window_id() -> egui::Id {
    egui::Id::unique(WINDOW_ID)
}
/// Breite der Liste links.
pub const LIST_W: f32 = 320.0;
/// Höhe von Liste und Details (darüber rollen beide).
pub const BODY_H: f32 = 420.0;
/// Breite des Felds „Repo-Link“.
const LINK_FIELD_W: f32 = 320.0;

/// Was im Fenster gedrückt wurde (ausgeführt nach dem Zeichnen).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Select(String),
    Enable(String, bool),
    Revoke(String, Right),
    Remove(String),
    /// „Einstellungen …“ (öffnet den Einstellungsdialog des Plug-ins).
    Settings(String),
    /// „Protokoll …“ (öffnet das Protokoll zum Zustandsschlüssel).
    Log(String),
    Install,
    /// „Holen“ mit dem Text im Feld „Repo-Link“.
    Fetch,
    CancelFetch,
    /// „Nach Updates suchen“.
    CheckUpdates,
    /// „Aktualisieren auf …“ (öffnet den Aktualisieren-Dialog).
    OpenUpdate(String),
    /// Reiter gewechselt.
    Tab(AddinsTab),
    /// Eintrag des Katalogs gewählt.
    CatalogSelect(String),
    /// „Installieren“ eines Katalogeintrags (Kennung).
    CatalogInstall(String),
    /// „Erneut versuchen“: den Katalog sofort neu holen.
    CatalogRetry,
    /// „Zwischenspeicher leeren“ im eigenen Datenordner des Plug-ins.
    ClearCache(String),
    /// „Aus Ordner laden…“ (Entwicklermodus).
    LoadFolder,
    /// „Neu laden“ eines Entwicklungs-Plug-ins.
    ReloadDev(String),
    /// Haken „Bei Änderung neu laden“.
    AutoReload(bool),
    /// „Entfernen“ eines Entwicklungs-Plug-ins (nur vergessen).
    RemoveDev(String),
    /// „Neu laden“ eines gemerkten Ordners, der sich nicht laden ließ.
    RetryDev(std::path::PathBuf),
    /// „Entfernen“ eines gemerkten Ordners, der sich nicht laden ließ.
    ForgetDev(std::path::PathBuf),
}

/// Zustand des Fensters (gehört der App wie die Einstellungen).
#[derive(Default)]
pub struct AddinsWindow {
    open: bool,
    /// Das gewählte Plug-in (Kennung); fehlt es, gilt das erste der Liste.
    selected: Option<String>,
    /// Dateiauswahl für `*.pcplugin` bzw. (mit [`AddinsWindow::chooser_folder`]) eines
    /// Entwicklungsordners, solange gewählt wird.
    chooser: Option<FileChooser>,
    /// Die offene Auswahl wählt einen Ordner für „Aus Ordner laden…“.
    chooser_folder: bool,
    /// Der gezeigte Reiter.
    tab: AddinsTab,
    /// Der Katalog wurde seit dem Öffnen bzw. Wechseln des Reiters schon angefordert.
    catalog_requested: bool,
    /// Suchtext im Katalog.
    search: String,
    /// Gewählte Kategorie im Katalog (Schlüssel, siehe [`AddinsWindow::categories`]); `None` ist
    /// „Alle“.
    category: Option<String>,
    /// Der gewählte Eintrag im Katalog (Kennung); fehlt er in der Liste, gilt der erste.
    catalog_selected: Option<String>,
    /// Die gelesenen Symbole des Katalogs (Texturen), je Stand des Katalogs neu aufgebaut.
    symbols: SymbolCache,
    /// Für dieses Plug-in wurde seit dem Öffnen der Details die Belegung des Datenordners
    /// angefordert (gezählt wird im Hintergrund, nicht je Bild), beim Stand
    /// [`Plugins::usage_epoch`]; ändert sich der Stand (installiert, ein- oder ausgeschaltet,
    /// entfernt), wird neu gezählt.
    usage_for: Option<(String, u64)>,
    /// Rechteck des Fensters im letzten Bild (Layouttests).
    pub last_rect: Option<egui::Rect>,
    /// Rechteck des Schalters je Plug-in im letzten Bild (Tests klicken darauf).
    pub last_toggles: BTreeMap<String, egui::Rect>,
}

impl AddinsWindow {
    /// Öffnet das Fenster; eine offene Auswahl geht zu.
    pub fn open(&mut self) {
        self.open_at(AddinsTab::Installed);
    }

    /// Öffnet das Fenster auf dem Reiter `tab`; „Katalog“ holt den Katalog.
    pub fn open_at(&mut self, tab: AddinsTab) {
        self.open = true;
        self.chooser = None;
        self.tab = tab;
        self.catalog_requested = false;
        self.usage_for = None;
    }

    /// Der gezeigte Reiter.
    pub fn tab(&self) -> AddinsTab {
        self.tab
    }

    /// Setzt den Suchtext des Katalogs.
    pub fn set_search(&mut self, text: &str) {
        self.search = text.to_string();
    }

    /// Wählt die Kategorie des Katalogs (`None`: „Alle“; `Some("")`: „Sonstiges“).
    pub fn set_category(&mut self, category: Option<&str>) {
        self.category = category.map(str::to_string);
    }

    /// Wählt den Eintrag `id` im Katalog.
    pub fn select_catalog(&mut self, id: &str) {
        self.catalog_selected = Some(id.to_string());
    }

    /// Die Kategorien, die im Katalog vorkommen (in der Reihenfolge des ersten Auftretens); ein
    /// leerer Schlüssel steht für „Sonstiges“ (keine oder unbekannte Kategorie).
    pub fn categories(&self, plugins: &Plugins) -> Vec<String> {
        match plugins.catalog.state() {
            CatalogState::Ready { entries, .. } => category_keys(entries)
                .into_iter()
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Die gewählte Kategorie (`None`: „Alle“).
    pub fn category(&self) -> Option<&str> {
        self.category.as_deref()
    }

    /// Die Textur des Symbols `name` im Zwischenspeicher des Fensters (Tests).
    pub fn symbol_texture_id(&self, name: &str) -> Option<egui::TextureId> {
        self.symbols
            .map
            .get(name)
            .and_then(|(_, t)| t.as_ref().map(|t| t.texture.id()))
    }

    pub fn close(&mut self) {
        self.open = false;
        self.chooser = None;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Wählt das Plug-in `id` (rechts stehen seine Details).
    pub fn select(&mut self, id: &str) {
        self.selected = Some(id.to_string());
    }

    /// Das gewählte Plug-in, wie es das Fenster zeigt (ohne Wahl das erste).
    pub fn selected_in(&self, plugins: &Plugins) -> Option<String> {
        let entries = plugins.host.entries();
        self.selected
            .as_ref()
            .filter(|id| entries.iter().any(|e| &e.id == *id))
            .cloned()
            .or_else(|| entries.first().map(|e| e.id.clone()))
    }

    /// Öffnet die Auswahl einer Datei `*.pcplugin` in [`file_chooser::default_dir`]; die gewählte
    /// Datei liest [`Plugins::read_package`].
    pub fn start_choosing(&mut self) {
        self.chooser = Some(FileChooser::open(
            file_chooser::default_dir(),
            vec!["pcplugin"],
        ));
        self.chooser_folder = false;
    }

    /// „Aus Ordner laden…“: öffnet die Auswahl eines Ordners ([`file_chooser::ChooserMode::Folder`]);
    /// den gewählten lädt [`Plugins::load_dev_folder`].
    pub fn start_choosing_folder(&mut self) {
        self.chooser = Some(FileChooser::folder(file_chooser::default_dir()));
        self.chooser_folder = true;
    }

    /// Wird gerade eine Datei (eine Paketdatei `*.pcplugin`) oder ein Ordner (für „Aus Ordner
    /// laden…“) gewählt?
    pub fn is_choosing(&self) -> bool {
        self.chooser.is_some()
    }

    pub fn chooser_mut(&mut self) -> Option<&mut FileChooser> {
        self.chooser.as_mut()
    }

    /// Wie in der App: [`AddinsWindow::show`] mit den Schnellzugriffen des Arbeitsbereichs;
    /// geänderte Favoriten werden danach gespeichert.
    pub fn show_in(&mut self, ctx: &egui::Context, ws: &mut Workspace) {
        if !self.open {
            self.last_rect = None;
            return;
        }
        let mut places = ws.places();
        self.show(ctx, ws, &mut places);
        ws.save_places(places);
    }

    /// Zeichnet das Fenster (abdockbar unter `"addins"`, `center_on_open`, ✕, Fußzeile
    /// „Schließen“ bzw. beim Wählen die Fußzeile der Auswahl). Bei offener Rückfrage ist der
    /// Inhalt gesperrt; „Schließen“ und ✕ bleiben.
    pub fn show(&mut self, ctx: &egui::Context, ws: &mut Workspace, places: &mut Places) {
        if !self.open {
            self.last_rect = None;
            return;
        }
        if self.tab == AddinsTab::Catalog && !self.catalog_requested {
            self.catalog_requested = true;
            let fetch = ws.plugins.repo_fetch;
            ws.plugins.catalog.request(fetch, now_unix(), false);
        }
        let locked = ws.prompt.is_some();
        let (mut open, mut close, mut esc) = (true, false, false);
        // Eine gewählte Kategorie, die der geladene Katalog nicht (mehr) hat, wird zu „Alle“.
        if let (Some(c), CatalogState::Ready { entries, .. }) =
            (&self.category, ws.plugins.catalog.state())
            && !category_keys(entries).contains(&c.as_str())
        {
            self.category = None;
        }
        let tab = self.tab;
        let mut symbols = std::mem::take(&mut self.symbols);
        let mut shown_entry: Option<CatalogEntry> = None;
        let mut search = self.search.clone();
        let mut category = self.category.clone();
        let catalog_selected = self.catalog_selected.clone();
        let selected = self.selected_in(&ws.plugins);
        let epoch = ws.plugins.usage_epoch();
        // Details eines Plug-ins neu gezeigt (oder seither geändert): seine Belegung einmal im
        // Hintergrund zählen.
        if tab == AddinsTab::Installed
            && let Some(id) = &selected
            && self.usage_for.as_ref() != Some(&(id.clone(), epoch))
        {
            ws.plugins.request_usage(id);
            self.usage_for = Some((id.clone(), epoch));
        }
        let mut link_text = ws.plugins.link_text.clone();
        let choosing = self.chooser.is_some();
        let chooser_folder = self.chooser_folder;
        let dev = DevView {
            on: ws.config.plugin_dev.enabled,
            auto_reload: ws.config.plugin_dev.auto_reload,
        };
        let folder = folder_state(&ws.plugins);
        let chooser = RefCell::new(self.chooser.as_mut());
        let (mut body_action, mut footer_action) = (ChooserAction::None, ChooserAction::None);
        let mut toggles = BTreeMap::new();
        let response = Dialog::new(title(), DialogSize::File)
            .dock_key("addins")
            .id(window_id())
            .center_on_open()
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    // Abgedockt kann dieser Teil in einem Bild mehrmals laufen: es gilt der letzte.
                    let mut actions = Vec::new();
                    toggles.clear();
                    esc |= !locked && crate::window_escape::pressed_for(ui, window_id());
                    ui.add_enabled_ui(!locked, |ui| {
                        show_tabs(ui, tab, &mut actions);
                        ui.add_space(theme::SPACE_2);
                        if tab == AddinsTab::Catalog {
                            let mut view = CatalogView {
                                search: &mut search,
                                category: &mut category,
                                symbols: &mut symbols,
                                selected: catalog_selected.as_deref(),
                                shown: &mut shown_entry,
                            };
                            show_catalog(ui, &ws.plugins, &mut view, &mut actions);
                            return;
                        }
                        show_toolbar(
                            ui,
                            &ws.plugins,
                            (choosing, dev.on),
                            &mut link_text,
                            &mut actions,
                        );
                        show_notes(ui, &ws.plugins, &folder);
                        ui.add_space(theme::SPACE_2);
                        ui.horizontal_top(|ui| {
                            show_list(
                                ui,
                                &ws.plugins,
                                selected.as_deref(),
                                &mut actions,
                                &mut toggles,
                            );
                            ui.add_space(theme::SPACE_4);
                            show_details(ui, &ws.plugins, selected.as_deref(), dev, &mut actions);
                        });
                        if let Some(c) = chooser.borrow_mut().as_mut() {
                            ui.add_space(theme::SPACE_4);
                            ui.strong(if chooser_folder {
                                tr!("plugin-dev-load-heading")
                            } else {
                                tr!("plugin-settings-install")
                            });
                            body_action = c.show_body(ui, places);
                        }
                    });
                    actions
                },
                |ui| match chooser.borrow_mut().as_mut() {
                    Some(c) => {
                        footer_action = ui.add_enabled_ui(!locked, |ui| c.show_footer(ui)).inner
                    }
                    None => {
                        if ui.button(close_label()).clicked() {
                            close = true;
                        }
                    }
                },
            );
        self.last_toggles = toggles;
        self.symbols = symbols;
        // Nur wenn der Katalog wirklich gezeichnet wurde (Fenster offen, Reiter Katalog).
        if tab == AddinsTab::Catalog && response.is_some() {
            ws.plugins.catalog_shown(shown_entry.as_ref());
        } else if let Some(entry) = shown_entry {
            // Praktisch nie erreicht (`shown_entry` setzt nur der gezeichnete Katalog-Reiter);
            // hält das frühere Verhalten, falls sich das ändert.
            ws.plugins.request_catalog_details(&entry);
        }
        let actions = match response {
            Some(r) => {
                self.last_rect = Some(r.response.rect);
                r.inner.unwrap_or_default()
            }
            None => {
                self.last_rect = None;
                Vec::new()
            }
        };
        ws.plugins.link_text = link_text;
        self.search = search;
        self.category = category;
        if !locked {
            for action in actions {
                self.apply(ws, action);
            }
        }
        // Esc: erst die offene Auswahl, dann ein laufender Download, dann das Fenster.
        if esc {
            if choosing {
                body_action = ChooserAction::Cancel;
            } else if ws.plugins.is_fetching() {
                ws.plugins.cancel_fetch();
            } else {
                close = true;
            }
        }
        for action in [body_action, footer_action] {
            let target = match action {
                ChooserAction::Chosen(p) => Some(p),
                ChooserAction::Cancel => None,
                ChooserAction::None => continue,
            };
            self.chooser = None;
            match target {
                Some(dir) if self.chooser_folder => self.load_folder(ws, dir),
                Some(file) => ws.plugins.read_package(file),
                None => {}
            }
        }
        if !open || close {
            self.close();
        }
    }

    /// Lädt den gewählten Entwicklungsordner und speichert den gemerkten Pfad; das neue Plug-in
    /// ist danach gewählt. Bei gleicher Kennung wie ein installiertes steht der Hinweis
    /// [`dev_same_id_text`] oben, ein Fehler ebenso.
    pub fn load_folder(&mut self, ws: &mut Workspace, dir: std::path::PathBuf) {
        match ws.plugins.load_dev_folder(dir, &mut ws.config) {
            Ok(id) => {
                let same = ws.plugins.dev_shares_id(&id);
                self.selected = Some(id);
                self.usage_for = None;
                app_plugins::persist(ws);
                if same && ws.plugins.note.is_none() {
                    ws.plugins.note = Some(dev_same_id_text());
                }
            }
            Err(e) => ws.plugins.note = Some(e),
        }
    }

    /// Führt eine Handlung aus; Schalter und „Zurücknehmen“ werden gleich gespeichert,
    /// „Entfernen“ fragt erst nach.
    fn apply(&mut self, ws: &mut Workspace, action: Action) {
        if !matches!(action, Action::Select(_)) {
            ws.plugins.note = None;
        }
        match action {
            Action::Select(id) => self.selected = Some(id),
            Action::Enable(id, on) => {
                ws.plugins.set_enabled(&id, on);
                app_plugins::persist(ws);
            }
            Action::Revoke(id, right) => {
                ws.plugins.revoke(&id, right);
                app_plugins::persist(ws);
            }
            Action::Remove(id) => {
                let name = ws.plugins.plugin_name(&id);
                let dev_twin = ws.plugins.dev_shares_id(&id);
                ws.prompt = Some(Prompt::RemovePlugin { id, name, dev_twin });
            }
            Action::Settings(id) => crate::plugin_settings::open(ws, &id),
            Action::Log(key) => crate::plugin_log_window::open(&mut ws.plugins, &key),
            Action::Install => self.start_choosing(),
            Action::Fetch => {
                let text = ws.plugins.link_text.clone();
                ws.plugins.install_from_link(&text);
            }
            Action::CancelFetch => ws.plugins.cancel_fetch(),
            Action::CheckUpdates => ws.plugins.check_updates(true),
            Action::OpenUpdate(id) => ws.plugins.open_update(&id),
            Action::Tab(tab) => {
                self.tab = tab;
                self.catalog_requested = false;
                // Eine offene Dateiauswahl gehört zum Reiter „Installiert“.
                self.chooser = None;
            }
            Action::CatalogSelect(id) => self.catalog_selected = Some(id),
            Action::CatalogInstall(id) => {
                let entry = match ws.plugins.catalog.state() {
                    CatalogState::Ready { entries, .. } => {
                        entries.iter().find(|e| e.id == id).cloned()
                    }
                    _ => None,
                };
                if let Some(entry) = entry {
                    ws.plugins.install_from_catalog(&entry);
                }
            }
            Action::CatalogRetry => {
                ws.plugins.catalog.forget_failed_details();
                let fetch = ws.plugins.repo_fetch;
                ws.plugins.catalog.request(fetch, now_unix(), true);
            }
            Action::ClearCache(id) => ws.plugins.clear_cache(&id),
            Action::LoadFolder => self.start_choosing_folder(),
            Action::ReloadDev(id) => {
                ws.plugins.reload_dev(&id);
                self.usage_for = None;
            }
            Action::AutoReload(on) => {
                ws.config.plugin_dev.auto_reload = on;
                app_plugins::persist(ws);
            }
            Action::RemoveDev(id) => {
                ws.plugins.remove_dev_folder(&id, &mut ws.config);
                self.usage_for = None;
                app_plugins::persist(ws);
            }
            Action::RetryDev(dir) => ws.plugins.retry_dev_failure(&dir),
            Action::ForgetDev(dir) => {
                ws.plugins.forget_dev_failure(&dir, &mut ws.config);
                app_plugins::persist(ws);
            }
        }
    }
}

/// Der Ordner der installierten Plug-ins zur Anzeige und, falls er da ist, sich aber nicht lesen
/// lässt, der Fehler (ein fehlender Ordner ist kein Fehler: er entsteht beim ersten Installieren).
struct Folder {
    path: String,
    problem: Option<String>,
}

fn folder_state(plugins: &Plugins) -> Folder {
    let dir = &plugins.host.places().user;
    let problem = match std::fs::read_dir(dir) {
        Ok(_) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(e.to_string()),
    };
    Folder {
        path: display_path(dir),
        problem,
    }
}

/// Der Entwicklermodus, wie ihn das Fenster zeigt (aus der Konfiguration).
#[derive(Clone, Copy)]
struct DevView {
    /// Schalter „Entwicklermodus“ der Einstellungen.
    on: bool,
    /// Haken „Bei Änderung neu laden“.
    auto_reload: bool,
}

/// „Aus Datei…“, im Entwicklermodus „Aus Ordner laden…“, „Repo-Link“ und „Holen“ (nicht,
/// solange gewählt, gelesen, geholt oder der Dialog gezeigt wird; beim Holen „Wird geholt…“ und
/// „Abbrechen“). `state` ist (wird gewählt, Entwicklermodus).
fn show_toolbar(
    ui: &mut egui::Ui,
    plugins: &Plugins,
    state: (bool, bool),
    link: &mut String,
    actions: &mut Vec<Action>,
) {
    let (choosing, dev) = state;
    let busy =
        choosing || plugins.is_reading() || plugins.is_fetching() || plugins.install.is_some();
    let enabled = ui.is_enabled();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(enabled && !busy, egui::Button::new(install_plugin_label()))
            .clicked()
        {
            actions.push(Action::Install);
        }
        if dev
            && ui
                .add_enabled(enabled && !busy, egui::Button::new(load_folder_label()))
                .on_hover_text(tr!("plugin-dev-load-folder-hint"))
                .clicked()
        {
            actions.push(Action::LoadFolder);
        }
        ui.add_space(theme::SPACE_2);
        if plugins.is_fetching() {
            ui.label(tr!("plugin-install-fetching"));
            if ui
                .add_enabled(enabled, egui::Button::new(tr!("common-cancel")))
                .clicked()
            {
                actions.push(Action::CancelFetch);
            }
        } else {
            let field = theme::text_field_enabled(
                ui,
                enabled && !busy,
                egui::TextEdit::singleline(link)
                    .hint_text(tr!("plugin-install-link"))
                    .desired_width(LINK_FIELD_W),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let fetch = ui.add_enabled(
                enabled && !busy && !link.trim().is_empty(),
                egui::Button::new(tr!("plugin-install-fetch")),
            );
            if fetch.clicked() || (entered && !busy && !link.trim().is_empty()) {
                actions.push(Action::Fetch);
            }
        }
        if plugins.is_reading() {
            ui.label(tr!("plugin-settings-reading"));
        }
    });
}

/// Der Hinweis [`Plugins::note`] (Fehler beim Holen und Installieren), falls es einen gibt.
fn show_note(ui: &mut egui::Ui, plugins: &Plugins) {
    let warning = theme::palette(ui.visuals().dark_mode).warning;
    if let Some(note) = &plugins.note {
        ui.add(egui::Label::new(egui::RichText::new(note.as_str()).color(warning)).wrap());
    }
}

/// Hinweis ([`Plugins::note`]), ein unlesbarer Ordner und der Ordner der installierten Plug-ins.
fn show_notes(ui: &mut egui::Ui, plugins: &Plugins, folder: &Folder) {
    let warning = theme::palette(ui.visuals().dark_mode).warning;
    show_note(ui, plugins);
    if let Some(problem) = &folder.problem {
        ui.add(
            egui::Label::new(
                egui::RichText::new(tr!("addins-folder-unreadable", error = problem.as_str()))
                    .color(warning),
            )
            .wrap(),
        );
    }
    ui.add(
        egui::Label::new(
            egui::RichText::new(tr!("addins-folder", path = folder.path.as_str())).weak(),
        )
        .wrap(),
    );
}

/// Der angezeigte Fundort eines Eintrags (der aktive, sonst der erste).
fn shown(e: &PluginEntry) -> Option<usize> {
    e.active.or((!e.found.is_empty()).then_some(0))
}

/// Zustandstext eines Eintrags (kaputte Ordner mit ihrem Problem).
fn entry_state_text(e: &PluginEntry) -> String {
    if matches!(e.state, EntryState::Incompatible { .. }) {
        return state_text(&e.state);
    }
    match shown(e).map(|i| (&e.found[i].problem, e.active)) {
        Some((Some(problem), None)) => tr!("plugin-state-broken", problem = problem.as_str()),
        _ => state_text(&e.state),
    }
}

/// Links die Liste: je Plug-in Schalter, Name (wählt) und Zustand; leer „Keine Plug-ins
/// gefunden.“
fn show_list(
    ui: &mut egui::Ui,
    plugins: &Plugins,
    selected: Option<&str>,
    actions: &mut Vec<Action>,
    toggles: &mut BTreeMap<String, egui::Rect>,
) {
    let dark = ui.visuals().dark_mode;
    // Schalter und Rechte gehören dem Stand des Eintrags (`dev/<id>` bei einer Dev-Kopie).
    let states = plugins.host.plugin_states();
    ui.allocate_ui_with_layout(
        egui::vec2(LIST_W, BODY_H),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(LIST_W);
            theme::section_header(ui, &list_title(), theme::SUB_HEADER_H);
            ui.add_space(theme::SPACE_1);
            let entries = plugins.host.entries();
            if entries.is_empty() && plugins.dev_failures().is_empty() {
                ui.weak(tr!("plugin-settings-none"));
                return;
            }
            let list = egui::ScrollArea::vertical()
                .id_salt("planora_addins_list")
                .max_height(BODY_H - theme::SUB_HEADER_H)
                .auto_shrink([false, true]);
            theme::scroll_area(ui, list, |ui| {
                for e in entries {
                    if shown(e).is_none() {
                        continue;
                    }
                    let enabled = states.get(&e.state_key()).is_none_or(|s| s.enabled);
                    ui.horizontal(|ui| {
                        let mut on = enabled;
                        let toggle = ui
                            .add_enabled(
                                !matches!(
                                    e.state,
                                    EntryState::Stopped | EntryState::Incompatible { .. }
                                ),
                                egui::Checkbox::without_text(&mut on),
                            )
                            .on_hover_text(tr!("plugin-settings-enabled-hint"));
                        toggles.insert(e.id.clone(), toggle.rect);
                        if toggle.changed() {
                            actions.push(Action::Enable(e.id.clone(), on));
                        }
                        let is_selected = selected == Some(e.id.as_str());
                        let name = egui::Button::selectable(is_selected, entry_name(e))
                            .min_size(egui::vec2(ui.available_width() * 0.6, 0.0));
                        let mut name = ui.add(name);
                        // Auch wenn der Dev-Ordner gerade fehlt und das installierte läuft: der
                        // Ordner bleibt gemerkt, „Neu laden“ muss erreichbar bleiben.
                        let dev_dir = plugins.dev_dir(&e.id);
                        if let Some(dir) = &dev_dir {
                            name = name.on_hover_text(display_path(dir));
                        }
                        if name.clicked() {
                            actions.push(Action::Select(e.id.clone()));
                        }
                        if let Some(dir) = &dev_dir {
                            ui.weak(origin_text(Origin::Dev))
                                .on_hover_text(display_path(dir));
                        }
                        ui.label(
                            egui::RichText::new(entry_state_text(e))
                                .color(theme::palette(dark).text_secondary),
                        );
                    });
                }
                show_dev_failures(ui, plugins, actions);
            });
        },
    );
}

/// Rechts die Details des gewählten Plug-ins, Rechte mit Stand und „Zurücknehmen“ gleich zu
/// sehen.
/// Gemerkte Entwicklungsordner, die sich nicht laden ließen: je Ordner sein Name, „Entwicklung“
/// und der Grund, dazu „Neu laden“ und „Entfernen“ (nur vergessen).
fn show_dev_failures(ui: &mut egui::Ui, plugins: &Plugins, actions: &mut Vec<Action>) {
    let warning = theme::palette(ui.visuals().dark_mode).warning;
    for (dir, reason) in plugins.dev_failures() {
        let name = dir
            .file_name()
            .map_or_else(|| display_path(dir), |n| n.to_string_lossy().into_owned());
        ui.horizontal(|ui| {
            ui.label(name).on_hover_text(display_path(dir));
            ui.weak(origin_text(Origin::Dev));
        });
        ui.indent(("planora_addins_dev_failed", dir), |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(tr!("plugin-dev-failed", reason = reason.as_str()))
                        .color(warning),
                )
                .wrap(),
            );
            ui.horizontal(|ui| {
                if ui
                    .button(reload_label())
                    .on_hover_text(tr!("plugin-dev-reload-hint"))
                    .clicked()
                {
                    actions.push(Action::RetryDev(dir.clone()));
                }
                if ui
                    .button(remove_dev_label())
                    .on_hover_text(tr!("plugin-dev-remove-hint"))
                    .clicked()
                {
                    actions.push(Action::ForgetDev(dir.clone()));
                }
            });
        });
    }
}

/// Im Entwicklermodus der Teil der Details eines Entwicklungs-Plug-ins: Pfad, bei gleicher
/// Kennung der Hinweis [`dev_same_id_text`], „Neu laden“, „Bei Änderung neu laden“ und
/// „Entfernen“.
fn show_dev_details(
    ui: &mut egui::Ui,
    plugins: &Plugins,
    e: &PluginEntry,
    dev: DevView,
    actions: &mut Vec<Action>,
) {
    let Some(dir) = plugins.dev_dir(&e.id) else {
        return;
    };
    ui.add(egui::Label::new(tr!("plugin-dev-path", path = display_path(&dir))).wrap());
    if plugins.dev_shares_id(&e.id) {
        ui.add(
            egui::Label::new(
                egui::RichText::new(dev_same_id_text())
                    .color(theme::palette(ui.visuals().dark_mode).warning),
            )
            .wrap(),
        );
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(dev.on, egui::Button::new(reload_label()))
            .on_hover_text(tr!("plugin-dev-reload-hint"))
            .clicked()
        {
            actions.push(Action::ReloadDev(e.id.clone()));
        }
        let mut auto = dev.auto_reload;
        if ui
            .checkbox(&mut auto, auto_reload_label())
            .on_hover_text(tr!("plugin-dev-auto-reload-hint"))
            .changed()
        {
            actions.push(Action::AutoReload(auto));
        }
        if ui
            .button(remove_dev_label())
            .on_hover_text(tr!("plugin-dev-remove-hint"))
            .clicked()
        {
            actions.push(Action::RemoveDev(e.id.clone()));
        }
    });
}

fn show_details(
    ui: &mut egui::Ui,
    plugins: &Plugins,
    selected: Option<&str>,
    dev: DevView,
    actions: &mut Vec<Action>,
) {
    let dark = ui.visuals().dark_mode;
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(width, BODY_H),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            let entry = selected.and_then(|id| plugins.host.entries().iter().find(|e| e.id == id));
            let Some((e, i)) = entry.and_then(|e| shown(e).map(|i| (e, i))) else {
                theme::section_header(ui, &title(), theme::SUB_HEADER_H);
                ui.add_space(theme::SPACE_1);
                ui.weak(tr!("addins-details-empty"));
                return;
            };
            let f = &e.found[i];
            let m = &f.manifest;
            theme::section_header(ui, &entry_name(e), theme::SUB_HEADER_H);
            ui.add_space(theme::SPACE_1);
            let details = egui::ScrollArea::vertical()
                .id_salt("planora_addins_details")
                .max_height(BODY_H - theme::SUB_HEADER_H)
                .auto_shrink([false, true]);
            theme::scroll_area(ui, details, |ui| {
                let version = m.version.to_string();
                ui.horizontal(|ui| {
                    ui.label(version.as_str());
                    ui.weak(origin_text(f.origin));
                    if f.provenance.as_ref().is_some_and(|p| p.catalog) {
                        ui.weak(tr!("addins-from-catalog"));
                    }
                    ui.label(entry_state_text(e));
                });
                // Mit gemerktem Dev-Ordner, auch wenn er gerade fehlt (dann läuft ein
                // installiertes derselben Kennung): „Neu laden“ bleibt erreichbar.
                if plugins.dev_dir(&e.id).is_some() {
                    show_dev_details(ui, plugins, e, dev, actions);
                }
                // Fremde Fassung der Schnittstelle: die Meldung statt der Einstellungen.
                if let EntryState::Incompatible { api } = &e.state
                    && let Some(text) = planora_plugin_host::places::api_incompatible(api)
                {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(text).color(theme::palette(dark).warning),
                        )
                        .wrap(),
                    );
                }
                // Einstellungen des laufenden Plug-ins (Vertrag 0.4, `registration.settings`). Ist das
                // Fenster schmal, bricht die Zeile um (L-E7-016).
                ui.horizontal_wrapped(|ui| {
                    if plugins.host.has_settings(&e.id) && ui.button(settings_label()).clicked() {
                        actions.push(Action::Settings(e.id.clone()));
                    }
                    // Das Protokoll gibt es immer, auch ohne Entwicklermodus; es gehört zur
                    // laufenden Fassung (`dev/<id>` getrennt von `<id>`).
                    if ui
                        .button(crate::plugin_log_window::open_label())
                        .on_hover_text(tr!("plugin-log-open-hint"))
                        .clicked()
                    {
                        actions.push(Action::Log(e.state_key()));
                    }
                });
                ui.label(tr!("plugin-settings-author", author = m.author.as_str()));
                let lang = planora_i18n::current().id().to_string();
                let description = installed_description(plugins, &e.id, f, &lang);
                if !description.is_empty() {
                    ui.add(egui::Label::new(description).wrap());
                }
                ui.add_space(theme::SPACE_2);
                if m.rights.is_empty() {
                    ui.label(tr!("plugin-settings-no-rights"));
                } else {
                    ui.strong(tr!("plugin-settings-rights"));
                    for &r in &m.rights {
                        let grant = e.rights.state(r);
                        ui.horizontal(|ui| {
                            ui.label(right_name(r, &m.net_hosts));
                            ui.weak(grant_text_available(plugins.host.right_available(r), grant));
                            if ui
                                .add_enabled(grant.is_some(), egui::Button::new(revoke_label()))
                                .on_hover_text(tr!("plugin-right-revoke-hint"))
                                .clicked()
                            {
                                actions.push(Action::Revoke(e.id.clone(), r));
                            }
                        });
                        if r == Right::FsFolder
                            && let Some(g) = plugins.folder_grant(&e.id)
                        {
                            ui.indent(("planora_addins_folder", &e.id), |ui| {
                                ui.add(
                                    egui::Label::new(tr!(
                                        "plugin-folder-granted",
                                        path = display_path(&g.root)
                                    ))
                                    .wrap(),
                                );
                                ui.weak(if g.write {
                                    tr!("plugin-folder-access-write")
                                } else {
                                    tr!("plugin-folder-access-read")
                                });
                            });
                        }
                    }
                }
                // Eigener Datenordner: zuletzt gezählte Belegung und „Zwischenspeicher leeren“.
                ui.add_space(theme::SPACE_2);
                ui.horizontal(|ui| {
                    if let Some((data, cache)) = plugins.data_usage(&e.id) {
                        ui.label(usage_text(data, cache));
                    }
                    if ui.button(clear_cache_label()).clicked() {
                        actions.push(Action::ClearCache(e.id.clone()));
                    }
                });
                if let Some(source) = plugins.source_link(&e.id) {
                    ui.add_space(theme::SPACE_2);
                    ui.add(
                        egui::Label::new(tr!("plugin-install-source", source = source.web_url()))
                            .wrap(),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !plugins.is_checking(),
                                egui::Button::new(check_updates_label()),
                            )
                            .clicked()
                        {
                            actions.push(Action::CheckUpdates);
                        }
                        if let Some(u) = plugins.found_update(&e.id)
                            && ui
                                .button(update_to_label(&u.to.version.to_string()))
                                .clicked()
                        {
                            actions.push(Action::OpenUpdate(e.id.clone()));
                        }
                    });
                }
                if let Some(active) = e.active {
                    for (j, g) in e.found.iter().enumerate() {
                        if j != active {
                            ui.weak(shadowed_text(
                                g.origin,
                                &g.manifest.version.to_string(),
                                &version,
                            ));
                        }
                    }
                }
                if e.found.iter().any(|g| g.origin == Origin::User) {
                    ui.add_space(theme::SPACE_2);
                    if ui
                        .button(remove_plugin_label(plugins.dev_shares_id(&e.id)))
                        .clicked()
                    {
                        actions.push(Action::Remove(e.id.clone()));
                    }
                }
                show_licenses(ui, e, f, dark);
            });
        },
    );
}

/// Höchste Höhe des Lizenztextes einer Bibliothek; längere Texte rollen.
const LICENSE_TEXT_MAX_H: f32 = 300.0;

/// Der Abschnitt „Lizenzen“: zuerst die eigene Lizenz aus dem Manifest, dann je Bibliothek eine
/// Zeile „Name Version – SPDX“, aufklappbar mit dem Lizenztext. Eine nicht GPL-verträgliche
/// Lizenz bekommt nur den Hinweis an der Zeile. Fehlt die Liste oder ist sie kaputt, steht da
/// „keine Angaben“ (bei der kaputten mit dem Grund, klein darunter).
fn show_licenses(
    ui: &mut egui::Ui,
    e: &PluginEntry,
    f: &planora_plugin_host::places::Found,
    dark: bool,
) {
    use planora_plugin_host::license_list::Licenses;
    ui.add_space(theme::SPACE_2);
    ui.separator();
    ui.strong(tr!("addins-licenses-title"));
    // Die eigene Lizenz steht nur hier (nicht noch einmal oben in den Details), mit dem Hinweis,
    // wenn sie nicht GPL-verträglich ist.
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!(
            "addins-licenses-own",
            license = f.manifest.license.as_str()
        ));
        if !license_ok(&f.manifest.license) {
            ui.colored_label(theme::palette(dark).warning, tr!("plugin-license-unknown"));
        }
    });
    match &f.licenses {
        Licenses::Missing => {
            ui.weak(tr!("addins-licenses-none"));
        }
        Licenses::Broken(error) => {
            ui.weak(tr!("addins-licenses-none"));
            ui.add(
                egui::Label::new(
                    egui::RichText::new(planora_plugin_host::texts::coded(error))
                        .small()
                        .weak(),
                )
                .wrap(),
            );
        }
        Licenses::List(list) if list.libraries.is_empty() => {
            ui.weak(tr!("addins-licenses-empty"));
        }
        Licenses::List(list) => {
            for (i, lib) in list.libraries.iter().enumerate() {
                let spdx = if lib.license.trim().is_empty() {
                    tr!("addins-license-spdx-none")
                } else {
                    lib.license.clone()
                };
                let row = format!("{} {} – {}", lib.name, lib.version, spdx);
                let id = ui.make_persistent_id(("planora_addins_license", &e.id, f.origin, i));
                egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    false,
                )
                .show_header(ui, |ui| {
                    ui.label(row);
                    if !license_ok(&lib.license) {
                        ui.colored_label(
                            theme::palette(dark).warning,
                            tr!("plugin-license-unknown"),
                        );
                    }
                })
                .body(|ui| {
                    if lib.text.trim().is_empty() {
                        ui.weak(tr!("addins-license-text-missing"));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt(id.with("text"))
                            .max_height(LICENSE_TEXT_MAX_H)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.add(egui::Label::new(lib.text.as_str()).wrap());
                            });
                    }
                });
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Reiter „Katalog“
// ---------------------------------------------------------------------------------------------

/// Kantenlänge des Symbols in der Liste (Punkte).
const SYMBOL_SIZE: f32 = 24.0;
/// Größte Kantenlänge eines Symbols in Pixeln (es wird mit 24 Punkten gezeigt); größere Bilder
/// gelten als unbrauchbar (Standardsymbol), so bleibt der Speicher je Symbol klein.
pub const SYMBOL_MAX_PIXELS: u32 = 256;
/// Die Kategorien, für die das Programm eine Übersetzung kennt (alles andere ist „Sonstiges“).
const KNOWN_CATEGORIES: [&str; 4] = ["elektronik", "import-export", "werkzeuge", "beispiele"];
/// Breite des Suchfelds.
const SEARCH_FIELD_W: f32 = 320.0;

/// Der Schlüssel einer Kategorie: sie selbst, wenn sie bekannt ist, sonst leer („Sonstiges“).
fn category_key(category: &str) -> &str {
    KNOWN_CATEGORIES
        .iter()
        .find(|k| **k == category)
        .copied()
        .unwrap_or("")
}

/// Die Kategorie-Schlüssel der Einträge in der Reihenfolge des ersten Auftretens (ohne
/// Wiederholung); der leere Schlüssel steht für „Sonstiges“.
fn category_keys(entries: &[CatalogEntry]) -> Vec<&str> {
    let mut keys: Vec<&str> = Vec::new();
    for e in entries {
        let key = category_key(&e.category);
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// Anzeigetext einer Kategorie (nach [`category_key`]).
fn category_text(key: &str) -> String {
    match key {
        "elektronik" => tr!("catalog-category-elektronik"),
        "import-export" => tr!("catalog-category-import-export"),
        "werkzeuge" => tr!("catalog-category-werkzeuge"),
        "beispiele" => tr!("catalog-category-beispiele"),
        _ => tr!("catalog-category-other"),
    }
}

/// Die Beschreibung eines installierten Plug-ins (Fundort `found`, Kennung `id`) in `lang`.
///
/// `plugin.toml` trägt nur eine Beschreibung, der Katalog eine je Sprache. Steht das Plug-in im
/// geladenen Katalog (auch aus dem Zwischenspeicher) und hat es dort eine Beschreibung, gilt die
/// Katalogfassung in `lang` (sonst Englisch, wie im Reiter „Katalog“). Sonst, und für einen
/// Entwicklungsordner (dessen `plugin.toml` gerade bearbeitet wird), bleibt der Text aus dem
/// Manifest.
pub fn installed_description<'a>(
    plugins: &'a Plugins,
    id: &str,
    found: &'a planora_plugin_host::places::Found,
    lang: &str,
) -> &'a str {
    let manifest = found.manifest.description.as_str();
    if found.origin == Origin::Dev {
        return manifest;
    }
    let CatalogState::Ready { entries, .. } = plugins.catalog.state() else {
        return manifest;
    };
    match entries.iter().find(|c| c.id == id) {
        Some(c) if !c.description_in(lang).trim().is_empty() => c.description_in(lang),
        _ => manifest,
    }
}

/// Der Name eines Katalogeintrags in `lang`; ohne Namen die Kennung.
fn catalog_name(e: &CatalogEntry, lang: &str) -> String {
    let name = e.name_in(lang).trim();
    if name.is_empty() {
        e.id.clone()
    } else {
        name.to_string()
    }
}

/// Passt der Eintrag zu Suchtext (Name und Beschreibung, ohne Groß/Klein) und Kategorie?
fn matches(e: &CatalogEntry, lang: &str, search: &str, category: Option<&str>) -> bool {
    if category.is_some_and(|c| c != category_key(&e.category)) {
        return false;
    }
    let needle = search.trim().to_lowercase();
    needle.is_empty()
        || catalog_name(e, lang).to_lowercase().contains(&needle)
        || e.description_in(lang).to_lowercase().contains(&needle)
}

/// Was der Katalog-Reiter vom Fenster braucht: Suchtext und Kategorie (veränderbar) und die Wahl.
struct CatalogView<'a> {
    search: &'a mut String,
    category: &'a mut Option<String>,
    symbols: &'a mut SymbolCache,
    selected: Option<&'a str>,
    /// Ausgabe: der Eintrag, dessen Details gezeigt werden (dafür holt das Fenster die neueste
    /// Version und die Rechte aus dem Repo).
    shown: &'a mut Option<CatalogEntry>,
}

/// Die Texturen der Symbole eines Stands des Katalogs: Name → (Hash der Bytes, Textur oder
/// `None` für ein unlesbares Symbol). Ändert sich der Stand (`fetched_at`), wird alles neu
/// aufgebaut, die alten Texturen fallen weg.
#[derive(Default)]
struct SymbolCache {
    stamp: Option<u64>,
    map: BTreeMap<String, (u64, Option<SymbolImage>)>,
}

impl SymbolCache {
    fn sync(&mut self, stamp: u64) {
        if self.stamp != Some(stamp) {
            self.map.clear();
            self.stamp = Some(stamp);
        }
    }
}

/// Ein gelesenes Symbol und seine mittlere Farbe (danach richtet sich der Grund dahinter).
#[derive(Clone)]
struct SymbolImage {
    texture: egui::TextureHandle,
    color: egui::Color32,
}

/// Mindestabstand (Kontrast) der mittleren Farbe eines Symbols zum Fenster; darunter bekommt es
/// einen eigenen Grund.
const SYMBOL_CONTRAST: f32 = 2.5;

/// Der Grund hinter einem Symbol mit der mittleren Farbe `color` auf dem Fenstergrund `panel`:
/// `None`, wenn es sich dort gut abhebt, sonst ein neutrales helles oder dunkles Grau, je
/// nachdem, worauf es besser zu sehen ist.
pub fn symbol_ground(color: egui::Color32, panel: egui::Color32) -> Option<egui::Color32> {
    if theme::contrast_ratio(color, panel) >= SYMBOL_CONTRAST {
        return None;
    }
    let (light, dark) = (theme::SYMBOL_GROUND_LIGHT, theme::SYMBOL_GROUND_DARK);
    let better = theme::contrast_ratio(color, light) >= theme::contrast_ratio(color, dark);
    Some(if better { light } else { dark })
}

/// Die Reiter „Installiert“ und „Katalog“.
fn show_tabs(ui: &mut egui::Ui, tab: AddinsTab, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        for (this, label) in [
            (AddinsTab::Installed, tr!("addins-tab-installed")),
            (AddinsTab::Catalog, tr!("addins-tab-catalog")),
        ] {
            if ui
                .add(egui::Button::selectable(tab == this, label))
                .clicked()
                && tab != this
            {
                actions.push(Action::Tab(this));
            }
        }
    });
}

/// „Erneut versuchen“: holt den Katalog sofort neu (auch innerhalb der Wartezeit); gesperrt,
/// solange er lädt.
fn retry_button(ui: &mut egui::Ui, plugins: &Plugins, enabled: bool, actions: &mut Vec<Action>) {
    if ui
        .add_enabled(
            enabled && !plugins.catalog.is_loading(),
            egui::Button::new(tr!("catalog-retry")),
        )
        .clicked()
    {
        actions.push(Action::CatalogRetry);
    }
}

/// Der Reiter „Katalog“: Suche und Kategorie, Hinweise zum Stand, darunter je nach Zustand die
/// Liste mit den Details oder die Meldung.
fn show_catalog(
    ui: &mut egui::Ui,
    plugins: &Plugins,
    view: &mut CatalogView<'_>,
    actions: &mut Vec<Action>,
) {
    let dark = ui.visuals().dark_mode;
    let warning = theme::palette(dark).warning;
    let enabled = ui.is_enabled();
    show_note(ui, plugins);
    let state = plugins.catalog.state();
    if matches!(state, CatalogState::Ready { .. }) {
        show_filters(ui, plugins, view, enabled);
    }
    // Hinweise: Stand (offline oder fehlerhaft) und „wird geladen“.
    if let CatalogState::Ready {
        fetched_at,
        stale: Some(reason),
        ..
    } = state
    {
        let date = unix_time_text(*fetched_at as i64);
        let text = match reason {
            StaleReason::Offline => tr!("catalog-offline-since", datum = date.as_str()),
            StaleReason::Invalid => format!(
                "{} {}",
                reason.text(),
                tr!("catalog-state-date", datum = date.as_str())
            ),
        };
        ui.add(egui::Label::new(egui::RichText::new(text).color(warning)).wrap());
        retry_button(ui, plugins, enabled, actions);
    }
    if plugins.catalog.is_loading() {
        ui.weak(tr!("catalog-loading"));
    }
    ui.add_space(theme::SPACE_1);
    match state {
        CatalogState::Never => {
            if !plugins.catalog.is_loading() {
                ui.weak(tr!("catalog-loading"));
            }
        }
        CatalogState::Failed(text) => {
            ui.colored_label(warning, tr!("catalog-failed"));
            ui.add(egui::Label::new(text.as_str()).wrap());
            retry_button(ui, plugins, enabled, actions);
        }
        CatalogState::TooNew(_) => {
            ui.colored_label(warning, tr!("catalog-too-new"));
        }
        CatalogState::Ready {
            entries,
            symbols,
            fetched_at,
            ..
        } => {
            view.symbols.sync(*fetched_at);
            let lang = planora_i18n::current().id().to_string();
            let shown: Vec<&CatalogEntry> = entries
                .iter()
                .filter(|e| matches(e, &lang, view.search, view.category.as_deref()))
                .collect();
            let current = view
                .selected
                .and_then(|id| shown.iter().find(|e| e.id == id))
                .or(shown.first())
                .copied();
            *view.shown = current.cloned();
            ui.horizontal_top(|ui| {
                show_catalog_list(
                    ui,
                    &shown,
                    (symbols, view.symbols),
                    current.map(|e| e.id.as_str()),
                    entries.is_empty(),
                    &lang,
                    actions,
                );
                ui.add_space(theme::SPACE_4);
                show_catalog_details(ui, plugins, current, &lang, actions);
            });
        }
    }
}

/// Suchfeld und Auswahl der Kategorie.
fn show_filters(ui: &mut egui::Ui, plugins: &Plugins, view: &mut CatalogView<'_>, enabled: bool) {
    let keys = match plugins.catalog.state() {
        CatalogState::Ready { entries, .. } => category_keys(entries),
        _ => Vec::new(),
    };
    ui.horizontal(|ui| {
        theme::text_field_enabled(
            ui,
            enabled,
            egui::TextEdit::singleline(view.search)
                .hint_text(tr!("catalog-search-hint"))
                .desired_width(SEARCH_FIELD_W),
        );
        ui.add_space(theme::SPACE_2);
        ui.label(tr!("catalog-category-label"));
        let current = match view.category.as_deref() {
            Some(key) => category_text(key),
            None => tr!("catalog-category-all"),
        };
        ui.add_enabled_ui(enabled, |ui| {
            egui::ComboBox::from_id_salt("planora_catalog_category")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(view.category.is_none(), tr!("catalog-category-all"))
                        .clicked()
                    {
                        *view.category = None;
                    }
                    for key in keys {
                        let on = view.category.as_deref() == Some(key);
                        if ui.selectable_label(on, category_text(key)).clicked() {
                            *view.category = Some(key.to_string());
                        }
                    }
                });
        });
    });
}

/// Links die Liste der Katalogeinträge: Symbol, Name (wählt) und Kategorie.
fn show_catalog_list(
    ui: &mut egui::Ui,
    shown: &[&CatalogEntry],
    symbols: (&Symbols, &mut SymbolCache),
    current: Option<&str>,
    catalog_empty: bool,
    lang: &str,
    actions: &mut Vec<Action>,
) {
    let dark = ui.visuals().dark_mode;
    ui.allocate_ui_with_layout(
        egui::vec2(LIST_W, BODY_H),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(LIST_W);
            theme::section_header(ui, &list_title(), theme::SUB_HEADER_H);
            ui.add_space(theme::SPACE_1);
            if shown.is_empty() {
                ui.weak(if catalog_empty {
                    tr!("catalog-empty")
                } else {
                    tr!("catalog-no-match")
                });
                return;
            }
            let list = egui::ScrollArea::vertical()
                .id_salt("planora_catalog_list")
                .max_height(BODY_H - theme::SUB_HEADER_H)
                .auto_shrink([false, true]);
            theme::scroll_area(ui, list, |ui| {
                for e in shown {
                    ui.horizontal(|ui| {
                        show_symbol(ui, e, symbols.0, symbols.1);
                        // Fester Platz für den Namen; ein zu langer wird mit „…“ gekürzt, die
                        // Liste bleibt so breit, und rechts bleibt Platz für die Kategorie.
                        let name_w = ui.available_width() * 0.6;
                        let name = egui::Button::selectable(
                            current == Some(e.id.as_str()),
                            catalog_name(e, lang),
                        )
                        .truncate()
                        .min_size(egui::vec2(name_w, 0.0));
                        let clicked = ui
                            .allocate_ui(egui::vec2(name_w, 0.0), |ui| ui.add(name))
                            .inner
                            .clicked();
                        if clicked {
                            actions.push(Action::CatalogSelect(e.id.clone()));
                        }
                        ui.label(
                            egui::RichText::new(category_text(category_key(&e.category)))
                                .color(theme::palette(dark).text_secondary),
                        );
                    });
                }
            });
        },
    );
}

/// Rechts die Details des gewählten Katalogeintrags und der Knopf je nach Stand.
fn show_catalog_details(
    ui: &mut egui::Ui,
    plugins: &Plugins,
    current: Option<&CatalogEntry>,
    lang: &str,
    actions: &mut Vec<Action>,
) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(width, BODY_H),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            let Some(e) = current else {
                theme::section_header(ui, &title(), theme::SUB_HEADER_H);
                ui.add_space(theme::SPACE_1);
                ui.weak(tr!("catalog-details-empty"));
                return;
            };
            theme::section_header(ui, &catalog_name(e, lang), theme::SUB_HEADER_H);
            ui.add_space(theme::SPACE_1);
            let details = egui::ScrollArea::vertical()
                .id_salt("planora_catalog_details")
                .max_height(BODY_H - theme::SUB_HEADER_H)
                .auto_shrink([false, true]);
            theme::scroll_area(ui, details, |ui| {
                let description = e.description_in(lang);
                if !description.is_empty() {
                    ui.add(egui::Label::new(description).wrap());
                }
                ui.add_space(theme::SPACE_2);
                ui.label(tr!(
                    "catalog-detail-category",
                    category = category_text(category_key(&e.category))
                ));
                ui.add(
                    egui::Label::new(tr!("catalog-detail-source", source = e.repo.web_url()))
                        .wrap(),
                );
                let update = plugins.found_update(&e.id);
                // Ohne Update ist die installierte Version die neueste bekannte; nicht installiert „–“.
                let installed_version = plugins
                    .host
                    .entries()
                    .iter()
                    .find(|p| p.id == e.id)
                    .and_then(|p| shown(p).map(|i| p.found[i].manifest.version.to_string()));
                // Die neueste Version und die verlangten Rechte stehen im Paket des neuesten
                // Releases (K-003): sie kommen beim Öffnen der Details aus dem Repo; bis zur Antwort
                // steht „wird geladen“, ohne Antwort (offline) bleibt die Angabe des Katalogs.
                let detail = plugins.catalog.detail(&e.id, &e.repo.web_url());
                let fallback = update
                    .map(|u| u.to.version.to_string())
                    .or(installed_version)
                    .unwrap_or_else(|| tr!("catalog-version-unknown"));
                let latest = match detail {
                    Some(Detail::Known(info)) => info.version.clone(),
                    // Noch nicht angefordert (das Fenster holt sie am Ende dieses Bildes): wie laufend.
                    None | Some(Detail::Loading) => tr!("catalog-detail-loading"),
                    Some(Detail::Unavailable(_)) => fallback,
                };
                ui.label(tr!("catalog-detail-latest", version = latest));
                match detail {
                    Some(Detail::Known(info)) if info.rights.is_empty() => {
                        ui.label(tr!("plugin-settings-no-rights"));
                    }
                    Some(Detail::Known(info)) => {
                        ui.strong(tr!("plugin-settings-rights"));
                        for &r in &info.rights {
                            ui.label(right_name(r, &info.net_hosts));
                        }
                    }
                    None | Some(Detail::Loading) => {
                        ui.weak(tr!("catalog-rights-loading"));
                    }
                    Some(Detail::Unavailable(reason)) => {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tr!(
                                    "catalog-detail-unavailable",
                                    reason = reason.as_str()
                                ))
                                .weak(),
                            )
                            .wrap(),
                        );
                        ui.add(egui::Label::new(tr!("catalog-rights-later")).wrap());
                    }
                }
                ui.add_space(theme::SPACE_2);
                let installed = plugins
                    .host
                    .entries()
                    .iter()
                    .any(|p| p.id == e.id && !p.found.is_empty());
                let busy =
                    plugins.is_fetching() || plugins.is_reading() || plugins.install.is_some();
                let enabled = ui.is_enabled();
                ui.horizontal(|ui| {
                    if installed && let Some(u) = update {
                        let label = update_to_label(&u.to.version.to_string());
                        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                            actions.push(Action::OpenUpdate(e.id.clone()));
                        }
                    } else if installed {
                        ui.add_enabled(false, egui::Button::new(tr!("catalog-installed")));
                    } else if let Some(text) = plugins.catalog.incompatible_text(
                        &e.id,
                        match detail {
                            Some(Detail::Known(info)) => Some(info.version.as_str()),
                            _ => None,
                        },
                    ) {
                        // Das Paket war für eine andere Fassung der Schnittstelle gebaut.
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(text)
                                    .color(theme::palette(ui.visuals().dark_mode).warning),
                            )
                            .wrap(),
                        );
                    } else {
                        let install = egui::Button::new(tr!("catalog-install"));
                        if ui.add_enabled(enabled && !busy, install).clicked() {
                            actions.push(Action::CatalogInstall(e.id.clone()));
                        }
                        if plugins.is_fetching() {
                            ui.label(tr!("plugin-install-fetching"));
                            let cancel = egui::Button::new(tr!("common-cancel"));
                            if ui.add_enabled(enabled, cancel).clicked() {
                                actions.push(Action::CancelFetch);
                            }
                        }
                    }
                });
            });
        },
    );
}

/// Das Symbol eines Eintrags (24 px) oder, wenn es fehlt oder sich nicht lesen lässt, das
/// Standardsymbol.
fn show_symbol(ui: &mut egui::Ui, e: &CatalogEntry, symbols: &Symbols, cache: &mut SymbolCache) {
    let texture = e
        .symbol
        .as_deref()
        .and_then(|name| symbols.get(name).map(|symbol| (name, symbol)))
        .and_then(|(name, symbol)| symbol_texture(ui.ctx(), cache, name, symbol));
    match texture {
        Some(t) => {
            let size = egui::vec2(SYMBOL_SIZE, SYMBOL_SIZE);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            if let Some(ground) = symbol_ground(t.color, ui.visuals().window_fill) {
                ui.painter().rect_filled(rect.expand(2.0), 4.0, ground);
            }
            egui::Image::new(&t.texture).paint_at(ui, rect);
        }
        None => default_symbol(ui),
    }
}

/// Das Standardsymbol: ein Baustein (Rechteck mit Zapfen), in der Textfarbe.
fn default_symbol(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(SYMBOL_SIZE, SYMBOL_SIZE), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let color = theme::palette(ui.visuals().dark_mode).text_secondary;
    let body = rect.shrink2(egui::vec2(3.0, 5.0));
    ui.painter().rect_stroke(
        body,
        3.0,
        egui::Stroke::new(1.5, color),
        egui::StrokeKind::Inside,
    );
    let knob = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, body.top() - 1.0),
        egui::vec2(8.0, 4.0),
    );
    ui.painter().rect_filled(knob, 1.0, color);
}

/// Die Textur eines Symbols, einmal je Stand des Katalogs gelesen und in `cache` gemerkt (am
/// Hash aus [`Symbol`] erkennt es einen geänderten Inhalt gleicher Länge unter demselben Namen);
/// `None`, wenn sich die Bytes nicht als PNG oder SVG lesen lassen (dafür steht das Standardsymbol) oder
/// das Bild zu groß ist.
fn symbol_texture(
    ctx: &egui::Context,
    cache: &mut SymbolCache,
    name: &str,
    symbol: &Symbol,
) -> Option<SymbolImage> {
    let (hash, bytes) = (symbol.hash, symbol.bytes.as_slice());
    if let Some((cached, texture)) = cache.map.get(name)
        && *cached == hash
    {
        return texture.clone();
    }
    let texture = if bytes.len() as u64 > MAX_SYMBOL_BYTES {
        None
    } else {
        decode_symbol(bytes).map(|image| SymbolImage {
            color: theme::mean_color(&image),
            texture: ctx.load_texture(
                format!("katalog-symbol-{name}"),
                image,
                egui::TextureOptions::LINEAR,
            ),
        })
    };
    cache.map.insert(name.to_string(), (hash, texture.clone()));
    texture
}

/// Liest ein PNG oder SVG. PNG über [`SYMBOL_MAX_PIXELS`] Kantenlänge gilt als unbrauchbar (die
/// Größe steht im Kopf der Datei, so wird nichts Riesiges entpackt); SVG wird geprüft und auf
/// höchstens so viel gerastert ([`crate::plugin_icons::rasterize_svg`], Restpunkte Task 13).
pub fn decode_symbol(bytes: &[u8]) -> Option<egui::ColorImage> {
    const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if !bytes.starts_with(PNG_MAGIC) {
        return crate::plugin_icons::rasterize_svg(bytes, SYMBOL_MAX_PIXELS);
    }
    if bytes.len() < 24 {
        return None;
    }
    let dim =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (w, h) = (dim(16), dim(20));
    if w == 0 || h == 0 || w > SYMBOL_MAX_PIXELS || h > SYMBOL_MAX_PIXELS {
        return None;
    }
    let icon = crate::logo::decode(bytes)?;
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    ))
}
