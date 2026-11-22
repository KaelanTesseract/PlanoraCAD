//! Plug-in-Abschnitte im Dokument (Plug-ins Etappe 2): Bytes, die ein Plug-in zu seiner
//! Kennung im Dokument ablegt. Sie liegen im [`crate::Snapshot`] (also in Datei und
//! Rückgängig), zählen aber nicht zum Modell und lösen keine Neuberechnung aus.

use crate::error::FeatureError;
use crate::model::Document;
use planora_i18n::tr;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Größte Länge eines Abschnitts in Bytes (64 MiB).
pub const MAX_SECTION_BYTES: u64 = 64 * 1024 * 1024;
/// Größte Summe aller Abschnitte eines Dokuments in Bytes (512 MiB).
pub const MAX_SECTIONS_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

/// Inhalt eines Abschnitts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionData {
    /// Gelesen und geprüft; die Bytes werden zwischen Bildern geteilt.
    Loaded { bytes: Arc<[u8]>, hash: [u8; 32] },
    /// Datei fehlt oder passt nicht zur Prüfsumme: wird unverändert aufgehoben, nicht gelesen.
    Damaged {
        file: String,
        size: u64,
        hash_hex: String,
    },
}

/// Ein Plug-in-Abschnitt: Schema-Version des Plug-ins plus Inhalt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSection {
    /// Schema-Version, die das Plug-in zum Schreiben benutzt hat.
    pub schema: u32,
    pub data: SectionData,
    /// Gesperrt zum Schreiben (z. B. Abschnitt aus einer neueren Schema-Version).
    pub read_only: bool,
}

impl PluginSection {
    /// Neuer, lesbarer und beschreibbarer Abschnitt; berechnet die SHA-256-Prüfsumme.
    pub fn new(schema: u32, bytes: Vec<u8>) -> PluginSection {
        let hash = Self::hash_of(&bytes);
        PluginSection {
            schema,
            data: SectionData::Loaded {
                bytes: Arc::from(bytes),
                hash,
            },
            read_only: false,
        }
    }

    /// SHA-256 über die Bytes.
    pub fn hash_of(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }

    /// Länge in Bytes (bei `Damaged` die gemerkte Größe).
    pub fn len(&self) -> u64 {
        match &self.data {
            SectionData::Loaded { bytes, .. } => bytes.len() as u64,
            SectionData::Damaged { size, .. } => *size,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Schreiben verboten: beschädigt oder gesperrt.
    fn locked(&self) -> bool {
        self.read_only || matches!(self.data, SectionData::Damaged { .. })
    }
}

/// Prüft die Grenzen für eine ganze Tabelle (beim Bauen aus einem Bild).
pub(crate) fn check_limits(
    sections: &BTreeMap<String, Arc<PluginSection>>,
) -> Result<(), FeatureError> {
    let mut total: u64 = 0;
    for (id, s) in sections {
        if s.len() > MAX_SECTION_BYTES {
            return Err(too_big(id));
        }
        total = total.saturating_add(s.len());
    }
    if total > MAX_SECTIONS_TOTAL_BYTES {
        return Err(FeatureError::InvalidInput(tr!(
            "feature-plugin-total-too-big"
        )));
    }
    Ok(())
}

fn too_big(id: &str) -> FeatureError {
    FeatureError::InvalidInput(tr!("feature-plugin-section-too-big", id = id.to_string()))
}

impl Document {
    /// Der Abschnitt des Plug-ins mit dieser Kennung.
    pub fn plugin_section(&self, id: &str) -> Option<&Arc<PluginSection>> {
        self.plugin_sections.get(id)
    }

    /// Alle Abschnitte, nach Kennung geordnet.
    pub fn plugin_sections(&self) -> &BTreeMap<String, Arc<PluginSection>> {
        &self.plugin_sections
    }

    /// Setzt oder ersetzt den Abschnitt. Fehler bei zu großem Abschnitt (64 MiB), zu großer
    /// Summe (512 MiB) und wenn der vorhandene Abschnitt beschädigt oder gesperrt ist.
    /// Zählt zu [`Document::edit_count`], nicht zu [`Document::model_edit_count`]; keine
    /// Neuberechnung.
    pub fn set_plugin_section(&mut self, id: &str, s: PluginSection) -> Result<(), FeatureError> {
        let old = self.plugin_sections.get(id);
        if old.is_some_and(|o| o.locked()) {
            return Err(locked(id));
        }
        if s.len() > MAX_SECTION_BYTES {
            return Err(too_big(id));
        }
        let others: u64 = self
            .plugin_sections
            .iter()
            .filter(|(k, _)| k.as_str() != id)
            .map(|(_, v)| v.len())
            .sum();
        if others.saturating_add(s.len()) > MAX_SECTIONS_TOTAL_BYTES {
            return Err(FeatureError::InvalidInput(tr!(
                "feature-plugin-total-too-big"
            )));
        }
        self.plugin_sections.insert(id.to_string(), Arc::new(s));
        self.drawing_edits += 1;
        Ok(())
    }

    /// Entfernt den Abschnitt (eine unbekannte Kennung ist kein Fehler und zählt nicht).
    /// Fehler, wenn der Abschnitt beschädigt oder gesperrt ist.
    pub fn remove_plugin_section(&mut self, id: &str) -> Result<(), FeatureError> {
        match self.plugin_sections.get(id) {
            None => Ok(()),
            Some(o) if o.locked() => Err(locked(id)),
            Some(_) => {
                self.plugin_sections.remove(id);
                self.drawing_edits += 1;
                Ok(())
            }
        }
    }
}

fn locked(id: &str) -> FeatureError {
    FeatureError::InvalidInput(tr!("feature-plugin-section-locked", id = id.to_string()))
}
