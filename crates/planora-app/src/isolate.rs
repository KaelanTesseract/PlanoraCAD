//! Isolieren, Isolierung aufheben und Alle anzeigen (TP 8 Etappe 3, Spec §8).
//!
//! Die Isolierung ist eine eigene Schicht über den Augen ([`planora_feature::Isolation`]): Sie
//! blendet alle anderen Körper, Skizzen samt Skizzengruppen, Konstruktionsobjekte, Leinwände und
//! Grundebenen aus und zeigt die isolierten Körper, auch wenn deren eigenes Auge oder der Ordner
//! „Körper“ aus ist. Die Augen selbst bleiben, wie sie waren; darum folgen Zeichnungen,
//! Stückliste, Export und Vorschaubilder ([`planora_feature::Document::body_shown`]) der
//! Isolierung nicht. Wirksam wird sie allein über die Abfragen des [`AppState`]
//! (`is_body_hidden`, `is_feature_hidden`, `is_origin_plane_shown`, Gruppenaugen).

use crate::browser::Folder;
use crate::state::AppState;
use planora_drawing::BodyKey;
use planora_feature::{FeatureId, FeatureKind, Isolation, SketchGroupId, StandardPlane};
use planora_i18n::tr;
use std::collections::BTreeSet;

/// Index der Grundebene in `Isolation::hidden_origin` (wie `Visibility::origin_planes`).
pub(crate) fn origin_index(p: StandardPlane) -> usize {
    match p {
        StandardPlane::XY => 0,
        StandardPlane::XZ => 1,
        StandardPlane::YZ => 2,
    }
}

/// Der Ordner des Browsers, in dem ein ausblendbares Feature steht.
fn folder_of(kind: &FeatureKind) -> Option<Folder> {
    match kind {
        FeatureKind::Sketch(_) => Some(Folder::Sketches),
        FeatureKind::Plane(_)
        | FeatureKind::Axis(_)
        | FeatureKind::Point(_)
        | FeatureKind::Ucs(_) => Some(Folder::Construction),
        FeatureKind::Canvas(_) => Some(Folder::Canvases),
        _ => None,
    }
}

/// Lässt sich das Feature im Browser ausblenden (Skizze, Konstruktionsobjekt,
/// Benutzerkoordinatensystem, Leinwand)? Die Kinder eines BKS fallen mit ihm weg.
pub(crate) fn hideable(kind: &FeatureKind) -> bool {
    matches!(
        kind,
        FeatureKind::Sketch(_)
            | FeatureKind::Plane(_)
            | FeatureKind::Axis(_)
            | FeatureKind::Point(_)
            | FeatureKind::Ucs(_)
            | FeatureKind::Canvas(_)
    )
}

impl AppState {
    /// Die laufende Isolierung des Dokuments.
    fn isolation(&self) -> Option<&Isolation> {
        self.document.visibility().isolation.as_ref()
    }

    /// Läuft eine Isolierung? Auch dann, wenn ihr isolierter Körper gerade nicht mehr in der
    /// Körperliste steht (verbraucht oder zurückgerollt): „Isolierung aufheben“ geht dann
    /// weiterhin.
    pub fn isolation_active(&self) -> bool {
        self.isolation().is_some()
    }

    /// Schlüssel des Körpers `j` (Index in `bodies`).
    pub(crate) fn body_key_of(&self, j: usize) -> Option<BodyKey> {
        self.bodies.get(j).map(|b| self.document.body_key(b.source))
    }

    /// Ist der Körper `j` isoliert?
    pub fn is_isolated(&self, j: usize) -> bool {
        match (self.isolation(), self.body_key_of(j)) {
            (Some(iso), Some(k)) => iso.isolated.contains(&k),
            _ => false,
        }
    }

    /// Blendet die Isolierung die Skizze, das Konstruktionsobjekt oder die Leinwand `id` aus?
    pub(crate) fn layer_hides_feature(&self, id: FeatureId) -> bool {
        self.isolation()
            .is_some_and(|iso| iso.hidden_features.contains(&id))
    }

    /// Blendet die Isolierung die Skizzengruppe `g` aus?
    pub fn layer_hides_group(&self, g: SketchGroupId) -> bool {
        self.isolation()
            .is_some_and(|iso| iso.hidden_groups.contains(&g))
    }

    /// Blendet die Isolierung die Grundebene `p` aus?
    pub(crate) fn layer_hides_origin(&self, p: StandardPlane) -> bool {
        self.isolation()
            .is_some_and(|iso| iso.hidden_origin[origin_index(p)])
    }

    /// Blendet die Isolierung den Ursprungspunkt oder die Ursprungsachse mit dem Platz `i` aus
    /// ([`planora_feature::origin_part_index`])?
    pub(crate) fn layer_hides_origin_part(&self, i: usize) -> bool {
        self.isolation()
            .is_some_and(|iso| iso.hidden_origin_parts[i])
    }

    /// Zeigt das Auge der Skizzengruppe `g` „aus“ (eigenes Auge oder Isolierung)?
    pub fn own_group_hidden(&self, g: SketchGroupId) -> bool {
        self.document
            .sketch_groups()
            .group(g)
            .is_some_and(|grp| grp.hidden)
            || self.layer_hides_group(g)
    }

    /// Die Körper, auf die „Isolieren“ wirkt: die gewählten Körper (Mehrfachauswahl), sonst der
    /// gewählte Körper; leer ohne Wahl.
    pub fn isolate_targets(&self) -> Vec<usize> {
        let list = self.body_selection();
        if !list.is_empty() {
            return list;
        }
        self.chosen_body()
            .filter(|&j| j < self.bodies.len())
            .into_iter()
            .collect()
    }

    /// Fusion „Isolieren“: zeigt nur die Körper `bodies` (Indizes in `bodies`) und blendet alle
    /// anderen Körper, Skizzen, Skizzengruppen, Konstruktionsobjekte, Leinwände und Grundebenen
    /// über die Schicht aus. Eine laufende Isolierung wird ersetzt (ausgehend von den Augen).
    /// Ein Rückgängig-Schritt; ohne bekannten Körper geschieht nichts.
    pub fn isolate(&mut self, bodies: &[usize]) {
        let isolated: BTreeSet<BodyKey> =
            bodies.iter().filter_map(|&j| self.body_key_of(j)).collect();
        if isolated.is_empty() {
            return;
        }
        let mut v = self.document.visibility().clone();
        // In die Schicht kommt nur, was das eigene Auge zeigt: Was schon aus ist, bleibt über
        // sein Auge aus, auch nach dem Aufheben.
        let hidden_bodies: BTreeSet<BodyKey> = (0..self.bodies.len())
            .filter_map(|j| self.body_key_of(j))
            .filter(|k| !isolated.contains(k) && !v.bodies.contains(k))
            .collect();
        // Die geöffnete Skizze bleibt sichtbar (wie beim Auge).
        let open = self.open_sketch_id();
        let hidden_features: BTreeSet<FeatureId> = self
            .document
            .features()
            .iter()
            .filter(|f| hideable(&f.kind))
            .map(|f| f.id)
            .chain(self.document.construction_copies().map(|c| c.id))
            .filter(|id| !v.features.contains(id) && open != Some(*id))
            .collect();
        let hidden_groups: BTreeSet<SketchGroupId> = self
            .document
            .sketch_groups()
            .groups
            .iter()
            .filter(|g| !g.hidden)
            .map(|g| g.id)
            .collect();
        v.isolation = Some(Isolation {
            isolated,
            hidden_bodies,
            hidden_features,
            hidden_groups,
            hidden_origin: v.origin_planes,
            hidden_origin_parts: v.origin_parts,
        });
        self.apply_visibility_named(v, || tr!("action-isolate"));
    }

    /// Fusion „Isolierung aufheben“: entfernt die Schicht; was vorher aus war, ist wieder aus.
    /// Ein Rückgängig-Schritt; ohne Isolierung geschieht nichts.
    pub fn unisolate(&mut self) {
        let mut v = self.document.visibility().clone();
        if v.isolation.take().is_some() {
            self.apply_visibility_named(v, || tr!("action-unisolate"));
        }
    }

    /// „Alle anzeigen“: beendet eine Isolierung und schaltet alle Körper-Augen und den Ordner
    /// „Körper“ an. Skizzen und Konstruktionsobjekte kehren zu ihrem eigenen Auge zurück. Ein
    /// Rückgängig-Schritt; ist schon alles an, geschieht nichts.
    pub fn show_all(&mut self) {
        let mut v = self.document.visibility().clone();
        v.isolation = None;
        v.bodies.clear();
        v.folders.bodies = false;
        self.apply_visibility_named(v, || tr!("action-show-all"));
    }

    /// Wie `apply_visibility`, mit dem Namen des Rückgängig-Schritts; der Name gilt nur, wenn
    /// sich wirklich etwas ändert.
    pub(crate) fn apply_visibility_named(
        &mut self,
        v: planora_feature::Visibility,
        name: fn() -> String,
    ) {
        if v != *self.document.visibility() {
            self.undo_label_hint = Some(name);
            self.apply_visibility(v);
        }
    }

    /// Nimmt die Skizzengruppe `g`, ihre Untergruppen und deren Skizzen aus der Schicht (Auge der
    /// Gruppe während einer Isolierung). Ändert nur `v`.
    pub(crate) fn release_group_from_layer(
        &self,
        v: &mut planora_feature::Visibility,
        g: SketchGroupId,
    ) {
        let Some(iso) = v.isolation.as_mut() else {
            return;
        };
        let groups = self.document.sketch_groups();
        // Untergruppen: alle Gruppen, deren Kette nach oben `g` erreicht.
        let below = |start: SketchGroupId| {
            let mut at = Some(start);
            for _ in 0..=groups.groups.len() {
                match at {
                    Some(x) if x == g => return true,
                    Some(x) => at = groups.group(x).and_then(|grp| grp.parent),
                    None => return false,
                }
            }
            false
        };
        let subtree: BTreeSet<SketchGroupId> = groups
            .groups
            .iter()
            .map(|grp| grp.id)
            .filter(|&x| below(x))
            .collect();
        iso.hidden_groups.retain(|x| !subtree.contains(x));
        for (f, grp) in &groups.member {
            if subtree.contains(grp) {
                iso.hidden_features.remove(f);
            }
        }
    }

    /// Blendet die Isolierung alles im Ordner `f` aus (Körper, Skizzen, Konstruktion,
    /// Leinwände; ein leerer Ordner nie)? Für das Ordnerauge, das den wirksamen Stand zeigt.
    pub(crate) fn layer_hides_folder(&self, f: Folder) -> bool {
        if !self.isolation_active() {
            return false;
        }
        if f == Folder::Bodies {
            return !self.bodies.is_empty()
                && (0..self.bodies.len()).all(|j| self.is_body_hidden(j));
        }
        let mut items = self.folder_items(f).peekable();
        items.peek().is_some() && items.all(|id| self.is_feature_hidden(id))
    }

    /// Alles im Ordner `f` außer Körpern, mit den Kopien von Konstruktionsgeometrie.
    fn folder_items(&self, f: Folder) -> impl Iterator<Item = FeatureId> + '_ {
        let steps = self.document.features().iter();
        let copies = (f == Folder::Construction).then(|| self.document.construction_copies());
        steps
            .filter(move |x| folder_of(&x.kind) == Some(f))
            .map(|x| x.id)
            .chain(copies.into_iter().flatten().map(|c| c.id))
    }

    /// Nimmt den Inhalt des Ordners `f` aus der Schicht (Auge am Ordner während einer
    /// Isolierung). Ändert nur `v`.
    pub(crate) fn release_folder_from_layer(&self, v: &mut planora_feature::Visibility, f: Folder) {
        let Some(iso) = v.isolation.as_mut() else {
            return;
        };
        if f == Folder::Bodies {
            for j in 0..self.bodies.len() {
                if let Some(k) = self.body_key_of(j) {
                    iso.hidden_bodies.remove(&k);
                }
            }
            return;
        }
        for id in self.folder_items(f) {
            iso.hidden_features.remove(&id);
        }
        if f == Folder::Sketches {
            iso.hidden_groups.clear();
        }
    }

    /// Nimmt die Gruppen über der Skizze `id` aus der Schicht (Auge einer Skizze während einer
    /// Isolierung: Sonst bliebe sie hinter ihrer Gruppe verborgen). Ändert nur `v`.
    pub(crate) fn release_sketch_parents_from_layer(
        &self,
        v: &mut planora_feature::Visibility,
        id: FeatureId,
    ) {
        let Some(iso) = v.isolation.as_mut() else {
            return;
        };
        let groups = self.document.sketch_groups();
        let mut at = groups.member.get(&id).copied();
        for _ in 0..=groups.groups.len() {
            let Some(g) = at else {
                break;
            };
            iso.hidden_groups.remove(&g);
            at = groups.group(g).and_then(|grp| grp.parent);
        }
    }
}

/// Warum „Isolieren“ gerade nicht geht (`None`: es geht): alte Version, Zeichnung, kein Körper
/// gewählt. Für Befehlskatalog und Kontextmenü.
pub fn isolate_block(state: &AppState, read_only: bool, in_drawing: bool) -> Option<String> {
    if read_only {
        Some(tr!("shell-old-version-readonly"))
    } else if in_drawing {
        Some(tr!("catalog-not-in-drawing"))
    } else if state.isolate_targets().is_empty() {
        Some(crate::commands::need_body())
    } else {
        None
    }
}

/// Warum „Isolierung aufheben“ gerade nicht geht (`None`: es geht): alte Version, Zeichnung,
/// keine Isolierung.
pub fn unisolate_block(state: &AppState, read_only: bool, in_drawing: bool) -> Option<String> {
    if read_only {
        Some(tr!("shell-old-version-readonly"))
    } else if in_drawing {
        Some(tr!("catalog-not-in-drawing"))
    } else if !state.isolation_active() {
        Some(tr!("catalog-not-isolated"))
    } else {
        None
    }
}
