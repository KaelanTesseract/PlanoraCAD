//! Auswahlsätze (TP 8, Spec §5.6): benannte, gespeicherte Auswahlen wie in Fusion
//! („Auswahlsatz erstellen“). Ein Satz merkt sich stabile Bezüge auf Körper, Flächen, Kanten,
//! Ecken, Skizzenelemente, Ebenen, Achsen, Leinwände und Netze. Die Sätze gehören zum Dokument
//! ([`crate::Snapshot::selection_sets`]) und damit zu Datei und Rückgängig; sie zählen nicht zum
//! Modell (keine Neuberechnung). Ein Bezug, der sich nicht mehr auflösen lässt, ist eine Warnung,
//! kein Fehler: Löschen eines Features löscht keinen Satz.

use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId, MeshId, StandardPlane, VertexRef};
use crate::planes::StdAxis;
use crate::refs::{EdgeRef, FaceRef};
use planora_i18n::tr;
use planora_sketch::{CurveId, PointId};
use std::collections::HashSet;

/// Längster Name eines Auswahlsatzes in Zeichen (wie bei den Zeitleistengruppen).
pub const MAX_SELECTION_SET_NAME_CHARS: usize = 200;

/// Dauerhafte Kennung eines Auswahlsatzes (ab 1); wird innerhalb eines Dokuments nicht
/// wiederverwendet (siehe [`SelectionSets::next_id`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SelectionSetId(pub u64);

/// Ein Element eines Auswahlsatzes: ein stabiler Bezug wie in den Features.
#[derive(Clone, Debug, PartialEq)]
pub enum SetItem {
    Body(BodyRef),
    Face(FaceRef),
    Edge(EdgeRef),
    Vertex(VertexRef),
    SketchCurve {
        sketch: FeatureId,
        curve: CurveId,
    },
    SketchPoint {
        sketch: FeatureId,
        point: PointId,
    },
    /// Konstruktionsebene.
    Plane(FeatureId),
    /// Konstruktionsachse.
    Axis(FeatureId),
    /// Grundebene des Ursprungs.
    OriginPlane(StandardPlane),
    /// Achse des Ursprungs (Spec §5.6).
    OriginAxis(StdAxis),
    Canvas(FeatureId),
    Mesh(MeshId),
}

/// Ein Auswahlsatz: Kennung, Name und Elemente in der Reihenfolge der Auswahl.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionSet {
    pub id: SelectionSetId,
    pub name: String,
    pub items: Vec<SetItem>,
}

/// Alle Auswahlsätze eines Dokuments in Browser-Reihenfolge und die nächste zu vergebende
/// Kennung (0 heißt: noch keine vergeben, die erste ist 1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectionSets {
    pub sets: Vec<SelectionSet>,
    pub next_id: u64,
}

impl SelectionSets {
    /// Kein Satz (dann braucht die Datei kein Format 37; der Zähler allein zählt nicht).
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// Der Satz mit der Kennung `id`.
    pub fn get(&self, id: SelectionSetId) -> Option<&SelectionSet> {
        self.sets.iter().find(|s| s.id == id)
    }

    /// Legt einen Satz am Ende der Liste an und gibt seine Kennung zurück.
    /// Der Name wird wie bei [`SelectionSets::rename`] getrimmt; leer oder länger als
    /// [`MAX_SELECTION_SET_NAME_CHARS`] ist ein Fehler (die Oberfläche gibt bei leerer Eingabe
    /// den Vorgabenamen). So entsteht nie ein Satz, den das Lesen der Datei ablehnen würde.
    pub fn create(
        &mut self,
        name: &str,
        items: Vec<SetItem>,
    ) -> Result<SelectionSetId, FeatureError> {
        let name = checked_name(name)?;
        // Kennungen beginnen bei 1, wie nach dem Laden einer Datei.
        let id = SelectionSetId(self.next_id.max(1));
        let next =
            id.0.checked_add(1)
                .filter(|n| *n < u64::MAX)
                .ok_or_else(|| FeatureError::InvalidInput(tr!("selection-set-ids-used")))?;
        self.next_id = next;
        self.sets.push(SelectionSet { id, name, items });
        Ok(id)
    }

    /// Ersetzt die Elemente eines Satzes („Aktualisieren“); `false`, wenn es ihn nicht gibt.
    pub fn update(&mut self, id: SelectionSetId, items: Vec<SetItem>) -> bool {
        match self.sets.iter_mut().find(|s| s.id == id) {
            Some(s) => {
                s.items = items;
                true
            }
            None => false,
        }
    }

    /// Benennt einen Satz um. Leer oder nur Leerzeichen heißt: alter Name; zu lang ebenso.
    /// `true`, wenn sich der Name geändert hat.
    pub fn rename(&mut self, id: SelectionSetId, name: &str) -> bool {
        let Ok(name) = checked_name(name) else {
            return false;
        };
        match self.sets.iter_mut().find(|s| s.id == id) {
            Some(s) if s.name != name => {
                s.name = name;
                true
            }
            _ => false,
        }
    }

    /// Entfernt einen Satz; die Kennung wird nicht wieder vergeben. `false`, wenn es ihn nicht
    /// gibt.
    pub fn remove(&mut self, id: SelectionSetId) -> bool {
        let n = self.sets.len();
        self.sets.retain(|s| s.id != id);
        self.sets.len() != n
    }

    /// Vorgabename eines neuen Satzes: Stamm (aus `tr!`, de „Auswahlsatz“, en „Selection Set“)
    /// mit der kleinsten freien Zahl ab 1, ohne Leerzeichen dazwischen wie in Fusion.
    pub fn next_default_name(&self, stem: &str) -> String {
        let taken: HashSet<&str> = self.sets.iter().map(|s| s.name.as_str()).collect();
        // Unter n + 1 Zahlen ist bei n Sätzen eine frei; die Suche endet also immer.
        (1..=self.sets.len() + 1)
            .map(|k| format!("{stem}{k}"))
            .find(|n| !taken.contains(n.as_str()))
            .unwrap_or_else(|| format!("{stem}{}", self.sets.len() + 1))
    }

    /// Prüft Kennungen und Zähler: jede Kennung ≥ 1 und nur einmal, der Zähler größer als jede
    /// Kennung. Die Bezüge selbst werden nicht geprüft (verloren ist nur eine Warnung).
    pub fn check(&self) -> Result<(), FeatureError> {
        let mut seen = HashSet::new();
        for s in &self.sets {
            if s.id.0 == 0 || s.id.0 >= self.next_id || !seen.insert(s.id) {
                return Err(FeatureError::InvalidInput(tr!("selection-set-ids-broken")));
            }
            // Dieselbe Regel wie beim Lesen der Datei: nicht leer, nicht zu lang.
            checked_name(&s.name)?;
        }
        Ok(())
    }
}

/// Prüft einen Namen (getrimmt): nicht leer, höchstens [`MAX_SELECTION_SET_NAME_CHARS`] Zeichen.
fn checked_name(name: &str) -> Result<String, FeatureError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(FeatureError::InvalidInput(tr!("selection-set-name-empty")));
    }
    if name.chars().count() > MAX_SELECTION_SET_NAME_CHARS {
        return Err(FeatureError::InvalidInput(tr!(
            "selection-set-name-long",
            max = MAX_SELECTION_SET_NAME_CHARS
        )));
    }
    Ok(name.to_string())
}

impl Document {
    /// Die Auswahlsätze des Dokuments.
    pub fn selection_sets(&self) -> &SelectionSets {
        &self.selection_sets
    }

    /// Die Auswahlsätze zum Ändern; zählt als Änderung des Dokuments (nicht des Modells).
    pub fn selection_sets_mut(&mut self) -> &mut SelectionSets {
        self.drawing_edits += 1;
        &mut self.selection_sets
    }

    /// Legt einen Auswahlsatz an (siehe [`SelectionSets::create`]); zählt nur bei Erfolg als
    /// Änderung.
    pub fn create_selection_set(
        &mut self,
        name: &str,
        items: Vec<SetItem>,
    ) -> Result<SelectionSetId, FeatureError> {
        let id = self.selection_sets.create(name, items)?;
        self.drawing_edits += 1;
        Ok(id)
    }

    /// Ersetzt die Elemente eines Satzes; zählt nur, wenn es ihn gibt und sich etwas ändert.
    /// `false`, wenn es ihn nicht gibt.
    pub fn update_selection_set(&mut self, id: SelectionSetId, items: Vec<SetItem>) -> bool {
        match self.selection_sets.get(id) {
            None => false,
            Some(s) if s.items == items => true,
            Some(_) => {
                self.drawing_edits += 1;
                self.selection_sets.update(id, items)
            }
        }
    }

    /// Benennt einen Satz um. Ungültiger Name (leer, zu lang) oder unbekannter Satz → Fehler,
    /// nichts geändert; `Ok(false)`, wenn der Name gleich bleibt (keine Änderung).
    pub fn rename_selection_set(
        &mut self,
        id: SelectionSetId,
        name: &str,
    ) -> Result<bool, FeatureError> {
        let name = checked_name(name)?;
        if self.selection_sets.get(id).is_none() {
            return Err(FeatureError::InvalidInput(tr!("selection-set-unknown")));
        }
        let changed = self.selection_sets.rename(id, &name);
        if changed {
            self.drawing_edits += 1;
        }
        Ok(changed)
    }

    /// Löscht einen Satz (nur den Satz, nie die Elemente); zählt nur, wenn es ihn gab.
    pub fn remove_selection_set(&mut self, id: SelectionSetId) -> bool {
        let removed = self.selection_sets.remove(id);
        if removed {
            self.drawing_edits += 1;
        }
        removed
    }
}
