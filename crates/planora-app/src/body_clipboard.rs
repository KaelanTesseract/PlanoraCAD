//! Körper kopieren, einfügen und entfernen (TP 9 E1). Strg+C merkt sich die gewählten Körper,
//! Strg+V legt sofort den Schritt „Körper kopieren/einfügen“ an (Messung O13), „Entfernen“ je
//! Körper einen Schritt „Körper entfernen-<Name>“ (E1, E3). Netz-Körper nehmen daran nicht teil.

use planora_drawing::BodyKey;
use planora_feature::{BodyRef, FeatureKind, FeatureStatus, Formulas};
use planora_i18n::tr;

use crate::commands::need_body;
use crate::state::{AppState, BodyKind, mesh_locked_hint, status_message};

impl AppState {
    /// Die gewählten Körper ([`AppState::body_selection`]) ohne Netz-Körper.
    pub fn selected_body_refs(&self) -> Vec<BodyRef> {
        self.body_selection()
            .into_iter()
            .map(|j| &self.bodies[j])
            .filter(|b| b.kind != BodyKind::Mesh)
            .map(|b| b.source)
            .collect()
    }

    /// Grund, warum „Entfernen“ und „Kopieren“ gerade keinen Körper haben; sonst `None`.
    pub fn body_command_blocked(&self) -> Option<String> {
        if !self.selected_body_refs().is_empty() {
            None
        } else if self.body_selection().is_empty() {
            Some(need_body())
        } else {
            Some(mesh_locked_hint())
        }
    }

    /// „Entfernen“ für die gewählten Körper: je Körper ein Schritt, zusammen ein
    /// Rückgängig-Schritt. Bei einem Fehler bleibt das Dokument unverändert.
    pub fn remove_bodies(&mut self) -> Result<(), String> {
        if let Some(why) = self.body_command_blocked() {
            return self.fail(why);
        }
        let bodies = self.selected_body_refs();
        self.remove_body_refs(&bodies)
    }

    /// Wie [`AppState::remove_bodies`] für die Körper `bodies`. Eine Bearbeitung und eine offene
    /// Skizze enden vorher.
    pub(crate) fn remove_body_refs(&mut self, bodies: &[BodyRef]) -> Result<(), String> {
        let bodies = self.leave_edit_with(bodies)?;
        self.try_close_sketch()?;
        let before = self.document.snapshot();
        for body in bodies {
            let name = self.document.removal_name(body);
            let kind = FeatureKind::RemoveBody { body };
            if let Err(e) = self.add_checked_named(name, kind, Formulas::new()) {
                // Schon entfernte Körper kommen zurück; das Bild von eben passt immer.
                let _ = self.document.restore(before);
                self.refresh();
                return self.fail(e);
            }
        }
        self.refresh();
        Ok(())
    }

    /// „Kopieren“: merkt sich die gewählten Körper und liefert ihre Zahl. Ohne einen passenden
    /// Körper (0) bleibt die Zwischenablage, wie sie ist.
    pub fn copy_bodies(&mut self) -> usize {
        let keys: Vec<BodyKey> = self
            .selected_body_refs()
            .into_iter()
            .map(|r| self.document.body_key(r))
            .collect();
        let count = keys.len();
        if count > 0 {
            self.body_clipboard = keys;
        }
        count
    }

    /// Liegen kopierte Körper in der Zwischenablage?
    pub fn can_paste_bodies(&self) -> bool {
        !self.body_clipboard.is_empty()
    }

    /// „Einfügen“: ein Schritt „Körper kopieren/einfügen“ für alle kopierten Körper, die es noch
    /// gibt, in ihrem jetzigen Stand; wählt die Kopien und liefert sie. Leer (und ohne Schritt),
    /// wenn nichts kopiert ist oder keiner der Körper mehr da ist.
    pub fn paste_bodies(&mut self) -> Result<Vec<BodyRef>, String> {
        if self.body_clipboard.is_empty() {
            return Ok(Vec::new());
        }
        if self.paste_is_void() {
            return Ok(Vec::new());
        }
        self.leave_edit()?;
        self.try_close_sketch()?;
        let bodies = self.visible_with_keys(&self.body_clipboard);
        if bodies.is_empty() {
            let doc = &self.document;
            // Kommt der Körper erst hinter dem Marker, oder ist sein Schritt unterdrückt?
            let later = |k: &BodyKey| {
                doc.index_of(planora_feature::FeatureId(k.feature))
                    .is_some_and(|i| i >= doc.marker())
            };
            let exists = self.copied_at_end() || self.body_clipboard.iter().any(later);
            self.info = Some(if exists {
                tr!("body-paste-not-here")
            } else {
                tr!("body-paste-gone")
            });
            return Ok(Vec::new());
        }
        let before = self.document.snapshot();
        let copies = match self.add_copy_step(&bodies) {
            Ok(copies) => copies,
            Err(e) => {
                let _ = self.document.restore(before);
                self.refresh();
                return self.fail(e);
            }
        };
        self.count_name(&tr!("feature-label-copy-bodies"));
        self.refresh();
        self.choose_bodies(&copies);
        Ok(copies)
    }

    /// Steht am Ende des Verlaufs noch einer der kopierten Körper (auch ein unterdrückter)?
    fn copied_at_end(&self) -> bool {
        let doc = &self.document;
        // Während einer Bearbeitung wirkt ein „Entfernen“ hinter ihr noch nicht, danach wieder.
        let end = self.edit_marker.map_or(doc.marker(), |e| e.m0);
        let removed = |r: &BodyRef| {
            let mut steps = doc.features().iter().take(end).filter(|f| !f.suppressed);
            steps.any(|f| matches!(&f.kind, FeatureKind::RemoveBody { body } if body == r))
        };
        let ends = doc.body_ends();
        let open = ends.open().iter().filter(|r| !removed(r));
        let mut keys = open.map(|r| doc.body_key(*r));
        keys.any(|k| self.body_clipboard.contains(&k))
    }

    /// Gäbe „Einfügen“ nach der laufenden Bearbeitung nichts? Dann sagt es das gleich, und die
    /// Bearbeitung läuft weiter.
    pub(crate) fn paste_is_void(&mut self) -> bool {
        let void = self.edit_marker.is_some() && !self.copied_at_end();
        if void {
            self.info = Some(tr!("body-paste-gone"));
        }
        void
    }

    /// Legt den Schritt „Körper kopieren/einfügen“ für `bodies` an und liefert die Kopien. Bei
    /// einem Fehler stellt der Aufrufer das Bild von vorher wieder her; Namenszähler, Körperliste
    /// und Auswahl sind ebenso seine Sache.
    pub(crate) fn add_copy_step(&mut self, bodies: &[BodyRef]) -> Result<Vec<BodyRef>, String> {
        let name = self.next_name(&tr!("feature-label-copy-bodies"));
        let added = self.document.add_body_copy(name, bodies);
        let id = added.map_err(|e| e.to_string())?;
        match self.document.feature(id).map(|f| f.status.clone()) {
            Some(FeatureStatus::Ok) => Ok((0..bodies.len())
                .map(|index| BodyRef { feature: id, index })
                .collect()),
            status => Err(status_message(status)),
        }
    }

    /// Wählt genau die Körper `bodies` ganz.
    pub(crate) fn choose_bodies(&mut self, bodies: &[BodyRef]) {
        let picked = bodies.iter().filter_map(|r| self.body_index(*r)).collect();
        self.set_selection(None);
        self.selected_feature = None;
        self.set_body_selection(picked);
        self.rebuild_scene();
    }

    /// Die sichtbaren Körper zu den Kennungen `keys`, in deren Reihenfolge; fehlende entfallen.
    pub(crate) fn visible_with_keys(&self, keys: &[BodyKey]) -> Vec<BodyRef> {
        let visible: Vec<(BodyKey, BodyRef)> = self
            .document
            .visible_bodies()
            .iter()
            .map(|v| (self.document.body_key(v.body), v.body))
            .collect();
        keys.iter()
            .filter_map(|k| visible.iter().find(|(key, _)| key == k))
            .map(|(_, r)| *r)
            .collect()
    }
}
