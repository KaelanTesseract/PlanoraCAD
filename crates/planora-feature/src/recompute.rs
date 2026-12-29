//! Neuberechnung der Zeitleiste mit Zwischenspeicher (Versionen statt Hashes, Entscheidung F3),
//! Änderungsoperationen und Sichtbarkeit der Körper.

use crate::compute::{Computed, compute_feature};
use crate::error::FeatureError;
use crate::formulas::Formulas;
use crate::model::{
    BodyRef, Document, Failed, Feature, FeatureId, FeatureKind, FeatureResult, FeatureStatus,
    SketchPlane,
};
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_sketch::Sketch;
use std::sync::atomic::AtomicBool;

/// Welche Features eine Neuberechnung berechnet und welche sie übernommen hat.
///
/// `reused` enthält auch Features, deren Fehler aus dem letzten Lauf übernommen wurde (gleiche
/// Eingaben wie beim Fehlschlag): Sie haben dann den Status `Error` und kein Ergebnis.
#[derive(Clone, Debug, Default)]
pub struct RecomputeReport {
    pub computed: Vec<FeatureId>,
    pub reused: Vec<FeatureId>,
    /// Features, deren Bau die Abbruchmarke beendet hat (auch in `computed`): Status
    /// „Berechnung abgebrochen“, nicht als Fehlschlag gemerkt.
    pub cancelled: Vec<FeatureId>,
    /// Verbund-Körper, deren Bau zurückgestellt ist ([`Document::set_defer_compound_builds`]);
    /// das Neuberechnen endete vor dem ersten von ihnen.
    pub deferred: Vec<FeatureId>,
}

/// Ein sichtbarer Körper mit Verweis, Geometrie und Anzeigename.
#[derive(Clone, Debug)]
pub struct VisibleBody<'a> {
    pub body: BodyRef,
    pub solid: &'a Solid,
    pub name: String,
}

/// Grund, aus dem ein Feature wegen eines Eingangsfeatures nicht berechnet wird.
enum Blocked {
    Skipped(String),
    Error(FeatureError),
}

thread_local! {
    static RECOMPUTE_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Wie oft eine Neuberechnung in diesem Thread wirklich gelaufen ist (für Prüfungen: Ein Schritt
/// mit vielen Körpern rechnet das Dokument einmal neu, nicht je Körper).
#[doc(hidden)]
pub fn recompute_runs() -> u64 {
    RECOMPUTE_RUNS.with(std::cell::Cell::get)
}

impl Document {
    /// Fügt ein Feature am Rückrollmarker ein und berechnet neu. Alle Verweise müssen auf
    /// Features vor der Einfügestelle zeigen; sonst bleibt das Dokument unverändert.
    pub fn add_feature(
        &mut self,
        name: impl Into<String>,
        kind: FeatureKind,
    ) -> Result<FeatureId, FeatureError> {
        self.add_feature_with_formulas(name, kind, Formulas::new())
    }

    /// Fügt das geprüfte Feature am Marker ein, zählt eine Änderung und berechnet neu.
    pub(crate) fn insert_feature(
        &mut self,
        name: String,
        kind: FeatureKind,
        formulas: Formulas,
    ) -> Result<FeatureId, FeatureError> {
        let id = FeatureId(self.next_id);
        let next_id = self
            .next_id
            .checked_add(1)
            // Darüber stehen die Kennungen der Kopien.
            .filter(|n| FeatureId(*n).copy_number().is_none())
            .ok_or_else(|| FeatureError::InvalidInput(tr!("feature-feature-ids-used")))?;
        self.next_id = next_id;
        let version = self.bump();
        // Steht der Marker vor dem Ende, hängen Verbraucher dahinter auf den neuen Stand um
        // (Spec §4.3); das gehört zum selben Schritt (ein Rückgängig, `edits` steigt einmal).
        let behind = self.marker < self.features.len();
        let at = self.marker;
        // Gruppenpflege nach den Nachbarn der Einfügestelle, vor dem Einfügen bestimmt.
        self.join_group_between(at, id);
        self.features.insert(
            self.marker,
            Feature {
                id,
                name,
                suppressed: false,
                kind,
                status: FeatureStatus::NotComputed,
                version,
                result: None,
                failed: None,
                formulas,
                issue: None,
                warning: None,
                body_keys: Vec::new(),
            },
        );
        if behind {
            self.rewire_consumers(at);
        }
        self.marker += 1;
        self.edits += 1;
        self.recompute_and_rewire(id);
        Ok(id)
    }

    /// Berechnet neu, nachdem `id` eingefügt oder bearbeitet wurde. Eine Extrusion oder Drehung
    /// mit Operation weiß erst nach ihrer Rechnung, welche Körper sie verbraucht; darum hängen
    /// die Bezüge dahinter mitten in dieser Rechnung um (Spec TP 5c §6), bevor ein späterer
    /// Schritt rechnet. So sieht keiner einen Zwischenstand, und es bleibt ein Schritt.
    pub(crate) fn recompute_and_rewire(&mut self, id: FeatureId) -> RecomputeReport {
        self.rewire_after = Some(id);
        let report = self.recompute();
        self.rewire_after = None;
        report
    }

    /// Unterdrückt ein Feature oder hebt die Unterdrückung auf und berechnet neu.
    pub fn set_suppressed(&mut self, id: FeatureId, suppressed: bool) -> Result<(), FeatureError> {
        self.set_suppressed_with_report(id, suppressed).map(|_| ())
    }

    /// Wie [`Document::set_suppressed`], liefert den Bericht der Neuberechnung. Hat das
    /// Feature den Zustand schon, ändert sich nichts (keine neue Version, keine Neuberechnung,
    /// leerer Bericht).
    pub fn set_suppressed_with_report(
        &mut self,
        id: FeatureId,
        suppressed: bool,
    ) -> Result<RecomputeReport, FeatureError> {
        let idx = self.index_of(id).ok_or(FeatureError::UnknownFeature)?;
        if self.features[idx].suppressed == suppressed {
            return Ok(RecomputeReport::default());
        }
        let version = self.bump();
        let f = &mut self.features[idx];
        f.suppressed = suppressed;
        f.version = version;
        self.edits += 1;
        Ok(self.recompute())
    }

    /// Unterdrückt mehrere Features oder hebt die Unterdrückung auf: eine Neuberechnung, ein
    /// Zähler. Nur Features mit anderem Zustand bekommen eine neue Version; ist nichts zu tun,
    /// ändert sich nichts (leerer Bericht). Eine unbekannte Id ist ein Fehler ohne Änderung.
    pub fn set_suppressed_many(
        &mut self,
        ids: &[FeatureId],
        suppressed: bool,
    ) -> Result<RecomputeReport, FeatureError> {
        let mut idxs = Vec::with_capacity(ids.len());
        for id in ids {
            let idx = self.index_of(*id).ok_or(FeatureError::UnknownFeature)?;
            if self.features[idx].suppressed != suppressed && !idxs.contains(&idx) {
                idxs.push(idx);
            }
        }
        if idxs.is_empty() {
            return Ok(RecomputeReport::default());
        }
        for idx in idxs {
            let version = self.bump();
            let f = &mut self.features[idx];
            f.suppressed = suppressed;
            f.version = version;
        }
        self.edits += 1;
        Ok(self.recompute())
    }

    /// Setzt den Rückrollmarker auf `n` (Anzahl der aktiven Features) und berechnet neu.
    pub fn set_marker(&mut self, n: usize) -> Result<(), FeatureError> {
        self.set_marker_with_report(n).map(|_| ())
    }

    /// Wie [`Document::set_marker`], liefert den Bericht der Neuberechnung.
    pub fn set_marker_with_report(&mut self, n: usize) -> Result<RecomputeReport, FeatureError> {
        if n > self.features.len() {
            return Err(FeatureError::InvalidInput(tr!(
                "feature-marker-max",
                n = self.features.len().to_string()
            )));
        }
        if n != self.marker {
            self.marker = n;
            self.edits += 1;
        }
        Ok(self.recompute())
    }

    /// Berechnet alle aktiven Features (vor dem Marker), deren
    /// Eingaben sich geändert haben.
    pub fn recompute(&mut self) -> RecomputeReport {
        self.recompute_cancellable(None)
    }

    /// Wie [`Document::recompute`], mit Abbruchmarke für das Bauen von Verbund-Körpern. Ein
    /// abgebrochenes Feature bekommt den Status „Berechnung abgebrochen“ (Fehler) und steht in
    /// [`RecomputeReport::cancelled`]; was davon abhängt, rechnet wie nach einem Fehler weiter.
    /// Der Abbruch wird nicht als Fehlschlag gemerkt: Das nächste Neuberechnen baut wieder.
    pub fn recompute_cancellable(&mut self, cancel: Option<&AtomicBool>) -> RecomputeReport {
        if self.defer_recompute {
            return RecomputeReport::default();
        }
        let report = self.recompute_features(cancel);
        self.name_placed_copies();
        self.sync_parts_sheets();
        report
    }

    /// Wie [`Document::recompute`], ohne die Stücklistenblätter abzugleichen (Laden ändert nichts).
    /// Zuerst schreibt der Auswertungsdurchgang die Formelwerte in die Felder (P1).
    pub(crate) fn recompute_features(&mut self, cancel: Option<&AtomicBool>) -> RecomputeReport {
        RECOMPUTE_RUNS.with(|c| c.set(c.get() + 1));
        if let Some(report) = crate::ahead::adopt(self) {
            return report;
        }
        let recording = crate::ahead::begin(self);
        self.apply_formula_pass();
        self.compound_builds.pending.clear();
        let mut report = RecomputeReport::default();
        for idx in 0..self.features.len() {
            let id = self.features[idx].id;
            if idx >= self.marker {
                // Hinter dem Marker: Das Ergebnis bleibt, damit das Zurückholen des Markers billig
                // ist.
                self.features[idx].status = FeatureStatus::NotComputed;
                continue;
            }
            if self.features[idx].suppressed {
                self.features[idx].status = FeatureStatus::Suppressed;
                self.features[idx].result = None;
                continue;
            }
            if let Some(issue) = &self.features[idx].issue {
                // Formelfehler: nicht rechnen, Fehlerstatus mit der Meldung der Formel.
                let status = FeatureStatus::Error(issue.message().to_string());
                let f = &mut self.features[idx];
                if f.status == status {
                    report.reused.push(id);
                } else {
                    report.computed.push(id);
                }
                f.status = status;
                f.result = None;
                f.failed = None;
                continue;
            }
            match self.blocked_by_dependency(idx) {
                Some(Blocked::Skipped(why)) => {
                    self.features[idx].status = FeatureStatus::Skipped(why);
                    self.features[idx].result = None;
                    continue;
                }
                Some(Blocked::Error(e)) => {
                    self.features[idx].status = FeatureStatus::Error(e.to_string());
                    self.features[idx].result = None;
                    continue;
                }
                None => {}
            }
            // Körperbezüge folgen ihrer Kennung, wenn eine Extrusion mit Operation ihre Plätze neu
            // verteilt hat (Spec §6.1); geht das nicht, Fehler statt eines anderen Körpers.
            if let Err(e) = self.follow_body_keys(idx) {
                let message = e.to_string();
                let f = &mut self.features[idx];
                if f.status != FeatureStatus::Error(message.clone()) {
                    report.computed.push(id);
                } else {
                    report.reused.push(id);
                }
                f.status = FeatureStatus::Error(message);
                f.result = None;
                f.failed = None;
                continue;
            }
            let visible = self.visible_at(idx);
            let key = self.cache_key(idx, &visible);
            if self.features[idx]
                .result
                .as_ref()
                .is_some_and(|r| r.key == key)
            {
                self.features[idx].status = FeatureStatus::Ok;
                self.remember_body_keys(idx);
                report.reused.push(id);
                continue;
            }
            let failed_before = self.features[idx]
                .failed
                .as_ref()
                .filter(|f| f.key == key)
                .map(|f| f.message.clone());
            if let Some(message) = failed_before {
                // gleiche Eingaben wie beim letzten Fehlschlag: Fehler übernehmen
                self.features[idx].status = FeatureStatus::Error(message);
                self.features[idx].result = None;
                report.reused.push(id);
                continue;
            }
            if self.compound_builds.defer && self.needs_compound_build(idx) {
                // Ein langer Bau: Hier endet die Rechnung, das Programm baut im Hintergrund.
                report.deferred = self.defer_compounds_from(idx);
                break;
            }
            let computed = crate::ahead::cancelled()
                .and_then(|()| compute_feature(self, idx, &visible, cancel));
            match computed {
                Ok(computed) => {
                    let result_version = self.bump();
                    self.store(idx, computed, key, result_version);
                    self.features[idx].status = FeatureStatus::Ok;
                    self.features[idx].failed = None;
                    self.remember_body_keys(idx);
                    if self.rewire_after == Some(id) {
                        self.rewire_combined_consumers(idx);
                    }
                }
                Err(FeatureError::Cancelled) => {
                    // Kein Eintrag in `failed`: gleiche Eingaben rechnen beim nächsten Mal neu.
                    let f = &mut self.features[idx];
                    f.result = None;
                    f.status = FeatureStatus::Error(FeatureError::Cancelled.to_string());
                    f.failed = None;
                    report.cancelled.push(id);
                }
                Err(e) => {
                    let message = e.to_string();
                    let f = &mut self.features[idx];
                    f.result = None;
                    f.status = FeatureStatus::Error(message.clone());
                    f.failed = Some(Failed {
                        key,
                        message,
                        hole: match e {
                            FeatureError::Hole(fault, detail) => Some((fault, detail)),
                            _ => None,
                        },
                    });
                }
            }
            report.computed.push(id);
        }
        if report.deferred.is_empty() {
            // Vorbau und Abbrüche gelten genau für eine vollständige Rechnung.
            self.compound_builds.prebuilt.clear();
            self.compound_builds.cancelled.clear();
        }
        // Warnungen gelten nur für berechnete Features (Ergebnis übernommen oder neu).
        for f in &mut self.features {
            f.warning = match (&f.status, &f.result) {
                (FeatureStatus::Ok, Some(r)) => r.warning.clone(),
                _ => None,
            };
        }
        crate::ahead::finish(recording, self, &report);
        report
    }

    /// Stellt die Rechnung ab `idx` zurück (dort steht ein Verbund, der gebaut werden muss): Die
    /// Features ab hier bleiben ungerechnet, ihre alten Ergebnisse unangetastet. Liefert alle
    /// aktiven Verbund-Körper ab `idx`, die gebaut werden müssten, und merkt sie sich.
    fn defer_compounds_from(&mut self, idx: usize) -> Vec<FeatureId> {
        let mut pending = Vec::new();
        for j in idx..self.features.len() {
            let f = &self.features[j];
            let active = j < self.marker && !f.suppressed && f.issue.is_none();
            let current = f
                .result
                .as_ref()
                .is_some_and(|r| r.key == self.cache_key(j, &[]));
            if active && (j == idx || !current) && self.needs_compound_build(j) {
                pending.push(f.id);
            }
        }
        for f in &mut self.features[idx..] {
            if f.status != FeatureStatus::Suppressed {
                f.status = FeatureStatus::NotComputed;
            }
        }
        self.compound_builds.pending = pending.clone();
        pending
    }

    /// Sichtbare Körper in der Reihenfolge der Zeitleiste (Ergebnisse von Verschieben und
    /// Booleschen Operationen stehen an der Stelle ihrer Eingangskörper).
    pub fn visible_bodies(&self) -> Vec<VisibleBody<'_>> {
        self.visible_bodies_at(self.features.len())
    }

    /// Die Körper, die unmittelbar vor dem Feature `id` sichtbar sind (in derselben Ordnung wie
    /// [`Document::visible_bodies`]). Für ein unbekanntes Feature eine leere Liste.
    pub fn visible_bodies_before(&self, id: FeatureId) -> Vec<VisibleBody<'_>> {
        match self.index_of(id) {
            Some(idx) => self.visible_bodies_at(idx),
            None => Vec::new(),
        }
    }

    /// Sichtbare Körper vor dem Index `end` mit Geometrie und Anzeigenamen.
    fn visible_bodies_at(&self, end: usize) -> Vec<VisibleBody<'_>> {
        self.visible_at(end)
            .into_iter()
            .filter_map(|r| {
                let f = self.feature(r.feature)?;
                let bodies = &f.result.as_ref()?.bodies;
                let solid = bodies.get(r.index)?;
                let name = if bodies.len() > 1 {
                    format!("{} {}", f.name, r.index + 1)
                } else {
                    f.name.clone()
                };
                Some(VisibleBody {
                    body: r,
                    solid,
                    name,
                })
            })
            .collect()
    }

    /// Ergebniskörper eines Features, unabhängig von seiner Sichtbarkeit.
    pub fn body(&self, r: BodyRef) -> Option<&Solid> {
        self.feature(r.feature)?
            .result
            .as_ref()?
            .bodies
            .get(r.index)
    }

    /// Berechnete Skizze eines Skizzen-Features (aufgelöste Ebene, nachgeführte Kantenkopien).
    pub fn sketch_of(&self, id: FeatureId) -> Option<&Sketch> {
        self.feature(id)?.result.as_ref()?.sketch.as_ref()
    }

    /// Spielt die Zeitleiste bis vor `end` nach und liefert die dann sichtbaren Körper in der
    /// Reihenfolge ihres Entstehens. Das Ergebnis eines Verschiebens oder einer Booleschen
    /// Operation nimmt die Stelle des vordersten Eingangskörpers ein, damit die Körperliste der
    /// Oberfläche beim Bearbeiten nicht umsortiert wird.
    pub(crate) fn visible_at(&self, end: usize) -> Vec<BodyRef> {
        let mut visible: Vec<BodyRef> = Vec::new();
        for f in &self.features[..end.min(self.features.len())] {
            if f.status != FeatureStatus::Ok {
                continue;
            }
            let Some(result) = &f.result else { continue };
            let produced = (0..result.bodies.len()).map(|index| BodyRef {
                feature: f.id,
                index,
            });
            let used = self.consumed_by(f.id);
            let consumed = |r: &BodyRef| used.contains(r);
            // Die erste verbrauchte Stelle bleibt beim Entfernen gleich (nur Spätere fallen weg).
            let at = visible.iter().position(consumed).unwrap_or(visible.len());
            visible.retain(|r| !consumed(r));
            let at = at.min(visible.len());
            visible.splice(at..at, produced);
        }
        visible
    }

    /// Liest das Feature die sichtbaren Körper (und nicht nur seine Eingangsfeatures)?
    pub(crate) fn reads_visible(kind: &FeatureKind) -> bool {
        match kind {
            FeatureKind::Boolean { .. }
            | FeatureKind::Move { .. }
            | FeatureKind::MoveBodies(_)
            | FeatureKind::ScaleBodies(_)
            | FeatureKind::CopyBodies(_)
            | FeatureKind::Pattern(_)
            | FeatureKind::Mirror(_)
            | FeatureKind::RemoveBody { .. }
            | FeatureKind::Verrunden { .. }
            | FeatureKind::Hole(_)
            | FeatureKind::Shell(_)
            | FeatureKind::OffsetFaces(_)
            | FeatureKind::Thread(_)
            | FeatureKind::MoveFaces(_)
            | FeatureKind::ReplaceFaces(_)
            | FeatureKind::Taper(_)
            | FeatureKind::Combine(_)
            | FeatureKind::SplitBody(_)
            | FeatureKind::SplitFace(_)
            | FeatureKind::SilhouetteSplit(_) => true,
            FeatureKind::Sketch(s) => {
                matches!(s.plane, SketchPlane::OnFace(_)) || !s.copies.is_empty()
            }
            FeatureKind::Plane(p) => p.reads_bodies(),
            FeatureKind::Axis(a) => a.reads_bodies(),
            FeatureKind::Point(p) => p.reads_bodies(),
            FeatureKind::Ucs(u) => u.reads_bodies(),
            FeatureKind::Canvas(c) => matches!(c.base, crate::canvas::CanvasBase::Face(_)),
            // Mit Optionen (Operation, Start „Objekt“, „Auf Objekt“, „Alle“) oder mit Flächen bzw.
            // Kurven als Profil liest die Extrusion vorhandene Körper; ändert sich einer, muss
            // sie neu rechnen (auch bei „Neuer Körper“). Alte Extrusionen ohne Optionen mit
            // Skizzenprofil lesen keine Körper und bleiben unberührt.
            FeatureKind::Extrude {
                profiles, options, ..
            } => {
                options.is_some()
                    || matches!(
                        profiles,
                        crate::model::ProfileSel::Faces(_) | crate::model::ProfileSel::Curves(_)
                    )
            }
            // Die Drehung liest mit Optionen (Achse „Auf Objekt“, Operation, beteiligte Körper)
            // oder mit Flächen als Profil vorhandene Körper.
            FeatureKind::Revolve {
                profiles, options, ..
            } => {
                options.is_some()
                    || matches!(
                        profiles,
                        crate::model::ProfileSel::Faces(_) | crate::model::ProfileSel::Curves(_)
                    )
            }
            _ => false,
        }
    }

    /// Ergebnisstand des Features `id` (0: kein Ergebnis); ändert sich, wenn sich seine Körper
    /// ändern.
    pub fn result_version(&self, id: FeatureId) -> u64 {
        self.feature(id)
            .and_then(|f| f.result.as_ref())
            .map_or(0, |r| r.result_version)
    }

    /// Schlüssel der Eingaben: eigene Version, Ergebnisstände der Eingangsfeatures und bei
    /// lesenden Features die Ergebnisstände aller sichtbaren Körper. Schwache Bezüge
    /// ([`FeatureKind::weak_dependencies`]) zählen mit ihrem Ergebnisstand, wenn die Quelle vor
    /// dem Feature steht; gelöscht oder dahinter geschoben zählt 0 (verlorener Bezug).
    pub(crate) fn cache_key(&self, idx: usize, visible: &[BodyRef]) -> Vec<u64> {
        let f = &self.features[idx];
        let mut key = vec![f.version];
        key.extend(
            f.kind
                .dependencies()
                .into_iter()
                .map(|d| self.result_version(d)),
        );
        key.extend(
            f.kind
                .weak_dependencies()
                .into_iter()
                .map(|id| match self.index_of(id) {
                    Some(i) if i < idx => self.result_version(id),
                    _ => 0,
                }),
        );
        if Self::reads_visible(&f.kind) {
            key.extend(visible.iter().map(|r| self.result_version(r.feature)));
        }
        // Lose Verweise (Quellskizzen, Spec 10) mit ihrem Ergebnisstand, nur wenn sie vor der
        // Skizze stehen; gelöscht oder dahinter geschoben zählt 0 (verlorener Bezug).
        if let FeatureKind::Sketch(s) = &f.kind {
            for c in &s.copies {
                key.extend(c.source.loose_origins().into_iter().map(
                    |id| match self.index_of(id) {
                        Some(i) if i < idx => self.result_version(id),
                        _ => 0,
                    },
                ));
            }
        }
        key
    }

    /// Hält ein unterdrücktes, fehlerhaftes oder übersprungenes Eingangsfeature `dep` das
    /// Feature `kind` an? `dep` ist ein harter Bezug ([`FeatureKind::dependencies`]); bei Skizzen
    /// ist das nur die Herkunft der Skizzenebene (Fläche, Konstruktionsebene, BKS). Die Herkunft
    /// einer Projektion ist ein schwacher Bezug und kommt hier nicht an: Fehlt sie, steht sie
    /// dahinter, ist sie unterdrückt oder fehlerhaft, ergibt das beim Nachführen einen
    /// verlorenen Bezug (Warnung, Skizzen 11a A5), keinen Stillstand.
    fn blocks(kind: &FeatureKind, dep: FeatureId) -> bool {
        match kind {
            FeatureKind::Sketch(s) => match &s.plane {
                SketchPlane::Standard(_) => false,
                SketchPlane::OnFace(r) => FeatureId(r.origin) == dep,
                SketchPlane::OnPlane(id) | SketchPlane::OnUcs(id, _) => id.owner() == dep,
            },
            // Eine verlorene Trägerfläche ist eine Warnung (die Leinwand bleibt an ihrer letzten
            // Lage), kein Stillstand; eine Konstruktions- oder Kinderebene hält sie an wie eine
            // Skizze.
            FeatureKind::Canvas(c) => {
                use crate::canvas::CanvasBase;
                matches!(c.base, CanvasBase::Plane(id) | CanvasBase::Ucs(id, _) if id.owner() == dep)
            }
            _ => true,
        }
    }

    /// Prüft die harten Eingangsfeatures von `idx` auf Unterdrückung, Fehler und Lage (schwache
    /// Bezüge siehe [`Document::blocks`]).
    fn blocked_by_dependency(&self, idx: usize) -> Option<Blocked> {
        let kind = &self.features[idx].kind;
        for dep in kind.dependencies() {
            let Some(di) = self.index_of(dep) else {
                return Some(Blocked::Error(FeatureError::UnknownFeature));
            };
            if di >= idx {
                return Some(Blocked::Error(FeatureError::ForwardReference));
            }
            if !Self::blocks(kind, dep) {
                continue;
            }
            let d = &self.features[di];
            if d.suppressed {
                return Some(Blocked::Skipped(tr!(
                    "feature-dep-suppressed",
                    name = d.name.to_string()
                )));
            }
            match d.status {
                FeatureStatus::Error(_) => {
                    return Some(Blocked::Skipped(tr!(
                        "feature-dep-error",
                        name = d.name.to_string()
                    )));
                }
                FeatureStatus::Skipped(_) => {
                    return Some(Blocked::Skipped(tr!(
                        "feature-dep-skipped",
                        name = d.name.to_string()
                    )));
                }
                _ => {}
            }
        }
        None
    }

    /// Speichert ein neues Ergebnis und schreibt aktualisierte Hinweispunkte ohne
    /// Versionsänderung in die Definition zurück.
    fn store(&mut self, idx: usize, computed: Computed, key: Vec<u64>, result_version: u64) {
        let Computed {
            bodies,
            sketch,
            hints,
            warning,
            locked,
            lost,
            plane,
            extent,
            axis,
            point,
            placed,
            ucs,
            canvas,
            canvas_face,
            participants,
            absorbed,
            joined,
            heirs,
            piece_keys,
            piece_sources,
            threads,
        } = computed;
        // Der Rückfall nach einem vollen Neubau gilt bis zur ersten Berechnung (Ruling T17-1).
        let id = self.features[idx].id;
        self.carried_sketches.remove(&id);
        let f = &mut self.features[idx];
        f.result = Some(FeatureResult {
            bodies,
            sketch,
            result_version,
            key,
            warning,
            lost,
            locked,
            plane,
            extent,
            axis,
            point,
            placed,
            ucs,
            canvas,
            participants,
            absorbed,
            joined,
            heirs,
            piece_keys,
            piece_sources,
            threads,
        });
        if let (Some(h), FeatureKind::Sketch(sf)) = (hints, &mut f.kind) {
            sf.plane = h.plane;
            sf.copies = h.copies;
        }
        if let FeatureKind::Canvas(cf) = &mut f.kind {
            if let Some(face) = canvas_face {
                cf.base = crate::canvas::CanvasBase::Face(face);
            }
            // Letzte Lage des Trägers für verlorene Flächen (auch nach Rückgängig und Laden).
            cf.last_base = f.result.as_ref().and_then(|r| r.canvas).or(cf.last_base);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::model::{BodyRef, Document, FeatureKind, FeatureStatus, SketchFeature, SketchPlane};
    use crate::refs::FaceRef;
    use planora_kernel::face_probe_point;
    use planora_math::{DVec2, DVec3, Frame, Tolerance};
    use planora_sketch::Sketch;

    /// Versatz des absichtlich falschen Hinweispunkts in Millimetern (deutlich größer als jede
    /// Toleranz, aber auf derselben Fläche auflösbar, weil die Marke eindeutig ist).
    const HINT_OFFSET: f64 = 3.0;

    #[test]
    fn hints_are_written_back_after_a_resolution_without_a_new_version() {
        let mut d = Document::new();
        let a = d
            .add_feature(
                "A",
                FeatureKind::Box {
                    size: DVec3::new(20.0, 20.0, 5.0),
                    origin: DVec3::ZERO,
                },
            )
            .unwrap();
        let tol = Tolerance::default();
        let solid = d
            .body(BodyRef {
                feature: a,
                index: 0,
            })
            .unwrap();
        let (top, _) = solid
            .faces
            .iter()
            .find(|(f, _)| {
                planora_sketch::plane_of_face(solid, *f)
                    .is_some_and(|fr| fr.z.z > 0.5 && fr.origin.z > 4.0)
            })
            .unwrap();
        let probe = face_probe_point(solid, top, &tol).unwrap();
        let mut face = FaceRef::from_face(solid, top, &tol).unwrap();
        face.hint += DVec3::new(HINT_OFFSET, -HINT_OFFSET, 0.0);
        let mut sk = Sketch::new(Frame::WORLD, "S", tol);
        sk.add_rectangle(DVec2::ZERO, DVec2::new(2.0, 2.0)).unwrap();
        let s = d
            .add_feature(
                "S",
                FeatureKind::Sketch(SketchFeature {
                    sketch: sk,
                    plane: SketchPlane::OnFace(face),
                    copies: vec![],
                    formulas: Default::default(),
                    text_formulas: Default::default(),
                }),
            )
            .unwrap();
        let f = d.feature(s).unwrap();
        assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
        let version = f.version;
        let FeatureKind::Sketch(sf) = &f.kind else {
            panic!("keine Skizze")
        };
        let SketchPlane::OnFace(written) = &sf.plane else {
            panic!("Ebene verloren")
        };
        assert_eq!(
            written.hint, probe,
            "Hinweispunkt = Prüfpunkt der gefundenen Fläche"
        );
        let again = d.recompute();
        assert!(again.computed.is_empty(), "{:?}", again.computed);
        assert_eq!(d.feature(s).unwrap().version, version, "keine neue Version");
    }

    #[test]
    fn setting_the_current_suppression_state_keeps_the_version() {
        let mut d = Document::new();
        let a = d
            .add_feature(
                "A",
                FeatureKind::Box {
                    size: DVec3::ONE,
                    origin: DVec3::ZERO,
                },
            )
            .unwrap();
        let (version, next) = (d.feature(a).unwrap().version, d.next_version);
        d.set_suppressed(a, false).unwrap();
        assert_eq!(d.feature(a).unwrap().version, version);
        assert_eq!(d.next_version, next, "nichts wurde neu berechnet");
    }
}

/// Abbruch beim Neuberechnen ohne Befehl (Plug-in-Schnittstelle 1.1, Task 13).
#[cfg(test)]
mod cancel_tests {
    use crate::model::{Document, FeatureId, FeatureStatus};
    use crate::plugin_bodies::{NewPluginBody, NewRecipe, PluginBodyOp};
    use planora_compound::{
        CompoundRecipe, Copies, Direction, Shape, ShapeStep, Step, StepOp,
        cancel_after_steps_for_tests,
    };
    use planora_kernel::{Profile, ProfileLoop};
    use planora_math::{DVec2, DVec3, Frame};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn quader(key: &str, op: StepOp, z: f64, a: f64, b: f64, tiefe: f64) -> Step {
        Step::Shape(ShapeStep {
            key: key.into(),
            op,
            shape: Shape::Extrude {
                frame: Frame {
                    origin: DVec3::new(0.0, 0.0, z),
                    ..Frame::WORLD
                },
                profile: Profile {
                    outer: ProfileLoop::rectangle(DVec2::new(a, a), DVec2::new(b, b)),
                    holes: vec![],
                },
                depth: tiefe,
                direction: Direction::OneSide,
                taper_deg: 0.0,
            },
            copies: Copies::Once,
        })
    }

    /// Dokument mit einem Verbund (Block mit Tasche, zwei Schritte).
    fn dokument() -> (Document, FeatureId) {
        let mut d = Document::new();
        let id = FeatureId(d.next_id());
        let recipe = CompoundRecipe {
            steps: vec![
                quader("block", StepOp::New, 0.0, 0.0, 40.0, 20.0),
                quader("tasche", StepOp::Cut, 5.0, 5.0, 35.0, 20.0),
            ],
        };
        let op = PluginBodyOp::Insert {
            id,
            name: "Verbund".into(),
            body: NewPluginBody {
                recipe: NewRecipe::Compound(recipe),
                color: None,
                folder: None,
                note: None,
                params: Arc::from(&b"{}"[..]),
                probe: None,
            },
        };
        d.apply_plugin_bodies("a", "Alpha", vec![op]).unwrap();
        (d, id)
    }

    #[test]
    fn abbruch_ohne_befehl_gibt_status_und_der_naechste_lauf_baut_wieder() {
        let (mut d, id) = dokument();
        let idx = d.features.iter().position(|f| f.id == id).unwrap();
        // Wie nach dem Laden: kein Ergebnis, der Körper muss gebaut werden.
        d.features[idx].result = None;
        let cancel = AtomicBool::new(false);
        let report = {
            let _hook = cancel_after_steps_for_tests(1);
            d.recompute_cancellable(Some(&cancel))
        };
        assert!(cancel.load(Ordering::Relaxed));
        assert_eq!(report.cancelled, vec![id]);
        let f = &d.features[idx];
        assert_eq!(
            f.status,
            FeatureStatus::Error(crate::FeatureError::Cancelled.to_string())
        );
        assert!(f.result.is_none(), "kein halber Körper");
        assert!(
            f.failed.is_none(),
            "ein Abbruch ist kein gemerkter Fehlschlag"
        );
        assert!(d.bodies_of_creator(id).is_empty());
        d.check_invariants().unwrap();
        // Ein späteres Neuberechnen (ohne Abbruch) baut den Körper wieder.
        let report = d.recompute();
        assert!(report.computed.contains(&id) && report.cancelled.is_empty());
        assert_eq!(d.features[idx].status, FeatureStatus::Ok);
        assert_eq!(d.bodies_of_creator(id).len(), 1);
    }
}
