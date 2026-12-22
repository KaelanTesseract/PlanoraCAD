//! Kleine Konfiguration (gewählte Wurzel, Favoriten der Dateiauswahl, Durchsichtigkeit der
//! Panels, Abweichungen der Tastenbelegung, Einstellungen der Updates, Design, Sprache), ohne neue
//! Abhängigkeit.

use crate::error::{ProjectError, Result};
use crate::fsutil::atomic_write_unique;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Höchstzahl der Favoriten.
pub const MAX_FAVORITES: usize = 24;

/// Voreinstellung der Durchsichtigkeit der Panels in Prozent.
pub const DEFAULT_PANEL_TRANSPARENCY: u8 = 40;

/// Höchste Durchsichtigkeit der Panels in Prozent (mehr macht die Schrift unlesbar).
pub const MAX_PANEL_TRANSPARENCY: u8 = 80;

/// Wert von `theme` für das helle Design.
pub const THEME_LIGHT: &str = "hell";

/// Wert von `theme` für das dunkle Design (ohne Wahl gilt es ebenfalls).
pub const THEME_DARK: &str = "dunkel";

/// Begrenzt die Durchsichtigkeit auf 0 bis [`MAX_PANEL_TRANSPARENCY`].
pub fn clamp_panel_transparency(percent: u8) -> u8 {
    percent.min(MAX_PANEL_TRANSPARENCY)
}

/// Kein `deny_unknown_fields`: ältere Programmstände lesen eine neuere Datei (mit Feldern, die
/// sie nicht kennen) weiter, und neue Felder haben `#[serde(default)]`, damit ältere Dateien
/// ohne sie samt Wurzel geladen werden.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub root: Option<PathBuf>,
    /// Lieblingsordner der Dateiauswahl, in der Reihenfolge des Hinzufügens. Nachsichtig
    /// gelesen: ein kaputtes Feld kostet nie die Wurzel (siehe [`lenient_favorites`]).
    #[serde(default, deserialize_with = "lenient_favorites")]
    pub favorites: Vec<PathBuf>,
    /// Durchsichtigkeit der Panels in Prozent (Einstellungen → Darstellung). Fehlt das Feld
    /// (ältere Datei), gilt [`DEFAULT_PANEL_TRANSPARENCY`]; gelesen wird nachsichtig und auf 0
    /// bis [`MAX_PANEL_TRANSPARENCY`] begrenzt (siehe [`lenient_transparency`]).
    #[serde(
        default = "default_panel_transparency",
        deserialize_with = "lenient_transparency"
    )]
    pub panel_transparency: u8,
    /// Abweichungen der Tastenbelegung von der Voreinstellung: Id der Aktion → Belegungen als
    /// Text (eine leere Liste heißt „ohne Belegung“). Geprüft wird erst beim Aufbau der
    /// Belegung im Programm; hier nur nachsichtig gelesen (siehe [`lenient_keys`]). Ohne
    /// Abweichungen wird der Abschnitt nicht geschrieben.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_keys"
    )]
    pub keys: BTreeMap<String, Vec<String>>,
    /// Update-Kanal als Kennung (`"dev"`, `"beta"`, `"stable"`; Einstellungen → Updates).
    /// Unbekannte, leere oder kaputte Werte gelten als [`DEFAULT_UPDATE_CHANNEL`]; die
    /// Voreinstellung wird nicht geschrieben.
    #[serde(
        default = "default_update_channel",
        skip_serializing_if = "is_default_update_channel",
        deserialize_with = "lenient_update_channel"
    )]
    pub update_channel: String,
    /// Beim Start nach Updates suchen (Voreinstellung an; nur „aus“ wird geschrieben). Kein
    /// Wahrheitswert → Voreinstellung.
    #[serde(
        default = "default_true",
        skip_serializing_if = "is_true",
        deserialize_with = "lenient_bool_true"
    )]
    pub update_check: bool,
    /// Zeitpunkt der letzten Prüfung in Sekunden seit 1970 (UTC). Keine ganze Zahl ab 0 →
    /// keiner.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_seconds"
    )]
    pub last_update_check: Option<u64>,
    /// Zeitpunkt der letzten Prüfung der Plug-ins mit Repo-Link auf Updates in Sekunden seit
    /// 1970 (UTC). Keine ganze Zahl ab 0 → keiner.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_seconds"
    )]
    pub last_plugin_check: Option<u64>,
    /// Übersprungene Version als Text („Diese Version überspringen“); geprüft wird erst im
    /// Programm. Kein oder ein leerer Text → keine.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_text"
    )]
    pub skipped_version: Option<String>,
    /// Begonnenes Update (von Version, auf Version), damit nach dem Neustart der Hinweis
    /// „Aktualisiert auf …“ kommt. Fehlt ein Teil oder ist er kein Text → keines.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_pending_update"
    )]
    pub update_pending: Option<PendingUpdate>,
    /// Programmfenster beim letzten sauberen Schließen (Größe, Lage, maximiert, Skalierung des
    /// Monitors), damit das Programm wieder so öffnet. Unbrauchbares → keines; ohne wird nichts
    /// geschrieben.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_main_window"
    )]
    pub main_window: Option<MainWindow>,
    /// Gewähltes Design (Ansicht → Helles/Dunkles Design): [`THEME_LIGHT`] oder [`THEME_DARK`].
    /// Keine Wahl, ein falscher Typ oder ein anderer Text → keine (es gilt das dunkle Design);
    /// ohne Wahl wird nichts geschrieben.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_theme"
    )]
    pub theme: Option<String>,
    /// Ausführliches Protokoll (Einstellungen → Updates): mehr Zeilen in der Protokolldatei, etwa
    /// jeder Befehl mit Dauer. Voreinstellung aus; nur „an“ wird geschrieben. Kein
    /// Wahrheitswert → aus.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "lenient_bool_false"
    )]
    pub verbose_log: bool,
    /// „Zoomrichtung umkehren“ (Einstellungen → Tastenkürzel): Rad nach vorn zoomt hinein statt
    /// heraus. Voreinstellung aus wie in Fusion; nur „an“ wird geschrieben. Kein Wahrheitswert →
    /// aus.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "lenient_bool_false"
    )]
    pub zoom_reversed: bool,
    /// Der einmalige Hinweis auf den Katalog der Zusatzmodule beim ersten Start wurde schon
    /// beantwortet. Voreinstellung aus; nur „an“ wird geschrieben. Kein Wahrheitswert → aus.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "lenient_bool_false"
    )]
    pub catalog_hint_shown: bool,
    /// Name für Zeichnungen (Einstellungen → Projekte): Vorgabe für „Erstellt“ in den
    /// Projektangaben neuer Zeichnungen. Ab Werk keiner; der Anmeldename des Rechners wird nie
    /// genommen. Kein oder ein leerer Text → keiner; ohne Namen wird nichts geschrieben.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_text"
    )]
    pub drawing_author: Option<String>,
    /// Gewählte Sprache als Id (BCP 47, etwa `de`, `en`, `pt-BR`; Einstellungen → Darstellung).
    /// Ohne Wahl gilt beim Start die Sprache von Windows. Kein oder ein leerer Text → keine
    /// Wahl; ob es die Sprache gibt, prüft erst das Programm. Ohne Wahl wird nichts geschrieben.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_language"
    )]
    pub language: Option<String>,
    /// Gewählte Maßeinheit der Anzeige als Id (`mm` oder `in`; Einstellungen → Darstellung).
    /// Kein oder ein leerer Text → keine Wahl (Millimeter); ob es die Einheit gibt, prüft erst
    /// das Programm. Ohne Wahl wird nichts geschrieben.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_language"
    )]
    pub length_unit: Option<String>,
    /// Skizzenraster anzeigen (Skizzenfeld; Voreinstellung an, nur „aus“ wird geschrieben). Kein
    /// Wahrheitswert → an.
    #[serde(
        default = "default_true",
        skip_serializing_if = "is_true",
        deserialize_with = "lenient_bool_true"
    )]
    pub sketch_grid: bool,
    /// Am Skizzenraster fangen (Skizzenfeld „Fang“; Voreinstellung an, nur „aus“ wird
    /// geschrieben). Kein Wahrheitswert → an.
    #[serde(
        default = "default_true",
        skip_serializing_if = "is_true",
        deserialize_with = "lenient_bool_true"
    )]
    pub sketch_snap: bool,
    /// Ebenenquadrate der Triade der 3D-Skizze anzeigen (Skizzen 10; Voreinstellung an, nur „aus“
    /// wird geschrieben). Kein Wahrheitswert → an.
    #[serde(
        default = "default_true",
        skip_serializing_if = "is_true",
        deserialize_with = "lenient_bool_true"
    )]
    pub show_triad_planes: bool,
    /// Drehgriffe der Triade anzeigen (wie `show_triad_planes`).
    #[serde(
        default = "default_true",
        skip_serializing_if = "is_true",
        deserialize_with = "lenient_bool_true"
    )]
    pub show_triad_handles: bool,
    /// Ausgeschaltete Einträge der „Objektsichtbarkeit“ (Navigationsleiste → Anzeigeeinstellungen,
    /// TP 7 E3) als feste Kennungen, etwa `"origin_planes"`. Vorgabe: alles an, dann wird nichts
    /// geschrieben. Nachsichtig gelesen: ein falscher Typ ergibt „leer“, Einträge ohne Text fallen
    /// weg; unbekannte Kennungen (aus neueren Programmständen) bleiben stehen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient_strings"
    )]
    pub hidden_objects: Vec<String>,
    /// Abgedockte Fenster (Dialoge und Felder als eigene Betriebssystemfenster): Schlüssel →
    /// letzte Lage und Größe in physischen Pixeln. Kaputte Einträge (kein Objekt, fehlende
    /// Zahlen, Breite oder Höhe nicht endlich oder höchstens 0) fallen einzeln weg, ein
    /// falscher Typ des ganzen Felds ergibt „leer“ (siehe [`lenient_detached`]). Ohne
    /// Einträge wird nichts geschrieben.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_detached"
    )]
    pub detached: BTreeMap<String, DetachedWindow>,
    /// Plug-ins: Kennung → an/aus und gespeicherte Rechte. Ein falscher Typ des ganzen Felds
    /// ergibt „leer“, kaputte Einträge fallen einzeln weg (siehe [`lenient_plugins`]). Ohne
    /// Einträge wird nichts geschrieben.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_plugins"
    )]
    pub plugins: BTreeMap<String, PluginConfig>,
    /// Gemerkte Einstellungen des Messen-Fensters. Fehlt der Abschnitt oder ist er unlesbar,
    /// gelten die Vorgaben; kaputte Einzelwerte fallen einzeln auf ihre Vorgabe zurück.
    #[serde(default, skip_serializing_if = "MeasureConfig::is_default")]
    pub measure: MeasureConfig,
    /// Eigene Materialien, Standardmaterial neuer Dokumente und Genauigkeit der Eigenschaften
    /// (Material 10b). Nachsichtig gelesen wie `measure`. Fehlt der Abschnitt in einer
    /// vorhandenen Datei, gilt die Genauigkeit „Hoch“ (`legacy`); eine neue Konfiguration
    /// beginnt mit „Niedrig“; der Abschnitt wird deshalb immer geschrieben.
    #[serde(default = "MaterialConfig::legacy")]
    pub materials: MaterialConfig,
    /// Entwicklermodus der Plug-ins (Plug-ins Etappe 7): Schalter, „Bei Änderung neu laden“ und
    /// die gemerkten Dev-Ordner. Nachsichtig gelesen wie `measure`; im Grundzustand nicht
    /// geschrieben.
    #[serde(default, skip_serializing_if = "PluginDevConfig::is_default")]
    pub plugin_dev: PluginDevConfig,
    /// Angeheftete Befehle der Befehlsbox (S) im Modell (TP 8 E3, Spec §6): feste Namen der
    /// Aktionen (wie in `keys`) bzw. volle Kennungen der Plug-in-Befehle, in der Reihenfolge der
    /// Symbolreihe. `None`: die Vorgabe; nur geschrieben, wenn die Liste von ihr abweicht.
    /// Unbekannte Namen (Plug-in entfernt) bleiben stehen. Nachsichtig gelesen: kein Feld oder
    /// unlesbar → Vorgabe.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_names"
    )]
    pub verknuepfungen_modell: Option<Vec<String>>,
    /// Wie `verknuepfungen_modell`, für die Befehlsbox in der Skizze.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_names"
    )]
    pub verknuepfungen_skizze: Option<Vec<String>>,
    /// Felder oberster Ebene, die dieser Programmstand nicht kennt (aus einer neueren Version):
    /// Sie werden unverändert zurückgeschrieben (E4-001), am Ende der Datei. Ohne solche Felder
    /// bleibt die Datei bytegleich. Grenze: nur oberste Ebene (unbekannte Felder in Einträgen wie
    /// `plugins[id]` gehen weiter verloren), und ältere Programmstände ohne dieses Feld verlieren
    /// sie weiterhin.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Ein eigenes Material der Bibliothek (Gruppe „Eigene“): Kennung `user-…`, Name, Dichte in
/// kg/m³.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CustomMaterial {
    pub id: String,
    pub name: String,
    /// Dichte in kg/m³.
    pub density: f64,
    /// Farbe als `#rrggbb`; fehlt sie in der Datei, gilt Grau `#9aa3ad`.
    #[serde(serialize_with = "serialize_color")]
    pub color: [u8; 3],
    /// Glanzstufe (`matt|seidig|glaenzend`); fehlt sie, gilt seidig.
    #[serde(serialize_with = "serialize_gloss")]
    pub gloss: planora_material::Gloss,
}

fn serialize_color<S: serde::Serializer>(
    c: &[u8; 3],
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_str(&planora_material::format_color(*c))
}

fn serialize_gloss<S: serde::Serializer>(
    g: &planora_material::Gloss,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_str(g.id())
}

impl CustomMaterial {
    /// Als Material der Gruppe „Eigene“ (ohne Quelle).
    pub fn material(&self) -> planora_material::Material {
        planora_material::Material {
            id: self.id.clone(),
            name: self.name.clone(),
            group: planora_material::MaterialGroup::Custom,
            density: self.density,
            source: None,
            color: self.color,
            gloss: self.gloss,
        }
    }

    /// Ein gültiger Eintrag: Kennung `user-…`, Name nicht leer, Dichte endlich, größer null und
    /// höchstens [`MAX_CUSTOM_DENSITY`], Texte höchstens [`MAX_CUSTOM_TEXT_CHARS`] Zeichen.
    pub fn is_valid(&self) -> bool {
        let text_ok = |t: &str| t.chars().count() <= MAX_CUSTOM_TEXT_CHARS;
        self.id.starts_with("user-")
            && self.id.len() > "user-".len()
            && text_ok(&self.id)
            && !self.name.trim().is_empty()
            && text_ok(&self.name)
            && self.density.is_finite()
            && self.density > 0.0
            && self.density <= MAX_CUSTOM_DENSITY
    }
}

/// Höchstzahl der eigenen Materialien.
pub const MAX_CUSTOM_MATERIALS: usize = 1_000;
/// Längste Kennung und längster Name eines eigenen Materials (wie im Dokument).
pub const MAX_CUSTOM_TEXT_CHARS: usize = 200;
/// Größte Dichte eines eigenen Materials in kg/m³ (wie im Dokument).
pub const MAX_CUSTOM_DENSITY: f64 = 1.0e6;

/// Abschnitt `materials`: eigene Materialien, Standardmaterial neuer Dokumente (Kennung, ab Werk
/// keines: „Kein Material“; ein altes `steel` bleibt gültig) und Genauigkeit der Eigenschaften
/// (`low`, `medium`, `high`, `very_high`). Neue Einstellungen beginnen mit `low` (wie Fusion);
/// eine vorhandene Datei ohne gültige Angabe liest sich als `high` (`legacy`), damit sich
/// bestehende Einstellungen beim Laden nicht still ändern.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MaterialConfig {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom: Vec<CustomMaterial>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    pub accuracy: String,
    /// Beim Laden umbenannte eigene Materialien `(alter Name, neuer Name)`: Ein Name, der in der
    /// Datei schon vorkam (Groß/klein egal, etwa nach Handbearbeitung), bekommt „ (2)“, „ (3)“ …
    /// Wird nicht geschrieben; die App meldet es einmal beim Start.
    #[serde(skip)]
    pub renamed: Vec<(String, String)>,
}

impl Default for MaterialConfig {
    fn default() -> Self {
        MaterialConfig {
            custom: Vec::new(),
            default: None,
            accuracy: "low".to_string(),
            renamed: Vec::new(),
        }
    }
}

const ACCURACY_IDS: [(&str, planora_material::Accuracy); 4] = [
    ("low", planora_material::Accuracy::Low),
    ("medium", planora_material::Accuracy::Medium),
    ("high", planora_material::Accuracy::High),
    ("very_high", planora_material::Accuracy::VeryHigh),
];

impl MaterialConfig {
    /// Der Stand einer vorhandenen Datei ohne Angabe: wie `default`, aber mit Genauigkeit
    /// „Hoch“ (so rechneten alle Fassungen vor der Umstellung der Vorgabe).
    pub fn legacy() -> Self {
        MaterialConfig {
            accuracy: "high".to_string(),
            ..MaterialConfig::default()
        }
    }

    /// Die eigenen Materialien als Materialien der Gruppe „Eigene“.
    pub fn custom_materials(&self) -> Vec<planora_material::Material> {
        self.custom.iter().map(CustomMaterial::material).collect()
    }

    /// Das eigene Material mit der Kennung `id`.
    pub fn custom_material(&self, id: &str) -> Option<planora_material::Material> {
        self.custom
            .iter()
            .find(|m| m.id == id)
            .map(CustomMaterial::material)
    }

    /// Das Standardmaterial neuer Dokumente: Bibliothek oder eigenes; `None` bei „Kein
    /// Material“ und bei einer unbekannten Kennung (etwa einem gelöschten eigenen Material).
    pub fn default_material(&self) -> Option<planora_material::Material> {
        let id = self.default.as_deref()?;
        planora_material::builtin(id)
            .cloned()
            .or_else(|| self.custom_material(id))
    }

    /// Genauigkeit der Eigenschaften (unbekannt: Hoch).
    pub fn accuracy(&self) -> planora_material::Accuracy {
        ACCURACY_IDS
            .iter()
            .find(|(id, _)| *id == self.accuracy)
            .map_or(planora_material::Accuracy::High, |(_, a)| *a)
    }

    /// Setzt die Genauigkeit (als Kennung).
    pub fn set_accuracy(&mut self, a: planora_material::Accuracy) {
        if let Some((id, _)) = ACCURACY_IDS.iter().find(|(_, x)| *x == a) {
            self.accuracy = (*id).to_string();
        }
    }
}

/// Ein freier Name für `name`, wenn ihn eines von `taken` schon trägt (Groß/klein egal, wie im
/// Fenster „Material bearbeiten“): `name (2)`, `name (3)` …, nötigenfalls gekürzt, damit er
/// höchstens [`MAX_CUSTOM_TEXT_CHARS`] Zeichen hat. `None`, wenn `name` noch frei ist.
fn unique_name(name: &str, taken: &[CustomMaterial]) -> Option<String> {
    let used = |n: &str| {
        let n = n.to_lowercase();
        taken.iter().any(|c| c.name.to_lowercase() == n)
    };
    if !used(name) {
        return None;
    }
    (2..=MAX_CUSTOM_MATERIALS + 1).find_map(|k| {
        let suffix = format!(" ({k})");
        let room = MAX_CUSTOM_TEXT_CHARS.saturating_sub(suffix.chars().count());
        let base: String = name.chars().take(room).collect();
        let candidate = format!("{}{suffix}", base.trim_end());
        (!used(&candidate)).then_some(candidate)
    })
}

/// Liest jedes Feld einzeln und nachsichtig: ungültige eigene Materialien (falsche Kennung,
/// leerer Name, Dichte nicht > 0, doppelte Kennung) fallen einzeln weg, ein doppelter Name bekommt
/// einen Zusatz ([`MaterialConfig::renamed`]), ein falsches Standardmaterial oder eine unbekannte
/// Genauigkeit geben die Vorgabe; ein Abschnitt, der kein Objekt ist, gibt alle Vorgaben.
impl<'de> Deserialize<'de> for MaterialConfig {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        let mut out = MaterialConfig::legacy();
        let Some(obj) = value.as_object() else {
            return Ok(out);
        };
        if let Some(list) = obj.get("custom").and_then(serde_json::Value::as_array) {
            for v in list {
                let text = |k: &str| v.get(k).and_then(serde_json::Value::as_str);
                let (Some(id), Some(name), Some(density)) = (
                    text("id"),
                    text("name"),
                    v.get("density").and_then(serde_json::Value::as_f64),
                ) else {
                    continue;
                };
                let m = CustomMaterial {
                    id: id.to_string(),
                    name: name.trim().to_string(),
                    density,
                    color: text("color")
                        .and_then(planora_material::parse_color)
                        .unwrap_or(planora_material::DEFAULT_COLOR),
                    gloss: text("gloss")
                        .and_then(planora_material::Gloss::from_id)
                        .unwrap_or(planora_material::DEFAULT_GLOSS),
                };
                if m.is_valid()
                    && out.custom.len() < MAX_CUSTOM_MATERIALS
                    && !out.custom.iter().any(|c| c.id == m.id)
                {
                    let mut m = m;
                    if let Some(name) = unique_name(&m.name, &out.custom) {
                        eprintln!(
                            "materials: duplicate name {:?} of {} renamed to {:?}",
                            m.name, m.id, name
                        );
                        out.renamed
                            .push((std::mem::replace(&mut m.name, name.clone()), name));
                    }
                    out.custom.push(m);
                }
            }
        }
        if let Some(id) = obj
            .get("default")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= MAX_CUSTOM_TEXT_CHARS)
        {
            out.default = Some(id.to_string());
        }
        if let Some(a) = obj
            .get("accuracy")
            .and_then(serde_json::Value::as_str)
            .filter(|a| ACCURACY_IDS.iter().any(|(id, _)| id == a))
        {
            out.accuracy = a.to_string();
        }
        Ok(out)
    }
}

/// Höchste Genauigkeit (Nachkommastellen) im Messen-Fenster.
pub const MAX_MEASURE_PRECISION: u8 = 8;

/// Kennungen der zweiten Einheit im Messen-Fenster (`measure.secondary`), in Listenreihenfolge.
pub const MEASURE_UNIT_IDS: [&str; 5] = ["mm", "cm", "m", "in", "ft"];

/// Einstellungen des Messen-Fensters (Prüfen → Messen).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MeasureConfig {
    /// Nachkommastellen, 0 bis [`MAX_MEASURE_PRECISION`]; Vorgabe 3.
    pub precision: u8,
    /// Zweite Einheit, eine der [`MEASURE_UNIT_IDS`]; `None` = keine.
    pub secondary: Option<String>,
    /// Fangen beim Wählen (Vorgabe an).
    pub snap: bool,
    /// Koordinatenachsen: `"none"` oder `"global"`.
    pub xyz: String,
}

impl Default for MeasureConfig {
    fn default() -> Self {
        MeasureConfig {
            precision: 3,
            secondary: None,
            snap: true,
            xyz: "none".to_string(),
        }
    }
}

impl MeasureConfig {
    fn is_default(&self) -> bool {
        *self == MeasureConfig::default()
    }
}

/// Liest jedes Feld einzeln und nachsichtig: ein falscher Typ oder Wert gibt die Vorgabe, eine
/// unbekannte zweite Einheit gibt `None`; ein Abschnitt, der kein Objekt ist, gibt alle Vorgaben.
impl<'de> Deserialize<'de> for MeasureConfig {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        let mut out = MeasureConfig::default();
        let Some(obj) = value.as_object() else {
            return Ok(out);
        };
        if let Some(n) = obj.get("precision").and_then(serde_json::Value::as_u64) {
            out.precision = n.min(u64::from(MAX_MEASURE_PRECISION)) as u8;
        }
        out.secondary = obj
            .get("secondary")
            .and_then(serde_json::Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| MEASURE_UNIT_IDS.contains(&s.as_str()));
        if let Some(b) = obj.get("snap").and_then(serde_json::Value::as_bool) {
            out.snap = b;
        }
        if obj.get("xyz").and_then(serde_json::Value::as_str) == Some("global") {
            out.xyz = "global".to_string();
        }
        Ok(out)
    }
}

/// Entwicklermodus der Plug-ins (wie „Skripts und Add-Ins“ in Fusion): `enabled` schaltet ihn ein
/// (Vorgabe aus), `auto_reload` ist „Bei Änderung neu laden“ für alle Dev-Plug-ins (Vorgabe an),
/// `folders` sind die mit „Aus Ordner laden…“ gewählten Ordner (aufgelöst, Vorgabe leer).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PluginDevConfig {
    pub enabled: bool,
    pub auto_reload: bool,
    #[serde(serialize_with = "utf8_folders")]
    pub folders: Vec<PathBuf>,
}

/// Schreibt die Dev-Ordner als Texte. Ein Pfad, der kein gültiges UTF-8 ist (unter Ubuntu
/// möglich), lässt sich in JSON nicht verlustfrei schreiben: Er fällt mit einem Eintrag im
/// Protokoll weg, statt das Speichern der ganzen Einstellungen scheitern zu lassen.
fn utf8_folders<S: serde::Serializer>(
    folders: &[PathBuf],
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = s.serialize_seq(None)?;
    for f in folders {
        match f.to_str() {
            Some(text) => seq.serialize_element(text)?,
            None => eprintln!(
                "plugin_dev: folder is not valid UTF-8 and is not saved: {}",
                f.display()
            ),
        }
    }
    seq.end()
}

impl Default for PluginDevConfig {
    fn default() -> Self {
        PluginDevConfig {
            enabled: false,
            auto_reload: true,
            folders: Vec::new(),
        }
    }
}

impl PluginDevConfig {
    fn is_default(&self) -> bool {
        *self == PluginDevConfig::default()
    }
}

/// Liest jedes Feld einzeln und nachsichtig: ein falscher Typ gibt die Vorgabe, ein Ordner, der
/// kein Text oder leer ist, fällt einzeln weg, doppelte Ordner zählen einmal; ein Abschnitt, der
/// kein Objekt ist, gibt alle Vorgaben.
impl<'de> Deserialize<'de> for PluginDevConfig {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        let mut out = PluginDevConfig::default();
        let Some(obj) = value.as_object() else {
            return Ok(out);
        };
        if let Some(b) = obj.get("enabled").and_then(serde_json::Value::as_bool) {
            out.enabled = b;
        }
        if let Some(b) = obj.get("auto_reload").and_then(serde_json::Value::as_bool) {
            out.auto_reload = b;
        }
        if let Some(list) = obj.get("folders").and_then(serde_json::Value::as_array) {
            for f in list.iter().filter_map(serde_json::Value::as_str) {
                let f = PathBuf::from(f);
                if !f.as_os_str().is_empty() && !out.folders.contains(&f) {
                    out.folders.push(f);
                }
            }
        }
        Ok(out)
    }
}

/// Der gespeicherte Zustand eines Plug-ins: eingeschaltet oder nicht und die dauerhaft
/// beantworteten Rechte (Kennung des Rechts → `"allowed"` oder `"denied"`), dazu Autor und
/// Rechner (`net-hosts`) und Herkunft des Manifests, für das sie galten (beim Start gelten die
/// Rechte nur für dasselbe Plug-in derselben Herkunft; ohne Autor oder Herkunft werden sie neu
/// gefragt). „Nur dieses Mal“ wird nie gespeichert.
/// Leere Felder werden nicht geschrieben.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rights: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_hosts: Vec<String>,
    /// Herkunft des Plug-ins beim Speichern: `"bundled"`, `"file"` oder der Repo-Link (Rechte
    /// gelten nur für dieselbe Herkunft; ohne werden sie neu gefragt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Der für `fs-folder` freigegebene Ordner (absolut, vom Nutzer in der Nachfrage gewählt);
    /// ohne Ordner gilt ein „erlaubt“ für `fs-folder` nicht.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// Im Ordner darf das Plug-in auch schreiben (Haken „auch schreiben“).
    #[serde(default, skip_serializing_if = "is_false")]
    pub folder_write: bool,
    /// Die Einstellungen des Plug-ins (Plug-ins Etappe 4): Feld-Kennung seines
    /// Einstellungsdialogs → Wert als Text (Zahlen in mm bzw. Grad). Auch Kennungen, die der
    /// Dialog nicht mehr hat, bleiben stehen. Leer nicht geschrieben.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, String>,
}

impl Default for PluginConfig {
    fn default() -> Self {
        PluginConfig {
            enabled: true,
            rights: BTreeMap::new(),
            author: None,
            net_hosts: Vec::new(),
            source: None,
            folder: None,
            folder_write: false,
            settings: BTreeMap::new(),
        }
    }
}

/// Lage und Größe eines abgedockten Fensters in physischen Pixeln. `x` und `y` dürfen negativ
/// sein (Monitor links vom oder über dem Hauptmonitor).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetachedWindow {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Voreinstellung des Update-Kanals (Kennung).
pub const DEFAULT_UPDATE_CHANNEL: &str = "dev";

/// Kennungen der Update-Kanäle, die die Konfiguration kennt (gleich `planora_update::Channel::id`
/// in der Reihenfolge von `Channel::ALL`; ein Test im Programm hält beide gleich).
pub const UPDATE_CHANNEL_IDS: [&str; 3] = ["dev", "beta", "stable"];

/// Begonnenes Update: Versionen als Text, geprüft wird erst im Programm. Dazu das Fenster der
/// alten Version, damit die neue in derselben Größe und Lage öffnet (fehlt es, die Vorgabe).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PendingUpdate {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowState>,
}

/// Größte Breite und Höhe eines gemerkten Fensters in Punkten.
pub const MAX_WINDOW_SIZE: f32 = 16384.0;

/// Größter Betrag der gemerkten Lage in Punkten; weiter draußen (etwa -32000/-32000, die Lage,
/// die Windows für ein minimiertes Fenster meldet) gilt sie als unbrauchbar.
pub const MAX_WINDOW_POS: f32 = 10000.0;

/// Größe, Lage und Zustand eines Programmfensters in Punkten: `x`, `y` die linke obere Ecke
/// des Fensters samt Rahmen (fehlen sie, setzt das System das Fenster), `width`, `height` die
/// Innenfläche.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

impl WindowState {
    /// Wie [`WindowState::sanitized`], aber die Lage bleibt auch links oder oberhalb des
    /// Hauptmonitors (negativ), solange sie endlich ist und ihr Betrag höchstens
    /// [`MAX_WINDOW_POS`] beträgt; ob sie auf einem Monitor liegt, prüft der Start.
    pub fn sanitized_any_monitor(self) -> Option<WindowState> {
        let (x, y) = (self.x, self.y);
        let mut w = WindowState {
            x: None,
            y: None,
            ..self
        }
        .sanitized()?;
        let ok = |p: Option<f32>| p.filter(|p| p.is_finite() && p.abs() <= MAX_WINDOW_POS);
        if let (Some(x), Some(y)) = (ok(x), ok(y)) {
            w.x = Some(x);
            w.y = Some(y);
        }
        Some(w)
    }

    /// Nur Plausibles: ohne endliche Größe über 0 keines; die Größe höchstens
    /// [`MAX_WINDOW_SIZE`]. Die Lage bleibt nur, wenn sie endlich ist, ihr Betrag höchstens
    /// [`MAX_WINDOW_POS`] beträgt und das Fenster wenigstens zum Teil im Bereich 0 bis
    /// [`MAX_WINDOW_SIZE`] liegt; sonst fehlt sie (dann setzt das System das Fenster), damit
    /// das Fenster nie unsichtbar öffnet.
    pub fn sanitized(self) -> Option<WindowState> {
        let size_ok = |n: f32| n.is_finite() && n > 0.0;
        if !size_ok(self.width) || !size_ok(self.height) {
            return None;
        }
        let width = self.width.min(MAX_WINDOW_SIZE);
        let height = self.height.min(MAX_WINDOW_SIZE);
        let pos_ok = |p: Option<f32>, len: f32| {
            p.is_some_and(|p| {
                p.is_finite() && p.abs() <= MAX_WINDOW_POS && p + len > 0.0 && p < MAX_WINDOW_SIZE
            })
        };
        let keep = pos_ok(self.x, width) && pos_ok(self.y, height);
        Some(WindowState {
            x: self.x.filter(|_| keep),
            y: self.y.filter(|_| keep),
            width,
            height,
            maximized: self.maximized,
        })
    }
}

/// Gemerktes Programmfenster: [`WindowState`] (bei maximiertem Fenster Größe und Lage im
/// normalen Zustand) und die Skalierung des Monitors (physische Pixel je Punkt), auf dem es lag.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MainWindow {
    #[serde(flatten)]
    pub window: WindowState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
}

/// Liest `main_window` aus jedem JSON-Wert ([`WindowState::sanitized_any_monitor`]); eine
/// Skalierung zählt nur,
/// wenn sie endlich und größer als 0 ist.
fn lenient_main_window<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<MainWindow>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let num = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .map(|n| n as f32)
    };
    let window = match (num("width"), num("height")) {
        (Some(width), Some(height)) => WindowState {
            x: num("x"),
            y: num("y"),
            width,
            height,
            maximized: value
                .get("maximized")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        }
        .sanitized_any_monitor(),
        _ => None,
    };
    Ok(window.map(|window| MainWindow {
        window,
        scale: value
            .get("scale")
            .and_then(serde_json::Value::as_f64)
            .map(|n| n as f32)
            .filter(|s| s.is_finite() && *s > 0.0),
    }))
}

/// Liest ein Fenster aus einem JSON-Wert und prüft es ([`WindowState::sanitized`]): ohne
/// brauchbare Größe keines. Fehlt `maximized` oder ist es kein Wahrheitswert, gilt „nicht
/// maximiert“.
fn lenient_window(value: Option<&serde_json::Value>) -> Option<WindowState> {
    let value = value?;
    let num = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .map(|n| n as f32)
    };
    WindowState {
        x: num("x"),
        y: num("y"),
        width: num("width")?,
        height: num("height")?,
        maximized: value
            .get("maximized")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    }
    .sanitized()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            root: None,
            favorites: Vec::new(),
            panel_transparency: DEFAULT_PANEL_TRANSPARENCY,
            keys: BTreeMap::new(),
            update_channel: DEFAULT_UPDATE_CHANNEL.to_string(),
            update_check: true,
            last_update_check: None,
            last_plugin_check: None,
            skipped_version: None,
            update_pending: None,
            main_window: None,
            theme: None,
            verbose_log: false,
            zoom_reversed: false,
            catalog_hint_shown: false,
            drawing_author: None,
            language: None,
            length_unit: None,
            sketch_grid: true,
            sketch_snap: true,
            show_triad_planes: true,
            show_triad_handles: true,
            hidden_objects: Vec::new(),
            detached: BTreeMap::new(),
            plugins: BTreeMap::new(),
            measure: MeasureConfig::default(),
            materials: MaterialConfig::default(),
            plugin_dev: PluginDevConfig::default(),
            verknuepfungen_modell: None,
            verknuepfungen_skizze: None,
            extra: serde_json::Map::new(),
        }
    }
}

fn default_update_channel() -> String {
    DEFAULT_UPDATE_CHANNEL.to_string()
}

fn is_default_update_channel(id: &str) -> bool {
    id == DEFAULT_UPDATE_CHANNEL
}

fn default_true() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Liest einen Schalter mit Voreinstellung „aus“ aus jedem JSON-Wert: kein Wahrheitswert → aus.
fn lenient_bool_false<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_bool()
        .unwrap_or(false))
}

/// Liest `update_channel` aus jedem JSON-Wert: nur eine bekannte Kennung in genauer
/// Schreibweise gilt, alles andere ergibt [`DEFAULT_UPDATE_CHANNEL`].
fn lenient_update_channel<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<String, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let id = value
        .as_str()
        .filter(|id| UPDATE_CHANNEL_IDS.contains(id))
        .unwrap_or(DEFAULT_UPDATE_CHANNEL);
    Ok(id.to_string())
}

/// Liest einen Schalter mit Voreinstellung „an“ aus jedem JSON-Wert: kein Wahrheitswert → an.
fn lenient_bool_true<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_bool().unwrap_or(true))
}

/// Liest `theme` aus jedem JSON-Wert: nur "hell" oder "dunkel" in genauer Schreibweise gilt.
fn lenient_theme<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_str()
        .filter(|t| *t == THEME_LIGHT || *t == THEME_DARK)
        .map(String::from))
}

/// Liest `language` aus jedem JSON-Wert: ein Text ohne Leerraum am Rand, sonst keine Wahl.
fn lenient_language<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from))
}

/// Liest Sekunden aus jedem JSON-Wert: nur ganze Zahlen ab 0, sonst keine.
fn lenient_seconds<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<u64>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_u64())
}

/// Liest einen Text aus jedem JSON-Wert: kein oder ein leerer Text → keiner.
fn lenient_text<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_str().filter(|s| !s.is_empty()).map(String::from))
}

/// Liest `update_pending` aus jedem JSON-Wert: ein Objekt mit den Texten `from` und `to`,
/// sonst keines (weitere Felder werden übergangen); dazu nachsichtig das Fenster
/// ([`lenient_window`]).
fn lenient_pending_update<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<PendingUpdate>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let text = |key: &str| value.get(key).and_then(serde_json::Value::as_str);
    Ok(match (text("from"), text("to")) {
        (Some(from), Some(to)) => Some(PendingUpdate {
            from: from.to_string(),
            to: to.to_string(),
            window: lenient_window(value.get("window")),
        }),
        _ => None,
    })
}

/// Liest `keys` aus jedem JSON-Wert: Ist es kein Objekt, gilt es als leer. Einträge, die keine
/// Texte sind (eine Zahl in der Liste oder ein Wert statt einer Liste), bleiben als ihr
/// JSON-Text erhalten, damit die Tastenbelegung sie als ungültig melden kann, statt dass sie
/// still verschwinden.
fn lenient_keys<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, Vec<String>>, D::Error> {
    let text = |v: &serde_json::Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(id, v)| {
                    let list = v
                        .as_array()
                        .map_or_else(|| vec![v.to_string()], |a| a.iter().map(text).collect());
                    (id.clone(), list)
                })
                .collect()
        })
        .unwrap_or_default())
}

fn default_panel_transparency() -> u8 {
    DEFAULT_PANEL_TRANSPARENCY
}

/// Liest `panel_transparency` aus jedem JSON-Wert: Zahlen werden gerundet und auf 0 bis
/// [`MAX_PANEL_TRANSPARENCY`] begrenzt, alles andere ergibt die Voreinstellung (die Datei bleibt
/// lesbar).
fn lenient_transparency<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<u8, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_f64().map_or(DEFAULT_PANEL_TRANSPARENCY, |v| {
        v.round().clamp(0.0, f64::from(MAX_PANEL_TRANSPARENCY)) as u8
    }))
}

/// Vergleichsform eines Ordners: unter Windows ohne Groß- und Kleinschreibung und mit `\`;
/// abschließende Trennzeichen zählen nicht.
pub fn path_key(path: &Path) -> String {
    let mut s = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        s = s.replace('/', "\\").to_lowercase();
    }
    let t = s.trim_end_matches(['\\', '/']);
    if t.is_empty() { s } else { t.to_string() }
}

/// Favoriten ohne leere Einträge und Doppelte (nach [`path_key`]), höchstens
/// [`MAX_FAVORITES`], in der bisherigen Reihenfolge.
pub fn clean_favorites(list: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|p| !p.to_string_lossy().trim().is_empty())
        .filter(|p| seen.insert(path_key(p)))
        .take(MAX_FAVORITES)
        .collect()
}

/// Liest `favorites` aus jedem JSON-Wert: `null`, ein falscher Typ oder Einträge, die keine
/// Texte sind, werden übergangen statt die ganze Datei unlesbar zu machen.
fn lenient_favorites<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<PathBuf>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let list = value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(serde_json::Value::as_str)
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    Ok(clean_favorites(list))
}

/// Liest eine Liste von Texten nachsichtig: ein falscher Typ ergibt „leer“, Einträge ohne Text
/// fallen weg, doppelte und leere auch (die Reihenfolge der ersten bleibt).
fn lenient_strings<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let mut out: Vec<String> = Vec::new();
    for s in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
    {
        if !s.is_empty() && !out.iter().any(|o| o == s) {
            out.push(s.to_owned());
        }
    }
    Ok(out)
}

/// Liest `plugins` nachsichtig: ein falscher Typ ergibt „leer“, ein Eintrag, der kein Objekt ist,
/// wird übergangen. Die Felder werden getrennt gelesen, damit ein kaputter Wert nicht die anderen
/// kostet: ein `enabled`, das kein Wahrheitswert ist, gilt als eingeschaltet; Rechte mit einem
/// anderen Wert als `"allowed"`/`"denied"` fallen einzeln weg; ein `author`, der kein Text ist
/// (oder leer), gilt als unbekannt; aus `net_hosts` zählen nur die Texte; ein `folder`, der kein
/// absoluter Pfad ist, gilt als nicht gesetzt, ein `folder_write`, das kein Wahrheitswert ist,
/// als `false`; aus `settings` zählen nur Einträge mit Text als Wert.
/// Liest eine Liste von Namen (angeheftete Befehle) nachsichtig: keine Liste → `None` (Vorgabe),
/// Einträge, die keine Texte sind, entfallen.
fn lenient_names<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Vec<String>>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_array().map(|list| {
        list.iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    }))
}

fn lenient_plugins<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, PluginConfig>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let Some(map) = value.as_object() else {
        return Ok(BTreeMap::new());
    };
    Ok(map
        .iter()
        .filter_map(|(id, v)| {
            let entry = v.as_object()?;
            let enabled = entry
                .get("enabled")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
            let rights = entry
                .get("rights")
                .and_then(serde_json::Value::as_object)
                .map(|r| {
                    r.iter()
                        .filter_map(|(k, g)| {
                            let g = g.as_str()?;
                            (g == "allowed" || g == "denied").then(|| (k.clone(), g.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let author = entry
                .get("author")
                .and_then(serde_json::Value::as_str)
                .filter(|a| !a.is_empty())
                .map(String::from);
            let net_hosts = entry
                .get("net_hosts")
                .and_then(serde_json::Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            let source = entry
                .get("source")
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let folder = entry
                .get("folder")
                .and_then(serde_json::Value::as_str)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute());
            let folder_write = entry
                .get("folder_write")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let settings = entry
                .get("settings")
                .and_then(serde_json::Value::as_object)
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            Some((
                id.clone(),
                PluginConfig {
                    enabled,
                    rights,
                    author,
                    net_hosts,
                    source,
                    folder,
                    folder_write,
                    settings,
                },
            ))
        })
        .collect())
}

/// Liest `detached` nachsichtig: ein falscher Typ ergibt „leer“, einzelne Einträge ohne vier
/// endliche Zahlen oder mit Breite/Höhe ≤ 0 werden übergangen.
fn lenient_detached<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, DetachedWindow>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let Some(map) = value.as_object() else {
        return Ok(BTreeMap::new());
    };
    Ok(map
        .iter()
        .filter_map(|(k, v)| {
            let w: DetachedWindow = serde_json::from_value(v.clone()).ok()?;
            let ok = [w.x, w.y, w.width, w.height].iter().all(|n| n.is_finite())
                && w.width > 0.0
                && w.height > 0.0;
            ok.then(|| (k.clone(), w))
        })
        .collect())
}

impl Config {
    /// Ob das dunkle Design gilt (ohne Wahl: ja).
    pub fn dark(&self) -> bool {
        self.theme.as_deref() != Some(THEME_LIGHT)
    }

    /// `%APPDATA%\PlanoraCAD\config.json`, sonst `$XDG_CONFIG_HOME/planora-cad/config.json`,
    /// sonst `~/.config/planora-cad/config.json`.
    pub fn config_path() -> PathBuf {
        if let Some(a) = std::env::var_os("APPDATA") {
            return PathBuf::from(a).join("PlanoraCAD").join("config.json");
        }
        if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(x).join("planora-cad").join("config.json");
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join(".config").join("planora-cad").join("config.json")
    }

    /// Vorgabe der Wurzel: `Dokumente\PlanoraCAD` im Benutzerordner.
    pub fn default_root() -> PathBuf {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join("Documents").join("PlanoraCAD")
    }

    pub fn load() -> Config {
        Config::load_from(&Config::config_path())
    }

    /// Schreibt bei einer vorhandenen, lesbaren Datei ohne gültiges `materials.accuracy`
    /// einmal „high“ hinein (`Ok(true)`), damit die Vorgabe „Niedrig“ neuer Einstellungen
    /// eine bestehende Einstellung nicht ändert. Sonst, auch bei fehlender Datei, geschieht
    /// nichts (`Ok(false)`). Lese- und Schreibfehler sowie eine schreibgeschützte Datei sind
    /// ein Fehler; `load_from` liest die Datei dann trotzdem als „high“.
    pub fn pin_legacy_accuracy_at(path: &Path) -> Result<bool> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(ProjectError::io(path, &e)),
        };
        let mut value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| ProjectError::Invalid(e.to_string()))?;
        let pinned = value
            .pointer("/materials/accuracy")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|a| ACCURACY_IDS.iter().any(|(id, _)| *id == a));
        if pinned {
            return Ok(false);
        }
        let readonly = std::fs::metadata(path)
            .map_err(|e| ProjectError::io(path, &e))?
            .permissions()
            .readonly();
        if readonly {
            return Err(ProjectError::Invalid(format!(
                "{} is read-only",
                path.display()
            )));
        }
        // Die Datei liest sich ohne Angabe als „high“; ausdrücklich geschrieben wird es hier.
        // Nur dieser eine Wert ändert sich, nicht über `Config`: Sonst schriebe das Lesen schon
        // hier aufgelöste doppelte Materialnamen zurück, und der Start meldete sie nicht mehr.
        let root = value.as_object_mut().ok_or_else(|| {
            ProjectError::Invalid(format!("{} is no JSON object", path.display()))
        })?;
        let materials = root
            .entry("materials")
            .or_insert_with(|| serde_json::Value::Object(Default::default()));
        if !materials.is_object() {
            // Ein Abschnitt, der kein Objekt ist, liest sich ohnehin ganz als Vorgabe.
            *materials = serde_json::Value::Object(Default::default());
        }
        if let Some(m) = materials.as_object_mut() {
            m.insert("accuracy".to_string(), serde_json::Value::from("high"));
        }
        let text = serde_json::to_string_pretty(&value)
            .map_err(|e| ProjectError::Invalid(e.to_string()))?;
        atomic_write_unique(path, text.as_bytes())?;
        Ok(true)
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&Config::config_path())
    }

    /// Eine fehlende Datei ergibt die Vorgabe (kein Fehler). Eine vorhandene, aber unlesbare
    /// Datei (Lesefehler oder kaputter Inhalt) ebenso, nur mit der Genauigkeit „Hoch“
    /// ([`MaterialConfig::legacy`]) wie jede vorhandene Datei ohne gültige Angabe: Sie stammt
    /// meist aus einer Fassung vor der Vorgabe „Niedrig“.
    pub fn load_from(path: &Path) -> Config {
        match std::fs::read_to_string(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
            Ok(t) => serde_json::from_str(&t).unwrap_or_else(|_| Config::legacy_default()),
            Err(_) => Config::legacy_default(),
        }
    }

    /// Vorgabe für eine vorhandene, aber unlesbare Datei: wie `default`, Genauigkeit „Hoch“.
    fn legacy_default() -> Config {
        Config {
            materials: MaterialConfig::legacy(),
            ..Config::default()
        }
    }

    /// Liest die Datei frisch: fehlt sie, die Vorgabe; lässt sie sich nicht lesen (anderer
    /// Lesefehler oder kaputter Inhalt), ein Fehler.
    pub fn read_from(path: &Path) -> Result<Config> {
        match std::fs::read_to_string(path) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| ProjectError::Invalid(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(ProjectError::io(path, &e)),
        }
    }

    /// Darf `path` überschrieben werden, ohne etwas zu verlieren? Ja, wenn es die Datei nicht
    /// gibt oder sie sich lesen lässt (eine unlesbare Datei könnte noch die Wurzel enthalten).
    pub fn safe_to_overwrite(path: &Path) -> bool {
        Config::read_from(path).is_ok()
    }

    /// Lesen, ändern, schreiben: lädt den Stand auf der Platte (nicht den im Speicher, den
    /// eine andere Instanz inzwischen überholt haben kann), ändert ihn mit `change` und
    /// schreibt ihn. Eine unlesbare Datei bleibt unangetastet (Fehler). Liefert den
    /// geschriebenen Stand.
    pub fn update_at(path: &Path, change: impl FnOnce(&mut Config)) -> Result<Config> {
        let mut c = Config::read_from(path)?;
        change(&mut c);
        c.save_to(path)?;
        Ok(c)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| ProjectError::io(dir, &e))?;
        }
        let text =
            serde_json::to_string_pretty(self).map_err(|e| ProjectError::Invalid(e.to_string()))?;
        atomic_write_unique(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_settings_not_written() {
        let json = serde_json::to_string(&PluginConfig::default()).unwrap();
        assert!(!json.contains("settings"), "{json}");
    }

    #[test]
    fn settings_roundtrip_in_config() {
        let mut c = Config::default();
        c.plugins.insert(
            "a.b".to_string(),
            PluginConfig {
                settings: BTreeMap::from([("gitter".to_string(), "5".to_string())]),
                ..Default::default()
            },
        );
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
        assert_eq!(back.plugins["a.b"].settings["gitter"], "5");
    }

    #[test]
    fn settings_read_leniently() {
        // Ein Wert, der kein Text ist, fällt einzeln weg; der Rest des Eintrags bleibt.
        let json =
            r#"{"root":null,"plugins":{"a.b":{"enabled":false,"settings":{"x":"1","y":2}}}}"#;
        let c: Config = serde_json::from_str(json).unwrap();
        let p = &c.plugins["a.b"];
        assert!(!p.enabled);
        assert_eq!(
            p.settings,
            BTreeMap::from([("x".to_string(), "1".to_string())])
        );
    }
}
