//! Eigenschaften von „Kombinieren“, „Körper teilen“, „Fläche teilen“ und „Silhouette geteilt“
//! (TP 13 Etappe 3) für das Eigenschaftenfeld.

use crate::plane_dialog::{SlotValue, describe};
use crate::pull_dialog::describe_direction;
use crate::state::AppState;
use planora_feature::{
    BodyRef, CombineSpec, FaceSplitKind, SilhouetteSpec, SplitBodySpec, SplitFaceSpec, SplitTool,
};
use planora_i18n::tr;
use planora_kernel::BoolOp;
use planora_kernel::face_ops::SilhouetteKind;

type Rows = Vec<(String, String)>;

fn names(state: &AppState, bodies: &[BodyRef]) -> String {
    let names: Vec<_> = bodies.iter().map(|b| state.body_ref_name(*b)).collect();
    names.join(", ")
}

fn on_off(on: bool) -> String {
    if on {
        tr!("props-on")
    } else {
        tr!("props-off")
    }
}

/// Bezeichnung eines Teilungswerkzeugs.
pub fn tool_name(state: &AppState, tool: &SplitTool) -> String {
    match tool {
        SplitTool::Plane(b) => describe(state, &SlotValue::Base(b.clone())),
        SplitTool::Face(f) => describe(state, &SlotValue::Face(f.clone())),
        SplitTool::Curve { sketch, .. } => {
            let feature = state.document.feature(*sketch);
            let name = feature.map_or_else(String::new, |f| f.name.clone());
            tr!("axis-value-sketch-curve", name = name)
        }
        SplitTool::Body(b) => state.body_ref_name(*b),
    }
}

fn tools_row(state: &AppState, tools: &[SplitTool]) -> (String, String) {
    let names: Vec<_> = tools.iter().map(|t| tool_name(state, t)).collect();
    (tr!("split-field-tools"), names.join(", "))
}

pub fn combine_rows(state: &AppState, s: &CombineSpec) -> Rows {
    vec![
        (tr!("edit-target"), state.body_ref_name(s.target)),
        (tr!("combine-field-tools"), names(state, &s.tools)),
        (
            tr!("props-operation"),
            match s.op {
                BoolOp::Union => tr!("chip-union"),
                BoolOp::Difference => tr!("chip-subtract"),
                BoolOp::Intersection => tr!("chip-intersect"),
            },
        ),
        (tr!("combine-keep-tools"), on_off(s.keep_tools)),
    ]
}

pub fn split_body_rows(state: &AppState, s: &SplitBodySpec) -> Rows {
    vec![
        (tr!("split-field-bodies"), names(state, &s.bodies)),
        tools_row(state, &s.tools),
        (tr!("split-extend-tools"), on_off(s.extend)),
    ]
}

/// Bezeichnung des Teilungstyps.
pub fn face_split_name(kind: &FaceSplitKind) -> String {
    match kind {
        FaceSplitKind::Surface { .. } => tr!("split-type-surface"),
        FaceSplitKind::Vector(_) => tr!("split-type-vector"),
        FaceSplitKind::Closest => tr!("split-type-closest"),
    }
}

pub fn split_face_rows(state: &AppState, s: &SplitFaceSpec) -> Rows {
    let count: usize = s.faces.iter().map(|p| p.faces.len()).sum();
    let mut rows = vec![
        (tr!("split-field-faces"), count.to_string()),
        tools_row(state, &s.tools),
        (tr!("split-field-type"), face_split_name(&s.kind)),
    ];
    match &s.kind {
        FaceSplitKind::Surface { extend } => rows.push((tr!("split-extend-tool"), on_off(*extend))),
        FaceSplitKind::Vector(d) => {
            rows.push((tr!("split-field-direction"), describe_direction(state, d)));
        }
        FaceSplitKind::Closest => {}
    }
    rows
}

/// Bezeichnung des Vorgangs von „Silhouette geteilt“.
pub fn silhouette_name(kind: SilhouetteKind) -> String {
    match kind {
        SilhouetteKind::Faces => tr!("silhouette-op-faces"),
        SilhouetteKind::Shell => tr!("silhouette-op-shell"),
        SilhouetteKind::Solid => tr!("silhouette-op-solid"),
    }
}

pub fn silhouette_rows(state: &AppState, s: &SilhouetteSpec) -> Rows {
    vec![
        (
            tr!("silhouette-field-view"),
            describe_direction(state, &s.view),
        ),
        (tr!("props-body"), state.body_ref_name(s.body)),
        (tr!("props-operation"), silhouette_name(s.kind)),
    ]
}
