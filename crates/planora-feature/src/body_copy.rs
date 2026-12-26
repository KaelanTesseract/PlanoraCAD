//! Schritt „Körper kopieren/einfügen“ (TP 9): Die Kopien stehen neben ihren Originalen und folgen
//! deren Form. Name, Material und Darstellung werden beim Kopieren einmal übernommen und sind
//! danach unabhängig (Messung O12, O23, O24).

use std::collections::HashSet;

use planora_drawing::parts::BodyKey;
use planora_i18n::tr;
use planora_kernel::{Solid, copied_from, copy_role};

use crate::appearances::{FaceAppearance, MAX_FACE_APPEARANCES};
use crate::compute::visible_body;
use crate::error::FeatureError;
use crate::materials::MAX_ASSIGNED;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use crate::pattern::{copy_names, copy_names_mut};
use crate::placement::name_body_missing_at;
use crate::refs::FaceRef;

/// Kopierte Körper eines Schritts; Ergebnis `i` ist die Kopie von `items[i]`.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyCopy {
    pub items: Vec<CopyItem>,
}

/// Ein Original und der Name seiner Kopie.
#[derive(Clone, Debug, PartialEq)]
pub struct CopyItem {
    pub body: BodyRef,
    /// Steht seit dem Kopieren fest; nur [`Document::rename_body`] ändert ihn.
    pub name: String,
}

impl BodyCopy {
    /// Die Originale in der Reihenfolge der Kopien.
    pub fn bodies(&self) -> impl Iterator<Item = BodyRef> + '_ {
        self.items.iter().map(|i| i.body)
    }

    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        if self.items.is_empty() {
            return Err(FeatureError::InvalidInput(tr!("move-error-no-body")));
        }
        Ok(())
    }

    /// Die Kopien des Schritts `id`; `visible` ist der Stand direkt vor ihm. Original und Kopie
    /// sind gleichzeitig sichtbar, darum bekommt jede Fläche der Kopie eine eigene Marke:
    /// Herkunft ist der Schritt, die Rolle trägt Platz und alte Herkunft ([`copy_role`]).
    pub(crate) fn compute(
        &self,
        doc: &Document,
        id: FeatureId,
        visible: &[BodyRef],
    ) -> Result<Vec<Solid>, FeatureError> {
        self.bodies()
            .enumerate()
            .map(|(slot, r)| {
                let mut solid = visible_body(doc, visible, r)?.clone();
                let faces: Vec<_> = solid.faces.iter().map(|(f, _)| f).collect();
                for f in faces {
                    if let Some(tag) = solid.faces[f].tag.as_mut() {
                        tag.role = copy_role(&tag.role, slot, tag.origin);
                        tag.origin = id.0;
                    }
                }
                Ok(solid)
            })
            .collect()
    }
}

/// „ (1)“ an `name` hängen, bis der Name frei ist (Messung O23: „Neu (1) (1)“).
fn free_name(mut name: String, taken: &HashSet<String>) -> String {
    loop {
        name.push_str(" (1)");
        if !taken.contains(&name) {
            return name;
        }
    }
}

impl Document {
    /// Vergebene Körpernamen: die sichtbaren Körper und alle Kopien, auch zurückgesetzte.
    pub(crate) fn taken_body_names(&self) -> HashSet<String> {
        let copies = self.features().iter().flat_map(|f| match &f.kind {
            FeatureKind::CopyBodies(c) => c.items.as_slice(),
            _ => &[],
        });
        let placed = self
            .features()
            .iter()
            .filter_map(|f| copy_names(&f.kind))
            .flat_map(|n| n.values().cloned());
        self.visible_bodies()
            .into_iter()
            .filter_map(|v| self.body_display_name(v.body))
            .chain(copies.map(|i| i.name.clone()))
            .chain(placed)
            .collect()
    }

    /// Name, den eine Kopie des Körpers `r` jetzt bekäme: Name des Originals plus „ (1)“,
    /// wiederholt, bis er frei ist.
    pub fn copy_name(&self, r: BodyRef) -> String {
        let name = self.body_display_name(r).unwrap_or_default();
        free_name(name, &self.taken_body_names())
    }

    /// Legt am Marker den Schritt „Körper kopieren/einfügen“ für `bodies` an und gibt den Kopien
    /// Material, Darstellung und Flächendarstellungen ihrer Originale. Alles zusammen ist ein
    /// Rückgängig-Schritt; bei einem Fehler bleibt das Dokument unverändert. Der Schritt heißt
    /// `name` (die Nummern vergibt die Oberfläche wie bei jedem Schritt).
    pub fn add_body_copy(
        &mut self,
        name: impl Into<String>,
        bodies: &[BodyRef],
    ) -> Result<FeatureId, FeatureError> {
        let visible = self.visible_at(self.marker);
        for r in bodies {
            visible_body(self, &visible, *r)
                .map_err(|e| name_body_missing_at(self, self.marker, true, e))?;
        }
        let mut taken = self.taken_body_names();
        let mut items = Vec::with_capacity(bodies.len());
        for &body in bodies {
            let original = self.body_display_name(body).unwrap_or_default();
            let copy_name = free_name(original, &taken);
            taken.insert(copy_name.clone());
            items.push(CopyItem {
                body,
                name: copy_name,
            });
        }
        let copy = BodyCopy { items };
        copy.check()?;
        self.check_copied_looks(bodies.iter().map(|r| self.body_key(*r)))?;
        let id = self.add_feature(name, FeatureKind::CopyBodies(copy))?;
        let looks: Vec<_> = bodies
            .iter()
            .enumerate()
            .map(|(index, r)| {
                let to = self.body_key(BodyRef { feature: id, index });
                (self.body_key(*r), to, index)
            })
            .collect();
        self.take_looks(&looks);
        Ok(id)
    }

    /// Haben Material und Darstellungen der Kopien noch Platz im Dokument?
    pub(crate) fn check_copied_looks(
        &self,
        originals: impl Iterator<Item = BodyKey>,
    ) -> Result<(), FeatureError> {
        let keys: Vec<_> = originals.collect();
        let (m, a) = (&self.materials, &self.appearances);
        let assigned = keys.iter().filter(|k| m.assigned.contains_key(k)).count();
        if m.assigned.len() + assigned > MAX_ASSIGNED {
            return Err(FeatureError::InvalidInput(tr!(
                "feature-snap-materials-too-many",
                what = "assigned",
                max = MAX_ASSIGNED.to_string()
            )));
        }
        let too_many = |what: &str, max: usize| {
            FeatureError::InvalidInput(tr!(
                "feature-snap-appearances-too-many",
                what = what,
                max = max.to_string()
            ))
        };
        let looks = keys.iter().filter(|k| a.bodies.contains_key(k)).count();
        if a.bodies.len() + looks > MAX_ASSIGNED {
            return Err(too_many("bodies", MAX_ASSIGNED));
        }
        let faces: usize = keys
            .iter()
            .map(|k| a.faces.iter().filter(|f| f.body == *k).count())
            .sum();
        if a.faces.len() + faces > MAX_FACE_APPEARANCES {
            return Err(too_many("faces", MAX_FACE_APPEARANCES));
        }
        Ok(())
    }

    /// Überträgt Material und Darstellungen auf Kopien: je Original, Kopie und Nummer in den
    /// Rollen ihrer Flächen ([`copy_role`]). Ohne eigenen Zähler: Es gehört zum Anlegen.
    pub(crate) fn take_looks(&mut self, copies: &[(BodyKey, BodyKey, usize)]) {
        for &(from, to, slot) in copies {
            if let Some(m) = self.materials.assigned.get(&from).cloned() {
                self.materials.assigned.insert(to, m);
            }
            let looks = &mut self.appearances;
            if let Some(a) = looks.bodies.get(&from).cloned() {
                looks.bodies.insert(to, a);
            }
            let faces: Vec<FaceAppearance> = looks
                .faces
                .iter()
                .filter(|f| f.body == from)
                .map(|f| FaceAppearance {
                    body: to,
                    face: FaceRef {
                        origin: to.feature,
                        role: copy_role(&f.face.role, slot, f.face.origin),
                        hint: f.face.hint,
                    },
                    appearance: f.appearance.clone(),
                })
                .filter(|f| crate::appearances::face_ref_ok(&f.face))
                .collect();
            looks.faces.extend(faces);
        }
    }

    /// Benennt den Körper `r` um: bei einer Kopie nur ihren eigenen Namen, sonst das Feature, das
    /// den Namen trägt ([`Document::naming_origin`]). Es wird nichts neu berechnet.
    pub fn rename_body(&mut self, r: BodyRef, name: impl Into<String>) -> Result<(), FeatureError> {
        let r = self.naming_origin(r);
        let idx = self
            .index_of(r.feature)
            .ok_or(FeatureError::UnknownFeature)?;
        let number = self.placed_copy_number(r);
        let kind = &mut self.features[idx].kind;
        let slot = match kind {
            FeatureKind::CopyBodies(copy) => copy.items.get_mut(r.index).map(|i| &mut i.name),
            kind => match copy_names_mut(kind) {
                Some(names) => number.and_then(|n| names.get_mut(&n)),
                None => return self.rename(r.feature, name),
            },
        };
        let name = name.into();
        if name.trim().is_empty() {
            return Err(FeatureError::InvalidInput(tr!("feature-name-empty")));
        }
        let slot = slot.ok_or(FeatureError::BodyNotFound {
            feature: r.feature.0,
            index: r.index,
        })?;
        if *slot != name {
            *slot = name;
            self.edits += 1;
            // Gleichnamige Körper fassen die Stückliste zusammen oder teilen sie wieder.
            self.sync_parts_sheets();
        }
        Ok(())
    }

    /// Wie [`Document::naming_origin`], auch durch Kopien hindurch: der Körper, von dem die Form
    /// ursprünglich stammt (Grundlage von Art und Symbol).
    pub fn shape_origin(&self, r: BodyRef) -> BodyRef {
        let mut r = self.naming_origin(r);
        // Verweise zeigen nur nach vorn: Die Kette endet nach höchstens so vielen Schritten.
        for _ in 0..self.features.len() {
            let source = match self.feature(r.feature).map(|f| &f.kind) {
                Some(FeatureKind::CopyBodies(c)) => c.items.get(r.index).map(|i| i.body),
                _ => self.placed_copy_source(r),
            };
            match source {
                Some(body) => r = self.naming_origin(body),
                None => break,
            }
        }
        r
    }

    /// Der Bezug `r`, zurückverfolgt durch die Kopien bis zu einer Fläche des Features `id`;
    /// `None`, wenn er nicht dorthin führt.
    pub(crate) fn original_on(&self, r: &FaceRef, id: FeatureId) -> Option<FaceRef> {
        let mut r = r.clone();
        // Jeder Schritt nimmt der Rolle einen Zusatz: Die Schleife endet.
        while r.origin != id.0 {
            let step = self.feature(FeatureId(r.origin))?;
            let copies = matches!(step.kind, FeatureKind::CopyBodies(_));
            if !copies && copy_names(&step.kind).is_none() {
                return None;
            }
            let (role, origin) = copied_from(&r.role)?;
            r = FaceRef {
                origin,
                role: role.to_string(),
                hint: r.hint,
            };
        }
        Some(r)
    }
}
