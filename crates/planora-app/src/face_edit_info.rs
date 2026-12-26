//! Eigenschaftszeilen der Schritte „Fläche versetzen“, „Fläche ersetzen“ (TP 13 Etappe 2) und
//! „Gewinde“ (TP 11).

use crate::plane_dialog::{SlotValue, describe};
use crate::state::AppState;
use planora_feature::planes::PlaneBase;
use planora_feature::{FacePick, OffsetFacesSpec, ReplaceFacesSpec, ReplaceWith, ThreadFeature};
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

pub fn thread_rows(state: &AppState, spec: &ThreadFeature) -> Rows {
    let mut rows = pick_rows(state, &spec.picks);
    let t = &spec.thread;
    let name = format!("{} {}", t.designation, t.class);
    rows.push((tr!("feature-label-thread"), name.trim_end().to_string()));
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
