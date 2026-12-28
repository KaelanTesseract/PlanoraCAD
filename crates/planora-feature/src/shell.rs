//! Schritt „Schale“ (TP 13 Etappe 1, Entwurf §6): höhlt einen oder mehrere Körper mit
//! gleichmäßiger Wand aus.
//!
//! Die Plätze der Ergebnisse folgen der Regel der Extrusion mit Operation (`combine.rs`):
//! Ergebnis `i` gehört zum Ziel `i`. Zerfällt ein Körper, behält das größte Stück den Platz; die
//! übrigen stehen hinter allen Plätzen und haben eine feste eigene Kennung.

use crate::combine::piece_key;
use crate::compute::{Computed, VOLUME_REL_TOL, visible_body, volume};
use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId};
use crate::refs::{FaceRef, find_face};
use planora_i18n::tr;
use planora_kernel::face_ops::{Corner, FaceOpError, ShellRequest, ShellWall};
use planora_kernel::{AnalyticKernel, Kernel, Solid};
use planora_math::DVec3;
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

/// Höchste Zahl der Körper und der gewählten Flächen je Körper (feindliche Dateien).
pub const MAX_SHELL_PICKS: usize = 1024;

/// „Wandungstyp“: Form der Wand, wo sich Kanten öffnen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShellKind {
    #[default]
    Sharp,
    Rounded,
}

/// „Richtung“: Seite, auf der die Wand entsteht.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShellDirection {
    #[default]
    Inside,
    Outside,
    Both,
}

/// Ein Körper und seine entfernten Flächen; ohne Flächen wird er hohl ohne Öffnung.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellTarget {
    pub body: BodyRef,
    pub faces: Vec<FaceRef>,
}

/// Angaben einer Schale. Beide Dicken (mm) bleiben gespeichert, auch wenn eine nicht gilt.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellSpec {
    pub targets: Vec<ShellTarget>,
    pub tangent_chain: bool,
    pub kind: ShellKind,
    pub direction: ShellDirection,
    pub inside: f64,
    pub outside: f64,
}

impl ShellSpec {
    /// Gilt die innere Dicke in dieser Richtung?
    pub fn uses_inside(&self) -> bool {
        self.direction != ShellDirection::Outside
    }

    /// Gilt die äußere Dicke in dieser Richtung?
    pub fn uses_outside(&self) -> bool {
        self.direction != ShellDirection::Inside
    }

    /// Die Zahlen des Schritts (für die Bereichsprüfung), auch die gerade nicht gültige.
    pub(crate) fn numbers(&self) -> [f64; 2] {
        [self.inside, self.outside]
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let of = |t: &ShellTarget| {
            let faces = t.faces.iter().map(|f| FeatureId(f.origin));
            std::iter::once(t.body.feature)
                .chain(faces)
                .collect::<Vec<_>>()
        };
        self.targets.iter().flat_map(of).collect()
    }

    pub fn bodies(&self) -> Vec<BodyRef> {
        self.targets.iter().map(|t| t.body).collect()
    }

    /// Prüft die Auswahl und die gültigen Dicken, bevor der Kernel rechnet.
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        let bad = |text: String| Err(FeatureError::InvalidInput(text));
        if self.targets.is_empty() {
            return bad(tr!("feature-shell-no-body"));
        }
        if self.targets.len() > MAX_SHELL_PICKS
            || self.targets.iter().any(|t| t.faces.len() > MAX_SHELL_PICKS)
        {
            return bad(tr!(
                "feature-shell-too-many",
                max = MAX_SHELL_PICKS.to_string()
            ));
        }
        let bodies: HashSet<BodyRef> = self.bodies().into_iter().collect();
        if bodies.len() < self.targets.len() {
            return bad(tr!("feature-shell-body-twice"));
        }
        if (self.uses_inside() && self.inside <= 0.0)
            || (self.uses_outside() && self.outside <= 0.0)
        {
            return bad(tr!("feature-shell-thickness"));
        }
        Ok(())
    }

    fn wall(&self) -> ShellWall {
        match self.direction {
            ShellDirection::Inside => ShellWall::Inside(self.inside),
            ShellDirection::Outside => ShellWall::Outside(self.outside),
            ShellDirection::Both => ShellWall::Both {
                inside: self.inside,
                outside: self.outside,
            },
        }
    }
}

/// Rechnet die Schale `id` aus den sichtbaren Körpern.
pub(crate) fn compute_shell(
    doc: &Document,
    visible: &[BodyRef],
    id: FeatureId,
    spec: &ShellSpec,
    kernel: &AnalyticKernel,
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let mut bodies = Vec::with_capacity(spec.targets.len());
    let (mut extra, mut piece_keys) = (Vec::new(), Vec::new());
    for target in &spec.targets {
        let s = visible_body(doc, visible, target.body)?;
        let pieces = hollow(doc, kernel, spec, target, s, cancel)?;
        let owner = doc.body_key(target.body);
        for (n, mut piece) in pieces.into_iter().enumerate() {
            piece.assign_origin(id.0);
            if n == 0 {
                bodies.push(piece);
            } else {
                piece_keys.push(piece_key(id, owner, n, &piece_keys));
                extra.push(piece);
            }
        }
    }
    bodies.extend(extra);
    Ok(Computed {
        bodies,
        participants: spec.bodies(),
        piece_keys,
        ..Computed::default()
    })
}

/// Höhlt `s` aus wie den Körper von `target`; die Stücke, das größte zuerst. Neue Flächen haben
/// noch keine Herkunft.
pub(crate) fn hollow(
    doc: &Document,
    kernel: &AnalyticKernel,
    spec: &ShellSpec,
    target: &ShellTarget,
    s: &Solid,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FeatureError> {
    let mut removed = Vec::with_capacity(target.faces.len());
    for r in &target.faces {
        let face = find_face(&[s], r, &kernel.tolerance)?.face;
        if !removed.contains(&face) {
            removed.push(face);
        }
    }
    let request = ShellRequest {
        removed,
        tangent_chain: spec.tangent_chain,
        corner: match spec.kind {
            ShellKind::Sharp => Corner::Sharp,
            ShellKind::Rounded => Corner::Round,
        },
        wall: spec.wall(),
    };
    let pieces = kernel
        .shell(s, &request, cancel)
        .map_err(|e| shell_error(doc, target.body, e))?;
    check_shell_volume(doc, spec, s, &pieces)?;
    ordered(doc, pieces)
}

/// Fehler des Kernels; „zu dick“ nennt den Körper, denn eine Schale kann mehrere haben.
fn shell_error(doc: &Document, body: BodyRef, e: FaceOpError) -> FeatureError {
    match e {
        FaceOpError::Cancelled => FeatureError::Cancelled,
        FaceOpError::TooThick => FeatureError::InvalidInput(tr!(
            "feature-shell-too-thick",
            name = doc.body_display_name(body).unwrap_or_default()
        )),
        e => FeatureError::Kernel(e.to_string()),
    }
}

/// Volumenprobe (Entwurf §5.2): Die Wand hat ein Volumen, und nur nach innen ist sie kleiner als
/// der volle Körper.
fn check_shell_volume(
    doc: &Document,
    spec: &ShellSpec,
    before: &Solid,
    pieces: &[Solid],
) -> Result<(), FeatureError> {
    let mut wall = 0.0;
    for p in pieces {
        let v = volume(doc, p)?;
        if v <= 0.0 {
            return Err(FeatureError::Kernel(tr!("kernel-face-op-check-failed")));
        }
        wall += v;
    }
    if !spec.uses_outside() && wall > volume(doc, before)? * (1.0 + VOLUME_REL_TOL) {
        return Err(FeatureError::Kernel(tr!("kernel-face-op-check-failed")));
    }
    Ok(())
}

/// Anteil, um den sich zwei gleich große Stücke durch die Vernetzung unterscheiden dürfen.
const SAME_VOLUME: f64 = 1e-4;

/// Das größte Stück zuerst; gleich große nach ihrem Schwerpunkt (x, dann y, dann z).
pub(crate) fn ordered(doc: &Document, mut pieces: Vec<Solid>) -> Result<Vec<Solid>, FeatureError> {
    if pieces.len() <= 1 {
        return Ok(pieces);
    }
    let options = TessellationOptions {
        chord_tolerance: doc.chord_tolerance,
    };
    let mut left: Vec<(f64, DVec3, Solid)> = Vec::with_capacity(pieces.len());
    for p in pieces.drain(..) {
        let mesh = tessellate(&p, &options).map_err(|e| FeatureError::Kernel(e.to_string()))?;
        let m = mass_properties(&mesh);
        left.push((m.volume, m.centroid, p));
    }
    let near = doc.chord_tolerance.max(1e-6);
    let before = |a: &(f64, DVec3, Solid), b: &(f64, DVec3, Solid)| {
        if (a.0 - b.0).abs() > SAME_VOLUME * a.0.max(b.0) {
            return a.0 > b.0;
        }
        let d = a.1 - b.1;
        let first = d.to_array().into_iter().find(|v| v.abs() > near);
        first.is_some_and(|v| v < 0.0)
    };
    // Auswahl statt `sort_by`: Ein Vergleich mit Spielraum ist nicht durchgängig.
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let best = (1..left.len()).fold(0, |b, i| if before(&left[i], &left[b]) { i } else { b });
        out.push(left.remove(best).2);
    }
    Ok(out)
}
