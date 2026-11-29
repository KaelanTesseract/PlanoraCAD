//! Typen und eingebaute Bibliothek.

use std::sync::OnceLock;

use crate::appearance::{Gloss, parse_color};

/// Kennung des Standardmaterials (Stahl).
pub const DEFAULT_MATERIAL: &str = "steel";

/// Die Liste der eingebauten Materialien, eingebettet in das Programm.
const DATA: &str = include_str!("../data/materials.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaterialGroup {
    Metals,
    Plastics,
    Wood,
    Other,
    /// Vom Benutzer angelegt (nie in der eingebauten Bibliothek).
    Custom,
}

impl MaterialGroup {
    /// Kennung, auch Teil des Sprachschlüssels `material-group-<kennung>`.
    pub fn id(self) -> &'static str {
        match self {
            MaterialGroup::Metals => "metals",
            MaterialGroup::Plastics => "plastics",
            MaterialGroup::Wood => "wood",
            MaterialGroup::Other => "other",
            MaterialGroup::Custom => "custom",
        }
    }

    /// Gruppenname in der aktuellen Sprache.
    pub fn display_name(self) -> String {
        planora_i18n::t(&format!("material-group-{}", self.id()))
    }

    fn from_id(id: &str) -> Option<Self> {
        [
            MaterialGroup::Metals,
            MaterialGroup::Plastics,
            MaterialGroup::Wood,
            MaterialGroup::Other,
        ]
        .into_iter()
        .find(|g| g.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub id: String,
    /// Leer bei Bibliotheksmaterialien: der Name kommt dann über `tr!`.
    pub name: String,
    pub group: MaterialGroup,
    /// Dichte in kg/m³.
    pub density: f64,
    /// Kurze öffentliche Quelle der Dichte (nur Bibliothek).
    pub source: Option<String>,
    /// Farbe (sRGB) für die Darstellung.
    pub color: [u8; 3],
    /// Glanzstufe für die Darstellung.
    pub gloss: Gloss,
}

impl Material {
    /// Name in der aktuellen Sprache; eigene Materialien zeigen ihren gespeicherten Namen.
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            planora_i18n::t(&format!("material-{}", self.id))
        } else {
            self.name.clone()
        }
    }

    /// Dichte in g/cm³ (kg/m³ geteilt durch 1000).
    pub fn density_g_cm3(&self) -> f64 {
        self.density / 1000.0
    }

    /// Gehört zur eingebauten Bibliothek (nicht eigen).
    pub fn is_builtin(&self) -> bool {
        self.group != MaterialGroup::Custom
    }
}

/// Alle eingebauten Materialien in der Reihenfolge der Spezifikation.
pub fn library() -> &'static [Material] {
    static LIB: OnceLock<Vec<Material>> = OnceLock::new();
    LIB.get_or_init(|| parse(DATA))
}

/// Bibliotheksmaterial zur Kennung.
pub fn builtin(id: &str) -> Option<&'static Material> {
    library().iter().find(|m| m.id == id)
}

/// Liest `kennung;gruppe;dichte;#farbe;glanz;quelle` je Zeile. Die Daten sind eingebettet und werden durch
/// Tests geprüft, deshalb ist ein Formfehler ein Programmierfehler.
fn parse(text: &str) -> Vec<Material> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let mut parts = line.splitn(6, ';').map(str::trim);
            let id = parts.next().unwrap_or_default();
            let group = parts.next().unwrap_or_default();
            let density = parts.next().unwrap_or_default();
            let color = parts.next().unwrap_or_default();
            let gloss = parts.next().unwrap_or_default();
            let source = parts.next().unwrap_or_default();
            Material {
                id: id.to_string(),
                name: String::new(),
                group: MaterialGroup::from_id(group)
                    .unwrap_or_else(|| panic!("materials.txt: Gruppe {group:?} bei {id}")),
                density: density
                    .parse()
                    .unwrap_or_else(|_| panic!("materials.txt: Dichte {density:?} bei {id}")),
                source: (!source.is_empty()).then(|| source.to_string()),
                color: parse_color(color)
                    .unwrap_or_else(|| panic!("materials.txt: Farbe {color:?} bei {id}")),
                gloss: Gloss::from_id(gloss)
                    .unwrap_or_else(|| panic!("materials.txt: Glanz {gloss:?} bei {id}")),
            }
        })
        .collect()
}
