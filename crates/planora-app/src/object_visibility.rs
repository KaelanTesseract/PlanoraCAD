//! „Objektsichtbarkeit“ (Navigationsleiste → Anzeigeeinstellungen, wie Fusion) und die Namen der
//! Ebenen in der 3D-Ansicht (TP 7 E3, Task 9).
//!
//! Die Schalter sind eine Programmeinstellung wie „Ebenen anzeigen“ der Triade: Sie überstehen
//! einen Neustart (`Config::hidden_objects`, nur ausgeschaltete Einträge), gehören nicht zum
//! Dokument, machen es nicht „geändert“ und sind kein Rückgängig-Schritt. Fusion wurde dazu nicht
//! gemessen (Spec E3.6, `offene-punkte.md`).
//!
//! Sie wirken zusätzlich zu den Augen im Baum: Was ein Schalter ausblendet, wird in der Ansicht
//! weder gezeichnet noch getroffen (Klick, Auswahlfenster, Fangen, Messen), bleibt aber im Baum
//! wählbar; ein Klick im Baum füllt weiter die Felder eines Fensters. Die Augen bleiben, wie sie
//! sind. Die geöffnete Skizze bleibt bei „Skizzen“ aus zu sehen (samt ihrer projizierten und
//! einbezogenen Geometrie, die zu ihr gehört). Die Kinder eines Benutzerkoordinatensystems zählen
//! als Konstruktionsgeometrie: Kinderebenen folgen „Konstruktionsebenen“ (und ihre Namen „XY“,
//! „XZ“, „YZ“ den „Namen der Konstruktionsebenen“), Kinderachsen „Konstruktionsachsen“, der
//! Ursprung „Konstruktionspunkte“; mit dem Dreibein („Benutzerkoordinatensysteme“ aus) fallen sie
//! weg wie beim Auge des BKS.
//!
//! Namen der Ebenen: an der Ecke des Rechtecks, die im Bild oben links liegt (kleinste Summe der
//! Bildkoordinaten x + y), der Text rechts darunter. So liegt er in jeder Ansicht am Rechteck und
//! meist auf ihm. Feste Bildschirmgröße und Stil der Maßtexte fertiger Skizzen (Textfarbe des
//! Designs auf der halbdurchsichtigen Fläche dahinter). Die Namen sind nur gemalt und fangen keine
//! Klicks ab.

use crate::construct_object::ConstructKind;
use crate::keymap::Action;
use crate::selection::SelectMode;
use crate::sketch_view::{LABEL_SIZE, Mapper};
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use egui::{FontId, Pos2, Rect, Shape, vec2};
use planora_feature::{FeatureId, FeatureKind, StandardPlane, UcsPart};
use planora_i18n::tr;
use planora_math::Frame;
use planora_render::{Pick, PlaneRect};

/// Die Schalter der „Objektsichtbarkeit“, die PlanoraCAD Objekte hat; Vorgabe: alle an (wie
/// Fusion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectVisibility {
    pub origin_planes: bool,
    pub origin_plane_names: bool,
    pub construction_planes: bool,
    pub construction_plane_names: bool,
    pub construction_axes: bool,
    pub construction_points: bool,
    pub sketches: bool,
    pub ucs: bool,
    pub cosmetic_threads: bool,
}

impl Default for ObjectVisibility {
    fn default() -> Self {
        ObjectVisibility {
            origin_planes: true,
            origin_plane_names: true,
            construction_planes: true,
            construction_plane_names: true,
            construction_axes: true,
            construction_points: true,
            sketches: true,
            ucs: true,
            cosmetic_threads: true,
        }
    }
}

/// Ein Eintrag der „Objektsichtbarkeit“ (ohne „Alle Arbeitselemente“).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    OriginPlanes,
    OriginPlaneNames,
    ConstructionPlanes,
    ConstructionPlaneNames,
    ConstructionAxes,
    ConstructionPoints,
    Sketches,
    Ucs,
    CosmeticThreads,
}

impl ObjectKind {
    /// Alle Einträge in Fusions Reihenfolge des Menüs.
    pub const ALL: [ObjectKind; 9] = [
        ObjectKind::OriginPlanes,
        ObjectKind::OriginPlaneNames,
        ObjectKind::ConstructionPlanes,
        ObjectKind::ConstructionPlaneNames,
        ObjectKind::ConstructionAxes,
        ObjectKind::ConstructionPoints,
        ObjectKind::Sketches,
        ObjectKind::Ucs,
        ObjectKind::CosmeticThreads,
    ];

    /// Feste Kennung in der Konfiguration (nie ändern).
    pub fn id(self) -> &'static str {
        match self {
            ObjectKind::OriginPlanes => "origin_planes",
            ObjectKind::OriginPlaneNames => "origin_plane_names",
            ObjectKind::ConstructionPlanes => "construction_planes",
            ObjectKind::ConstructionPlaneNames => "construction_plane_names",
            ObjectKind::ConstructionAxes => "construction_axes",
            ObjectKind::ConstructionPoints => "construction_points",
            ObjectKind::Sketches => "sketches",
            ObjectKind::Ucs => "ucs",
            ObjectKind::CosmeticThreads => "cosmetic_threads",
        }
    }

    /// Anzeigename wie in Fusion.
    pub fn label(self) -> String {
        match self {
            ObjectKind::OriginPlanes => tr!("object-visibility-origin-planes"),
            ObjectKind::OriginPlaneNames => tr!("object-visibility-origin-plane-names"),
            ObjectKind::ConstructionPlanes => tr!("object-visibility-construction-planes"),
            ObjectKind::ConstructionPlaneNames => {
                tr!("object-visibility-construction-plane-names")
            }
            ObjectKind::ConstructionAxes => tr!("object-visibility-construction-axes"),
            ObjectKind::ConstructionPoints => tr!("object-visibility-construction-points"),
            ObjectKind::Sketches => tr!("object-visibility-sketches"),
            ObjectKind::Ucs => tr!("object-visibility-ucs"),
            ObjectKind::CosmeticThreads => tr!("object-visibility-cosmetic-threads"),
        }
    }

    /// Die belegbare Aktion, die den Eintrag umschaltet (ohne Vorgabetaste).
    pub fn action(self) -> Action {
        match self {
            ObjectKind::OriginPlanes => Action::ObjectVisibilityOriginPlanes,
            ObjectKind::OriginPlaneNames => Action::ObjectVisibilityOriginPlaneNames,
            ObjectKind::ConstructionPlanes => Action::ObjectVisibilityConstructionPlanes,
            ObjectKind::ConstructionPlaneNames => Action::ObjectVisibilityConstructionPlaneNames,
            ObjectKind::ConstructionAxes => Action::ObjectVisibilityConstructionAxes,
            ObjectKind::ConstructionPoints => Action::ObjectVisibilityConstructionPoints,
            ObjectKind::Sketches => Action::ObjectVisibilitySketches,
            ObjectKind::Ucs => Action::ObjectVisibilityUcs,
            ObjectKind::CosmeticThreads => Action::ObjectVisibilityCosmeticThreads,
        }
    }
}

impl ObjectVisibility {
    fn slot(&mut self, k: ObjectKind) -> &mut bool {
        match k {
            ObjectKind::OriginPlanes => &mut self.origin_planes,
            ObjectKind::OriginPlaneNames => &mut self.origin_plane_names,
            ObjectKind::ConstructionPlanes => &mut self.construction_planes,
            ObjectKind::ConstructionPlaneNames => &mut self.construction_plane_names,
            ObjectKind::ConstructionAxes => &mut self.construction_axes,
            ObjectKind::ConstructionPoints => &mut self.construction_points,
            ObjectKind::Sketches => &mut self.sketches,
            ObjectKind::Ucs => &mut self.ucs,
            ObjectKind::CosmeticThreads => &mut self.cosmetic_threads,
        }
    }

    /// Ist der Eintrag `k` an?
    pub fn get(&self, k: ObjectKind) -> bool {
        let mut v = *self;
        *v.slot(k)
    }

    pub fn set(&mut self, k: ObjectKind, on: bool) {
        *self.slot(k) = on;
    }

    /// Der Haken „Alle Arbeitselemente“: an, wenn alle Einträge an sind.
    pub fn all_on(&self) -> bool {
        *self == ObjectVisibility::default()
    }

    /// Schaltet alle Einträge an oder aus.
    pub fn set_all(&mut self, on: bool) {
        for k in ObjectKind::ALL {
            self.set(k, on);
        }
    }

    /// Aus den ausgeschalteten Kennungen der Konfiguration; unbekannte zählen nicht.
    pub fn from_hidden(ids: &[String]) -> ObjectVisibility {
        let mut v = ObjectVisibility::default();
        for k in ObjectKind::ALL {
            if ids.iter().any(|i| i == k.id()) {
                v.set(k, false);
            }
        }
        v
    }

    /// Die ausgeschalteten Kennungen für die Konfiguration in Menü-Reihenfolge; unbekannte aus
    /// `previous` (ein neuerer Programmstand) bleiben dahinter stehen.
    pub fn hidden_ids(&self, previous: &[String]) -> Vec<String> {
        let known = |i: &String| ObjectKind::ALL.iter().any(|k| k.id() == i);
        ObjectKind::ALL
            .into_iter()
            .filter(|k| !self.get(*k))
            .map(|k| k.id().to_owned())
            .chain(previous.iter().filter(|i| !known(i)).cloned())
            .collect()
    }
}

impl AppState {
    /// Übernimmt die Schalter der „Objektsichtbarkeit“ (nur Ansicht, nicht das Dokument) und
    /// merkt sie zum Speichern und für alle Tabs vor. Was nun ausgeblendet ist, steht nicht mehr
    /// unter dem Zeiger und fällt aus der Auswahl ([`AppState::drop_switched_off_selection`]);
    /// im Baum bleibt es wählbar.
    pub fn set_object_visibility(&mut self, v: ObjectVisibility) {
        if v == self.object_visibility {
            return;
        }
        self.object_visibility = v;
        self.object_visibility_changed = true;
        self.hover = None;
        self.origin_hover = None;
        self.drop_switched_off_selection();
    }

    /// Nimmt aus der Auswahl, was ein Schalter der „Objektsichtbarkeit“ in der Ansicht ausblendet
    /// (wie `sync_visibility` beim Auge): Entf und V wirken danach nicht auf Unsichtbares. Eine
    /// Grundebene oder ein BKS-Kind mit ausgeschaltetem eigenem Auge bleibt wie dort gewählt.
    pub(crate) fn drop_switched_off_selection(&mut self) {
        let off = |s: &Self, p: Pick| match p {
            Pick::Plane(id) | Pick::Axis(id) | Pick::Point(id) | Pick::Ucs(id) => {
                s.feature_hidden_in_view(id)
            }
            Pick::UcsPart(id, part) => s.feature_hidden_in_view(id) || !s.ucs_part_allowed(part),
            Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. } => {
                s.feature_hidden_in_view(sketch)
            }
            Pick::OriginPlane(_) => !s.object_visibility.origin_planes,
            _ => false,
        };
        let items = self.selection.items();
        if !items.iter().any(|p| off(self, *p)) {
            return;
        }
        let shown: Vec<Pick> = items.iter().copied().filter(|p| !off(self, *p)).collect();
        self.apply_selection(&shown, SelectMode::Replace);
    }

    /// Schaltet den Eintrag `k` der „Objektsichtbarkeit“ um.
    pub fn toggle_object_kind(&mut self, k: ObjectKind) {
        let mut v = self.object_visibility;
        v.set(k, !v.get(k));
        self.set_object_visibility(v);
    }

    /// „Alle Arbeitselemente“: Sind alle Einträge an, gehen alle aus, sonst alle an.
    pub fn toggle_all_work_features(&mut self) {
        let mut v = self.object_visibility;
        v.set_all(!v.all_on());
        self.set_object_visibility(v);
    }

    /// Fehlt das Feature `id` in der 3D-Ansicht? Sein Auge (siehe
    /// [`AppState::is_feature_hidden`]) oder ein Schalter der „Objektsichtbarkeit“ blendet es aus;
    /// die geöffnete Skizze zeigt sich auch bei „Skizzen“ aus. Für Zeichnen und Treffer in der
    /// Ansicht; der Baum fragt nur das Auge.
    pub fn feature_hidden_in_view(&self, id: FeatureId) -> bool {
        self.is_feature_hidden(id) || self.object_visibility_hides(id)
    }

    /// Blendet ein Schalter der „Objektsichtbarkeit“ das Feature `id` aus?
    fn object_visibility_hides(&self, id: FeatureId) -> bool {
        let ov = self.object_visibility;
        // Je Bild für jede Skizze gerufen: im Grundzustand nichts suchen.
        if ov.all_on() {
            return false;
        }
        if let Some(kind) = self.construct_kind(id) {
            return !match kind {
                ConstructKind::Plane => ov.construction_planes,
                ConstructKind::Axis => ov.construction_axes,
                ConstructKind::Point => ov.construction_points,
                ConstructKind::Ucs => ov.ucs,
            };
        }
        let sketch = |f: &planora_feature::Feature| matches!(f.kind, FeatureKind::Sketch(_));
        !ov.sketches
            && self.open_sketch_id() != Some(id)
            && self.document.feature(id).is_some_and(sketch)
    }

    /// Ist die Grundebene `p` in der Ansicht zu sehen (Auge im Ordner „Ursprung“ und
    /// „Ursprungsebenen“)?
    pub fn origin_plane_in_view(&self, p: StandardPlane) -> bool {
        self.object_visibility.origin_planes && self.is_origin_plane_shown(p)
    }

    /// Lässt die „Objektsichtbarkeit“ das Kind `part` eines sichtbaren BKS zu?
    pub(crate) fn ucs_part_allowed(&self, part: UcsPart) -> bool {
        let ov = self.object_visibility;
        match part {
            UcsPart::Origin => ov.construction_points,
            UcsPart::Axis(_) => ov.construction_axes,
            UcsPart::Plane(_) => ov.construction_planes,
        }
    }
}

/// Ein Ebenenname in der Ansicht: der Text und die Ecke des Rechtecks auf dem Bildschirm, an der
/// er steht (logische Punkte).
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneLabel {
    pub text: String,
    pub anchor: Pos2,
}

/// Abstand des Texts von seiner Ecke in Punkten (nach rechts und unten).
const LABEL_GAP: f32 = 4.0;

/// Name der Grundebene `p` wie im Ordner „Ursprung“.
fn origin_name(p: StandardPlane) -> String {
    match p {
        StandardPlane::XY => tr!("tree-plane-xy"),
        StandardPlane::XZ => tr!("tree-plane-xz"),
        StandardPlane::YZ => tr!("tree-plane-yz"),
    }
}

/// Die Namen aller gezeichneten Ebenen im Fenster `pv`: eingeblendete Grundebenen (mit „Namen der
/// Ursprungsebenen“), Konstruktionsebenen und Kinderebenen der BKS (mit „Namen der
/// Konstruktionsebenen“). Eine Ebene, deren Ecken alle hinter der Kamera liegen, bekommt keinen.
/// Aufwand je Bild: ein Durchlauf über die gezeichneten Ebenen.
pub fn plane_labels(state: &AppState, pv: &PaneView) -> Vec<PlaneLabel> {
    let ov = state.object_visibility;
    let mut out = Vec::new();
    if !(ov.origin_plane_names || ov.construction_plane_names)
        || pv.rect.width() < 2.0
        || pv.rect.height() < 2.0
    {
        return out;
    }
    let map = Mapper {
        camera: pv.camera,
        frame: Frame::WORLD,
        rect: pv.rect,
    };
    let to_screen = map.screen3_fn();
    let mut push = |text: String, rect: &PlaneRect| {
        let corner = rect
            .corners()
            .into_iter()
            .filter_map(&to_screen)
            .min_by(|a, b| (a.x + a.y).total_cmp(&(b.x + b.y)));
        if let Some(anchor) = corner {
            out.push(PlaneLabel { text, anchor });
        }
    };
    if ov.origin_plane_names {
        // Im Wahlmodus nur für den Wahlmodus gezeigte (ausgeblendete) Grundebenen ohne Namen.
        for (p, rect) in state.origin_plane_rects() {
            if state.origin_plane_in_view(p) {
                push(origin_name(p), &rect);
            }
        }
    }
    if ov.construction_plane_names {
        for (id, rect) in state.plane_rects() {
            push(state.document.object_name(id).to_string(), &rect);
        }
        for (_, p, rect) in state.ucs_plane_rects() {
            push(crate::browser::ucs_part_name(UcsPart::Plane(p)), &rect);
        }
    }
    out
}

/// Die Namen der Ebenen ([`plane_labels`]) als Formen für das Overlay des Fensters `pv`: im Stil
/// der Maßtexte fertiger Skizzen, rechts unter ihrer Ecke.
pub fn label_shapes(ctx: &egui::Context, state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let labels = plane_labels(state, pv);
    if labels.is_empty() {
        return Vec::new();
    }
    let col = theme::sketch_colors(state.dark);
    let mut out = Vec::with_capacity(labels.len() * 2);
    for l in labels {
        let galley = ctx.fonts_mut(|f| {
            f.layout_job(egui::text::LayoutJob::simple_singleline(
                l.text,
                FontId::proportional(LABEL_SIZE),
                col.text,
            ))
        });
        let at = l.anchor + vec2(LABEL_GAP, LABEL_GAP);
        let r = Rect::from_min_size(at, galley.size()).expand(2.0);
        out.push(Shape::rect_filled(r, 3.0, col.label_bg));
        out.push(Shape::galley(r.min + vec2(2.0, 2.0), galley, col.text));
    }
    out
}
