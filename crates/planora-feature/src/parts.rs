//! Stückliste im Dokument: stabile Körperkennung, Zeilen (gleichnamige Körper zusammengefasst),
//! Zelltexte und die Texte, die der Nutzer pro Zeile überschrieben hat.

use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use planora_drawing::parts::{
    BodyKey, MAX_OVERRIDES, MAX_PARTS_NOTE_CHARS, PartsCells, PartsRow, RowOverride,
    resolve_parts_with, validate_override,
};
use planora_drawing::sheet_info::{DASH, FieldValue};
use planora_i18n::tr;
use std::collections::BTreeMap;

fn bad(m: impl Into<String>) -> FeatureError {
    FeatureError::InvalidInput(m.into())
}

/// Prüft die Überschreibungen aus einem Snapshot (Anzahl und Texte).
pub(crate) fn check_overrides(o: &BTreeMap<BodyKey, RowOverride>) -> Result<(), FeatureError> {
    if o.len() > MAX_OVERRIDES {
        return Err(bad(tr!(
            "sheet-parts-too-many-overrides",
            max = MAX_OVERRIDES.to_string()
        )));
    }
    for v in o.values() {
        validate_override(v)
            .map_err(|e| bad(tr!("feature-parts-prefix", detail = e.to_string())))?;
    }
    Ok(())
}

impl Document {
    /// Folgt einer Kette von Verschiebungen und Verrundungen bis zu dem Körper, den ein anderes
    /// Feature erzeugt hat (Ursprung für Benennung und Art). Das Ergebnis `i` einer Extrusion mit
    /// Operation folgt seinem beteiligten Körper (Spec §6.1).
    pub fn naming_origin(&self, mut r: BodyRef) -> BodyRef {
        // Verweise zeigen nur nach vorn: spätestens nach so vielen Schritten ist die Kette zu Ende.
        for _ in 0..self.features().len() {
            let kind = self.feature(r.feature).map(|f| &f.kind);
            if let Some(body) = kind.and_then(|k| k.carried_body(r.index)) {
                r = body;
                continue;
            }
            match kind {
                Some(
                    FeatureKind::Extrude { .. }
                    | FeatureKind::Revolve { .. }
                    | FeatureKind::Hole(_)
                    | FeatureKind::Shell(_)
                    | FeatureKind::OffsetFaces(_)
                    | FeatureKind::Thread(_)
                    | FeatureKind::MoveFaces(_)
                    | FeatureKind::ReplaceFaces(_)
                    | FeatureKind::Taper(_)
                    | FeatureKind::Combine(_)
                    | FeatureKind::Pattern(_)
                    | FeatureKind::Mirror(_)
                    | FeatureKind::SplitBody(_)
                    | FeatureKind::SplitFace(_)
                    | FeatureKind::SilhouetteSplit(_),
                ) => match self.owner_of(r) {
                    Some(crate::combine::Owner::Participant(p)) => r = p,
                    _ => break,
                },
                _ => break,
            }
        }
        r
    }

    /// Anzeigename eines Körpers: der Name des Features, das ihn ursprünglich erzeugt hat (mit
    /// laufender Nummer, wenn es mehrere Körper erzeugt); bei einer Kopie ihr gespeicherter Name.
    pub fn body_display_name(&self, r: BodyRef) -> Option<String> {
        let r = self.naming_origin(r);
        let f = self.feature(r.feature)?;
        if let FeatureKind::CopyBodies(c) = &f.kind {
            return c.items.get(r.index).map(|i| i.name.clone());
        }
        if let Some(name) = self.placed_copy_name(r) {
            return Some(name.clone());
        }
        let several = r.index > 0
            || self
                .body(BodyRef {
                    feature: r.feature,
                    index: 1,
                })
                .is_some();
        Some(numbered_body_name(&f.name, r.index, several))
    }

    /// Kennung des Körpers über Änderungen am Teil hinweg: Verschieben und Verrunden führen zum
    /// bearbeiteten Körper, eine Boolesche Operation (Ergebnis 0) zu ihrem Ziel; weitere
    /// Ergebnisse einer Booleschen Operation sind eigene Körper. Bei einer Extrusion mit
    /// Operation führt Ergebnis `i` zum `i`-ten beteiligten Körper mit eigenem Platz; abgetrennte
    /// Stücke dahinter haben eine feste eigene Kennung, unabhängig von ihrem Platz (Spec §6.1).
    pub fn body_key(&self, mut r: BodyRef) -> BodyKey {
        for _ in 0..self.features().len() {
            let kind = self.feature(r.feature).map(|f| &f.kind);
            if let Some(body) = kind.and_then(|k| k.carried_body(r.index)) {
                r = body;
                continue;
            }
            match kind {
                Some(FeatureKind::Boolean { target, .. }) if r.index == 0 => r = *target,
                Some(
                    FeatureKind::Extrude { .. }
                    | FeatureKind::Revolve { .. }
                    | FeatureKind::Hole(_)
                    | FeatureKind::Shell(_)
                    | FeatureKind::OffsetFaces(_)
                    | FeatureKind::Thread(_)
                    | FeatureKind::MoveFaces(_)
                    | FeatureKind::ReplaceFaces(_)
                    | FeatureKind::Taper(_)
                    | FeatureKind::Combine(_)
                    | FeatureKind::Pattern(_)
                    | FeatureKind::Mirror(_)
                    | FeatureKind::SplitBody(_)
                    | FeatureKind::SplitFace(_)
                    | FeatureKind::SilhouetteSplit(_),
                ) => match self.owner_of(r) {
                    Some(crate::combine::Owner::Participant(p)) => r = p,
                    Some(crate::combine::Owner::Piece(key)) => return key,
                    None => break,
                },
                _ => break,
            }
        }
        BodyKey {
            feature: r.feature.0,
            index: u32::try_from(r.index).unwrap_or(u32::MAX),
        }
    }

    /// Die Zeilen der Stückliste: sichtbare Körper (ohne Netz-Körper und Unterdrückte), nach
    /// Anzeigename in der Reihenfolge der ersten Fundstelle zusammengefasst. Mit dem Auge
    /// ausgeblendete Körper zählen nicht ([`Document::body_shown`]); wie viele das sind, sagt
    /// [`Document::parts_hidden_count`].
    pub fn parts_rows(&self) -> Vec<PartsRow> {
        let mut rows: Vec<PartsRow> = Vec::new();
        for v in self.visible_bodies() {
            if !self.body_shown(v.body) {
                continue;
            }
            let name = self.body_display_name(v.body).unwrap_or(v.name);
            let key = self.body_key(v.body);
            match rows.iter_mut().find(|r| r.name == name) {
                Some(r) => {
                    r.qty += 1;
                    r.keys.push(key);
                }
                None => rows.push(PartsRow {
                    pos: rows.len() as u32 + 1,
                    name,
                    qty: 1,
                    keys: vec![key],
                }),
            }
        }
        rows
    }

    /// Zahl der Körper, die nur wegen ihres Auges (oder des Ordners „Körper“) nicht in der
    /// Stückliste stehen; die App nennt sie in einem Hinweis.
    pub fn parts_hidden_count(&self) -> usize {
        self.visible_bodies()
            .iter()
            .filter(|v| !self.body_shown(v.body))
            .count()
    }

    /// Texte der Stückliste (Pos., Benennung, Menge, Werkstoff, Bemerkung) mit den
    /// Überschreibungen. Werkstoff automatisch: die Materialnamen der Körper der Zeile
    /// ([`Document::row_material`]); eine manuell gesetzte Projektangabe „Werkstoff“ gilt für alle
    /// Zeilen, die Überschreibung der Zelle gewinnt über alles.
    pub fn parts_cells(&self) -> Vec<PartsCells> {
        let manual = self.manual_project_material();
        let rows = self.parts_rows();
        let mut cells = resolve_parts_with(&rows, &self.parts_overrides, |r| {
            manual.map_or_else(|| self.row_material(&r.keys), str::to_string)
        });
        // Die Bemerkung eines Plug-in-Körpers füllt die Spalte, solange der Nutzer dort keinen
        // eigenen Text gesetzt hat (Auto).
        for (row, cell) in rows.iter().zip(cells.iter_mut()) {
            let own = row
                .keys
                .first()
                .and_then(|k| self.parts_overrides.get(k))
                .is_some_and(|o| o.note != FieldValue::Auto);
            if !own {
                cell[4] = self.auto_parts_note(&row.keys);
            }
        }
        cells
    }

    /// Automatische Bemerkung einer Stücklistenzeile: die Bemerkung des ersten Plug-in-Körpers
    /// der Zeile, der eine hat, in einer Zeile und auf [`MAX_PARTS_NOTE_CHARS`] Zeichen gekürzt
    /// (gespeichert sind bis zu [`crate::MAX_NOTE_CHARS`]); sonst leer.
    pub fn auto_parts_note(&self, keys: &[BodyKey]) -> String {
        let Some(note) = keys.iter().find_map(|k| {
            self.plugin_body(FeatureId(k.feature))
                .and_then(|b| b.note.as_deref())
                .filter(|n| !n.trim().is_empty())
        }) else {
            return String::new();
        };
        let line: String = note
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let line = line.trim();
        if line.chars().count() <= MAX_PARTS_NOTE_CHARS {
            return line.to_string();
        }
        let cut: String = line.chars().take(MAX_PARTS_NOTE_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    }

    /// Die manuell gesetzte Projektangabe „Werkstoff“ (`None`: automatisch oder keine
    /// Projektangaben).
    fn manual_project_material(&self) -> Option<&str> {
        match self.project_info().map(|p| &p.material) {
            Some(FieldValue::Text(t)) => Some(t),
            _ => None,
        }
    }

    /// Automatischer Werkstoff einer Stücklistenzeile: die verschiedenen Materialnamen ihrer
    /// Körper (in der Sprache der Oberfläche) in der Reihenfolge der Körper, durch „, “
    /// getrennt; Körper ohne Material zählen nicht (Spec §6). Ohne Körper oder ohne jedes
    /// Material [`DASH`].
    pub fn row_material(&self, keys: &[BodyKey]) -> String {
        let mut names: Vec<String> = Vec::new();
        for k in keys {
            let Some(m) = self.body_material(*k) else {
                continue;
            };
            let n = m.display_name();
            if !names.contains(&n) {
                names.push(n);
            }
        }
        if names.is_empty() {
            DASH.to_string()
        } else {
            names.join(", ")
        }
    }

    /// Automatischer Werkstoff des Schriftfelds für die sichtbaren Körper `visible`: der Name,
    /// wenn alle Körper mit Material dasselbe haben, sonst „verschieden“; ohne Körper oder wenn
    /// keiner ein Material hat [`DASH`] (Spec §6).
    pub fn sheet_material_auto(&self, visible: &[BodyKey]) -> String {
        let mut first: Option<String> = None;
        for k in visible {
            let Some(m) = self.body_material(*k) else {
                continue;
            };
            let n = m.display_name();
            match &first {
                None => first = Some(n),
                Some(f) if *f != n => return tr!("drawing-material-various"),
                Some(_) => {}
            }
        }
        first.unwrap_or_else(|| DASH.to_string())
    }

    /// Kennungen der Körper, die eine Zeichnung zeigt: sichtbare exakte Körper, deren Auge an
    /// ist (dieselben wie in [`Document::parts_rows`]), in ihrer Reihenfolge.
    pub fn shown_body_keys(&self) -> Vec<BodyKey> {
        self.visible_at(self.features().len())
            .into_iter()
            .filter(|r| self.body(*r).is_some() && self.body_shown(*r))
            .map(|r| self.body_key(r))
            .collect()
    }

    /// Automatischer Werkstoff des Schriftfelds für alle Zeichnungen des Dokuments
    /// ([`Document::sheet_material_auto`] der [`Document::shown_body_keys`]).
    pub fn title_material_auto(&self) -> String {
        self.sheet_material_auto(&self.shown_body_keys())
    }

    /// Pos. der Zeile, die den Körper `key` enthält.
    pub fn row_of(&self, key: BodyKey) -> Option<u32> {
        self.parts_rows()
            .into_iter()
            .find(|r| r.keys.contains(&key))
            .map(|r| r.pos)
    }

    /// Eigene Zeilentexte, nach Körperkennung des ersten Körpers der Zeile.
    pub fn parts_overrides(&self) -> &BTreeMap<BodyKey, RowOverride> {
        &self.parts_overrides
    }

    /// Setzt die eigenen Texte der Zeile mit dem Schlüssel `key` (mit Prüfung). Ganz
    /// automatische Texte entfernen den Eintrag. Der Änderungszähler steigt nur bei einer
    /// Änderung.
    pub fn set_parts_override(&mut self, key: BodyKey, o: RowOverride) -> Result<(), FeatureError> {
        validate_override(&o)
            .map_err(|e| bad(tr!("feature-parts-prefix", detail = e.to_string())))?;
        if o.is_auto() {
            if self.parts_overrides.remove(&key).is_some() {
                self.drawing_edits += 1;
            }
            return Ok(());
        }
        if self.parts_overrides.get(&key) == Some(&o) {
            return Ok(());
        }
        if !self.parts_overrides.contains_key(&key) && self.parts_overrides.len() >= MAX_OVERRIDES {
            return Err(bad(tr!(
                "sheet-parts-too-many-overrides",
                max = MAX_OVERRIDES.to_string()
            )));
        }
        self.parts_overrides.insert(key, o);
        self.drawing_edits += 1;
        Ok(())
    }
}

/// Anzeigename des Körpers `index` eines Features namens `name`: mit laufender Nummer, wenn das
/// Feature mehrere Körper erzeugt ([`Document::body_display_name`]).
pub(crate) fn numbered_body_name(name: &str, index: usize, several: bool) -> String {
    if several {
        format!("{name} {}", index.saturating_add(1))
    } else {
        name.to_string()
    }
}
