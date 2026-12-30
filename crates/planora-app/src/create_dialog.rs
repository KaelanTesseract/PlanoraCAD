use crate::combine_dialog::CombineForm;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::ExtrudeForm;
use crate::face_edit_step;
use crate::formula_field::{FormulaField, names_hint, resolve_kept, value_field_text};
use crate::hole_dialog::HoleForm;
use crate::mirror_dialog::MirrorForm;
use crate::offset_face_dialog::OffsetFaceForm;
use crate::pattern_dialog::PatternForm;
use crate::replace_face_dialog::ReplaceFaceForm;
use crate::revolve_dialog::RevolveForm;
use crate::shell_dialog::ShellForm;
use crate::silhouette_dialog::SilhouetteForm;
use crate::sketch_view::format_length;
use crate::split_body_dialog::SplitBodyForm;
use crate::split_face_dialog::SplitFaceForm;
use crate::state::AppState;
use crate::taper_dialog::TaperForm;
use crate::theme;
use crate::thread_dialog::ThreadForm;
use planora_feature::{FeatureId, FieldKey, Formulas, ParamUnit};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_sketch::model::{CurveId, CurveKind, LineStyle, Sketch};
use std::collections::BTreeMap;

/// Voreingestellte Höhe für „Skizze extrudieren“ in Millimetern.
pub const DEFAULT_SKETCH_HEIGHT: f64 = 10.0;

/// Feste Namen aller Erzeugen-Fenster (für das Aufräumen der eingegebenen Texte); sie hängen
/// nicht von der Sprache ab, damit ein Wechsel der Sprache bei offenem Fenster nichts verliert.
const KEYS: [&str; 19] = [
    "box",
    "cylinder",
    "sphere",
    "cone",
    "extrude",
    "revolve",
    "hole",
    "shell",
    "offset_face",
    "replace_face",
    crate::press_pull::KEY,
    "thread",
    "boolean",
    "split_body",
    "split_face",
    "silhouette_split",
    "taper",
    "pattern",
    "mirror_bodies",
];

/// Kennung der eingegebenen Texte eines Erzeugen-Fensters im egui-Speicher: je Fenster und
/// Dokument-Tab (`AppState::instance`), damit zwei Tabs sich nicht die Texte teilen.
fn texts_id(key: &str, instance: u64) -> egui::Id {
    texts_id_in(key, instance, planora_i18n::current_unit())
}

/// Kennung der Texte in einer Anzeigeeinheit: Nach dem Umstellen gelten die getippten Texte
/// (in der alten Einheit) nicht mehr, das Fenster zeigt wieder die Vorgaben.
fn texts_id_in(key: &str, instance: u64, unit: planora_i18n::DisplayUnit) -> egui::Id {
    let id = egui::Id::unique(("create-formulas", key)).with(instance);
    match unit {
        planora_i18n::DisplayUnit::Millimeter => id,
        u => id.with(u.id()),
    }
}

/// Offener Erzeugen-Dialog samt Eingabewerten.
#[derive(Clone, Debug, PartialEq)]
pub enum CreateDialog {
    Box {
        x: f64,
        y: f64,
        z: f64,
    },
    Cylinder {
        radius: f64,
        height: f64,
    },
    Sphere {
        radius: f64,
    },
    Cone {
        radius: f64,
        height: f64,
    },
    /// Vorbelegung des Fensters „Extrudieren“ wie das bisherige „Skizze extrudieren“: Profile
    /// `profiles` (Indizes in `Sketch::profiles()`) der Skizze `sketch` um `height` entlang der
    /// Skizzennormalen. Beim ersten Zeichnen wird daraus [`CreateDialog::Extrude`].
    ExtrudeSketch {
        sketch: FeatureId,
        profiles: Vec<usize>,
        height: f64,
        /// Verjüngungswinkel in Grad (Vorgabe 0).
        taper: f64,
    },
    /// Fenster „Extrudieren“ wie Fusion (TP 5a, [`crate::extrude_dialog`]).
    Extrude(Box<ExtrudeForm>),
    /// Vorbelegung des Fensters „Drehen“ wie das bisherige „Skizze drehen“: Profile `profiles`
    /// der Skizze `sketch` um die Linie `axis` der Skizze drehen (360°). Beim ersten Zeichnen
    /// wird daraus [`CreateDialog::Revolve`].
    RevolveSketch {
        sketch: FeatureId,
        profiles: Vec<usize>,
        axis: Option<CurveId>,
    },
    /// Fenster „Drehen“ wie Fusion (TP 5b, [`crate::revolve_dialog`]).
    Revolve(Box<RevolveForm>),
    /// Fenster „Bohrung“ wie Fusion (TP 11, [`crate::hole_dialog`]).
    Hole(Box<HoleForm>),
    /// Das Fenster „Schale“ (TP 13).
    Shell(Box<ShellForm>),
    /// Das Fenster „Fläche versetzen“ (TP 13 Etappe 2).
    OffsetFace(Box<OffsetFaceForm>),
    /// Das Fenster „Fläche ersetzen“ (TP 13 Etappe 2).
    ReplaceFace(Box<ReplaceFaceForm>),
    /// Das Fenster „Gewinde“ (TP 11 Etappe 2, [`crate::thread_dialog`]).
    Thread(Box<ThreadForm>),
    /// Das Fenster „Kombinieren“ (TP 13 Etappe 3).
    Combine(Box<CombineForm>),
    /// Das Fenster „Körper teilen“ (TP 13 Etappe 3).
    SplitBody(Box<SplitBodyForm>),
    /// Das Fenster „Fläche teilen“ (TP 13 Etappe 3).
    SplitFace(Box<SplitFaceForm>),
    /// Das Fenster „Verjüngung“ (TP 13 Etappe 4).
    Taper(Box<TaperForm>),
    /// Das Fenster „Silhouette geteilt“ (TP 13 Etappe 3).
    Silhouette(Box<SilhouetteForm>),
    /// Das Fenster „Anordnung“ (TP 12).
    Pattern(Box<PatternForm>),
    /// Das Fenster „Spiegeln“ (TP 12).
    Mirror(Box<MirrorForm>),
    /// Fenster „Drücken/Ziehen“ ohne eindeutige Auswahl ([`crate::press_pull`]).
    PressPull,
}

/// Linien der Skizze, die als Drehachse taugen: Konstruktionslinien zuerst, dann die übrigen,
/// jeweils in der Reihenfolge der Kurven. Dazu der Name für die Auswahlliste.
pub fn axis_candidates(sk: &Sketch) -> Vec<(CurveId, String)> {
    let mut lines: Vec<(CurveId, LineStyle)> = sk
        .curves()
        .filter(|(_, c)| matches!(c.kind, CurveKind::Line { .. }))
        .map(|(id, c)| (id, c.style()))
        .collect();
    // stabil: innerhalb der Gruppen bleibt die Kurvenreihenfolge
    lines.sort_by_key(|&(_, style)| match style {
        LineStyle::Construction => 0,
        LineStyle::Centerline => 1,
        LineStyle::Normal => 2,
    });
    let (mut n_construction, mut n_centerline, mut n_line) = (0, 0, 0);
    lines
        .into_iter()
        .map(|(id, style)| {
            let length = sk.line_length(id).map(format_length).unwrap_or_default();
            let name = match style {
                LineStyle::Construction => {
                    n_construction += 1;
                    tr!(
                        "create-axis-construction",
                        n = n_construction,
                        length = length
                    )
                }
                LineStyle::Centerline => {
                    n_centerline += 1;
                    tr!("create-axis-centerline", n = n_centerline, length = length)
                }
                LineStyle::Normal => {
                    n_line += 1;
                    tr!("create-axis-line", n = n_line, length = length)
                }
            };
            (id, name)
        })
        .collect()
}

impl CreateDialog {
    /// Dialog „Skizze extrudieren“ für die Skizze `sketch` mit voreingestellten Werten; ein
    /// einziges Profil ist vorgewählt, bei mehreren keins (wie Fusion).
    pub fn extrude_sketch(state: &AppState, sketch: FeatureId) -> Self {
        CreateDialog::extrude_with(state, sketch, None)
    }

    /// Fenster „Extrudieren“ für die ganz gewählte Skizze `sketch` (im Browser oder in der
    /// Zeitleiste): alle ihre Profile sind gewählt (Spec §4.2, Handtest A3).
    pub fn extrude_whole_sketch(state: &AppState, sketch: FeatureId) -> Self {
        let mut f = ExtrudeForm::new_create(state, sketch, None);
        f.take_whole_sketch(state, sketch);
        CreateDialog::Extrude(Box::new(f))
    }

    /// Fenster „Extrudieren“ mit genau dem Profil `p`.
    pub fn extrude_profile(state: &AppState, p: crate::state::ProfileHover) -> CreateDialog {
        CreateDialog::Extrude(Box::new(ExtrudeForm::new_profile(state, p.sketch, p.index)))
    }

    /// Fenster „Extrudieren“ für die Skizze `sketch`; `picked` ist die Auswahl beim Öffnen
    /// (ebene Fläche oder Skizzenkurve als Profil, [`ExtrudeForm::new_create`]).
    pub fn extrude_with(
        state: &AppState,
        sketch: FeatureId,
        picked: Option<planora_render::Pick>,
    ) -> Self {
        CreateDialog::Extrude(Box::new(ExtrudeForm::new_create(state, sketch, picked)))
    }

    /// Dialog „Skizze drehen“ für die Skizze `sketch`; als Achse ist die erste Konstruktionslinie
    /// (sonst die erste Linie) vorgewählt, Profile wie bei [`CreateDialog::extrude_sketch`].
    pub fn revolve_sketch(state: &AppState, sketch: FeatureId) -> Self {
        let axis = state
            .document
            .sketch_of(sketch)
            .and_then(|sk| axis_candidates(sk).first().map(|(id, _)| *id));
        CreateDialog::RevolveSketch {
            sketch,
            profiles: state.default_profiles(sketch),
            axis,
        }
    }

    /// Fenster „Drehen“ für die ganz gewählte Skizze `sketch` (im Browser oder in der
    /// Zeitleiste): alle ihre Profile sind gewählt.
    pub fn revolve_whole_sketch(state: &AppState, sketch: FeatureId) -> Self {
        let mut f = RevolveForm::new_create(state, sketch, None);
        f.take_whole_sketch(state, sketch);
        CreateDialog::Revolve(Box::new(f))
    }

    /// Fenster „Drehen“ für die Skizze `sketch`; `picked` ist die Auswahl beim Öffnen (eine
    /// ebene Fläche als Profil, [`RevolveForm::new_create`]).
    pub fn revolve_with(
        state: &AppState,
        sketch: FeatureId,
        picked: Option<planora_render::Pick>,
    ) -> Self {
        CreateDialog::Revolve(Box::new(RevolveForm::new_create(state, sketch, picked)))
    }

    /// Fenster „Bohrung“ mit den zuletzt benutzten Werten; die Lage ist noch zu wählen.
    pub fn hole(state: &AppState) -> Self {
        CreateDialog::Hole(Box::new(HoleForm::new_create(state)))
    }

    /// Skizze und Profilwahl eines Dialogs aus einer Skizze; `None` bei den Grundkörpern.
    pub fn profile_choice(&self) -> Option<(FeatureId, &[usize])> {
        match self {
            CreateDialog::ExtrudeSketch {
                sketch, profiles, ..
            }
            | CreateDialog::RevolveSketch {
                sketch, profiles, ..
            } => Some((*sketch, profiles)),
            CreateDialog::Extrude(f) => f.sketch_profiles(),
            CreateDialog::Revolve(f) => f.sketch_profiles(),
            _ => None,
        }
    }

    /// Wählt das Fenster in der Ansicht (Profile, Flächen, Kurven, Start- oder Zielobjekt)?
    pub fn picks_in_view(&self) -> bool {
        matches!(
            self,
            CreateDialog::Extrude(_)
                | CreateDialog::Revolve(_)
                | CreateDialog::Hole(_)
                | CreateDialog::Shell(_)
                | CreateDialog::OffsetFace(_)
                | CreateDialog::ReplaceFace(_)
                | CreateDialog::Combine(_)
                | CreateDialog::SplitBody(_)
                | CreateDialog::SplitFace(_)
                | CreateDialog::Silhouette(_)
                | CreateDialog::Pattern(_)
                | CreateDialog::Mirror(_)
                | CreateDialog::Taper(_)
                | CreateDialog::PressPull
                | CreateDialog::Thread(_)
        ) || self.profile_choice().is_some()
    }

    pub fn title(&self) -> String {
        match self {
            CreateDialog::Box { .. } => tr!("create-box-title"),
            CreateDialog::Cylinder { .. } => tr!("create-cylinder-title"),
            CreateDialog::Sphere { .. } => tr!("create-sphere-title"),
            CreateDialog::Cone { .. } => tr!("create-cone-title"),
            CreateDialog::ExtrudeSketch { .. } | CreateDialog::Extrude(_) => tr!("extrude-title"),
            CreateDialog::RevolveSketch { .. } | CreateDialog::Revolve(_) => tr!("revolve-title"),
            CreateDialog::Hole(f) => f.title(),
            CreateDialog::Shell(f) => f.title(),
            CreateDialog::OffsetFace(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::ReplaceFace(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::Thread(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::Combine(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::SplitBody(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::SplitFace(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::Taper(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::Silhouette(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::Pattern(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::Mirror(f) => face_edit_step::title(f.as_ref()),
            CreateDialog::PressPull => tr!("action-press-pull"),
        }
    }

    /// Fester, sprachunabhängiger Name des Fensters (siehe [`KEYS`]).
    fn key(&self) -> &'static str {
        match self {
            CreateDialog::Box { .. } => KEYS[0],
            CreateDialog::Cylinder { .. } => KEYS[1],
            CreateDialog::Sphere { .. } => KEYS[2],
            CreateDialog::Cone { .. } => KEYS[3],
            CreateDialog::ExtrudeSketch { .. } | CreateDialog::Extrude(_) => KEYS[4],
            CreateDialog::RevolveSketch { .. } | CreateDialog::Revolve(_) => KEYS[5],
            CreateDialog::Hole(_) => KEYS[6],
            CreateDialog::Shell(_) => KEYS[7],
            CreateDialog::OffsetFace(_) => KEYS[8],
            CreateDialog::ReplaceFace(_) => KEYS[9],
            CreateDialog::PressPull => KEYS[10],
            CreateDialog::Thread(_) => KEYS[11],
            CreateDialog::Combine(_) => KEYS[12],
            CreateDialog::SplitBody(_) => KEYS[13],
            CreateDialog::SplitFace(_) => KEYS[14],
            CreateDialog::Silhouette(_) => KEYS[15],
            CreateDialog::Taper(_) => KEYS[16],
            CreateDialog::Pattern(_) => KEYS[17],
            CreateDialog::Mirror(_) => KEYS[18],
        }
    }

    /// Die Zahlenfelder des Dialogs: Feld, Bezeichnung, Vorgabe (mm). Alle nehmen Formeln an
    /// (Längen).
    pub fn fields(&self) -> Vec<(FieldKey, String, f64)> {
        match self {
            CreateDialog::Box { x, y, z } => vec![
                (FieldKey::Breite, tr!("create-field-width"), *x),
                (FieldKey::Tiefe, tr!("create-field-depth"), *y),
                (FieldKey::Hoehe, tr!("create-field-height-z"), *z),
            ],
            CreateDialog::Cylinder { radius, height } | CreateDialog::Cone { radius, height } => {
                vec![
                    (FieldKey::Radius, tr!("create-field-radius"), *radius),
                    (FieldKey::Hoehe, tr!("create-field-height"), *height),
                ]
            }
            CreateDialog::Sphere { radius } => {
                vec![(FieldKey::Radius, tr!("create-field-radius"), *radius)]
            }
            CreateDialog::ExtrudeSketch { height, taper, .. } => vec![
                (FieldKey::Hoehe, tr!("extrude-distance"), *height),
                (FieldKey::Verjuengung, tr!("extrude-taper-angle"), *taper),
            ],
            CreateDialog::Extrude(f) => f.legacy_fields(),
            CreateDialog::RevolveSketch { .. }
            | CreateDialog::Revolve(_)
            | CreateDialog::Hole(_)
            | CreateDialog::Shell(_)
            | CreateDialog::OffsetFace(_)
            | CreateDialog::ReplaceFace(_)
            | CreateDialog::Combine(_)
            | CreateDialog::SplitBody(_)
            | CreateDialog::SplitFace(_)
            | CreateDialog::Silhouette(_)
            | CreateDialog::Pattern(_)
            | CreateDialog::Mirror(_)
            | CreateDialog::PressPull
            | CreateDialog::Taper(_)
            | CreateDialog::Thread(_) => Vec::new(),
        }
    }

    /// Einheit, die eine Formel im Feld `key` ergeben muss (der Verjüngungswinkel: Winkel).
    fn unit_of(&self, key: FieldKey) -> ParamUnit {
        match key {
            FieldKey::Verjuengung => ParamUnit::Angle,
            _ => ParamUnit::Length,
        }
    }

    /// Kennung der eingegebenen Texte im egui-Speicher (je Fenster und Dokument-Tab).
    pub fn texts_id(&self, state: &AppState) -> egui::Id {
        texts_id(self.key(), state.instance)
    }

    /// Die eingegebenen Texte der Felder (fehlende Felder: Vorgabe als Zahl).
    pub fn texts(&self, ctx: &egui::Context, state: &AppState) -> BTreeMap<FieldKey, String> {
        let mut texts = ctx
            .data(|d| d.get_temp::<BTreeMap<FieldKey, String>>(self.texts_id(state)))
            .unwrap_or_default();
        for (key, _, value) in self.fields() {
            texts
                .entry(key)
                .or_insert_with(|| value_field_text(value, self.unit_of(key)));
        }
        texts
    }

    /// Setzt den Text eines Feldes (wie getippt).
    pub fn set_text(&self, ctx: &egui::Context, state: &AppState, key: FieldKey, text: &str) {
        let mut texts = self.texts(ctx, state);
        texts.insert(key, text.to_string());
        ctx.data_mut(|d| d.insert_temp(self.texts_id(state), texts));
    }

    /// Vergisst die eingegebenen Texte aller Erzeugen-Fenster des Tabs `instance` (das Fenster
    /// wurde geschlossen; beim nächsten Öffnen stehen wieder die Vorgaben darin).
    pub fn forget_texts(ctx: &egui::Context, instance: u64) {
        ctx.data_mut(|d| {
            for key in KEYS {
                for unit in planora_i18n::DisplayUnit::ALL {
                    d.remove::<BTreeMap<FieldKey, String>>(texts_id_in(key, instance, unit));
                }
            }
        });
    }

    /// Zeigt den Dialog. Gibt `true` zurück, solange er offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        // „Skizze extrudieren“ öffnet das Fenster „Extrudieren“ (TP 5a).
        if let CreateDialog::ExtrudeSketch {
            sketch,
            profiles,
            height,
            taper,
        } = self
        {
            *self = CreateDialog::Extrude(Box::new(ExtrudeForm::seeded(
                state, *sketch, profiles, *height, *taper,
            )));
        }
        // „Skizze drehen“ öffnet das Fenster „Drehen“ (TP 5b).
        if let CreateDialog::RevolveSketch {
            sketch,
            profiles,
            axis,
        } = self
        {
            *self = CreateDialog::Revolve(Box::new(RevolveForm::seeded(
                state, *sketch, profiles, *axis,
            )));
        }
        if let CreateDialog::Extrude(f) = self {
            return f.show(ctx, state);
        }
        if let CreateDialog::Revolve(f) = self {
            return f.show(ctx, state);
        }
        if let CreateDialog::Hole(f) = self {
            return f.show(ctx, state);
        }
        if let CreateDialog::Shell(f) = self {
            return f.show(ctx, state);
        }
        if let CreateDialog::OffsetFace(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::ReplaceFace(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::Thread(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::Combine(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::SplitBody(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::SplitFace(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::Taper(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::Silhouette(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::Pattern(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if let CreateDialog::Mirror(f) = self {
            return face_edit_step::show(f.as_mut(), ctx, state);
        }
        if matches!(self, CreateDialog::PressPull) {
            return crate::press_pull::show(ctx, state);
        }
        let mut open = true;
        let mut create = false;
        let mut cancel = false;
        let title = self.title();
        let key = self.key();
        // Ein Tab hat höchstens ein Erzeugen-Fenster: Texte anderer Fenster (etwa eines
        // Quaders, der durch eine Kugel ersetzt wurde) gelten nicht mehr.
        ctx.data_mut(|d| {
            for other in KEYS.into_iter().filter(|k| *k != key) {
                d.remove::<BTreeMap<FieldKey, String>>(texts_id(other, state.instance));
            }
        });
        let mut texts = self.texts(ctx, state);
        let fields = self.fields();
        let scope = state.document.param_scope();
        Dialog::new(title, DialogSize::Normal)
            .dock_key(key)
            .id(egui::Id::unique(("create_dialog", key)))
            .open(&mut open)
            .show(ctx, |ui| {
                match self {
                    CreateDialog::Box { .. }
                    | CreateDialog::Cylinder { .. }
                    | CreateDialog::Sphere { .. }
                    | CreateDialog::Cone { .. }
                    // Oben schon an das Fenster „Extrudieren“ übergeben.
                    | CreateDialog::ExtrudeSketch { .. }
                    | CreateDialog::Extrude(_)
                    | CreateDialog::RevolveSketch { .. }
                    | CreateDialog::Revolve(_)
                    | CreateDialog::Hole(_)
                    | CreateDialog::Shell(_)
                    | CreateDialog::OffsetFace(_)
                    | CreateDialog::ReplaceFace(_)
                    | CreateDialog::Combine(_)
                    | CreateDialog::SplitBody(_)
                    | CreateDialog::SplitFace(_)
                    | CreateDialog::Silhouette(_)
                    | CreateDialog::Pattern(_)
                    | CreateDialog::Mirror(_)
                    | CreateDialog::PressPull
                    | CreateDialog::Taper(_)
                    | CreateDialog::Thread(_) => {}
                }
                // Formelfelder; Meldungen stehen gesammelt unter dem Raster, damit sich die
                // Felder nicht verschieben.
                let mut errors = Vec::new();
                let mut field_enter = false;
                if !fields.is_empty() {
                    egui::Grid::new(("create_fields", key))
                        .num_columns(2)
                        .show(ui, |ui| {
                            for (field, label, _) in &fields {
                                ui.label(label);
                                let text = texts.entry(*field).or_default();
                                let out = FormulaField::new(
                                    ("create-field", key, *field),
                                    text,
                                    self.unit_of(*field),
                                )
                                .error_below(false)
                                .label(label)
                                .show(ui, &scope);
                                field_enter |= crate::dialog::left_with_enter(ui, &out.response);
                                if let Some(e) = out.error {
                                    errors.push(tr!("field-error", label = label, error = e));
                                }
                                ui.end_row();
                            }
                        });
                    if let Some(hint) = names_hint(&scope) {
                        ui.add_space(4.0);
                        ui.weak(hint);
                    }
                }
                for e in &errors {
                    ui.add_space(4.0);
                    ui.colored_label(theme::palette(ui.visuals().dark_mode).error, e);
                }
                ui.add_space(6.0);
                // Ohne gewähltes Profil gibt es nichts zu erzeugen (Hinweis unter der Liste).
                let ready = errors.is_empty()
                    && self.profile_choice().is_none_or(|(_, sel)| !sel.is_empty());
                crate::dialog::button_row(ui, |ui| {
                    if ui
                        .add_enabled(ready, egui::Button::new(tr!("create-create")))
                        .clicked()
                    {
                        create = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel = true;
                    }
                });
                // Wie in Fusion: Eingabe übernimmt (wenn bereit), Esc bricht ab, solange kein
                // Feld tippt; abgedockt zählt auch Esc im Hauptfenster.
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                create |= enter || (field_enter && ready);
                cancel |= esc;
            });
        if let Some((sketch, sel)) = self.profile_choice() {
            crate::profile_pick::publish(state, sketch, sel);
        }
        let id = self.texts_id(state);
        let keep = if create {
            // Bei einem Fehler (Meldung in der Statuszeile) bleibt das Fenster offen.
            !self.create_with(state, &texts)
        } else {
            open && !cancel
        };
        if keep {
            ctx.data_mut(|d| d.insert_temp(id, texts));
        } else {
            ctx.data_mut(|d| d.remove::<BTreeMap<FieldKey, String>>(id));
        }
        keep
    }

    /// Erzeugt den Körper mit den Vorgaben des Dialogs als Feature in `state` (wie
    /// [`CreateDialog::create_with`] ohne eingegebene Texte).
    pub fn create(&self, state: &mut AppState) -> bool {
        self.create_with(state, &BTreeMap::new())
    }

    /// Erzeugt den Körper als Feature in `state`; `texts` sind die eingegebenen Texte der Felder
    /// (Zahl oder Formel; fehlende Felder: Vorgabe des Dialogs). Eine Formel wird gespeichert und
    /// bestimmt ihr Feld. Liefert `true` bei Erfolg; sonst steht der Fehler in `state.message`
    /// („Breite (x): Den Namen „Breit“ gibt es nicht.“) und nichts wurde angelegt.
    pub fn create_with(&self, state: &mut AppState, texts: &BTreeMap<FieldKey, String>) -> bool {
        // Extrusionen legt das Fenster „Extrudieren“ an (mit den getippten Texten).
        let form = match self {
            CreateDialog::ExtrudeSketch {
                sketch,
                profiles,
                height,
                taper,
            } => Some(ExtrudeForm::seeded(
                state, *sketch, profiles, *height, *taper,
            )),
            CreateDialog::Extrude(f) => Some((**f).clone()),
            _ => None,
        };
        if let Some(mut form) = form {
            for (key, text) in texts {
                form.set_text(*key, text);
            }
            return form.run(state);
        }
        if let CreateDialog::Hole(f) = self {
            return f.clone().run(state);
        }
        state.message = None;
        let scope = state.document.param_scope();
        let mut values = Vec::new();
        let mut formulas = Formulas::new();
        for (key, label, value) in self.fields() {
            // Ein unverändertes Feld (oder ein fehlender Text) behält die Vorgabe bitgenau.
            let read = match texts.get(&key) {
                Some(text) => resolve_kept(text, self.unit_of(key), &scope, value, None),
                None => Ok((value, None)),
            };
            match read {
                Ok((v, formula)) => {
                    values.push(v);
                    if let Some(f) = formula {
                        formulas.insert(key, f);
                    }
                }
                Err(e) => {
                    state.message = Some(tr!("field-error", label = label, error = e));
                    return false;
                }
            }
        }
        let result = match (self, values.as_slice()) {
            (CreateDialog::Box { .. }, [x, y, z]) => {
                state.create_box_with(DVec3::new(*x, *y, *z), formulas)
            }
            (CreateDialog::Cylinder { .. }, [r, h]) => state.create_cylinder_with(*r, *h, formulas),
            (CreateDialog::Sphere { .. }, [r]) => state.create_sphere_with(*r, formulas),
            (CreateDialog::Cone { .. }, [r, h]) => state.create_cone_with(*r, *h, formulas),
            (
                CreateDialog::ExtrudeSketch { .. }
                | CreateDialog::Extrude(_)
                | CreateDialog::Revolve(_)
                | CreateDialog::Hole(_)
                | CreateDialog::Shell(_)
                | CreateDialog::OffsetFace(_)
                | CreateDialog::ReplaceFace(_)
                | CreateDialog::Combine(_)
                | CreateDialog::SplitBody(_)
                | CreateDialog::SplitFace(_)
                | CreateDialog::Silhouette(_)
                | CreateDialog::Pattern(_)
                | CreateDialog::Mirror(_)
                | CreateDialog::PressPull
                | CreateDialog::Taper(_)
                | CreateDialog::Thread(_),
                _,
            )
            | (CreateDialog::Box { .. }, _)
            | (CreateDialog::Cylinder { .. }, _)
            | (CreateDialog::Sphere { .. }, _)
            | (CreateDialog::Cone { .. }, _) => return false,
            (
                CreateDialog::RevolveSketch {
                    sketch,
                    profiles,
                    axis,
                },
                _,
            ) => {
                // Wie das Fenster „Drehen“: dieselben Prüfungen, Meldungen in der Statuszeile.
                return RevolveForm::seeded(state, *sketch, profiles, *axis).run(state);
            }
        };
        // Ein Feature mit Fehler gilt nicht als Erfolg (die Meldung steht in `message`).
        result.is_ok() && state.message.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::{CreateDialog, KEYS};
    use crate::combine_dialog::CombineForm;
    use crate::mirror_dialog::MirrorForm;
    use crate::offset_face_dialog::OffsetFaceForm;
    use crate::pattern_dialog::{PatternForm, PatternType};
    use crate::replace_face_dialog::ReplaceFaceForm;
    use crate::shell_dialog::ShellForm;
    use crate::silhouette_dialog::SilhouetteForm;
    use crate::split_body_dialog::SplitBodyForm;
    use crate::split_face_dialog::SplitFaceForm;
    use crate::state::AppState;
    use crate::taper_dialog::TaperForm;
    use crate::thread_dialog::ThreadForm;
    use planora_feature::FeatureId;

    #[test]
    fn every_title_is_cleaned_up() {
        let all = [
            CreateDialog::Box {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            },
            CreateDialog::Cylinder {
                radius: 1.0,
                height: 1.0,
            },
            CreateDialog::Sphere { radius: 1.0 },
            CreateDialog::Cone {
                radius: 1.0,
                height: 1.0,
            },
            CreateDialog::extrude_sketch(&AppState::new(), FeatureId(1)),
            CreateDialog::RevolveSketch {
                sketch: FeatureId(1),
                profiles: vec![0],
                axis: None,
            },
            CreateDialog::hole(&AppState::new()),
            CreateDialog::Shell(Box::new(ShellForm::new_create(&mut AppState::new()))),
            CreateDialog::OffsetFace(Box::new(OffsetFaceForm::new_create(&mut AppState::new()))),
            CreateDialog::ReplaceFace(Box::new(ReplaceFaceForm::new_create(&mut AppState::new()))),
            CreateDialog::PressPull,
            CreateDialog::Thread(Box::new(ThreadForm::new_create(&mut AppState::new()))),
            CreateDialog::Combine(Box::new(CombineForm::new_create(
                &mut AppState::new(),
                planora_kernel::BoolOp::Union,
            ))),
            CreateDialog::SplitBody(Box::new(SplitBodyForm::new_create(&mut AppState::new()))),
            CreateDialog::SplitFace(Box::new(SplitFaceForm::new_create(&mut AppState::new()))),
            CreateDialog::Silhouette(Box::new(SilhouetteForm::new_create(&mut AppState::new()))),
            CreateDialog::Taper(Box::new(TaperForm::new_create(&mut AppState::new()))),
            CreateDialog::Pattern(Box::new(PatternForm::new_create(
                &mut AppState::new(),
                PatternType::Rect,
            ))),
            CreateDialog::Mirror(Box::new(MirrorForm::new_create(&mut AppState::new()))),
        ];
        let keys: Vec<&str> = all.iter().map(CreateDialog::key).collect();
        assert_eq!(keys, KEYS);
    }
}
