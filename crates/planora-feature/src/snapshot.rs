//! Reine Daten eines Dokuments zum Speichern und Laden (ohne Ergebnisse und Zwischenspeicher).

use crate::canvas::{CanvasImage, ImageId};
use crate::error::FeatureError;
use crate::formulas::{Formulas, check_keys};
use crate::model::{Document, Feature, FeatureId, FeatureKind, FeatureStatus, MeshId};
use crate::params::{Parameter, check_table};
use crate::step_bodies::{StepShape, StepShapeId};
use planora_drawing::sheet_info::{ProjectInfo, validate_project_info};
use planora_drawing::{BodyKey, Drawing, RowOverride};
use planora_exchange::ExchangeMesh;
use planora_i18n::tr;
use planora_sketch::model::Sketch;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

thread_local! {
    static MESH_VALIDATIONS: Cell<u64> = const { Cell::new(0) };
}

/// Zahl der Netzprüfungen (`ExchangeMesh::validate`) beim Bauen aus einem Snapshot
/// ([`Document::from_snapshot`], [`Document::restore`]) in diesem Thread seit Programmstart.
/// Nur für Tests, die prüfen, dass schon bekannte Netze nicht erneut geprüft werden (zählt im
/// aufrufenden Thread, deshalb unabhängig von parallel laufenden Tests).
#[doc(hidden)]
pub fn mesh_validations() -> u64 {
    MESH_VALIDATIONS.with(Cell::get)
}

/// Wie [`Document::restore`] ein Bild übernommen hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreKind {
    /// Nur Zeichnungen, Projektangaben und Stücklistentexte ersetzt; die Körper blieben, wie sie
    /// waren (keine Neuberechnung, [`Document::model_edit_count`] unverändert).
    Annotations,
    /// Ganzes Dokument neu gebaut und berechnet (wie beim Laden).
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotFeature {
    pub id: FeatureId,
    pub name: String,
    pub suppressed: bool,
    pub kind: FeatureKind,
    /// Formeln der Zahlenfelder; die Felder in `kind` tragen den zuletzt berechneten Wert.
    pub formulas: Formulas,
    /// Gemerkte Kennungen der Körperbezüge auf Extrusionen mit Operation (Spec §6.1): Bezug →
    /// `body_key` bei der letzten gelungenen Berechnung. Leer bei allen anderen Features.
    pub body_keys: Vec<(crate::model::BodyRef, planora_drawing::parts::BodyKey)>,
}

impl SnapshotFeature {
    /// Wie `==`, aber eine Skizze zählt nach ihrem Inhalt.
    fn same_rebuilt(&self, other: &SnapshotFeature) -> bool {
        let kinds = match (&self.kind, &other.kind) {
            (FeatureKind::Sketch(a), FeatureKind::Sketch(b)) => a.same_content(b),
            (a, b) => a == b,
        };
        kinds
            && self.id == other.id
            && self.name == other.name
            && self.suppressed == other.suppressed
            && self.formulas == other.formulas
            && self.body_keys == other.body_keys
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub features: Vec<SnapshotFeature>,
    pub marker: usize,
    pub next_id: u64,
    /// Netze der Netz-Körper; nur die, auf die ein Feature verweist (Plan P11).
    pub meshes: BTreeMap<MeshId, Arc<ExchangeMesh>>,
    /// Formen der STEP-Körper; nur die, auf die ein Feature verweist (wie bei Netzen).
    pub step_shapes: BTreeMap<StepShapeId, Arc<StepShape>>,
    /// Bilder der Leinwände; nur die, auf die eine Leinwand verweist (wie bei Netzen).
    /// Rückgängig-Bilder teilen sich die `Arc`, die Bytes liegen nur einmal im Speicher.
    pub images: BTreeMap<ImageId, Arc<CanvasImage>>,
    /// Zeichnungen des Dokuments.
    pub drawings: Vec<Drawing>,
    /// Nächste Zeichnungskennung (mindestens 1).
    pub next_drawing: u64,
    /// Projektangaben für das Schriftfeld.
    pub project_info: Option<ProjectInfo>,
    /// Eigene Texte der Stücklistenzeilen.
    pub parts_overrides: BTreeMap<BodyKey, RowOverride>,
    /// Physikalisches Material: Zuweisung je Körper, Standard, Kopien, Analysen (Material 10b);
    /// zählt nicht zum Modell (keine Neuberechnung).
    pub materials: crate::materials::DocMaterials,
    /// Erscheinungsbild-Überschreibungen je Körper und Fläche samt Kopien (Erscheinungsbild §9);
    /// zählt nicht zum Modell (keine Neuberechnung).
    pub appearances: crate::appearances::DocAppearances,
    /// Was im Browser ausgeblendet ist.
    pub visibility: crate::visibility::Visibility,
    /// Anzeigeschalter je Skizze (Skizzen 12); nur Abweichungen, zählt nicht zum Modell.
    pub sketch_display: BTreeMap<FeatureId, crate::sketch_display::SketchDisplay>,
    /// Skizzengruppen im Browser (Skizzen 11b, Format 22); zählen nicht zum Modell.
    pub sketch_groups: crate::sketch_groups::SketchGroups,
    /// Gruppen der Zeitleiste (Spec Zeitleiste wie Fusion §5.3); zählen nicht zum Modell.
    pub timeline_groups: crate::timeline_groups::TimelineGroups,
    /// Auswahlsätze (TP 8, Format 37); zählen nicht zum Modell (keine Neuberechnung).
    pub selection_sets: crate::selection_sets::SelectionSets,
    /// Benannte Ansichten, Home und Rahmen „Vorne“ (TP 8 E2, Format 40); zählen nicht zum Modell.
    pub views: crate::views::NamedViews,
    /// Abschnitte der Plug-ins nach Plug-in-Kennung; die `Arc` werden zwischen Bildern geteilt.
    /// Zählen nicht zum Modell (keine Neuberechnung).
    pub plugin_sections: BTreeMap<String, Arc<crate::plugin_sections::PluginSection>>,
    /// Parametertabelle (ohne Werte; sie werden beim Bauen berechnet).
    pub parameters: Vec<Parameter>,
    /// Nächste Parameterkennung (mindestens 1).
    pub next_param: u64,
    /// Beim Lesen einer Datei verworfene Rückrollstellen (Format 11; es gibt sie nicht mehr). Nur
    /// für die Meldung nach dem Öffnen; zählt nicht zum Inhalt und wird nicht gespeichert.
    pub dropped_rollbacks: usize,
    /// Beim Laden aufgelöste Muster (Skizzen 5: Muster in einer Schleife werden aufgelöst, die
    /// Geometrie bleibt). Nur für die Meldung nach dem Öffnen; zählt nicht zum Inhalt und wird
    /// nicht gespeichert.
    pub dissolved_patterns: usize,
}

/// Gleiche Netztabellen: gleiche Kennungen mit jeweils demselben `Arc` (nicht nur gleichem
/// Inhalt).
fn same_meshes(
    a: &BTreeMap<MeshId, Arc<ExchangeMesh>>,
    b: &BTreeMap<MeshId, Arc<ExchangeMesh>>,
) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((ka, ma), (kb, mb))| ka == kb && Arc::ptr_eq(ma, mb))
}

/// Gleiche Formtabellen: gleiche Kennungen mit jeweils demselben `Arc` (gleicher Text in einem
/// anderen `Arc` gilt als andere Form).
fn same_step_shapes(
    a: &BTreeMap<StepShapeId, Arc<StepShape>>,
    b: &BTreeMap<StepShapeId, Arc<StepShape>>,
) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((ka, sa), (kb, sb))| ka == kb && Arc::ptr_eq(sa, sb))
}

/// Gleiche Bildtabellen: gleiche Kennungen mit jeweils demselben `Arc` (wie bei Netzen).
fn same_images(
    a: &BTreeMap<ImageId, Arc<CanvasImage>>,
    b: &BTreeMap<ImageId, Arc<CanvasImage>>,
) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((ka, ia), (kb, ib))| ka == kb && Arc::ptr_eq(ia, ib))
}

impl Snapshot {
    /// Gleicher Inhalt in allen Feldern. Netze gelten nur als gleich, wenn es dieselben `Arc`
    /// sind; Skizzen nach ihrem Stand (siehe [`crate::SketchFeature`]).
    pub fn same_content(&self, other: &Snapshot) -> bool {
        self.same_model(other)
            && self.drawings == other.drawings
            && self.next_drawing == other.next_drawing
            && self.project_info == other.project_info
            && self.parts_overrides == other.parts_overrides
            && self.materials == other.materials
            && self.appearances == other.appearances
            && self.visibility == other.visibility
            && self.sketch_display == other.sketch_display
            && self.sketch_groups == other.sketch_groups
            && self.timeline_groups == other.timeline_groups
            && self.selection_sets == other.selection_sets
            && self.views == other.views
            && self.plugin_sections == other.plugin_sections
    }

    /// Gleiches Modell: Features (samt Formeltexten), Marker, Kennungszähler,
    /// Netze, STEP-Formen, Bilder (alle als derselbe `Arc`) und Parametertabelle (samt
    /// Parameterzähler) gleich; Zeichnungen, Projektangaben, Stücklistentexte, Sichtbarkeit und
    /// Skizzen- und Zeitleistengruppen zählen nicht.
    /// Eine Änderung nur an Parametern oder Formeln nimmt deshalb in [`Document::restore`] den
    /// vollen Weg.
    pub fn same_model(&self, other: &Snapshot) -> bool {
        self.features == other.features && self.same_tables(other)
    }

    /// Wie [`Snapshot::same_model`], aber Skizzen zählen nach ihrem Inhalt statt nach ihrem Stand:
    /// Ein Befehl, der seine Skizze selbst anlegt, ergibt in jedem Lauf dasselbe Modell
    /// ([`crate::ahead`]).
    pub(crate) fn same_model_rebuilt(&self, other: &Snapshot) -> bool {
        self.same_tables(other)
            && self.features.len() == other.features.len()
            && self
                .features
                .iter()
                .zip(&other.features)
                .all(|(a, b)| a.same_rebuilt(b))
    }

    /// Übernimmt, was sich von `from` nach `to` geändert hat, ohne das Modell zu berühren: Namen
    /// (Schritte, Körperkopien, Exemplare) und alles, was nicht zum Modell zählt. Der Rest bleibt,
    /// wie er hier steht.
    ///
    /// So wird ein Umbenennen ein eigener Schritt, während eine Bearbeitung läuft, und lässt sich
    /// zurücknehmen, ohne sie zu beenden.
    pub fn carry_labels(&mut self, from: &Snapshot, to: &Snapshot) {
        fn take<T: PartialEq + Clone>(own: &mut T, from: &T, to: &T) {
            if from != to {
                *own = to.clone();
            }
        }
        for f in &mut self.features {
            let of = |s: &'_ Snapshot| s.features.iter().position(|x| x.id == f.id);
            if let (Some(a), Some(b)) = (of(from), of(to))
                && from.features[a] != to.features[b]
            {
                let (mut a, mut b) = (from.features[a].clone(), to.features[b].clone());
                carry_names(
                    (&mut f.name, &mut f.kind),
                    (&mut a.name, &mut a.kind),
                    (&mut b.name, &mut b.kind),
                );
            }
        }
        take(&mut self.drawings, &from.drawings, &to.drawings);
        // Kennungen werden nie wieder vergeben.
        self.next_drawing = self.next_drawing.max(to.next_drawing);
        take(&mut self.project_info, &from.project_info, &to.project_info);
        take(
            &mut self.parts_overrides,
            &from.parts_overrides,
            &to.parts_overrides,
        );
        take(&mut self.materials, &from.materials, &to.materials);
        take(&mut self.appearances, &from.appearances, &to.appearances);
        take(&mut self.visibility, &from.visibility, &to.visibility);
        take(
            &mut self.sketch_display,
            &from.sketch_display,
            &to.sketch_display,
        );
        take(
            &mut self.sketch_groups,
            &from.sketch_groups,
            &to.sketch_groups,
        );
        take(
            &mut self.timeline_groups,
            &from.timeline_groups,
            &to.timeline_groups,
        );
        take(
            &mut self.selection_sets,
            &from.selection_sets,
            &to.selection_sets,
        );
        take(&mut self.views, &from.views, &to.views);
        take(
            &mut self.plugin_sections,
            &from.plugin_sections,
            &to.plugin_sections,
        );
    }

    /// Unterscheiden sich die beiden Bilder nur in dem, was [`Snapshot::carry_labels`] übernimmt?
    pub fn differs_only_in_labels(&self, to: &Snapshot) -> bool {
        let mut s = self.clone();
        s.carry_labels(self, to);
        s.same_model(to)
    }

    /// Alles aus [`Snapshot::same_model`] außer den Features.
    fn same_tables(&self, other: &Snapshot) -> bool {
        self.marker == other.marker
            && self.next_id == other.next_id
            && same_meshes(&self.meshes, &other.meshes)
            && same_step_shapes(&self.step_shapes, &other.step_shapes)
            && same_images(&self.images, &other.images)
            && self.parameters == other.parameters
            && self.next_param == other.next_param
    }
}

type Named<'a> = (&'a mut String, &'a mut FeatureKind);

/// Setzt an `own` jeden Namen, der sich von `from` nach `to` geändert hat.
fn carry_names(own: Named, from: Named, to: Named) {
    fn slots<'a>((name, kind): Named<'a>) -> BTreeMap<(u8, u64), &'a mut String> {
        let mut out = BTreeMap::from([((0, 0), name)]);
        match kind {
            FeatureKind::CopyBodies(c) => {
                let items = c.items.iter_mut().enumerate();
                out.extend(items.map(|(i, item)| ((1, i as u64), &mut item.name)));
            }
            FeatureKind::Sketch(s) => {
                out.insert((2, 0), &mut s.sketch.name);
            }
            kind => {
                if let Some(names) = crate::pattern::copy_names_mut(kind) {
                    out.extend(names.iter_mut().map(|(n, s)| ((3, u64::from(*n)), s)));
                }
            }
        }
        out
    }
    // Ein Plug-in-Körper merkt sich, ob der Name vom Nutzer stammt.
    if let (
        FeatureKind::PluginBody(own),
        FeatureKind::PluginBody(from),
        FeatureKind::PluginBody(to),
    ) = (&mut *own.1, &*from.1, &*to.1)
        && from.user_set.name != to.user_set.name
    {
        own.user_set.name = to.user_set.name;
    }
    let (from, to) = (slots(from), slots(to));
    for (key, name) in slots(own) {
        if let (Some(a), Some(b)) = (from.get(&key), to.get(&key))
            && a != b
        {
            name.clone_from(b);
        }
    }
}

impl Document {
    /// Wendet nur die Änderung von `from` nach `to` an ([`Snapshot::carry_labels`]): kein
    /// Nachrechnen, der Marker und eine laufende Bearbeitung bleiben. `false`, wenn sich auch das
    /// Modell unterscheidet; dann ändert sich nichts.
    pub fn apply_labels(&mut self, from: &Snapshot, to: &Snapshot) -> Result<bool, FeatureError> {
        if !from.differs_only_in_labels(to) {
            return Ok(false);
        }
        let mut s = self.snapshot();
        s.carry_labels(from, to);
        let old: Vec<(String, FeatureKind)> = self
            .features
            .iter()
            .map(|f| (f.name.clone(), f.kind.clone()))
            .collect();
        for (f, new) in self.features.iter_mut().zip(&s.features) {
            f.name.clone_from(&new.name);
            f.kind.clone_from(&new.kind);
        }
        self.edits += 1;
        match self.restore(s) {
            Ok(_) => Ok(true),
            Err(e) => {
                for (f, (name, kind)) in self.features.iter_mut().zip(old) {
                    f.name = name;
                    f.kind = kind;
                }
                Err(e)
            }
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let used = self.used_meshes();
        let used_shapes = self.used_step_shapes();
        let used_images = self.used_images();
        Snapshot {
            features: self
                .features
                .iter()
                .map(|f| SnapshotFeature {
                    id: f.id,
                    name: f.name.clone(),
                    suppressed: f.suppressed,
                    kind: f.kind.clone(),
                    formulas: f.formulas.clone(),
                    body_keys: self.stored_body_keys(f),
                })
                .collect(),
            marker: self.marker,
            next_id: self.next_id,
            meshes: self
                .meshes
                .iter()
                .filter(|(id, _)| used.contains(id))
                .map(|(id, m)| (*id, Arc::clone(m)))
                .collect(),
            step_shapes: self
                .step_shapes
                .iter()
                .filter(|(id, _)| used_shapes.contains(id))
                .map(|(id, s)| (*id, Arc::clone(s)))
                .collect(),
            images: self
                .images
                .iter()
                .filter(|(id, _)| used_images.contains(id))
                .map(|(id, i)| (*id, Arc::clone(i)))
                .collect(),
            drawings: self.drawings.clone(),
            next_drawing: self.next_drawing,
            project_info: self.project_info.clone(),
            parts_overrides: self.parts_overrides.clone(),
            materials: self.materials.clone(),
            appearances: self.appearances.clone(),
            visibility: self.pruned_visibility(self.visibility.clone()),
            sketch_display: self.pruned_sketch_display(self.sketch_display.clone()),
            sketch_groups: self.sketch_groups.clone(),
            timeline_groups: self.timeline_groups.clone(),
            selection_sets: self.selection_sets.clone(),
            views: self.views.clone(),
            plugin_sections: self.plugin_sections.clone(),
            parameters: self.parameters.clone(),
            next_param: self.next_param,
            dropped_rollbacks: 0,
            dissolved_patterns: 0,
        }
    }

    /// Baut ein Dokument aus einem Snapshot und berechnet es einmal. Prüft Ids, Namen, Marker,
    /// Netze und Verweise; ungültige Zahlen führen erst bei der Berechnung zu
    /// einem Fehlerstatus am betroffenen Feature (kein Panic, kein Abbruch des Ladens).
    pub fn from_snapshot(s: Snapshot, chord_tolerance: f64) -> Result<Document, FeatureError> {
        Document::from_snapshot_with(s, chord_tolerance, false)
    }

    /// Wie [`Document::from_snapshot`]; mit `defer_compound_builds` stellt schon diese erste
    /// Berechnung den Bau von Verbund-Körpern zurück ([`Document::set_defer_compound_builds`]):
    /// Das Programm baut sie danach im Hintergrund ([`Document::pending_compound_builds`]).
    pub fn from_snapshot_with(
        s: Snapshot,
        chord_tolerance: f64,
        defer_compound_builds: bool,
    ) -> Result<Document, FeatureError> {
        let compound = crate::plugin_bodies::CompoundBuilds {
            defer: defer_compound_builds,
            ..Default::default()
        };
        let mut doc = Document::build(
            s,
            chord_tolerance,
            &BTreeMap::new(),
            1,
            HashMap::new(),
            compound,
            None,
        )?;
        doc.edits = 0;
        doc.drawing_edits = 0;
        doc.section_edits = 0;
        Ok(doc)
    }

    /// Übernimmt den Zustand eines Bildes (Rückgängig/Wiederholen). Stimmt das Modell mit dem
    /// Dokument überein ([`Snapshot::same_model`]), werden nur Zeichnungen, Projektangaben und
    /// Stücklistentexte ersetzt (geprüft wie beim Laden, ohne Neuberechnung,
    /// [`RestoreKind::Annotations`]); sonst wird wie beim Laden gebaut und gerechnet
    /// ([`RestoreKind::Full`]), wobei Netze, die als derselbe `Arc` schon im Dokument liegen,
    /// nicht erneut geprüft werden.
    ///
    /// Die Änderungszähler steigen immer weiter (nie zurück auf 0 oder auf einen früheren Wert),
    /// damit Zwischenspeicher, die an [`Document::edit_count`] oder
    /// [`Document::model_edit_count`] hängen, nie ein altes Ergebnis zeigen:
    /// [`Document::edit_count`] steigt in beiden Fällen, [`Document::model_edit_count`] nur beim
    /// vollen Weg. Auch Feature-Versionen und Netz-Kennungen werden nicht wiederverwendet.
    ///
    /// Ein Bild mit einem NaN-Parameter ist nie gleich mit sich selbst und nimmt deshalb immer
    /// den vollen Weg (sicher, nur langsamer). Der volle Weg verwirft Netze, auf die kein
    /// Feature verweist (sie stehen nicht im Bild); eine solche `MeshId` gilt danach nicht mehr.
    ///
    /// Bei Fehler bleibt `self` unverändert.
    pub fn restore(&mut self, s: Snapshot) -> Result<RestoreKind, FeatureError> {
        if self.snapshot().same_model(&s) {
            if let Some(p) = &s.project_info {
                validate_project_info(p).map_err(|e| {
                    FeatureError::InvalidInput(tr!(
                        "feature-snap-project-info",
                        detail = e.to_string()
                    ))
                })?;
            }
            crate::parts::check_overrides(&s.parts_overrides)?;
            crate::materials::check_materials(&s.materials)?;
            crate::appearances::check_appearances(&s.appearances, &s.materials)?;
            Document::check_snapshot_groups(&s)?;
            Document::check_snapshot_timeline_groups(&s)?;
            s.selection_sets.check()?;
            s.views.check()?;
            crate::plugin_sections::check_limits(&s.plugin_sections)?;
            // Als letzte Prüfung: `set_drawings` ändert das Dokument erst, wenn alles stimmt.
            self.set_drawings(s.drawings, s.next_drawing)?;
            self.project_info = s.project_info;
            self.parts_overrides = s.parts_overrides;
            self.materials = s.materials;
            self.appearances = s.appearances;
            // Die Gruppen zuerst: Die Isolierung behält nur vorhandene Gruppen.
            self.sketch_groups = s.sketch_groups;
            self.visibility = self.pruned_visibility(s.visibility);
            self.sketch_display = self.pruned_sketch_display(s.sketch_display);
            self.timeline_groups = s.timeline_groups;
            self.selection_sets = s.selection_sets;
            self.views = s.views;
            self.plugin_sections = s.plugin_sections;
            self.drawing_edits += 1;
            return Ok(RestoreKind::Annotations);
        }
        // Die berechneten Skizzen gehen als Rückfall für den letzten Stand mit (Ruling T17-1):
        // Eine verlorene Projektion bleibt so an ihrer zuletzt nachgeführten Lage.
        // Dazu die noch nicht wieder gerechneten Rückfälle eines früheren Neubaus.
        let mut carry: HashMap<FeatureId, Sketch> = self.carried_sketches.clone();
        carry.extend(
            self.features
                .iter()
                .filter_map(|f| Some((f.id, f.result.as_ref()?.sketch.clone()?))),
        );
        // Fertige Verbund-Körper gehen mit (gleiche Kennung, gleiche Anleitung): Rückgängig und
        // Wiederholen bauen nur, was sich an einem Verbund geändert hat.
        let compound = self.carried_compounds();
        let mut doc = Document::build(
            s,
            self.chord_tolerance,
            &self.meshes,
            self.next_version,
            carry,
            compound,
            Some(self),
        )?;
        doc.edits = self.edits + 1;
        doc.drawing_edits = self.drawing_edits + 1;
        // Der Zähler der Abschnitte läuft weiter (auch er darf nie zu einem früheren Wert zurück).
        doc.section_edits = self.section_edits;
        doc.next_mesh = doc.next_mesh.max(self.next_mesh);
        doc.next_step_shape = doc.next_step_shape.max(self.next_step_shape);
        doc.next_image = doc.next_image.max(self.next_image);
        *self = doc;
        Ok(RestoreKind::Full)
    }

    /// Gibt Schritten, die in `earlier` mit demselben Inhalt stehen, dessen Version und Ergebnis.
    /// Ob es noch gilt, entscheidet danach die Neuberechnung wie nach jeder Änderung am Schlüssel
    /// der Eingaben ([`Document::cache_key`]): Eine Version steht nie für zwei Inhalte, ein Ergebnis
    /// aus anderen Eingaben passt also nicht.
    fn carry_results(&mut self, earlier: &Document) {
        // Gleiche Kennung heißt gleiches Netz bzw. gleiche STEP-Form; sonst gilt nichts mehr.
        fn agree<K: Ord, V>(a: &BTreeMap<K, Arc<V>>, b: &BTreeMap<K, Arc<V>>) -> bool {
            a.iter()
                .all(|(k, v)| b.get(k).is_none_or(|w| Arc::ptr_eq(v, w)))
        }
        if !agree(&self.meshes, &earlier.meshes) || !agree(&self.step_shapes, &earlier.step_shapes)
        {
            return;
        }
        let same_parameters = self.parameters == earlier.parameters;
        let old: HashMap<FeatureId, &Feature> =
            earlier.features.iter().map(|f| (f.id, f)).collect();
        for f in &mut self.features {
            let Some(o) = old.get(&f.id).filter(|o| o.issue.is_none()) else {
                continue;
            };
            let free = same_parameters || !crate::formulas::has_formulas(&f.kind, &f.formulas);
            if free && o.kind == f.kind && o.formulas == f.formulas {
                f.version = o.version;
                f.result = o.result.clone();
                f.failed = o.failed.clone();
            }
        }
    }

    /// Baut und berechnet ein Dokument aus einem Snapshot. Netze, die als derselbe `Arc` in
    /// `known` liegen, gelten als geprüft; Versionen beginnen bei `first_version`. `carry`: die
    /// Ergebnis-Skizzen vor dem Neubau je Feature, Rückfall für die erste Berechnung
    /// ([`Document::carried_sketches`]). `earlier`: das Dokument vor dem Neubau, dessen Ergebnisse
    /// unveränderte Schritte behalten.
    fn build(
        s: Snapshot,
        chord_tolerance: f64,
        known: &BTreeMap<MeshId, Arc<ExchangeMesh>>,
        first_version: u64,
        carry: HashMap<FeatureId, Sketch>,
        compound: crate::plugin_bodies::CompoundBuilds,
        earlier: Option<&Document>,
    ) -> Result<Document, FeatureError> {
        let bad = |m: String| FeatureError::InvalidInput(m);
        // Ab 2³² beginnen die Kennungen der Kopien.
        if FeatureId(s.next_id).copy_number().is_some() {
            return Err(bad(tr!("feature-snap-id-counter")));
        }
        Document::check_snapshot_groups(&s)?;
        Document::check_snapshot_timeline_groups(&s)?;
        s.selection_sets.check()?;
        s.views.check()?;
        if s.marker > s.features.len() {
            return Err(bad(tr!("feature-snap-marker")));
        }
        // Parametertabelle vor den Features: Kennungen, dann die ganze Tabelle.
        if s.next_param == 0 || s.next_param == u64::MAX {
            return Err(bad(tr!("feature-snap-param-counter")));
        }
        let mut seen_params = std::collections::HashSet::with_capacity(s.parameters.len());
        for p in &s.parameters {
            if p.id.0 == 0 || p.id.0 >= s.next_param {
                return Err(bad(tr!("feature-snap-param-id")));
            }
            if !seen_params.insert(p.id) {
                return Err(bad(tr!("feature-snap-param-id-twice")));
            }
        }
        let param_values = check_table(&s.parameters).map_err(|m| {
            FeatureError::InvalidInput(tr!("feature-snap-param-table", detail = m.to_string()))
        })?;
        let mut seen = std::collections::HashSet::with_capacity(s.features.len());
        let mut doc = Document::with_options(chord_tolerance);
        doc.next_version = first_version.max(1);
        doc.parameters = s.parameters;
        doc.param_values = param_values;
        doc.next_param = s.next_param;
        for f in s.features.iter() {
            if f.id.0 == 0 || f.id.0 >= s.next_id {
                return Err(bad(tr!("feature-snap-feature-id")));
            }
            if !seen.insert(f.id) {
                return Err(bad(tr!("feature-snap-feature-id-twice")));
            }
            if f.name.trim().is_empty() {
                return Err(bad(tr!("feature-snap-feature-name")));
            }
            // Formeln an Feldern, die die Art nicht hat: Bild kaputt. Eine kaputte Formel selbst
            // lädt dagegen; das Feature zeigt dann den Fehlerstatus (Spec §4a.7, P3).
            check_keys(&f.kind, &f.formulas)
                .map_err(|_| bad(tr!("feature-snap-no-formula", name = f.name.to_string())))?;
        }
        for (id, mesh) in &s.meshes {
            if id.0 == 0 {
                return Err(bad(tr!("feature-snap-mesh-id")));
            }
            if known.values().any(|k| Arc::ptr_eq(k, mesh)) {
                continue;
            }
            MESH_VALIDATIONS.with(|c| c.set(c.get() + 1));
            mesh.validate().map_err(|e| {
                FeatureError::InvalidInput(tr!(
                    "feature-snap-mesh",
                    id = id.0.to_string(),
                    detail = e.to_string()
                ))
            })?;
        }
        doc.next_mesh = match s.meshes.last_key_value() {
            Some((id, _)) => {
                id.0.checked_add(1)
                    .ok_or_else(|| bad(tr!("feature-snap-mesh-id")))?
            }
            None => 1,
        };
        doc.meshes = s.meshes;
        // STEP-Formen werden übernommen, nicht gebaut: Gebaut wird beim Rechnen über
        // `StepShape::solid` (ein schon gebautes `Arc` baut nie neu). Ein unlesbarer Text gibt
        // nur dem STEP-Körper den Fehlerstatus (P14), das Laden geht weiter.
        if s.step_shapes.contains_key(&StepShapeId(0)) {
            return Err(bad(tr!("feature-snap-step-id")));
        }
        doc.next_step_shape = match s.step_shapes.last_key_value() {
            Some((id, _)) => {
                id.0.checked_add(1)
                    .ok_or_else(|| bad(tr!("feature-snap-step-id")))?
            }
            None => 1,
        };
        doc.step_shapes = s.step_shapes;
        // Bilder werden übernommen, nicht entschlüsselt (das macht die Ansicht); Maße und Bytes
        // prüft schon der Leser der Datei. Hier nur die Kennungen.
        if s.images.contains_key(&ImageId(0)) {
            return Err(bad(tr!("feature-snap-image-id")));
        }
        doc.next_image = match s.images.last_key_value() {
            Some((id, _)) => {
                id.0.checked_add(1)
                    .ok_or_else(|| bad(tr!("feature-snap-image-id")))?
            }
            None => 1,
        };
        doc.images = s.images;
        for mut f in s.features {
            // Skizzenformeln an Abhängigkeiten, die keine haben können (gelöscht, anzeigend,
            // kein Maß), entfallen beim Laden still (milder Ladeweg wie bei P3).
            crate::formulas::prune_sketch(&mut f.kind);
            let version = doc.bump();
            doc.features.push(Feature {
                id: f.id,
                name: f.name,
                suppressed: f.suppressed,
                kind: f.kind,
                status: FeatureStatus::NotComputed,
                version,
                result: None,
                failed: None,
                formulas: f.formulas,
                issue: None,
                warning: None,
                body_keys: f.body_keys,
            });
        }
        for idx in 0..doc.features.len() {
            doc.check_references(&doc.features[idx].kind, idx)?;
        }
        if let Some(earlier) = earlier {
            doc.carry_results(earlier);
        }
        doc.set_drawings(s.drawings, s.next_drawing)?;
        if let Some(p) = &s.project_info {
            validate_project_info(p)
                .map_err(|e| bad(tr!("feature-snap-project-info", detail = e.to_string())))?;
        }
        doc.project_info = s.project_info;
        crate::parts::check_overrides(&s.parts_overrides)?;
        crate::materials::check_materials(&s.materials)?;
        crate::appearances::check_appearances(&s.appearances, &s.materials)?;
        doc.parts_overrides = s.parts_overrides;
        doc.materials = s.materials;
        doc.appearances = s.appearances;
        // Die Gruppen zuerst: Die Isolierung behält nur vorhandene Gruppen.
        doc.sketch_groups = s.sketch_groups;
        doc.visibility = doc.pruned_visibility(s.visibility);
        doc.sketch_display = doc.pruned_sketch_display(s.sketch_display);
        doc.timeline_groups = s.timeline_groups;
        doc.selection_sets = s.selection_sets;
        doc.views = s.views;
        crate::plugin_sections::check_limits(&s.plugin_sections)?;
        doc.plugin_sections = s.plugin_sections;
        doc.marker = s.marker;
        doc.next_id = s.next_id;
        doc.carried_sketches = carry;
        doc.compound_builds = compound;
        doc.recompute_features(None);
        // Gerechnete Skizzen haben ihren Eintrag schon abgegeben (`store`); es bleiben nur die
        // ohne Ergebnis (hinter dem Marker, zurückgerollt), bis sie wieder gerechnet werden.
        let features = &doc.features;
        doc.carried_sketches.retain(|id, _| {
            features
                .iter()
                .any(|f| f.id == *id && f.result.as_ref().is_none_or(|r| r.sketch.is_none()))
        });
        Ok(doc)
    }
}
