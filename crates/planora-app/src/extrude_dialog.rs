//! Fenster „Extrudieren“ wie Fusion (TP 5a, Spec §4.1–§4.5, §6, §7): Anlegen und Bearbeiten
//! einer Extrusion mit Typ, Profilen, Start, Richtung, Grenztyp je Seite, Konuswinkel, dünner
//! Wand, Operation und den Objekten zum Ausschneiden.
//!
//! Das Fenster hält nur Eingaben; angelegt bzw. übernommen wird über
//! [`AppState::create_extrude`] und [`AppState::apply_extrude_edit`] (je ein Rückgängig-Schritt).
//! Abbrechen (Esc, Knopf, Fenster zu) ändert nichts am Dokument.
//!
//! Klicks in die Ansicht gehen an das aktive Feld: Skizzenprofile über
//! [`crate::profile_pick`], Flächen und Kurven als Profil, Start- und Zielobjekt über
//! [`AppState::plane_pick`] (wie die Felder eines Ebenen-Fensters).

use crate::browser::error_color;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_grip::{ExtrudeGripSpec, ExtrudeGrips, GripMove};
use crate::formula_field::{FormulaField, names_hint, resolve_kept, stored_text};
use crate::icons::{self, ExtrudeIcon, Icon, IconSource};
use crate::msg::Msg;
use crate::plane_dialog::{PlaneClick, PlanePick, SlotValue, base_of_click, describe};
use crate::profile_pick;
use crate::state::{AppState, ExtrudeSpec, PickFilter, affected_later_steps, suggest_op_with};
use egui::IntoAtoms as _;
use planora_feature::planes::{PlaneBase, PointRef, resolve_plane_base};
use planora_feature::{
    BodyOp, BodyRef, EdgeRef, ExtendMode, Extent, ExtentTarget, ExtrudeDirection2, ExtrudeOptions,
    ExtrudeStart, FaceRef, FeatureId, FeatureKind, FieldKey, Formulas, ParamScope, ParamUnit,
    Participants, ProfileSel, Side2, Thin, VertexRef, WallLocation, field_keys,
};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Frame};
use planora_render::Pick;
use planora_sketch::model::CurveId;
use planora_sketch::plane_of_face;

/// Vorgabe des Abstands (mm) beim Anlegen, wie bisher „Skizze extrudieren“.
pub const DEFAULT_DISTANCE: f64 = crate::create_dialog::DEFAULT_SKETCH_HEIGHT;
/// Vorgabe der Wandstärke (mm) einer dünnen Extrusion.
pub const DEFAULT_WALL: f64 = 1.0;
/// Höhe der Körperliste, ab der sie rollt.
const BODY_LIST_HEIGHT: f32 = 140.0;

/// Einheit einer Formel im Feld `key` (Konuswinkel: Winkel, sonst Länge).
fn unit_of(key: FieldKey) -> ParamUnit {
    match key {
        FieldKey::Verjuengung | FieldKey::Verjuengung2 => ParamUnit::Angle,
        _ => ParamUnit::Length,
    }
}

/// Bezeichnung eines Zahlenfelds (im Fenster und in Meldungen).
fn label_of(key: FieldKey) -> String {
    match key {
        FieldKey::Verjuengung | FieldKey::Verjuengung2 => tr!("extrude-taper-angle"),
        FieldKey::StartVersatz | FieldKey::ZielVersatz | FieldKey::ZielVersatz2 => {
            tr!("extrude-offset")
        }
        FieldKey::Wandstaerke => tr!("extrude-wall-thickness"),
        _ => tr!("extrude-distance"),
    }
}

/// Ein Zahlenfeld: getippter Text samt gespeichertem Wert und gespeicherter Formel (ein
/// unveränderter Text behält beide bitgenau, [`resolve_kept`]).
#[derive(Clone, Debug, PartialEq)]
struct Num {
    key: FieldKey,
    text: String,
    value: f64,
    formula: Option<String>,
}

impl Num {
    fn new(key: FieldKey, value: f64, formula: Option<String>, scope: &ParamScope) -> Num {
        Num {
            key,
            text: stored_text(value, formula.as_deref(), unit_of(key), scope),
            value,
            formula,
        }
    }

    /// Setzt einen gezogenen Wert: Er ersetzt die Formel (wie beim Ebenen-Griff).
    fn set_value(&mut self, v: f64, scope: &ParamScope) {
        self.value = v;
        self.formula = None;
        self.text = stored_text(v, None, unit_of(self.key), scope);
    }

    /// Wert und Formel wie getippt; sonst die Meldung „Abstand: …“.
    fn read(&self, scope: &ParamScope) -> Result<(f64, Option<String>), Msg> {
        resolve_kept(
            &self.text,
            unit_of(self.key),
            scope,
            self.value,
            self.formula.as_deref(),
        )
        .map_err(|e| Msg::Raw(tr!("field-error", label = label_of(self.key), error = e)))
    }
}

/// Konuswinkel nur in (−89°, 89°) (Handtest F5); sonst eine eigene Meldung am Feld statt der
/// Meldung des Kernels.
fn taper_in_range(n: &Num, v: f64) -> Result<f64, Msg> {
    if v.abs() < crate::extrude_grip::TAPER_LIMIT {
        Ok(v)
    } else {
        Err(Msg::Raw(tr!(
            "field-error",
            label = label_of(n.key),
            error = tr!("extrude-taper-range")
        )))
    }
}

/// Grenztyp einer Seite im Fenster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtentKind {
    Distance,
    ToObject,
    All,
}

impl ExtentKind {
    fn label(self) -> String {
        match self {
            ExtentKind::Distance => tr!("extrude-extent-distance"),
            ExtentKind::ToObject => tr!("extrude-extent-to-object"),
            ExtentKind::All => tr!("extrude-extent-all"),
        }
    }
}

/// Eingaben einer Seite: Grenztyp mit Abstand bzw. Objekt, Dehnen und Versatz bzw. Umkehren,
/// dazu der Konuswinkel.
#[derive(Clone, Debug, PartialEq)]
struct SideForm {
    extent: ExtentKind,
    distance: Num,
    target: Option<ExtentTarget>,
    extend: ExtendMode,
    offset: Num,
    flip: bool,
    taper: Num,
}

impl SideForm {
    fn new(second: bool, distance: f64, taper: f64, scope: &ParamScope) -> SideForm {
        let (kd, kt, ko) = if second {
            (
                FieldKey::Abstand2,
                FieldKey::Verjuengung2,
                FieldKey::ZielVersatz2,
            )
        } else {
            (
                FieldKey::Hoehe,
                FieldKey::Verjuengung,
                FieldKey::ZielVersatz,
            )
        };
        SideForm {
            extent: ExtentKind::Distance,
            distance: Num::new(kd, distance, None, scope),
            target: None,
            extend: ExtendMode::SelectedFace,
            offset: Num::new(ko, 0.0, None, scope),
            flip: false,
            taper: Num::new(kt, taper, None, scope),
        }
    }

    /// Übernimmt den gespeicherten Grenztyp `e` (mit den Formeln des Features).
    fn load_extent(&mut self, e: &Extent, formulas: &Formulas, scope: &ParamScope) {
        match e {
            Extent::Distance => self.extent = ExtentKind::Distance,
            Extent::ToObject {
                target,
                extend,
                offset,
            } => {
                self.extent = ExtentKind::ToObject;
                self.target = Some(target.clone());
                self.extend = *extend;
                let key = self.offset.key;
                self.offset = Num::new(key, *offset, formulas.get(&key).cloned(), scope);
            }
            Extent::All { flip } => {
                self.extent = ExtentKind::All;
                self.flip = *flip;
            }
        }
    }

    /// Der Grenztyp für das Modell mit dem gelesenen Versatz `offset`.
    fn extent(&self, offset: f64) -> Result<Extent, Msg> {
        Ok(match self.extent {
            ExtentKind::Distance => Extent::Distance,
            ExtentKind::ToObject => Extent::ToObject {
                target: self
                    .target
                    .clone()
                    .ok_or_else(|| crate::msg!("extrude-pick-target"))?,
                extend: self.extend,
                offset,
            },
            ExtentKind::All => Extent::All { flip: self.flip },
        })
    }

    /// Die sichtbaren Zahlenfelder der Seite.
    fn numbers(&self) -> Vec<&Num> {
        let mut out = Vec::new();
        match self.extent {
            ExtentKind::Distance => out.push(&self.distance),
            ExtentKind::ToObject => out.push(&self.offset),
            ExtentKind::All => {}
        }
        out.push(&self.taper);
        out
    }
}

/// Stand der Griffmitte: Profilwahl, Skizze, Modellstand, Lage der Profilebene, bearbeitetes
/// Feature.
type CenterKey = (
    ProfileInput,
    FeatureId,
    u64,
    Option<Frame>,
    Option<FeatureId>,
);

/// Profilwahl: Skizzenprofile (Indizes in `profiles()` der berechneten Skizze), ebene
/// Körperflächen oder Skizzenkurven (nur bei „Dünne Extrusion“).
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileInput {
    Sketch(Vec<usize>),
    Faces(Vec<FaceRef>),
    Curves(Vec<CurveId>),
}

/// Start der Extrusion im Fenster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartKind {
    ProfilePlane,
    Offset,
    Object,
}

/// Richtung im Fenster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectionKind {
    OneSide,
    TwoSides,
    Symmetric,
}

/// Das Feld, das Klicks in Ansicht und Browser bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveField {
    Profiles,
    StartObject,
    /// Objekt von „Auf Objekt“ der Seite 0 bzw. 1.
    Target(usize),
}

/// Die bearbeitete Extrusion.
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
}

/// Berührte Körper und Vorschlag der Operation zum letzten Stand der Eingaben.
#[derive(Clone, Debug, PartialEq)]
struct Touch {
    key: (FeatureKind, u64),
    touched: Vec<BodyRef>,
    suggestion: BodyOp,
}

/// Das Fenster „Extrudieren“.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtrudeForm {
    editing: Option<Editing>,
    sketch: FeatureId,
    profiles: ProfileInput,
    /// Die Profilwahl wurde geändert (beim Bearbeiten: neu schreiben).
    profiles_changed: bool,
    /// Die gespeicherte Wahl trifft heute kein Profil (Bearbeiten).
    profiles_lost: bool,
    thin: bool,
    tangent_chain: bool,
    start: StartKind,
    start_offset: Num,
    start_object: Option<PlaneBase>,
    direction: DirectionKind,
    full_length: bool,
    sides: [SideForm; 2],
    wall: Num,
    location: WallLocation,
    op: BodyOp,
    /// Der Nutzer hat die Operation selbst gewählt: kein Vorschlag mehr.
    op_chosen: bool,
    /// Beim Bearbeiten: „Automatisch auswählen“ statt der gespeicherten Körper.
    auto: bool,
    /// Häkchen, die der Nutzer gesetzt oder entfernt hat.
    overrides: Vec<(BodyRef, bool)>,
    active: ActiveField,
    /// Zuletzt gesehener Klick im Browser (eine dort gewählte Skizze nimmt alle Profile).
    seen_select: Option<(u64, FeatureId)>,
    /// Zuletzt gesehene Körperwahl: Nur eine neu getroffene Wahl zählt als Ziel (eine alte
    /// Wahl von vor dem Umschalten auf „Auf Objekt“ löst keine Meldung aus).
    seen_body: Option<usize>,
    /// Lage der Fläche, die beim Öffnen als Profil gewählt war (für den Griff).
    face_frame: Option<Frame>,
    touch: Option<Touch>,
    /// Lage der Profilebene zum letzten Stand ([`ExtrudeForm::grip`]).
    frame: Option<Frame>,
    /// Mitte der gewählten Profile (Griff, Handtest A1); ohne: Ursprung der Profilebene.
    center: Option<DVec3>,
    /// Stand, zu dem `center` gerechnet wurde (Wahl, Skizze, Modellstand, Lage, Bearbeitung): Die
    /// Mitte wird nur bei einer Änderung neu gerechnet, nicht in jedem Bild (Review M3).
    center_key: Option<CenterKey>,
    /// Zuletzt gültige Abstände je Seite (für den Griff).
    shown: [Option<f64>; 2],
    /// Zuletzt gültiger Startversatz (für den Griff).
    shown_start: f64,
    /// Zuletzt gültiger Konuswinkel der Seite 1 (für den Griff).
    shown_taper: f64,
    /// Lage des Startobjekts entlang der Profilnormalen, von der Profilebene aus (für den Griff
    /// bei Start „Objekt“); `None`, solange sie sich nicht auflösen lässt.
    object_shift: Option<f64>,
    /// Das Feld, das ein Zug am Griff gerade überschreibt, in seinem Stand vor dem Zug (Esc
    /// stellt es samt Formel zurück).
    grip_backup: Option<(usize, Num)>,
    error: Option<Msg>,
}

/// Filter der Ansicht ohne alles.
const NOTHING: PickFilter = PickFilter {
    planes: false,
    vertices: false,
    edges: false,
    faces: false,
    sketch_points: false,
    sketch_curves: false,
};

/// Was ein Klick bei Skizzenprofilen außerhalb der Profile trifft: ebene Flächen und
/// Skizzenkurven (Handtest A6).
pub const PROFILE_EXTRA: PickFilter = PickFilter {
    faces: true,
    sketch_curves: true,
    ..NOTHING
};

impl ExtrudeForm {
    fn blank(state: &AppState, sketch: FeatureId) -> ExtrudeForm {
        let scope = state.document.param_scope();
        ExtrudeForm {
            editing: None,
            sketch,
            profiles: ProfileInput::Sketch(state.default_profiles(sketch)),
            profiles_changed: false,
            profiles_lost: false,
            thin: false,
            tangent_chain: true,
            start: StartKind::ProfilePlane,
            start_offset: Num::new(FieldKey::StartVersatz, 0.0, None, &scope),
            start_object: None,
            direction: DirectionKind::OneSide,
            full_length: false,
            sides: [
                SideForm::new(false, DEFAULT_DISTANCE, 0.0, &scope),
                SideForm::new(true, DEFAULT_DISTANCE, 0.0, &scope),
            ],
            wall: Num::new(FieldKey::Wandstaerke, DEFAULT_WALL, None, &scope),
            location: WallLocation::Side1,
            op: BodyOp::NewBody,
            op_chosen: false,
            auto: false,
            overrides: Vec::new(),
            active: ActiveField::Profiles,
            seen_select: state.browser_select,
            seen_body: state.selected_body,
            face_frame: None,
            touch: None,
            frame: None,
            center: None,
            center_key: None,
            shown: [Some(DEFAULT_DISTANCE), None],
            shown_start: 0.0,
            shown_taper: 0.0,
            object_shift: None,
            grip_backup: None,
            error: None,
        }
    }

    /// Fenster zum Anlegen aus der Skizze `sketch`. `picked` ist die Auswahl beim Öffnen: eine
    /// ebene Körperfläche wird das Profil, eine Skizzenkurve ebenso (dann „Dünne Extrusion“,
    /// wie Fusion bei offenen Kurven); sonst ist wie bisher ein einziges Profil vorgewählt.
    pub fn new_create(state: &AppState, sketch: FeatureId, picked: Option<Pick>) -> ExtrudeForm {
        let mut f = ExtrudeForm::blank(state, sketch);
        match picked {
            Some(Pick::Face(p)) if !state.is_mesh(p.body) => {
                if let Some(b) = state.bodies.get(p.body)
                    && let Some(frame) = plane_of_face(&b.solid, p.face)
                    && let Ok(r) = FaceRef::from_face(&b.solid, p.face, &state.kernel.tolerance)
                {
                    f.sketch = b.source.feature;
                    f.profiles = ProfileInput::Faces(vec![r]);
                    f.face_frame = Some(frame);
                }
            }
            Some(Pick::SketchCurve { sketch, curve }) => {
                f.sketch = sketch;
                f.profiles = ProfileInput::Curves(vec![curve]);
                f.thin = true;
            }
            _ => {}
        }
        f.refresh(state);
        f
    }

    /// Hat die Skizze `sketch` kein Profil, aber Kurven, werden diese das Profil und „Dünne
    /// Extrusion“ geht an (wie Fusion bei offenen Kurven, Handtest 3 K5).
    fn take_open_curves(&mut self, state: &AppState, sketch: FeatureId) {
        let curves = state.open_extrude_curves(sketch);
        if !curves.is_empty() {
            self.sketch = sketch;
            self.profiles = ProfileInput::Curves(curves);
            self.thin = true;
        }
    }

    /// Fenster wie das bisherige „Skizze extrudieren“ mit Profilen, Abstand und Konuswinkel
    /// (für [`crate::create_dialog::CreateDialog::ExtrudeSketch`]).
    pub fn seeded(
        state: &AppState,
        sketch: FeatureId,
        profiles: &[usize],
        height: f64,
        taper: f64,
    ) -> ExtrudeForm {
        let scope = state.document.param_scope();
        let mut f = ExtrudeForm::blank(state, sketch);
        f.profiles = ProfileInput::Sketch(profiles.to_vec());
        f.sides[0] = SideForm::new(false, height, taper, &scope);
        f.shown[0] = Some(height);
        f.refresh(state);
        f
    }

    /// Fenster zum Bearbeiten der Extrusion `id` mit ihren gespeicherten Werten und Formeln;
    /// `None`, wenn `id` keine Extrusion ist.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<ExtrudeForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::Extrude {
            sketch,
            profiles,
            height,
            taper,
            options,
        } = &feature.kind
        else {
            return None;
        };
        let scope = state.document.param_scope();
        let formulas = feature.formulas();
        let default = ExtrudeOptions::default();
        let o = options.as_deref().unwrap_or(&default);
        let mut f = ExtrudeForm::blank(state, *sketch);
        f.profiles = match profiles {
            ProfileSel::Faces(v) => ProfileInput::Faces(v.clone()),
            ProfileSel::Curves(v) => ProfileInput::Curves(v.clone()),
            ProfileSel::Index(_) | ProfileSel::Refs(_) => {
                let picked = state.selected_profile_indices(*sketch, profiles);
                f.profiles_lost = picked.is_empty();
                ProfileInput::Sketch(picked)
            }
        };
        let num = |key: FieldKey, v: f64| Num::new(key, v, formulas.get(&key).cloned(), &scope);
        f.sides[0].distance = num(FieldKey::Hoehe, *height);
        f.sides[0].taper = num(FieldKey::Verjuengung, *taper);
        f.sides[0].load_extent(&o.extent, formulas, &scope);
        match &o.start {
            ExtrudeStart::ProfilePlane => {}
            ExtrudeStart::Offset(v) => {
                f.start = StartKind::Offset;
                f.start_offset = num(FieldKey::StartVersatz, *v);
            }
            ExtrudeStart::Object(b) => {
                f.start = StartKind::Object;
                f.start_object = Some(b.clone());
            }
        }
        match &o.direction {
            ExtrudeDirection2::OneSide => {}
            ExtrudeDirection2::TwoSides(s) => {
                f.direction = DirectionKind::TwoSides;
                f.sides[1].distance = num(FieldKey::Abstand2, s.distance);
                f.sides[1].taper = num(FieldKey::Verjuengung2, s.taper);
                f.sides[1].load_extent(&s.extent, formulas, &scope);
            }
            ExtrudeDirection2::Symmetric { full_length } => {
                f.direction = DirectionKind::Symmetric;
                f.full_length = *full_length;
            }
        }
        if let Some(t) = &o.thin {
            f.thin = true;
            f.wall = num(FieldKey::Wandstaerke, t.thickness);
            f.location = t.location;
            f.tangent_chain = t.tangent_chain;
        }
        f.op = o.op;
        f.op_chosen = true;
        let stored = match &o.participants {
            Participants::Auto => {
                f.auto = true;
                Vec::new()
            }
            Participants::Fixed(v) => v.clone(),
        };
        f.editing = Some(Editing {
            id,
            name: feature.name.clone(),
            version: feature.version(),
            profiles: profiles.clone(),
            stored,
        });
        f.shown[0] = Some(*height);
        f.refresh(state);
        Some(f)
    }

    /// Die bearbeitete Extrusion (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = &e.name),
            None => tr!("extrude-title"),
        }
    }

    /// Platz zum Abdocken: eigene Plätze für Anlegen und Bearbeiten (wie die übrigen Fenster).
    pub fn dock_key(&self) -> &'static str {
        if self.editing.is_some() {
            "edit_extrude"
        } else {
            "extrude"
        }
    }

    /// Kennung des Fensters (dieselbe wie die bisherigen Fenster „Skizze extrudieren“ und
    /// „bearbeiten“, damit Lage und Größe bleiben).
    pub fn window_id(&self) -> egui::Id {
        match &self.editing {
            Some(e) => egui::Id::unique(("feature_dialog", e.id)),
            None => egui::Id::unique(("create_dialog", "extrude")),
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

    pub fn active(&self) -> ActiveField {
        self.active
    }

    /// Macht `f` zum Feld, das Klicks bekommt.
    pub fn set_active(&mut self, f: ActiveField) {
        self.active = f;
    }

    pub fn is_thin(&self) -> bool {
        self.thin
    }

    pub fn set_thin(&mut self, thin: bool) {
        self.thin = thin;
    }

    pub fn direction(&self) -> DirectionKind {
        self.direction
    }

    pub fn set_direction(&mut self, d: DirectionKind) {
        self.direction = d;
        if d == DirectionKind::Symmetric {
            self.sides[0].extent = ExtentKind::Distance;
        }
    }

    /// Setzt den Start wie die Auswahlliste: neu auf „Objekt“ ist die Auswahl leer und das Feld
    /// aktiv (wie Fusion, Handtest A6).
    pub fn set_start(&mut self, s: StartKind) {
        if s == StartKind::Object && self.start != StartKind::Object {
            self.start_object = None;
            self.active = ActiveField::StartObject;
        }
        self.start = s;
    }

    /// Setzt den Grenztyp der Seite `side` (0 oder 1).
    pub fn set_extent(&mut self, side: usize, e: ExtentKind) {
        if let Some(s) = self.sides.get_mut(side) {
            s.extent = e;
        }
    }

    /// Setzt das Objekt von „Auf Objekt“ der Seite `side`.
    pub fn set_target(&mut self, side: usize, t: ExtentTarget) {
        if let Some(s) = self.sides.get_mut(side) {
            s.target = Some(t);
        }
    }

    /// Das gewählte Startobjekt (bei Start „Objekt“).
    pub fn start_object(&self) -> Option<&PlaneBase> {
        self.start_object.as_ref()
    }

    pub fn set_start_object(&mut self, b: PlaneBase) {
        self.start_object = Some(b);
    }

    pub fn op(&self) -> BodyOp {
        self.op
    }

    /// Wählt die Operation selbst (danach folgt sie keinem Vorschlag mehr).
    pub fn set_op(&mut self, op: BodyOp) {
        self.op = op;
        self.op_chosen = true;
    }

    /// Beim Bearbeiten: „Automatisch auswählen“ (`true`) oder die gespeicherten Körper.
    pub fn set_auto(&mut self, auto: bool) {
        self.auto = auto;
    }

    pub fn is_auto(&self) -> bool {
        self.auto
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
    /// gewählt sind: Dann wird nichts mehr gemischt (Handtest 2, H3).
    fn drop_resolved_mix(&mut self) {
        let mixing = matches!(&self.profiles, ProfileInput::Sketch(sel) if !sel.is_empty());
        if !mixing && self.error == Some(crate::msg!("extrude-profile-mix")) {
            self.error = None;
        }
    }

    /// Setzt das Häkchen am Körper `r` der Objekte zum Ausschneiden.
    pub fn set_body_checked(&mut self, r: BodyRef, on: bool) {
        self.overrides.retain(|(b, _)| *b != r);
        self.overrides.push((r, on));
    }

    /// Die Felder des bisherigen „Skizze extrudieren“ (Abstand und Konuswinkel der Seite 1)
    /// mit Bezeichnung und gespeichertem Wert ([`crate::create_dialog::CreateDialog::fields`]).
    pub fn legacy_fields(&self) -> Vec<(FieldKey, String, f64)> {
        let s = &self.sides[0];
        vec![
            (s.distance.key, label_of(s.distance.key), s.distance.value),
            (s.taper.key, label_of(s.taper.key), s.taper.value),
        ]
    }

    /// Der Abstand der Seite 1 wie eingegeben.
    pub fn distance_text(&self) -> &str {
        &self.sides[0].distance.text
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
        self.all_numbers()
            .into_iter()
            .find(|n| n.key == key)
            .map(|n| n.text.as_str())
    }

    fn num_mut(&mut self, key: FieldKey) -> Option<&mut Num> {
        let [s1, s2] = &mut self.sides;
        [
            &mut s1.distance,
            &mut s1.taper,
            &mut s1.offset,
            &mut s2.distance,
            &mut s2.taper,
            &mut s2.offset,
            &mut self.start_offset,
            &mut self.wall,
        ]
        .into_iter()
        .find(|n| n.key == key)
    }

    fn all_numbers(&self) -> Vec<&Num> {
        let [s1, s2] = &self.sides;
        vec![
            &s1.distance,
            &s1.taper,
            &s1.offset,
            &s2.distance,
            &s2.taper,
            &s2.offset,
            &self.start_offset,
            &self.wall,
        ]
    }

    /// Die Zahlenfelder, die das Fenster gerade zeigt (in seiner Reihenfolge).
    fn visible_numbers(&self) -> Vec<&Num> {
        let mut out = Vec::new();
        if self.start == StartKind::Offset {
            out.push(&self.start_offset);
        }
        out.extend(self.sides[0].numbers());
        if self.direction == DirectionKind::TwoSides {
            out.extend(self.sides[1].numbers());
        }
        if self.thin {
            out.push(&self.wall);
        }
        out
    }

    /// Fehlermeldung des letzten Anlegens bzw. Übernehmens.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Die Eingaben ohne Operation und Körperliste (Grundlage für Vorschlag und Berührung).
    fn base_spec(&self, state: &AppState) -> Result<ExtrudeSpec, Msg> {
        let scope = state.document.param_scope();
        let mut formulas = Formulas::new();
        // Sichtbare Felder melden ihren Fehler; ein verborgenes mit Fehler behält den
        // gespeicherten Wert und die gespeicherte Formel.
        let visible: Vec<FieldKey> = self.visible_numbers().iter().map(|n| n.key).collect();
        let mut value = |n: &Num| -> Result<f64, Msg> {
            let (v, f) = match n.read(&scope) {
                Ok(r) => r,
                Err(e) if visible.contains(&n.key) => return Err(e),
                Err(_) => (n.value, n.formula.clone()),
            };
            if let Some(f) = f {
                formulas.insert(n.key, f);
            }
            Ok(v)
        };
        let height = value(&self.sides[0].distance)?;
        let taper = taper_in_range(&self.sides[0].taper, value(&self.sides[0].taper)?)?;
        let start = match self.start {
            StartKind::ProfilePlane => ExtrudeStart::ProfilePlane,
            StartKind::Offset => ExtrudeStart::Offset(value(&self.start_offset)?),
            StartKind::Object => ExtrudeStart::Object(
                self.start_object
                    .clone()
                    .ok_or_else(|| crate::msg!("extrude-pick-start-object"))?,
            ),
        };
        let extent = if self.direction == DirectionKind::Symmetric {
            // Wie Fusion: Symmetrisch nur mit Abstand (Handtest D2).
            Extent::Distance
        } else {
            self.sides[0].extent(value(&self.sides[0].offset)?)?
        };
        let direction = match self.direction {
            DirectionKind::OneSide => ExtrudeDirection2::OneSide,
            DirectionKind::TwoSides => {
                let s = &self.sides[1];
                ExtrudeDirection2::TwoSides(Side2 {
                    extent: s.extent(value(&s.offset)?)?,
                    distance: value(&s.distance)?,
                    taper: taper_in_range(&s.taper, value(&s.taper)?)?,
                })
            }
            DirectionKind::Symmetric => ExtrudeDirection2::Symmetric {
                full_length: self.full_length,
            },
        };
        let thin = if self.thin {
            Some(Thin {
                thickness: value(&self.wall)?,
                location: self.location,
                tangent_chain: self.tangent_chain,
            })
        } else {
            None
        };
        let profiles = self.profile_sel(state)?;
        let options = ExtrudeOptions {
            start,
            extent,
            direction,
            thin,
            op: BodyOp::NewBody,
            participants: Participants::default(),
        };
        let mut spec = ExtrudeSpec {
            sketch: self.sketch,
            profiles,
            height,
            taper,
            options,
            formulas: Formulas::new(),
        };
        // Nur Formeln der Felder, die die Extrusion hat (ein verborgenes Feld entfällt).
        let keys = field_keys(&spec.kind());
        spec.formulas = formulas
            .into_iter()
            .filter(|(k, _)| keys.contains(k))
            .collect();
        Ok(spec)
    }

    /// Die Profilwahl für das Modell.
    fn profile_sel(&self, state: &AppState) -> Result<ProfileSel, Msg> {
        if let Some(e) = &self.editing
            && !self.profiles_changed
        {
            if matches!(self.profiles, ProfileInput::Curves(_)) && !self.thin {
                return Err(crate::msg!("extrude-curves-need-thin"));
            }
            return Ok(e.profiles.clone());
        }
        let sel = match &self.profiles {
            ProfileInput::Sketch(sel) => state.profiles_selection(self.sketch, sel),
            ProfileInput::Faces(v) => ProfileSel::Faces(v.clone()),
            ProfileInput::Curves(v) => {
                if !self.thin {
                    return Err(crate::msg!("extrude-curves-need-thin"));
                }
                ProfileSel::Curves(v.clone())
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

    /// Alle Körper der Liste „Objekte zum Ausschneiden“ mit Häkchen: die vom Werkzeug wirklich
    /// berührten ([`planora_feature::extrude_touched_bodies`], nicht nur über die Hülle), beim
    /// Bearbeiten dazu die gespeicherten. Anfangs angehakt: beim Anlegen die mit dem Auge
    /// eingeblendeten, beim Bearbeiten die gespeicherten.
    ///
    /// Beim Bearbeiten stehen die gespeicherten Körper in ihrer Reihenfolge vorn und neu berührte
    /// hinten: Öffnen und Übernehmen ordnet die Beteiligten (und damit ihre Plätze) nicht um.
    pub fn body_list(&self, state: &AppState) -> Vec<(BodyRef, bool)> {
        let mut list: Vec<BodyRef> = self
            .editing
            .as_ref()
            .map(|e| e.stored.clone())
            .unwrap_or_default();
        for r in self.touch.iter().flat_map(|t| &t.touched) {
            if !list.contains(r) {
                list.push(*r);
            }
        }
        list.into_iter()
            .map(|r| {
                let on = match self.overrides.iter().find(|(b, _)| *b == r) {
                    Some((_, on)) => *on,
                    None => match &self.editing {
                        Some(e) => e.stored.contains(&r),
                        None => state.document.body_shown(r),
                    },
                };
                (r, on)
            })
            .collect()
    }

    /// Die vollständigen Eingaben für [`AppState::create_extrude`] bzw.
    /// [`AppState::apply_extrude_edit`]; sonst der Grund, warum es noch nicht geht.
    pub fn spec(&self, state: &AppState) -> Result<ExtrudeSpec, Msg> {
        let mut spec = self.base_spec(state)?;
        let op = if self.op_chosen {
            self.op
        } else {
            self.touch
                .as_ref()
                .map_or(BodyOp::NewBody, |t| t.suggestion)
        };
        spec.options.op = op;
        spec.options.participants = if op == BodyOp::NewBody {
            Participants::default()
        } else if self.editing.is_some() && self.auto {
            Participants::Auto
        } else {
            Participants::Fixed(
                self.body_list(state)
                    .into_iter()
                    .filter(|(_, on)| *on)
                    .map(|(r, _)| r)
                    .collect(),
            )
        };
        Ok(spec)
    }

    /// Rechnet Vorschlag, berührte Körper und Lage zum Stand der Eingaben neu (nur nach einer
    /// Änderung der Eingaben oder des Modells).
    fn refresh(&mut self, state: &AppState) {
        self.drop_resolved_mix();
        let scope = state.document.param_scope();
        for (i, s) in self.sides.iter().enumerate() {
            self.shown[i] = match s.extent {
                ExtentKind::Distance => s.distance.read(&scope).ok().map(|r| r.0).or(self.shown[i]),
                _ => None,
            };
        }
        if let Ok((v, _)) = self.start_offset.read(&scope) {
            self.shown_start = v;
        }
        if let Ok((v, _)) = self.sides[0].taper.read(&scope) {
            self.shown_taper = v;
        }
        self.frame = match &self.profiles {
            ProfileInput::Faces(refs) => {
                // Beim Bearbeiten steht die Lage der Fläche noch nicht fest: aus dem Körper lösen.
                if self.face_frame.is_none() {
                    self.face_frame = refs.first().and_then(|r| {
                        base_frame(state, &PlaneBase::Face(r.clone()), self.editing())
                    });
                }
                self.face_frame
            }
            _ => state.document.sketch_of(self.sketch).map(|sk| *sk.frame()),
        };
        let center_key = (
            self.profiles.clone(),
            self.sketch,
            // Steigt bei jeder Änderung und auch bei Rückgängig/Wiederholen (`Document::restore`
            // setzt ihn auf den laufenden Stand + 1, nie auf den des Bilds; Review N3).
            state.document.model_edit_count(),
            self.frame,
            self.editing(),
        );
        if self.center_key.as_ref() != Some(&center_key) {
            self.center = self.profile_center(state);
            self.center_key = Some(center_key);
        }
        self.object_shift = match (self.start, &self.start_object, self.frame) {
            // Auch eine schräge Startebene (wie Fusion, Handtest D6): Der Griff steht dort, wo
            // die Normale durch die Profilmitte die Ebene trifft.
            (StartKind::Object, Some(base), Some(f)) => base_frame(state, base, self.editing())
                .filter(|pf| pf.z.dot(f.z).abs() >= 1e-3)
                .map(|pf| {
                    let c = self.center.unwrap_or(f.origin);
                    (pf.origin - c).dot(pf.z) / f.z.dot(pf.z)
                }),
            _ => None,
        };
        let Ok(base) = self.base_spec(state) else {
            return;
        };
        // Berührt wird je nach gewählter Operation geprüft: Ausschneiden und Schnittmenge
        // brauchen gemeinsames Volumen; sonst zählt auch Fläche an Fläche (Verbinden).
        let mut probe = base.clone();
        if self.op_chosen && matches!(self.op, BodyOp::Cut | BodyOp::Intersect) {
            probe.options.op = self.op;
        }
        let key = (probe.kind(), state.document.model_edit_count());
        // Beim Ziehen am Griff bleiben die berührten Körper vom letzten Stand (die Probe rechnet
        // Boolesche Operationen), nur der Vorschlag folgt der Richtung; nach dem Loslassen
        // rechnet das nächste Bild neu (der Schlüssel bleibt bis dahin der alte).
        let dragging = state
            .extrude_grip
            .as_ref()
            .is_some_and(ExtrudeGrips::dragging);
        let stale = self.touch.as_ref().is_none_or(|t| t.key != key);
        if stale
            && dragging
            && let Some(t) = self.touch.as_mut()
        {
            let touched = t.touched.clone();
            t.suggestion = suggest_op_with(state, &base, || touched);
        } else if stale {
            let editing = self.editing();
            match planora_feature::extrude_touched_bodies(&state.document, &key.0, editing) {
                Ok(touched) => {
                    let suggestion = suggest_op_with(state, &base, || touched.clone());
                    self.touch = Some(Touch {
                        key,
                        touched,
                        suggestion,
                    });
                }
                // Das Werkzeug lässt sich nicht bauen (etwa Konus zu groß): Liste und Vorschlag
                // bleiben vom letzten Stand, statt still auf „Neuer Körper“ zu springen
                // (Handtest F1); die Meldung zeigt die Vorschau.
                Err(_) => match self.touch.as_mut() {
                    Some(t) => t.key = key,
                    None => {
                        let suggestion = suggest_op_with(state, &base, Vec::new);
                        self.touch = Some(Touch {
                            key,
                            touched: Vec::new(),
                            suggestion,
                        });
                    }
                },
            }
        }
        if !self.op_chosen
            && let Some(t) = &self.touch
        {
            self.op = t.suggestion;
        }
    }

    /// Lage der Ziehgriffe ([`crate::extrude_grip`]): Ursprung der Extrusion (Profilebene, bei
    /// „Versatz“ bzw. „Objekt“ verschoben), Richtung, Abstände und Konuswinkel; `None`, solange
    /// die Lage oder der Abstand der Seite 1 nicht feststeht (auch bei Grenztyp „Auf Objekt“
    /// und „Alle“, die keinen Abstand haben).
    pub fn grip(&self) -> Option<ExtrudeGripSpec> {
        let frame = self.frame?;
        let shift = match self.start {
            StartKind::ProfilePlane => 0.0,
            StartKind::Offset => self.shown_start,
            StartKind::Object => self.object_shift?,
        };
        let side1 = self.shown[0]?;
        // Der Griff sitzt in der Mitte der Profile (auf die Profilebene gelegt), wie in Fusion.
        let base = self.center.map_or(frame.origin, |c| {
            c - frame.z * (c - frame.origin).dot(frame.z)
        });
        Some(ExtrudeGripSpec {
            origin: base + frame.z * shift,
            dir: frame.z,
            side1,
            side2: (self.direction == DirectionKind::TwoSides)
                .then_some(self.shown[1])
                .flatten(),
            taper_handle: true,
            taper: self.shown_taper,
        })
    }

    /// Mitte der gewählten Profile, auf dem Profil wie in Fusion (Handtest A1, Handtest 2 H4):
    /// bei Skizzenprofilen und Flächen der Flächenschwerpunkt, liegt er nicht auf dem Material
    /// (Ring: im Loch), der nächste Punkt mitten im Material ([`region_point`]); bei Kurven die
    /// Mitte des Zugs ([`chain_middle`]). `None` ohne Wahl.
    fn profile_center(&self, state: &AppState) -> Option<DVec3> {
        match &self.profiles {
            ProfileInput::Sketch(sel) => {
                let sk = state.document.sketch_of(self.sketch)?;
                let extracted = state.profile_cache.get(sk);
                let regions: Vec<Region> = sel
                    .iter()
                    .filter_map(|&i| extracted.profiles.get(i))
                    .map(|p| {
                        (
                            p.outer.sample(64),
                            p.holes.iter().map(|h| h.sample(64)).collect(),
                        )
                    })
                    .collect();
                let c = region_point(&regions)?;
                let f = sk.frame();
                Some(f.origin + f.x * c.x + f.y * c.y)
            }
            ProfileInput::Faces(refs) if !refs.is_empty() => self
                .faces_center(state, refs)
                .or_else(|| Some(refs.iter().map(|r| r.hint).sum::<DVec3>() / refs.len() as f64)),
            ProfileInput::Curves(v) if !v.is_empty() => {
                let sk = state.document.sketch_of(self.sketch)?;
                let lines: Vec<Vec<DVec2>> =
                    v.iter().filter_map(|c| sk.curve_polyline(*c, 64)).collect();
                let c = chain_middle(lines)?;
                let f = sk.frame();
                Some(f.origin + f.x * c.x + f.y * c.y)
            }
            _ => None,
        }
    }

    /// Mitte gewählter ebener Flächen in der Ebene der ersten ([`region_point`]; Flächen in
    /// anderen Ebenen zählen nicht mit); `None`, wenn sich eine Fläche nicht lösen lässt.
    fn faces_center(&self, state: &AppState, refs: &[FaceRef]) -> Option<DVec3> {
        let frame = self.frame?;
        let tol = &state.kernel.tolerance;
        let before;
        let solids: Vec<&planora_kernel::Solid> = match self.editing() {
            Some(id) => {
                before = state.document.visible_bodies_before(id);
                before.iter().map(|v| v.solid).collect()
            }
            None => crate::plane_dialog::solids(state),
        };
        let to_plane = |pf: &Frame, q: DVec2| {
            let p = pf.origin + pf.x * q.x + pf.y * q.y - frame.origin;
            DVec2::new(p.dot(frame.x), p.dot(frame.y))
        };
        let mut regions: Vec<Region> = Vec::with_capacity(refs.len());
        for r in refs {
            let found = planora_feature::resolve_face(&solids, r, tol).ok()?;
            let (profile, pf) =
                planora_kernel::planar_face_profile(solids[found.body], found.face, tol).ok()?;
            // Nur Flächen in der Ebene des Griffs (der ersten Fläche) zählen; eine Fläche in einer
            // anderen Ebene würde verzerrt hineinprojiziert (Review M4).
            let coplanar = pf.z.dot(frame.z).abs() >= 1.0 - 1e-9
                && (pf.origin - frame.origin).dot(frame.z).abs() <= tol.linear * 4.0;
            if !coplanar {
                continue;
            }
            let map = |l: &planora_kernel::ProfileLoop| {
                l.sample(64).into_iter().map(|q| to_plane(&pf, q)).collect()
            };
            regions.push((map(&profile.outer), profile.holes.iter().map(map).collect()));
        }
        let c = region_point(&regions)?;
        Some(frame.origin + frame.x * c.x + frame.y * c.y)
    }

    /// Meldet die Lage der Ziehgriffe an die Ansicht (jedes Bild, nach Neuberechnung der Lage).
    pub fn publish_grip(&mut self, state: &mut AppState) {
        self.refresh(state);
        state.extrude_grip = self
            .grip()
            .map(|spec| ExtrudeGrips::follow(state.extrude_grip, spec));
    }

    fn grip_num(&mut self, i: usize) -> &mut Num {
        match i {
            0 => &mut self.sides[0].distance,
            1 => &mut self.sides[1].distance,
            _ => &mut self.sides[0].taper,
        }
    }

    /// Übernimmt den Wert eines Zugs am Griff in sein Feld (die Zahl ersetzt eine Formel) und
    /// rechnet Vorschlag und Lage neu; Esc stellt das Feld samt Formel zurück. `true`, wenn
    /// sich ein Feld geändert hat.
    pub fn take_grip(&mut self, state: &mut AppState) -> bool {
        let Some(g) = state.extrude_grip.as_mut() else {
            return false;
        };
        let cancelled = g.take_cancel();
        let moved = g.take_move();
        let dragging = g.dragging();
        let mut changed = false;
        if cancelled && let Some((i, old)) = self.grip_backup.take() {
            *self.grip_num(i) = old;
            changed = true;
        } else if let Some(mv) = moved {
            let (i, v) = match mv {
                GripMove::Side1(v) => (0, v),
                GripMove::Side2(v) => (1, v),
                GripMove::Taper(v) => (2, v),
            };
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
            Ok(spec) => {
                pv.request(state, spec, self.editing());
            }
            Err(_) => pv.clear(),
        }
        let dragging = state
            .extrude_grip
            .as_ref()
            .is_some_and(ExtrudeGrips::dragging);
        pv.tick(state, dragging);
        state.extrude_preview = Some(pv);
    }

    /// Wie viele spätere Schritte das Übernehmen umhängt (nur beim Bearbeiten).
    pub fn later_steps(&self, state: &AppState) -> usize {
        match (&self.editing, self.spec(state)) {
            (Some(e), Ok(spec)) => affected_later_steps(state, e.id, &spec),
            _ => 0,
        }
    }

    /// Filter der Ansicht für das aktive Feld; `None` bei Skizzenprofilen (Profilwahl).
    fn view_filter(&self) -> Option<PickFilter> {
        match (self.active, &self.profiles) {
            (ActiveField::Profiles, ProfileInput::Sketch(_)) => None,
            (ActiveField::Profiles, ProfileInput::Faces(_)) => Some(PickFilter::FACES),
            (ActiveField::Profiles, ProfileInput::Curves(_)) => Some(PickFilter {
                sketch_curves: true,
                ..NOTHING
            }),
            (ActiveField::StartObject, _) => Some(PickFilter::BASES),
            (ActiveField::Target(_), _) => Some(PickFilter {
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
            ActiveField::Profiles => self.toggle_profile(state, click),
            ActiveField::StartObject => base_of_click(state, click).map(|b| {
                self.start_object = Some(b);
                self.active = ActiveField::Profiles;
            }),
            ActiveField::Target(i) => target_of_click(state, click).map(|t| {
                self.sides[i.min(1)].target = Some(t);
                self.active = ActiveField::Profiles;
            }),
        };
        self.error = result.err();
    }

    /// Schaltet eine Fläche bzw. Kurve der Profilwahl um.
    fn toggle_profile(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        // Bei Skizzenprofilen nimmt ein Klick auf eine ebene Fläche oder eine Kurve diese als
        // Profil (Handtest A6). Mischen geht nicht: erst die Skizzenprofile abwählen.
        if let (
            ProfileInput::Sketch(sel),
            PlaneClick::View(Pick::Face(_) | Pick::SketchCurve { .. }),
        ) = (&self.profiles, click)
        {
            if !sel.is_empty() {
                return Err(crate::msg!("extrude-profile-mix"));
            }
            self.profiles = match click {
                PlaneClick::View(Pick::Face(_)) => ProfileInput::Faces(Vec::new()),
                _ => {
                    // Offene Kurven gehen nur dünn (wie Fusion).
                    self.thin = true;
                    ProfileInput::Curves(Vec::new())
                }
            };
        }
        match (&mut self.profiles, click) {
            (ProfileInput::Faces(v), PlaneClick::View(Pick::Face(p))) => {
                let b = state
                    .bodies
                    .get(p.body)
                    .filter(|_| !state.is_mesh(p.body))
                    .ok_or_else(|| crate::msg!("extrude-face-not-planar"))?;
                if plane_of_face(&b.solid, p.face).is_none() {
                    return Err(crate::msg!("extrude-face-not-planar"));
                }
                let r = FaceRef::from_face(&b.solid, p.face, &state.kernel.tolerance)
                    .map_err(|e| Msg::Raw(e.to_string()))?;
                match v.iter().position(|x| *x == r) {
                    Some(i) => {
                        v.remove(i);
                    }
                    None => v.push(r),
                }
                if v.len() == 1 {
                    self.sketch = b.source.feature;
                    self.face_frame = plane_of_face(&b.solid, p.face);
                }
            }
            (ProfileInput::Curves(v), PlaneClick::View(Pick::SketchCurve { sketch, curve })) => {
                if sketch != self.sketch {
                    v.clear();
                    self.sketch = sketch;
                }
                match v.iter().position(|c| *c == curve) {
                    Some(i) => {
                        v.remove(i);
                    }
                    None => v.push(curve),
                }
            }
            _ => return Ok(()),
        }
        self.profiles_changed = true;
        Ok(())
    }

    /// Holt Klicks aus Ansicht und Browser ab: Profile der Skizze, das gefüllte Feld; eine im
    /// Browser neu gewählte Skizze nimmt alle ihre Profile (wie Fusion).
    fn take_clicks(&mut self, state: &mut AppState) {
        if let (ActiveField::Profiles, ProfileInput::Sketch(sel)) =
            (self.active, &mut self.profiles)
            && profile_pick::take_click(state, self.sketch, sel)
        {
            self.profiles_changed = true;
        }
        if state.extrude_view_pick
            && let Some(click) = state.plane_pick.as_mut().and_then(|p| p.clicked.take())
        {
            self.take_click(state, click);
        }
        if state.browser_select != self.seen_select {
            self.seen_select = state.browser_select;
            if let Some((_, id)) = state.browser_select
                && self.active == ActiveField::Profiles
            {
                self.take_whole_sketch(state, id);
            }
        }
        // Ein ganzer Körper (Browser) ist kein Objekt für „Auf Objekt“ (Ruling 10).
        if state.selected_body != self.seen_body {
            self.seen_body = state.selected_body;
            if let ActiveField::Target(_) = self.active
                && state.selected_body.is_some()
            {
                state.selected_body = None;
                self.seen_body = None;
                self.error = Some(crate::msg!("extrude-target-unsupported"));
            }
        }
    }

    /// Nimmt alle Profile der Skizze `id` (im Browser gewählt), wenn sie vor der bearbeiteten
    /// Extrusion liegt.
    pub fn take_whole_sketch(&mut self, state: &AppState, id: FeatureId) {
        let Some(sk) = state.document.sketch_of(id) else {
            return;
        };
        if !matches!(
            state.document.feature(id).map(|f| &f.kind),
            Some(FeatureKind::Sketch(_))
        ) {
            return;
        }
        if let Some(e) = &self.editing {
            let (Some(a), Some(b)) = (state.document.index_of(id), state.document.index_of(e.id))
            else {
                return;
            };
            if a >= b {
                return;
            }
        }
        let n = state.profile_cache.get(sk).profiles.len();
        self.sketch = id;
        self.profiles = ProfileInput::Sketch((0..n).collect());
        // Ohne Profil die offenen Kurven (dünn, Handtest 3 K5).
        self.take_open_curves(state, id);
        self.profiles_changed = true;
        self.profiles_lost = false;
    }

    /// Meldet Profilwahl bzw. Wahlmodus der Ansicht für das aktive Feld an.
    fn publish(&self, state: &mut AppState) {
        match self.view_filter() {
            None => {
                if let ProfileInput::Sketch(sel) = &self.profiles {
                    profile_pick::publish(state, self.sketch, sel);
                }
                // Neben den Skizzenprofilen wählt ein Klick neben ein Profil eine ebene Fläche
                // oder eine Skizzenkurve (Handtest A6, [`PROFILE_EXTRA`]).
                state.plane_pick = Some(PlanePick {
                    filter: PROFILE_EXTRA,
                    clicked: None,
                    preview: None,
                    grip: None,
                    second: None,
                });
                state.extrude_view_pick = true;
            }
            Some(filter) => {
                state.profile_pick = None;
                state.plane_pick = Some(PlanePick {
                    filter,
                    clicked: None,
                    preview: None,
                    grip: None,
                    second: None,
                });
                state.extrude_view_pick = true;
            }
        }
    }

    /// Beendet den Wahlmodus des Fensters (geschlossen).
    pub fn finish(state: &mut AppState) {
        state.extrude_grip = None;
        state.extrude_preview = None;
        if state.extrude_view_pick {
            state.plane_pick = None;
            state.extrude_view_pick = false;
            state.set_hover(None);
        }
    }

    /// Legt die Extrusion an bzw. übernimmt die Bearbeitung; `true` bei Erfolg (das Fenster
    /// schließt), sonst steht der Grund im Fenster und in der Statuszeile.
    pub fn run(&mut self, state: &mut AppState) -> bool {
        self.refresh(state);
        state.message = None;
        let spec = match self.spec(state) {
            Ok(s) => s,
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e);
                return false;
            }
        };
        let result = match &self.editing {
            None => state.create_extrude(spec).map(|_| ()),
            Some(e) => {
                let current = state.document.feature(e.id).map(|f| f.version());
                if current != Some(e.version) {
                    let m = crate::feature_dialog::stale_message();
                    state.message = Some(m.text());
                    self.error = Some(m);
                    return false;
                }
                let id = e.id;
                // Ausdrücklich angehakte Körper sind eine neue Wahl (Spec §6.1).
                let repicked: Vec<BodyRef> = self
                    .overrides
                    .iter()
                    .filter(|(_, on)| *on)
                    .map(|(r, _)| *r)
                    .collect();
                state
                    .apply_extrude_edit_repicked(id, spec, &repicked)
                    .map(|_| {
                        state.end_edit_of(id);
                    })
            }
        };
        match result {
            Ok(()) => {
                self.error = None;
                true
            }
            Err(e) => {
                self.error = Some(Msg::Raw(e));
                false
            }
        }
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        if let Some(e) = &self.editing
            && state.document.feature(e.id).is_none()
        {
            ExtrudeForm::finish(state);
            return false;
        }
        // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
        let esc_taken = state
            .extrude_grip
            .as_ref()
            .is_some_and(ExtrudeGrips::esc_taken);
        self.take_clicks(state);
        self.take_grip(state);
        self.refresh(state);
        let later = self.later_steps(state);
        let bodies: Vec<(BodyRef, String, bool)> = self
            .body_list(state)
            .into_iter()
            .map(|(r, on)| (r, state.body_ref_name(r), on))
            .collect();
        let mut open = true;
        let (mut run, mut cancel) = (false, false);
        let mut errors: Vec<String> = Vec::new();
        let mut field_enter = false;
        let mut ready = false;
        let st: &AppState = state;
        let scope = st.document.param_scope();
        // Breite nach Inhalt (Handtest D3): gemessen im vorigen Durchgang, siehe unten.
        let fit_id = self.window_id().with("breite-nach-inhalt");
        let size = ctx
            .data(|d| d.get_temp::<DialogSize>(fit_id))
            .unwrap_or(DialogSize::Normal);
        let label_keys = self.label_texts();
        let mut used: f32 = 0.0;
        Dialog::new(self.title(), size)
            .dock_key(self.dock_key())
            .id(self.window_id())
            .open(&mut open)
            .show(ctx, |ui| {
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
                used = used.max(ui.scope(|ui| self.type_row(ui)).response.rect.width());
                ui.add_space(4.0);
                used = used.max(
                    ui.scope(|ui| self.profile_rows(ui, st))
                        .response
                        .rect
                        .width(),
                );
                ui.add_space(4.0);
                let g = egui::Grid::new(("extrude-grid", self.editing()))
                    .num_columns(2)
                    .min_col_width(label_w)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        if self.thin {
                            ui.label(tr!("extrude-tangent-chain"));
                            ui.checkbox(&mut self.tangent_chain, "");
                            ui.end_row();
                        }
                        self.start_rows(ui, st, &scope, &mut errors, &mut field_enter);
                        self.direction_rows(ui);
                    });
                used = used.max(g.response.rect.width());
                let two = self.direction == DirectionKind::TwoSides;
                for side in 0..if two { 2 } else { 1 } {
                    if two {
                        ui.add_space(4.0);
                        ui.strong(if side == 0 {
                            tr!("extrude-side-1")
                        } else {
                            tr!("extrude-side-2")
                        });
                    }
                    let g = egui::Grid::new(("extrude-side", side, self.editing()))
                        .num_columns(2)
                        .min_col_width(label_w)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            self.side_rows(ui, st, side, &scope, &mut errors, &mut field_enter);
                        });
                    used = used.max(g.response.rect.width());
                }
                let g = egui::Grid::new(("extrude-tail", self.editing()))
                    .num_columns(2)
                    .min_col_width(label_w)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        if self.thin {
                            number_row(ui, &mut self.wall, &scope, &mut errors, &mut field_enter);
                            ui.label(tr!("extrude-wall-location"));
                            icon_combo(
                                ui,
                                "extrude-wall-location",
                                &mut self.location,
                                &[
                                    (
                                        WallLocation::Side1,
                                        Some(IconSource::Extrude(ExtrudeIcon::WallSide1)),
                                        tr!("extrude-side-1"),
                                    ),
                                    (
                                        WallLocation::Side2,
                                        Some(IconSource::Extrude(ExtrudeIcon::WallSide2)),
                                        tr!("extrude-side-2"),
                                    ),
                                    (
                                        WallLocation::Center,
                                        Some(IconSource::Extrude(ExtrudeIcon::WallCenter)),
                                        tr!("extrude-wall-center"),
                                    ),
                                ],
                            );
                            ui.end_row();
                        }
                        ui.label(tr!("extrude-operation"));
                        let mut op = self.op;
                        if icon_combo(
                            ui,
                            "extrude-operation",
                            &mut op,
                            &[
                                (
                                    BodyOp::Join,
                                    Some(IconSource::Font(Icon::Union)),
                                    tr!("extrude-op-join"),
                                ),
                                (
                                    BodyOp::Cut,
                                    Some(IconSource::Font(Icon::Subtract)),
                                    tr!("extrude-op-cut"),
                                ),
                                (
                                    BodyOp::Intersect,
                                    Some(IconSource::Font(Icon::Intersect)),
                                    tr!("extrude-op-intersect"),
                                ),
                                (
                                    BodyOp::NewBody,
                                    Some(IconSource::Font(Icon::Box)),
                                    tr!("extrude-op-new-body"),
                                ),
                            ],
                        ) {
                            self.set_op(op);
                        }
                        ui.end_row();
                    });
                used = used.max(g.response.rect.width());
                if self.op != BodyOp::NewBody {
                    used = used.max(
                        ui.scope(|ui| self.body_rows(ui, &bodies))
                            .response
                            .rect
                            .width(),
                    );
                }
                if let Some(hint) = names_hint(&scope) {
                    ui.add_space(4.0);
                    ui.weak(hint);
                }
                if later > 0 {
                    ui.add_space(4.0);
                    ui.label(tr!("extrude-later-steps-affected", n = later));
                }
                let check = self.spec(st);
                ready = errors.is_empty() && check.is_ok();
                let dark = ui.visuals().dark_mode;
                for e in &errors {
                    ui.colored_label(error_color(dark), e);
                }
                // Fehlende Wahl (Profil steht schon unter der Liste) als Hinweis.
                if errors.is_empty()
                    && let Err(e) = &check
                    && *e != crate::msg!("create-pick-profile")
                {
                    ui.weak(e.text());
                }
                if let Some(e) = &self.error {
                    ui.colored_label(error_color(dark), e.text());
                } else if check.is_ok()
                    && let Some(e) = st.extrude_preview.as_ref().and_then(|p| p.error())
                {
                    // Dieselbe Meldung wie beim Übernehmen.
                    ui.colored_label(error_color(dark), e);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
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
                ctx.request_discard("Extrudieren: Breite nach Inhalt");
            }
        }
        self.publish(state);
        self.publish_grip(state);
        self.sync_preview(state);
        if state.extrude_preview.as_ref().is_some_and(|p| p.busy()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        if run {
            if self.run(state) {
                ExtrudeForm::finish(state);
                return false;
            }
            return true;
        }
        let stays = open && !cancel;
        if !stays {
            ExtrudeForm::finish(state);
            // Abbrechen beim Bearbeiten: Der Marker kehrt zurück (Spec §4.10).
            if let Some(id) = self.editing() {
                state.end_edit_of(id);
            }
        }
        stays
    }

    /// Typ: Extrusion oder Dünne Extrusion.
    fn type_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr!("extrude-type"));
            ui.selectable_value(&mut self.thin, false, tr!("extrude-type-solid"));
            ui.selectable_value(&mut self.thin, true, tr!("extrude-type-thin"));
        });
    }

    /// Profile: Feld (aktiv: Klicks wählen Profile), bei Skizzenprofilen Skizze und Liste.
    fn profile_rows(&mut self, ui: &mut egui::Ui, state: &AppState) {
        let summary = match &self.profiles {
            ProfileInput::Sketch(sel) => tr!("extrude-profiles-picked", n = sel.len()),
            ProfileInput::Faces(v) => tr!("extrude-faces-picked", n = v.len()),
            ProfileInput::Curves(v) => tr!("extrude-curves-picked", n = v.len()),
        };
        ui.horizontal(|ui| {
            ui.label(tr!("extrude-profiles"));
            if ui
                .selectable_label(self.active == ActiveField::Profiles, summary)
                .clicked()
            {
                self.active = ActiveField::Profiles;
            }
        });
        if let ProfileInput::Sketch(sel) = &mut self.profiles {
            let own = self
                .editing
                .as_ref()
                .and_then(|e| state.document.index_of(e.id))
                .unwrap_or(state.document.features().len());
            let before = self.sketch;
            sketch_choice(ui, state, own, &mut self.sketch);
            if self.sketch != before {
                *sel = state.default_profiles(self.sketch);
                self.profiles_changed = true;
                self.profiles_lost = false;
            }
            match state.document.sketch_of(self.sketch) {
                Some(sk) => {
                    let groups = state.profile_cache.groups(sk);
                    if profile_pick::list(ui, &state.profile_cache.get(sk), &groups, sk, sel) {
                        self.profiles_changed = true;
                        self.active = ActiveField::Profiles;
                    }
                }
                None => {
                    ui.weak(tr!("create-sketch-missing"));
                }
            }
            if self.profiles_lost && !self.profiles_changed {
                ui.weak(tr!("edit-profile-lost"));
            }
        }
    }

    /// Start mit Versatz bzw. Objekt.
    fn start_rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        scope: &ParamScope,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("extrude-start"));
        if icon_combo(
            ui,
            "extrude-start",
            &mut self.start,
            &[
                (
                    StartKind::ProfilePlane,
                    Some(IconSource::Extrude(ExtrudeIcon::StartProfile)),
                    tr!("extrude-start-profile-plane"),
                ),
                (
                    StartKind::Offset,
                    Some(IconSource::Extrude(ExtrudeIcon::StartOffset)),
                    tr!("extrude-start-offset"),
                ),
                (
                    StartKind::Object,
                    Some(IconSource::Extrude(ExtrudeIcon::StartObject)),
                    tr!("extrude-start-object"),
                ),
            ],
        ) && self.start == StartKind::Object
        {
            // Wie Fusion: neu auf „Objekt“ geschaltet ist die Auswahl leer (Handtest A6).
            self.start_object = None;
            self.active = ActiveField::StartObject;
        }
        ui.end_row();
        match self.start {
            StartKind::ProfilePlane => {}
            StartKind::Offset => number_row(ui, &mut self.start_offset, scope, errors, field_enter),
            StartKind::Object => {
                ui.label(tr!("extrude-object"));
                let text = self.start_object.as_ref().map_or_else(
                    || tr!("extrude-slot-empty"),
                    |b| describe(state, &SlotValue::Base(b.clone())),
                );
                if ui
                    .selectable_label(self.active == ActiveField::StartObject, text)
                    .on_hover_text(tr!("extrude-slot-hint"))
                    .clicked()
                {
                    self.active = ActiveField::StartObject;
                }
                ui.end_row();
            }
        }
    }

    /// Beschriftungen der linken Spalte der Raster (für ihre gemeinsame Breite).
    fn label_texts(&self) -> Vec<String> {
        let mut v = vec![
            tr!("extrude-tangent-chain"),
            tr!("extrude-start"),
            tr!("extrude-object"),
            tr!("extrude-direction"),
            tr!("extrude-measurement"),
            tr!("extrude-extent"),
            tr!("extrude-extend"),
            tr!("extrude-flip"),
            tr!("extrude-wall-location"),
            tr!("extrude-operation"),
        ];
        v.push(label_of(self.start_offset.key));
        v.push(label_of(self.wall.key));
        for s in &self.sides {
            for n in [&s.distance, &s.offset, &s.taper] {
                v.push(label_of(n.key));
            }
        }
        v
    }

    /// Richtung (+ Messung bei Symmetrisch).
    fn direction_rows(&mut self, ui: &mut egui::Ui) {
        ui.label(tr!("extrude-direction"));
        icon_combo(
            ui,
            "extrude-direction",
            &mut self.direction,
            &[
                (
                    DirectionKind::OneSide,
                    Some(IconSource::Extrude(ExtrudeIcon::OneSide)),
                    tr!("extrude-direction-one"),
                ),
                (
                    DirectionKind::TwoSides,
                    Some(IconSource::Extrude(ExtrudeIcon::TwoSides)),
                    tr!("extrude-direction-two"),
                ),
                (
                    DirectionKind::Symmetric,
                    Some(IconSource::Extrude(ExtrudeIcon::Symmetric)),
                    tr!("extrude-direction-symmetric"),
                ),
            ],
        );
        ui.end_row();
        if self.direction == DirectionKind::Symmetric {
            self.sides[0].extent = ExtentKind::Distance;
        }
        if self.direction == DirectionKind::Symmetric {
            ui.label(tr!("extrude-measurement"));
            combo(
                ui,
                "extrude-measurement",
                &mut self.full_length,
                &[
                    (false, tr!("extrude-half-length")),
                    (true, tr!("extrude-whole-length")),
                ],
            );
            ui.end_row();
        }
    }

    /// Grenztyp der Seite `side` mit Abstand bzw. Objekt, Dehnen und Versatz bzw. Umkehren;
    /// dazu der Konuswinkel.
    fn side_rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        side: usize,
        scope: &ParamScope,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        let active = self.active == ActiveField::Target(side);
        // Symmetrisch gibt es wie in Fusion nur mit Abstand: kein Grenztyp (Handtest D2).
        let symmetric = self.direction == DirectionKind::Symmetric;
        let s = &mut self.sides[side];
        let chosen = if symmetric {
            s.extent = ExtentKind::Distance;
            false
        } else {
            ui.label(tr!("extrude-extent"));
            let chosen = icon_combo(
                ui,
                ("extrude-extent", side),
                &mut s.extent,
                &[
                    (
                        ExtentKind::Distance,
                        Some(IconSource::Extrude(ExtrudeIcon::ExtentDistance)),
                        ExtentKind::Distance.label(),
                    ),
                    (
                        ExtentKind::ToObject,
                        Some(IconSource::Extrude(ExtrudeIcon::ExtentToObject)),
                        ExtentKind::ToObject.label(),
                    ),
                    (
                        ExtentKind::All,
                        Some(IconSource::Extrude(ExtrudeIcon::ExtentAll)),
                        ExtentKind::All.label(),
                    ),
                ],
            );
            ui.end_row();
            chosen
        };
        let mut activate = chosen && s.extent == ExtentKind::ToObject && s.target.is_none();
        match s.extent {
            ExtentKind::Distance => number_row(ui, &mut s.distance, scope, errors, field_enter),
            ExtentKind::ToObject => {
                ui.label(tr!("extrude-object"));
                let text = s
                    .target
                    .as_ref()
                    .map_or_else(|| tr!("extrude-slot-empty"), |t| target_text(state, t));
                if ui
                    .selectable_label(active, text)
                    .on_hover_text(tr!("extrude-slot-hint"))
                    .clicked()
                {
                    activate = true;
                }
                ui.end_row();
                ui.label(tr!("extrude-extend"));
                combo(
                    ui,
                    ("extrude-extend", side),
                    &mut s.extend,
                    &[
                        (ExtendMode::SelectedFace, tr!("extrude-extend-selected")),
                        (ExtendMode::AdjacentFaces, tr!("extrude-extend-adjacent")),
                    ],
                );
                ui.end_row();
                number_row(ui, &mut s.offset, scope, errors, field_enter);
            }
            ExtentKind::All => {
                ui.label(tr!("extrude-flip"));
                ui.checkbox(&mut s.flip, "");
                ui.end_row();
            }
        }
        number_row(ui, &mut s.taper, scope, errors, field_enter);
        if activate {
            self.active = ActiveField::Target(side);
        }
    }

    /// Objekte zum Ausschneiden: beim Bearbeiten der Umschalter, dann die Körper mit Häkchen.
    fn body_rows(&mut self, ui: &mut egui::Ui, bodies: &[(BodyRef, String, bool)]) {
        ui.add_space(4.0);
        ui.label(tr!("extrude-objects-to-cut"));
        if self.editing.is_some() {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.auto, true, tr!("extrude-participants-auto"));
                ui.radio_value(&mut self.auto, false, tr!("extrude-participants-fixed"));
            });
            if self.auto {
                return;
            }
        }
        // Verbinden ohne Körper ergibt wie in Fusion einen neuen Körper: sagen (Handtest A7).
        if self.op == BodyOp::Join && !bodies.iter().any(|(_, _, on)| *on) {
            ui.weak(tr!("extrude-join-makes-new-body"));
        }
        if bodies.is_empty() {
            ui.weak(tr!("extrude-no-body-touched"));
            return;
        }
        let mut toggled = None;
        egui::ScrollArea::vertical()
            .id_salt(("extrude-bodies", self.editing()))
            .max_height(BODY_LIST_HEIGHT)
            .show(ui, |ui| {
                for (r, name, on) in bodies {
                    let mut v = *on;
                    if ui.checkbox(&mut v, name).changed() {
                        toggled = Some((*r, v));
                    }
                }
            });
        if let Some((r, v)) = toggled {
            self.set_body_checked(r, v);
        }
    }
}

/// Auswahlliste mit festen Einträgen; `true`, wenn der Nutzer gewählt hat.
fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    choices: &[(T, String)],
) -> bool {
    let with: Vec<(T, Option<IconSource>, String)> =
        choices.iter().map(|(v, l)| (*v, None, l.clone())).collect();
    icon_combo(ui, salt, value, &with)
}

/// Auswahlliste mit Symbol vor jedem Eintrag, im Feld und in der Liste (wie Fusion, Handtest
/// D4); `true`, wenn der Nutzer gewählt hat.
fn icon_combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    choices: &[(T, Option<IconSource>, String)],
) -> bool {
    let before = *value;
    let entry = |icon: Option<IconSource>, label: &str| -> egui::Atoms<'static> {
        match icon {
            Some(i) => (icons::source_atom(i), label.to_owned()).into_atoms(),
            None => label.to_owned().into_atoms(),
        }
    };
    let current = choices
        .iter()
        .find(|(v, _, _)| v == value)
        .map(|(_, i, l)| entry(*i, l))
        .unwrap_or_default();
    egui::ComboBox::from_id_salt(salt)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (v, icon, label) in choices {
                ui.selectable_value(value, *v, entry(*icon, label));
            }
        });
    *value != before
}

/// Eine Zeile mit Bezeichnung und Formelfeld; Fehler gehen gesammelt unter das Raster.
fn number_row(
    ui: &mut egui::Ui,
    n: &mut Num,
    scope: &ParamScope,
    errors: &mut Vec<String>,
    field_enter: &mut bool,
) {
    let label = label_of(n.key);
    ui.label(&label);
    let out = FormulaField::new(("extrude-field", n.key), &mut n.text, unit_of(n.key))
        .error_below(false)
        .label(&label)
        .show(ui, scope);
    *field_enter |= crate::dialog::left_with_enter(ui, &out.response);
    if let Some(e) = out.error {
        errors.push(tr!("field-error", label = label, error = e));
    }
    ui.end_row();
}

/// Auswahl der Skizze (nur Skizzen vor dem Feature an Stelle `own`).
fn sketch_choice(ui: &mut egui::Ui, state: &AppState, own: usize, sketch: &mut FeatureId) {
    let sketches: Vec<(FeatureId, String)> = state.document.features()[..own]
        .iter()
        .filter(|f| matches!(f.kind, FeatureKind::Sketch(_)))
        .map(|f| (f.id, f.name.clone()))
        .collect();
    let current = sketches
        .iter()
        .find(|(id, _)| id == sketch)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| tr!("create-none"));
    egui::ComboBox::from_label(tr!("create-sketch"))
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (id, name) in &sketches {
                ui.selectable_value(sketch, *id, name);
            }
        });
}

/// Text des Ziels von „Auf Objekt“.
fn target_text(state: &AppState, t: &ExtentTarget) -> String {
    match t {
        ExtentTarget::Base(b) => describe(state, &SlotValue::Base(b.clone())),
        ExtentTarget::Vertex(v) => describe(
            state,
            &SlotValue::Point(PointRef::EdgeEnd {
                edge: v.edge.clone(),
                end: v.end,
            }),
        ),
    }
}

/// Ziel von „Auf Objekt“ aus einem Klick: Ebene, ebene Fläche oder Eckpunkt. Gewölbte Flächen,
/// Kanten und ganze Körper rechnet 5a nicht (Ruling 10): benannte Ablehnung.
fn target_of_click(state: &AppState, click: PlaneClick) -> Result<ExtentTarget, Msg> {
    match click {
        PlaneClick::View(Pick::Vertex { body, edge, end }) => {
            let b = state
                .bodies
                .get(body)
                .filter(|_| !state.is_mesh(body))
                .ok_or_else(|| crate::msg!("extrude-target-unsupported"))?;
            let edge = EdgeRef::from_edge(&b.solid, edge, &state.kernel.tolerance)
                .map_err(|e| Msg::Raw(e.to_string()))?;
            Ok(ExtentTarget::Vertex(VertexRef { edge, end }))
        }
        PlaneClick::View(Pick::Face(p)) => {
            let flat = state.bodies.get(p.body).is_some_and(|b| {
                !state.is_mesh(p.body) && plane_of_face(&b.solid, p.face).is_some()
            });
            if !flat {
                return Err(crate::msg!("extrude-target-unsupported"));
            }
            base_of_click(state, click).map(ExtentTarget::Base)
        }
        PlaneClick::View(Pick::Plane(_)) | PlaneClick::Standard(_) => {
            base_of_click(state, click).map(ExtentTarget::Base)
        }
        PlaneClick::View(_) => Err(crate::msg!("extrude-target-unsupported")),
    }
}

/// Bezugsrahmen von `base` (Grundebene, ebene Fläche, Konstruktionsebene); beim Bearbeiten
/// (`editing`) im Stand vor der Extrusion, sonst im aktuellen. `None`, wenn er sich nicht
/// auflösen lässt.
fn base_frame(state: &AppState, base: &PlaneBase, editing: Option<FeatureId>) -> Option<Frame> {
    let tol = &state.kernel.tolerance;
    match editing {
        Some(id) => {
            let before = state.document.visible_bodies_before(id);
            let solids: Vec<&planora_kernel::Solid> = before.iter().map(|v| v.solid).collect();
            resolve_plane_base(&state.document, base, &solids, tol).ok()
        }
        None => resolve_plane_base(
            &state.document,
            base,
            &crate::plane_dialog::solids(state),
            tol,
        )
        .ok(),
    }
}

/// Ein Bereich der Ebene: Außenrand und Löcher als geschlossene Polygone.
type Region = (Vec<DVec2>, Vec<Vec<DVec2>>);

/// Liegt `p` im Polygon `poly` (gerade-ungerade-Regel)?
fn in_polygon(poly: &[DVec2], p: DVec2) -> bool {
    let n = poly.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// Liegt `p` im Material eines der Bereiche (im Außenrand, in keinem Loch)?
fn in_regions(regions: &[Region], p: DVec2) -> bool {
    regions
        .iter()
        .any(|(outer, holes)| in_polygon(outer, p) && !holes.iter().any(|h| in_polygon(h, p)))
}

/// Zahl der Strahlen, längs derer [`region_point`] vom Schwerpunkt aus Material sucht.
const REGION_RAYS: usize = 72;

/// Punkt für den Griff auf den Bereichen `regions`: der Flächenschwerpunkt (Löcher abgezogen),
/// wenn er im Material liegt; sonst längs des Strahls vom Schwerpunkt, der am schnellsten auf
/// Material trifft, die Mitte des ersten Materialstücks (bei einem Ring: mitten im Ring an
/// seiner schmalsten Stelle, nicht im Loch und nicht am Rand). `None` ohne Fläche.
fn region_point(regions: &[Region]) -> Option<DVec2> {
    let (mut area, mut sum) = (0.0, DVec2::ZERO);
    for (outer, holes) in regions {
        let (a, c) = loop_centroid(outer);
        area += a.abs();
        sum += c * a.abs();
        for h in holes {
            let (a, c) = loop_centroid(h);
            area -= a.abs();
            sum -= c * a.abs();
        }
    }
    if area.abs() < 1e-12 {
        return None;
    }
    let c = sum / area;
    if in_regions(regions, c) {
        return Some(c);
    }
    let segments: Vec<(DVec2, DVec2)> = regions
        .iter()
        .flat_map(|(outer, holes)| std::iter::once(outer).chain(holes.iter()))
        .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
        .collect();
    let mut best: Option<(f64, DVec2)> = None;
    for k in 0..REGION_RAYS {
        let angle = std::f64::consts::TAU * k as f64 / REGION_RAYS as f64;
        let d = DVec2::new(angle.cos(), angle.sin());
        let mut ts: Vec<f64> = segments
            .iter()
            .filter_map(|&(a, b)| {
                let e = b - a;
                let den = d.perp_dot(e);
                if den.abs() < 1e-15 {
                    return None;
                }
                let t = (a - c).perp_dot(e) / den;
                let u = (a - c).perp_dot(d) / den;
                (t > 0.0 && (0.0..=1.0).contains(&u)).then_some(t)
            })
            .collect();
        ts.sort_by(f64::total_cmp);
        for w in ts.windows(2) {
            if w[1] - w[0] < 1e-9 {
                continue;
            }
            let m = c + d * (0.5 * (w[0] + w[1]));
            if in_regions(regions, m) {
                if best.is_none_or(|(t, _)| w[0] < t - 1e-9) {
                    best = Some((w[0], m));
                }
                break;
            }
        }
    }
    Some(best.map_or(c, |(_, m)| m))
}

/// Mitte eines Kurvenzugs aus den Linienzügen `lines` (Reihenfolge und Richtung beliebig): Die
/// Stücke werden an gemeinsamen Enden zu Zügen verbunden, beginnend an einem freien Ende. Bei
/// einem offenen Zug ist die Mitte der Punkt nach der halben Länge; sonst (geschlossen,
/// verzweigt, mehrere Züge) der Punkt auf den Kurven nächst dem Längenschwerpunkt. `None` ohne
/// Länge.
fn chain_middle(lines: Vec<Vec<DVec2>>) -> Option<DVec2> {
    const JOIN: f64 = 1e-6;
    let mut rest: Vec<Vec<DVec2>> = lines.into_iter().filter(|l| l.len() >= 2).collect();
    let ends = |l: &Vec<DVec2>| (l[0], l[l.len() - 1]);
    let mut chains: Vec<Vec<DVec2>> = Vec::new();
    while !rest.is_empty() {
        // Ein Stück mit freiem Anfang (oder freiem Ende, dann umgedreht) beginnt den Zug.
        let touches = |p: DVec2, skip: usize, rest: &[Vec<DVec2>]| {
            rest.iter().enumerate().any(|(j, l)| {
                let (a, b) = ends(l);
                j != skip && (a.distance(p) <= JOIN || b.distance(p) <= JOIN)
            })
        };
        let start = (0..rest.len())
            .find_map(|i| {
                let (a, b) = ends(&rest[i]);
                if !touches(a, i, &rest) {
                    Some((i, false))
                } else if !touches(b, i, &rest) {
                    Some((i, true))
                } else {
                    None
                }
            })
            .unwrap_or((0, false));
        let mut chain = rest.remove(start.0);
        if start.1 {
            chain.reverse();
        }
        while let Some((j, flip)) = rest.iter().enumerate().find_map(|(j, l)| {
            let end = chain[chain.len() - 1];
            let (a, b) = ends(l);
            if a.distance(end) <= JOIN {
                Some((j, false))
            } else if b.distance(end) <= JOIN {
                Some((j, true))
            } else {
                None
            }
        }) {
            let mut next = rest.remove(j);
            if flip {
                next.reverse();
            }
            chain.extend(next.into_iter().skip(1));
        }
        chains.push(chain);
    }
    let length = |c: &Vec<DVec2>| c.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
    let total: f64 = chains.iter().map(length).sum();
    if total <= 0.0 {
        return None;
    }
    // Ein offener Zug: der Punkt nach der halben Länge.
    if let [chain] = chains.as_slice()
        && chain[0].distance(chain[chain.len() - 1]) > JOIN
    {
        let mut left = 0.5 * total;
        for w in chain.windows(2) {
            let l = w[0].distance(w[1]);
            if l >= left && l > 0.0 {
                return Some(w[0] + (w[1] - w[0]) * (left / l));
            }
            left -= l;
        }
        return chain.last().copied();
    }
    // Geschlossen, verzweigt oder mehrere Züge (Review M6): der Punkt auf den Kurven, der dem
    // Längenschwerpunkt aller Stücke am nächsten liegt (Gleichstand: das zuerst gewählte Stück).
    let centroid = chains
        .iter()
        .flat_map(|c| c.windows(2))
        .map(|w| (w[0] + w[1]) * 0.5 * w[0].distance(w[1]))
        .sum::<DVec2>()
        / total;
    let mut best: Option<(f64, DVec2)> = None;
    for w in chains.iter().flat_map(|c| c.windows(2)) {
        let e = w[1] - w[0];
        let f = if e.length_squared() > 0.0 {
            ((centroid - w[0]).dot(e) / e.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = w[0] + e * f;
        let d = q.distance(centroid);
        if best.is_none_or(|(b, _)| d < b - 1e-9) {
            best = Some((d, q));
        }
    }
    best.map(|(_, q)| q)
}

/// Vorzeichenbehaftete Fläche und Schwerpunkt eines geschlossenen Polygons.
fn loop_centroid(pts: &[DVec2]) -> (f64, DVec2) {
    let n = pts.len();
    let (mut a, mut c) = (0.0, DVec2::ZERO);
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let w = p.perp_dot(q);
        a += w;
        c += (p + q) * w;
    }
    if a.abs() < 1e-12 {
        let mean = pts.iter().copied().sum::<DVec2>() / n.max(1) as f64;
        return (0.0, mean);
    }
    (a / 2.0, c / (3.0 * a))
}
