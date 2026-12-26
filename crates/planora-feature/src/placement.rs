//! Bewegung von Körpern (TP 9 E1): [`Motion`] beschreibt, wie verschoben oder gedreht wird, und
//! wird gegen den Stand direkt vor dem Schritt zu einer starren Matrix ausgewertet.

use std::collections::HashSet;

use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DMat4, DQuat, DVec3, Tolerance};

use crate::align::{AlignRef, align_frame, align_matrix, check_align_sides};
use crate::axes::AxisEdgeRef;
use crate::compute::{in_range, selected_profiles, visible_body};
use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};
use crate::planes::{AxisRef, PointRef, computed_sketch, resolve_axis, resolve_point};
use crate::refs::{FaceRef, resolve_face};
use crate::ucs::{DirRef, SnapRef, resolve_dir, snap_origin};
use planora_sketch::{CurveId, CurveKind};

/// Schritt „Verschieben“: dieselbe Bewegung für alle Körper.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyMove {
    pub bodies: Vec<BodyRef>,
    pub motion: Motion,
}

/// Gerade mit Lage im Raum: Achse oder Kante, sonst die Achse einer Drehfläche.
#[derive(Clone, Debug, PartialEq)]
pub enum LineRef {
    Axis(AxisRef),
    /// Zylinder- oder Kegelfläche.
    Revolved(FaceRef),
}

/// Achsen, in denen Zahlen gelten. Bis TP 17 (Baugruppen) sind beide gleich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Component,
    Design,
}

/// Art und Eingaben einer Bewegung. Längen in mm, Winkel in Grad.
#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    /// Drehung um den Ursprung, danach Verschiebung.
    Free {
        rotation: DQuat,
        translation: DVec3,
    },
    Translate {
        space: Space,
        delta: DVec3,
    },
    /// Abstand entlang einer Richtung.
    Along {
        dir: DirRef,
        distance: f64,
    },
    /// Drehung um eine Gerade (Rechte-Hand-Regel).
    Rotate {
        axis: LineRef,
        angle_deg: f64,
    },
    /// Verschiebung von einem Punkt auf einen anderen, ohne Drehung.
    PointToPoint {
        from: SnapRef,
        to: SnapRef,
    },
    /// Verschiebung, die `point` auf `position` bringt.
    PointToPosition {
        point: SnapRef,
        space: Space,
        position: DVec3,
    },
    /// „Ausrichten“: „Von“ am bewegten Körper wird auf „Nach“ gelegt (siehe [`crate::align`]).
    Align {
        from: AlignRef,
        to: AlignRef,
        /// „Umkehren“: 180° um die X-Richtung.
        flip: bool,
        /// „Winkel“: je −90° um die Achse.
        quarter_turns: u8,
    },
}

impl LineRef {
    /// Punkt auf der Geraden und ihre Einheitsrichtung.
    pub fn resolve(
        &self,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
    ) -> Result<(DVec3, DVec3), FeatureError> {
        match self {
            LineRef::Axis(axis) => {
                // Richtung und Prüfungen (gerade, Länge) wie bei den Achsen des BKS; so zählt auch
                // die Höhe von 3D-Skizzenlinien.
                let dir = direction(doc, &DirRef::Axis(axis.clone()), solids, tol)?;
                let start = match axis {
                    AxisRef::Edge(e) => PointRef::EdgeEnd {
                        edge: e.clone(),
                        end: false,
                    },
                    AxisRef::SketchLine { sketch, curve } => {
                        let CurveKind::Line { a, .. } = sketch_curve(doc, *sketch, *curve)? else {
                            return Err(FeatureError::InvalidInput(tr!("ucs-error-axis-not-line")));
                        };
                        PointRef::SketchPoint {
                            sketch: *sketch,
                            point: a,
                        }
                    }
                    AxisRef::Standard(_) | AxisRef::Construction(_) | AxisRef::Ucs(..) => {
                        return Ok((resolve_axis(doc, axis, solids, tol)?.0, dir));
                    }
                };
                Ok((resolve_point(doc, &start, solids, tol)?, dir))
            }
            LineRef::Revolved(face) => {
                let found = resolve_face(solids, face, tol)?;
                match solids[found.body].faces[found.face].surface.axis_frame() {
                    Some(frame) => Ok((frame.origin, frame.z.normalize())),
                    None => Err(FeatureError::InvalidInput(tr!("ucs-error-face-no-axis"))),
                }
            }
        }
    }

    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            LineRef::Axis(a) => DirRef::Axis(a.clone()).dependencies(out),
            LineRef::Revolved(f) => out.push(FeatureId(f.origin)),
        }
    }
}

/// Kurve einer Skizze; fehlt sie, nennt der Fehler die Skizze.
fn sketch_curve(
    doc: &Document,
    sketch: FeatureId,
    curve: CurveId,
) -> Result<CurveKind, FeatureError> {
    let found = computed_sketch(doc, sketch)?.curve(curve);
    found.map(|c| c.kind.clone()).ok_or_else(|| {
        FeatureError::InvalidInput(tr!(
            "move-error-curve-missing",
            name = step_name(doc, sketch)
        ))
    })
}

fn step_name(doc: &Document, id: FeatureId) -> String {
    doc.feature(id).map_or_else(String::new, |f| f.name.clone())
}

/// Richtung wie [`resolve_dir`]; eine fehlende Skizzenlinie wird benannt.
fn direction(
    doc: &Document,
    dir: &DirRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    if let DirRef::Axis(AxisRef::SketchLine { sketch, curve }) = dir {
        sketch_curve(doc, *sketch, *curve)?;
    }
    resolve_dir(doc, dir, solids, tol)
}

/// Fehlt der Punkt, die Kurve oder das Profil einer Skizze, nennt der Fehler die Skizze.
pub(crate) fn check_snap(doc: &Document, snap: &SnapRef) -> Result<(), FeatureError> {
    match snap {
        SnapRef::Point(PointRef::SketchPoint { sketch, point })
            if computed_sketch(doc, *sketch)?.point_xyz(*point).is_err() =>
        {
            return Err(FeatureError::InvalidInput(tr!(
                "move-error-point-missing",
                name = step_name(doc, *sketch)
            )));
        }
        SnapRef::Curve {
            curve: AxisEdgeRef::Sketch { sketch, curve },
            ..
        } => {
            sketch_curve(doc, *sketch, *curve)?;
        }
        SnapRef::Profile { sketch, profile } => {
            if selected_profiles(computed_sketch(doc, *sketch)?, profile).is_err() {
                return Err(FeatureError::InvalidInput(tr!(
                    "move-error-profile-missing",
                    name = step_name(doc, *sketch)
                )));
            }
        }
        SnapRef::Point(_) | SnapRef::Curve { .. } | SnapRef::Face { .. } => {}
    }
    Ok(())
}

/// Lage eines Fangpunkts; Fehler wie bei [`check_snap`].
pub(crate) fn snap_point(
    doc: &Document,
    snap: &SnapRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    check_snap(doc, snap)?;
    let p = snap_origin(doc, snap, solids, tol)?;
    if p.is_finite() {
        Ok(p)
    } else {
        Err(FeatureError::InvalidInput(tr!("move-error-point")))
    }
}

/// Zahlen der Bewegung müssen endlich sein.
fn finite(ok: bool) -> Result<(), FeatureError> {
    if ok {
        Ok(())
    } else {
        Err(FeatureError::InvalidInput(tr!("sketch-err-value-finite")))
    }
}

/// Normierte Drehung; Null und nicht endliche Werte sind ein Fehler. Vor dem Normieren wird durch
/// den größten Anteil geteilt, damit auch sehr kleine oder große Werte starr bleiben.
fn unit_rotation(q: DQuat) -> Result<DQuat, FeatureError> {
    let largest = q.x.abs().max(q.y.abs()).max(q.z.abs()).max(q.w.abs());
    if !q.is_finite() || largest == 0.0 {
        return Err(FeatureError::InvalidInput(tr!("move-error-rotation")));
    }
    Ok(DQuat::from_xyzw(q.x / largest, q.y / largest, q.z / largest, q.w / largest).normalize())
}

impl Motion {
    /// Bezeichnung des Schritts mit dieser Bewegung in der Sprache des Programms.
    pub fn label(&self) -> String {
        match self {
            Motion::Align { .. } => tr!("feature-label-align"),
            _ => tr!("feature-label-move"),
        }
    }

    /// Die starre Bewegung. `solids` sind die sichtbaren Körper direkt vor dem Schritt.
    pub fn matrix(
        &self,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
    ) -> Result<DMat4, FeatureError> {
        let m = match self {
            Motion::Free {
                rotation,
                translation,
            } => DMat4::from_rotation_translation(unit_rotation(*rotation)?, *translation),
            Motion::Translate { space: _, delta } => DMat4::from_translation(*delta),
            Motion::Along { dir, distance } => {
                finite(distance.is_finite())?;
                DMat4::from_translation(direction(doc, dir, solids, tol)? * *distance)
            }
            Motion::Rotate { axis, angle_deg } => {
                finite(angle_deg.is_finite())?;
                let (point, dir) = axis.resolve(doc, solids, tol)?;
                let q = DQuat::from_axis_angle(dir, angle_deg.to_radians());
                // T(p)·R(d, w)·T(−p)
                DMat4::from_rotation_translation(q, point - q * point)
            }
            Motion::PointToPoint { from, to } => {
                let a = snap_point(doc, from, solids, tol)?;
                let b = snap_point(doc, to, solids, tol)?;
                DMat4::from_translation(b - a)
            }
            Motion::PointToPosition {
                point,
                space: _,
                position,
            } => {
                let a = snap_point(doc, point, solids, tol)?;
                DMat4::from_translation(*position - a)
            }
            Motion::Align {
                from,
                to,
                flip,
                quarter_turns,
            } => {
                let a = align_frame(doc, from, solids, tol)?;
                let b = align_frame(doc, to, solids, tol)?;
                align_matrix(&a, &b, *flip, *quarter_turns)
            }
        };
        finite(m.is_finite())?;
        Ok(m)
    }

    /// Die Längen der Bewegung liegen im erlaubten Bereich.
    pub(crate) fn check_range(&self) -> Result<(), FeatureError> {
        let lengths = match self {
            Motion::Free { translation, .. } => translation.to_array(),
            Motion::Translate { delta, .. } => delta.to_array(),
            Motion::Along { distance, .. } => [*distance, 0.0, 0.0],
            Motion::PointToPosition { position, .. } => position.to_array(),
            Motion::Rotate { .. } | Motion::PointToPoint { .. } | Motion::Align { .. } => [0.0; 3],
        };
        if lengths.into_iter().all(in_range) {
            Ok(())
        } else {
            Err(FeatureError::OutOfRange(tr!("feature-what-move")))
        }
    }

    /// Features, auf die die Bewegung verweist (unsortiert, mit Doppelten).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        match self {
            Motion::Free { .. } | Motion::Translate { .. } => {}
            Motion::Along { dir, .. } => dir.dependencies(&mut out),
            Motion::Rotate { axis, .. } => axis.dependencies(&mut out),
            Motion::PointToPoint { from, to } => {
                from.dependencies(&mut out);
                to.dependencies(&mut out);
            }
            Motion::PointToPosition { point, .. } => point.dependencies(&mut out),
            Motion::Align { from, to, .. } => {
                from.dependencies(&mut out);
                to.dependencies(&mut out);
            }
        }
        out
    }
}

/// Die gewählten Körper eines Schritts aus `visible`, dem Stand direkt vor ihm. Ein fehlender und
/// ein doppelt gewählter Körper sind ein Fehler.
pub(crate) fn chosen_bodies<'a>(
    doc: &'a Document,
    visible: &[BodyRef],
    chosen: &[BodyRef],
) -> Result<Vec<&'a Solid>, FeatureError> {
    let bodies = chosen
        .iter()
        .map(|r| visible_body(doc, visible, *r))
        .collect::<Result<Vec<_>, _>>()?;
    // Doppelt wird ein Körper auch ohne Zutun des Nutzers: Ein davor eingefügtes Vereinigen
    // hängt beide Bezüge auf sein Ergebnis um.
    let mut seen = HashSet::new();
    if let Some(r) = chosen.iter().find(|r| !seen.insert(**r)) {
        return Err(FeatureError::InvalidInput(tr!(
            "move-error-body-twice",
            name = doc.body_display_name(*r).unwrap_or_default()
        )));
    }
    Ok(bodies)
}

/// Die sichtbaren Körper mit ihrer Form.
pub(crate) fn solids_at<'a>(
    doc: &'a Document,
    visible: &[BodyRef],
) -> (Vec<BodyRef>, Vec<&'a Solid>) {
    visible
        .iter()
        .filter_map(|r| Some((*r, doc.body(*r)?)))
        .unzip()
}

impl BodyMove {
    /// Die Bewegung des Schritts; `visible` ist der Stand direkt vor ihm.
    pub(crate) fn matrix(
        &self,
        doc: &Document,
        visible: &[BodyRef],
    ) -> Result<DMat4, FeatureError> {
        let (_, solids) = solids_at(doc, visible);
        self.motion.matrix(doc, &solids, &doc.kernel.tolerance)
    }

    /// Prüft Auswahl und Zahlen, bevor der Kernel rechnet.
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        if self.bodies.is_empty() {
            return Err(FeatureError::InvalidInput(tr!("move-error-no-body")));
        }
        self.motion.check_range()
    }

    /// Die bewegten Körper in der Reihenfolge von `bodies`; `visible` ist der Stand direkt vor
    /// dem Schritt.
    pub(crate) fn compute(
        &self,
        doc: &Document,
        visible: &[BodyRef],
    ) -> Result<Vec<Solid>, FeatureError> {
        let bodies = chosen_bodies(doc, visible, &self.bodies)?;
        let tol = &doc.kernel.tolerance;
        let (refs, solids) = solids_at(doc, visible);
        if let Motion::Align { from, to, .. } = &self.motion {
            let moved: Vec<usize> = (0..refs.len())
                .filter(|i| self.bodies.contains(&refs[*i]))
                .collect();
            check_align_sides(from, to, &solids, &moved, tol)?;
        }
        let matrix = self.motion.matrix(doc, &solids, tol)?;
        bodies
            .into_iter()
            .map(|s| {
                s.transformed(&matrix)
                    .map_err(|e| FeatureError::Kernel(e.to_string()))
            })
            .collect()
    }
}

/// Nennt einen fehlenden Körper beim Namen: bei „Verschieben“, „Maßstab“, „Kopieren“ und
/// „Entfernen“ immer, bei allen anderen Schritten, wenn ihn ein Schritt „Entfernen“ vor `idx`
/// weggenommen hat.
pub(crate) fn name_missing_body(doc: &Document, idx: usize, e: FeatureError) -> FeatureError {
    let always = matches!(
        doc.features[idx].kind,
        FeatureKind::MoveBodies(_)
            | FeatureKind::ScaleBodies(_)
            | FeatureKind::CopyBodies(_)
            | FeatureKind::Pattern(_)
            | FeatureKind::Mirror(_)
            | FeatureKind::RemoveBody { .. }
    );
    name_body_missing_at(doc, idx, always, e)
}

/// Wie [`name_missing_body`] für eine Stelle der Zeitleiste, an der noch kein Schritt stehen muss;
/// `always`: auch ohne „Entfernen“ davor.
pub(crate) fn name_body_missing_at(
    doc: &Document,
    idx: usize,
    always: bool,
    e: FeatureError,
) -> FeatureError {
    let FeatureError::BodyNotFound { feature, index } = e else {
        return e;
    };
    let body = BodyRef {
        feature: FeatureId(feature),
        index,
    };
    let Some(name) = doc.body_display_name(body) else {
        return e;
    };
    let remover = doc.features[..idx].iter().find(|f| {
        f.status == FeatureStatus::Ok
            && matches!(&f.kind, FeatureKind::RemoveBody { body: b } if *b == body)
    });
    if let Some(f) = remover {
        return FeatureError::InvalidInput(tr!(
            "move-error-body-removed",
            name = name,
            step = f.name.as_str()
        ));
    }
    if always {
        FeatureError::InvalidInput(tr!("move-error-body-missing", name = name))
    } else {
        e
    }
}

impl Document {
    /// Vorgabename des Schritts, der `body` entfernt: „Körper entfernen-<Name>“, ohne Nummer.
    pub fn removal_name(&self, body: BodyRef) -> String {
        let name = self.body_display_name(body).unwrap_or_default();
        tr!("remove-body-step-name", name = name)
    }
}
