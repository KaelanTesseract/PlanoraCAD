//! Krümmungskarte und Minimalradius in der Modellansicht (TP 10f, Task 7): Vorschau der offenen
//! Fenster, Bezugslänge der Gauß-Krümmung und das Aussehen je Analyse. Welche Analyse welchen
//! Körper zeichnet, entscheidet die gemeinsame Zuordnung in [`crate::zebra`].

use crate::state::AppState;
use planora_drawing::BodyKey;
use planora_feature::{
    AccessibilityDef, CurvatureDef, CurvatureKind, CurvatureStyle, DraftDef, MinRadiusDef,
};
use planora_math::DVec3;
use planora_render::analysis::{AccessLook, CurvatureLook, CurvatureMode, DraftLook, gauss_factor};
use std::collections::HashSet;

/// Vorschau des offenen Fensters „Krümmungskarte“: neue Analyse (`editing == None`) oder die
/// bearbeitete Analyse `editing` mit den Eingaben des Fensters.
#[derive(Clone, Debug, PartialEq)]
pub struct CurvaturePreview {
    pub editing: Option<u32>,
    pub def: CurvatureDef,
}

/// Vorschau des offenen Fensters „Minimalradius“ (wie [`CurvaturePreview`]).
#[derive(Clone, Debug, PartialEq)]
pub struct MinRadiusPreview {
    pub editing: Option<u32>,
    pub def: MinRadiusDef,
}

/// Vorschau des offenen Fensters „Entformschräge“ (wie [`CurvaturePreview`]).
#[derive(Clone, Debug, PartialEq)]
pub struct DraftPreview {
    pub editing: Option<u32>,
    pub def: DraftDef,
}

/// Vorschau des offenen Fensters „Zugänglichkeit“ (wie [`CurvaturePreview`]).
#[derive(Clone, Debug, PartialEq)]
pub struct AccessPreview {
    pub editing: Option<u32>,
    pub def: AccessibilityDef,
}

/// Bezugslänge `L` der Gauß-Krümmung in mm: Raumdiagonale der gemeinsamen Hülle
/// ([`crate::state::Body::bounds`]) der vorhandenen Körper unter `bodies`. Gelöschte oder
/// zurückgerollte Körper zählen nicht; ohne Körper (oder nur leere Hüllen) 0.
pub fn reference_length(state: &AppState, bodies: &[BodyKey]) -> f64 {
    let wanted: HashSet<BodyKey> = bodies.iter().copied().collect();
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut any = false;
    for b in &state.bodies {
        let (bmin, bmax) = b.bounds;
        // Leeres Netz: Hülle (MAX, MIN) zählt nicht.
        if !wanted.contains(&state.document.body_key(b.source))
            || !(bmin.is_finite() && bmax.is_finite())
            || bmin.cmpgt(bmax).any()
        {
            continue;
        }
        lo = lo.min(bmin);
        hi = hi.max(bmax);
        any = true;
    }
    if any { (hi - lo).length() } else { 0.0 }
}

/// Aussehen der Krümmungskarte `def` für ein Bild; die Gauß-Skala bezieht sich auf die
/// [`reference_length`] ihrer Körper am aktuellen Stand.
pub fn curvature_look(state: &AppState, def: &CurvatureDef) -> CurvatureLook {
    let mode = match def.kind {
        CurvatureKind::Gauss => CurvatureMode::Gauss {
            bands: def.style == CurvatureStyle::Bands,
            factor: gauss_factor(reference_length(state, &def.bodies), def.scale),
        },
        CurvatureKind::PrincipalMin => CurvatureMode::PrincipalMin {
            limit: def.upper_limit as f32,
        },
        CurvatureKind::PrincipalMax => CurvatureMode::PrincipalMax {
            limit: def.lower_limit as f32,
        },
    };
    CurvatureLook {
        mode,
        opacity: def.opacity_pct as f32 / 100.0,
        high_quality: def.high_quality,
    }
}

/// Aussehen der Minimalradius-Analyse `def` (ohne hohe Qualität).
pub fn min_radius_look(def: &MinRadiusDef) -> CurvatureLook {
    CurvatureLook {
        mode: CurvatureMode::MinRadius {
            min_radius: def.min_radius_mm as f32,
            tool_radius: def.tool_radius_mm as f32,
        },
        opacity: def.opacity_pct as f32 / 100.0,
        high_quality: false,
    }
}

/// Richtung der Entformschräge `def` am aktuellen Stand (Umkehr angewandt); `None`, wenn der
/// Bezug sich nicht mehr auflösen lässt (Fläche gelöscht, zurückgerollt oder nicht mehr eben).
pub fn draft_direction(state: &AppState, def: &DraftDef) -> Option<DVec3> {
    let d = crate::direction_cache::resolved_direction(state, &def.direction.reference)?;
    Some(if def.direction.flip { -d } else { d })
}

/// Aussehen der Entformschräge `def` für ein Bild; `None`, wenn die Richtung nicht aufgelöst
/// werden kann (dann färbt die Analyse nichts).
pub fn draft_look(state: &AppState, def: &DraftDef) -> Option<DraftLook> {
    let direction = draft_direction(state, def)?;
    Some(DraftLook {
        direction: direction.as_vec3(),
        angle_neg: def.angle_neg as f32,
        angle_pos: def.angle_pos as f32,
        tolerance: def
            .tolerance
            .then_some((def.tolerance_neg as f32, def.tolerance_pos as f32)),
        opacity: def.opacity_pct as f32 / 100.0,
        high_quality: def.high_quality,
    })
}

/// Aussehen der Zugänglichkeit `def` mit ihren Ebenen `layers` (`[A, B]`, −1 = keine; je Bild
/// verteilt von [`crate::access_layers`]).
pub fn access_look(def: &AccessibilityDef, layers: [i32; 2]) -> AccessLook {
    AccessLook {
        layers,
        opacity: def.opacity_pct as f32 / 100.0,
    }
}
