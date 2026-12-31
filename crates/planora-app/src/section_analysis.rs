//! Querschnittanalyse (Prüfen → Querschnittanalyse …, 10c): Kern der Anzeige. Die Ebene eines
//! Querschnitts wird am aktuellen Stand aufgelöst (bei zurückgesetztem Marker am Modell dort);
//! der aktive Querschnitt ist die Vorschau des offenen Fensters ([`AppState::section_live`]),
//! sonst der erste sichtbare mit gültiger Ebene. Er schneidet alle Körper in Anzeige und
//! Anklicken ([`AppState::active_cuts`]); Skizzen, Ebenen und Symbole bleiben ganz.
//!
//! Der Bezugsrahmen wird je Stand der Körperliste, Änderungszähler des Dokuments und Bezug
//! gemerkt ([`FrameCache`]); je Bild rechnet die Ansicht nur Abstand und Drehung, nie den Kernel.

use crate::dialog::{Dialog, DialogSize};
use crate::formula_field::{self, FormulaField, TextUnit, stored_text, text_from_unit};
use crate::msg::Msg;
use crate::plane_dialog::{PlaneClick, PlanePick};
use crate::plane_grip::{GripShape, PlaneGrip};
use crate::state::{AppState, MAX_COORD_MM, PickFilter};
use crate::workspace::{DocTab, Workspace};
use planora_feature::planes::{PlaneBase, PlaneDef, resolve_plane_base};
use planora_feature::{
    AnalysisKind, ParamScope, ParamUnit, SECTION_DEFAULT_GRAY, SectionColor, SectionDef,
};
use planora_i18n::tr;
use planora_math::{DVec3, Frame};
use planora_render::{Cuts, Palette, SectionDraw, SectionFill};
use std::cell::RefCell;

/// Vorschau des offenen Querschnitt-Fensters: geht vor den Querschnitten des Dokuments.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionLive {
    pub def: SectionDef,
}

/// Lässt sich die Ebene eines Querschnitts am aktuellen Stand auflösen?
#[derive(Clone, Debug, PartialEq)]
pub enum SectionStatus {
    Ready,
    /// Bezugsfläche oder -ebene fehlt (gelöscht, hinter dem Marker, nicht eben); der Querschnitt
    /// bleibt im Dokument, schneidet aber nicht.
    InvalidBase(Msg),
}

/// Der Querschnitt, der gerade schneidet.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveSection {
    /// Kennung im Dokument; `None` für die Vorschau des Fensters.
    pub id: Option<u32>,
    /// Gedrehte, verschobene Schnittebene ([`planora_feature::section_plane`]).
    pub frame: Frame,
    /// Normale der ausgeblendeten Seite.
    pub hidden: DVec3,
    /// Ebene für Shader und Anklicken ([`planora_render::section_plane`]).
    pub plane: [f32; 4],
    pub def: SectionDef,
}

/// Der wirksame Schnitt der offenen Skizze ([`AppState::active_slice`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveSlice {
    /// Skizzenebene; ihre Normale zeigt zur ausgeblendeten Seite.
    pub frame: Frame,
    /// [`planora_render::slice_plane`].
    pub plane: [f32; 4],
}

/// Gemerkte Bezugsrahmen: gültig für einen Stand (`bodies_revision`, `edit_count`), je Bezug.
/// Die teure Flächenmitte ([`planora_feature::section_face_anchor`], zerlegt den Körper) hängt
/// nur an den Körpern und am Flächenverweis: Sie gilt je `bodies_revision` und überlebt
/// Zeichnungsänderungen (Auge, Umbenennen, Felder des Fensters).
#[derive(Default)]
pub struct FrameCache {
    entries: RefCell<FrameEntries>,
    anchors: RefCell<AnchorEntries>,
    /// Wie oft eine Flächenmitte neu berechnet wurde (für Tests).
    anchor_runs: std::cell::Cell<u64>,
}

#[derive(Default)]
struct FrameEntries {
    key: (u64, u64),
    frames: Vec<(PlaneBase, Result<Frame, Msg>)>,
}

#[derive(Default)]
struct AnchorEntries {
    bodies_revision: u64,
    anchors: Vec<(planora_feature::FaceRef, Option<DVec3>)>,
}

impl FrameCache {
    /// Der Bezugsrahmen von `base` am Stand von `state`, aus dem Speicher oder neu aufgelöst
    /// (wie [`planora_feature::section_base_frame`]: bei einer Fläche liegt der Ursprung in ihrer
    /// Mitte).
    fn base_frame(&self, state: &AppState, base: &PlaneBase) -> Result<Frame, Msg> {
        let key = (state.bodies_revision, state.document.edit_count());
        let mut e = self.entries.borrow_mut();
        if e.key != key {
            e.key = key;
            e.frames.clear();
        }
        if let Some((_, r)) = e.frames.iter().find(|(b, _)| b == base) {
            return r.clone();
        }
        let solids = crate::plane_dialog::solids(state);
        let tol = &state.kernel.tolerance;
        let r = resolve_plane_base(&state.document, base, &solids, tol)
            .map(|frame| match base {
                PlaneBase::Face(face) => {
                    let anchor = self.face_anchor(state.bodies_revision, face, || {
                        planora_feature::section_face_anchor(&solids, face, tol)
                    });
                    planora_feature::section_pivot(frame, anchor)
                }
                PlaneBase::Standard(_) | PlaneBase::Plane(_) | PlaneBase::Ucs(..) => frame,
            })
            .map_err(|err| Msg::Raw(err.to_string()));
        e.frames.push((base.clone(), r.clone()));
        r
    }

    /// Die Flächenmitte von `face` am Körperstand `revision`, aus dem Speicher oder von `compute`.
    fn face_anchor(
        &self,
        revision: u64,
        face: &planora_feature::FaceRef,
        compute: impl FnOnce() -> Option<DVec3>,
    ) -> Option<DVec3> {
        let mut a = self.anchors.borrow_mut();
        if a.bodies_revision != revision {
            a.bodies_revision = revision;
            a.anchors.clear();
        }
        if let Some((_, p)) = a.anchors.iter().find(|(f, _)| f == face) {
            return *p;
        }
        self.anchor_runs.set(self.anchor_runs.get() + 1);
        let p = compute();
        a.anchors.push((face.clone(), p));
        p
    }

    /// Wie oft eine Flächenmitte neu berechnet wurde (für Tests).
    pub fn anchor_runs(&self) -> u64 {
        self.anchor_runs.get()
    }
}

impl AppState {
    /// Kann die Ebene von `def` am aktuellen Stand (Marker) aufgelöst werden?
    pub fn section_status(&self, def: &SectionDef) -> SectionStatus {
        match self.section_frames.base_frame(self, &def.base) {
            Ok(_) => SectionStatus::Ready,
            Err(m) => SectionStatus::InvalidBase(m),
        }
    }

    /// Der schneidende Querschnitt: die Vorschau des offenen Fensters (auch wenn ihre Ebene
    /// ungültig ist, dann keiner), sonst der erste sichtbare Querschnitt mit gültiger Ebene.
    pub fn active_section(&self) -> Option<ActiveSection> {
        if let Some(live) = &self.section_live {
            return self.resolve_section(None, &live.def);
        }
        self.document
            .materials()
            .analyses
            .iter()
            .filter(|a| a.visible)
            .find_map(|a| match &a.kind {
                AnalysisKind::Section(def) => self.resolve_section(Some(a.id), def),
                AnalysisKind::CenterOfMass { .. }
                | AnalysisKind::Zebra(_)
                | AnalysisKind::Curvature(_)
                | AnalysisKind::MinRadius(_)
                | AnalysisKind::Draft(_)
                | AnalysisKind::Accessibility(_)
                | AnalysisKind::Isocurve(_)
                | AnalysisKind::CurvatureComb(_) => None,
            })
    }

    fn resolve_section(&self, id: Option<u32>, def: &SectionDef) -> Option<ActiveSection> {
        let base = self.section_frames.base_frame(self, &def.base).ok()?;
        let (frame, hidden) = planora_feature::section_plane(&base, def);
        Some(ActiveSection {
            id,
            frame,
            hidden,
            plane: planora_render::section_plane(frame.origin, hidden),
            def: def.clone(),
        })
    }

    /// Beide Schnitte der Ansicht ([`AppState::active_slice`] und [`AppState::active_section`])
    /// in allen Fenstern: die eine Quelle für Anzeige und alle Pick-Wege.
    pub fn active_cuts(&self) -> Cuts {
        Cuts {
            slice: self.active_slice().map(|s| s.plane),
            section: self.active_section().map(|a| a.plane),
        }
    }
}

/// Der Querschnitt `id` des Dokuments (`None` für einen Schwerpunkt oder eine fremde Kennung).
fn section_def(state: &AppState, id: u32) -> Option<&SectionDef> {
    state.document.analysis(id)?.section()
}

/// Hat der Querschnitt `id` eine Warnung (seine Ebene gibt es am aktuellen Stand nicht mehr)?
/// Ein Schwerpunkt oder eine unbekannte Kennung: nein ([`crate::center_of_mass::has_warning`]).
pub fn has_warning(state: &AppState, id: u32) -> bool {
    section_def(state, id)
        .is_some_and(|def| matches!(state.section_status(def), SectionStatus::InvalidBase(_)))
}

/// Hinweis zur Zeile im Browser: bei ungültiger Ebene der Grund, beim sichtbar schneidenden
/// Querschnitt „Genaue Kontur …“ (rechnet oder fehlt für N Körper), sonst leer.
pub fn row_hint(state: &AppState, id: u32) -> String {
    if has_warning(state, id) {
        return tr!("section-base-invalid");
    }
    if state.active_section().and_then(|a| a.id) == Some(id) {
        return state.section_cache.hint().unwrap_or_default();
    }
    String::new()
}

/// Was die Ansicht für den aktiven Querschnitt zeichnet: Ebene, Füllfarbe und Schraffur.
/// „Aus Körper“ nimmt die Körperfarbe der Szene (samt Palette und Dämpfung im Skizzen-Modus);
/// die eigene Farbe wird im Skizzen-Modus wie die Körper gedämpft. Geschlossene Netzkörper füllt
/// die Szene wie die übrigen Körper; offene und gekürzt angezeigte nie
/// ([`planora_render::BodyStyle::no_cap`]).
pub fn section_draw(state: &AppState) -> Option<SectionDraw> {
    let a = state.active_section()?;
    let fill = match a.def.color {
        SectionColor::FromBody => SectionFill::FromBody,
        SectionColor::Custom(c) => {
            let rgba = c.map(|v| f32::from(v) / 255.0);
            let rgba = [rgba[0], rgba[1], rgba[2], 1.0];
            let rgba = if state.sketch_session.is_some() {
                Palette::dim_color(rgba)
            } else {
                rgba
            };
            SectionFill::Custom([rgba[0], rgba[1], rgba[2]])
        }
    };
    Some(SectionDraw {
        plane: a.plane,
        origin: a.frame.origin,
        fill,
        hatch: a.def.hatch,
    })
}

/// Was die Ansicht für Slice zeichnet: Ebene und Schnittflächen in Hellgelb mit schwarzer
/// Schraffur, wie in Fusion auch im Skizzen-Modus ungedämpft.
pub fn slice_draw(state: &AppState) -> Option<SectionDraw> {
    let s = state.active_slice()?;
    Some(SectionDraw {
        plane: s.plane,
        origin: s.frame.origin,
        fill: SectionFill::Custom(planora_render::SLICE_FILL),
        hatch: true,
    })
}

// ---- Befehl und Fenster -------------------------------------------------------------------------

/// Ein Zahlenfeld des Fensters; zu jedem gehört ein Griff in der Ansicht (beide stehen
/// gleichzeitig, wie in der Spec gefordert).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionField {
    /// Abstand: Pfeil entlang der Normale der Bezugsebene.
    Offset,
    /// Winkel: Drehbogen um die Achse in der Ebene.
    Angle,
}

/// Ein Zahlenfeld mit Text (Zahl oder Formel in der Anzeigeeinheit).
#[derive(Clone, Debug, PartialEq)]
pub struct ParamField {
    pub text: String,
    unit: ParamUnit,
}

impl ParamField {
    fn new(value: f64, unit: ParamUnit, scope: &ParamScope) -> ParamField {
        ParamField {
            text: stored_text(value, None, unit, scope),
            unit,
        }
    }

    /// Setzt den Text auf die Zahl `v` (Millimeter oder Grad).
    fn set(&mut self, v: f64, scope: &ParamScope) {
        self.text = stored_text(v, None, self.unit, scope);
    }

    /// Wert des Textes; die Meldung, wenn er sich nicht lesen lässt.
    fn value(&self, label: &str, scope: &ParamScope) -> Result<f64, Msg> {
        formula_field::resolve(&self.text, self.unit, scope)
            .map(|(v, _)| v)
            .map_err(|e| crate::msg!("field-error", label = label, error = e))
    }
}

/// Offenes Fenster „Querschnittanalyse“.
#[derive(Clone, Debug)]
pub struct SectionDialog {
    /// Bezugsebene; `None`, solange keine gewählt ist (dann ist OK gesperrt).
    pub base: Option<PlaneBase>,
    pub offset: ParamField,
    pub angle: ParamField,
    /// Anzeigeeinheit, in der die Texte stehen.
    unit: TextUnit,
    pub flipped: bool,
    pub color: SectionColor,
    pub hatch: bool,
    /// Kennung des bearbeiteten Querschnitts; `None` beim Anlegen.
    pub editing: Option<u32>,
    /// Feld, dessen Griff in der Ansicht steht.
    pub active: SectionField,
    /// Zuletzt gültige Eingaben: bleiben als Vorschau stehen, solange ein Feld gerade ungültig ist.
    last: Option<SectionDef>,
    /// Eigene Farbe, auch wenn zwischendurch „Aus Körper“ gewählt war.
    custom: [u8; 3],
    /// Warum der letzte Klick nicht als Ebene taugt.
    error: Option<Msg>,
}

impl SectionDialog {
    fn from_def(state: &AppState, def: &SectionDef, editing: Option<u32>) -> SectionDialog {
        let scope = state.document.param_scope();
        SectionDialog {
            base: Some(def.base.clone()),
            offset: ParamField::new(def.offset_mm, ParamUnit::Length, &scope),
            angle: ParamField::new(def.angle_deg, ParamUnit::Angle, &scope),
            unit: TextUnit::now(),
            flipped: def.flipped,
            color: def.color,
            hatch: def.hatch,
            editing,
            active: SectionField::Offset,
            last: None,
            custom: match def.color {
                SectionColor::Custom(c) => c,
                SectionColor::FromBody => SECTION_DEFAULT_GRAY,
            },
            error: None,
        }
    }

    /// Neues Fenster mit den Grundwerten (Abstand 0, Winkel 0, Farbe aus dem Körper, Schraffur an).
    pub fn new(state: &AppState, base: Option<PlaneBase>) -> SectionDialog {
        let mut d = SectionDialog::from_def(
            state,
            &SectionDef::new(
                base.clone()
                    .unwrap_or(PlaneBase::Standard(planora_feature::StandardPlane::XY)),
            ),
            None,
        );
        d.base = base;
        d
    }

    /// Fenster „Bearbeiten“ für den Querschnitt `id` mit seinen Werten.
    pub fn edit(state: &AppState, id: u32) -> Option<SectionDialog> {
        let def = state
            .document
            .materials()
            .analyses
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| match &a.kind {
                AnalysisKind::Section(def) => Some(def.clone()),
                AnalysisKind::CenterOfMass { .. }
                | AnalysisKind::Zebra(_)
                | AnalysisKind::Curvature(_)
                | AnalysisKind::MinRadius(_)
                | AnalysisKind::Draft(_)
                | AnalysisKind::Accessibility(_)
                | AnalysisKind::Isocurve(_)
                | AnalysisKind::CurvatureComb(_) => None,
            })?;
        Some(SectionDialog::from_def(state, &def, Some(id)))
    }

    /// Eingaben als Querschnitt oder die Meldung, warum sie nicht gehen.
    pub fn definition(&self, state: &AppState) -> Result<SectionDef, Msg> {
        let scope = state.document.param_scope();
        let offset = self
            .offset
            .value(&tr!("section-offset"), &scope)
            .and_then(|v| {
                if v.abs() > MAX_COORD_MM {
                    Err(crate::msg!(
                        "edit-too-big",
                        label = tr!("section-offset"),
                        max = crate::msg::MsgArg::LenAs(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
                        unit = crate::msg::MsgArg::Unit
                    ))
                } else {
                    Ok(v)
                }
            });
        let angle = self
            .angle
            .value(&tr!("section-angle"), &scope)
            .and_then(|v| {
                if v.is_finite() && v.abs() <= 180.0 {
                    Ok(v)
                } else {
                    Err(crate::msg!("section-angle-range"))
                }
            });
        let base = self
            .base
            .clone()
            .ok_or_else(|| crate::msg!("section-pick-plane"));
        let (offset, angle, base) = (offset?, angle?, base?);
        Ok(SectionDef {
            base,
            offset_mm: offset,
            angle_deg: angle,
            flipped: self.flipped,
            color: self.color,
            hatch: self.hatch,
        })
    }

    /// Nimmt einen Klick (Ansicht, Browser oder Menü „Ursprung“) als Bezugsebene.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        match crate::plane_dialog::base_of_click(state, click) {
            Ok(b) => {
                self.base = Some(b);
                self.error = None;
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Übernimmt den gezogenen Wert `v` (Millimeter oder Grad) als Zahl ins Feld `field`; er
    /// steht schon auf dem Schritt des Zooms (Länge) bzw. springt auf 0,1°.
    fn set_dragged(&mut self, state: &AppState, field: SectionField, v: f64) {
        let scope = state.document.param_scope();
        match field {
            SectionField::Offset => self.offset.set(crate::plane_grip::clean_length(v), &scope),
            SectionField::Angle => {
                // Über ±180° hinaus dreht der Bogen weiter: derselbe Winkel, andere Schreibweise.
                let w = (v + 180.0).rem_euclid(360.0) - 180.0;
                self.angle.set((w * 10.0).round() / 10.0, &scope);
            }
        }
        self.error = None;
    }

    /// Je Bild: Klick und gezogenen Wert abholen, Vorschau und Griff an Ansicht und Browser geben.
    fn sync(&mut self, state: &mut AppState) -> Result<SectionDef, Msg> {
        if let Some(from) = self.unit.changed() {
            let scope = state.document.param_scope();
            let text = &self.offset.text;
            self.offset.text = text_from_unit(text, ParamUnit::Length, &scope, from, None);
        }
        if let Some(click) = state.plane_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.take_click(state, click);
        }
        // Das Feld folgt der Art der gezogenen Form: Pfeil gibt den Abstand, Bogen den Winkel.
        let moved = state.plane_pick.as_mut().map(|p| {
            [p.grip.as_mut(), p.second.as_mut()]
                .map(|g| g.and_then(|g| g.moved.take().map(|v| (g.shape, v))))
        });
        for (shape, v) in moved.into_iter().flatten().flatten() {
            let field = match shape {
                GripShape::Distance { .. } => SectionField::Offset,
                GripShape::Angle { .. } => SectionField::Angle,
            };
            self.set_dragged(state, field, v);
        }
        // Eine Bezugsebene, die es nicht mehr gibt, ist ein Fehler des Fensters: Hinweis zeigen
        // und OK sperren, bis eine neue Ebene gewählt ist.
        let result = self
            .definition(state)
            .and_then(|def| match state.section_status(&def) {
                SectionStatus::Ready => Ok(def),
                SectionStatus::InvalidBase(_) => Err(crate::msg!("section-base-invalid")),
            });
        if let Ok(def) = &result {
            self.last = Some(def.clone());
        }
        // Ein Feld, das gerade ungültig ist, lässt die letzte Vorschau stehen (nur mit
        // derselben Ebene).
        let live = match &result {
            Ok(def) => Some(def.clone()),
            Err(_) => self
                .last
                .clone()
                .filter(|d| Some(&d.base) == self.base.as_ref()),
        };
        state.section_live = live.map(|def| SectionLive { def });
        let old = state.plane_pick;
        let shapes = match (&result, state.section_live.is_some()) {
            (Ok(def), true) => grip_shapes(state, def),
            _ => None,
        };
        let grip = shapes.map(|(d, _)| PlaneGrip::follow(old.and_then(|p| p.grip), d));
        let second = shapes.map(|(_, a)| PlaneGrip::follow(old.and_then(|p| p.second), a));
        state.plane_pick = Some(PlanePick {
            filter: PickFilter::BASES,
            clicked: None,
            hit: None,
            missed: false,
            preview: None,
            axis_preview: None,
            point_preview: None,
            grip,
            second,
        });
        result
    }

    /// Legt den Querschnitt an bzw. ändert ihn (ein Rückgängig-Schritt).
    fn apply(&self, state: &mut AppState) -> Result<(), Msg> {
        let def = self.definition(state)?;
        match self.editing {
            None => {
                if state.document.add_section(def) == 0 {
                    return Err(crate::msg!("feature-snap-analysis"));
                }
            }
            Some(id) => state.document.edit_section(id, def),
        }
        Ok(())
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
        let esc_taken = state.plane_pick.is_some_and(|p| {
            [p.grip, p.second]
                .into_iter()
                .flatten()
                .any(|g| g.esc_taken)
        });
        let popup_open = egui::Popup::is_any_open(ctx);
        let result = self.sync(state);
        let scope = state.document.param_scope();
        let hint = state.section_cache.hint();
        let (mut open, mut ok, mut cancel) = (true, false, false);
        let mut field_enter = false;
        let id = egui::Id::unique(("section_dialog", self.editing));
        Dialog::new(tr!("section-title"), DialogSize::Normal)
            .dock_key("section_analysis")
            .id(id)
            .open(&mut open)
            .show(ctx, |ui| {
                egui::Grid::new(("section_fields", self.editing))
                    .num_columns(2)
                    .show(ui, |ui| {
                        self.plane_row(ui, state);
                        field_enter |= self.number_row(ui, &scope, SectionField::Offset);
                        field_enter |= self.number_row(ui, &scope, SectionField::Angle);
                        ui.label("");
                        if ui
                            .selectable_label(self.flipped, tr!("section-flip"))
                            .clicked()
                        {
                            self.flipped = !self.flipped;
                        }
                        ui.end_row();
                        ui.label(tr!("section-color"));
                        ui.horizontal(|ui| {
                            let from_body = self.color == SectionColor::FromBody;
                            if ui
                                .radio(from_body, tr!("section-color-from-body"))
                                .clicked()
                            {
                                self.color = SectionColor::FromBody;
                            }
                            if ui.radio(!from_body, tr!("section-color-custom")).clicked() {
                                self.color = SectionColor::Custom(self.custom);
                            }
                            if let SectionColor::Custom(c) = &mut self.color {
                                egui::color_picker::color_edit_button_srgb(ui, c);
                                self.custom = *c;
                            }
                        });
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut self.hatch, tr!("section-hatch"));
                        ui.end_row();
                    });
                let dark = ui.visuals().dark_mode;
                for e in result.as_ref().err().into_iter().chain(&self.error) {
                    // Eine fehlende Ebene zeigt schon das Feld selbst.
                    if self.base.is_none() && *e == crate::msg!("section-pick-plane") {
                        continue;
                    }
                    ui.add_space(4.0);
                    ui.colored_label(crate::browser::error_color(dark), e.text());
                }
                // Immer eine Zeile Platz: Verschwindet der Hinweis, rutschen OK und Abbrechen sonst
                // hoch und ein Klick geht daneben.
                ui.add_space(4.0);
                ui.weak(hint.as_deref().unwrap_or(" "));
                ui.add_space(6.0);
                let ready = result.is_ok();
                // Rechtsbündig wie im Schwerpunkt-Fenster: OK ganz rechts, Abbrechen links davon.
                crate::dialog::button_row(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(ready, egui::Button::new(tr!("common-ok")))
                            .clicked()
                        {
                            ok = true;
                        }
                        if ui.button(tr!("common-cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });
                // Esc bricht ab (nach Griff und Farbwähler), Enter übernimmt, auch direkt im Feld.
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                ok |= enter || (field_enter && ready);
                if !esc_taken && !popup_open && esc {
                    cancel = true;
                }
            });
        if ok {
            match self.apply(state) {
                Ok(()) => return false,
                Err(e) => {
                    state.message = Some(e.text());
                    self.error = Some(e);
                }
            }
        }
        let editing_gone = self.editing.is_some_and(|id| {
            !state
                .document
                .materials()
                .analyses
                .iter()
                .any(|a| a.id == id)
        });
        open && !cancel && !editing_gone
    }

    /// Zeile „Ebene“: das Auswahlfeld und die Grundebenen aus dem Menü „Ursprung“.
    fn plane_row(&mut self, ui: &mut egui::Ui, state: &AppState) {
        ui.label(tr!("section-plane"));
        ui.horizontal(|ui| {
            let text = match &self.base {
                Some(b) => crate::plane_dialog::describe(
                    state,
                    &crate::plane_dialog::SlotValue::Base(b.clone()),
                ),
                None => tr!("section-pick-plane"),
            };
            let _ = ui.selectable_label(true, text);
            ui.menu_button(tr!("plane-origin-planes"), |ui| {
                for p in [
                    planora_feature::StandardPlane::XY,
                    planora_feature::StandardPlane::XZ,
                    planora_feature::StandardPlane::YZ,
                ] {
                    if ui.button(crate::plane_dialog::standard_label(p)).clicked() {
                        self.base = Some(PlaneBase::Standard(p));
                        self.error = None;
                        ui.close();
                    }
                }
            });
        });
        ui.end_row();
    }

    /// Zeile eines Zahlenfelds; ein Klick ins Feld macht dessen Griff aktiv. `true`: Enter im Feld.
    fn number_row(&mut self, ui: &mut egui::Ui, scope: &ParamScope, which: SectionField) -> bool {
        let (label, unit, key) = match which {
            SectionField::Offset => (tr!("section-offset"), ParamUnit::Length, "offset"),
            SectionField::Angle => (tr!("section-angle"), ParamUnit::Angle, "angle"),
        };
        let field = match which {
            SectionField::Offset => &mut self.offset,
            SectionField::Angle => &mut self.angle,
        };
        ui.label(label.as_str());
        let out = FormulaField::new(("section-field", self.editing, key), &mut field.text, unit)
            .error_below(false)
            .label(label.as_str())
            .show(ui, scope);
        ui.end_row();
        if out.response.has_focus() {
            self.active = which;
        }
        crate::dialog::left_with_enter(ui, &out.response)
    }
}

/// Die beiden Griffe: Pfeil entlang der Normale der Bezugsebene (Abstand) und Drehbogen um die
/// Achse in der Ebene (Winkel), in dieser Reihenfolge. Beide stehen am Drehpunkt, dem Ursprung der Schnittebene
/// ([`planora_feature::section_base_frame`]: bei einer Fläche ihre Mitte, um den Abstand
/// verschoben), wie in Fusion; das Ebenen-Rechteck gibt nur die Länge des Bogenarms.
fn grip_shapes(state: &AppState, def: &SectionDef) -> Option<(GripShape, GripShape)> {
    let a = state.active_section()?;
    let base = state.section_frames.base_frame(state, &def.base).ok()?;
    let rect = state.plane_rect_for(
        &PlaneDef::Offset {
            base: def.base.clone(),
            distance: def.offset_mm,
            to: None,
        },
        a.frame,
    )?;
    let mid = a.frame.origin;
    let distance = GripShape::Distance {
        at: mid,
        dir: base.z,
        value: def.offset_mm,
    };
    let axis = planora_feature::section_axis(base.z);
    // Die Achse läuft durch den Drehpunkt; der Arm steht senkrecht dazu in der Ebene.
    let arm = a.frame.z.cross(axis).try_normalize()?;
    let extent =
        arm.dot(rect.frame.x).abs() * rect.half.x + arm.dot(rect.frame.y).abs() * rect.half.y;
    let angle = GripShape::Angle {
        center: mid,
        axis,
        handle: mid + arm * extent,
        value: def.angle_deg,
    };
    Some((distance, angle))
}

/// Die Bezugsebene aus der Auswahl: eine gewählte ebene Fläche oder Konstruktionsebene, sonst
/// eine gewählte Grundebene.
fn preselect(state: &AppState) -> Option<PlaneBase> {
    state
        .primary_pick()
        .and_then(|p| crate::plane_dialog::base_of_click(state, PlaneClick::View(p)).ok())
        .or_else(|| state.selected_plane().map(PlaneBase::Plane))
        .or_else(|| state.selected_origin_plane().map(PlaneBase::Standard))
}

/// Öffnet das Fenster mit `dialog`. Andere Fenster und Wahlmodi schließen (nur eines wählt in
/// der Ansicht); in alten Versionen und in der Zeichnung ohne Wirkung.
fn open_with(tab: &mut DocTab, dialog: impl FnOnce(&AppState) -> Option<SectionDialog>) {
    if tab.read_only
        || matches!(
            tab.state.drawing_ui.area,
            crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
        )
        || tab.state.try_close_sketch().is_err()
    {
        return;
    }
    crate::inspect_windows::close_others(tab, crate::inspect_windows::InspectWindow::Section);
    let Some(mut d) = dialog(&tab.state) else {
        return;
    };
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    let _ = d.sync(&mut tab.state);
    tab.section_dialog = Some(d);
}

/// Befehl „Querschnittanalyse“ (Menü Prüfen): das Fenster mit der gewählten Ebene vorbelegt; ein
/// schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if tab.section_dialog.is_none() {
        open_with(tab, |state| {
            Some(SectionDialog::new(state, preselect(state)))
        });
    }
}

/// Bearbeiten des Querschnitts `id`: das Fenster mit seinen gespeicherten Werten.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws.active_tab_mut(), |state| SectionDialog::edit(state, id));
}

/// Beendet das Fenster: Vorschau, Wahlmodus und Hervorhebung gehen mit.
fn finish(tab: &mut DocTab) {
    tab.section_dialog = None;
    tab.state.section_live = None;
    if !tab.dialog_open() {
        tab.state.plane_pick = None;
        tab.state.set_hover(None);
    }
}

/// Zeigt das Fenster des aktiven Tabs (siehe [`show_in_tab`]).
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    show_in_tab(ctx, ws.active_tab_mut());
}

/// Zeigt das Fenster des Tabs und setzt Wünsche aus dem Browser um. Nach der Ansicht aufrufen:
/// Esc nimmt zuerst den Zug am Griff zurück, den die Ansicht in diesem Bild liest.
pub fn show_in_tab(ctx: &egui::Context, tab: &mut DocTab) {
    if let Some(id) = tab.state.section_edit_request.take() {
        open_with(tab, |state| SectionDialog::edit(state, id));
    }
    let Some(mut dialog) = tab.section_dialog.take() else {
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Schwerpunkt).
    let s = &tab.state;
    let other = tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.edge_picking
        || s.measure_pick.is_some()
        || crate::inspect_windows::other_picking(s, crate::inspect_windows::InspectWindow::Section);
    if other {
        finish(tab);
        return;
    }
    if dialog.show(ctx, &mut tab.state) {
        tab.section_dialog = Some(dialog);
    } else {
        finish(tab);
    }
}
