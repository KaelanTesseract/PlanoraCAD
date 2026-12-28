use crate::browser::error_color;
use crate::formula_field::{FormulaField, formula_text, stored_input, value_field_text};
use crate::mesh_body::{euler_degrees, report_text, rotation_from_degrees, warning_color};
use crate::plane_dialog::{SlotValue, describe};
use crate::sketch_view::format_number;
use crate::state::{AppState, BodyKind, step_label};
use crate::theme;
use planora_exchange::MeshTransform;
use planora_feature::expr::number_text;
use planora_feature::{
    BlendArt, BodyRef, BodyScale, FeatureId, FeatureKind, FeatureStatus, FieldKey, ParamUnit,
    ProfileSel, SketchPlane, StandardPlane, StepShape, UcsPart, field_unit, field_value,
};
use planora_i18n::{DisplayUnit, current_unit, fmt_num, localize_decimal, tr};
use planora_kernel::bounds::ExactBounds;
use planora_kernel::{BoolOp, Kernel};
use planora_math::DVec3;
use planora_render::Pick;

/// Beschriftung der Zeile „Geschlossen“: Der Bericht stammt vom Einlesen; das Export-Fenster
/// prüft nach der Lage noch einmal und kann deshalb ein anderes Ergebnis zeigen.
fn closed_at_import_label() -> String {
    tr!("props-closed-at-import")
}

/// Bezeichnung der Zahlenfelder für die Lage (die Einheit steht hier, nicht in jedem Feld, damit
/// die Zahlen in ein Drittel der Feldbreite passen).
pub fn position_label() -> String {
    tr!("props-position-label", unit = planora_i18n::unit_symbol())
}

/// Bezeichnung der Zahlenfelder für die Drehung eines Netz-Körpers.
pub fn rotation_label() -> String {
    tr!("props-rotation-label")
}

/// Warnung unter den Zeilen: der Bericht von damals, als solcher gekennzeichnet.
fn import_warning(r: &planora_exchange::MeshReport) -> String {
    tr!("props-at-import", report = report_text(r))
}

/// Hinweis unter den Netz-Körpern (ein Satz, ohne doppelte Leerzeichen).
fn mesh_body_hint() -> String {
    tr!("props-mesh-body-hint")
}

/// Warnung bei STEP-Körpern mit grober Genauigkeit der Datei (gröber als 1e-5 mm), in Warnfarbe.
pub fn step_coarse_hint() -> String {
    tr!("props-step-coarse-hint")
}

/// Genauigkeit (in mm) für die Anzeige in der Anzeigeeinheit: höchstens vier gültige Stellen,
/// Dezimaltrenner der Sprache, ohne überflüssige Nullen („0,001 mm“, „0,00000254 mm“), wie in den
/// Meldungen des STEP-Lesers.
fn tolerance_text(t_mm: f64) -> String {
    let unit = current_unit();
    if !t_mm.is_finite() || t_mm <= 0.0 {
        return format!("0 {}", unit.symbol());
    }
    let t = unit.to_display(t_mm);
    let digits = (3 - t.log10().floor() as i32).max(0) as usize;
    let s = format!("{t:.digits$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    format!("{} {}", planora_i18n::localize_decimal(&s), unit.symbol())
}

/// Genauigkeit der Datei für die Anzeige; nennt die Datei keine, „unbekannt“ mit dem
/// angenommenen Wert (P4).
fn accuracy_text(shape: &StepShape) -> String {
    let t = tolerance_text(shape.tolerance_mm());
    if shape.tolerance_known() {
        t
    } else {
        tr!("props-accuracy-unknown", assumed = t)
    }
}

/// Zeilen „Flächen“ und „Genauigkeit der Datei“ einer STEP-Form (Flächen der Form, wie sie aus
/// der Datei kam; „–“, wenn sie sich nicht lesen lässt). `faces_label` ist die Bezeichnung der
/// ersten Zeile.
fn step_rows(state: &AppState, shape: &StepShape, faces_label: String) -> Vec<(String, String)> {
    let faces = shape.solid().map_or_else(
        |_| "–".to_string(),
        |s| state.kernel.counts(s).0.to_string(),
    );
    vec![
        (faces_label, faces),
        (tr!("props-accuracy"), accuracy_text(shape)),
    ]
}

/// Warnung unter den Zeilen eines groben STEP-Körpers.
fn step_warning(ui: &mut egui::Ui, shape: &StepShape) {
    if shape.is_coarse() {
        ui.colored_label(warning_color(ui.visuals().dark_mode), step_coarse_hint());
    }
}

/// Eigenschaften: für einen gewählten Körper Maße, Fläche/Kante und Position; für ein
/// gewähltes Feature Art, Name, Status und Parameter.
pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    theme::section_header(ui, &tr!("tab-properties"), theme::HEADER_H);
    ui.add_space(theme::SPACE_1);
    show_content(ui, state);
}

/// Wie [`show`], ohne den Abschnittskopf (den zeigt dann der Aufrufer, z. B. als Umschalter).
pub fn show_content(ui: &mut egui::Ui, state: &mut AppState) {
    if let Some(index) = state.selected_body.filter(|&i| i < state.bodies.len()) {
        body(ui, state, index);
    } else if let Some(id) = state
        .selected_feature
        .filter(|id| state.document.feature(*id).is_some())
    {
        feature(ui, state, id);
    } else if let Some((id, kind)) = state
        .selected_feature
        .filter(|id| state.is_construction_copy(*id))
        .and_then(|id| Some((id, state.construct_kind(id)?)))
    {
        construction_copy(ui, state, id, kind);
    } else if let Some(p) = state.selected_origin_plane() {
        ui.label(crate::browser::origin_plane_name(p));
    } else if let Some(id) = state.selected_analysis_id() {
        analysis(ui, state, id);
    } else {
        ui.weak(tr!("props-nothing-selected"));
    }
}

/// Gewählte Analyse: ein Querschnitt zeigt seine Eingaben ([`section`]), eine Zebra-Analyse
/// ebenso ([`zebra`]), ein Schwerpunkt ([`center_of_mass`]) Koordinaten und Gesamtmasse.
fn analysis(ui: &mut egui::Ui, state: &mut AppState, id: u32) {
    use planora_feature::AnalysisKind;
    let mut retry = None;
    match state.document.analysis(id).map(|a| &a.kind) {
        Some(AnalysisKind::Section(def)) => section(ui, state, id, def),
        Some(AnalysisKind::Zebra(def)) => zebra(ui, state, id, def),
        Some(AnalysisKind::CenterOfMass { .. }) => center_of_mass(ui, state, id),
        Some(AnalysisKind::Curvature(def)) => curvature(ui, state, id, def),
        Some(AnalysisKind::MinRadius(def)) => {
            if min_radius(ui, state, id, def) {
                retry = Some(def.bodies.clone());
            }
        }
        // Eigene Eigenschaften der Entformschräge und Zugänglichkeit folgen mit ihren Fenstern.
        Some(
            AnalysisKind::Draft(_)
            | AnalysisKind::Accessibility(_)
            | AnalysisKind::Isocurve(_)
            | AnalysisKind::CurvatureComb(_),
        )
        | None => {}
    }
    if let Some(bodies) = retry {
        crate::min_radius_cache::retry(state, &bodies);
        // Der neue Auftrag läuft: gleich neu zeichnen, damit „Wird berechnet“ und das Ergebnis
        // ohne Mausbewegung erscheinen.
        ui.ctx().request_repaint();
    }
}

/// Zebra-Analyse (10e): Name, Richtung, Wiederholungen, Deckkraft, „Streifen fixieren“ und
/// „Hohe Qualität“; ohne vorhandene Körper der Hinweis dazu.
fn zebra(ui: &mut egui::Ui, state: &AppState, id: u32, def: &planora_feature::ZebraDef) {
    use planora_feature::ZebraDirection;
    let yes_no = |b: bool| if b { tr!("props-yes") } else { tr!("props-no") };
    row(
        ui,
        &tr!("props-name"),
        theme::value(crate::center_of_mass::analysis_name(state, id)),
    );
    if crate::zebra::has_warning(state, id) {
        ui.add(egui::Label::new(egui::RichText::new(tr!("analysis-no-bodies")).weak()).wrap());
    }
    let direction = match def.direction {
        ZebraDirection::Vertical => tr!("zebra-vertical"),
        ZebraDirection::Horizontal => tr!("zebra-horizontal"),
    };
    row(ui, &tr!("zebra-direction"), theme::value(direction));
    row(
        ui,
        &tr!("zebra-repetitions"),
        theme::value(def.repetitions.to_string()),
    );
    row(
        ui,
        &tr!("zebra-opacity"),
        theme::value(format!("{} %", def.opacity_pct)),
    );
    row(
        ui,
        &tr!("zebra-fix"),
        theme::value(yes_no(def.fixed.is_some())),
    );
    row(
        ui,
        &tr!("zebra-high-quality"),
        theme::value(yes_no(def.high_quality)),
    );
}

/// Krümmungskarte (10f): Name, Art, je nach Art Darstellung und Skala oder die Grenze (in der
/// Dokumenteinheit), Deckkraft und „Hohe Qualität“; ohne vorhandene Körper der Hinweis dazu.
fn curvature(ui: &mut egui::Ui, state: &AppState, id: u32, def: &planora_feature::CurvatureDef) {
    use planora_feature::{CurvatureKind, CurvatureStyle};
    let yes_no = |b: bool| if b { tr!("props-yes") } else { tr!("props-no") };
    let unit = current_unit();
    let limit = |k: f64| {
        format!(
            "{} {}",
            crate::curvature_map_dialog::format_limit(
                crate::curvature_map_dialog::curvature_in_unit(k, unit)
            ),
            crate::curvature_map_dialog::curvature_symbol(unit)
        )
    };
    row(
        ui,
        &tr!("props-name"),
        theme::value(crate::center_of_mass::analysis_name(state, id)),
    );
    if crate::zebra::has_warning(state, id) {
        ui.add(egui::Label::new(egui::RichText::new(tr!("analysis-no-bodies")).weak()).wrap());
    }
    let kind = match def.kind {
        CurvatureKind::Gauss => tr!("curvature-gauss"),
        CurvatureKind::PrincipalMin => tr!("curvature-principal-min"),
        CurvatureKind::PrincipalMax => tr!("curvature-principal-max"),
    };
    row(ui, &tr!("curvature-kind"), theme::value(kind));
    match def.kind {
        CurvatureKind::Gauss => {
            let style = match def.style {
                CurvatureStyle::Smooth => tr!("curvature-smooth"),
                CurvatureStyle::Bands => tr!("curvature-bands"),
            };
            row(ui, &tr!("curvature-style"), theme::value(style));
            row(
                ui,
                &tr!("curvature-scale"),
                theme::value(def.scale.to_string()),
            );
        }
        CurvatureKind::PrincipalMin => row(
            ui,
            &tr!("curvature-upper-limit"),
            theme::value(limit(def.upper_limit)),
        ),
        CurvatureKind::PrincipalMax => row(
            ui,
            &tr!("curvature-lower-limit"),
            theme::value(limit(def.lower_limit)),
        ),
    }
    row(
        ui,
        &tr!("analysis-opacity"),
        theme::value(format!("{} %", def.opacity_pct)),
    );
    row(
        ui,
        &tr!("analysis-high-quality"),
        theme::value(yes_no(def.high_quality)),
    );
}

/// Minimalradius (10f): Name, größter Werkzeugradius und Minimalradius (in der
/// Dokumenteinheit), Deckkraft, „Scharfe Kanten“ und der kleinste Radius der Körper (auch bei
/// ausgeblendeter Analyse); ohne vorhandene Körper der Hinweis dazu. Nach einem gescheiterten
/// Auftrag der Knopf „Erneut versuchen“; `true` = geklickt.
fn min_radius(
    ui: &mut egui::Ui,
    state: &AppState,
    id: u32,
    def: &planora_feature::MinRadiusDef,
) -> bool {
    let yes_no = |b: bool| if b { tr!("props-yes") } else { tr!("props-no") };
    row(
        ui,
        &tr!("props-name"),
        theme::value(crate::center_of_mass::analysis_name(state, id)),
    );
    if crate::zebra::has_warning(state, id) {
        ui.add(egui::Label::new(egui::RichText::new(tr!("analysis-no-bodies")).weak()).wrap());
    }
    row(
        ui,
        &tr!("min-radius-tool"),
        theme::value(planora_i18n::fmt_len(def.tool_radius_mm)),
    );
    row(
        ui,
        &tr!("min-radius-min"),
        theme::value(planora_i18n::fmt_len(def.min_radius_mm)),
    );
    row(
        ui,
        &tr!("analysis-opacity"),
        theme::value(format!("{} %", def.opacity_pct)),
    );
    row(
        ui,
        &tr!("min-radius-sharp"),
        theme::value(yes_no(def.sharp_edges)),
    );
    let status = crate::min_radius_cache::status(state, &def.bodies);
    if status == crate::min_radius_cache::RadiusStatus::Computing {
        ui.ctx().request_repaint();
    }
    row(
        ui,
        &tr!("min-radius-smallest"),
        theme::value(crate::min_radius_cache::radius_text(status)),
    );
    // Gescheiterter Auftrag (Z-10f-1): neu starten ohne neuen Stand der Körper.
    status == crate::min_radius_cache::RadiusStatus::Failed
        && ui.button(tr!("analysis-retry")).clicked()
}

/// Querschnittanalyse (10c): Name, Ebene (bei ungültigem Bezug mit Hinweis), Abstand, Winkel,
/// Umkehren, Schnittfarbe und Schraffur.
fn section(ui: &mut egui::Ui, state: &AppState, id: u32, def: &planora_feature::SectionDef) {
    use planora_feature::SectionColor;
    let yes_no = |b: bool| if b { tr!("props-yes") } else { tr!("props-no") };
    row(
        ui,
        &tr!("props-name"),
        theme::value(crate::center_of_mass::analysis_name(state, id)),
    );
    let plane = crate::plane_dialog::describe(
        state,
        &crate::plane_dialog::SlotValue::Base(def.base.clone()),
    );
    row(ui, &tr!("section-plane"), theme::value(plane));
    if crate::section_analysis::has_warning(state, id) {
        ui.add(egui::Label::new(egui::RichText::new(tr!("section-base-invalid")).weak()).wrap());
    }
    row(ui, &tr!("section-offset"), theme::value(mm(def.offset_mm)));
    row(
        ui,
        &tr!("section-angle"),
        theme::value(format!("{} °", format_number(def.angle_deg, 2))),
    );
    row(ui, &tr!("section-flip"), theme::value(yes_no(def.flipped)));
    let color = match def.color {
        SectionColor::FromBody => tr!("section-color-from-body"),
        SectionColor::Custom(_) => tr!("section-color-custom"),
    };
    row(ui, &tr!("section-color"), theme::value(color));
    row(
        ui,
        &tr!("props-section-hatch"),
        theme::value(yes_no(def.hatch)),
    );
}

/// Schwerpunkt-Analyse (10b): Name, Koordinaten in der Welt und Gesamtmasse; „rechnet …“,
/// solange die Rechnung läuft, sonst der Grund, warum es keinen Wert gibt.
fn center_of_mass(ui: &mut egui::Ui, state: &AppState, id: u32) {
    use crate::center_of_mass::{ComStatus, analysis_name, coords_text, mass_text};
    use crate::properties_dialog::{computing, dash};
    row(
        ui,
        &tr!("props-name"),
        theme::value(analysis_name(state, id)),
    );
    let view = state.com_view.get(&id);
    let (coords, mass) = match view {
        None => (computing(), computing()),
        Some(v) => match &v.status {
            ComStatus::Ready => (v.point.map_or_else(dash, coords_text), mass_text(v)),
            ComStatus::Pending => (computing(), computing()),
            ComStatus::NoBodies
            | ComStatus::Unavailable(_)
            | ComStatus::MeshOpen
            | ComStatus::MaterialMissing(_) => (dash(), dash()),
        },
    };
    row(ui, &tr!("props-analysis-coords"), theme::value(coords));
    row(ui, &tr!("props-total-mass"), theme::value(mass));
    match view.map(|v| &v.status) {
        Some(ComStatus::NoBodies) => {
            ui.weak(tr!("analysis-no-bodies"));
        }
        Some(s) if s.is_unavailable() => {
            ui.weak(s.reason().unwrap_or_default());
        }
        _ => {}
    }
}

/// Namensfeld eines Features. Während der Eingabe steht der Entwurf im Speicher von egui,
/// damit sich das Feld auch kurz leeren lässt (leere Namen sind ungültig und werden nicht
/// übernommen). Liefert einen neuen, gültigen Namen.
fn name_field(ui: &mut egui::Ui, id: Option<FeatureId>, current: &str) -> Option<String> {
    let key = egui::Id::unique(("feature_name", id));
    let mut name = ui
        .data(|d| d.get_temp::<String>(key))
        .unwrap_or_else(|| current.to_string());
    let response = theme::text_field(ui, egui::TextEdit::singleline(&mut name));
    let mut renamed = None;
    if response.changed() {
        if !name.trim().is_empty() && name != current {
            renamed = Some(name.clone());
        }
        ui.data_mut(|d| d.insert_temp(key, name));
    } else if !response.has_focus() {
        ui.data_mut(|d| d.remove::<String>(key));
    }
    renamed
}

/// Zeile „Bezeichnung – Wert“ in der Breite des Felds. Passt beides nebeneinander, steht der Wert
/// rechtsbündig neben der Bezeichnung; sonst steht er darunter und bricht um. So wird kein Wert
/// abgeschnitten, auch nicht bei langen Zahlen oder Namen (Hand-Prüfung Haltepunkt 2).
fn row(ui: &mut egui::Ui, label: &str, value: impl Into<egui::WidgetText>) {
    let value: egui::WidgetText = value.into();
    let fits = {
        let width = |text: egui::WidgetText| {
            text.into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            )
            .size()
            .x
        };
        width(label.into()) + theme::SPACE_2 + width(value.clone()) <= ui.available_width()
    };
    if fits {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(value);
            });
        });
    } else {
        ui.label(label);
        ui.add(egui::Label::new(value).wrap());
        ui.add_space(theme::SPACE_1);
    }
}

/// Rundungsreste unter 1e-6 mm als 0: Sonst zeigt das Feld „-0.0“.
fn without_residue(mm: f64) -> f64 {
    if mm.abs() < 1e-6 { 0.0 } else { mm }
}

/// Drei Zahlenfelder x, y, z unter der Bezeichnung `label`, nebeneinander in der Breite des
/// Felds. Passt eine Zahl nicht in ihr Drittel, stehen die drei Felder im nächsten Bild
/// untereinander (mit x, y, z davor), damit keine Zahl abgeschnitten wird; während des Ziehens
/// bleibt die Anordnung. `key` unterscheidet die Gruppen. Liefert, ob gerade gezogen wird.
fn xyz_fields(
    ui: &mut egui::Ui,
    key: &'static str,
    label: &str,
    values: [&mut f64; 3],
    speed: f64,
) -> bool {
    ui.label(label);
    let stacked_key = egui::Id::unique(("planora-xyz-stacked", key));
    let stacked = ui
        .data(|d| d.get_temp::<bool>(stacked_key))
        .unwrap_or(false);
    let gap = theme::SPACE_1;
    let w = ((ui.available_width() - 2.0 * gap) / 3.0).floor();
    let mut dragging = false;
    let mut too_wide = false;
    // Feste Id je Achse: der Zustand eines Felds (Ziehen, Eingabe) hängt nicht an der Anordnung.
    let mut one = |ui: &mut egui::Ui, axis: usize, v: &mut f64| {
        let r = ui
            .scope_builder(
                egui::UiBuilder::new().scope_id(egui::Id::unique(("planora-xyz", key, axis))),
                |ui| {
                    ui.spacing_mut().interact_size.x = w;
                    ui.spacing_mut().button_padding.x = theme::SPACE_1;
                    theme::field(ui, egui::DragValue::new(v).speed(speed))
                },
            )
            .inner;
        dragging |= r.dragged();
        too_wide |= r.rect.width() > w + 0.5;
    };
    if stacked {
        for (axis, (name, v)) in ["x", "y", "z"].into_iter().zip(values).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.weak(name);
                one(ui, axis, v);
            });
        }
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (axis, v) in values.into_iter().enumerate() {
                one(ui, axis, v);
            }
        });
    }
    if !dragging && too_wide != stacked {
        ui.data_mut(|d| d.insert_temp(stacked_key, too_wide));
        crate::shell_panels::discard(ui.ctx(), "Eigenschaften: Zahlenfelder neu angeordnet");
    }
    dragging
}

/// Länge (in mm) mit Einheit der Anzeige.
fn mm(v: f64) -> String {
    planora_i18n::fmt_len(v)
}

/// Drei Längen (in mm) „x / y / z“ mit Einheit der Anzeige.
pub(crate) fn triple(v: DVec3) -> String {
    format!(
        "{} / {} / {} {}",
        planora_i18n::fmt_len_num(v.x),
        planora_i18n::fmt_len_num(v.y),
        planora_i18n::fmt_len_num(v.z),
        current_unit().symbol()
    )
}

/// Drei Längen (in mm) „a × b × c“ mit Einheit der Anzeige.
fn times(v: DVec3) -> String {
    format!(
        "{} × {} × {} {}",
        planora_i18n::fmt_len_num(v.x),
        planora_i18n::fmt_len_num(v.y),
        planora_i18n::fmt_len_num(v.z),
        current_unit().symbol()
    )
}

/// Nummern (ab 1) der heute gewählten Profile, durch Komma getrennt. Passt keins, steht bei
/// einer alten Profilnummer, die nur noch der alte Algorithmus kennt, „altes Profil n“ (so wird
/// der Körper berechnet; die Nummer ist keine der heutigen Liste), sonst „nicht mehr
/// vorhanden“.
fn profile_numbers(state: &AppState, sketch: FeatureId, sel: &ProfileSel) -> String {
    let mut found = state.selected_profile_indices(sketch, sel);
    if !found.is_empty() {
        found.sort_unstable();
        return found
            .iter()
            .map(|i| (i + 1).to_string())
            .collect::<Vec<_>>()
            .join(", ");
    }
    match (sel, state.document.sketch_of(sketch)) {
        (ProfileSel::Index(n), Some(sk)) if *n < state.profile_cache.legacy_count(sk) => {
            tr!("props-profile-legacy", n = n + 1)
        }
        _ => tr!("props-profile-lost"),
    }
}

/// Parameter des Features `f` als Text (Bezeichnung, Wert): wie [`parameter_rows`], dazu was am
/// Feature selbst hängt (beim BKS Formeln und berechnete Lage).
pub fn feature_rows(state: &AppState, f: &planora_feature::Feature) -> Vec<(String, String)> {
    match &f.kind {
        FeatureKind::Ucs(uf) => crate::ucs_dialog::property_rows(state, uf, Some(f)),
        kind => parameter_rows(state, kind),
    }
}

/// „Maßstab“: die Körper, der Punkt und die Faktoren.
fn scale_rows(state: &AppState, kind: &FeatureKind, s: &BodyScale) -> Vec<(String, String)> {
    let body = |b: &BodyRef| (tr!("props-body"), state.body_ref_name(*b));
    let mut rows: Vec<_> = s.bodies.iter().map(body).collect();
    let point = SlotValue::Point(s.point.clone());
    rows.push((tr!("move-slot-point"), describe(state, &point)));
    rows.extend(planora_feature::field_keys(kind).into_iter().map(|key| {
        let v = field_value(kind, key).unwrap_or_default();
        (planora_feature::field_label(kind, key), field_text(v))
    }));
    rows
}

/// Parameter einer Feature-Art als Text (Bezeichnung, Wert). Ohne das Feature fehlt beim BKS,
/// was an ihm hängt (Formeln, berechnete Lage); dafür [`feature_rows`].
pub fn parameter_rows(state: &AppState, kind: &FeatureKind) -> Vec<(String, String)> {
    let doc = &state.document;
    let feature_name = |id: FeatureId| crate::plane_dialog::feature_name(state, id);
    match kind {
        FeatureKind::Axis(af) => crate::axis_info::property_rows(state, &af.def),
        FeatureKind::Point(pf) => crate::point_info::property_rows(state, &pf.def),
        FeatureKind::Ucs(uf) => crate::ucs_dialog::property_rows(state, uf, None),
        FeatureKind::Sketch(s) => {
            let plane = match &s.plane {
                SketchPlane::Standard(StandardPlane::XY) => tr!("tree-plane-xy"),
                SketchPlane::Standard(StandardPlane::XZ) => tr!("tree-plane-xz"),
                SketchPlane::Standard(StandardPlane::YZ) => tr!("tree-plane-yz"),
                SketchPlane::OnFace(r) => tr!(
                    "props-on-face",
                    role = planora_feature::role_label(&r.role),
                    name = feature_name(FeatureId(r.origin))
                ),
                // Skizzen 6: Name der Konstruktionsebene.
                SketchPlane::OnPlane(id) => feature_name(*id),
                SketchPlane::OnUcs(id, p) => {
                    crate::ucs_part::label(feature_name(*id), UcsPart::Plane(*p))
                }
            };
            vec![
                (tr!("props-plane"), plane),
                (tr!("props-curves"), s.sketch.curves().count().to_string()),
                (tr!("props-edge-copies"), s.copies.len().to_string()),
            ]
        }
        FeatureKind::Box { size, origin } => vec![
            (tr!("props-size"), times(*size)),
            (tr!("props-position"), triple(*origin)),
        ],
        FeatureKind::Cylinder {
            radius,
            height,
            origin,
        }
        | FeatureKind::Cone {
            radius,
            height,
            origin,
        } => vec![
            (tr!("props-radius"), mm(*radius)),
            (tr!("props-height"), mm(*height)),
            (tr!("props-position"), triple(*origin)),
        ],
        FeatureKind::Sphere { radius, origin } => {
            vec![
                (tr!("props-radius"), mm(*radius)),
                (tr!("props-position"), triple(*origin)),
            ]
        }
        FeatureKind::Extrude {
            sketch,
            profiles,
            height,
            taper,
            ..
        } => {
            let mut rows = vec![
                (tr!("props-sketch"), feature_name(*sketch)),
                (
                    tr!("props-profile"),
                    profile_numbers(state, *sketch, profiles),
                ),
                (tr!("props-height"), mm(*height)),
            ];
            // Ohne Verjüngung bleibt die Liste wie bisher.
            if *taper != 0.0 {
                rows.push((
                    tr!("extrude-taper"),
                    format!("{} °", format_number(*taper, 2)),
                ));
            }
            rows
        }
        FeatureKind::Revolve {
            sketch,
            profiles,
            axis,
            ..
        } => vec![
            (tr!("props-sketch"), feature_name(*sketch)),
            (
                tr!("props-profile"),
                profile_numbers(state, *sketch, profiles),
            ),
            (
                tr!("props-axis"),
                tr!("props-curve-n", n = axis.index() + 1),
            ),
        ],
        FeatureKind::Hole(h) => crate::hole_dialog::property_rows(state, h),
        FeatureKind::Boolean { target, tool, op } => vec![
            (tr!("edit-target"), state.body_ref_name(*target)),
            (tr!("edit-tool"), state.body_ref_name(*tool)),
            (
                tr!("props-operation"),
                match op {
                    BoolOp::Union => tr!("chip-union"),
                    BoolOp::Difference => tr!("chip-subtract"),
                    BoolOp::Intersection => tr!("chip-intersect"),
                },
            ),
        ],
        FeatureKind::MoveBodies(m) => m
            .bodies
            .iter()
            .map(|b| (tr!("props-body"), state.body_ref_name(*b)))
            .collect(),
        FeatureKind::ScaleBodies(s) => scale_rows(state, kind, s),
        FeatureKind::CopyBodies(c) => c
            .bodies()
            .map(|b| (tr!("props-body"), state.body_ref_name(b)))
            .collect(),
        FeatureKind::RemoveBody { body } => vec![(tr!("props-body"), state.body_ref_name(*body))],
        FeatureKind::Shell(spec) => crate::shell_info::property_rows(state, spec),
        FeatureKind::OffsetFaces(spec) => crate::face_edit_info::offset_rows(state, spec),
        FeatureKind::Thread(spec) => crate::face_edit_info::thread_rows(state, spec),
        FeatureKind::MoveFaces(spec) => crate::face_edit_info::pick_rows(state, &spec.picks),
        FeatureKind::ReplaceFaces(spec) => crate::face_edit_info::replace_rows(state, spec),
        FeatureKind::Combine(spec) => crate::split_info::combine_rows(state, spec),
        FeatureKind::SplitBody(spec) => crate::split_info::split_body_rows(state, spec),
        FeatureKind::SplitFace(spec) => crate::split_info::split_face_rows(state, spec),
        FeatureKind::Taper(spec) => crate::face_edit_info::taper_rows(state, spec),
        FeatureKind::SilhouetteSplit(spec) => crate::split_info::silhouette_rows(state, spec),
        FeatureKind::Pattern(p) => crate::pattern_dialog::property_rows(state, p),
        FeatureKind::Mirror(m) => crate::mirror_dialog::property_rows(state, m),
        FeatureKind::Move { body, delta } => vec![
            (tr!("props-body"), state.body_ref_name(*body)),
            (tr!("props-displacement"), triple(*delta)),
        ],
        FeatureKind::Verrunden {
            body,
            edges,
            art,
            tangentenkette,
        } => {
            let mut rows = vec![
                (tr!("props-body"), state.body_ref_name(*body)),
                (tr!("props-edges"), edges.len().to_string()),
                (tr!("props-kind"), art.kind_label().to_string()),
            ];
            match art {
                BlendArt::Rundung { radius } => rows.push((tr!("props-radius"), mm(*radius))),
                BlendArt::RundungVariabel { punkte } => {
                    rows.push((tr!("props-points"), punkte.len().to_string()))
                }
                BlendArt::FaseGleich { abstand } => {
                    rows.push((tr!("blend-field-distance"), mm(*abstand)))
                }
                BlendArt::FaseZwei { abstand1, abstand2 } => {
                    rows.push((tr!("blend-field-distance-1"), mm(*abstand1)));
                    rows.push((tr!("blend-field-distance-2"), mm(*abstand2)));
                }
                BlendArt::FaseWinkel { abstand, winkel } => {
                    rows.push((tr!("blend-field-distance"), mm(*abstand)));
                    rows.push((
                        tr!("blend-field-angle"),
                        format!("{} °", format_number(*winkel, 2)),
                    ));
                }
            }
            rows.push((
                tr!("props-tangent-chain"),
                if *tangentenkette {
                    tr!("props-on")
                } else {
                    tr!("props-off")
                },
            ));
            rows
        }
        FeatureKind::MeshBody {
            mesh,
            offset,
            rotation,
            scale,
        } => {
            let triangles = doc.mesh(*mesh).map_or(0, |m| m.triangle_count());
            let d = euler_degrees(*rotation);
            vec![
                (tr!("props-mesh"), tr!("props-triangles", n = triangles)),
                (tr!("props-position"), triple(*offset)),
                (
                    tr!("props-rotation"),
                    format!(
                        "{} / {} / {} °",
                        format_number(d.x, 2),
                        format_number(d.y, 2),
                        format_number(d.z, 2)
                    ),
                ),
                (tr!("props-scale"), format_number(*scale, 4)),
            ]
        }
        // Keine Zahlenfelder (P6): nur Angaben zur Form aus der Datei.
        FeatureKind::StepBody { shape } => doc
            .step_shape(*shape)
            .map_or_else(Vec::new, |s| step_rows(state, s, tr!("props-faces"))),
        FeatureKind::Plane(pf) => crate::plane_dialog::property_rows(state, &pf.def),
        // Plug-in-Körper: Plug-in, Farbe, Ordner und Bemerkung sind Felder, keine Zeilen
        // ([`plugin_look_fields`]).
        FeatureKind::PluginBody(_) => Vec::new(),
        // Träger, Bild und die Werte des Fensters.
        FeatureKind::Canvas(c) => {
            use planora_feature::CanvasBase;
            let plane = match &c.base {
                CanvasBase::Standard(StandardPlane::XY) => tr!("tree-plane-xy"),
                CanvasBase::Standard(StandardPlane::XZ) => tr!("tree-plane-xz"),
                CanvasBase::Standard(StandardPlane::YZ) => tr!("tree-plane-yz"),
                CanvasBase::Face(r) => tr!(
                    "props-on-face",
                    role = planora_feature::role_label(&r.role),
                    name = feature_name(FeatureId(r.origin))
                ),
                CanvasBase::Plane(id) => feature_name(*id),
                CanvasBase::Ucs(id, p) => {
                    crate::ucs_part::label(feature_name(*id), UcsPart::Plane(*p))
                }
            };
            let on_off = |b: bool| if b { tr!("props-on") } else { tr!("props-off") };
            let (w, h) = doc.image(c.image).map_or((0, 0), |i| (i.width, i.height));
            // Felder wie im Fenster: Y nach unten, Winkel im Uhrzeigersinn.
            vec![
                (tr!("props-plane"), plane),
                (
                    tr!("insert-canvas-image"),
                    tr!("insert-canvas-size", w = w, h = h),
                ),
                (tr!("insert-canvas-opacity"), format!("{} %", c.opacity)),
                (
                    tr!("insert-canvas-display-through"),
                    on_off(c.display_through),
                ),
                (tr!("insert-canvas-selectable"), on_off(c.selectable)),
                (tr!("insert-offset-x"), mm(c.offset.x)),
                (tr!("insert-offset-y"), mm(-c.offset.y)),
                (
                    tr!("insert-angle-z"),
                    format!("{} °", format_number(-c.angle.to_degrees(), 2)),
                ),
                (
                    tr!("props-scale"),
                    format!(
                        "{} / {}",
                        format_number(c.scale.x, 4),
                        format_number(c.scale.y, 4)
                    ),
                ),
                (tr!("insert-flip-h"), on_off(c.flip_h)),
                (tr!("insert-flip-v"), on_off(c.flip_v)),
            ]
        }
    }
}

/// Eigenschaften eines Features der Zeitleiste.
/// Kopie einer Ebene, einer Achse oder eines Punkts: Name, Art und der Schritt, der sie anlegt;
/// „Bearbeiten“ öffnet diesen.
fn construction_copy(
    ui: &mut egui::Ui,
    state: &mut AppState,
    id: FeatureId,
    kind: crate::construct_object::ConstructKind,
) {
    use crate::construct_object::ConstructKind as K;
    let label = match kind {
        K::Plane => tr!("feature-label-plane"),
        K::Axis => tr!("feature-label-axis"),
        K::Point => tr!("feature-label-point"),
        K::Ucs => tr!("feature-label-ucs"),
    };
    let name = state.document.object_name(id).to_string();
    let step = state.document.object_name(id.owner()).to_string();
    ui.label(tr!("props-name"));
    let renamed = name_field(ui, Some(id), &name);
    ui.add_space(6.0);
    row(ui, &tr!("props-kind"), theme::value(label));
    row(ui, &tr!("props-belongs-to"), theme::value(step));
    ui.add_space(8.0);
    let edit = ui.button(tr!("props-edit")).clicked();
    if let Some(name) = renamed {
        let _ = state.rename_feature(id, &name);
    }
    if edit {
        crate::browser::open_editor(state, id.owner());
    }
}

fn feature(ui: &mut egui::Ui, state: &mut AppState, id: FeatureId) {
    let Some(f) = state.document.feature(id) else {
        return;
    };
    let (name, label, status) = (f.name.clone(), f.kind.label(), f.status.clone());
    let warning = f.warning().map(str::to_string);
    let rows = feature_rows(state, f);
    let sketch = matches!(f.kind, FeatureKind::Sketch(_));
    ui.label(tr!("props-name"));
    let renamed = name_field(ui, Some(id), &name);
    ui.add_space(6.0);
    row(ui, &tr!("props-kind"), theme::value(label));
    let weak = |text: String| egui::RichText::new(text).weak();
    let status_text = match &status {
        // Skizzen 6: berechnet, aber mit Warnung (etwa verlorener Bezug einer Projektion).
        FeatureStatus::Ok => match &warning {
            Some(w) => egui::RichText::new(tr!("props-status-warning", warning = w.as_str()))
                .color(theme::palette(ui.visuals().dark_mode).warning),
            None => theme::value(tr!("props-status-ok")),
        },
        FeatureStatus::Error(e) => egui::RichText::new(tr!("props-status-error", error = e))
            .color(error_color(ui.visuals().dark_mode)),
        FeatureStatus::Skipped(why) => weak(tr!("props-status-skipped", why = why)),
        FeatureStatus::Suppressed => weak(tr!("tree-status-suppressed")),
        FeatureStatus::NotComputed => weak(tr!("props-status-not-computed")),
    };
    row(ui, &tr!("props-status"), status_text);
    for (k, v) in &rows {
        row(ui, k, theme::value(v));
    }
    if let Some(shape) = state.document.step_body(id).cloned() {
        step_warning(ui, &shape);
    }
    let look = plugin_look_fields(ui, state, id);
    ui.add_space(8.0);
    let edit = ui
        .button(if sketch {
            tr!("props-open-sketch")
        } else {
            tr!("props-edit")
        })
        .clicked();
    if let Some(name) = renamed {
        let _ = state.rename_feature(id, &name);
    }
    if let Some(edit) = look {
        let _ = crate::plugin_look::apply_look(state, id, edit);
    }
    if edit {
        // Derselbe Anfang wie Leiste und Baum (Markersprung, Spec §4.10).
        crate::browser::open_editor(state, id);
    }
}

/// Masseneigenschaften des Körpers `index` aus dem [`crate::mass_cache::MassCache`] (Genauigkeit
/// der Einstellung) und sein Material (`None`: keines, Spec §6).
fn body_mass(
    state: &mut AppState,
    index: usize,
) -> (
    crate::mass_cache::MassState,
    Option<planora_material::Material>,
) {
    let key = state.document.body_key(state.bodies[index].source);
    let mut cache = std::mem::take(&mut state.mass_cache);
    let acc = cache.accuracy;
    let mass = cache.get(state, key, acc);
    state.mass_cache = cache;
    (mass, state.document.body_material(key))
}

/// Zeilen „Material“, „Masse“, „Volumen“, „Oberfläche“ und „Schwerpunkt“ (10b): genau bei
/// B-rep-Körpern, „≈“ aus dem Netz, „–“ ohne Wert, „rechnet …“ solange die Rechnung läuft.
/// Ohne Material (Spec §6) Material und Masse „–“ mit Hinweis „Kein Material zugewiesen“;
/// Volumen, Oberfläche und der geometrische Mittelpunkt bleiben.
fn mass_rows(
    ui: &mut egui::Ui,
    mass: &crate::mass_cache::MassState,
    material: Option<&planora_material::Material>,
) {
    use crate::mass_cache::MassState;
    use crate::properties_dialog::{computing, current_mass_units, dash, fmt3, fmt3_sig};
    row(
        ui,
        &tr!("props-material"),
        theme::value(material.map_or_else(dash, |m| m.display_name())),
    );
    let units = current_mass_units();
    // Millimeter in die Längeneinheit, wie im Eigenschaften-Fenster: Volumen und Fläche
    // zeigen wie die Masse drei Nachkommastellen.
    let k = 1e-3 / units.length_m;
    let (approx, m) = match mass {
        MassState::Exact(m) => ("", Some(m)),
        MassState::Approx(m) => ("≈ ", Some(m)),
        _ => ("", None),
    };
    let text = |f: &dyn Fn(&planora_measure::BodyMass) -> String| match (mass, m) {
        (MassState::Pending, _) => computing(),
        (_, Some(m)) => format!("{approx}{}", f(m)),
        _ => dash(),
    };
    // kg/m³ · mm³ = 10⁻⁹ kg.
    let mass_text = match material {
        Some(material) => text(&|m| {
            let kg = m.volume * material.density * 1e-9;
            format!("{} {}", fmt3(kg / units.mass_kg), units.mass)
        }),
        None if matches!(mass, MassState::Pending) => computing(),
        None => dash(),
    };
    row(ui, &tr!("props-mass"), theme::value(mass_text));
    row(
        ui,
        &tr!("props-volume"),
        theme::value(text(&|m| {
            format!("{} {}", fmt3_sig(m.volume * k * k * k), units.volume)
        })),
    );
    let area = match mass {
        MassState::Open { area, .. } => format!("≈ {} {}", fmt3_sig(area * k * k), units.area),
        _ => text(&|m| format!("{} {}", fmt3_sig(m.area * k * k), units.area)),
    };
    row(ui, &tr!("props-surface"), theme::value(area));
    row(
        ui,
        &tr!("props-centroid"),
        theme::value(text(&|m| triple(m.centroid))),
    );
    match mass {
        MassState::Pending => ui
            .ctx()
            .request_repaint_after(std::time::Duration::from_millis(30)),
        MassState::Open { .. } => {
            ui.weak(tr!("properties-mesh-open"));
        }
        MassState::Failed(reason) => {
            ui.weak(reason.text());
        }
        _ => {}
    }
    // Der Hinweis hängt nur am Material, nicht an der Rechnung: er steht von Anfang an da, so
    // springt das Feld nicht, wenn die Rechnung fertig wird.
    if material.is_none() {
        ui.weak(tr!("properties-no-material"));
    }
}

/// Felder eines Plug-in-Körpers (`creator`, die Kennung des Features, das ihn angelegt hat):
/// das Plug-in, die Farbe (Farbwahl und „Vorgabe“), der Ordner und die Bemerkung. Liefert die
/// Änderung des Nutzers; die Aufrufer wenden sie nach dem Zeichnen an
/// ([`crate::plugin_look::apply_look`], ein Rückgängig-Schritt). Texte gelten beim Verlassen des
/// Felds (Enter oder Klick daneben), Esc verwirft sie; die Farbe gilt sofort, ein Zug in der
/// Farbwahl bleibt ein Schritt. Für andere Körper und Features: keine Felder.
fn plugin_look_fields(
    ui: &mut egui::Ui,
    state: &AppState,
    creator: FeatureId,
) -> Option<crate::plugin_look::LookEdit> {
    use crate::plugin_look::{LookEdit, color_u32, color32, owner_name};
    let b = state.document.plugin_body(creator)?;
    let mut edit = None;
    row(
        ui,
        &tr!("props-plugin-owner"),
        theme::value(owner_name(state, b)),
    );
    // Farbe: ohne eigene Farbe zeigt die Wahl die Vorgabe der Ansicht.
    let default = color32(crate::plugin_look::rgba_u32(state.palette().face_base));
    ui.horizontal(|ui| {
        ui.label(tr!("props-plugin-color"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let reset = ui.add_enabled(
                b.color.is_some(),
                egui::Button::new(tr!("props-plugin-color-default")),
            );
            if reset.clicked() {
                edit = Some(LookEdit::Color(None));
            }
            let mut c = b.color.map_or(default, color32);
            let picked = egui::color_picker::color_edit_button_srgba(
                ui,
                &mut c,
                egui::color_picker::Alpha::Opaque,
            );
            if picked.changed() {
                edit = Some(LookEdit::Color(Some(color_u32(c))));
            }
        });
    });
    let text = |ui: &mut egui::Ui, key: &'static str, label: String, current: &str, max: usize| {
        ui.label(label);
        let id = egui::Id::unique((key, creator));
        let mut draft = ui
            .data(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| current.to_string());
        let response =
            theme::text_field(ui, egui::TextEdit::singleline(&mut draft).char_limit(max));
        if response.changed() {
            ui.data_mut(|d| d.insert_temp(id, draft.clone()));
        }
        if response.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(id));
            let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
            return (!cancelled && draft != current).then_some(draft);
        }
        None
    };
    if let Some(f) = text(
        ui,
        "plugin-look-folder",
        tr!("props-plugin-folder"),
        b.folder.as_deref().unwrap_or_default(),
        planora_feature::MAX_FOLDER_CHARS,
    ) {
        edit = Some(LookEdit::Folder(f));
    }
    // Ein Netz kommt nicht in die Stückliste: dort hat die Bemerkung keinen Platz.
    if !matches!(b.recipe, planora_feature::PluginRecipe::Mesh { .. })
        && let Some(n) = text(
            ui,
            "plugin-look-note",
            tr!("props-plugin-note"),
            b.note.as_deref().unwrap_or_default(),
            planora_feature::MAX_NOTE_CHARS,
        )
    {
        edit = Some(LookEdit::Note(n));
    }
    if b.user_set.color || b.user_set.folder || b.user_set.note {
        ui.weak(tr!("props-plugin-user-set"));
    }
    edit
}

/// Maße des gewählten Körpers sowie Angaben zur gewählten Fläche oder Kante. Gelöscht wird
/// über das Feature im Feature-Baum.
fn body(ui: &mut egui::Ui, state: &mut AppState, index: usize) {
    if state.is_mesh(index) {
        mesh_body(ui, state, index);
        return;
    }
    let look;
    let mut moved: Option<DVec3> = None;
    let dragging;
    let renamed;
    let (mass, material) = body_mass(state, index);
    {
        let body = &state.bodies[index];
        ui.label(tr!("props-name"));
        // Der Name gehört dem erzeugenden Feature, bei einer Kopie ihr selbst.
        renamed = name_field(ui, state.naming_feature(index), &body.name);
        ui.add_space(6.0);
        // STEP-Körper (auch verschoben): Art, Angaben zur Form und bei grober Datei die Warnung.
        if let Some(shape) = body_step_shape(state, index) {
            row(ui, &tr!("props-kind"), theme::value(step_label()));
            // Der Körper kann seit dem Import gerundet oder verrechnet sein: Die Zahl der Form
            // aus der Datei heißt hier ausdrücklich so, „Flächen / Kanten“ unten zählt den
            // Körper, wie er jetzt ist.
            for (k, v) in step_rows(state, shape, tr!("props-faces-in-file")) {
                row(ui, &k, theme::value(v));
            }
            step_warning(ui, shape);
        }
        // Position und Abmessungen aus der genauen Geometrie (N1); nur genähert (Freiform):
        // „≈ “ vor den Abmessungen, die Positionsfelder bleiben ohne Zeichen.
        let extent = state.body_extent(index).unwrap_or(ExactBounds {
            min: body.bounds.0,
            max: body.bounds.1,
            exact: false,
        });
        let min = extent.min;
        let size = extent.max - min;
        mass_rows(ui, &mass, material.as_ref());
        let dimensions = if extent.exact {
            times(size)
        } else {
            tr!("props-dimensions-approx", size = times(size))
        };
        row(ui, &tr!("props-dimensions"), theme::value(dimensions));
        let (faces, edges) = state.kernel.counts(&body.solid);
        row(
            ui,
            &tr!("props-faces-edges"),
            theme::value(format!("{faces} / {edges}")),
        );
        // Ein Plug-in-Körper: Plug-in, Farbe, Ordner und Bemerkung.
        let creator = state.document.body_creator(body.source);
        look = plugin_look_fields(ui, state, creator).map(|e| (creator, e));
        ui.add_space(theme::SPACE_1);
        // Lage der unteren Ecke der Hülle; Änderungen verschieben den Körper.
        // Die Felder zeigen die Anzeigeeinheit (Schritt beim Ziehen 0,5 mm bzw. 0,02 in).
        let unit = current_unit();
        let shown = DVec3::new(
            unit.to_display(without_residue(min.x)),
            unit.to_display(without_residue(min.y)),
            unit.to_display(without_residue(min.z)),
        );
        let mut position = shown;
        let speed = match unit {
            DisplayUnit::Millimeter => 0.5,
            DisplayUnit::Zentimeter => 0.05,
            DisplayUnit::Meter => 0.0005,
            DisplayUnit::Zoll => 0.02,
        };
        dragging = xyz_fields(
            ui,
            "body-position",
            &position_label(),
            [&mut position.x, &mut position.y, &mut position.z],
            speed,
        );
        if position != shown {
            // Nur geänderte Achsen werden umgerechnet (die anderen bleiben bitgleich).
            let back = |p: f64, s: f64, m: f64| if p == s { m } else { unit.from_display(p) };
            let to = DVec3::new(
                back(position.x, shown.x, min.x),
                back(position.y, shown.y, min.y),
                back(position.z, shown.z, min.z),
            );
            moved = Some(to - min);
        }
    }

    ui.separator();
    // Mehrere Flächen oder Kanten des Körpers gewählt (etwa nach „Auswahl invertieren“): die
    // Anzahl statt der Art der zuletzt gewählten.
    let count = |face: bool| {
        state
            .selection
            .items()
            .iter()
            .filter(|p| match p {
                Pick::Face(f) => face && f.body == index,
                Pick::Edge(e) => !face && e.body == index,
                _ => false,
            })
            .count()
    };
    match state.primary_pick() {
        Some(Pick::Face(f)) if f.body == index && count(true) > 1 => {
            ui.label(theme::value(tr!("props-selected-faces", n = count(true))));
        }
        Some(Pick::Edge(e)) if e.body == index && count(false) > 1 => {
            ui.label(theme::value(tr!("props-selected-edges", n = count(false))));
        }
        Some(Pick::Face(f)) if f.body == index => {
            match state.kernel.face_kind(&state.bodies[index].solid, f.face) {
                Some(kind) => {
                    ui.label(theme::value(tr!(
                        "props-selected-face",
                        kind = kind.label()
                    )));
                }
                None => {
                    ui.weak(tr!("props-click-face-or-edge"));
                }
            }
        }
        Some(Pick::Edge(e)) if e.body == index => {
            let body = &state.bodies[index];
            match state.kernel.edge_kind(&body.solid, e.edge) {
                Some(kind) => {
                    let length: f64 = body.mesh.line(e.edge).map_or(0.0, |line| {
                        line.points.windows(2).map(|w| w[0].distance(w[1])).sum()
                    });
                    ui.label(theme::value(tr!(
                        "props-selected-edge",
                        kind = kind.label(),
                        length = planora_i18n::fmt_len_num(length),
                        unit = planora_i18n::unit_symbol()
                    )));
                }
                None => {
                    ui.weak(tr!("props-click-face-or-edge"));
                }
            }
        }
        _ => {
            ui.weak(tr!("props-click-face-or-edge"));
        }
    }

    // Erst nach dem Zeichnen anwenden, wenn der Körper nicht mehr geliehen ist. Fehler legt
    // `AppState` in `message` ab.
    if let Some(name) = renamed {
        let _ = state.rename_body(index, &name);
    }
    if let Some((creator, edit)) = look {
        let _ = crate::plugin_look::apply_look(state, creator, edit);
    }
    // Während des Ziehens erweitert jedes Bild das Verschieben desselben Zugs.
    match (moved, dragging) {
        (Some(delta), true) => {
            let _ = state.move_body_dragging(index, delta);
        }
        (Some(delta), false) => {
            let _ = state.move_body(index, delta);
        }
        (None, true) => {}
        (None, false) => state.end_drag(),
    }
}

/// Eigenschaften eines Netz-Körpers (Spec §6): Name, Maße, Lage, Drehung in Grad, Maßstab und
/// Prüfbericht. Änderungen wirken direkt auf den Netz-Körper (kein neues Feature).
fn mesh_body(ui: &mut egui::Ui, state: &mut AppState, index: usize) {
    let Some(t) = state.mesh_transform(index) else {
        return;
    };
    let shown_degrees = euler_degrees(t.rotation);
    let mut degrees = shown_degrees;
    let Some(fid) = state.bodies.get(index).map(|b| b.source.feature) else {
        return;
    };
    let renamed;
    let look;
    let mut commit: Option<(FieldKey, String, ParamUnit)>;
    let (mass, material) = body_mass(state, index);
    {
        let body = &state.bodies[index];
        ui.label(tr!("props-name"));
        renamed = name_field(ui, state.naming_feature(index), &body.name);
        ui.add_space(6.0);
        let size = body.bounds.1 - body.bounds.0;
        row(ui, &tr!("props-kind"), theme::value(tr!("props-mesh-body")));
        mass_rows(ui, &mass, material.as_ref());
        row(ui, &tr!("props-dimensions"), theme::value(times(size)));
        if let Some(r) = body.mesh_report {
            row(
                ui,
                &tr!("props-triangles-label"),
                theme::value(r.triangles.to_string()),
            );
            row(
                ui,
                &tr!("props-mesh-vertices"),
                theme::value(r.vertices.to_string()),
            );
            row(
                ui,
                &closed_at_import_label(),
                theme::value(if r.closed {
                    tr!("props-yes")
                } else {
                    tr!("props-no")
                }),
            );
            // Netzprüfung „ausgerichtet“: keine Kante, deren zwei Dreiecke in dieselbe Richtung
            // laufen.
            row(
                ui,
                &tr!("props-mesh-oriented"),
                theme::value(if r.flipped_edges == 0 {
                    tr!("props-yes")
                } else {
                    tr!("props-no")
                }),
            );
        }
        // Ein Netz eines Plug-ins: Plug-in, Farbe, Ordner und Bemerkung.
        let creator = state.document.body_creator(body.source);
        look = plugin_look_fields(ui, state, creator).map(|e| (creator, e));
        ui.add_space(theme::SPACE_1);
        // Position und Maßstab sind Formelfelder (P10, Tippen statt Ziehen), die Drehung bleibt
        // ein Ziehfeld.
        let fields = mesh_fields(state, index);
        commit = mesh_formula_rows(ui, state, ("mesh-position", fid), &fields[..3]);
        xyz_fields(
            ui,
            "mesh-rotation",
            &rotation_label(),
            [&mut degrees.x, &mut degrees.y, &mut degrees.z],
            1.0,
        );
        // Ohne Maßstabsfeld (Plug-in-Netzkörper) entfällt die Zeile.
        if fields.len() > 3 {
            commit = commit.or(mesh_formula_rows(
                ui,
                state,
                ("mesh-scale", fid),
                &fields[3..],
            ));
        }
        if let Some(r) = body.mesh_report
            && !r.closed
        {
            ui.colored_label(warning_color(ui.visuals().dark_mode), import_warning(&r));
        }
        ui.add_space(4.0);
        ui.weak(mesh_body_hint());
    }
    if let (Some(name), Some(id)) = (renamed, state.naming_feature(index)) {
        let _ = state.rename_feature(id, &name);
    }
    if let Some((creator, edit)) = look {
        let _ = crate::plugin_look::apply_look(state, creator, edit);
    }
    // Die Drehung wird nur neu gebildet, wenn ein Winkel geändert wurde (sonst bliebe sie durch
    // das Hin- und Zurückrechnen nicht bitgleich).
    if degrees != shown_degrees {
        let new = MeshTransform {
            rotation: rotation_from_degrees(degrees),
            ..t
        };
        let _ = state.set_mesh_transform(index, new);
    }
    // Ein Formelfeld wirkt bei Enter oder beim Verlassen (P9): eine Zahl setzt den Wert (die
    // Formel dieses Feldes entfällt), sonst wird der Text die Formel des Feldes. Abgelehnt:
    // Text und Meldung bleiben im Feld.
    if let Some((key, text, unit)) = commit {
        let id = mesh_draft_id(fid, key);
        let scope = state.document.param_scope();
        let stored = stored_input(&text, unit, &scope);
        match stored.and_then(|t| state.set_mesh_formula(index, key, &t)) {
            Ok(()) => ui.data_mut(|d| d.remove::<MeshDraft>(id)),
            Err(e) => {
                let draft = MeshDraft {
                    stand: stand(state),
                    unit: current_unit(),
                    text,
                    error: Some(e),
                };
                ui.data_mut(|d| d.insert_temp(id, draft));
            }
        }
    }
}

/// Entwurf eines Formelfelds des Netz-Körpers im egui-Speicher: der getippte Text, solange er
/// nicht übernommen ist, und die Meldung einer abgelehnten Übernahme. Ändert sich das Dokument
/// (Parameter, Rückgängig, andere Änderung), gilt der Entwurf nicht mehr: Das Feld zeigt wieder
/// Formel bzw. Wert aus dem Dokument (wie die Zeilen des Fensters „Parameter“).
#[derive(Clone, Debug)]
struct MeshDraft {
    stand: (u64, u64),
    /// Anzeigeeinheit des Entwurfs; nach dem Umstellen gilt er nicht mehr.
    unit: DisplayUnit,
    text: String,
    error: Option<String>,
}

/// Stand des Dokuments, zu dem ein Entwurf gehört.
fn stand(state: &AppState) -> (u64, u64) {
    (state.instance, state.document.edit_count())
}

fn mesh_draft_id(fid: FeatureId, key: FieldKey) -> egui::Id {
    egui::Id::unique(("mesh-formula", fid, key))
}

/// Ein Formelfeld des Netz-Körpers: Feld, Bezeichnung, Einheit und gespeicherter Text (Formel,
/// sonst der Wert) so, wie das Feld ihn zeigt (in der Anzeigeeinheit).
struct MeshField {
    key: FieldKey,
    label: String,
    unit: ParamUnit,
    saved: String,
}

/// Die vier Formelfelder des Netz-Körpers `index` (Position x/y/z, Maßstab).
fn mesh_fields(state: &AppState, index: usize) -> Vec<MeshField> {
    let f = state
        .bodies
        .get(index)
        .and_then(|b| state.document.feature(b.source.feature));
    [
        (FieldKey::X, tr!("props-position-x")),
        (FieldKey::Y, tr!("props-position-y")),
        (FieldKey::Z, tr!("props-position-z")),
        (FieldKey::Massstab, tr!("props-scale")),
    ]
    .into_iter()
    // Ein Plug-in-Netzkörper hat keinen Maßstab (Ruling 20): nur die Felder seiner Art.
    .filter(|(key, _)| f.is_none_or(|f| planora_feature::field_keys(&f.kind).contains(key)))
    .map(|(key, label)| {
        let unit = f.map_or(ParamUnit::Length, |f| field_unit(&f.kind, key));
        let scope = state.document.param_scope();
        let saved = f
            .and_then(|f| {
                f.formulas()
                    .get(&key)
                    .map(|t| formula_text(t, unit, &scope))
                    .or_else(|| field_value(&f.kind, key).map(|v| mesh_value_text(v, unit)))
            })
            .unwrap_or_default();
        MeshField {
            key,
            label,
            unit,
            saved,
        }
    })
    .collect()
}

/// Zahl für ein Formelfeld, das aus einem Zahlenwert vorbelegt wird: verlustfrei, solange sie
/// kurz ist, sonst auf vier Stellen gerundet (Nullen am Ende weg), mit dem Dezimaltrenner der
/// Sprache (wie die Vorgaben der Skizzenfelder; gelesen werden Komma und Punkt). Eine
/// gespeicherte Formel zeigt das Feld dagegen, wie sie getippt wurde. Winzige negative Werte
/// ergeben „0“, nie „-0“. Bleibt der Text unverändert, wird nichts übernommen.
fn field_text(v: f64) -> String {
    let exact = localize_decimal(&number_text(v).replace(',', "."));
    if exact.chars().count() <= 12 {
        return exact;
    }
    // `fmt_num` schreibt kein „-0,0000“. Die Nullen am Ende fallen weg, mit dem Trenner.
    let rounded = fmt_num(v, 4);
    let sep = planora_i18n::current().decimal();
    let rounded = rounded.trim_end_matches('0').trim_end_matches(sep);
    if rounded.is_empty() || rounded == "-" {
        "0".into()
    } else {
        rounded.to_string()
    }
}

/// Text eines Wertes im Formelfeld des Netz-Körpers: in mm wie [`field_text`], eine Länge in
/// einer anderen Anzeigeeinheit umgerechnet ([`value_field_text`]).
fn mesh_value_text(v: f64, unit: ParamUnit) -> String {
    match (unit, current_unit()) {
        (ParamUnit::Length, u) if u != DisplayUnit::Millimeter => value_field_text(v, unit),
        _ => field_text(v),
    }
}

/// Zeilen „Bezeichnung – Formelfeld“; liefert eine Übernahme (Enter oder Verlassen nach einer
/// Änderung) mit dem Text, wenn er gültig ist und vom gespeicherten Text abweicht.
fn mesh_formula_rows(
    ui: &mut egui::Ui,
    state: &AppState,
    grid: (&'static str, FeatureId),
    fields: &[MeshField],
) -> Option<(FieldKey, String, ParamUnit)> {
    let scope = state.document.param_scope();
    let now = stand(state);
    let fid = grid.1;
    let mut commit = None;
    egui::Grid::new(grid).num_columns(2).show(ui, |ui| {
        for f in fields {
            let id = mesh_draft_id(fid, f.key);
            let draft = ui
                .data(|d| d.get_temp::<MeshDraft>(id))
                .filter(|d| d.stand == now && d.unit == current_unit());
            let mut text = draft
                .as_ref()
                .map_or_else(|| f.saved.clone(), |d| d.text.clone());
            let mut error = draft.and_then(|d| d.error);
            ui.label(&f.label);
            let out = ui
                .vertical(|ui| {
                    let out = FormulaField::new(("mesh-field", fid, f.key), &mut text, f.unit)
                        .width(80.0)
                        .label(&f.label)
                        .saved(&f.saved)
                        .show(ui, &scope);
                    if let Some(e) = &error
                        && out.error.is_none()
                    {
                        ui.colored_label(theme::palette(ui.visuals().dark_mode).error, e);
                    }
                    out
                })
                .inner;
            if out.response.changed() {
                error = None;
            }
            if out.committed && out.error.is_none() && text.trim() != f.saved {
                commit = Some((f.key, text.clone(), f.unit));
            }
            if text == f.saved && error.is_none() {
                ui.data_mut(|d| d.remove::<MeshDraft>(id));
            } else {
                let draft = MeshDraft {
                    stand: now,
                    unit: current_unit(),
                    text,
                    error,
                };
                ui.data_mut(|d| d.insert_temp(id, draft));
            }
            ui.end_row();
        }
    });
    commit
}

/// Die STEP-Form, von der der Körper `index` stammt (auch verschoben oder kopiert); `None` bei
/// anderen Körpern.
#[doc(hidden)]
pub fn body_step_shape(
    state: &AppState,
    index: usize,
) -> Option<&std::sync::Arc<planora_feature::StepShape>> {
    let body = state.bodies.get(index)?;
    if body.kind != BodyKind::Step {
        return None;
    }
    let origin = state.document.shape_origin(body.source);
    state.document.step_body(origin.feature)
}

#[cfg(test)]
mod tests {
    use super::{closed_at_import_label, import_warning, mesh_body_hint, without_residue};
    use planora_exchange::MeshReport;

    #[test]
    fn a_position_never_reads_minus_zero() {
        for mm in [-0.0, -1e-15, -9e-7, 9e-7] {
            assert!(without_residue(mm).is_sign_positive() && without_residue(mm) == 0.0);
        }
        assert_eq!(without_residue(-4.925), -4.925);
        assert_eq!(without_residue(-1e-5), -1e-5);
    }

    #[test]
    fn the_report_is_labelled_as_taken_when_the_file_was_read() {
        let open = MeshReport {
            open_edges: 3,
            ..MeshReport::default()
        };
        let text = import_warning(&open);
        assert!(text.starts_with("Beim Einlesen: "), "{text}");
        assert!(text.contains("3 offene Kanten"), "{text}");
        assert!(closed_at_import_label().contains("beim Einlesen"));
    }

    #[test]
    fn the_mesh_body_hint_has_no_runs_of_spaces() {
        let hint = mesh_body_hint();
        assert!(!hint.contains("  "), "{hint:?}");
        assert!(hint.contains("exportieren, aber nicht"));
    }
}
