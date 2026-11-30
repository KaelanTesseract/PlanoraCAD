//! Erscheinungsbilder: Farbe und Glanzstufe, eingebaute Bibliothek.

use std::sync::OnceLock;

use crate::library::Material;

/// Die Liste der eingebauten Erscheinungsbilder, eingebettet in das Programm.
const DATA: &str = include_str!("../data/appearances.txt");

/// Grau für Materialien ohne eigene Farbangabe (`#9aa3ad`).
pub const DEFAULT_COLOR: [u8; 3] = [0x9a, 0xa3, 0xad];
/// Glanz für Materialien ohne eigene Glanzangabe.
pub const DEFAULT_GLOSS: Gloss = Gloss::Satin;

/// Glanzstufe einer Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gloss {
    Matte,
    Satin,
    Glossy,
}

impl Gloss {
    pub const ALL: [Gloss; 3] = [Gloss::Matte, Gloss::Satin, Gloss::Glossy];

    /// Kennung in den Datendateien (`matt|seidig|glaenzend`).
    pub fn id(self) -> &'static str {
        match self {
            Gloss::Matte => "matt",
            Gloss::Satin => "seidig",
            Gloss::Glossy => "glaenzend",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.id() == id)
    }

    /// Name in der aktuellen Sprache (`gloss-matte|satin|glossy`).
    pub fn display_name(self) -> String {
        let key = match self {
            Gloss::Matte => "gloss-matte",
            Gloss::Satin => "gloss-satin",
            Gloss::Glossy => "gloss-glossy",
        };
        planora_i18n::t(key)
    }
}

/// Gruppen der Erscheinungsbild-Bibliothek.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppearanceGroup {
    Paint,
    Plastic,
    Metal,
    Other,
    /// Aus einem Material abgeleitet oder vom Benutzer angelegt (nie in der Bibliothek).
    Custom,
}

impl AppearanceGroup {
    /// Kennung, auch Teil des Sprachschlüssels `appearance-group-<kennung>`.
    pub fn id(self) -> &'static str {
        match self {
            AppearanceGroup::Paint => "paint",
            AppearanceGroup::Plastic => "plastic",
            AppearanceGroup::Metal => "metal",
            AppearanceGroup::Other => "other",
            AppearanceGroup::Custom => "custom",
        }
    }

    /// Gruppenname in der aktuellen Sprache.
    pub fn display_name(self) -> String {
        planora_i18n::t(&format!("appearance-group-{}", self.id()))
    }

    fn from_id(id: &str) -> Option<Self> {
        [
            AppearanceGroup::Paint,
            AppearanceGroup::Plastic,
            AppearanceGroup::Metal,
            AppearanceGroup::Other,
        ]
        .into_iter()
        .find(|g| g.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Appearance {
    pub id: String,
    /// Leer bei Bibliotheks-Erscheinungsbildern: der Name kommt dann über `tr!`.
    pub name: String,
    pub group: AppearanceGroup,
    /// sRGB, 0..255.
    pub color: [u8; 3],
    pub gloss: Gloss,
}

impl Appearance {
    /// Name in der aktuellen Sprache; Erscheinungsbilder mit eigenem Namen zeigen diesen.
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            planora_i18n::t(&format!("appearance-{}", self.id))
        } else {
            self.name.clone()
        }
    }

    /// Farbe als sRGB-Werte 0..1 mit Alpha 1, im selben Farbraum wie `Palette::face_base`
    /// (keine zusätzliche Gamma-Umrechnung).
    pub fn rgba(&self) -> [f32; 4] {
        color_rgba(self.color)
    }
}

/// sRGB-Bytes als Fließkommafarbe (0..1, Alpha 1).
pub fn color_rgba(c: [u8; 3]) -> [f32; 4] {
    [
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
        1.0,
    ]
}

/// Liest `#rrggbb` (Groß- und Kleinschreibung egal).
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// `#rrggbb` in Kleinbuchstaben.
pub fn format_color(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

impl Material {
    /// Das Erscheinungsbild des Materials: Kennung `mat:<material-kennung>`, Gruppe „Sonstiges“.
    pub fn appearance(&self) -> Appearance {
        Appearance {
            id: format!("mat:{}", self.id),
            name: self.display_name(),
            group: AppearanceGroup::Other,
            color: self.color,
            gloss: self.gloss,
        }
    }
}

/// Alle eingebauten Erscheinungsbilder in der Reihenfolge der Datei.
pub fn appearance_library() -> &'static [Appearance] {
    static LIB: OnceLock<Vec<Appearance>> = OnceLock::new();
    LIB.get_or_init(|| parse(DATA))
}

/// Bibliotheks-Erscheinungsbild zur Kennung.
pub fn builtin_appearance(id: &str) -> Option<&'static Appearance> {
    appearance_library().iter().find(|a| a.id == id)
}

/// Liest `kennung;gruppe;#rrggbb;glanz` je Zeile. Die Daten sind eingebettet und werden durch
/// Tests geprüft, deshalb ist ein Formfehler ein Programmierfehler.
fn parse(text: &str) -> Vec<Appearance> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let mut parts = line.split(';').map(str::trim);
            let id = parts.next().unwrap_or_default();
            let group = parts.next().unwrap_or_default();
            let color = parts.next().unwrap_or_default();
            let gloss = parts.next().unwrap_or_default();
            Appearance {
                id: id.to_string(),
                name: String::new(),
                group: AppearanceGroup::from_id(group)
                    .unwrap_or_else(|| panic!("appearances.txt: Gruppe {group:?} bei {id}")),
                color: parse_color(color)
                    .unwrap_or_else(|| panic!("appearances.txt: Farbe {color:?} bei {id}")),
                gloss: Gloss::from_id(gloss)
                    .unwrap_or_else(|| panic!("appearances.txt: Glanz {gloss:?} bei {id}")),
            }
        })
        .collect()
}
