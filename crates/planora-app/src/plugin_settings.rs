//! Der Einstellungsdialog eines Plug-ins (Plug-ins Etappe 4): geöffnet im Fenster
//! „Zusatzmodule“ über „Einstellungen …“, beschrieben vom Plug-in in `registration.settings` und
//! gezeichnet mit den Bausteinen der Plug-in-Dialoge ([`crate::plugin_dialog`]; ohne Vorschau
//! und ohne „Im Modell wählen“, das prüft schon der Host), abdockbar unter `plugin_settings`.
//!
//! Vorbelegt ist der Dialog mit den gespeicherten Werten (`config.plugins[id].settings`).
//! Änderungen im Dialog gehen nicht an das Plug-in; erst „OK“ übernimmt die Werte
//! ([`planora_plugin_host::PluginHost::apply_settings`], dort `on-settings` mit den geänderten
//! Kennungen) und speichert sie gleich ([`crate::plugins::persist`]). „Abbrechen“, Esc und das
//! Schließen-Symbol lassen alles, wie es war. Lehnt der Host die Werte ab (zu groß), bleibt der
//! Dialog mit der Eingabe offen und die Meldung steht unter dem Feld
//! ([`OpenPluginDialog::error`]). Zahlen stehen im Dialog in der Anzeigeeinheit und werden in mm
//! bzw. Grad gespeichert; ein Wechsel der Einheit ändert keinen Wert und meldet nichts. Hält das Plug-in an oder startet es neu, geht der Dialog ohne Wirkung zu.

use crate::plugin_dialog::{self, DialogEnv, OpenPluginDialog};
use crate::workspace::Workspace;
use planora_plugin_host::runtime::DialogEvent;

/// Ein offener Einstellungsdialog.
#[derive(Debug)]
pub struct SettingsDialog {
    /// Kennung des Plug-ins.
    pub plugin: String,
    /// Der Dialog mit seinen Werten.
    pub dialog: OpenPluginDialog,
    /// Generation der Instanz beim Öffnen (ein Neustart schließt den Dialog).
    generation: u64,
}

/// Öffnet den Einstellungsdialog von `plugin`, vorbelegt mit den gespeicherten Werten; ohne
/// Einstellungen oder wenn es nicht läuft, nichts. Ein schon offener Einstellungsdialog
/// (auch eines anderen Plug-ins) wird ersetzt.
pub fn open(ws: &mut Workspace, plugin: &str) {
    let host = &ws.plugins.host;
    let (Some(spec), Some(generation)) = (host.settings_dialog(plugin), host.generation(plugin))
    else {
        return;
    };
    ws.plugins.settings = Some(SettingsDialog {
        plugin: plugin.to_string(),
        dialog: OpenPluginDialog::new(plugin, spec),
        generation,
    });
}

/// Zeichnet den offenen Einstellungsdialog; „OK“ übernimmt und speichert die Werte (eine
/// Ablehnung über der Grenze lässt den Dialog offen, die Meldung steht unter dem Feld),
/// „Abbrechen“ tut nichts. Ein `changed` geht nicht an das Plug-in.
pub fn show(ctx: &egui::Context, ws: &mut Workspace) {
    let Some(mut s) = ws.plugins.settings.take() else {
        return;
    };
    let host = &ws.plugins.host;
    if host.generation(&s.plugin) != Some(s.generation) {
        return;
    }
    let language = planora_i18n::current().id().to_string();
    let texts = |key: &str| host.text(&s.plugin, &language, key);
    let dir = crate::plugin_tree::package_dir(host, &s.plugin);
    // Einstellungen gehören zu keinem Dokument: Formeln kennen keine Parameter.
    let scope = planora_feature::ParamScope::default();
    let env = DialogEnv {
        scope: &scope,
        model_read: false,
        sketch_open: false,
        package_dir: dir.as_ref(),
    };
    let id = egui::Id::unique(("planora_plugin_settings", &s.plugin));
    let event = plugin_dialog::show_as(ctx, &mut s.dialog, &texts, &env, "plugin_settings", id);
    // Der Einstellungsdialog hat keinen Empfänger für Strg+C/X/V: gesammelte Ereignisse
    // würden sich sonst über die Bilder anhäufen.
    s.dialog.clip_events.clear();
    match event {
        Some(DialogEvent::Ok(values)) => match ws.plugins.host.apply_settings(&s.plugin, &values) {
            Ok(()) => {
                crate::plugins::persist(ws);
            }
            Err(e) => {
                // Abgelehnt: der Dialog bleibt mit der Eingabe, die Meldung steht beim Feld.
                s.dialog.error = Some((too_large_field(&values), e));
                ws.plugins.settings = Some(s);
            }
        },
        Some(DialogEvent::Cancel) => {}
        Some(DialogEvent::Changed(_)) => {
            // Wer etwas ändert, hat die Meldung gelesen.
            s.dialog.error = None;
            ws.plugins.settings = Some(s);
        }
        None => ws.plugins.settings = Some(s),
    }
}

/// Das Feld, dessen Wert über der Grenze für einen Wert liegt (das größte); `None`, wenn kein
/// einzelner Wert zu groß ist (zu viele Werte oder zusammen zu groß).
fn too_large_field(
    values: &[(String, planora_plugin_host::runtime::FieldValue)],
) -> Option<String> {
    let settings = planora_plugin_host::settings::values_to_settings(values);
    settings
        .iter()
        .filter(|(_, v)| v.len() > planora_plugin_host::settings::MAX_SETTING_VALUE)
        .max_by_key(|(_, v)| v.len())
        .map(|(k, _)| k.clone())
}
