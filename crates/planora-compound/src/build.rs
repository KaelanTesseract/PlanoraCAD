//! Bau eines Verbund-Körpers: Formteile, Kopien und Boolesche Schritte.
//!
//! Jede Fläche trägt danach die Marke `origin == 0` und die Rolle `"<key>/<rolle>"` bzw.
//! `"<key>#<n>/<rolle>"` bei Kopien. Die Herkunft weist der Aufrufer zu.

use crate::check::check_structure;
use crate::types::*;
use planora_i18n::tr;
use planora_kernel::boolean::{boolean, boolean_cancellable};
use planora_kernel::{
    AnalyticKernel, BlendEdge, BlendError, BlendKind, BlendRequest, Blended, BoolOp, BooleanError,
    Curve, Face, HalfEdge, Id, Kernel, KernelError, Loop, Profile, Shell, Solid, Surface,
    revolve_about_line, split_lumps,
};
use planora_math::{DMat4, DVec2, DVec3, Frame};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

thread_local! {
    /// Nur für Prüfungen: Nach so vielen fertigen Schritten setzt [`build`] in diesem Thread die
    /// übergebene Abbruchmarke, als hätte der Nutzer genau dann „Abbrechen“ gedrückt (einmalig).
    static CANCEL_AFTER: Cell<Option<usize>> = const { Cell::new(None) };
    /// Nur für Prüfungen: So lange dauert jeder Schritt in diesem Thread mindestens länger.
    static STEP_DELAY: Cell<Option<std::time::Duration>> = const { Cell::new(None) };
}

/// Verlängert im aufrufenden Thread jeden Schritt eines Baus um `delay` (nur für Prüfungen: ein
/// langer Bau, unabhängig davon, wie schnell der Kern ist). Die Wartezeit endet vorzeitig, sobald
/// die Abbruchmarke steht, wie ein abbrechbarer Boolescher Schritt. Gilt, bis der Wächter fällt.
#[doc(hidden)]
#[must_use]
pub fn delay_steps_for_tests(delay: std::time::Duration) -> StepDelayGuard {
    STEP_DELAY.with(|c| c.set(Some(delay)));
    StepDelayGuard(())
}

/// Die Verlängerung aus [`delay_steps_for_tests`] in diesem Thread (für Prüfungen, die einen Bau
/// in einem anderen Thread starten: dort mit demselben Wert setzen).
#[doc(hidden)]
pub fn step_delay_for_tests() -> Option<std::time::Duration> {
    STEP_DELAY.with(Cell::get)
}

/// Hebt [`delay_steps_for_tests`] beim Fallen auf.
#[doc(hidden)]
pub struct StepDelayGuard(());

impl Drop for StepDelayGuard {
    fn drop(&mut self) {
        STEP_DELAY.with(|c| c.set(None));
    }
}

/// Wartet die Verlängerung aus [`delay_steps_for_tests`] ab (oder bis zum Abbruch).
fn delay_for_tests(cancel: Option<&AtomicBool>) {
    let Some(delay) = STEP_DELAY.with(Cell::get) else {
        return;
    };
    let end = std::time::Instant::now() + delay;
    while std::time::Instant::now() < end && !is_cancelled(cancel) {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Setzt im aufrufenden Thread bei nächster Gelegenheit die Abbruchmarke des Baus, sobald
/// `steps` Schritte fertig sind (nur für Prüfungen; wirkt nur, wenn der Bau eine Marke hat).
/// Gilt einmal, längstens bis der Wächter fällt.
#[doc(hidden)]
#[must_use]
pub fn cancel_after_steps_for_tests(steps: usize) -> CancelAfterGuard {
    CANCEL_AFTER.with(|c| c.set(Some(steps)));
    CancelAfterGuard(())
}

/// Hebt [`cancel_after_steps_for_tests`] beim Fallen auf.
#[doc(hidden)]
pub struct CancelAfterGuard(());

impl Drop for CancelAfterGuard {
    fn drop(&mut self) {
        CANCEL_AFTER.with(|c| c.set(None));
    }
}

/// Setzt die Marke, wenn eine Prüfung den Abbruch nach `done` Schritten verlangt hat.
fn cancel_for_tests(done: usize, cancel: Option<&AtomicBool>) {
    if let Some(c) = cancel
        && CANCEL_AFTER.with(|a| a.get()) == Some(done)
    {
        CANCEL_AFTER.with(|a| a.set(None));
        c.store(true, Ordering::Relaxed);
    }
}

/// Winkelabweichung, unter der eine Drehung als volle Umdrehung gilt (wie im Programm).
const FULL_TURN_EPS_DEG: f64 = 1e-9;
/// Genauigkeit, mit der der Rahmen eines Formteils mindestens orthonormal sein muss (wie
/// `POSE_EPS` im Programm; die Längentoleranz des Kerns gilt, wenn sie größer ist).
const FRAME_EPS: f64 = 1e-6;
/// Abtastpunkte je Kante bzw. je Richtung einer gekrümmten Fläche für den Hüllquader.
const BOX_SAMPLES: usize = 64;
/// Sicherheitszuschlag des Hüllquaders, relativ zu seiner Diagonale. Er deckt die Abtastlücken
/// analytischer Kurven und Flächen: Ein Bogen mit dem Winkel θ ≤ 2π, in `BOX_SAMPLES` = 64
/// Schritten abgetastet, weicht höchstens r·(1 − cos(θ/128)) ab; bezogen auf die Diagonale seines
/// Quaders sind das höchstens rund 4,3e-4 (Vollkreis). Freiformgeometrie geht zusätzlich über ihre
/// Kontrollpunkte ein (sichere Hülle). Kleiner als früher (0,02), damit Kopien mit 0,5 mm Luft auf
/// 42 mm (Gridfinity) als getrennt gelten: Zusammenlegen ist schneller als der Baum (Task 12).
const BOX_MARGIN_REL: f64 = 1e-3;

/// Prüft das Ergebnis eines Verrunden- oder Fase-Schritts (Eingang, Ergebnis des Kerns); `Err`
/// trägt den Grund und macht den Schritt zu `invalid-recipe` (`ErrorKind::Blend`). Das Programm
/// und der Test-Host im SDK übergeben [`blend_volume_check`].
pub type BlendCheck<'a> = &'a dyn Fn(&Solid, &Blended) -> Result<(), String>;

/// Sehnentoleranz der Volumenprobe für Verbund-Körper: die Vorgabe der Dokumente im Programm
/// (`planora_feature::model::DEFAULT_CHORD_TOLERANCE`, ein Test dort hält beide gleich). Fest,
/// weil die Probe beim Schreiben ohne Dokument läuft und das Rechnen ihren Körper übernimmt.
pub const PROBE_CHORD_TOLERANCE: f64 = 0.05;

/// Die Volumenprobe des Programms nach Verrunden und Fase (Spec §4.5, P2;
/// [`planora_mesh::blend_volume_probe`] mit [`PROBE_CHORD_TOLERANCE`]), wie beim Verrunden im
/// Verlauf: Der Blend-Kern kann formal gültige, aber falsche Körper liefern.
pub fn blend_volume_check(input: &Solid, blended: &Blended) -> Result<(), String> {
    match planora_mesh::blend_volume_probe(input, blended, PROBE_CHORD_TOLERANCE) {
        Ok(true) => Ok(()),
        Ok(false) => Err(tr!("feature-err-implausible-blend")),
        Err(e) => Err(e.to_string()),
    }
}

/// Fehler ohne Schrittangabe; `build` setzt Schritt und Schlüssel dazu.
struct Fail {
    kind: ErrorKind,
    unsupported: bool,
}

impl Fail {
    fn invalid(kind: ErrorKind) -> Self {
        Fail {
            kind,
            unsupported: false,
        }
    }
}

/// Baut den Körper der Anleitung. Prüft zuerst den Aufbau (`check_structure`). Nach jedem
/// Formteil-Schritt muss der Körper genau eine Schale haben, sonst `Splits` (mehrere) bzw.
/// `Vanished` (keine) mit diesem Schritt.
/// Ist `cancel` gesetzt, endet der Bau zwischen den Schritten oder in einer Booleschen Operation
/// mit `Cancelled`. `blend_check` prüft jedes Ergebnis eines Verrunden- oder Fase-Schritts
/// (im Programm und im Test-Host [`blend_volume_check`]; `None` nur in Prüfungen des Baus).
pub fn build(
    kernel: &AnalyticKernel,
    r: &CompoundRecipe,
    cancel: Option<&AtomicBool>,
    blend_check: Option<BlendCheck>,
) -> Result<Solid, CompoundError> {
    build_observed(kernel, r, cancel, blend_check, &mut || {})
}

/// Wie [`build`]; `step_done` läuft nach jedem fertigen Schritt (Fortschritt eines Vorbaus im
/// Hintergrund: ein Schritt je Aufruf).
pub fn build_observed(
    kernel: &AnalyticKernel,
    r: &CompoundRecipe,
    cancel: Option<&AtomicBool>,
    blend_check: Option<BlendCheck>,
    step_done: &mut dyn FnMut(),
) -> Result<Solid, CompoundError> {
    check_structure(r)?;
    let mut body: Option<Solid> = None;
    for (i, step) in r.steps.iter().enumerate() {
        let n = i + 1;
        let (key, result) = match step {
            Step::Shape(s) => (&s.key, shape_step(kernel, s, body.take(), cancel)),
            Step::Fillet(b) => (
                &b.key,
                blend_step(kernel, b, false, body.take(), cancel, blend_check),
            ),
            Step::Chamfer(b) => (
                &b.key,
                blend_step(kernel, b, true, body.take(), cancel, blend_check),
            ),
        };
        let solid = result.map_err(|f| CompoundError {
            step: n,
            key: key.clone(),
            kind: f.kind,
            unsupported: f.unsupported,
        })?;
        match solid.shell_count() {
            0 => return Err(CompoundError::new(n, key, ErrorKind::Vanished)),
            1 => {}
            // Mehrere Schalen: ein Körper mit Hohlraum (innere Schale) bleibt ein Körper, nur
            // getrennte Teile (mehrere äußere Schalen) sind `Splits`.
            _ if split_lumps(&solid, &kernel.tolerance).len() <= 1 => {}
            _ => return Err(CompoundError::new(n, key, ErrorKind::Splits)),
        }
        delay_for_tests(cancel);
        if is_cancelled(cancel) && STEP_DELAY.with(Cell::get).is_some() {
            return Err(CompoundError::new(n, key, ErrorKind::Cancelled));
        }
        body = Some(solid);
        step_done();
        cancel_for_tests(n, cancel);
    }
    // `check_structure` lässt keine leere Anleitung durch, also gibt es einen Körper.
    body.ok_or_else(|| CompoundError::new(0, "", ErrorKind::Empty))
}

/// Ein Verrunden- oder Fase-Schritt: die Kanten aller `edge-pick` vereinen und in einem Zug
/// runden bzw. fasen. Die neuen Flächen bekommen den Schlüssel des Schritts als Präfix. Das
/// Ergebnis des Kerns geht vorher durch `blend_check` (Volumenprobe).
fn blend_step(
    kernel: &AnalyticKernel,
    b: &BlendStep,
    chamfer: bool,
    body: Option<Solid>,
    cancel: Option<&AtomicBool>,
    blend_check: Option<BlendCheck>,
) -> Result<Solid, Fail> {
    check_cancel(cancel)?;
    // `check_structure` verbietet ein Verrunden als ersten Schritt.
    let body = body.ok_or_else(|| Fail::invalid(ErrorKind::FirstIsBlend))?;
    let mut edges = std::collections::BTreeSet::new();
    for pick in &b.edges {
        edges.extend(body.edges_between(
            |t| face_pick_matches(&pick.a, &t.role),
            |t| face_pick_matches(&pick.b, &t.role),
        ));
    }
    if edges.is_empty() {
        return Err(Fail::invalid(ErrorKind::NoEdge));
    }
    let request = BlendRequest {
        edges: edges
            .into_iter()
            .map(|edge| BlendEdge {
                edge,
                first_face: None,
            })
            .collect(),
        kind: if chamfer {
            BlendKind::ChamferEqual { distance: b.size }
        } else {
            BlendKind::Fillet { radius: b.size }
        },
        tangent_chain: false,
    };
    let blended = kernel.blend(&body, &request).map_err(blend_fail)?;
    if let Some(check) = blend_check {
        check(&body, &blended).map_err(|why| Fail::invalid(ErrorKind::Blend(why)))?;
    }
    let mut out = blended.solid;
    // Nur die neuen Flächen (Rolle ohne `/`) bekommen das Präfix; die übrigen haben es schon.
    let ids: Vec<_> = out.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(tag) = out.faces[id].tag.as_mut()
            && tag.origin == 0
            && !tag.role.contains('/')
        {
            tag.role = format!("{}/{}", b.key, tag.role);
        }
    }
    Ok(out)
}

fn blend_fail(e: BlendError) -> Fail {
    // Was der Kern (noch) nicht kann, ist eine Grenze des Programms; ein zu großer Radius
    // ist eine ungültige Anleitung.
    let unsupported = matches!(
        e,
        BlendError::Unsupported(_) | BlendError::SpineLost | BlendError::TooExpensive
    );
    Fail {
        kind: ErrorKind::Blend(e.to_string()),
        unsupported,
    }
}

/// Passt die Rolle `"<key>/<rest>"` bzw. `"<key>#<n>/<rest>"` auf die Auswahl?
fn face_pick_matches(p: &FacePick, role: &str) -> bool {
    let Some((prefix, rest)) = role.split_once('/') else {
        return false;
    };
    let prefix_ok = match p.instance {
        Some(i) => prefix == format!("{}#{i}", p.key),
        None => {
            prefix == p.key
                || prefix
                    .strip_prefix(p.key.as_str())
                    .and_then(|r| r.strip_prefix('#'))
                    .is_some_and(|n| n.parse::<u32>().is_ok())
        }
    };
    if !prefix_ok {
        return false;
    }
    let wall = |n: u32| {
        rest == format!("Wand {n}")
            || rest == format!("Wand {n}, unten")
            || rest == format!("Fläche {n}")
    };
    match p.face {
        FaceKind::Top => rest == "Deckel",
        FaceKind::Bottom => rest == "Boden",
        FaceKind::Side(n) => wall(n),
        FaceKind::HoleSide(j, n) => {
            rest == format!("Loch {j}, Wand {n}") || rest == format!("Loch {j}, Wand {n}, unten")
        }
        FaceKind::AllSides => {
            rest.starts_with("Wand ") || rest.starts_with("Loch ") || rest.starts_with("Fläche ")
        }
        FaceKind::Any => true,
    }
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|c| c.load(Ordering::Relaxed))
}

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<(), Fail> {
    if is_cancelled(cancel) {
        Err(Fail::invalid(ErrorKind::Cancelled))
    } else {
        Ok(())
    }
}

/// Ein Formteil-Schritt: Formteil an allen Lagen bauen, Kopien vereinen, mit `body` verknüpfen.
fn shape_step(
    kernel: &AnalyticKernel,
    s: &ShapeStep,
    body: Option<Solid>,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, Fail> {
    check_cancel(cancel)?;
    let base = build_shape(kernel, &s.shape, cancel)?;
    let frame = match &s.shape {
        Shape::Extrude { frame, .. } | Shape::Revolve { frame, .. } => frame,
    };
    let offsets = copy_offsets(frame, &s.copies);
    let base_box = solid_box(&base, kernel.tolerance.linear);
    let mut parts = Vec::with_capacity(offsets.len());
    let mut boxes = Vec::with_capacity(offsets.len());
    for (i, &v) in offsets.iter().enumerate() {
        check_cancel(cancel)?;
        let mut part = if v == DVec3::ZERO {
            base.clone()
        } else {
            kernel
                .transform(&base, &DMat4::from_translation(v))
                .map_err(kernel_fail)?
        };
        // Präfix je Kopie vor dem Vereinen, damit die Rollen jeder Kopie eindeutig bleiben.
        match s.copies {
            Copies::Once => part.prefix_roles(&s.key),
            _ => part.prefix_roles(&format!("{}#{}", s.key, i + 1)),
        }
        parts.push(part);
        boxes.push((base_box.0 + v, base_box.1 + v));
    }
    let tool = unite_copies(kernel, parts, &boxes, cancel)?;
    let Some(body) = body else {
        // Erster Schritt (`new`, von `check_structure` geprüft).
        return Ok(tool);
    };
    let op = match s.op {
        StepOp::New | StepOp::Join => BoolOp::Union,
        StepOp::Cut => BoolOp::Difference,
        StepOp::Intersect => BoolOp::Intersection,
    };
    bool_op(kernel, &body, &tool, op, cancel)
}

/// Verschiebungen aller Lagen. Raster: Richtung 1 = `frame.x`, Richtung 2 = `frame.z × frame.x`;
/// gezählt wird erst entlang Richtung 1, dann Richtung 2.
fn copy_offsets(frame: &Frame, copies: &Copies) -> Vec<DVec3> {
    match copies {
        Copies::Once => vec![DVec3::ZERO],
        Copies::Grid {
            count1,
            count2,
            step1,
            step2,
        } => {
            let d1 = frame.x * *step1;
            let d2 = frame.z.cross(frame.x) * *step2;
            (0..*count2)
                .flat_map(|j| (0..*count1).map(move |i| d1 * f64::from(i) + d2 * f64::from(j)))
                .collect()
        }
        Copies::At(list) => list.clone(),
    }
}

/// Das Formteil an seiner Grundlage (ohne Kopien), Rollen ohne Präfix.
fn build_shape(
    kernel: &AnalyticKernel,
    shape: &Shape,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, Fail> {
    match shape {
        Shape::Extrude {
            frame,
            profile,
            depth,
            direction,
            taper_deg,
        } => {
            check_frame(kernel, frame)?;
            build_extrude(
                kernel, frame, profile, *depth, *direction, *taper_deg, cancel,
            )
        }
        Shape::Revolve {
            frame,
            profile,
            axis,
            angle_deg,
        } => {
            check_frame(kernel, frame)?;
            build_revolve(kernel, frame, profile, *axis, *angle_deg)
        }
    }
}

fn check_frame(kernel: &AnalyticKernel, frame: &Frame) -> Result<(), Fail> {
    if frame.is_orthonormal(kernel.tolerance.linear.max(FRAME_EPS)) {
        Ok(())
    } else {
        Err(kernel_fail(KernelError::InvalidFrame))
    }
}

/// Extrusion mit Richtung und Verjüngung. Ohne Verjüngung wie im Programm (1.0): Rahmen
/// verschieben. Mit Verjüngung muss der Querschnitt in der Skizzenebene das Profil sein; darum
/// wird `reverse` gespiegelt und `symmetric` aus zwei Hälften gebaut.
fn build_extrude(
    kernel: &AnalyticKernel,
    frame: &Frame,
    profile: &Profile,
    depth: f64,
    direction: Direction,
    taper_deg: f64,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, Fail> {
    if taper_deg == 0.0 {
        let mut f = *frame;
        match direction {
            Direction::OneSide => {}
            Direction::Symmetric => f.origin -= frame.z * (depth / 2.0),
            Direction::Reverse => f.origin -= frame.z * depth,
        }
        return kernel.extrude(profile, &f, depth).map_err(kernel_fail);
    }
    match direction {
        Direction::OneSide => kernel
            .extrude_tapered(profile, frame, depth, taper_deg)
            .map_err(kernel_fail),
        Direction::Reverse => {
            // Gespiegelt an der Skizzenebene; Deckel und Boden tauschen, damit sie wie ohne
            // Verjüngung liegen (Deckel in der Skizzenebene, Boden am Ende).
            let up = kernel
                .extrude_tapered(profile, frame, depth, taper_deg)
                .map_err(kernel_fail)?;
            let mut down = mirror(kernel, &up, frame).map_err(kernel_fail)?;
            rename_roles(&mut down, |r| match r {
                "Deckel" => "Boden".into(),
                "Boden" => "Deckel".into(),
                other => other.into(),
            });
            Ok(down)
        }
        Direction::Symmetric => {
            // Obere Hälfte normal, untere gespiegelt: ihr Deckel ist der Boden des Ganzen, ihre
            // Wände heißen „…, unten“. Die beiden Böden in der Skizzenebene fallen beim Vereinen weg.
            let half = depth / 2.0;
            let up = kernel
                .extrude_tapered(profile, frame, half, taper_deg)
                .map_err(kernel_fail)?;
            let mut down = mirror(kernel, &up, frame).map_err(kernel_fail)?;
            rename_roles(&mut down, |r| match r {
                "Deckel" => "Boden".into(),
                r if r.starts_with("Wand ") || r.starts_with("Loch ") => format!("{r}, unten"),
                other => other.into(),
            });
            check_cancel(cancel)?;
            bool_op(kernel, &up, &down, BoolOp::Union, cancel)
        }
    }
}

/// Spiegelt `s` an der xy-Ebene von `frame`. Die Flächen behalten ihre Marken.
pub fn mirror(kernel: &AnalyticKernel, s: &Solid, frame: &Frame) -> Result<Solid, KernelError> {
    let n = frame.z;
    // Lineare Spiegelung I − 2·n·nᵀ (Spalten) und Verschiebung 2·n·(n·o).
    let col = |e: DVec3| (e - n * (2.0 * n.dot(e))).extend(0.0);
    let t = n * (2.0 * n.dot(frame.origin));
    let m = DMat4::from_cols(col(DVec3::X), col(DVec3::Y), col(DVec3::Z), t.extend(1.0));
    kernel.transform(s, &m)
}

/// Benennt die noch nicht zugewiesenen Rollen (`origin == 0`) um.
pub fn rename_roles(s: &mut Solid, f: impl Fn(&str) -> String) {
    let ids: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(tag) = s.faces[id].tag.as_mut()
            && tag.origin == 0
        {
            tag.role = f(&tag.role);
        }
    }
}

/// Drehung wie im Programm: Teilwinkel (Anfang 0°), Löcher und Profile ohne Achskante gehen.
fn build_revolve(
    kernel: &AnalyticKernel,
    frame: &Frame,
    profile: &Profile,
    axis: (DVec2, DVec2),
    angle_deg: f64,
) -> Result<Solid, Fail> {
    if !(angle_deg.is_finite() && angle_deg > 0.0 && angle_deg <= 360.0) {
        return Err(Fail::invalid(ErrorKind::Kernel(tr!(
            "feature-plugin-body-angle",
            angle = angle_deg.to_string()
        ))));
    }
    let tol = kernel.tolerance.linear;
    // Wie im Programm vor der Umrechnung: eine ungültige Achse ist ein Fehler der Anleitung.
    if !(axis.0.is_finite() && axis.1.is_finite()) || axis.0.distance(axis.1) <= tol {
        return Err(Fail::invalid(ErrorKind::BadAxis));
    }
    // Ab hier entscheidet der Kern: Teilwinkel, Löcher und Profile ohne Achskante gehen; was er
    // ablehnt, ist eine Grenze des Programms, eine nicht umrechenbare Freiformkurve ungültig.
    let sweep = if 360.0 - angle_deg <= FULL_TURN_EPS_DEG {
        std::f64::consts::TAU
    } else {
        angle_deg.to_radians()
    };
    revolve_about_line(
        profile,
        axis.0,
        axis.1,
        frame,
        0.0,
        sweep,
        &kernel.tolerance,
    )
    .map_err(|e| {
        let unsupported = !matches!(e, KernelError::InvalidCurve(_));
        Fail {
            kind: ErrorKind::Kernel(e.to_string()),
            unsupported,
        }
    })
}

fn kernel_fail(e: KernelError) -> Fail {
    match e {
        KernelError::TaperTooLarge => Fail::invalid(ErrorKind::TaperTooLarge),
        KernelError::TaperCornerUnsupported => Fail {
            kind: ErrorKind::Kernel(e.to_string()),
            unsupported: true,
        },
        other => Fail::invalid(ErrorKind::Kernel(other.to_string())),
    }
}

fn boolean_fail(e: BooleanError) -> Fail {
    match e {
        BooleanError::Cancelled => Fail::invalid(ErrorKind::Cancelled),
        // Nichts bleibt übrig (etwa ein Ausschnitt über den ganzen Körper).
        BooleanError::EmptyResult => Fail::invalid(ErrorKind::Vanished),
        // Was der Kern (noch) nicht kann, ist eine Grenze des Programms.
        BooleanError::TooExpensive
        | BooleanError::Unsupported(_)
        | BooleanError::UnsupportedIntersection { .. }
        | BooleanError::IntersectionGap { .. }
        | BooleanError::FreeformLimit(_) => Fail {
            kind: ErrorKind::Boolean(e.to_string()),
            unsupported: true,
        },
        other => Fail::invalid(ErrorKind::Boolean(other.to_string())),
    }
}

fn bool_op(
    kernel: &AnalyticKernel,
    a: &Solid,
    b: &Solid,
    op: BoolOp,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, Fail> {
    let tol = &kernel.tolerance;
    match cancel {
        Some(c) => boolean_cancellable(a, b, op, tol, c),
        None => boolean(a, b, op, tol),
    }
    .map_err(boolean_fail)
}

type Aabb = (DVec3, DVec3);

/// Vereint die Kopien eines Schritts. Liegen alle Hüllquader getrennt, werden die Körper ohne
/// Boolesche Operation zusammengelegt (mehrere Schalen, nur als Zwischenstand vor dem Verknüpfen);
/// sonst vereint ein balancierter Baum. Die Messung in Task 12 (Gridfinity, Release) hat das
/// Zusammenlegen als schneller bestätigt: Der Baum braucht für 9 Fußstufen bzw. 36 Taschen
/// eigene Vereinigungen, das anschließende Verknüpfen kostet mit beiden Wegen gleich viel.
fn unite_copies(
    kernel: &AnalyticKernel,
    mut parts: Vec<Solid>,
    boxes: &[Aabb],
    cancel: Option<&AtomicBool>,
) -> Result<Solid, Fail> {
    if parts.len() > 1 && boxes_disjoint(boxes) {
        let mut out = Solid::new();
        for p in &parts {
            append(&mut out, p);
        }
        return Ok(out);
    }
    while parts.len() > 1 {
        let mut next = Vec::with_capacity(parts.len().div_ceil(2));
        let mut it = parts.into_iter();
        while let Some(a) = it.next() {
            match it.next() {
                Some(b) => {
                    check_cancel(cancel)?;
                    next.push(bool_op(kernel, &a, &b, BoolOp::Union, cancel)?);
                }
                None => next.push(a),
            }
        }
        parts = next;
    }
    // `copy_offsets` liefert mindestens eine Lage (`check_structure`).
    parts.pop().ok_or_else(|| Fail::invalid(ErrorKind::BadGrid))
}

/// Sind alle Quader paarweise getrennt? Berührende Quader zählen als überlappend.
fn boxes_disjoint(boxes: &[Aabb]) -> bool {
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| boxes[a].0.x.total_cmp(&boxes[b].0.x));
    for (k, &i) in order.iter().enumerate() {
        let (lo, hi) = boxes[i];
        for &j in &order[k + 1..] {
            let (lo2, hi2) = boxes[j];
            if lo2.x > hi.x {
                break;
            }
            if lo2.y <= hi.y && lo.y <= hi2.y && lo2.z <= hi.z && lo.z <= hi2.z {
                return false;
            }
        }
    }
    true
}

/// Hüllquader von `s` mit Zuschlag: Ecken, abgetastete Kanten und abgetastete gekrümmte
/// Flächen (ebene Flächen liegen innerhalb ihrer Kanten), bei Freiformgeometrie zusätzlich die
/// Kontrollpunkte, dazu `BOX_MARGIN_REL` der Diagonale.
fn solid_box(s: &Solid, tol: f64) -> Aabb {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut add = |p: DVec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    for (_, v) in s.vertices.iter() {
        add(v.point);
    }
    let steps = BOX_SAMPLES as f64;
    for (_, e) in s.edges.iter() {
        // Freiformkurve: Kontrollpunkte (die Kurve liegt in ihrer Hülle).
        if let Curve::Nurbs(c) = &e.curve {
            c.control_points().iter().for_each(|p| add(*p));
        }
        for k in 0..=BOX_SAMPLES {
            add(e.curve.point(e.t0 + (e.t1 - e.t0) * k as f64 / steps));
        }
    }
    for (_, f) in s.faces.iter() {
        if let Surface::Nurbs(d) = &f.surface {
            let (lo, hi) = d.control_bounds();
            add(lo);
            add(hi);
        }
        let Some(p) = f.patch else { continue };
        for a in 0..=BOX_SAMPLES {
            let u = p.u0 + (p.u1 - p.u0) * a as f64 / steps;
            for b in 0..=BOX_SAMPLES {
                add(f.surface.point(u, p.v0 + (p.v1 - p.v0) * b as f64 / steps));
            }
        }
    }
    let margin = BOX_MARGIN_REL * (hi - lo).length() + 10.0 * tol;
    (lo - DVec3::splat(margin), hi + DVec3::splat(margin))
}

/// Hängt alle Ecken, Kanten, Flächen und Schalen von `src` an `dst` an (Ids verschoben).
fn append(dst: &mut Solid, src: &Solid) {
    let (dv, de, df) = (dst.vertices.len(), dst.edges.len(), dst.faces.len());
    for (_, v) in src.vertices.iter() {
        dst.add_vertex(v.point);
    }
    for (_, e) in src.edges.iter() {
        let [start, end] = [e.start, e.end].map(|v| dst.vertices.nth(v.index() + dv));
        dst.add_edge(e.curve.clone(), e.t0, e.t1, start, end);
    }
    let shift_loop = |dst: &Solid, l: &Loop| Loop {
        half_edges: l
            .half_edges
            .iter()
            .map(|he| HalfEdge {
                edge: dst.edges.nth(he.edge.index() + de),
                forward: he.forward,
            })
            .collect(),
    };
    for (_, f) in src.faces.iter() {
        let outer = shift_loop(dst, &f.outer);
        let inner = f.inner.iter().map(|l| shift_loop(dst, l)).collect();
        dst.add_face(Face {
            surface: f.surface.clone(),
            same_sense: f.same_sense,
            outer,
            inner,
            patch: f.patch,
            tag: f.tag.clone(),
        });
    }
    let shifted = |f: Id<Face>| dst.faces.nth(f.index() + df);
    let shells: Vec<Shell> = if src.shells.iter().all(|sh| sh.faces.is_empty()) {
        // Ohne Schalenliste gelten alle Flächen als eine Schale (wie `shell_count`).
        vec![Shell {
            faces: src.faces.iter().map(|(id, _)| shifted(id)).collect(),
        }]
    } else {
        src.shells
            .iter()
            .filter(|sh| !sh.faces.is_empty())
            .map(|sh| Shell {
                faces: sh.faces.iter().map(|&id| shifted(id)).collect(),
            })
            .collect()
    };
    dst.shells.extend(shells);
}
