//! Erscheinungsbild im Dokument (Spec Erscheinungsbild §7–§9): Überschreibungen je Körper
//! ([`BodyKey`]) und je Fläche (stabile Flächenmarke [`FaceRef`]), die Kopien der benutzten
//! Erscheinungsbilder („In diesem Entwurf“) und eigene Farben.
//!
//! Wie das Material zählt das Erscheinungsbild nicht zum Modell: Die Setter erhöhen den Zähler
//! der Annotationen ([`Document::edit_count`], nicht [`Document::model_edit_count`]); die
//! Oberfläche macht daraus genau einen Rückgängig-Schritt, ohne Neuberechnung.
//!
//! Kennungen: Bibliotheks-Erscheinungsbilder wie in `planora-material`, eigene Farben
//! `user-app-<n>`, Material-Einträge `mat:<material-kennung>`. Ein Material-Eintrag hat keine
//! eigene Kopie: er folgt der Material-Kopie des Dokuments (Ersetzen ändert deren Farbe/Glanz).

use crate::error::FeatureError;
use crate::materials::{DocMaterials, MAX_ASSIGNED, MAX_MATERIAL_TEXT_CHARS};
use crate::model::Document;
use crate::refs::{FaceRef, resolve_face};
use planora_drawing::BodyKey;
use planora_i18n::tr;
use planora_kernel::{Face, Id, Solid};
use planora_material::{Appearance, AppearanceGroup, Gloss, builtin_appearance};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Höchstzahl der Erscheinungsbilder in „In diesem Entwurf“ (Kopien und eigene Farben).
pub const MAX_DESIGN_APPEARANCES: usize = 1_000;
/// Höchstzahl der Flächen-Überschreibungen.
pub const MAX_FACE_APPEARANCES: usize = 100_000;
/// Vorsilbe der Material-Einträge.
const MATERIAL_PREFIX: &str = "mat:";
/// Vorsilbe der eigenen Farben.
const CUSTOM_PREFIX: &str = "user-app-";

/// Ob `id` eine eigene Farbe des Dokuments benennt (`user-app-<n>`).
pub fn is_custom_appearance(id: &str) -> bool {
    custom_number(id).is_some()
}

fn custom_number(id: &str) -> Option<u32> {
    let n = id.strip_prefix(CUSTOM_PREFIX)?;
    // Nur die kanonische Schreibweise (keine führenden Nullen, kein Vorzeichen).
    if n.is_empty() || n.starts_with('0') || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

/// Erscheinungsbild einer Fläche: Körper, stabile Flächenmarke und Kennung.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceAppearance {
    pub body: BodyKey,
    pub face: FaceRef,
    pub appearance: String,
}

/// Erscheinungsbild-Daten des Dokuments. Der Grundzustand (alles leer) heißt: keine
/// Überschreibung, jeder Körper zeigt sein Material (oder graublau).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocAppearances {
    /// Kopien der benutzten Bibliotheks-Erscheinungsbilder und die eigenen Farben; nie
    /// Material-Einträge (`mat:`).
    pub in_design: Vec<Appearance>,
    /// Überschreibung je Körper; bleibt auch stehen, wenn der Körper wegfällt.
    pub bodies: BTreeMap<BodyKey, String>,
    /// Überschreibungen je Fläche in der Reihenfolge des Zuweisens (spätere gewinnen, wenn zwei
    /// Marken auf dieselbe Fläche führen). Nicht auffindbare Marken bleiben still stehen.
    pub faces: Vec<FaceAppearance>,
}

impl DocAppearances {
    /// Grundzustand: keine Überschreibung, keine Kopie.
    pub fn is_default(&self) -> bool {
        self.in_design.is_empty() && self.bodies.is_empty() && self.faces.is_empty()
    }

    /// Ob `id` an einem Körper oder einer Fläche benutzt wird.
    pub(crate) fn is_used(&self, id: &str) -> bool {
        self.bodies.values().any(|a| a == id) || self.faces.iter().any(|f| f.appearance == id)
    }
}

/// Das Erscheinungsbild zur Kennung `id`: Material-Einträge über die Material-Kopie des
/// Dokuments (sonst die Bibliothek), sonst die Kopie im Entwurf, sonst die Bibliothek.
fn find(a: &DocAppearances, m: &DocMaterials, id: &str) -> Option<Appearance> {
    if let Some(mid) = id.strip_prefix(MATERIAL_PREFIX) {
        let mut look = m.find(mid)?.appearance();
        look.id = id.to_string();
        return Some(look);
    }
    a.in_design
        .iter()
        .find(|x| x.id == id)
        .cloned()
        .or_else(|| builtin_appearance(id).cloned())
}

fn bad(m: String) -> FeatureError {
    FeatureError::InvalidInput(m)
}

fn text_ok(t: &str) -> bool {
    t.chars().count() <= MAX_MATERIAL_TEXT_CHARS
}

/// Prüft die Erscheinungsbild-Daten eines Snapshots: Längen, eindeutige Kennungen, keine
/// Material-Einträge als Kopie und dass jede benutzte Kennung auflösbar ist (Kopie, Bibliothek
/// oder Material des Dokuments). Flächenmarken werden nicht aufgelöst (sie dürfen fehlen).
pub(crate) fn check_appearances(a: &DocAppearances, m: &DocMaterials) -> Result<(), FeatureError> {
    let too_many = |what: &str, max: usize| {
        bad(tr!(
            "feature-snap-appearances-too-many",
            what = what.to_string(),
            max = max.to_string()
        ))
    };
    if a.in_design.len() > MAX_DESIGN_APPEARANCES {
        return Err(too_many("in-design", MAX_DESIGN_APPEARANCES));
    }
    if a.bodies.len() > MAX_ASSIGNED {
        return Err(too_many("bodies", MAX_ASSIGNED));
    }
    if a.faces.len() > MAX_FACE_APPEARANCES {
        return Err(too_many("faces", MAX_FACE_APPEARANCES));
    }
    let mut seen = HashSet::new();
    for c in &a.in_design {
        if c.id.is_empty()
            || c.id.starts_with(MATERIAL_PREFIX)
            || !text_ok(&c.id)
            || !text_ok(&c.name)
        {
            return Err(bad(tr!("feature-snap-appearance-text")));
        }
        if !seen.insert(c.id.as_str()) {
            return Err(bad(tr!("feature-snap-appearance-twice", id = c.id.clone())));
        }
    }
    let used = a
        .bodies
        .values()
        .chain(a.faces.iter().map(|f| &f.appearance));
    for id in used {
        if find(a, m, id).is_none() {
            return Err(bad(tr!("feature-snap-appearance-unknown", id = id.clone())));
        }
    }
    if !a.faces.iter().all(|f| face_ref_ok(&f.face)) {
        return Err(bad(tr!("feature-snap-appearance-text")));
    }
    Ok(())
}

/// Ob eine Flächenmarke gespeichert werden darf: endlicher Hinweispunkt, Rolle nicht zu lang.
pub(crate) fn face_ref_ok(r: &FaceRef) -> bool {
    let h = r.hint;
    h.x.is_finite() && h.y.is_finite() && h.z.is_finite() && text_ok(&r.role)
}

/// Kopie für „In diesem Entwurf“: Bibliotheks-Erscheinungsbilder ohne Namen (er kommt über
/// `tr!`), mit der Gruppe der Bibliothek; alle anderen als eigene.
fn design_copy(a: &Appearance) -> Appearance {
    let mut c = a.clone();
    if builtin_appearance(&a.id).is_some() {
        c.name = String::new();
    } else {
        c.group = AppearanceGroup::Custom;
    }
    c
}

impl Document {
    /// Die Erscheinungsbild-Daten des Dokuments (nur lesen).
    pub fn appearances(&self) -> &DocAppearances {
        &self.appearances
    }

    fn find_appearance(&self, id: &str) -> Option<Appearance> {
        find(&self.appearances, &self.materials, id)
    }

    /// Die Körper-Überschreibung von `body` (ohne Material; das liefert
    /// [`Document::body_material`]). `None` auch bei einer nicht auflösbaren Kennung.
    pub fn body_appearance(&self, body: BodyKey) -> Option<Appearance> {
        self.appearances
            .bodies
            .get(&body)
            .and_then(|id| self.find_appearance(id))
    }

    /// Die Flächen-Überschreibung der Fläche `face` des sichtbaren Körpers `body` (über
    /// [`resolve_face`]); `None` ohne Überschreibung oder wenn keine Marke auf die Fläche führt.
    pub fn face_appearance(&self, body: BodyKey, face: Id<Face>) -> Option<Appearance> {
        if !self.appearances.faces.iter().any(|f| f.body == body) {
            return None;
        }
        let solid = self.solid_of_key(body)?;
        self.body_face_appearances(body, solid)
            .into_iter()
            .find(|(f, _)| *f == face)
            .map(|(_, a)| a)
    }

    /// Alle wirksamen Flächen-Überschreibungen des Körpers `body` mit der Geometrie `solid`:
    /// je aufgelöster Fläche ein Eintrag (führen zwei Marken auf dieselbe Fläche, gilt die
    /// später zugewiesene), aufsteigend nach Fläche. Nicht auffindbare Marken fehlen.
    pub fn body_face_appearances(
        &self,
        body: BodyKey,
        solid: &Solid,
    ) -> Vec<(Id<Face>, Appearance)> {
        let tol = &self.kernel.tolerance;
        let mut out: BTreeMap<Id<Face>, Appearance> = BTreeMap::new();
        let mut looks: HashMap<&str, Option<Appearance>> = HashMap::new();
        for f in self.appearances.faces.iter().filter(|f| f.body == body) {
            let Ok(found) = resolve_face(&[solid], &f.face, tol) else {
                continue;
            };
            let look = looks
                .entry(f.appearance.as_str())
                .or_insert_with(|| self.find_appearance(&f.appearance));
            if let Some(look) = look {
                out.insert(found.face, look.clone());
            }
        }
        out.into_iter().collect()
    }

    /// Geometrie des sichtbaren Körpers mit dem Schlüssel `key`.
    fn solid_of_key(&self, key: BodyKey) -> Option<&Solid> {
        self.visible_bodies()
            .into_iter()
            .find(|v| self.body_key(v.body) == key)
            .map(|v| v.solid)
    }

    /// Nimmt eine Kopie von `a` in „In diesem Entwurf“ auf (Material-Einträge nicht). „Dokument
    /// gewinnt“ wie beim Material: eine vorhandene Kopie gleicher Kennung bleibt. `Some(true)`,
    /// wenn sich die Liste geändert hat; `None`, wenn `a` nicht aufgenommen werden kann (Liste
    /// voll, ungültige Kennung, unbekannter Material-Eintrag).
    fn put_appearance_copy(&mut self, a: &Appearance) -> Option<bool> {
        if a.id.starts_with(MATERIAL_PREFIX) {
            return self.find_appearance(&a.id).map(|_| false);
        }
        if a.id.is_empty() || !text_ok(&a.id) || !text_ok(&a.name) {
            return None;
        }
        let list = &mut self.appearances.in_design;
        if list.iter().any(|x| x.id == a.id) {
            return Some(false);
        }
        if list.len() >= MAX_DESIGN_APPEARANCES {
            return None;
        }
        list.push(design_copy(a));
        Some(true)
    }

    /// „Erscheinungsbild zuweisen“ an die Körper `keys`; vorhandene Flächen-Überschreibungen
    /// dieser Körper bleiben (sie haben Vorrang, Spec §7). Ein Rückgängig-Schritt, wenn sich
    /// etwas ändert; an einer Grenze bleibt das Dokument unverändert.
    pub fn assign_appearance(&mut self, keys: &[BodyKey], a: &Appearance) {
        let new_keys = keys
            .iter()
            .filter(|k| !self.appearances.bodies.contains_key(k))
            .collect::<HashSet<_>>()
            .len();
        if self.appearances.bodies.len() + new_keys > MAX_ASSIGNED {
            return;
        }
        let Some(mut changed) = self.put_appearance_copy(a) else {
            return;
        };
        for k in keys {
            if self.appearances.bodies.get(k) != Some(&a.id) {
                self.appearances.bodies.insert(*k, a.id.clone());
                changed = true;
            }
        }
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// „Erscheinungsbild der Fläche zuweisen“ an die Flächen `faces` (Körper und stabile
    /// Marke). Führt eine vorhandene Überschreibung desselben Körpers auf dieselbe Fläche (oder
    /// ist es dieselbe Marke), wird sie ersetzt. Ein Rückgängig-Schritt.
    pub fn assign_face_appearance(&mut self, faces: &[(BodyKey, FaceRef)], a: &Appearance) {
        // Erst alles prüfen, dann ändern: nie halb übernehmen und nie einen Stand erzeugen,
        // den die Prüfung des Bildes ablehnt.
        if !faces.iter().all(|(_, r)| face_ref_ok(r)) {
            return;
        }
        let new_entries = faces
            .iter()
            .filter(|(body, r)| self.face_entry(*body, r).is_none())
            .count();
        if self.appearances.faces.len() + new_entries > MAX_FACE_APPEARANCES {
            return;
        }
        let Some(mut changed) = self.put_appearance_copy(a) else {
            return;
        };
        for (body, r) in faces {
            match self.face_entry(*body, r) {
                Some(i) => {
                    let e = &mut self.appearances.faces[i];
                    if e.appearance != a.id || e.face != *r {
                        e.appearance = a.id.clone();
                        e.face = r.clone();
                        changed = true;
                    }
                }
                None => {
                    self.appearances.faces.push(FaceAppearance {
                        body: *body,
                        face: r.clone(),
                        appearance: a.id.clone(),
                    });
                    changed = true;
                }
            }
        }
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// Index des letzten Eintrags von `body`, der dieselbe Marke hat oder auf dieselbe Fläche
    /// führt wie `r`.
    fn face_entry(&self, body: BodyKey, r: &FaceRef) -> Option<usize> {
        let same = |e: &FaceAppearance| e.body == body && e.face == *r;
        if let Some(i) = self.appearances.faces.iter().rposition(same) {
            return Some(i);
        }
        let solid = self.solid_of_key(body)?;
        let tol = &self.kernel.tolerance;
        let target = resolve_face(&[solid], r, tol).ok()?.face;
        self.appearances.faces.iter().rposition(|e| {
            e.body == body
                && e.face.tag() == r.tag()
                && resolve_face(&[solid], &e.face, tol).is_ok_and(|f| f.face == target)
        })
    }

    /// „Erscheinungsbild entfernen“ an den Körpern `keys`: Körper- und alle Flächen-
    /// Überschreibungen dieser Körper in einem Schritt (Spec §7). Das Material bleibt.
    pub fn remove_appearance(&mut self, keys: &[BodyKey]) {
        let mut changed = false;
        for k in keys {
            changed |= self.appearances.bodies.remove(k).is_some();
        }
        let before = self.appearances.faces.len();
        self.appearances.faces.retain(|f| !keys.contains(&f.body));
        changed |= self.appearances.faces.len() != before;
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// Entfernt die Flächen-Überschreibung(en) von `body`, die dieselbe Marke haben oder auf
    /// dieselbe Fläche führen wie `face`. Ein Rückgängig-Schritt, wenn es eine gab.
    pub fn remove_face_appearance(&mut self, body: BodyKey, face: &FaceRef) {
        let mut changed = false;
        while let Some(i) = self.face_entry(body, face) {
            self.appearances.faces.remove(i);
            changed = true;
        }
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// „Erscheinungsbild ersetzen“ (Fusion „austauschen“): der Eintrag `target_id` übernimmt
    /// Farbe und Glanz von `source` und behält seine Kennung, damit ändern sich alle Stellen, die
    /// ihn nutzen. Ein Material-Eintrag (`mat:<id>`) ändert die Material-Kopie des Dokuments
    /// ([`Document::set_design_material_look`], Masse unverändert); ein Bibliotheks-
    /// Erscheinungsbild ohne Kopie bekommt erst eine. Ein Schritt; unbekannt: nichts.
    pub fn replace_appearance(&mut self, target_id: &str, source: &Appearance) {
        if let Some(mid) = target_id.strip_prefix(MATERIAL_PREFIX) {
            self.set_design_material_look(mid, source.color, source.gloss);
            return;
        }
        if !self.appearances.in_design.iter().any(|x| x.id == target_id) {
            let Some(lib) = builtin_appearance(target_id) else {
                return;
            };
            if (lib.color, lib.gloss) == (source.color, source.gloss)
                || self.put_appearance_copy(lib).is_none()
            {
                return;
            }
        }
        let Some(t) = self
            .appearances
            .in_design
            .iter_mut()
            .find(|x| x.id == target_id)
        else {
            return;
        };
        if (t.color, t.gloss) != (source.color, source.gloss) {
            t.color = source.color;
            t.gloss = source.gloss;
            self.drawing_edits += 1;
        }
    }

    /// Legt eine eigene Farbe in „In diesem Entwurf“ an (nur im Dokument, Spec §7) und gibt ihre
    /// Kennung `user-app-<n>` zurück (`n` folgt auf die höchste vorhandene). Leerer oder zu
    /// langer Name, volle Liste oder erschöpfter Zähler: leere Kennung, nichts angelegt.
    pub fn add_custom_appearance(&mut self, name: String, color: [u8; 3], gloss: Gloss) -> String {
        let name = name.trim().to_string();
        if name.is_empty()
            || !text_ok(&name)
            || self.appearances.in_design.len() >= MAX_DESIGN_APPEARANCES
        {
            return String::new();
        }
        let highest = self
            .appearances
            .in_design
            .iter()
            .filter_map(|a| custom_number(&a.id))
            .max()
            .unwrap_or(0);
        let Some(n) = highest.checked_add(1) else {
            return String::new();
        };
        let id = format!("{CUSTOM_PREFIX}{n}");
        self.appearances.in_design.push(Appearance {
            id: id.clone(),
            name,
            group: AppearanceGroup::Custom,
            color,
            gloss,
        });
        self.drawing_edits += 1;
        id
    }

    /// Ändert Name, Farbe und Glanz der eigenen Farbe `id` (überall, wo sie benutzt wird).
    /// Bibliotheks-Kopien, unbekannte Kennungen und leere Namen ändern nichts.
    pub fn edit_custom_appearance(&mut self, id: &str, name: String, color: [u8; 3], gloss: Gloss) {
        let name = name.trim().to_string();
        if name.is_empty() || !text_ok(&name) {
            return;
        }
        let Some(a) = self
            .appearances
            .in_design
            .iter_mut()
            .find(|a| a.id == id && a.group == AppearanceGroup::Custom)
        else {
            return;
        };
        if a.name != name || a.color != color || a.gloss != gloss {
            a.name = name;
            a.color = color;
            a.gloss = gloss;
            self.drawing_edits += 1;
        }
    }

    /// Entfernt ein unbenutztes Erscheinungsbild aus „In diesem Entwurf“; `false`, wenn es an
    /// einem Körper oder einer Fläche benutzt wird oder nicht in der Liste steht.
    pub fn remove_unused_appearance(&mut self, id: &str) -> bool {
        if self.appearances.is_used(id) {
            return false;
        }
        let before = self.appearances.in_design.len();
        self.appearances.in_design.retain(|a| a.id != id);
        if self.appearances.in_design.len() == before {
            return false;
        }
        self.drawing_edits += 1;
        true
    }
}
