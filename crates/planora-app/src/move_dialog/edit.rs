//! Teil „Bearbeiten“ von „Verschieben/Kopieren“: Das Fenster öffnet mit einem fertigen Schritt,
//! nennt verlorene Körper und Bezüge und ändert den Schritt an seiner Stelle.

use planora_feature::{
    BodyMove, BodyRef, FeatureId, FeatureKind, FieldKey, Formulas, Motion, Space,
};
use planora_math::{DMat4, DVec3};

use super::{
    MoveDialog, MoveDirection, MoveField, MoveMemory, MoveSlot, MoveType, Number, frame_at, moves,
    unit_of,
};
use crate::formula_field::stored_text;
use crate::msg::Msg;
use crate::plane_dialog::{is_later, solids};
use crate::state::AppState;

/// Der bearbeitete Schritt, wie er beim Öffnen war.
#[derive(Clone, Debug)]
pub(super) struct Editing {
    pub(super) id: FeatureId,
    pub(super) name: String,
    /// Stand des Schritts: Hat er sich inzwischen geändert, wird nicht übernommen.
    pub(super) version: u64,
    /// Gespeicherte freie Bewegung und ihre Matrix. Kommt nichts dazu, gilt wieder genau sie.
    pub(super) free: Option<(Motion, DMat4)>,
    /// Ausdrücklich gewählte Körper; ihre gemerkte Kennung zählt nicht mehr.
    pub(super) repicked: Vec<BodyRef>,
}

impl MoveDialog {
    /// Fenster „Bearbeiten“ für den Schritt „Verschieben“ `id` (alt oder neu); `None` für andere
    /// Schritte, auch „Ausrichten“. Die Ansicht muss den Stand direkt vor dem Schritt zeigen
    /// ([`AppState::begin_edit_marker`]). Bei der freien Verschiebung stehen die Felder auf 0,
    /// Neues kommt zur gespeicherten Lage dazu (O11).
    pub fn edit(state: &AppState, id: FeatureId) -> Option<MoveDialog> {
        let f = state.document.feature(id)?;
        let (bodies, motion) = match &f.kind {
            FeatureKind::MoveBodies(m) if !matches!(m.motion, Motion::Align { .. }) => {
                (m.bodies.clone(), m.motion.clone())
            }
            FeatureKind::Move { body, delta } => {
                let motion = Motion::Translate {
                    space: Space::Component,
                    delta: *delta,
                };
                (vec![*body], motion)
            }
            _ => return None,
        };
        let mut d = MoveDialog::empty(MoveMemory::default());
        d.bodies = bodies;
        d.editing = Some(Editing {
            id,
            name: f.name.clone(),
            version: f.version(),
            free: None,
            repicked: Vec::new(),
        });
        d.load_motion(state, motion, f.formulas());
        d.triad = d.fresh_triad();
        d.place_pivot(state);
        d.advance();
        if let Some(slot) = d.lost_slot(state).map(|(slot, _)| slot) {
            d.active = slot;
        }
        Some(d)
    }

    /// Füllt Typ, Bezüge und Zahlen aus der gespeicherten Bewegung.
    fn load_motion(&mut self, state: &AppState, motion: Motion, formulas: &Formulas) {
        use FieldKey::{Abstand, Winkel, X, Y, Z};
        let xyz = |p: DVec3| vec![(X, p.x), (Y, p.y), (Z, p.z)];
        let mut numbers = Vec::new();
        self.kind = match motion {
            Motion::Free {
                rotation,
                translation,
            } => {
                let matrix = Motion::Free {
                    rotation,
                    translation,
                }
                .matrix(&state.document, &[], &state.kernel.tolerance)
                .unwrap_or(DMat4::IDENTITY);
                if let Some(e) = &mut self.editing {
                    e.free = Some((motion, matrix));
                }
                MoveType::Free
            }
            Motion::Translate { space, delta } => {
                self.direction = match space {
                    Space::Component => MoveDirection::Component,
                    Space::Design => MoveDirection::Design,
                };
                numbers = xyz(delta);
                MoveType::Translate
            }
            Motion::Along { dir, distance } => {
                self.direction = MoveDirection::Pick;
                self.dir = Some(dir);
                numbers = vec![(Abstand, distance)];
                MoveType::Translate
            }
            Motion::Rotate { axis, angle_deg } => {
                self.axis = Some(axis);
                numbers = vec![(Winkel, angle_deg)];
                MoveType::Rotate
            }
            Motion::PointToPoint { from, to } => {
                self.from = Some(from);
                self.to = Some(to);
                MoveType::PointToPoint
            }
            Motion::PointToPosition {
                point,
                space,
                position,
            } => {
                self.point = Some(point);
                self.space = space;
                numbers = xyz(position);
                MoveType::PointToPosition
            }
            // „Ausrichten“ hat eigene Felder; [`MoveDialog::edit`] weist es vorher ab.
            Motion::Align { .. } => return,
        };
        let scope = state.document.param_scope();
        for (key, value) in numbers {
            let formula = formulas.get(&key).cloned();
            let text = stored_text(value, formula.as_deref(), unit_of(key), &scope);
            let number = Number {
                text,
                value,
                formula,
            };
            self.numbers.insert(key, number);
        }
    }

    /// Der bearbeitete Schritt (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Lage, zu der die Felder der freien Verschiebung dazukommen: beim Bearbeiten die gespeicherte
    /// (O11), sonst Ruhe.
    pub(super) fn base(&self) -> DMat4 {
        let free = self.editing.as_ref().and_then(|e| e.free.as_ref());
        match free {
            Some((_, matrix)) if self.kind == MoveType::Free => *matrix,
            _ => DMat4::IDENTITY,
        }
    }

    /// Beim Bearbeiten zählt nur, was im Verlauf vor dem Schritt steht.
    pub(super) fn check_earlier(&self, state: &AppState, motion: Motion) -> Result<(), Msg> {
        let deps = motion.dependencies();
        if deps.iter().any(|id| is_later(state, self.editing(), *id)) {
            return Err(crate::msg!("move-later-geometry"));
        }
        Ok(())
    }

    /// Meint der Bezug `body` keinen Körper mehr? Beim Bearbeiten auch dann, wenn an seinem Platz
    /// inzwischen ein anderer liegt als bei der letzten Berechnung des Schritts.
    pub(super) fn body_lost(&self, state: &AppState, body: BodyRef) -> bool {
        let other = |e: &Editing| {
            let doc = &state.document;
            let known = doc.remembered_body_key(e.id, body);
            !e.repicked.contains(&body) && known.is_some_and(|k| k != doc.body_key(body))
        };
        state.body_index(body).is_none() || self.editing.as_ref().is_some_and(other)
    }

    /// Das erste gefüllte Bezugsfeld des Typs, dessen Bezug sich nicht (mehr) bestimmen lässt, und
    /// der Grund.
    pub(super) fn lost_slot(&self, state: &AppState) -> Option<(MoveSlot, Msg)> {
        let tol = &state.kernel.tolerance;
        self.fields().into_iter().find_map(|f| {
            let MoveField::Slot(slot) = f else {
                return None;
            };
            let motion = match slot {
                MoveSlot::Direction => Motion::Along {
                    dir: self.dir.clone()?,
                    distance: 0.0,
                },
                MoveSlot::Axis => Motion::Rotate {
                    axis: self.axis.clone()?,
                    angle_deg: 0.0,
                },
                MoveSlot::From | MoveSlot::To | MoveSlot::Point => {
                    let snap = match slot {
                        MoveSlot::From => &self.from,
                        MoveSlot::To => &self.to,
                        _ => &self.point,
                    };
                    let error = frame_at(state, snap.as_ref()?).err()?;
                    return Some((slot, error));
                }
                MoveSlot::Bodies | MoveSlot::Pivot => return None,
            };
            let error = motion.matrix(&state.document, &solids(state), tol).err()?;
            Some((slot, Msg::Raw(error.to_string())))
        })
    }

    /// Ergäbe „OK“ beim Bearbeiten genau den Schritt, den es schon gibt?
    pub(super) fn unchanged(&self, state: &AppState) -> bool {
        let Some(e) = &self.editing else {
            return false;
        };
        let doc = &state.document;
        let renewed = |b: &BodyRef| {
            let known = doc.remembered_body_key(e.id, *b);
            known.is_some_and(|k| k != doc.body_key(*b))
        };
        let (Some(f), Ok((motion, formulas))) = (doc.feature(e.id), self.motion(state)) else {
            return false;
        };
        let bodies = self.bodies.clone();
        !self.bodies.iter().any(renewed)
            && formulas == *f.formulas()
            && doc
                .edited_move_kind(e.id, BodyMove { bodies, motion })
                .is_ok_and(|kind| kind == f.kind)
    }

    pub(super) fn ok_edit(
        &mut self,
        state: &mut AppState,
        editing: &Editing,
    ) -> Result<Vec<BodyRef>, Msg> {
        let id = editing.id;
        let current = state.document.feature(id).map(|f| f.version());
        if current != Some(editing.version) {
            return Err(crate::msg!("move-edit-stale"));
        }
        if self.bodies.is_empty() {
            return Err(crate::msg!("move-error-no-body"));
        }
        let matrix = self.preview(state)?;
        if !self.unchanged(state) {
            if !moves(&matrix) {
                return Err(crate::msg!("move-no-motion"));
            }
            let (motion, formulas) = self.motion(state)?;
            let bodies = self.bodies.clone();
            let new = BodyMove { bodies, motion };
            if let Err(e) = state.update_move(id, new, formulas, &editing.repicked) {
                // Das Zurückholen gibt jedem Schritt einen neuen Stand; der Inhalt ist der alte.
                if let (Some(own), Some(f)) = (&mut self.editing, state.document.feature(id)) {
                    own.version = f.version();
                }
                return Err(Msg::Raw(e));
            }
        }
        // Übernommen: Der Marker der Bearbeitung kehrt zurück.
        state.end_edit_of(id);
        let result = |index| BodyRef { feature: id, index };
        Ok((0..self.bodies.len()).map(result).collect())
    }
}
