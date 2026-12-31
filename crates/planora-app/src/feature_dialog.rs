//! Dialog „Bearbeiten“ für ein Feature der Zeitleiste (alle Arten außer Skizzen, die im
//! Skizzen-Modus bearbeitet werden). Zahlen nehmen Komma und Punkt an.

use crate::blend_dialog::{
    ArtChoice, check_min_sizes, insert_point, min_size_for, min_text, set_first_face,
    too_many_points,
};
use crate::browser::error_color;
use crate::combine_dialog::CombineForm;
use crate::create_dialog::axis_candidates;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::ExtrudeForm;
use crate::face_edit_step;
use crate::formula_field::{
    FieldInput, FormulaField, classify, exact_field_text, names_hint, resolve_kept, stored_text,
    value_field_text,
};
use crate::hole_dialog::HoleForm;
use crate::mirror_dialog::MirrorForm;
use crate::msg::{Msg, MsgArg};
use crate::offset_face_dialog::OffsetFaceForm;
use crate::pattern_dialog::PatternForm;
use crate::replace_face_dialog::ReplaceFaceForm;
use crate::revolve_dialog::RevolveForm;
use crate::shell_dialog::ShellForm;
use crate::silhouette_dialog::SilhouetteForm;
use crate::split_body_dialog::SplitBodyForm;
use crate::split_face_dialog::SplitFaceForm;
use crate::state::{AppState, MAX_COORD_MM};
use crate::taper_dialog::TaperForm;
use crate::theme;
use crate::thread_dialog::ThreadForm;
use planora_feature::expr::number_text;
use planora_feature::{
    BlendArt, BodyRef, FeatureId, FeatureKind, FeatureStatus, FieldKey, Formulas, ParamScope,
    ParamUnit, ProfileSel, field_keys, field_label, field_unit, field_value, set_field_value,
};
use planora_i18n::{DisplayUnit, current_unit, tr};
use planora_math::DVec3;

/// Offener Bearbeiten-Dialog: eine Kopie der Feature-Art, die Zahlenfelder als Text und die
/// letzte Fehlermeldung.
#[derive(Clone, Debug)]
pub struct FeatureDialog {
    id: FeatureId,
    name: String,
    kind: FeatureKind,
    /// Zahlenfelder in der Reihenfolge von [`fields_of`].
    numbers: Vec<NumberField>,
    /// Formeln des Features beim Öffnen (eine unveränderte kaputte Formel geht mit).
    saved: Formulas,
    error: Option<Msg>,
    /// Stand des Features beim Öffnen (siehe [`planora_feature::Feature::version`]).
    version: u64,
    /// Anzeigeeinheit der Texte; nach dem Umstellen lädt der Dialog neu.
    unit: DisplayUnit,
    /// Profilwahl einer Extrusion oder Rotation (Indizes in `profiles()` der Skizze; siehe
    /// [`crate::profile_pick`]).
    profiles: ProfileChoice,
    /// Bei einer Extrusion zeigt sich das Fenster „Extrudieren“ ([`ExtrudeForm`], TP 5a).
    extrude: Option<Box<ExtrudeForm>>,
    /// Das Fenster „Drehen“ bei einer Drehung (TP 5b).
    revolve: Option<Box<RevolveForm>>,
    /// Das Fenster „Bohrung“ bei einer Bohrung (TP 11).
    hole: Option<Box<HoleForm>>,
    /// Das Fenster „Schale“, wenn der Dialog eine Schale bearbeitet (TP 13).
    shell: Option<Box<ShellForm>>,
    /// Die Fenster „Fläche versetzen“ und „Fläche ersetzen“ (TP 13 Etappe 2).
    offset_face: Option<Box<OffsetFaceForm>>,
    replace_face: Option<Box<ReplaceFaceForm>>,
    /// Das Fenster „Gewinde“, wenn der Dialog ein Gewinde an Flächen bearbeitet (TP 11 Etappe 2).
    thread: Option<Box<ThreadForm>>,
    combine: Option<Box<CombineForm>>,
    split_body: Option<Box<SplitBodyForm>>,
    split_face: Option<Box<SplitFaceForm>>,
    /// Das Fenster „Verjüngung“ (TP 13 Etappe 4).
    taper: Option<Box<TaperForm>>,
    silhouette: Option<Box<SilhouetteForm>>,
    /// Die Fenster „Anordnung“ und „Spiegeln“ (TP 12).
    pattern: Option<Box<PatternForm>>,
    mirror: Option<Box<MirrorForm>>,
    /// Körper, die der Nutzer in diesem Dialog ausdrücklich gewählt hat (auch denselben Platz wie
    /// vorher): Beim Übernehmen entfällt deren gemerkte Kennung (Spec §6.1), ein Bezug „nicht
    /// mehr vorhanden“ meint danach den Körper an diesem Platz.
    repicked: Vec<BodyRef>,
}

/// Profilwahl des Dialogs: anfangs die Flächen, die die gespeicherten Verweise heute treffen.
#[derive(Clone, Debug, Default)]
struct ProfileChoice {
    picked: Vec<usize>,
    /// Wahl oder Skizze geändert: Beim Übernehmen werden die Verweise neu geschrieben, sonst
    /// bleibt die gespeicherte Wahl unverändert (auch eine alte Profilnummer).
    changed: bool,
    /// Die gespeicherte Wahl trifft heute keine Fläche: `Some(n)` bei einer alten
    /// Profilnummer, die nur noch der alte Algorithmus kennt (Profil `n`, ab 0), `None` sonst.
    lost: Option<Option<usize>>,
}

impl ProfileChoice {
    fn of(state: &AppState, kind: &FeatureKind) -> ProfileChoice {
        let (FeatureKind::Extrude {
            sketch, profiles, ..
        }
        | FeatureKind::Revolve {
            sketch, profiles, ..
        }) = kind
        else {
            return ProfileChoice::default();
        };
        let picked = state.selected_profile_indices(*sketch, profiles);
        let lost = match (
            picked.is_empty(),
            state.document.sketch_of(*sketch),
            profiles,
        ) {
            (false, _, _) | (true, None, _) => None,
            (true, Some(sk), ProfileSel::Index(n)) => {
                Some((*n < state.profile_cache.legacy_count(sk)).then_some(*n))
            }
            // Flächen und Kurven als Profil bearbeitet erst das neue Extrudieren-Fenster (TP 5a).
            (true, Some(_), ProfileSel::Refs(_) | ProfileSel::Faces(_) | ProfileSel::Curves(_)) => {
                Some(None)
            }
        };
        ProfileChoice {
            picked,
            changed: false,
            lost,
        }
    }

    /// Meldung unter der Liste zur gespeicherten Wahl, solange sie nicht ersetzt wurde.
    fn hint(&self) -> Option<String> {
        match self.lost.filter(|_| !self.changed)? {
            Some(n) => Some(tr!("edit-profile-legacy", n = n + 1)),
            None => Some(tr!("edit-profile-lost")),
        }
    }

    /// Fehler beim Übernehmen: eine neue, leere Wahl.
    fn problem(&self) -> Option<Msg> {
        (self.changed && self.picked.is_empty()).then(|| crate::msg!("create-pick-profile"))
    }
}

/// Bezeichnung eines Zahlenfelds; der Text entsteht erst beim Zeichnen (Sprache!).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldLabel {
    /// Bezeichnung des Feldes in der Feature-Art (Bibliothek).
    Library(FieldKey),
    /// Position des n-ten Punkts (ab 1) einer variablen Rundung.
    Position(usize),
    /// Radius des n-ten Punkts (ab 1) einer variablen Rundung.
    Radius(usize),
}

impl FieldLabel {
    fn text(self, kind: &FeatureKind) -> String {
        match self {
            FieldLabel::Library(key) => field_label(kind, key).to_string(),
            FieldLabel::Position(n) => tr!("blend-field-position-n", n = n),
            FieldLabel::Radius(n) => tr!("blend-field-radius-n", n = n),
        }
    }

    /// Wie [`FieldLabel::text`], als Wert einer Meldung: die Bezeichnungen der App werden erst
    /// beim Zeichnen übersetzt, die der Bibliothek stehen als Text.
    fn arg(self, kind: &FeatureKind) -> MsgArg {
        match self {
            FieldLabel::Library(_) => MsgArg::Text(self.text(kind)),
            FieldLabel::Position(n) => {
                MsgArg::Msg(Box::new(crate::msg!("blend-field-position-n", n = n)))
            }
            FieldLabel::Radius(n) => {
                MsgArg::Msg(Box::new(crate::msg!("blend-field-radius-n", n = n)))
            }
        }
    }
}

/// Ein Zahlenfeld des Dialogs.
#[derive(Clone, Debug)]
struct NumberField {
    label: FieldLabel,
    /// Formelfähiges Feld (`None`: nur Zahlen, die Punkte der variablen Rundung).
    key: Option<FieldKey>,
    /// Einheit hinter einem Feld ohne Formel („%“ oder „mm“; Formelfelder zeigen ihre Einheit
    /// selbst).
    suffix: &'static str,
    /// Eingegebener Text (Zahl oder Formel, in der Anzeigeeinheit).
    text: String,
    /// Gespeicherter Wert (mm) und gespeicherte Formel, aus denen der Text vorbelegt wurde:
    /// Bleibt der Text unverändert, bleiben sie es auch.
    value: f64,
    formula: Option<String>,
}

impl NumberField {
    /// Der Wert eines Längenfelds ohne Formeln (Radius eines Punkts) in mm: unverändert der
    /// gespeicherte, sonst die getippte Zahl in der Anzeigeeinheit.
    fn plain_length(&self, label: &MsgArg) -> Result<f64, Msg> {
        if self.text.trim() == value_field_text(self.value, ParamUnit::Length) {
            return Ok(self.value);
        }
        plain_value(label, &self.text).map(|v| current_unit().from_display(v))
    }
}

/// Meldung, wenn sich das Feature geändert hat, seit der Dialog geöffnet wurde.
pub fn stale_message() -> Msg {
    crate::msg!("edit-stale")
}

/// Meldung eines Feldes, das nur Zahlen annimmt, bei einer Formel.
pub fn numbers_only(label: impl Into<MsgArg>) -> Msg {
    let label = label.into();
    crate::msg!("edit-numbers-only", label = label)
}

/// Die Zahlenfelder einer Feature-Art: die formelfähigen Felder ([`field_keys`]) mit ihrer
/// gespeicherten Formel (sonst dem Wert), bei der variablen Rundung die Punkte (nur Zahlen).
fn fields_of(kind: &FeatureKind, formulas: &Formulas, scope: &ParamScope) -> Vec<NumberField> {
    if let FeatureKind::Verrunden {
        art: BlendArt::RundungVariabel { punkte },
        ..
    } = kind
    {
        return punkte
            .iter()
            .enumerate()
            .flat_map(|(k, (p, r))| {
                [
                    // Anteil der Kettenlänge in %.
                    (FieldLabel::Position(k + 1), "%", *p, ParamUnit::Number),
                    (
                        FieldLabel::Radius(k + 1),
                        ParamUnit::Length.suffix(),
                        *r,
                        ParamUnit::Length,
                    ),
                ]
            })
            .map(|(label, suffix, v, unit)| NumberField {
                label,
                key: None,
                suffix,
                text: value_field_text(v, unit),
                value: v,
                formula: None,
            })
            .collect();
    }
    field_keys(kind)
        .into_iter()
        .map(|key| {
            let unit = field_unit(kind, key);
            let value = field_value(kind, key).unwrap_or(0.0);
            let formula = formulas.get(&key).cloned();
            NumberField {
                label: FieldLabel::Library(key),
                key: Some(key),
                suffix: unit.suffix(),
                // Eine gespeicherte Formel bleibt in Millimeter, wie sie getippt wurde; ein Wert
                // zeigt den Dezimaltrenner der Sprache, beides in der Anzeigeeinheit.
                text: stored_text(value, formula.as_deref(), unit, scope),
                value,
                formula,
            }
        })
        .collect()
}

/// Steht im Feld `key` unverändert die beim Öffnen gespeicherte Formel (`saved`)?
fn is_kept_broken(saved: &Formulas, key: FieldKey, text: &str) -> bool {
    saved.get(&key).is_some_and(|s| s.trim() == text.trim())
}

/// Liest eine Zahl eines Feldes ohne Formeln; der Fehlertext nennt das Feld.
fn plain_value(label: &MsgArg, text: &str) -> Result<f64, Msg> {
    match classify(text) {
        Some(FieldInput::Number(v)) => Ok(v),
        Some(FieldInput::Formula(_)) => Err(numbers_only(label.clone())),
        None => Err(crate::msg!(
            "edit-invalid-number",
            label = label.clone(),
            text = text
        )),
    }
}

/// Prüft den Betrag eines Wertes (höchstens [`MAX_COORD_MM`]).
fn check_size(label: &MsgArg, v: f64) -> Result<f64, Msg> {
    if v.abs() <= MAX_COORD_MM {
        Ok(v)
    } else {
        Err(crate::msg!(
            "edit-too-big",
            label = label.clone(),
            max = MsgArg::LenAs(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
            unit = MsgArg::Unit
        ))
    }
}

/// Platz zum Abdocken des Fensters „Bearbeiten“ je Feature-Art (getrennt vom Erzeugen-Fenster
/// derselben Art, das daneben offen sein kann). Arten ohne dieses Fenster teilen sich einen.
pub fn dock_key_of(kind: &FeatureKind) -> &'static str {
    match kind {
        FeatureKind::Box { .. } => "edit_box",
        FeatureKind::Cylinder { .. } => "edit_cylinder",
        FeatureKind::Sphere { .. } => "edit_sphere",
        FeatureKind::Cone { .. } => "edit_cone",
        FeatureKind::Extrude { .. } => "edit_extrude",
        FeatureKind::Revolve { .. } => "edit_revolve",
        FeatureKind::Verrunden {
            art: BlendArt::Rundung { .. } | BlendArt::RundungVariabel { .. },
            ..
        } => "edit_fillet",
        FeatureKind::Verrunden { .. } => "edit_chamfer",
        FeatureKind::Sketch(_)
        | FeatureKind::MeshBody { .. }
        | FeatureKind::StepBody { .. }
        | FeatureKind::PluginBody(_)
        | FeatureKind::Move { .. }
        | FeatureKind::MoveBodies(_)
        | FeatureKind::ScaleBodies(_)
        | FeatureKind::CopyBodies(_)
        | FeatureKind::RemoveBody { .. }
        | FeatureKind::Plane(_)
        | FeatureKind::Axis(_)
        | FeatureKind::Point(_)
        | FeatureKind::Ucs(_)
        | FeatureKind::Shell(_)
        | FeatureKind::OffsetFaces(_)
        | FeatureKind::Thread(_)
        | FeatureKind::ReplaceFaces(_)
        | FeatureKind::MoveFaces(_)
        | FeatureKind::Boolean { .. }
        | FeatureKind::Combine(_)
        | FeatureKind::SplitBody(_)
        | FeatureKind::SplitFace(_)
        | FeatureKind::Taper(_)
        | FeatureKind::SilhouetteSplit(_)
        | FeatureKind::Pattern(_)
        | FeatureKind::Mirror(_)
        | FeatureKind::Canvas(_) => "edit_feature",
        FeatureKind::Hole(_) => "hole",
    }
}

impl FeatureDialog {
    /// Dialog für das Feature `id`; `None` für Skizzen, Netz-Körper (Lage im Eigenschaftenfenster),
    /// STEP-Körper (keine Felder; verschoben wird über das Verschieben-Feature, P6) und unbekannte
    /// Features.
    pub fn new(state: &AppState, id: FeatureId) -> Option<FeatureDialog> {
        let f = state.document.feature(id)?;
        // Konstruktionsebenen haben ein eigenes Fenster (`plane_dialog`, Skizzen 6).
        if matches!(
            f.kind,
            FeatureKind::Sketch(_)
                | FeatureKind::MeshBody { .. }
                | FeatureKind::StepBody { .. }
                | FeatureKind::PluginBody(_)
                // „Verschieben“ (alt und neu) bearbeitet das Fenster „Verschieben/Kopieren“
                // (move_dialog.rs, TP 9); „Kopieren“ und „Entfernen“ haben keine Felder.
                | FeatureKind::Move { .. }
                | FeatureKind::MoveBodies(_)
                | FeatureKind::MoveFaces(_)
                // „Maßstab“ bekommt ein eigenes Fenster (TP 9 E3).
                | FeatureKind::ScaleBodies(_)
                | FeatureKind::CopyBodies(_)
                | FeatureKind::RemoveBody { .. }
                | FeatureKind::Plane(_)
                // Konstruktionsachsen haben ein eigenes Fenster (axis_dialog.rs).
                | FeatureKind::Axis(_)
                // Konstruktionspunkte bearbeitet das Fenster „Konstruktionsgeometrie“
                // (point_dialog.rs, TP 7 E2; `Tab::open_edit` leitet sie dorthin).
                | FeatureKind::Point(_)
                // Benutzerkoordinatensysteme ebenso (ucs_dialog.rs, TP 7 E3).
                | FeatureKind::Ucs(_)
        ) {
            return None;
        }
        Some(FeatureDialog {
            id,
            name: f.name.clone(),
            kind: f.kind.clone(),
            numbers: fields_of(&f.kind, f.formulas(), &state.document.param_scope()),
            saved: f.formulas().clone(),
            error: None,
            version: f.version(),
            unit: current_unit(),
            profiles: ProfileChoice::of(state, &f.kind),
            extrude: ExtrudeForm::edit(state, id).map(Box::new),
            revolve: RevolveForm::edit(state, id).map(Box::new),
            hole: HoleForm::edit(state, id).map(Box::new),
            shell: ShellForm::edit(state, id).map(Box::new),
            offset_face: OffsetFaceForm::edit(state, id).map(Box::new),
            replace_face: ReplaceFaceForm::edit(state, id).map(Box::new),
            thread: ThreadForm::edit(state, id).map(Box::new),
            combine: CombineForm::edit(state, id).map(Box::new),
            split_body: SplitBodyForm::edit(state, id).map(Box::new),
            split_face: SplitFaceForm::edit(state, id).map(Box::new),
            taper: TaperForm::edit(state, id).map(Box::new),
            pattern: PatternForm::edit(state, id).map(Box::new),
            mirror: MirrorForm::edit(state, id).map(Box::new),
            silhouette: SilhouetteForm::edit(state, id).map(Box::new),
            repicked: Vec::new(),
        })
    }

    /// Das Fenster „Extrudieren“, wenn der Dialog eine Extrusion bearbeitet.
    pub fn extrude_form(&self) -> Option<&ExtrudeForm> {
        self.extrude.as_deref()
    }

    /// Wie [`FeatureDialog::extrude_form`], änderbar.
    pub fn extrude_form_mut(&mut self) -> Option<&mut ExtrudeForm> {
        self.extrude.as_deref_mut()
    }

    /// Das Fenster „Drehen“, wenn der Dialog eine Drehung bearbeitet.
    pub fn revolve_form(&self) -> Option<&RevolveForm> {
        self.revolve.as_deref()
    }

    /// Wie [`FeatureDialog::revolve_form`], änderbar.
    pub fn revolve_form_mut(&mut self) -> Option<&mut RevolveForm> {
        self.revolve.as_deref_mut()
    }

    /// Das Fenster „Bohrung“, wenn der Dialog eine Bohrung bearbeitet.
    pub fn hole_form(&self) -> Option<&HoleForm> {
        self.hole.as_deref()
    }

    /// Wie [`FeatureDialog::hole_form`], änderbar.
    pub fn hole_form_mut(&mut self) -> Option<&mut HoleForm> {
        self.hole.as_deref_mut()
    }

    /// Das Fenster „Schale“, wenn der Dialog eine Schale bearbeitet.
    pub fn shell_form(&self) -> Option<&ShellForm> {
        self.shell.as_deref()
    }

    /// Wie [`FeatureDialog::shell_form`], änderbar.
    pub fn shell_form_mut(&mut self) -> Option<&mut ShellForm> {
        self.shell.as_deref_mut()
    }

    /// Das Fenster „Fläche versetzen“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn offset_face_form_mut(&mut self) -> Option<&mut OffsetFaceForm> {
        self.offset_face.as_deref_mut()
    }

    /// Das Fenster „Fläche ersetzen“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn replace_face_form_mut(&mut self) -> Option<&mut ReplaceFaceForm> {
        self.replace_face.as_deref_mut()
    }

    /// Das Fenster „Gewinde“, wenn der Dialog ein Gewinde an Flächen bearbeitet.
    pub fn thread_form_mut(&mut self) -> Option<&mut ThreadForm> {
        self.thread.as_deref_mut()
    }

    /// Das Fenster „Kombinieren“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn combine_form_mut(&mut self) -> Option<&mut CombineForm> {
        self.combine.as_deref_mut()
    }

    /// Das Fenster „Körper teilen“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn split_body_form_mut(&mut self) -> Option<&mut SplitBodyForm> {
        self.split_body.as_deref_mut()
    }

    /// Das Fenster „Fläche teilen“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn split_face_form_mut(&mut self) -> Option<&mut SplitFaceForm> {
        self.split_face.as_deref_mut()
    }

    /// Das Fenster „Verjüngung“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn taper_form_mut(&mut self) -> Option<&mut TaperForm> {
        self.taper.as_deref_mut()
    }

    /// Das Fenster „Silhouette geteilt“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn silhouette_form_mut(&mut self) -> Option<&mut SilhouetteForm> {
        self.silhouette.as_deref_mut()
    }

    /// Das Fenster „Anordnung“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn pattern_form_mut(&mut self) -> Option<&mut PatternForm> {
        self.pattern.as_deref_mut()
    }

    /// Das Fenster „Spiegeln“, wenn der Dialog einen solchen Schritt bearbeitet.
    pub fn mirror_form_mut(&mut self) -> Option<&mut MirrorForm> {
        self.mirror.as_deref_mut()
    }

    /// Bearbeitet der Dialog einen Schritt, der Flächen ändert, Körper verrechnet oder teilt?
    pub fn edits_faces(&self) -> bool {
        self.offset_face.is_some()
            || self.replace_face.is_some()
            || self.thread.is_some()
            || self.combine.is_some()
            || self.split_body.is_some()
            || self.split_face.is_some()
            || self.taper.is_some()
            || self.silhouette.is_some()
            || self.pattern.is_some()
            || self.mirror.is_some()
    }

    /// Schließt das Fenster von außen (ein anderes Fenster mit Profilwahl öffnet): Wahlmodus,
    /// Griffe und Vorschau enden, der Marker der Bearbeitung kehrt zurück; ohne Spuren im Modell.
    pub fn close_from_outside(&self, state: &mut AppState) {
        crate::extrude_dialog::ExtrudeForm::finish(state);
        state.end_edit_of(self.id);
    }

    /// Wählt das Fenster in der Ansicht: Profile einer Skizze (Extrusion, Rotation), die Lage
    /// einer Bohrung oder Flächen und Körper (Schale)?
    pub fn picks_profiles(&self) -> bool {
        self.profile_sketch().is_some()
            || self.hole.is_some()
            || self.shell.is_some()
            || self.edits_faces()
    }

    /// Skizze der Profilwahl (Extrusion, Rotation).
    fn profile_sketch(&self) -> Option<FeatureId> {
        match &self.kind {
            FeatureKind::Extrude { sketch, .. } | FeatureKind::Revolve { sketch, .. } => {
                Some(*sketch)
            }
            _ => None,
        }
    }

    /// Die gewählten Profile (Indizes in `profiles()` der Skizze; für Tests).
    pub fn picked_profiles(&self) -> &[usize] {
        // Eine Extrusion wählt im Fenster „Extrudieren“.
        if let Some(f) = &self.extrude {
            return f.sketch_profiles().map_or(&[], |(_, sel)| sel);
        }
        if let Some(f) = &self.revolve {
            return f.sketch_profiles().map_or(&[], |(_, sel)| sel);
        }
        &self.profiles.picked
    }

    /// Schaltet Profil `i` einzeln um (wie ein Häkchen in der Liste oder, bei einem Profil eines
    /// Textes, Strg+Klick).
    pub fn toggle_profile(&mut self, i: usize) {
        crate::profile_pick::toggle(&mut self.profiles.picked, i);
        self.profiles.changed = true;
        if let Some(f) = &mut self.extrude {
            f.toggle_sketch_profile(i);
        }
        if let Some(f) = &mut self.revolve {
            f.toggle_sketch_profile(i);
        }
    }

    /// Lädt den aktuellen Stand des Features neu (Eingaben gehen verloren); `false`, wenn es
    /// das Feature nicht mehr gibt.
    pub fn reload(&mut self, state: &AppState) -> bool {
        match FeatureDialog::new(state, self.id) {
            Some(d) => {
                *self = d;
                true
            }
            None => false,
        }
    }

    /// Das bearbeitete Feature.
    pub fn feature(&self) -> FeatureId {
        self.id
    }

    /// Setzt den Text des Zahlenfelds `label`; `false`, wenn es das Feld nicht gibt.
    pub fn set_text(&mut self, label: &str, text: &str) -> bool {
        let kind = &self.kind;
        match self
            .numbers
            .iter_mut()
            .find(|f| f.label.text(kind) == label)
        {
            Some(f) => {
                f.text = text.to_string();
                true
            }
            None => false,
        }
    }

    /// Text des Zahlenfelds `label` (Zahl oder Formel); `None`, wenn es das Feld nicht gibt.
    pub fn text(&self, label: &str) -> Option<&str> {
        self.numbers
            .iter()
            .find(|f| f.label.text(&self.kind) == label)
            .map(|f| f.text.as_str())
    }

    /// Aktuelle Meldung des Dialogs in der aktuellen Sprache (für Tests).
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Bezeichnungen der Zahlenfelder (für Tests).
    pub fn labels(&self) -> Vec<String> {
        self.numbers
            .iter()
            .map(|f| f.label.text(&self.kind))
            .collect()
    }

    /// Die Felder mit einer Formel statt einer Zahl (Text samt gespeichertem Stand).
    fn formula_fields(&self) -> Vec<NumberField> {
        self.numbers
            .iter()
            .filter(|f| {
                f.key.is_some() && matches!(classify(&f.text), Some(FieldInput::Formula(_)))
            })
            .cloned()
            .collect()
    }

    /// Baut die Felder aus der Kopie der Art neu; Formelfelder in `keep` bleiben bei Feldern,
    /// die es weiterhin gibt.
    fn renumber(&mut self, keep: &[NumberField]) {
        let mut numbers = fields_of(&self.kind, &Formulas::new(), &ParamScope::default());
        for n in numbers.iter_mut().filter(|n| n.key.is_some()) {
            if let Some(old) = keep.iter().find(|o| o.key == n.key) {
                *n = old.clone();
            }
        }
        self.numbers = numbers;
    }

    /// Übernimmt eingegebene Zahlen, soweit gültig, in die Kopie der Art (vor einem Umbau);
    /// liefert die Formelfelder, die der Umbau behalten soll.
    fn absorb(&mut self) -> Vec<NumberField> {
        let mut kind = self.kind.clone();
        if let FeatureKind::Verrunden {
            art: BlendArt::RundungVariabel { punkte },
            ..
        } = &mut kind
        {
            if let Ok(values) = self.variable_points() {
                *punkte = values;
            }
        } else {
            for f in &self.numbers {
                if let (Some(key), Some(FieldInput::Number(v))) = (f.key, classify(&f.text)) {
                    let unit = field_unit(&kind, key);
                    let v = if f.text.trim() == value_field_text(f.value, unit) {
                        f.value
                    } else if unit == ParamUnit::Length {
                        current_unit().from_display(v)
                    } else {
                        v
                    };
                    if v.abs() <= MAX_COORD_MM {
                        set_field_value(&mut kind, key, v);
                    }
                }
            }
        }
        self.kind = kind;
        self.formula_fields()
    }

    /// Art einer Verrundung wechseln (das erste Maß bleibt).
    pub fn set_blend_art(&mut self, choice: ArtChoice) {
        let keep = self.absorb();
        if let FeatureKind::Verrunden { art, .. } = &mut self.kind {
            *art = choice.convert(art);
        }
        self.renumber(&keep);
    }

    /// Punkt einer variablen Rundung einfügen (Mitte des größten Abstands).
    pub fn add_point(&mut self) {
        let keep = self.absorb();
        if let FeatureKind::Verrunden {
            art: BlendArt::RundungVariabel { punkte },
            ..
        } = &mut self.kind
            && let Err(e) = insert_point(punkte)
        {
            self.error = Some(e);
        }
        self.renumber(&keep);
    }

    /// Punkt `i` einer variablen Rundung entfernen; mindestens zwei bleiben.
    pub fn remove_point(&mut self, i: usize) {
        let keep = self.absorb();
        if let FeatureKind::Verrunden {
            art: BlendArt::RundungVariabel { punkte },
            ..
        } = &mut self.kind
            && punkte.len() > 2
            && i < punkte.len()
        {
            punkte.remove(i);
            if self.error == Some(too_many_points()) {
                self.error = None;
            }
        }
        self.renumber(&keep);
    }

    pub fn set_tangent_chain(&mut self, on: bool) {
        if let FeatureKind::Verrunden { tangentenkette, .. } = &mut self.kind {
            *tangentenkette = on;
        }
    }

    /// Namen der beiden Flächen an der ersten Kante; die erste ist Fläche 1.
    pub fn first_faces(&self) -> Option<(String, String)> {
        match &self.kind {
            FeatureKind::Verrunden { edges, .. } => {
                edges.first().map(|e| (e.a.role.clone(), e.b.role.clone()))
            }
            _ => None,
        }
    }

    /// Macht die Fläche mit der Rolle `role` zu Fläche 1 (an allen Kanten).
    pub fn set_first_face(&mut self, role: &str) {
        if let FeatureKind::Verrunden { edges, .. } = &mut self.kind {
            set_first_face(edges, role);
        }
    }

    /// Kleinstes Maß des Kerns für den Körper, an dem die Verrundung ansetzt.
    pub fn min_size(&self, state: &AppState) -> Option<f64> {
        let FeatureKind::Verrunden { body, art, .. } = &self.kind else {
            return None;
        };
        let visible = state.document.visible_bodies_before(self.id);
        let solid = visible.iter().find(|v| v.body == *body)?.solid;
        Some(min_size_for(
            solid,
            matches!(art, BlendArt::RundungVariabel { .. }),
            &state.kernel.tolerance,
        ))
    }

    /// Breite, Tiefe und Höhe eines Quaders (für Tests).
    pub fn set_box_size(&mut self, size: DVec3) {
        for (key, v) in [
            (FieldKey::Breite, size.x),
            (FieldKey::Tiefe, size.y),
            (FieldKey::Hoehe, size.z),
        ] {
            if let Some(f) = self
                .numbers
                .iter_mut()
                .find(|f| f.label == FieldLabel::Library(key))
            {
                f.text = match current_unit() {
                    DisplayUnit::Millimeter => number_text(v),
                    _ => exact_field_text(v, ParamUnit::Length),
                };
            }
        }
    }

    /// Wählt beim Verrunden den Körper ausdrücklich (Auswahlliste bei einem
    /// verlorenen Körper, Handtest I2-Rest), auch denselben Platz wie vorher.
    pub fn pick_body(&mut self, r: BodyRef) {
        if let FeatureKind::Verrunden { body, .. } = &mut self.kind {
            *body = r;
            self.repicked.push(r);
        }
    }

    /// Körper, die als Ziel oder Werkzeug wählbar sind: die unmittelbar vor dem Feature
    /// sichtbaren, mit Namen.
    pub fn body_choices(&self, state: &AppState) -> Vec<(BodyRef, String)> {
        state
            .document
            .visible_bodies_before(self.id)
            .iter()
            .map(|v| (v.body, state.body_ref_name(v.body)))
            .collect()
    }

    /// Die Punkte der variablen Rundung aus den Feldern (nur Zahlen).
    fn variable_points(&self) -> Result<Vec<(f64, f64)>, Msg> {
        let mut values = Vec::with_capacity(self.numbers.len());
        for f in &self.numbers {
            let label = f.label.arg(&self.kind);
            let v = match f.label {
                FieldLabel::Radius(_) => f.plain_length(&label)?,
                _ => plain_value(&label, &f.text)?,
            };
            values.push(check_size(&label, v)?);
        }
        Ok(values
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[p, r]| (p, r))
            .collect())
    }

    /// Die Feature-Art mit den eingegebenen Werten und die Formeln aller Felder (ein Feld mit
    /// einer Zahl hat keine Formel, P2); ein Fehlertext nennt das ungültige Feld
    /// („Breite: Den Namen „Breit“ gibt es nicht.“).
    fn edited(&self, scope: &ParamScope) -> Result<(FeatureKind, Formulas), Msg> {
        let mut kind = self.kind.clone();
        let mut formulas = Formulas::new();
        if let FeatureKind::Verrunden {
            art: BlendArt::RundungVariabel { punkte },
            ..
        } = &mut kind
        {
            let values = self.variable_points()?;
            if values.len() == punkte.len() {
                *punkte = values;
            }
            return Ok((kind, formulas));
        }
        for f in &self.numbers {
            let Some(key) = f.key else {
                continue;
            };
            let unit = field_unit(&kind, key);
            let (v, formula) =
                match resolve_kept(&f.text, unit, scope, f.value, f.formula.as_deref()) {
                    Ok(r) => r,
                    // Eine gespeicherte kaputte Formel (etwa aus einer Datei) geht unverändert mit;
                    // das Dokument duldet sie (gleiches Feature, Feld und Text), andere Felder lassen
                    // sich trotzdem ändern. Der Wert bleibt der Feldwert.
                    Err(_) if is_kept_broken(&self.saved, key, &f.text) => (
                        field_value(&kind, key).unwrap_or(0.0),
                        self.saved.get(&key).cloned(),
                    ),
                    Err(e) => {
                        return Err(crate::msg!(
                            "field-error",
                            label = f.label.arg(&kind),
                            error = e
                        ));
                    }
                };
            let checked = check_size(&f.label.arg(&kind), v)?;
            set_field_value(&mut kind, key, checked);
            if let Some(t) = formula {
                formulas.insert(key, t);
            }
        }
        Ok((kind, formulas))
    }

    /// „Übernehmen“: ändert das Feature im Dokument und berechnet neu. Ungültige Eingaben und
    /// abgelehnte Änderungen liefern einen Fehler (Dokument unverändert). Lässt sich das
    /// Feature danach nicht berechnen, steht der Grund in `message` und im Baum; das gilt
    /// trotzdem als übernommen. Eine offene Skizze wird vorher beendet. Hat sich das Feature
    /// seit dem Öffnen geändert, wird nichts überschrieben ([`stale_message`]). Die Formeln der
    /// Felder ersetzen die des Features (Zahl statt Formel: nur diese Formel entfällt).
    /// Übernommen kehrt der Marker der Bearbeitung zurück (Spec §4.10).
    pub fn apply(&self, state: &mut AppState) -> Result<(), String> {
        // Eine Extrusion übernimmt das Fenster „Extrudieren“ (mit den Texten der Felder).
        if let Some(form) = &self.extrude {
            let mut form = (**form).clone();
            for n in &self.numbers {
                if let Some(key) = n.key {
                    form.set_text(key, &n.text);
                }
            }
            if self.profiles.changed {
                form.set_sketch_profiles(&self.profiles.picked);
            }
            return if form.run(state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        // Eine Schale übernimmt das Fenster „Schale“ (mit den Texten der Felder).
        if let Some(form) = &self.shell {
            let mut form = (**form).clone();
            for n in &self.numbers {
                if let Some(key) = n.key {
                    form.set_text(key, &n.text);
                }
            }
            return if form.run(state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.offset_face {
            let mut form = (**form).clone();
            for n in &self.numbers {
                if let Some(key) = n.key {
                    form.set_text(key, &n.text);
                }
            }
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.replace_face {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.thread {
            let mut form = (**form).clone();
            for n in &self.numbers {
                if let Some(key) = n.key {
                    form.set_text(key, &n.text);
                }
            }
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.combine {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.split_body {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.split_face {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.taper {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.silhouette {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.pattern {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        if let Some(form) = &self.mirror {
            let mut form = (**form).clone();
            return if face_edit_step::run(&mut form, state) {
                Ok(())
            } else {
                Err(form.error().or(state.message.clone()).unwrap_or_default())
            };
        }
        // Eine Drehung übernimmt das Fenster „Drehen“ (mit den Texten der Felder).
        if let Some(form) = &self.revolve {
            let mut form = (**form).clone();
            for n in &self.numbers {
                if let Some(key) = n.key {
                    form.set_text(key, &n.text);
                }
            }
            if self.profiles.changed {
                form.set_sketch_profiles(&self.profiles.picked);
            }
            return if form.run(state) {
                Ok(())
            } else {
                Err(form
                    .error(state)
                    .or(state.message.clone())
                    .unwrap_or_default())
            };
        }
        // Eine Bohrung übernimmt das Fenster „Bohrung“.
        if let Some(form) = &self.hole {
            let mut form = form.clone();
            return if form.run(state) {
                Ok(())
            } else {
                Err(form
                    .error(state)
                    .or(state.message.clone())
                    .unwrap_or_default())
            };
        }
        self.apply_msg(state).map_err(|m| m.text())?;
        state.end_edit_of(self.id);
        Ok(())
    }

    /// Wie [`FeatureDialog::apply`], der Fehler ist aber der Grund (der Dialog behält ihn und
    /// übersetzt ihn beim Zeichnen).
    fn apply_msg(&self, state: &mut AppState) -> Result<(), Msg> {
        fn fail(state: &mut AppState, m: Msg) -> Result<(), Msg> {
            state.message = Some(m.text());
            Err(m)
        }
        let scope = state.document.param_scope();
        let (mut kind, formulas) = match self.edited(&scope) {
            Ok(k) => k,
            Err(e) => return fail(state, e),
        };
        if let Some(e) = self.profiles.problem() {
            return fail(state, e);
        }
        // Extrusionen laufen über das Fenster „Extrudieren“ ([`FeatureDialog::apply`]).
        if self.profiles.changed
            && let FeatureKind::Revolve {
                sketch, profiles, ..
            } = &mut kind
        {
            *profiles = state.profiles_selection(*sketch, &self.profiles.picked);
            // Skizze nicht berechnet oder Profile inzwischen weg: keine leere Wahl schreiben.
            if matches!(profiles, ProfileSel::Refs(refs) if refs.is_empty()) {
                return fail(state, crate::msg!("create-pick-profile"));
            }
        }
        if let FeatureKind::Verrunden { art, .. } = &kind
            && let Some(min) = self.min_size(state)
            && let Err(e) = check_min_sizes(art, min)
        {
            return fail(state, e);
        }
        let current = state.document.feature(self.id).map(|f| f.version());
        if current != Some(self.version) {
            return fail(state, stale_message());
        }
        state.end_sketch_for(None).map_err(Msg::Raw)?;
        state.message = None;
        if let Err(e) = state.document.update_with_formulas_repicked(
            self.id,
            |k| *k = kind,
            formulas,
            &self.repicked,
        ) {
            return fail(state, crate::msg!("edit-rejected", error = e.to_string()));
        }
        state.refresh();
        if let Some(f) = state.document.feature(self.id)
            && let FeatureStatus::Error(e) = &f.status
        {
            state.message = Some(tr!("tree-status-line", name = &f.name, error = e));
        }
        Ok(())
    }

    /// Hat sich der Schritt seit dem Öffnen geändert, liest das Fenster ihn neu; die Meldung
    /// bleibt stehen. `false`: Es gibt ihn nicht mehr, das Fenster schließt.
    fn reload_if_stale(&mut self, state: &mut AppState) -> bool {
        let error = self.error.clone();
        if error == Some(stale_message()) && !self.reload(state) {
            state.end_edit_of(self.id);
            return false;
        }
        self.error = error;
        true
    }

    /// Zeigt den Dialog; `true`, solange er offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        // Anzeigeeinheit umgestellt: Die Texte stehen in der alten Einheit; neu laden statt
        // sie mit dem neuen Zeichen zu zeigen.
        if self.unit != current_unit() && !self.reload(state) {
            return false;
        }
        // Extrusionen bearbeitet das Fenster „Extrudieren“ (TP 5a).
        if let Some(form) = self.extrude.as_mut() {
            return form.show(ctx, state);
        }
        // Drehungen bearbeitet das Fenster „Drehen“ (TP 5b).
        if let Some(form) = self.revolve.as_mut() {
            return form.show(ctx, state);
        }
        // Bohrungen bearbeitet das Fenster „Bohrung“ (TP 11).
        if let Some(form) = self.hole.as_mut() {
            return form.show(ctx, state);
        }
        // Schalen bearbeitet das Fenster „Schale“ (TP 13).
        if let Some(form) = self.shell.as_mut() {
            return form.show(ctx, state);
        }
        if let Some(form) = self.offset_face.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.replace_face.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.thread.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.combine.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.split_body.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.split_face.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.taper.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.silhouette.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.pattern.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        if let Some(form) = self.mirror.as_deref_mut() {
            return face_edit_step::show(form, ctx, state);
        }
        // Rechnet die Änderung noch, ist das Fenster gesperrt ([`crate::background`]).
        let was_busy = crate::background::running(state);
        if crate::background::window_done(state, &mut self.error) {
            return false;
        }
        let busy = crate::background::running(state);
        if was_busy && !busy && !self.reload_if_stale(state) {
            return false;
        }
        let mut open = true;
        let (mut apply, mut cancel) = (false, false);
        let scope = state.document.param_scope();
        // Klick in die 3D-Ansicht schaltet ein Profil um (wie die Liste).
        if let Some(sketch) = self.profile_sketch()
            && crate::profile_pick::take_click(state, sketch, &mut self.profiles.picked)
        {
            self.profiles.changed = true;
        }
        Dialog::new(tr!("edit-title", name = &self.name), DialogSize::Normal)
            .dock_key(dock_key_of(&self.kind))
            .id(egui::Id::unique(("feature_dialog", self.id)))
            .open(&mut open)
            .show(ctx, |ui| {
                if busy {
                    ui.disable();
                }
                ui.weak(self.kind.label());
                ui.add_space(4.0);
                self.choices(ui, state);
                let variable = matches!(
                    self.kind,
                    FeatureKind::Verrunden {
                        art: BlendArt::RundungVariabel { .. },
                        ..
                    }
                );
                let mut remove = None;
                // Meldungen der Formelfelder stehen gesammelt unter dem Raster, damit sich die
                // Felder nicht verschieben.
                let mut errors = Vec::new();
                let mut field_enter = false;
                // Meldungen gespeicherter kaputter Formeln (unverändert): gezeigt, sperren aber
                // „Übernehmen“ nicht, damit sich andere Felder ändern lassen.
                let mut kept_broken = Vec::new();
                if !self.numbers.is_empty() {
                    let (id, kind, saved) = (self.id, &self.kind, &self.saved);
                    egui::Grid::new(("feature_numbers", id))
                        .num_columns(2)
                        .show(ui, |ui| {
                            for (k, f) in self.numbers.iter_mut().enumerate() {
                                let label = f.label.text(kind);
                                ui.label(label.as_str());
                                match f.key {
                                    Some(key) => {
                                        let out = FormulaField::new(
                                            ("feature-field", id, key),
                                            &mut f.text,
                                            field_unit(kind, key),
                                        )
                                        .error_below(false)
                                        .label(label.as_str())
                                        .show(ui, &scope);
                                        field_enter |=
                                            crate::dialog::left_with_enter(ui, &out.response);
                                        if let Some(e) = out.error {
                                            let msg = tr!("field-error", label = &label, error = e);
                                            if is_kept_broken(saved, key, &f.text) {
                                                kept_broken.push(msg);
                                            } else {
                                                errors.push(msg);
                                            }
                                        }
                                    }
                                    // Punkte der variablen Rundung: Feld, Einheit und „Punkt
                                    // entfernen“ in einer Zelle (zwei Spalten: das Formelfeld
                                    // steht in der letzten Spalte, sein Wert bekommt die
                                    // ganze Breite).
                                    None => {
                                        ui.horizontal(|ui| {
                                            let r = theme::text_field(
                                                ui,
                                                egui::TextEdit::singleline(&mut f.text)
                                                    .desired_width(90.0),
                                            );
                                            r.widget_info(|| {
                                                egui::WidgetInfo::labeled(
                                                    egui::Role::TextInput,
                                                    true,
                                                    label.as_str(),
                                                )
                                            });
                                            ui.label(f.suffix);
                                            if variable
                                                && matches!(f.label, FieldLabel::Radius(_))
                                                && ui.button(tr!("edit-remove-point")).clicked()
                                            {
                                                remove = Some(k / 2);
                                            }
                                        });
                                    }
                                }
                                ui.end_row();
                            }
                        });
                    if self.numbers.iter().any(|f| f.key.is_some())
                        && let Some(hint) = names_hint(&scope)
                    {
                        ui.add_space(4.0);
                        ui.weak(hint);
                    }
                }
                if let Some(k) = remove {
                    self.remove_point(k);
                }
                if let Some(min) = self.min_size(state) {
                    ui.weak(tr!(
                        "blend-min-size",
                        min = min_text(min),
                        unit = planora_i18n::unit_symbol()
                    ));
                }
                let dark = ui.visuals().dark_mode;
                let own = self.error();
                for e in errors.iter().chain(&kept_broken).chain(&own) {
                    ui.add_space(4.0);
                    ui.colored_label(error_color(dark), e);
                }
                ui.add_space(6.0);
                let ready = errors.is_empty() && self.profiles.problem().is_none();
                crate::dialog::button_row(ui, |ui| {
                    if ui
                        .add_enabled(ready, egui::Button::new(tr!("tree-apply")))
                        .clicked()
                    {
                        apply = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel = true;
                    }
                });
                // Wie in Fusion: Eingabe übernimmt (wenn bereit), Esc bricht ab, solange kein
                // Feld tippt; abgedockt zählt auch Esc im Hauptfenster.
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                apply |= enter || (field_enter && ready);
                cancel |= esc;
            });
        if let Some(sketch) = self.profile_sketch() {
            crate::profile_pick::publish(state, sketch, &self.profiles.picked);
        }
        if busy && open {
            if cancel {
                crate::background::cancel(state);
            }
            return true;
        }
        if apply {
            let (this, id) = (self.clone(), self.id);
            let done = crate::background::in_window(state, &mut self.error, move |state, error| {
                *error = this.apply_msg(state).err();
                if error.is_none() {
                    state.end_edit_of(id);
                }
                error.is_none()
            });
            return !done && self.reload_if_stale(state);
        }
        let stays = open && !cancel && state.document.feature(self.id).is_some();
        if !stays {
            // Abbrechen (Esc, Knopf, Fenster zu): Der Marker kehrt zurück (Spec §4.10).
            state.end_edit_of(self.id);
        }
        stays
    }

    /// Auswahlfelder je Art: Skizze, Profil und Achse; Ziel, Werkzeug und Operation.
    fn choices(&mut self, ui: &mut egui::Ui, state: &AppState) {
        let own = state.document.index_of(self.id).unwrap_or(0);
        let choices = self.body_choices(state);
        // Verrunden mit Fehler (etwa „Körper nicht mehr vorhanden“): Der Körper
        // lässt sich in einer Liste neu wählen (wie Ziel und Werkzeug beim Kombinieren).
        let failed = matches!(
            state.document.feature(self.id).map(|f| &f.status),
            Some(planora_feature::FeatureStatus::Error(_))
        );
        let body_combo = |ui: &mut egui::Ui, slot: &mut BodyRef, picked: &mut Vec<BodyRef>| {
            let current = choices
                .iter()
                .find(|(r, _)| r == slot)
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| state.body_ref_name(*slot));
            egui::ComboBox::from_label(tr!("edit-body-choose"))
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (r, name) in &choices {
                        // Auch ein Klick auf den bisherigen Körper ist eine Wahl.
                        if ui.selectable_value(slot, *r, name).clicked() {
                            picked.push(*r);
                        }
                    }
                });
        };
        let (mut switch, mut add, mut face) = (None, false, None);
        let mut picked = Vec::new();
        match &mut self.kind {
            FeatureKind::Extrude { sketch, .. } => {
                if sketch_choice(ui, state, own, sketch) {
                    self.profiles.picked = state.default_profiles(*sketch);
                    self.profiles.changed = true;
                }
                profile_choice(ui, state, *sketch, &mut self.profiles);
            }
            FeatureKind::Revolve { sketch, axis, .. } => {
                if sketch_choice(ui, state, own, sketch) {
                    self.profiles.picked = state.default_profiles(*sketch);
                    self.profiles.changed = true;
                    if let Some(first) = state
                        .document
                        .sketch_of(*sketch)
                        .and_then(|sk| axis_candidates(sk).first().map(|(id, _)| *id))
                    {
                        *axis = first;
                    }
                }
                profile_choice(ui, state, *sketch, &mut self.profiles);
                let candidates = state
                    .document
                    .sketch_of(*sketch)
                    .map(axis_candidates)
                    .unwrap_or_default();
                let current = candidates
                    .iter()
                    .find(|(id, _)| id == axis)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_else(|| tr!("create-choose"));
                egui::ComboBox::from_label(tr!("create-axis"))
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (id, name) in &candidates {
                            ui.selectable_value(axis, *id, name);
                        }
                    });
            }
            FeatureKind::Verrunden {
                body,
                edges,
                art,
                tangentenkette,
            } => {
                if failed {
                    body_combo(ui, body, &mut picked);
                } else {
                    ui.label(tr!("edit-body", name = state.body_ref_name(*body)));
                }
                ui.label(tr!("edit-edges", n = edges.len()));
                let current = ArtChoice::of(art);
                let options: &[ArtChoice] = if art.is_chamfer() {
                    &[
                        ArtChoice::FaseGleich,
                        ArtChoice::FaseZwei,
                        ArtChoice::FaseWinkel,
                    ]
                } else {
                    &[ArtChoice::Rundung, ArtChoice::RundungVariabel]
                };
                for c in options {
                    if ui.radio(current == *c, c.label()).clicked() && current != *c {
                        switch = Some(*c);
                    }
                }
                if current.uses_first_face()
                    && let Some(e) = edges.first()
                {
                    let (a, b) = (e.a.role.clone(), e.b.role.clone());
                    egui::ComboBox::from_label(tr!("blend-face-1"))
                        .selected_text(planora_feature::role_label(&a))
                        .show_ui(ui, |ui| {
                            for name in [&a, &b] {
                                if ui
                                    .selectable_label(*name == a, planora_feature::role_label(name))
                                    .clicked()
                                {
                                    face = Some(name.clone());
                                }
                            }
                        });
                }
                ui.checkbox(tangentenkette, tr!("blend-chain"));
                if matches!(art, BlendArt::RundungVariabel { .. })
                    && ui.button(tr!("blend-add-point")).clicked()
                {
                    add = true;
                }
                ui.add_space(4.0);
            }
            _ => {}
        }
        if let Some(c) = switch {
            self.set_blend_art(c);
        }
        if add {
            self.add_point();
        }
        if let Some(role) = face {
            self.set_first_face(&role);
        }
        self.repicked.extend(picked);
    }
}

/// Auswahl unter den Skizzen vor dem Feature (Index `own`); `true`, wenn gewechselt wurde.
fn sketch_choice(ui: &mut egui::Ui, state: &AppState, own: usize, sketch: &mut FeatureId) -> bool {
    let before = *sketch;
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
    *sketch != before
}

/// Profilwahl der berechneten Skizze: Liste mit Häkchen ([`crate::profile_pick::list`]), darunter
/// die Meldung, wenn die gespeicherte Wahl heute keine Fläche trifft.
fn profile_choice(ui: &mut egui::Ui, state: &AppState, sketch: FeatureId, c: &mut ProfileChoice) {
    let Some(sk) = state.document.sketch_of(sketch) else {
        ui.weak(tr!("edit-sketch-not-computed"));
        return;
    };
    let groups = state.profile_cache.groups(sk);
    if crate::profile_pick::list(ui, &state.profile_cache.get(sk), &groups, sk, &mut c.picked) {
        c.changed = true;
    }
    if let Some(hint) = c.hint() {
        ui.colored_label(error_color(ui.visuals().dark_mode), hint);
    }
    ui.add_space(4.0);
}
