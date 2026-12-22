//! Auswählbar/Nicht auswählbar (TP 8 Etappe 3, Spec §8).
//!
//! Gesperrte Körper, Skizzen, Konstruktionsobjekte und BKS stehen in `Visibility::locked` (Snapshot,
//! Datei, Rückgängig); Leinwände haben dafür ihren eigenen Schalter `selectable`, Grundebenen
//! lassen sich nicht sperren. Gesperrtes ist in der Ansicht für jede Wahl durchsichtig: Klick,
//! Hover, Fenster, Freihand, Malen und die Wahlfelder der Dialoge gehen auf das Nächste dahinter
//! ([`AppState::pick_with_in`], [`crate::window_select::find`]). Browser und Auswahlsätze wählen
//! es weiter. Gezeichnet wird es unverändert (Tiefenprüfung, verdeckte Kanten).

use crate::state::AppState;
use planora_drawing::BodyKey;
use planora_feature::{FeatureId, FeatureKind};
use planora_i18n::tr;
use planora_render::Pick;
use std::collections::BTreeSet;

/// Lässt sich das Feature über `Visibility::locked` sperren (Skizze, Konstruktionsobjekt,
/// Benutzerkoordinatensystem)? Leinwände nicht: Sie benutzen ihren Schalter `selectable`.
pub(crate) fn lockable(kind: &FeatureKind) -> bool {
    matches!(
        kind,
        FeatureKind::Sketch(_)
            | FeatureKind::Plane(_)
            | FeatureKind::Axis(_)
            | FeatureKind::Point(_)
            | FeatureKind::Ucs(_)
    )
}

impl AppState {
    /// Ist der Körper `j` (Index in `bodies`) gesperrt („Nicht auswählbar“)?
    pub fn is_body_locked(&self, j: usize) -> bool {
        let locked = &self.document.visibility().locked.bodies;
        !locked.is_empty() && self.body_key_of(j).is_some_and(|k| locked.contains(&k))
    }

    /// Ist das Feature `id` gesperrt? Skizzen und Konstruktionsobjekte über `locked`, Leinwände
    /// über ihren Schalter `selectable`.
    pub fn is_feature_locked(&self, id: FeatureId) -> bool {
        if self.document.visibility().locked.features.contains(&id) {
            return true;
        }
        matches!(
            self.document.feature(id).map(|f| &f.kind),
            Some(FeatureKind::Canvas(c)) if !c.selectable
        )
    }

    /// Ist der Körper `j` in der Ansicht wählbar (eingeblendet und nicht gesperrt)?
    pub(crate) fn is_body_pickable(&self, j: usize) -> bool {
        !self.is_body_hidden(j) && !self.is_body_locked(j)
    }

    /// Gehört `p` zu etwas Gesperrtem? Fläche, Kante, Ecke und ganzer Körper über den Körper;
    /// Skizzenkurven und -punkte über ihre Skizze; Ebenen, Achsen, Punkte über `locked`;
    /// Leinwände über `selectable`; Grundebenen nie.
    pub fn is_pick_locked(&self, p: &Pick) -> bool {
        match *p {
            Pick::Face(f) => self.is_body_locked(f.body),
            Pick::Edge(e) => self.is_body_locked(e.body),
            Pick::Vertex { body, .. } | Pick::Body(body) => self.is_body_locked(body),
            Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. } => {
                self.is_feature_locked(sketch)
            }
            Pick::Plane(id) | Pick::Axis(id) | Pick::Point(id) | Pick::Canvas(id) => {
                self.is_feature_locked(id)
            }
            // Die Kinder eines BKS (Ursprung, Achsen, Ebenen) haben keine eigene Sperre: Sie
            // folgen ihrem BKS (nicht gemessen, wie ihre Augen nur mit dem BKS wirken).
            Pick::Ucs(id) | Pick::UcsPart(id, _) => self.is_feature_locked(id),
            Pick::OriginPlane(_) => false,
        }
    }

    /// Worauf „Auswählbar/Nicht auswählbar“ wirkt: die Körper der Auswahl (auch über Flächen,
    /// Kanten und Ecken) und die im Browser oder in der Ansicht gewählten Skizzen,
    /// Konstruktionsobjekte und Leinwände. Grundebenen fallen weg.
    pub fn selectable_targets(&self) -> (Vec<usize>, Vec<FeatureId>) {
        let mut bodies = self.body_selection();
        let mut features: Vec<FeatureId> = Vec::new();
        let add = |id: FeatureId, list: &mut Vec<FeatureId>| {
            if !list.contains(&id) {
                list.push(id);
            }
        };
        for p in self.selection.items() {
            match *p {
                Pick::Face(_) | Pick::Edge(_) | Pick::Vertex { .. } | Pick::Body(_) => {}
                Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. } => {
                    add(sketch, &mut features)
                }
                Pick::Plane(id)
                | Pick::Axis(id)
                | Pick::Point(id)
                | Pick::Ucs(id)
                | Pick::Canvas(id) => add(id, &mut features),
                // Kinder eines BKS lassen sich wie Grundebenen nicht für sich sperren.
                Pick::UcsPart(..) | Pick::OriginPlane(_) => {}
            }
        }
        // Im Browser gewählte Skizze oder Konstruktionsobjekt (ohne Element in der Auswahl).
        if let Some(id) = self.selected_feature
            && self
                .document
                .feature(id)
                .is_some_and(|f| lockable(&f.kind) || matches!(f.kind, FeatureKind::Canvas(_)))
        {
            add(id, &mut features);
        }
        bodies.retain(|&j| j < self.bodies.len());
        (bodies, features)
    }

    /// Sind alle Ziele `(bodies, features)` auswählbar? `None` ohne sperrbares Ziel. Das Häkchen
    /// im Menü zeigt „auswählbar“, solange nicht alle Ziele gesperrt sind.
    pub fn targets_selectable(&self, bodies: &[usize], features: &[FeatureId]) -> Option<bool> {
        let (keys, feats, canvases) = self.lock_targets(bodies, features);
        if keys.is_empty() && feats.is_empty() && canvases.is_empty() {
            return None;
        }
        let all_locked = keys
            .iter()
            .all(|k| self.document.visibility().locked.bodies.contains(k))
            && feats.iter().all(|id| self.is_feature_locked(*id))
            && canvases.iter().all(|id| self.is_feature_locked(*id));
        Some(!all_locked)
    }

    /// Die sperrbaren Ziele: Körperschlüssel, Skizzen und Konstruktionsobjekte, Leinwände.
    fn lock_targets(
        &self,
        bodies: &[usize],
        features: &[FeatureId],
    ) -> (BTreeSet<BodyKey>, BTreeSet<FeatureId>, BTreeSet<FeatureId>) {
        let keys = bodies.iter().filter_map(|&j| self.body_key_of(j)).collect();
        let mut feats = BTreeSet::new();
        let mut canvases = BTreeSet::new();
        for &id in features {
            match self.document.feature(id).map(|f| &f.kind) {
                Some(FeatureKind::Canvas(_)) => {
                    canvases.insert(id);
                }
                Some(k) if lockable(k) => {
                    feats.insert(id);
                }
                _ => {}
            }
        }
        (keys, feats, canvases)
    }

    /// Fusion „Auswählbar/Nicht auswählbar“ für die Elemente `targets`: Fläche, Kante und Ecke
    /// stehen für ihren Körper, Skizzenkurven und -punkte für ihre Skizze; Grundebenen fallen
    /// weg. Ein Rückgängig-Schritt, das Modell bleibt unverändert.
    pub fn toggle_selectable(&mut self, targets: &[Pick]) {
        let mut bodies: Vec<usize> = Vec::new();
        let mut features: Vec<FeatureId> = Vec::new();
        for p in targets {
            match *p {
                Pick::Face(f) => bodies.push(f.body),
                Pick::Edge(e) => bodies.push(e.body),
                Pick::Vertex { body, .. } | Pick::Body(body) => bodies.push(body),
                Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. } => {
                    features.push(sketch)
                }
                Pick::Plane(id)
                | Pick::Axis(id)
                | Pick::Point(id)
                | Pick::Ucs(id)
                | Pick::Canvas(id) => features.push(id),
                Pick::UcsPart(..) | Pick::OriginPlane(_) => {}
            }
        }
        self.toggle_selectable_items(&bodies, &features);
    }

    /// Wie [`Self::toggle_selectable`] für Körper (Indizes in `bodies`) und Features: Sind alle
    /// gesperrt, werden alle wieder auswählbar, sonst werden alle gesperrt. Leinwände schalten
    /// ihren eigenen Schalter `selectable` und kommen nie in `locked`. Ein Rückgängig-Schritt
    /// (beides im selben Bild); ohne sperrbares Ziel geschieht nichts.
    pub fn toggle_selectable_items(&mut self, bodies: &[usize], features: &[FeatureId]) {
        let Some(selectable) = self.targets_selectable(bodies, features) else {
            return;
        };
        let lock = selectable;
        let (keys, feats, canvases) = self.lock_targets(bodies, features);
        // Alles oder nichts: Erst prüfen, ob die Leinwände sich umschalten lassen (nicht bei
        // offener Skizze, wie „Leinwand bearbeiten“); sonst bleibt alles, wie es war.
        let canvases: Vec<FeatureId> = canvases
            .into_iter()
            .filter(|id| self.canvas_selectable(*id) == Some(lock))
            .collect();
        if !canvases.is_empty()
            && let Some(why) = self.canvas_lock()
        {
            let _: Result<(), String> = self.fail(why);
            return;
        }
        let mut v = self.document.visibility().clone();
        for k in keys {
            if lock {
                v.locked.bodies.insert(k);
            } else {
                v.locked.bodies.remove(&k);
            }
        }
        for id in feats {
            if lock {
                v.locked.features.insert(id);
            } else {
                v.locked.features.remove(&id);
            }
        }
        // Leinwände zuerst; schlägt eine fehl, werden die schon umgeschalteten zurückgesetzt
        // und die Sperre der übrigen nicht übernommen.
        let mut done: Vec<FeatureId> = Vec::new();
        for id in canvases {
            if let Err(e) = self.set_canvas_selectable(id, !lock) {
                for d in done {
                    let _ = self.set_canvas_selectable(d, lock);
                }
                let _: Result<(), String> = self.fail(e);
                return;
            }
            done.push(id);
        }
        // Leinwand (Feature) und Sperre (Sichtbarkeit) ändern das Dokument im selben Bild: Der
        // Arbeitsbereich legt dafür genau einen Rückgängig-Schritt mit diesem Namen an.
        if !done.is_empty() {
            self.undo_label_hint = Some(|| tr!("action-toggle-selectable"));
        }
        self.apply_visibility_named(v, || tr!("action-toggle-selectable"));
        // Der Fang der offenen 3D-Skizze folgt der Sperre.
        self.refresh_body_vertices();
        // Ein gesperrtes Element unter dem Zeiger leuchtet nicht weiter.
        if self.hover.is_some_and(|h| self.is_pick_locked(&h)) {
            self.set_hover(None);
        }
        if self
            .canvas_hover
            .is_some_and(|id| self.is_feature_locked(id))
        {
            self.canvas_hover = None;
        }
    }

    /// Der Schalter „Auswählbar“ der Leinwand `id`; `None` für andere Features.
    fn canvas_selectable(&self, id: FeatureId) -> Option<bool> {
        match self.document.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Canvas(c)) => Some(c.selectable),
            _ => None,
        }
    }

    /// Setzt den Schalter „Auswählbar“ der Leinwand `id` (wie im Fenster „Leinwand bearbeiten“).
    /// Die Sperre bei offener Skizze prüft der Aufrufer; `Err` mit der Meldung, wenn das Dokument
    /// die Änderung ablehnt.
    fn set_canvas_selectable(&mut self, id: FeatureId, on: bool) -> Result<(), String> {
        let mut c = match self.document.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Canvas(old)) if old.selectable != on => old.clone(),
            _ => return Ok(()),
        };
        c.selectable = on;
        let formulas = self
            .document
            .feature(id)
            .map(|x| x.formulas().clone())
            .unwrap_or_default();
        self.document
            .update_with_formulas(id, |k| *k = FeatureKind::Canvas(c), formulas)
            .map_err(|e| tr!("edit-rejected", error = e.to_string()))?;
        self.refresh();
        Ok(())
    }
}

/// Warum „Auswählbar/Nicht auswählbar“ gerade nicht geht (`None`: es geht): alte Version,
/// Zeichnung, nichts Sperrbares gewählt. Für Befehlskatalog und Menüs.
pub fn selectable_block(state: &AppState, read_only: bool, in_drawing: bool) -> Option<String> {
    let (bodies, features) = state.selectable_targets();
    if read_only {
        Some(tr!("shell-old-version-readonly"))
    } else if in_drawing {
        Some(tr!("catalog-not-in-drawing"))
    } else if state.targets_selectable(&bodies, &features).is_none() {
        Some(crate::commands::need_selection())
    } else {
        None
    }
}
