//! Physikalisches Material im Dokument (Material 10b, Aufgabe 3): Zuweisung je Körper (Schlüssel
//! [`BodyKey`], wie die Stücklistentexte), Standardmaterial des Dokuments, die Liste „In diesem
//! Entwurf“ (Kopien) und die Schwerpunkt-Analysen.
//!
//! Material zählt nicht zum Modell: Es ändert keine Geometrie, darum gibt es keine
//! Neuberechnung. Die Setter erhöhen den Zähler der Annotationen (wie Zeichnungen und
//! Stücklistentexte, [`Document::edit_count`], nicht [`Document::model_edit_count`]); die
//! Oberfläche macht daraus genau einen Rückgängig-Schritt.

use crate::error::FeatureError;
use crate::model::Document;
use planora_drawing::BodyKey;
use planora_i18n::tr;
use planora_material::{Material, MaterialGroup, builtin};
use std::collections::{BTreeMap, HashSet};

/// Höchstzahl der Materialien in der Liste „In diesem Entwurf“.
pub const MAX_DESIGN_MATERIALS: usize = 1_000;
/// Höchstzahl der Zuweisungen (Körper mit eigenem Material).
pub const MAX_ASSIGNED: usize = 100_000;
/// Höchstzahl der Schwerpunkt-Analysen.
pub const MAX_ANALYSES: usize = 10_000;
/// Höchstzahl der Körper einer Analyse.
pub const MAX_ANALYSIS_BODIES: usize = 100_000;
/// Längste Kennung und längster Name (in Zeichen).
pub const MAX_MATERIAL_TEXT_CHARS: usize = 200;
/// Größte zulässige Dichte in kg/m³ (weit über jedem Werkstoff; fängt Unsinn ab).
pub const MAX_DENSITY: f64 = 1.0e6;

/// Eine Schwerpunkt-Analyse (Fusion: Ordner „Analyse“, Aufgabe 6): Name, Körper und Sichtbarkeit.
#[derive(Clone, Debug, PartialEq)]
pub struct CenterOfMassAnalysis {
    pub id: u32,
    pub name: String,
    pub bodies: Vec<BodyKey>,
    pub visible: bool,
}

/// Material-Daten des Dokuments. Der Grundzustand (alles leer) heißt: kein Körper hat ein
/// Material (Erscheinungsbild, Spec §6; kein stilles Stahl mehr).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocMaterials {
    /// Kopien der benutzten Materialien („In diesem Entwurf“).
    pub in_design: Vec<Material>,
    /// Bewusst gesetztes Standardmaterial des Dokuments (auch Stahl); `None` heißt keines.
    pub default: Option<String>,
    /// Zuweisung je Körper; bleibt auch stehen, wenn der Körper wegfällt.
    pub assigned: BTreeMap<BodyKey, String>,
    /// Schwerpunkt-Analysen (Aufgabe 6).
    pub analyses: Vec<CenterOfMassAnalysis>,
    /// Nächste Analysekennung; 0 heißt: noch nie eine Analyse angelegt.
    pub next_analysis: u32,
}

impl DocMaterials {
    /// Grundzustand: nichts zugewiesen, kein Standardmaterial, keine Kopien, keine Analysen.
    pub fn is_default(&self) -> bool {
        *self == DocMaterials::default()
    }

    /// Das Material mit der Kennung `id`: erst die Kopie im Dokument, dann die Bibliothek.
    pub(crate) fn find(&self, id: &str) -> Option<Material> {
        self.in_design
            .iter()
            .find(|m| m.id == id)
            .cloned()
            .or_else(|| builtin(id).cloned())
    }

    /// Ob `id` benutzt wird: als gesetztes Standardmaterial oder an einem Körper.
    fn is_used(&self, id: &str) -> bool {
        self.default.as_deref() == Some(id) || self.assigned.values().any(|a| a == id)
    }
}

fn bad(m: String) -> FeatureError {
    FeatureError::InvalidInput(m)
}

/// Kopie für die Liste „In diesem Entwurf“: eigene Materialien ohne Quelle.
fn design_copy(m: &Material) -> Material {
    let mut c = m.clone();
    if !c.is_builtin() {
        c.source = None;
    }
    c
}

/// Prüft die Materialdaten eines Snapshots: Längen, Dichten, eindeutige Kennungen und dass jede
/// benutzte Kennung auflösbar ist (Kopie im Dokument oder Bibliothek).
pub(crate) fn check_materials(m: &DocMaterials) -> Result<(), FeatureError> {
    let too_many = |what: &str, max: usize| {
        bad(tr!(
            "feature-snap-materials-too-many",
            what = what.to_string(),
            max = max.to_string()
        ))
    };
    if m.in_design.len() > MAX_DESIGN_MATERIALS {
        return Err(too_many("in-design", MAX_DESIGN_MATERIALS));
    }
    if m.assigned.len() > MAX_ASSIGNED {
        return Err(too_many("assigned", MAX_ASSIGNED));
    }
    if m.analyses.len() > MAX_ANALYSES {
        return Err(too_many("analyses", MAX_ANALYSES));
    }
    let mut seen = HashSet::new();
    for c in &m.in_design {
        let text_ok = |t: &str| t.chars().count() <= MAX_MATERIAL_TEXT_CHARS;
        if c.id.is_empty() || !text_ok(&c.id) || !text_ok(&c.name) {
            return Err(bad(tr!("feature-snap-material-text")));
        }
        if !(c.density.is_finite() && c.density > 0.0 && c.density <= MAX_DENSITY) {
            return Err(bad(tr!("feature-snap-material-density", id = c.id.clone())));
        }
        if !seen.insert(c.id.as_str()) {
            return Err(bad(tr!("feature-snap-material-twice", id = c.id.clone())));
        }
    }
    let known = |id: &str| seen.contains(id) || builtin(id).is_some();
    for id in m.default.iter().chain(m.assigned.values()) {
        if !known(id) {
            return Err(bad(tr!("feature-snap-material-unknown", id = id.clone())));
        }
    }
    let mut ids = HashSet::new();
    for a in &m.analyses {
        if a.bodies.len() > MAX_ANALYSIS_BODIES
            || a.name.chars().count() > MAX_MATERIAL_TEXT_CHARS
            || !ids.insert(a.id)
        {
            return Err(bad(tr!("feature-snap-analysis")));
        }
    }
    Ok(())
}

impl Document {
    /// Die Material-Daten des Dokuments (nur lesen).
    pub fn materials(&self) -> &DocMaterials {
        &self.materials
    }

    /// Material des Körpers `key`: die Zuweisung, sonst das bewusst gesetzte Standardmaterial,
    /// sonst `None` (kein Material, Spec §6). Gibt die Kopie im Dokument zurück (auch ohne die
    /// eigene Bibliothek des Erstellers), sonst das der Bibliothek; eine nicht auflösbare
    /// Kennung fällt auf das Standardmaterial zurück.
    pub fn body_material(&self, key: BodyKey) -> Option<Material> {
        self.materials
            .assigned
            .get(&key)
            .and_then(|id| self.materials.find(id))
            .or_else(|| self.default_material())
    }

    /// Bewusst gesetztes Standardmaterial des Dokuments; ab Werk `None`.
    pub fn default_material(&self) -> Option<Material> {
        self.materials
            .default
            .as_deref()
            .and_then(|id| self.materials.find(id))
    }

    /// Nimmt eine Kopie von `m` in „In diesem Entwurf“ auf. „Dokument gewinnt“ (Spec §6):
    /// gibt es schon eine Kopie derselben Kennung, bleibt sie unverändert, auch wenn sie von
    /// `m` abweicht (im Entwurf bearbeitet, Bibliothek geändert, Datei von einem anderen
    /// Rechner); so ändern andere Körper ihre Masse nie still. `Some(true)`, wenn sich die
    /// Liste geändert hat; `None`, wenn die Liste voll ist und `m` fehlt.
    fn put_design_copy(&mut self, m: &Material) -> Option<bool> {
        let list = &mut self.materials.in_design;
        if list.iter().any(|x| x.id == m.id) {
            return Some(false);
        }
        if list.len() >= MAX_DESIGN_MATERIALS {
            return None;
        }
        list.push(design_copy(m));
        Some(true)
    }

    /// Weist `m` den Körpern `keys` zu und kopiert es nach „In diesem Entwurf“. Eine
    /// Änderung ist ein Rückgängig-Schritt; ändert sich nichts, bleibt der Zähler stehen.
    /// Ist eine Grenze ([`MAX_DESIGN_MATERIALS`], [`MAX_ASSIGNED`]) erreicht, bleibt das
    /// Dokument unverändert.
    pub fn assign_material(&mut self, keys: &[BodyKey], m: &Material) {
        let new_keys = keys
            .iter()
            .filter(|k| !self.materials.assigned.contains_key(k))
            .collect::<HashSet<_>>()
            .len();
        if self.materials.assigned.len() + new_keys > MAX_ASSIGNED {
            return;
        }
        let Some(mut changed) = self.put_design_copy(m) else {
            return;
        };
        for k in keys {
            if self.materials.assigned.get(k) != Some(&m.id) {
                self.materials.assigned.insert(*k, m.id.clone());
                changed = true;
            }
        }
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// Setzt das Standardmaterial (ein Rückgängig-Schritt, wenn es sich ändert). Auch Stahl ist
    /// ein Eintrag (Spec §6).
    pub fn set_default_material(&mut self, m: &Material) {
        if self.apply_default_material(m) {
            self.drawing_edits += 1;
        }
    }

    /// Wie [`Document::set_default_material`], aber **ohne** Rückgängig-Schritt: für den
    /// Anfangszustand eines neuen Dokuments (Standardmaterial aus der Einstellung). Danach
    /// stimmen Zähler und Verlauf mit dem Anfangsbild überein; erst spätere Änderungen sind
    /// Schritte.
    pub fn init_default_material(&mut self, m: &Material) {
        self.apply_default_material(m);
    }

    fn apply_default_material(&mut self, m: &Material) -> bool {
        let Some(mut changed) = self.put_design_copy(m) else {
            return false;
        };
        if self.materials.default.as_deref() != Some(m.id.as_str()) {
            self.materials.default = Some(m.id.clone());
            changed = true;
        }
        changed
    }

    /// „Standardmaterial entfernen“: Körper ohne Zuweisung haben danach kein Material. Ein
    /// Rückgängig-Schritt, wenn es eines gab; die Kopie bleibt in „In diesem Entwurf“.
    pub fn clear_default_material(&mut self) {
        if self.materials.default.take().is_some() {
            self.drawing_edits += 1;
        }
    }

    /// „Material entfernen“: nimmt die Zuweisung der Körper `keys` weg (sie haben danach das
    /// Standardmaterial oder keines). Ein Rückgängig-Schritt, wenn sich etwas ändert; die
    /// Kopien bleiben in „In diesem Entwurf“.
    pub fn remove_material(&mut self, keys: &[BodyKey]) {
        let mut changed = false;
        for k in keys {
            changed |= self.materials.assigned.remove(k).is_some();
        }
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// Ändert Name und Dichte (kg/m³) der eigenen Kopie `id` in „In diesem Entwurf“ für alle
    /// Körper; die Bibliothek bleibt unberührt. Bibliotheksmaterialien, unbekannte Kennungen,
    /// leere Namen und ungültige Dichten ändern nichts.
    pub fn edit_design_material(&mut self, id: &str, name: String, density: f64) {
        let name = name.trim().to_string();
        if name.is_empty()
            || name.chars().count() > MAX_MATERIAL_TEXT_CHARS
            || !(density.is_finite() && density > 0.0 && density <= MAX_DENSITY)
        {
            return;
        }
        let Some(m) = self
            .materials
            .in_design
            .iter_mut()
            .find(|m| m.id == id && !m.is_builtin())
        else {
            return;
        };
        if m.name != name || m.density != density {
            m.name = name;
            m.density = density;
            self.drawing_edits += 1;
        }
    }

    /// Ändert Farbe und Glanz der Material-Kopie `id` in „In diesem Entwurf“ für alle Körper mit
    /// diesem Material (Erscheinungsbild ersetzen, Spec §7); Dichte, Name und Bibliothek bleiben.
    /// Steht das Material nur in der Bibliothek, kommt erst eine Kopie in den Entwurf. Eine
    /// unbekannte Kennung oder eine volle Liste ändert nichts. Ein Rückgängig-Schritt.
    pub fn set_design_material_look(
        &mut self,
        id: &str,
        color: [u8; 3],
        gloss: planora_material::Gloss,
    ) {
        if !self.materials.in_design.iter().any(|m| m.id == id) {
            let Some(lib) = builtin(id) else {
                return;
            };
            if lib.color == color && lib.gloss == gloss {
                return;
            }
            if self.put_design_copy(lib).is_none() {
                return;
            }
        }
        let Some(m) = self.materials.in_design.iter_mut().find(|m| m.id == id) else {
            return;
        };
        if m.color != color || m.gloss != gloss {
            m.color = color;
            m.gloss = gloss;
            self.drawing_edits += 1;
        }
    }

    /// Entfernt ein unbenutztes Material aus „In diesem Entwurf“; `false`, wenn es benutzt wird
    /// (ein gesetztes Standardmaterial und eine Überschreibung `mat:<id>` zählen als benutzt) oder nicht in der Liste steht.
    pub fn remove_unused_design_material(&mut self, id: &str) -> bool {
        // Auch eine Erscheinungsbild-Überschreibung `mat:<id>` benutzt das Material; ohne die
        // Kopie wäre sie nicht mehr auflösbar und das Bild nicht mehr ladbar.
        if self.materials.is_used(id) || self.appearances.is_used(&format!("mat:{id}")) {
            return false;
        }
        let before = self.materials.in_design.len();
        self.materials.in_design.retain(|m| m.id != id);
        if self.materials.in_design.len() == before {
            return false;
        }
        self.drawing_edits += 1;
        true
    }

    /// Legt eine Schwerpunkt-Analyse für `bodies` an (ein Rückgängig-Schritt, kein Neuaufbau).
    /// Der Name ist „Schwerpunkt1“, „Schwerpunkt2“ … (englisch „Center of Mass1“ …) nach der
    /// laufenden Kennung (Löschen gibt sie nicht frei; Rückgängig setzt den Zähler mit zurück).
    /// Doppelte Körper zählen einmal. Gibt die Kennung zurück, bei Überschreiten einer Grenze ([`MAX_ANALYSES`], [`MAX_ANALYSIS_BODIES`],
    /// Zähler voll) `0`, und das Dokument bleibt unverändert.
    pub fn add_center_of_mass(&mut self, bodies: Vec<BodyKey>) -> u32 {
        let bodies = unique_bodies(bodies);
        let m = &mut self.materials;
        if m.analyses.len() >= MAX_ANALYSES || bodies.len() > MAX_ANALYSIS_BODIES {
            return 0;
        }
        // Kennungen beginnen bei 1; 0 ist „keine“.
        let id = m.next_analysis.max(1);
        let Some(next) = id.checked_add(1) else {
            return 0;
        };
        m.analyses.push(CenterOfMassAnalysis {
            id,
            name: tr!("analysis-center-of-mass-name", n = id),
            bodies,
            visible: true,
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Körper der Analyse `id` (Bearbeiten, ein Rückgängig-Schritt). Eine unbekannte
    /// Kennung, zu viele Körper oder dieselbe Auswahl ändern nichts.
    pub fn edit_center_of_mass(&mut self, id: u32, bodies: Vec<BodyKey>) {
        let bodies = unique_bodies(bodies);
        if bodies.len() > MAX_ANALYSIS_BODIES {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && a.bodies != bodies
        {
            a.bodies = bodies;
            self.drawing_edits += 1;
        }
    }

    /// Benennt die Analyse `id` um (ein Rückgängig-Schritt). Leere oder zu lange Namen und
    /// unbekannte Kennungen ändern nichts.
    pub fn rename_analysis(&mut self, id: u32, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > MAX_MATERIAL_TEXT_CHARS {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && a.name != name
        {
            a.name = name;
            self.drawing_edits += 1;
        }
    }

    /// Blendet das Symbol der Analyse `id` ein oder aus (ein Rückgängig-Schritt).
    pub fn set_analysis_visible(&mut self, id: u32, on: bool) {
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && a.visible != on
        {
            a.visible = on;
            self.drawing_edits += 1;
        }
    }

    /// Blendet die Symbole aller Analysen ein oder aus (Auge am Ordner „Analyse“, ein einziger
    /// Rückgängig-Schritt, wenn sich etwas ändert).
    pub fn set_all_analyses_visible(&mut self, on: bool) {
        let mut changed = false;
        for a in &mut self.materials.analyses {
            if a.visible != on {
                a.visible = on;
                changed = true;
            }
        }
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// Löscht die Analyse `id` (ein Rückgängig-Schritt). Der Zähler bleibt: Die Kennung wird nie
    /// wieder vergeben.
    pub fn delete_analysis(&mut self, id: u32) {
        let before = self.materials.analyses.len();
        self.materials.analyses.retain(|a| a.id != id);
        if self.materials.analyses.len() != before {
            self.drawing_edits += 1;
        }
    }
}

/// Die Körper ohne Doppelte, in der Reihenfolge des ersten Auftretens.
fn unique_bodies(bodies: Vec<BodyKey>) -> Vec<BodyKey> {
    let mut seen = HashSet::new();
    bodies.into_iter().filter(|b| seen.insert(*b)).collect()
}

/// Gruppe für eine Kennung, die der Leser nicht kennt: eigenes Material.
pub fn group_of(id: &str) -> MaterialGroup {
    builtin(id).map_or(MaterialGroup::Custom, |m| m.group)
}
