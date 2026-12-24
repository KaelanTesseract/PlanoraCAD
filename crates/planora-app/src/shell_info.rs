//! Anzeige des Schritts „Schale“ (TP 13 Etappe 1): Namen der Auswahlwerte und die Zeilen im
//! Eigenschaftenfenster. Das Fenster liest dieselben Namen.

use crate::state::AppState;
use planora_feature::{ShellDirection, ShellKind, ShellSpec};
use planora_i18n::{fmt_len, tr};

pub fn kind_label(kind: ShellKind) -> String {
    match kind {
        ShellKind::Sharp => tr!("shell-kind-sharp"),
        ShellKind::Rounded => tr!("shell-kind-rounded"),
    }
}

pub fn direction_label(direction: ShellDirection) -> String {
    match direction {
        ShellDirection::Inside => tr!("shell-direction-inside"),
        ShellDirection::Outside => tr!("shell-direction-outside"),
        ShellDirection::Both => tr!("shell-direction-both"),
    }
}

/// Zeilen im Eigenschaftenfenster, in der Reihenfolge des Fensters „Schale“. Eine Dicke steht nur
/// da, wenn sie in der gewählten Richtung gilt.
pub fn property_rows(state: &AppState, spec: &ShellSpec) -> Vec<(String, String)> {
    let bodies: Vec<String> = spec
        .bodies()
        .into_iter()
        .map(|b| state.body_ref_name(b))
        .collect();
    let faces: usize = spec.targets.iter().map(|t| t.faces.len()).sum();
    let chain = if spec.tangent_chain {
        tr!("props-on")
    } else {
        tr!("props-off")
    };
    let mut rows = vec![
        (tr!("props-body"), bodies.join(", ")),
        (tr!("props-faces"), faces.to_string()),
        (tr!("props-tangent-chain"), chain),
        (tr!("shell-field-kind"), kind_label(spec.kind)),
    ];
    if spec.uses_inside() {
        rows.push((tr!("shell-field-inside"), fmt_len(spec.inside)));
    }
    if spec.uses_outside() {
        rows.push((tr!("shell-field-outside"), fmt_len(spec.outside)));
    }
    rows.push((
        tr!("shell-field-direction"),
        direction_label(spec.direction),
    ));
    rows
}
