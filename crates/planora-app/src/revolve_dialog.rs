//! Fenster „Drehen“ wie Fusion (TP 5b, Spec §5–§7): Anlegen und Bearbeiten einer Drehung mit
//! Profil, Achse, Projektionsachse, Typ (Vollständig, Teilweise, Auf Objekt), Winkel, Ziel,
//! Richtung, Seite 2, Operation und den Objekten zum Ausschneiden.
//!
//! Das Fenster hält nur Eingaben; angelegt bzw. übernommen wird über
//! [`AppState::create_revolve`] und [`AppState::apply_revolve_edit`] (je ein Rückgängig-Schritt).
//! Abbrechen (Esc, Knopf, Fenster zu) ändert nichts am Dokument. Operation und Objektliste
//! teilt es mit „Extrudieren“ ([`crate::operation_ui`]).
//!
//! Klicks in die Ansicht gehen an das aktive Feld: Skizzenprofile über [`crate::profile_pick`],
//! ebene Flächen als Profil, die Achse (gerade Körperkante, Skizzenlinie, zylindrische Fläche)
//! und das Ziel über [`AppState::plane_pick`] (wie die Felder des Fensters „Extrudieren“). Die
//! Ursprungsachsen stehen in der Liste der Achse.

use crate::background;
use crate::create_dialog::axis_candidates;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::{
    ExtrudeForm, NOTHING, Num, ProfileInput, number_row, target_of_click, target_text,
};
use crate::formula_field::names_hint;
use crate::icons::{ExtrudeIcon, IconSource};
use crate::msg::Msg;
use crate::operation_ui::{self, OpChoice, Touch, combo, icon_combo_enabled};
use crate::plane_dialog::{PlaneClick, SlotValue, axis_label, describe, is_later};
use crate::profile_pick;
use crate::profile_pick_ui;
use crate::revolve_grip::{RevolveGripMove, RevolveGripSpec, RevolveGrips};
use crate::state::suggest_op_revolve_with;
use crate::state::{
    AppState, PickFilter, RevolveSpec, affected_later_steps_revolve, check_revolve,
};
use crate::touch_probe::TouchProbe;
use crate::ucs_part::check_click;
use planora_feature::planes::{AxisRef, StdAxis};
use planora_feature::{
    BodyOp, BodyRef, EdgeRef, ExtentTarget, FaceRef, FeatureId, FeatureKind, FieldKey, Formulas,
    Participants, ProfileSel, RevolveAxisGeometry, RevolveAxisRef, RevolveDirection, RevolveExtent,
    RevolveOptions, RevolveSide2, UcsPart, field_keys,
};
use planora_i18n::tr;
use planora_kernel::{Curve, Surface};
use planora_render::Pick;
use planora_sketch::model::CurveId;
use planora_sketch::plane_of_face;

/// Vorgabe des Winkels (Grad) bei Typ „Teilweise“.
pub const DEFAULT_ANGLE: f64 = 90.0;

/// Grenztyp einer Seite im Fenster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolveKind {
    /// Volle Drehung (360°).
    Full,
    /// Ein Winkel („Teilweise“).
    Angle,
    /// Bis zu einem Objekt (Ebene, ebene Fläche oder Eckpunkt).
    ToObject,
}

/// Richtung im Fenster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolveDirectionKind {
    OneSide,
    TwoSides,
    Symmetric,
}

/// Das Feld, das Klicks in Ansicht und Browser bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolveField {
    Profiles,
    Axis,
    /// Ziel von „Auf Objekt“ der Seite 0 bzw. 1.
    Target(usize),
}

/// Die gewählte Drehachse im Fenster.
#[derive(Clone, Debug, PartialEq)]
pub enum AxisChoice {
    /// Noch keine Achse gewählt.
    None,
    /// Eine Linie der Profilskizze (das Feld `axis` des Features).
    Sketch(CurveId),
    /// Eine andere Achse (Ursprungsachse, Körperkante, Linie einer anderen Skizze, zylindrische
    /// Fläche): `options.axis` des Features.
    Other(RevolveAxisRef),
}

/// Die bearbeitete Drehung.
#[derive(Clone, Debug, PartialEq)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Features beim Öffnen ([`planora_feature::Feature::version`]).
    version: u64,
    /// Gespeicherte Profilwahl (bleibt, solange die Wahl nicht geändert wird).
    profiles: ProfileSel,
    /// Die gespeicherten festen Körper.
    stored: Vec<BodyRef>,
    /// Merker „gleiche Flächen zusammenführen“ eines gespeicherten Verbindens; `None`, wenn das
    /// Feature nicht verbunden hat (dann gilt wie beim Anlegen: zusammenführen).
    merge_faces: Option<bool>,
    /// Ebenso [`RevolveOptions::merge_whole`].
    merge_whole: Option<bool>,
}

/// Eingaben der Seite 2 bei „Zwei Seiten“: Winkel oder Ziel.
#[derive(Clone, Debug, PartialEq)]
struct Side2Form {
    /// `Angle` oder `ToObject`, nie `Full`.
    kind: RevolveKind,
    angle: Num,
    target: Option<ExtentTarget>,
}

/// Das Fenster „Drehen“.
#[derive(Clone, Debug, PartialEq)]
pub struct RevolveForm {
    editing: Option<Editing>,
    sketch: FeatureId,
    profiles: ProfileInput,
    /// Die Profilwahl wurde geändert (beim Bearbeiten: neu schreiben).
    profiles_changed: bool,
    /// Die gespeicherte Wahl trifft heute kein Profil (Bearbeiten).
    profiles_lost: bool,
    axis: AxisChoice,
    /// Das Feld `axis` des Features, wenn die Achse aus `options.axis` kommt (Platzhalter).
    placeholder: CurveId,
    project_axis: bool,
    kind: RevolveKind,
    angle: Num,
    target: Option<ExtentTarget>,
    direction: RevolveDirectionKind,
    side2: Side2Form,
    /// Operation und beteiligte Körper ([`crate::operation_ui`]).
    choice: OpChoice,
    active: RevolveField,
    /// Zuletzt gesehener Klick im Browser (eine dort gewählte Skizze nimmt alle Profile).
    seen_select: Option<(u64, FeatureId)>,
    /// Zuletzt gesehene Körperwahl: Nur eine neu getroffene Wahl zählt als Ziel.
    seen_body: Option<usize>,
    touch: Option<Touch>,
    /// Rechnet [`Self::touch`] zu neuen Eingaben.
    probe: TouchProbe,
    /// Lage der Achse und Profilseite für die Griffe, gerechnet zum Stand von `geo_key`.
    geo: Option<RevolveAxisGeometry>,
    geo_key: Option<GeoKey>,
    /// Zuletzt gültig gelesene Winkel der Seiten 1 und 2 (Wert der Griffe).
    shown: [Option<f64>; 2],
    /// Feld und Inhalt vor einem Zug am Griff (Esc stellt es samt Formel zurück).
    grip_backup: Option<(usize, Num)>,
    error: Option<Msg>,
    /// Die Eingaben beim letzten Neurechnen (`None`: noch keine vollständigen); ändern sie sich,
    /// gilt die Meldung `error` nicht mehr (Handtest Befund 3).
    inputs: Option<Option<FeatureKind>>,
}

/// Woran sich die Lage der Achse erkennen lässt: Profilwahl, Achse, Projektion und Modellstand.
type GeoKey = (ProfileSel, CurveId, Option<RevolveAxisRef>, bool, u64);

/// Die Achse, die das Fenster vorwählt: wie Fusion eine Linie neben den Profilen (O-A5),
/// Konstruktions- und Mittellinien zuerst. Eine Kante des Profils nur, wenn es keine andere gibt.
fn default_axis(state: &AppState, sketch: FeatureId) -> AxisChoice {
    let Some(sk) = state.document.sketch_of(sketch) else {
        return AxisChoice::None;
    };
    let lines = axis_candidates(sk);
    let found = state.profile_cache.get(sk);
    let edges = found
        .refs
        .iter()
        .flat_map(|r| r.outer.iter().chain(&r.holes));
    let edges: Vec<CurveId> = edges.map(|p| p.curve).collect();
    let beside = lines.iter().find(|(id, _)| !edges.contains(id));
    let line = beside.or(lines.first());
    line.map_or(AxisChoice::None, |(id, _)| AxisChoice::Sketch(*id))
}

impl RevolveForm {
    fn blank(state: &AppState, sketch: FeatureId) -> RevolveForm {
        let scope = state.document.param_scope();
        let axis = default_axis(state, sketch);
        RevolveForm {
            editing: None,
            sketch,
            profiles: ProfileInput::Sketch(state.default_profiles(sketch)),
            profiles_changed: false,
            profiles_lost: false,
            active: if axis == AxisChoice::None {
                RevolveField::Axis
            } else {
                RevolveField::Profiles
            },
            axis,
            placeholder: CurveId::from_index(0),
            project_axis: true,
            kind: RevolveKind::Full,
            angle: Num::new(FieldKey::Winkel, DEFAULT_ANGLE, None, &scope),
            target: None,
            direction: RevolveDirectionKind::OneSide,
            side2: Side2Form {
                kind: RevolveKind::Angle,
                angle: Num::new(FieldKey::Winkel2, DEFAULT_ANGLE, None, &scope),
                target: None,
            },
            choice: OpChoice::new(),
            seen_select: state.browser_select,
            seen_body: state.selected_body,
            touch: None,
            probe: TouchProbe::default(),
            geo: None,
            geo_key: None,
            shown: [None; 2],
            grip_backup: None,
            error: None,
            inputs: None,
        }
    }

    /// Fenster zum Anlegen aus der Skizze `sketch`. `picked` ist die Auswahl beim Öffnen: eine
    /// ebene Körperfläche wird das Profil (die Achse ist dann noch zu wählen), eine Skizzenkurve
    /// nennt nur ihre Skizze; sonst ist wie bisher ein einziges Profil vorgewählt und die erste
    /// Konstruktionslinie die Achse.
    pub fn new_create(state: &AppState, sketch: FeatureId, picked: Option<Pick>) -> RevolveForm {
        let sketch = match picked {
            Some(Pick::SketchCurve { sketch, .. }) => sketch,
            _ => sketch,
        };
        let mut f = RevolveForm::blank(state, sketch);
        if let Some(Pick::Face(p)) = picked
            && !state.is_mesh(p.body)
            && let Some(b) = state.bodies.get(p.body)
            && plane_of_face(&b.solid, p.face).is_some()
            && let Ok(r) = FaceRef::from_face(&b.solid, p.face, &state.kernel.tolerance)
        {
            f.sketch = b.source.feature;
            f.profiles = ProfileInput::Faces(vec![r]);
            f.axis = AxisChoice::None;
            f.active = RevolveField::Axis;
            // Die übrigen gewählten ebenen Flächen gehören dazu (wie Fusion).
            if picked == state.primary_pick() {
                for other in state.selection.items() {
                    if matches!(other, Pick::Face(_)) && Some(*other) != picked {
                        let _ = f.toggle_profile(state, PlaneClick::View(*other));
                    }
                }
            }
        }
        f.refresh(state);
        f
    }

    /// Fenster wie das bisherige „Skizze drehen“ mit Profilen und Achse (für
    /// [`crate::create_dialog::CreateDialog::RevolveSketch`]).
    pub fn seeded(
        state: &AppState,
        sketch: FeatureId,
        profiles: &[usize],
        axis: Option<CurveId>,
    ) -> RevolveForm {
        let mut f = RevolveForm::blank(state, sketch);
        f.profiles = ProfileInput::Sketch(profiles.to_vec());
        f.axis = axis.map_or(AxisChoice::None, AxisChoice::Sketch);
        f.active = RevolveField::Profiles;
        f.refresh(state);
        f
    }

    /// Fenster zum Bearbeiten der Drehung `id` mit ihren gespeicherten Werten und Formeln;
    /// `None`, wenn `id` keine Drehung ist.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<RevolveForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::Revolve {
            sketch,
            profiles,
            axis,
            options,
        } = &feature.kind
        else {
            return None;
        };
        let scope = state.document.param_scope();
        let formulas = feature.formulas();
        let o = options.as_deref().cloned().unwrap_or_default();
        let mut f = RevolveForm::blank(state, *sketch);
        f.placeholder = *axis;
        f.profiles = match profiles {
            ProfileSel::Faces(v) => ProfileInput::Faces(v.clone()),
            ProfileSel::Index(_) | ProfileSel::Refs(_) | ProfileSel::Curves(_) => {
                let picked = state.selected_profile_indices(*sketch, profiles);
                f.profiles_lost = picked.is_empty();
                ProfileInput::Sketch(picked)
            }
        };
        f.axis = match &o.axis {
            Some(RevolveAxisRef::Axis(AxisRef::SketchLine { sketch: s, curve }))
                if s == sketch && matches!(f.profiles, ProfileInput::Sketch(_)) =>
            {
                AxisChoice::Sketch(*curve)
            }
            Some(r) => AxisChoice::Other(r.clone()),
            None => AxisChoice::Sketch(*axis),
        };
        f.project_axis = o.project_axis;
        let num = |key: FieldKey, v: f64| Num::new(key, v, formulas.get(&key).cloned(), &scope);
        match &o.extent {
            RevolveExtent::Full => f.kind = RevolveKind::Full,
            RevolveExtent::Angle => {
                f.kind = RevolveKind::Angle;
                f.angle = num(FieldKey::Winkel, o.angle);
            }
            RevolveExtent::ToObject(t) => {
                f.kind = RevolveKind::ToObject;
                f.target = Some(t.clone());
            }
        }
        match &o.direction {
            RevolveDirection::OneSide => {}
            RevolveDirection::Symmetric => f.direction = RevolveDirectionKind::Symmetric,
            RevolveDirection::TwoSides(s2) => {
                f.direction = RevolveDirectionKind::TwoSides;
                match &s2.extent {
                    RevolveExtent::ToObject(t) => {
                        f.side2.kind = RevolveKind::ToObject;
                        f.side2.target = Some(t.clone());
                    }
                    _ => f.side2.angle = num(FieldKey::Winkel2, s2.angle),
                }
            }
        }
        let (stored, auto) = match &o.participants {
            Participants::Auto => (Vec::new(), true),
            Participants::Fixed(v) => (v.clone(), false),
        };
        f.choice = OpChoice::stored(o.op, auto);
        f.active = RevolveField::Profiles;
        f.editing = Some(Editing {
            id,
            name: feature.name.clone(),
            version: feature.version(),
            profiles: profiles.clone(),
            stored,
            merge_faces: (o.op == BodyOp::Join).then_some(o.merge_faces),
            merge_whole: (o.op == BodyOp::Join).then_some(o.merge_whole),
        });
        f.refresh(state);
        Some(f)
    }

    /// Die bearbeitete Drehung (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = &e.name),
            None => tr!("revolve-title"),
        }
    }

    /// Platz zum Abdocken: eigene Plätze für Anlegen und Bearbeiten (wie die übrigen Fenster).
    pub fn dock_key(&self) -> &'static str {
        if self.editing.is_some() {
            "edit_revolve"
        } else {
            "revolve"
        }
    }

    /// Kennung des Fensters (dieselbe wie die des bisherigen „Skizze drehen“ und des Bearbeitens,
    /// damit Lage und Größe bleiben).
    pub fn window_id(&self) -> egui::Id {
        match &self.editing {
            Some(e) => egui::Id::unique(("feature_dialog", e.id)),
            None => egui::Id::unique(("create_dialog", "revolve")),
        }
    }

    /// Skizze und gewählte Profile, solange Skizzenprofile gewählt werden.
    pub fn sketch_profiles(&self) -> Option<(FeatureId, &[usize])> {
        match &self.profiles {
            ProfileInput::Sketch(sel) => Some((self.sketch, sel)),
            _ => None,
        }
    }

    pub fn profiles(&self) -> &ProfileInput {
        &self.profiles
    }

    pub fn active(&self) -> RevolveField {
        self.active
    }

    /// Macht `f` zum Feld, das Klicks bekommt.
    pub fn set_active(&mut self, f: RevolveField) {
        self.active = f;
    }

    pub fn kind(&self) -> RevolveKind {
        self.kind
    }

    /// Setzt den Typ der Seite 1. „Symmetrisch“ gibt es bei „Auf Objekt“ nicht (wie Fusion):
    /// Es fällt auf „Eine Seite“ zurück. Neu auf „Auf Objekt“ ist das Ziel leer und das Feld
    /// aktiv.
    pub fn set_kind(&mut self, k: RevolveKind) {
        if k == RevolveKind::ToObject {
            if self.direction == RevolveDirectionKind::Symmetric {
                self.direction = RevolveDirectionKind::OneSide;
            }
            if self.kind != RevolveKind::ToObject && self.target.is_none() {
                self.active = RevolveField::Target(0);
            }
        }
        self.kind = k;
    }

    pub fn direction(&self) -> RevolveDirectionKind {
        self.direction
    }

    /// Setzt die Richtung; „Symmetrisch“ bei „Auf Objekt“ wird abgelehnt.
    pub fn set_direction(&mut self, d: RevolveDirectionKind) {
        if d == RevolveDirectionKind::Symmetric && self.kind == RevolveKind::ToObject {
            return;
        }
        self.direction = d;
    }

    /// Der Typ der Seite 2 (`Angle` oder `ToObject`).
    pub fn side2_kind(&self) -> RevolveKind {
        self.side2.kind
    }

    /// Setzt den Typ der Seite 2; „Vollständig“ gibt es dort nicht.
    pub fn set_side2_kind(&mut self, k: RevolveKind) {
        if k == RevolveKind::Full {
            return;
        }
        if k == RevolveKind::ToObject
            && self.side2.kind != RevolveKind::ToObject
            && self.side2.target.is_none()
        {
            self.active = RevolveField::Target(1);
        }
        self.side2.kind = k;
    }

    pub fn project_axis(&self) -> bool {
        self.project_axis
    }

    pub fn set_project_axis(&mut self, on: bool) {
        self.project_axis = on;
    }

    pub fn axis(&self) -> &AxisChoice {
        &self.axis
    }

    pub fn set_axis(&mut self, a: AxisChoice) {
        self.axis = a;
    }

    /// Das Ziel der Seite `side` (0 oder 1).
    pub fn target(&self, side: usize) -> Option<&ExtentTarget> {
        if side == 0 {
            self.target.as_ref()
        } else {
            self.side2.target.as_ref()
        }
    }

    /// Setzt das Objekt von „Auf Objekt“ der Seite `side`.
    pub fn set_target(&mut self, side: usize, t: ExtentTarget) {
        if side == 0 {
            self.target = Some(t);
        } else {
            self.side2.target = Some(t);
        }
    }

    pub fn op(&self) -> BodyOp {
        self.choice.op()
    }

    /// Wählt die Operation selbst (danach folgt sie keinem Vorschlag mehr).
    pub fn set_op(&mut self, op: BodyOp) {
        self.choice.set_op(op);
    }

    /// Beim Bearbeiten: „Automatisch auswählen“ (`true`) oder die gespeicherten Körper.
    pub fn set_auto(&mut self, auto: bool) {
        self.choice.set_auto(auto);
    }

    pub fn is_auto(&self) -> bool {
        self.choice.is_auto()
    }

    /// Setzt das Häkchen am Körper `r` der Objekte zum Ausschneiden.
    pub fn set_body_checked(&mut self, r: BodyRef, on: bool) {
        self.choice.set_checked(r, on);
    }

    /// Setzt die Wahl der Skizzenprofile (Indizes in `profiles()` der Skizze).
    pub fn set_sketch_profiles(&mut self, picked: &[usize]) {
        if let ProfileInput::Sketch(sel) = &mut self.profiles {
            *sel = picked.to_vec();
            self.profiles_changed = true;
        }
        self.drop_resolved_mix();
    }

    /// Schaltet Skizzenprofil `i` einzeln um (wie ein Häkchen in der Liste).
    pub fn toggle_sketch_profile(&mut self, i: usize) {
        if let ProfileInput::Sketch(sel) = &mut self.profiles {
            profile_pick::toggle(sel, i);
            self.profiles_changed = true;
        }
        self.drop_resolved_mix();
    }

    /// Nimmt die Meldung „lassen sich nicht mischen“ weg, sobald keine Skizzenprofile mehr
    /// gewählt sind.
    fn drop_resolved_mix(&mut self) {
        if profile_pick_ui::mix_resolved(&self.profiles, &self.error) {
            self.error = None;
        }
    }

    /// Setzt den Text eines Zahlenfelds wie getippt; `false`, wenn das Fenster das Feld nicht hat.
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        match self.num_mut(key) {
            Some(n) => {
                n.text = text.to_string();
                true
            }
            None => false,
        }
    }

    /// Der Text eines Zahlenfelds.
    pub fn text(&self, key: FieldKey) -> Option<&str> {
        match key {
            FieldKey::Winkel => Some(&self.angle.text),
            FieldKey::Winkel2 => Some(&self.side2.angle.text),
            _ => None,
        }
    }

    fn num_mut(&mut self, key: FieldKey) -> Option<&mut Num> {
        match key {
            FieldKey::Winkel => Some(&mut self.angle),
            FieldKey::Winkel2 => Some(&mut self.side2.angle),
            _ => None,
        }
    }

    /// Die Eingaben ohne Operation und Körperliste (Grundlage für Vorschlag und Berührung).
    fn base_spec(&self, state: &AppState) -> Result<RevolveSpec, Msg> {
        let scope = state.document.param_scope();
        let mut formulas = Formulas::new();
        let mut value = |n: &Num| -> Result<f64, Msg> {
            let (v, f) = n.read(&scope)?;
            if let Some(f) = f {
                formulas.insert(n.key, f);
            }
            Ok(v)
        };
        let pick_target = || crate::msg!("revolve-pick-target");
        let (extent, angle) = match self.kind {
            RevolveKind::Full => (RevolveExtent::Full, 360.0),
            RevolveKind::Angle => (RevolveExtent::Angle, value(&self.angle)?),
            RevolveKind::ToObject => (
                RevolveExtent::ToObject(self.target.clone().ok_or_else(pick_target)?),
                360.0,
            ),
        };
        let direction = if self.kind == RevolveKind::Full {
            RevolveDirection::OneSide
        } else {
            match self.direction {
                RevolveDirectionKind::OneSide => RevolveDirection::OneSide,
                // „Symmetrisch“ gibt es bei „Auf Objekt“ nicht (nie Symmetric + ToObject).
                RevolveDirectionKind::Symmetric if self.kind == RevolveKind::ToObject => {
                    RevolveDirection::OneSide
                }
                RevolveDirectionKind::Symmetric => RevolveDirection::Symmetric,
                RevolveDirectionKind::TwoSides => {
                    RevolveDirection::TwoSides(match self.side2.kind {
                        RevolveKind::ToObject => RevolveSide2 {
                            extent: RevolveExtent::ToObject(
                                self.side2.target.clone().ok_or_else(pick_target)?,
                            ),
                            angle: 360.0,
                        },
                        _ => RevolveSide2 {
                            extent: RevolveExtent::Angle,
                            angle: value(&self.side2.angle)?,
                        },
                    })
                }
            }
        };
        let profiles = self.profile_sel(state)?;
        let (axis, axis_ref) = self.axis_for_model(state)?;
        let options = RevolveOptions {
            axis: axis_ref,
            project_axis: self.project_axis,
            extent,
            angle,
            direction,
            op: BodyOp::NewBody,
            participants: Participants::default(),
            // Setzt `spec` zur gewählten Operation.
            merge_faces: false,
            merge_whole: false,
        };
        let mut spec = RevolveSpec {
            sketch: self.sketch,
            profiles,
            axis,
            options,
            formulas: Formulas::new(),
        };
        // Nur Formeln der Felder, die die Drehung hat (ein verborgenes Feld entfällt).
        let keys = field_keys(&spec.kind());
        spec.formulas = formulas
            .into_iter()
            .filter(|(k, _)| keys.contains(k))
            .collect();
        Ok(spec)
    }

    /// Das Feld `axis` des Features und `options.axis` zur gewählten Achse.
    fn axis_for_model(&self, state: &AppState) -> Result<(CurveId, Option<RevolveAxisRef>), Msg> {
        match &self.axis {
            AxisChoice::None => Err(match self.profiles {
                ProfileInput::Faces(_) => crate::msg!("revolve-axis-missing"),
                _ => crate::msg!("create-pick-axis"),
            }),
            AxisChoice::Sketch(c) => {
                // Die Achse kann veraltet sein (Linie oder Skizze inzwischen gelöscht): nur
                // Linien aus der Auswahlliste der aktuellen Skizze gelten.
                let valid = matches!(self.profiles, ProfileInput::Sketch(_))
                    && state
                        .document
                        .sketch_of(self.sketch)
                        .is_some_and(|sk| axis_candidates(sk).iter().any(|(id, _)| id == c));
                if valid {
                    Ok((*c, None))
                } else {
                    Err(crate::msg!("create-axis-gone"))
                }
            }
            AxisChoice::Other(r) => Ok((self.placeholder, Some(r.clone()))),
        }
    }

    /// Die Profilwahl für das Modell.
    fn profile_sel(&self, state: &AppState) -> Result<ProfileSel, Msg> {
        if let Some(e) = &self.editing
            && !self.profiles_changed
        {
            return Ok(e.profiles.clone());
        }
        let sel = match &self.profiles {
            ProfileInput::Sketch(sel) => state.profiles_selection(self.sketch, sel),
            ProfileInput::Faces(v) => ProfileSel::Faces(v.clone()),
            ProfileInput::Curves(_) => {
                return Err(crate::msg!("revolve-profile-curves-unsupported"));
            }
        };
        let empty = match &sel {
            ProfileSel::Refs(r) => r.is_empty(),
            ProfileSel::Faces(v) => v.is_empty(),
            ProfileSel::Curves(v) => v.is_empty(),
            ProfileSel::Index(_) => false,
        };
        if empty {
            return Err(crate::msg!("create-pick-profile"));
        }
        Ok(sel)
    }

    /// Alle Körper der Liste „Objekte zum Ausschneiden“ mit Häkchen ([`OpChoice::list`]): die
    /// vom Werkzeug wirklich berührten, beim Bearbeiten dazu die gespeicherten.
    pub fn body_list(&self, state: &AppState) -> Vec<(BodyRef, bool)> {
        let touched: &[BodyRef] = self.touch.as_ref().map_or(&[], |t| &t.touched);
        self.choice.list(
            state,
            self.editing.as_ref().map(|e| e.stored.as_slice()),
            touched,
        )
    }

    /// Die vollständigen Eingaben für [`AppState::create_revolve`] bzw.
    /// [`AppState::apply_revolve_edit`]; sonst der Grund, warum es noch nicht geht.
    pub fn spec(&self, state: &AppState) -> Result<RevolveSpec, Msg> {
        let mut spec = self.base_spec(state)?;
        let op = self
            .choice
            .effective(self.touch.as_ref().map(|t| t.suggestion));
        spec.options.participants =
            self.choice
                .participants(op, self.editing.is_some(), self.body_list(state));
        self.set_op_of(&mut spec, op);
        Ok(spec)
    }

    /// Setzt die Operation und ihre Merker.
    fn set_op_of(&self, spec: &mut RevolveSpec, op: BodyOp) {
        spec.options.op = op;
        // Neues Verbinden führt gleiche Flächen zusammen; ein gespeichertes behält seinen Merker
        // (alte Dateien rechnen wie bisher, Fix-Runde 1 I1).
        let kept = |flag: fn(&Editing) -> Option<bool>| {
            op == BodyOp::Join && self.editing.as_ref().and_then(flag).unwrap_or(true)
        };
        spec.options.merge_faces = kept(|e| e.merge_faces);
        spec.options.merge_whole = kept(|e| e.merge_whole);
    }

    /// Der vermutliche Schritt, solange die berührten Körper noch nicht feststehen: `spec`, beim
    /// ersten Mal mit dem Vorschlag, als berührte das Werkzeug alle Körper.
    fn guess(&self, state: &AppState, mut spec: RevolveSpec) -> RevolveSpec {
        if self.choice.is_chosen() || self.touch.is_some() {
            return spec;
        }
        let all = state.document.visible_bodies();
        let all: Vec<BodyRef> = all.iter().map(|v| v.body).collect();
        let op = suggest_op_revolve_with(state, &spec, self.editing(), || all.clone());
        if op != BodyOp::NewBody {
            self.set_op_of(&mut spec, op);
            spec.options.participants = Participants::Fixed(all);
        }
        spec
    }

    /// Meldung zum Stand des Fensters: der Fehler des letzten Anlegens bzw. Übernehmens, sonst
    /// der Grund, den die Prüfung der Eingaben nennt (Winkel 0, ungültiger Winkel).
    pub fn error(&self, state: &AppState) -> Option<String> {
        if let Some(e) = &self.error {
            return Some(e.text());
        }
        let spec = self.spec(state).ok()?;
        check_revolve(&spec, state.kernel.tolerance.linear).err()
    }

    /// Wie viele spätere Schritte das Übernehmen umhängt (nur beim Bearbeiten).
    pub fn later_steps(&self, state: &AppState) -> usize {
        match (&self.editing, self.spec(state)) {
            (Some(e), Ok(spec)) => affected_later_steps_revolve(state, e.id, &spec),
            _ => 0,
        }
    }

    /// Rechnet Vorschlag und berührte Körper zum Stand der Eingaben neu (nur nach einer Änderung
    /// der Eingaben oder des Modells).
    fn refresh(&mut self, state: &AppState) {
        self.drop_resolved_mix();
        // Die Meldung des letzten Anlegens oder Klicks gehört zu den Eingaben von damals.
        let inputs = Some(self.base_spec(state).ok().map(|b| b.kind()));
        if self.inputs != inputs {
            if self.inputs.is_some() {
                self.error = None;
            }
            self.inputs = inputs;
        }
        let scope = state.document.param_scope();
        self.shown[0] = self.angle.read(&scope).ok().map(|r| r.0).or(self.shown[0]);
        self.shown[1] = self
            .side2
            .angle
            .read(&scope)
            .ok()
            .map(|r| r.0)
            .or(self.shown[1]);
        let Ok(base) = self.base_spec(state) else {
            self.probe.clear();
            self.geo = None;
            self.geo_key = None;
            return;
        };
        let geo_key: GeoKey = (
            base.profiles.clone(),
            base.axis,
            base.options.axis.clone(),
            base.options.project_axis,
            state.document.model_edit_count(),
        );
        if self.geo_key.as_ref() != Some(&geo_key) {
            self.geo = planora_feature::revolve_axis_geometry(
                &state.document,
                &base.kind(),
                self.editing(),
            )
            .ok();
            self.geo_key = Some(geo_key);
        }
        // Berührt wird je nach gewählter Operation geprüft: Ausschneiden und Schnittmenge
        // brauchen gemeinsames Volumen; sonst zählt auch Fläche an Fläche (Verbinden).
        let mut probe = base.clone();
        if let Some(op) = self.choice.probe_op() {
            probe.options.op = op;
        }
        let key = (probe.kind(), state.document.model_edit_count());
        if self.touch.as_ref().is_none_or(|t| t.key != key) {
            let editing = self.editing();
            match self.probe.ask(state, &key, editing) {
                // Rechnet noch: Die Liste bleibt vom letzten Stand, Vorschlag und Anzeige der
                // Operation folgen schon den Eingaben wie die Vorschau.
                None => {
                    if let Some(t) = self.touch.as_mut() {
                        let touched = t.touched.clone();
                        t.suggestion = suggest_op_revolve_with(state, &base, editing, || touched);
                        self.choice.follow(t.suggestion);
                    }
                    return;
                }
                Some(Ok(touched)) => {
                    let suggestion =
                        suggest_op_revolve_with(state, &base, editing, || touched.clone());
                    self.touch = Some(Touch {
                        key,
                        touched,
                        suggestion,
                    });
                }
                // Das Werkzeug lässt sich nicht bauen: Liste und Vorschlag bleiben vom letzten
                // Stand, statt still auf „Neuer Körper“ zu springen.
                Some(Err(_)) => match self.touch.as_mut() {
                    Some(t) => t.key = key,
                    None => {
                        let suggestion = suggest_op_revolve_with(state, &base, editing, Vec::new);
                        self.touch = Some(Touch {
                            key,
                            touched: Vec::new(),
                            suggestion,
                        });
                    }
                },
            }
        }
        self.probe.settled();
        if let Some(t) = &self.touch {
            self.choice.follow(t.suggestion);
        }
    }

    /// Lage der Winkelgriffe ([`crate::revolve_grip`]): Achse, Nullrichtung, Radius und die
    /// Winkel; nur beim Typ „Teilweise“ (Seite 2 bei „Zwei Seiten“ mit Winkel), sonst `None`
    /// (auch solange Achse oder Profil keine Lage ergeben).
    pub fn grip(&self) -> Option<RevolveGripSpec> {
        if self.kind != RevolveKind::Angle {
            return None;
        }
        let geo = self.geo?;
        let angle2 = (self.direction == RevolveDirectionKind::TwoSides
            && self.side2.kind == RevolveKind::Angle)
            .then_some(self.shown[1])
            .flatten();
        Some(RevolveGripSpec {
            axis_origin: geo.origin,
            axis_dir: geo.axis_dir,
            zero_dir: geo.zero_dir,
            radius: geo.radius,
            angle1: self.shown[0]?,
            angle2,
            symmetric: self.direction == RevolveDirectionKind::Symmetric,
        })
    }

    /// Meldet die Lage der Winkelgriffe an die Ansicht (jedes Bild, nach Neuberechnung der Lage).
    pub fn publish_grip(&mut self, state: &mut AppState) {
        self.refresh(state);
        state.revolve_grip = self
            .grip()
            .map(|spec| RevolveGrips::follow(state.revolve_grip, spec));
    }

    fn grip_num(&mut self, i: usize) -> &mut Num {
        if i == 0 {
            &mut self.angle
        } else {
            &mut self.side2.angle
        }
    }

    /// Übernimmt den Winkel eines Zugs am Griff in sein Feld (die Zahl ersetzt eine Formel) und
    /// rechnet die Lage neu; Esc stellt das Feld samt Formel zurück. `true`, wenn sich ein Feld
    /// geändert hat.
    pub fn take_grip(&mut self, state: &mut AppState) -> bool {
        let Some(g) = state.revolve_grip.as_mut() else {
            return false;
        };
        let cancelled = g.take_cancel();
        let moved = g.take_move();
        let dragging = g.dragging();
        let mut changed = false;
        if cancelled && let Some((i, old)) = self.grip_backup.take() {
            *self.grip_num(i) = old;
            changed = true;
        } else if let Some((which, v)) = moved {
            let i = usize::from(which == RevolveGripMove::Angle2);
            if self.grip_backup.is_none() {
                self.grip_backup = Some((i, self.grip_num(i).clone()));
            }
            let scope = state.document.param_scope();
            self.grip_num(i).set_value(v, &scope);
            self.error = None;
            changed = true;
        }
        if !dragging {
            self.grip_backup = None;
        }
        if changed {
            self.refresh(state);
        }
        changed
    }

    /// Hält die Vorschau zu den Eingaben: neue Eingaben brechen den laufenden Auftrag ab und
    /// starten einen neuen, ein fertiges Ergebnis wird abgeholt (jedes Bild). Ohne gültige
    /// Eingaben gibt es keine Vorschau.
    pub fn sync_preview(&self, state: &mut AppState) {
        let mut pv = state.extrude_preview.take().unwrap_or_default();
        match self.spec(state) {
            // Die Körper stehen noch nicht fest.
            Ok(spec) if self.probe.pending() => {
                pv.wait(state, self.guess(state, spec), self.editing());
            }
            Ok(spec) => {
                pv.request(state, spec, self.editing());
            }
            Err(_) => pv.clear(),
        }
        let dragging = state
            .revolve_grip
            .as_ref()
            .is_some_and(RevolveGrips::dragging);
        pv.tick(state, dragging);
        state.extrude_preview = Some(pv);
    }

    /// Filter der Ansicht für das aktive Feld; `None` bei Skizzenprofilen (Profilwahl).
    fn view_filter(&self) -> Option<PickFilter> {
        match (self.active, &self.profiles) {
            (RevolveField::Profiles, ProfileInput::Sketch(_)) => None,
            // Eine Konstruktionsachse ist nie ein Profil: Ihr Klick ersetzt die Achse (Handtest
            // TP 5c, Befund A).
            (RevolveField::Profiles, _) => Some(PickFilter {
                axes: true,
                points: false,
                ..PickFilter::FACES
            }),
            (RevolveField::Axis, _) => Some(PickFilter {
                edges: true,
                faces: true,
                sketch_curves: true,
                axes: true,
                points: false,
                ..NOTHING
            }),
            (RevolveField::Target(_), _) => Some(PickFilter {
                planes: true,
                vertices: true,
                faces: true,
                ..NOTHING
            }),
        }
    }

    /// Ein Klick in Ansicht oder Browser für das aktive Feld.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) {
        let result = match self.active {
            RevolveField::Profiles
                if matches!(
                    click,
                    PlaneClick::View(Pick::Axis(_) | Pick::UcsPart(_, UcsPart::Axis(_)))
                ) =>
            {
                self.axis_of_click(state, click).map(|a| self.axis = a)
            }
            RevolveField::Profiles => self.toggle_profile(state, click),
            RevolveField::Axis => self.axis_of_click(state, click).map(|a| {
                self.axis = a;
                self.active = RevolveField::Profiles;
            }),
            RevolveField::Target(i) => check_click(state, click, self.editing())
                .and_then(|()| target_of_click(state, click))
                .map(|t| {
                    self.set_target(i.min(1), t);
                    self.active = RevolveField::Profiles;
                }),
        };
        self.error = result.err();
    }

    /// Die Achse zu einem Klick: gerade Körperkante, Linie einer Skizze oder zylindrische
    /// Fläche; sonst eine benannte Ablehnung.
    fn axis_of_click(&self, state: &AppState, click: PlaneClick) -> Result<AxisChoice, Msg> {
        let wrong = || crate::msg!("revolve-axis-not-valid");
        let tol = &state.kernel.tolerance;
        let solid_of = |body: usize| {
            state
                .bodies
                .get(body)
                .filter(|_| !state.is_mesh(body))
                .map(|b| &*b.solid)
                .ok_or_else(|| crate::msg!("plane-mesh"))
        };
        match click {
            PlaneClick::View(Pick::Edge(e)) => {
                let solid = solid_of(e.body)?;
                let straight = solid
                    .edges
                    .get(e.edge)
                    .is_some_and(|edge| matches!(edge.curve, Curve::Line { .. }));
                if !straight {
                    return Err(wrong());
                }
                EdgeRef::from_edge(solid, e.edge, tol)
                    .map(|r| AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Edge(r))))
                    .map_err(|e| Msg::Raw(e.to_string()))
            }
            PlaneClick::View(Pick::Face(f)) => {
                let solid = solid_of(f.body)?;
                let cylinder = solid.faces.get(f.face).is_some_and(|face| {
                    matches!(
                        face.surface,
                        Surface::Cylinder { .. } | Surface::EllipticCylinder { .. }
                    )
                });
                if !cylinder {
                    return Err(wrong());
                }
                FaceRef::from_face(solid, f.face, tol)
                    .map(|r| AxisChoice::Other(RevolveAxisRef::CylinderFace(r)))
                    .map_err(|e| Msg::Raw(e.to_string()))
            }
            PlaneClick::View(Pick::SketchCurve { sketch, curve }) => {
                // Nur gerade Linien geben eine Achse.
                let is_line = state
                    .document
                    .sketch_of(sketch)
                    .and_then(|sk| sk.curve_world(curve))
                    .is_some_and(|(c, ..)| matches!(c, Curve::Line { .. }));
                if !is_line {
                    return Err(wrong());
                }
                if sketch == self.sketch && matches!(self.profiles, ProfileInput::Sketch(_)) {
                    Ok(AxisChoice::Sketch(curve))
                } else {
                    Ok(AxisChoice::Other(RevolveAxisRef::Axis(
                        AxisRef::SketchLine { sketch, curve },
                    )))
                }
            }
            PlaneClick::View(Pick::Axis(id)) => {
                // Beim Bearbeiten nur Achsen, die im Verlauf vor dem Drehen stehen.
                if is_later(state, self.editing(), id) {
                    return Err(crate::msg!("revolve-axis-later"));
                }
                // Nur eine fehlerfreie Achse hat eine Gerade, um die gedreht werden kann.
                if state.document.axis_line(id).is_none() {
                    return Err(crate::msg!("axis-pick-failed"));
                }
                Ok(AxisChoice::Other(RevolveAxisRef::Axis(
                    AxisRef::Construction(id),
                )))
            }
            PlaneClick::View(Pick::UcsPart(id, UcsPart::Axis(a))) => {
                check_click(state, click, self.editing())?;
                Ok(AxisChoice::Other(RevolveAxisRef::Axis(
                    crate::ucs_part::axis_ref(id, a),
                )))
            }
            _ => Err(wrong()),
        }
    }

    /// Schaltet eine ebene Fläche der Profilwahl um.
    fn toggle_profile(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        match click {
            // Skizzenkurven gehen als Profil nicht: benannte Ablehnung.
            PlaneClick::View(Pick::SketchCurve { .. }) => {
                return Err(crate::msg!("revolve-profile-curves-unsupported"));
            }
            // Eine gewölbte Fläche taugt nie als Profil: Ablehnung, ohne die Wahl anzufassen
            // (Handtest 2, Befund 1; sonst hieß es fälschlich „mischen“).
            PlaneClick::View(Pick::Face(p)) => profile_pick_ui::check_profile_face(state, p)
                .map_err(|_| crate::msg!("revolve-face-not-planar"))?,
            _ => return Ok(()),
        }
        // Bei Skizzenprofilen nimmt ein Klick auf eine ebene Fläche diese als Profil. Mischen
        // geht nicht: erst die Skizzenprofile abwählen.
        if let ProfileInput::Sketch(sel) = &self.profiles {
            if !sel.is_empty() {
                return Err(crate::msg!("extrude-profile-mix"));
            }
            self.profiles = ProfileInput::Faces(Vec::new());
        }
        let PlaneClick::View(Pick::Face(p)) = click else {
            return Ok(());
        };
        if let ProfileInput::Faces(v) = &mut self.profiles
            && let Some((feature, _)) = profile_pick_ui::toggle_face(state, v, p)?
        {
            self.sketch = feature;
            // Eine Linie der alten Skizze gilt für die Fläche nicht mehr.
            if matches!(self.axis, AxisChoice::Sketch(_)) {
                self.axis = AxisChoice::None;
            }
            if self.axis == AxisChoice::None {
                self.active = RevolveField::Axis;
            }
        }
        self.profiles_changed = true;
        Ok(())
    }

    /// Holt Klicks aus Ansicht und Browser ab: Profile der Skizze, das gefüllte Feld; eine im
    /// Browser neu gewählte Skizze nimmt alle ihre Profile (wie Fusion).
    fn take_clicks(&mut self, state: &mut AppState) {
        if let (RevolveField::Profiles, ProfileInput::Sketch(sel)) =
            (self.active, &mut self.profiles)
            && profile_pick::take_click(state, self.sketch, sel)
        {
            self.profiles_changed = true;
        }
        if let Some(click) = profile_pick_ui::take_view_click(state) {
            self.take_click(state, click);
        }
        // Ein Klick ins Leere ist die nächste Eingabe: Die Meldung zur letzten Wahl geht.
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        if let Some(id) = profile_pick_ui::new_browser_sketch(state, &mut self.seen_select)
            && self.active == RevolveField::Profiles
        {
            self.take_whole_sketch(state, id);
        }
        // Ein ganzer Körper (Browser) ist kein Objekt für „Auf Objekt“.
        let target = matches!(self.active, RevolveField::Target(_));
        if profile_pick_ui::reject_body_as_target(state, &mut self.seen_body, target) {
            self.error = Some(crate::msg!("extrude-target-unsupported"));
        }
    }

    /// Nimmt alle Profile der Skizze `id` (im Browser gewählt), wenn sie vor der bearbeiteten
    /// Drehung liegt.
    pub fn take_whole_sketch(&mut self, state: &AppState, id: FeatureId) {
        let Some(n) =
            profile_pick_ui::whole_sketch_count(state, id, self.editing.as_ref().map(|e| e.id))
        else {
            return;
        };
        self.set_sketch(state, id);
        self.profiles = ProfileInput::Sketch((0..n).collect());
        self.profiles_changed = true;
        self.profiles_lost = false;
    }

    /// Wechselt die Profilskizze: Eine Linie der alten Skizze als Achse wird durch die erste
    /// Linie der neuen ersetzt; eine andere Achse bleibt.
    fn set_sketch(&mut self, state: &AppState, sketch: FeatureId) {
        self.sketch = sketch;
        if matches!(self.axis, AxisChoice::Sketch(_) | AxisChoice::None) {
            self.axis = default_axis(state, sketch);
        }
    }

    /// Meldet Profilwahl bzw. Wahlmodus der Ansicht für das aktive Feld an. Bei der Profilwahl
    /// gehören die Konstruktionsachsen dazu: Ihr Klick ersetzt die Achse.
    pub fn publish(&self, state: &mut AppState) {
        let extra = PickFilter {
            faces: true,
            axes: true,
            points: false,
            ..NOTHING
        };
        profile_pick_ui::publish(
            state,
            self.sketch,
            &self.profiles,
            self.view_filter(),
            extra,
        );
    }

    /// Beendet den Wahlmodus des Fensters (geschlossen).
    pub fn finish(state: &mut AppState) {
        state.revolve_grip = None;
        ExtrudeForm::finish(state);
    }

    /// Legt die Drehung an bzw. übernimmt die Bearbeitung; `true` bei Erfolg (das Fenster
    /// schließt), sonst steht der Grund im Fenster und in der Statuszeile.
    pub fn run(&mut self, state: &mut AppState) -> bool {
        self.refresh(state);
        state.message = None;
        if self.probe.defer_confirm() {
            return false;
        }
        let spec = match self.spec(state) {
            Ok(s) => s,
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e);
                return false;
            }
        };
        let editing = self.editing.as_ref().map(|e| (e.id, e.version));
        // Ausdrücklich angehakte Körper sind eine neue Wahl (Spec §6.1).
        let repicked = self.choice.repicked();
        profile_pick_ui::finish_run(
            state,
            spec,
            &mut self.error,
            editing,
            repicked,
            |st, spec| st.create_revolve(spec).map(|_| ()),
            |st, spec, id, picked| st.apply_revolve_edit_repicked(id, spec, picked).map(|_| ()),
        )
    }

    /// Beschriftungen der linken Spalte der Raster (für ihre gemeinsame Breite).
    fn label_texts() -> Vec<String> {
        vec![
            tr!("revolve-axis"),
            tr!("revolve-project-axis"),
            tr!("revolve-type"),
            tr!("revolve-angle"),
            tr!("revolve-field-angle-2"),
            tr!("revolve-target"),
            tr!("extrude-direction"),
            tr!("extrude-operation"),
        ]
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        if let Some(e) = &self.editing
            && state.document.feature(e.id).is_none()
        {
            RevolveForm::finish(state);
            return false;
        }
        if background::window_done(state, &mut self.error) {
            RevolveForm::finish(state);
            return false;
        }
        // Rechnet der Befehl noch, ist das Fenster gesperrt ([`background`]).
        let busy = background::running(state);
        // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
        let esc_taken = state
            .revolve_grip
            .as_ref()
            .is_some_and(RevolveGrips::esc_taken);
        if !busy {
            self.take_clicks(state);
            self.take_grip(state);
        }
        self.refresh(state);
        self.probe.request_frames(ctx);
        self.probe.show_waiting(ctx);
        let later = self.later_steps(state);
        let bodies: Vec<(BodyRef, String, bool)> = self
            .body_list(state)
            .into_iter()
            .map(|(r, on)| (r, state.body_ref_name(r), on))
            .collect();
        let mut open = true;
        let (mut run, mut cancel) = (self.probe.take_confirm(), false);
        let mut errors: Vec<String> = Vec::new();
        let mut field_enter = false;
        let mut ready = false;
        let st: &AppState = state;
        let scope = st.document.param_scope();
        // Breite nach Inhalt (wie „Extrudieren“): gemessen im vorigen Durchgang.
        let fit_id = self.window_id().with("breite-nach-inhalt");
        let size = ctx
            .data(|d| d.get_temp::<DialogSize>(fit_id))
            .unwrap_or(DialogSize::Normal);
        let label_keys = RevolveForm::label_texts();
        let mut used: f32 = 0.0;
        Dialog::new(self.title(), size)
            .dock_key(self.dock_key())
            .id(self.window_id())
            .open(&mut open)
            .show(ctx, |ui| {
                if busy {
                    ui.disable();
                }
                // Abgedockt läuft der Inhalt mehrmals je Bild: neu sammeln.
                errors.clear();
                field_enter = false;
                used = 0.0;
                // Alle Raster mit derselben Breite der Beschriftungen: Felder stehen bündig.
                let font = egui::TextStyle::Body.resolve(ui.style());
                let label_w = label_keys
                    .iter()
                    .map(|t| {
                        ui.painter()
                            .layout_no_wrap(t.clone(), font.clone(), egui::Color32::PLACEHOLDER)
                            .size()
                            .x
                    })
                    .fold(0.0_f32, f32::max);
                used = used.max(
                    ui.scope(|ui| self.profile_rows(ui, st))
                        .response
                        .rect
                        .width(),
                );
                ui.add_space(4.0);
                let editing = self.editing();
                let g = egui::Grid::new(("revolve-grid", editing))
                    .num_columns(2)
                    .min_col_width(label_w)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        self.axis_rows(ui, st);
                        self.type_rows(ui, st, &scope, &mut errors, &mut field_enter);
                    });
                used = used.max(g.response.rect.width());
                if self.kind != RevolveKind::Full
                    && self.direction == RevolveDirectionKind::TwoSides
                {
                    ui.add_space(4.0);
                    ui.strong(tr!("extrude-side-2"));
                    let g = egui::Grid::new(("revolve-side2", editing))
                        .num_columns(2)
                        .min_col_width(label_w)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            self.side2_rows(ui, st, &scope, &mut errors, &mut field_enter);
                        });
                    used = used.max(g.response.rect.width());
                }
                let g = egui::Grid::new(("revolve-tail", editing))
                    .num_columns(2)
                    .min_col_width(label_w)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        operation_ui::operation_row(ui, &mut self.choice);
                    });
                used = used.max(g.response.rect.width());
                if self.choice.op() != BodyOp::NewBody {
                    used = used.max(
                        ui.scope(|ui| {
                            operation_ui::body_rows(
                                ui,
                                ("revolve-bodies", editing),
                                editing.is_some(),
                                &mut self.choice,
                                &bodies,
                                self.probe.pending(),
                            );
                        })
                        .response
                        .rect
                        .width(),
                    );
                } else if self.probe.pending() {
                    ui.weak(tr!("background-running"));
                }
                if let Some(hint) = names_hint(&scope) {
                    ui.add_space(4.0);
                    ui.weak(hint);
                }
                operation_ui::later_steps_note(ui, later);
                let check = self.spec(st);
                let problem = check
                    .as_ref()
                    .ok()
                    .and_then(|s| check_revolve(s, st.kernel.tolerance.linear).err());
                ready = operation_ui::notes(
                    ui,
                    used,
                    operation_ui::Notes {
                        field_errors: &errors,
                        inputs: check.as_ref().map(|_| ()),
                        problem,
                        own: self.error.as_ref(),
                        preview: st.extrude_preview.as_ref().and_then(|p| p.error()),
                    },
                );
                ui.add_space(6.0);
                crate::dialog::button_row(ui, |ui| {
                    let label = if self.editing.is_some() {
                        tr!("tree-apply")
                    } else {
                        tr!("create-create")
                    };
                    if ui.add_enabled(ready, egui::Button::new(label)).clicked() {
                        run = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel = true;
                    }
                    operation_ui::computing_note(ui, st);
                });
                // Wie in Fusion: Eingabe übernimmt (wenn bereit), Esc bricht ab, solange kein
                // Feld tippt; abgedockt zählt auch Esc im Hauptfenster.
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                run |= enter || (field_enter && ready);
                cancel |= esc && !esc_taken;
            });
        // Neue Breite nach Inhalt merken; weicht sie ab, wird dieses Bild verworfen und mit ihr
        // neu gezeichnet (kein sichtbares Springen).
        if used > 0.0 {
            let want = DialogSize::fit(used, ctx.global_style().visuals.dark_mode);
            if want != size {
                ctx.data_mut(|d| d.insert_temp(fit_id, want));
                ctx.request_discard("Drehen: Breite nach Inhalt");
            }
        }
        self.publish(state);
        self.publish_grip(state);
        let was_busy = crate::extrude_preview::busy(state);
        self.sync_preview(state);
        crate::extrude_preview::request_frames(ctx, state, was_busy);
        if busy && open {
            if cancel {
                background::cancel(state);
            }
            return true;
        }
        if run {
            if self.run(state) {
                RevolveForm::finish(state);
                return false;
            }
            self.probe.request_frames(ctx);
            return true;
        }
        let stays = open && !cancel;
        if !stays {
            RevolveForm::finish(state);
            // Abbrechen beim Bearbeiten: Der Marker kehrt zurück (Spec §4.10).
            if let Some(id) = self.editing() {
                state.end_edit_of(id);
            }
        }
        stays
    }

    /// Profil: Feld (aktiv: Klicks wählen Profile), bei Skizzenprofilen Skizze und Liste.
    fn profile_rows(&mut self, ui: &mut egui::Ui, state: &AppState) {
        let own = self
            .editing
            .as_ref()
            .and_then(|e| state.document.index_of(e.id))
            .unwrap_or(state.document.features().len());
        let out = profile_pick_ui::profile_rows(
            ui,
            state,
            tr!("revolve-profile"),
            self.active == RevolveField::Profiles,
            &mut self.profiles,
            &mut self.sketch,
            own,
            self.profiles_lost && !self.profiles_changed,
        );
        if out.activated || out.list_changed {
            self.active = RevolveField::Profiles;
        }
        if out.sketch_changed || out.list_changed {
            self.profiles_changed = true;
        }
        if out.sketch_changed {
            // Eine Linie der alten Skizze als Achse wird durch die der neuen ersetzt.
            self.set_sketch(state, self.sketch);
            self.profiles_lost = false;
        }
    }

    /// Text der gewählten Achse im Feld.
    fn axis_text(&self, state: &AppState) -> String {
        match &self.axis {
            AxisChoice::None => tr!("extrude-slot-empty"),
            AxisChoice::Sketch(c) => state
                .document
                .sketch_of(self.sketch)
                .and_then(|sk| {
                    axis_candidates(sk)
                        .into_iter()
                        .find(|(id, _)| id == c)
                        .map(|(_, name)| name)
                })
                .unwrap_or_else(|| tr!("create-choose")),
            AxisChoice::Other(RevolveAxisRef::Axis(a)) => {
                describe(state, &SlotValue::Axis(a.clone()))
            }
            AxisChoice::Other(RevolveAxisRef::CylinderFace(f)) => {
                describe(state, &SlotValue::Face(f.clone()))
            }
        }
    }

    /// Achse (Liste der Linien der Skizze und der Ursprungsachsen; ein Klick in die Ansicht
    /// wählt Kante, Skizzenlinie oder zylindrische Fläche) und Projektionsachse.
    fn axis_rows(&mut self, ui: &mut egui::Ui, state: &AppState) {
        ui.label(tr!("revolve-axis"));
        let text = self.axis_text(state);
        let candidates = match &self.profiles {
            ProfileInput::Sketch(_) => state
                .document
                .sketch_of(self.sketch)
                .map(axis_candidates)
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut chosen: Option<AxisChoice> = None;
        ui.vertical(|ui| {
            let r = egui::ComboBox::from_id_salt(("revolve-axis", self.editing()))
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for (id, name) in &candidates {
                        let on = self.axis == AxisChoice::Sketch(*id);
                        if ui.selectable_label(on, name).clicked() {
                            chosen = Some(AxisChoice::Sketch(*id));
                        }
                    }
                    for a in [StdAxis::X, StdAxis::Y, StdAxis::Z] {
                        let value = AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Standard(a)));
                        if ui
                            .selectable_label(self.axis == value, axis_label(a))
                            .clicked()
                        {
                            chosen = Some(value);
                        }
                    }
                });
            if r.response.clicked() {
                self.active = RevolveField::Axis;
            }
            if self.active == RevolveField::Axis {
                ui.weak(tr!("revolve-axis-hint"));
            }
        });
        ui.end_row();
        if let Some(c) = chosen {
            self.axis = c;
            self.active = RevolveField::Profiles;
        }
        ui.label(tr!("revolve-project-axis"));
        ui.checkbox(&mut self.project_axis, "");
        ui.end_row();
    }

    /// Typ, Winkel bzw. Ziel der Seite 1 und die Richtung.
    fn type_rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        scope: &planora_feature::ParamScope,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("revolve-type"));
        let mut kind = self.kind;
        if combo(
            ui,
            ("revolve-type", self.editing()),
            &mut kind,
            &[
                (RevolveKind::Full, tr!("revolve-type-full")),
                (RevolveKind::Angle, tr!("revolve-type-angle")),
                (RevolveKind::ToObject, tr!("revolve-type-to-object")),
            ],
        ) {
            self.set_kind(kind);
        }
        ui.end_row();
        match self.kind {
            RevolveKind::Full => return,
            RevolveKind::Angle => number_row(ui, &mut self.angle, scope, errors, field_enter),
            RevolveKind::ToObject => self.target_row(ui, state, 0),
        }
        ui.label(tr!("extrude-direction"));
        let to_object = self.kind == RevolveKind::ToObject;
        let mut d = self.direction;
        icon_combo_enabled(
            ui,
            ("revolve-direction", self.editing()),
            &mut d,
            &[
                (
                    RevolveDirectionKind::OneSide,
                    Some(IconSource::Extrude(ExtrudeIcon::OneSide)),
                    tr!("extrude-direction-one"),
                ),
                (
                    RevolveDirectionKind::TwoSides,
                    Some(IconSource::Extrude(ExtrudeIcon::TwoSides)),
                    tr!("extrude-direction-two"),
                ),
                (
                    RevolveDirectionKind::Symmetric,
                    Some(IconSource::Extrude(ExtrudeIcon::Symmetric)),
                    tr!("extrude-direction-symmetric"),
                ),
            ],
            // Wie Fusion: Symmetrisch nicht bei „Auf Objekt“.
            |v| !(to_object && *v == RevolveDirectionKind::Symmetric),
        );
        self.set_direction(d);
        ui.end_row();
    }

    /// Das Feld „Ziel“ der Seite `side`: ein Klick darauf macht es zum Feld, das Klicks bekommt.
    fn target_row(&mut self, ui: &mut egui::Ui, state: &AppState, side: usize) {
        ui.label(tr!("revolve-target"));
        let text = self
            .target(side)
            .map_or_else(|| tr!("extrude-slot-empty"), |t| target_text(state, t));
        if ui
            .selectable_label(self.active == RevolveField::Target(side), text)
            .on_hover_text(tr!("extrude-slot-hint"))
            .clicked()
        {
            self.active = RevolveField::Target(side);
        }
        ui.end_row();
    }

    /// Die Gruppe „Seite 2“: Typ (Winkel oder Ziel) mit Winkel bzw. Ziel.
    fn side2_rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        scope: &planora_feature::ParamScope,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("revolve-type"));
        let mut kind = self.side2.kind;
        if combo(
            ui,
            ("revolve-type-2", self.editing()),
            &mut kind,
            &[
                (RevolveKind::Angle, tr!("revolve-type-angle")),
                (RevolveKind::ToObject, tr!("revolve-type-to-object")),
            ],
        ) {
            self.set_side2_kind(kind);
        }
        ui.end_row();
        match self.side2.kind {
            RevolveKind::ToObject => self.target_row(ui, state, 1),
            _ => number_row(ui, &mut self.side2.angle, scope, errors, field_enter),
        }
    }
}
