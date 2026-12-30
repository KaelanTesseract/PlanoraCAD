//! Sichtbarkeit im Browser (Augen): gehört zum Dokument und wird mit ihm gespeichert, wie in
//! Fusion. Der Ordner-Schalter steht für sich: Er blendet alles darin aus und lässt die Schalter
//! der einzelnen Zeilen stehen. Ändert nur die Ansicht, nicht das Modell.
//!
//! Dazu zwei eigene Schichten über den Augen (TP 8 Etappe 3, Dateiformat 43): die Sperre
//! („Nicht auswählbar“) und die Isolierung. Beide ändern nie die Augen selbst und nie die
//! Stücklistenblätter; [`Document::body_shown`] kennt die Isolierung nicht (Zeichnungen,
//! Stückliste, Export und Vorschaubilder folgen weiter nur den Augen).

use crate::model::{BodyRef, Document, FeatureId, FeatureKind, StandardPlane};
use crate::pattern::construct::construction_source;
use crate::pattern::copy_names;
use crate::planes::StdAxis;
use crate::sketch_groups::SketchGroupId;
use crate::ucs::UcsPart;
use planora_drawing::BodyKey;
use std::collections::BTreeSet;

/// Ausgeblendete Ordner des Browsers (Grundebenen haben keinen eigenen Ordner-Schalter: Das Auge
/// am Ordner „Ursprung“ schaltet die drei Ebenen selbst).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HiddenFolders {
    pub bodies: bool,
    pub sketches: bool,
    pub planes: bool,
    /// Ordner „Leinwände“ (Skizzen 9).
    pub canvases: bool,
}

/// Gesperrte („Nicht auswählbar“) Körper, Skizzen und Konstruktionsobjekte. Leinwände haben
/// dafür schon ihren eigenen Schalter (`selectable`), Grundebenen lassen sich nicht sperren.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockedSet {
    pub bodies: BTreeSet<BodyKey>,
    /// Skizzen, Konstruktionsebenen, -achsen und -punkte.
    pub features: BTreeSet<FeatureId>,
}

impl LockedSet {
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.features.is_empty()
    }
}

/// Eine Isolierung: die isolierten Körper und was dadurch ausgeblendet ist (wie Fusion). Was
/// erst danach entsteht, steht in keiner Liste und bleibt sichtbar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Isolation {
    /// Isolierte Körper (nie leer: Mit dem letzten endet die Isolierung).
    pub isolated: BTreeSet<BodyKey>,
    /// Durch die Isolierung ausgeblendete Körper.
    pub hidden_bodies: BTreeSet<BodyKey>,
    /// Durch die Isolierung ausgeblendete Skizzen, Konstruktionsobjekte und Leinwände.
    pub hidden_features: BTreeSet<FeatureId>,
    /// Durch die Isolierung ausgeblendete Skizzengruppen.
    pub hidden_groups: BTreeSet<SketchGroupId>,
    /// Durch die Isolierung ausgeblendete Grundebenen (XY, XZ, YZ).
    pub hidden_origin: [bool; 3],
    /// Durch die Isolierung ausgeblendeter Ursprungspunkt und Ursprungsachsen (O, X, Y, Z).
    pub hidden_origin_parts: [bool; 4],
}

/// Was im Browser ausgeblendet ist. Der Grundzustand zeigt alle Körper, Skizzen und
/// Konstruktionsebenen, aber nichts vom Ursprung und kein Kind eines Benutzerkoordinatensystems (wie
/// Fusion); nur Abweichungen stehen in der Datei.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Visibility {
    /// Selbst ausgeblendete Körper.
    pub bodies: BTreeSet<BodyKey>,
    /// Selbst ausgeblendete Skizzen, Konstruktionsebenen und Leinwände.
    pub features: BTreeSet<FeatureId>,
    /// Eingeblendete Grundebenen (XY, XZ, YZ).
    pub origin_planes: [bool; 3],
    /// Eingeblendeter Ursprungspunkt und eingeblendete Ursprungsachsen (O, X, Y, Z).
    pub origin_parts: [bool; 4],
    /// Eingeblendete Kinder (O, X, Y, Z, XY, XZ, YZ) der Benutzerkoordinatensysteme.
    pub ucs_parts: BTreeSet<(FeatureId, UcsPart)>,
    pub folders: HiddenFolders,
    /// Gesperrte Objekte (Format 43).
    pub locked: LockedSet,
    /// Laufende Isolierung (Format 43); eine Schicht über den Augen.
    pub isolation: Option<Isolation>,
}

fn origin_index(p: StandardPlane) -> usize {
    match p {
        StandardPlane::XY => 0,
        StandardPlane::XZ => 1,
        StandardPlane::YZ => 2,
    }
}

/// Platz des Ursprungspunkts oder einer Ursprungsachse in `[O, X, Y, Z]`; `None` für eine Ebene.
pub fn origin_part_index(part: UcsPart) -> Option<usize> {
    match part {
        UcsPart::Origin => Some(0),
        UcsPart::Axis(StdAxis::X) => Some(1),
        UcsPart::Axis(StdAxis::Y) => Some(2),
        UcsPart::Axis(StdAxis::Z) => Some(3),
        UcsPart::Plane(_) => None,
    }
}

impl Visibility {
    /// Der Grundzustand? Dann bleibt die Datei, wie sie war.
    pub fn is_default(&self) -> bool {
        *self == Visibility::default()
    }

    pub fn origin_shown(&self, p: StandardPlane) -> bool {
        self.origin_planes[origin_index(p)]
    }

    pub fn set_origin_shown(&mut self, p: StandardPlane, shown: bool) {
        self.origin_planes[origin_index(p)] = shown;
    }
}

impl Document {
    pub fn visibility(&self) -> &Visibility {
        &self.visibility
    }

    /// Zeigt das Auge den Körper `r` (eigenes Auge und Ordner „Körper“)? Zeichnungen und
    /// Vorschaubilder lassen ausgeblendete Körper weg, wie Fusion.
    pub fn body_shown(&self, r: BodyRef) -> bool {
        !self.visibility.folders.bodies && !self.visibility.bodies.contains(&self.body_key(r))
    }

    /// Setzt die Sichtbarkeit; Verweise auf nicht vorhandene oder nicht ausblendbare Features
    /// fallen weg. Die Stücklistenblätter folgen den Körper-Augen (nicht Sperre und Isolierung:
    /// Ein Abgleich könnte Folgeblätter samt Bearbeitung löschen). Der Änderungszähler steigt nur bei
    /// einer Änderung und das Modell rechnet nicht neu ([`Document::edit_count`], nicht [`Document::model_edit_count`]).
    pub fn set_visibility(&mut self, v: Visibility) {
        let v = self.pruned_visibility(v);
        if v != self.visibility {
            let eyes = v.bodies != self.visibility.bodies
                || v.folders.bodies != self.visibility.folders.bodies;
            self.visibility = v;
            // Die Stückliste zählt nur eingeblendete Körper: die Blätter folgen den Körper-Augen
            // (dieselbe Änderung).
            if eyes {
                self.sync_parts_sheets_inner();
            }
            self.drawing_edits += 1;
        }
    }

    /// `v` ohne Verweise auf Features, die es nicht gibt oder die sich nicht ausblenden lassen
    /// (gelöschte Skizzen, von Hand geänderte Dateien).
    pub(crate) fn pruned_visibility(&self, mut v: Visibility) -> Visibility {
        let body_ok = |k: &BodyKey| self.feature(FeatureId(k.feature)).is_some();
        // Ausblendbar: Skizzen, Konstruktionsobjekte und Leinwände.
        let hideable = |id: &FeatureId| {
            // Eine Kopie von Konstruktionsgeometrie bleibt ausgeblendet, auch wenn ihr Exemplar
            // gerade fehlt.
            if let Some(n) = id.copy_number() {
                return self.feature(id.owner()).is_some_and(|f| {
                    construction_source(&f.kind).is_some()
                        && copy_names(&f.kind).is_some_and(|names| names.contains_key(&n))
                });
            }
            self.feature(*id).is_some_and(|f| {
                matches!(
                    f.kind,
                    FeatureKind::Sketch(_)
                        | FeatureKind::Plane(_)
                        | FeatureKind::Axis(_)
                        | FeatureKind::Point(_)
                        | FeatureKind::Ucs(_)
                        | FeatureKind::Canvas(_)
                )
            })
        };
        v.bodies.retain(body_ok);
        v.features.retain(hideable);
        // Sperrbar: wie ausblendbar, aber ohne Leinwände (die haben `selectable`).
        v.locked.bodies.retain(body_ok);
        v.locked.features.retain(|id| {
            hideable(id)
                && !self
                    .feature(*id)
                    .is_some_and(|f| matches!(f.kind, FeatureKind::Canvas(_)))
        });
        if let Some(iso) = &mut v.isolation {
            iso.isolated.retain(body_ok);
            iso.hidden_bodies.retain(body_ok);
            iso.hidden_features.retain(hideable);
            iso.hidden_groups
                .retain(|g| self.sketch_groups.group(*g).is_some());
        }
        // Mit dem letzten isolierten Körper endet die Isolierung.
        if v.isolation.as_ref().is_some_and(|i| i.isolated.is_empty()) {
            v.isolation = None;
        }
        v.ucs_parts.retain(|(id, _)| {
            self.feature(*id)
                .is_some_and(|f| matches!(f.kind, FeatureKind::Ucs(_)))
        });
        // Der Ordner „Leinwände“ verschwindet mit der letzten Leinwand (wie in Fusion).
        if !self
            .features
            .iter()
            .any(|f| matches!(f.kind, FeatureKind::Canvas(_)))
        {
            v.folders.canvases = false;
        }
        v
    }
}
