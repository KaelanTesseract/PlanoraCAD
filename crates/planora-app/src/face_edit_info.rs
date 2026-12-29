//! Eigenschaftszeilen der Schritte „Fläche versetzen“, „Fläche ersetzen“ (TP 13 Etappe 2) und
//! „Gewinde“ (TP 11).

use crate::plane_dialog::{SlotValue, describe};
use crate::state::AppState;
use crate::taper_dialog::{extent_name, parting_name, side_name};
use planora_feature::planes::PlaneBase;
use planora_feature::{
    FacePick, FeatureKind, FieldKey, OffsetFacesSpec, ParamUnit, ReplaceFacesSpec, ReplaceWith,
    TaperSpec, TaperType, ThreadFeature, field_keys, field_label,
};
use planora_i18n::{fmt_len, tr};

type Rows = Vec<(String, String)>;

/// Körper und Zahl der Flächen; mehr zeigt „Flächen verschieben“ nicht, wie bei Körpern.
pub fn pick_rows(state: &AppState, picks: &[FacePick]) -> Rows {
    let bodies: Vec<String> = picks.iter().map(|p| state.body_ref_name(p.body)).collect();
    let faces: usize = picks.iter().map(|p| p.faces.len()).sum();
    vec![
        (tr!("props-body"), bodies.join(", ")),
        (tr!("props-faces"), faces.to_string()),
    ]
}

pub fn offset_rows(state: &AppState, spec: &OffsetFacesSpec) -> Rows {
    let mut rows = pick_rows(state, &spec.picks);
    rows.push((tr!("blend-field-distance"), fmt_len(spec.distance)));
    rows
}

/// Die Zeile „Modelliert“ von „Gewinde“ und „Bohrung“.
pub(crate) fn modeled_line(modeled: bool) -> (String, String) {
    let state = if modeled {
        tr!("props-on")
    } else {
        tr!("props-off")
    };
    (tr!("hole-modeled"), state)
}

pub fn thread_rows(state: &AppState, spec: &ThreadFeature) -> Rows {
    let mut rows = pick_rows(state, &spec.picks);
    let t = &spec.thread;
    let name = format!("{} {}", t.designation, t.class);
    rows.push((tr!("feature-label-thread"), name.trim_end().to_string()));
    rows.push(modeled_line(spec.modeled));
    if !t.right_handed {
        rows.push((tr!("extrude-direction"), tr!("hole-hand-left")));
    }
    if let Some(p) = &spec.part {
        rows.push((tr!("hole-field-thread-length"), fmt_len(p.length)));
        rows.push((tr!("hole-field-thread-offset"), fmt_len(p.offset)));
    }
    rows
}

pub fn replace_rows(state: &AppState, spec: &ReplaceFacesSpec) -> Rows {
    let chain = if spec.tangent_chain {
        tr!("props-on")
    } else {
        tr!("props-off")
    };
    let base = match &spec.target {
        ReplaceWith::Plane(b) => b.clone(),
        ReplaceWith::Face(f) => PlaneBase::Face(f.clone()),
    };
    let mut rows = pick_rows(state, &spec.picks);
    rows.push((tr!("props-tangent-chain"), chain));
    rows.push((tr!("edit-target"), describe(state, &SlotValue::Base(base))));
    rows
}

pub fn taper_rows(state: &AppState, spec: &TaperSpec) -> Rows {
    let mut rows = pick_rows(state, &spec.picks);
    let pull = describe(state, &SlotValue::Base(spec.pull.clone()));
    rows.push((tr!("taper-field-pull"), pull));
    let tools = || {
        let names = spec.kind.tools().iter();
        let names: Vec<_> = names.map(|t| parting_name(state, t)).collect();
        (tr!("taper-field-tool"), names.join(", "))
    };
    match &spec.kind {
        TaperType::Plane { absolute, sides } => {
            rows.push((tr!("taper-field-type"), tr!("taper-type-plane")));
            let mode = if *absolute {
                tr!("taper-mode-absolute")
            } else {
                tr!("taper-mode-relative")
            };
            rows.push((tr!("taper-field-mode"), mode));
            rows.push((tr!("taper-field-sides"), extent_name(*sides)));
        }
        TaperType::Fixed { sides, .. } => {
            rows.push((tr!("taper-field-type"), tr!("taper-parting-fixed")));
            rows.push(tools());
            rows.push((tr!("taper-field-sides"), extent_name(*sides)));
        }
        TaperType::Moving { side, .. } => {
            rows.push((tr!("taper-field-type"), tr!("taper-parting-moving")));
            rows.push(tools());
            rows.push((tr!("taper-field-side"), side_name(*side)));
        }
    }
    let kind = FeatureKind::Taper(spec.clone());
    for (key, v) in [
        (FieldKey::Winkel, spec.angle),
        (FieldKey::Winkel2, spec.angle2),
    ] {
        if field_keys(&kind).contains(&key) {
            let text = crate::formula_field::value_field_text(v, ParamUnit::Angle);
            rows.push((field_label(&kind, key), format!("{text}°")));
        }
    }
    rows
}
