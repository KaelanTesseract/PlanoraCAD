//! Boolesche Operationen (Vereinigen, Abziehen, Schneiden) für Körper mit analytischen Flächen.

mod apex_section;
pub(crate) mod around;
mod breaks;
pub(crate) mod budget;
mod classify;
mod compare;
mod contact;
mod elliptic_pair;
mod error;
mod flat;
mod general;
mod imprint;
mod index;
mod nurbs_ssi;
mod propagate;
mod quadric_pair;
mod remerge;
mod roots;
mod seam_turn;
mod section;
mod seg;
mod select;
pub(crate) mod sew;
mod split;
mod surfsurf;
pub(crate) mod uv;

pub(crate) use breaks::bbox as face_box;
pub use budget::{
    CancelAtCheckGuard, MAX_FREEFORM_EVALUATIONS, cancel_at_check_for_tests, cancelled,
    checks_for_tests, evaluation_limit, stop_requested, too_expensive, with_cancel,
};
pub use classify::{
    Class, Location, classify_region, edge_probe_point, face_probe_point, solid_contains,
    solid_faces,
};
pub(crate) use classify::{Prefilter, interior_point, solid_contains_in};
pub use compare::{LegacyPathsGuard, legacy_paths_for_tests};
pub use contact::{ContactReport, coincident_contacts, coincident_contacts_cancellable};
pub use elliptic_pair::intersect_bounded;
pub use error::{BoolOp, BooleanError};
pub use general::{bounded_nurbs, elliptic_nurbs};
pub use imprint::{FaceWork, imprint};
pub(crate) use imprint::{PairKind, curve_in_face, exact_curves, mutual_sections};
pub use nurbs_ssi::{
    MAX_CURVE_LENGTH_FACTOR, MAX_MARCH_STEPS, MAX_SEEDS, MAX_SUBDIVISION_DEPTH, NURBS_FIT_TOL,
    SsiOutcome, intersect_nurbs,
};
/// Testhaken und Zähler der Vollständigkeitsprüfung im Freiform-Schnittrechner (nur für Tests).
#[doc(hidden)]
pub use nurbs_ssi::{SsiSabotage, set_ssi_sabotage_for_tests, ssi_restarts_for_tests};
/// Höchstzahl Stützpunkte je Schleife der exakten Quadrikschnitte und Zähler der
/// Nullstellenpaare zwischen gleichsinnigen Proben (`hidden_root_pairs_for_tests`); beides nur
/// für Tests sichtbar.
#[doc(hidden)]
pub use quadric_pair::{MAX_EXACT_POINTS, hidden_root_pairs as hidden_root_pairs_for_tests};
pub use roots::{CurveSurface, Root, curve_surface_roots, seg_intersections};
pub use section::plane_cone_conic;
pub use section::{
    SectionError, SectionPartial, SectionPiece, section_by_plane, section_by_plane_partial,
    silhouette,
};
pub use seg::{Seg, reverse_loop};
pub use select::{Piece, Side, select_piece};
pub use sew::sew;
pub(crate) use split::seam_segments;
pub use split::{Region, node_frame_for_tests, order_at_node_for_tests, split_face};
pub use surfsurf::{SurfaceIntersection, intersect_surfaces, surface_label, surface_name};
pub use uv::{
    Containment, FaceAccel, FaceGeom, face_geom, face_polys, loop_points, oriented_area,
    point_in_face, point_in_face_at, points_to_uv, points_to_uv_indexed, winding, winding_at_with,
};
pub(crate) use uv::{on_face_boundary, winding_containment};

use crate::geometry::{Curve, Surface, curve_is_freeform};
use crate::topology::Solid;
use crate::validate::{NURBS_EDGE_TOL, validate_with};
use planora_i18n::tr;
use planora_math::{DVec3, Frame, Tolerance};
use std::sync::atomic::AtomicBool;

/// Exakter Schnitt zweier Zylinder mit nicht parallelen Achsen, dazu die größte Zahl
/// Stützpunkte einer Schleife. Nur für Tests; der Schnittweg nutzt die Rechnung über
/// `imprint::meeting`.
#[doc(hidden)]
pub fn cylinder_cylinder_for_tests(
    fa: &Frame,
    ra: f64,
    fb: &Frame,
    rb: f64,
    tol: &Tolerance,
) -> (SurfaceIntersection, usize) {
    quadric_pair::cylinder_cylinder_counted(fa, ra, fb, rb, tol)
}

/// Exakter Schnitt zweier Quadriken (Zylinder, Kegel, Kugel; `quadric_pair::quadric_quadric`),
/// dazu die größte Zahl Stützpunkte einer Schleife. Nur für Tests.
#[doc(hidden)]
pub fn quadric_quadric_for_tests(
    a: &Surface,
    b: &Surface,
    tol: &Tolerance,
) -> (SurfaceIntersection, usize) {
    quadric_pair::quadric_quadric_counted(a, b, tol)
}

/// Kreuzungspunkte der Kurven untereinander (`quadric_pair::curve_crossings`). Nur für Tests;
/// im Schnittweg werden sie über `quadric_pair::pair_crossings` zu Haltepunkten.
#[doc(hidden)]
pub fn curve_crossings_for_tests(cs: &[Curve], tol: &Tolerance) -> Vec<DVec3> {
    quadric_pair::curve_crossings(cs, tol)
}

/// Haltepunkte der Kurven eines Quadrikpaars (`quadric_pair::pair_crossings`: Kreuzungen,
/// gemeinsame Anfangspunkte, Knick am Anfang einer Schleife wie an einer Kegelspitze). Nur für
/// Tests.
#[doc(hidden)]
pub fn pair_crossings_for_tests(cs: &[Curve], tol: &Tolerance) -> Vec<DVec3> {
    quadric_pair::pair_crossings(cs, tol)
}

/// Längentoleranz für Knoten, Teilungen und das Verschweißen von Ecken, sobald Freiformkurven
/// oder -flächen beteiligt sind. Schnittkurven des numerischen Rechners liegen nur bis
/// `0,8 · NURBS_FIT_TOL` auf beiden Flächen; ihr Haltepunkt auf einer Randkante (etwa der Naht)
/// kann deshalb bis etwa `√2 · 0,8 · NURBS_FIT_TOL ≈ 1,1e-5` neben dem exakten Kantenpunkt liegen.
/// Die doppelte Kantentoleranz deckt das mit Abstand ab und ist klein gegen jedes Bauteilmaß.
pub const NURBS_NODE_TOL: f64 = 2.0 * NURBS_EDGE_TOL;

/// Toleranz für Pipeline-Schritte mit Freiformbeteiligung: `tol.linear` mindestens
/// [`NURBS_NODE_TOL`]; ohne Freiformbeteiligung unverändert `tol` (analytische Wege bitgleich).
pub(crate) fn pipeline_tol(tol: &Tolerance, freeform: bool) -> Tolerance {
    if freeform {
        Tolerance {
            linear: tol.linear.max(NURBS_NODE_TOL),
            angular: tol.angular,
        }
    } else {
        *tol
    }
}

/// Ist an dieser Fläche eine Freiformfläche oder -kurve beteiligt (Fläche oder eine Randkante)?
pub(crate) fn face_is_freeform(g: &FaceGeom) -> bool {
    matches!(g.surface, Surface::Nurbs(_)) || g.loops.iter().flatten().any(seg_is_freeform)
}

pub(crate) fn seg_is_freeform(s: &Seg) -> bool {
    curve_is_freeform(&s.curve)
}

/// Liegen `t0` und `t1` im Parameterbereich einer Freiformkurve? Bei geschlossenen Kurven darf
/// ein Stück über die Naht reichen (höchstens eine Periode jenseits des Bereichs). Andere Kurven
/// haben keinen festen Bereich.
fn nurbs_params_ok(c: &Curve, t0: f64, t1: f64) -> bool {
    let Some((a, b)) = c.domain() else {
        return true;
    };
    let slack = c.period().unwrap_or(0.0);
    [t0, t1].iter().all(|t| (a - slack..=b + slack).contains(t))
}

/// Eingangsprüfung: nicht leer, alle Zahlen endlich, Freiformkanten im Parameterbereich, danach
/// der Validator.
fn check_input(s: &Solid, tol: &Tolerance) -> Result<(), String> {
    if s.faces.is_empty() {
        return Err(tr!("kernel-boolean-empty-body"));
    }
    let finite3 = |p: DVec3| p.is_finite();
    let frame_ok = |f: &Frame| finite3(f.origin) && finite3(f.x) && finite3(f.y) && finite3(f.z);
    if s.vertices.iter().any(|(_, v)| !finite3(v.point)) {
        return Err(tr!("kernel-boolean-vertex-invalid"));
    }
    for (_, e) in s.edges.iter() {
        let curve_ok = match &e.curve {
            Curve::Line { origin, dir } => finite3(*origin) && finite3(*dir),
            Curve::Circle { frame, radius } => frame_ok(frame) && radius.is_finite(),
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => frame_ok(frame) && major.is_finite() && minor.is_finite(),
            // Endlich durch den geprüften Konstruktor.
            Curve::Nurbs(_) => true,
        };
        if !(curve_ok && e.t0.is_finite() && e.t1.is_finite()) {
            return Err(tr!("kernel-boolean-edge-invalid"));
        }
        if !nurbs_params_ok(&e.curve, e.t0, e.t1) {
            return Err(tr!("kernel-boolean-edge-outside-params"));
        }
    }
    validate_with(s, tol).map_err(|e| e.to_string())?;
    Ok(())
}

/// Boolesche Operation `a op b`. Das Ergebnis besteht immer den Validator; sonst ein benannter Fehler.
/// Mit Freiformflächen gilt die Arbeitsgrenze [`evaluation_limit`].
pub fn boolean(a: &Solid, b: &Solid, op: BoolOp, tol: &Tolerance) -> Result<Solid, BooleanError> {
    boolean_limited(a, b, op, tol, limit_for(a, b))
}

/// Wie [`boolean`], mit eigener Arbeitsgrenze für Operationen mit Freiformflächen: Nach mehr als
/// `max_evaluations` NURBS-Auswertungen endet die Operation mit
/// `TooExpensive` (deterministisch, siehe `budget`). Rein analytische
/// Operationen kennen keine Grenze (unverändert).
pub fn boolean_limited(
    a: &Solid,
    b: &Solid,
    op: BoolOp,
    tol: &Tolerance,
    max_evaluations: u64,
) -> Result<Solid, BooleanError> {
    run(a, b, op, tol, max_evaluations, None)
}

/// So viel mehr als üblich darf ein Zuschnitt modellierter Gänge kosten ([`boolean_patient`]).
const PATIENCE: u64 = 8;

/// Wie [`boolean_cancellable`], mit [`PATIENCE`]-facher Arbeitsgrenze: für Schritte, die im Hintergrund
/// rechnen und bei denen viele kleine Flächen an vielen Gängen liegen.
pub(crate) fn boolean_patient(
    a: &Solid,
    b: &Solid,
    op: BoolOp,
    tol: &Tolerance,
    cancel: &AtomicBool,
) -> Result<Solid, BooleanError> {
    let limit = limit_for(a, b).saturating_mul(PATIENCE);
    run(a, b, op, tol, limit, Some(cancel))
}

/// Wie [`boolean`], aber abbrechbar: Ist `cancel` `true` (vor dem Start oder währenddessen, etwa
/// von einem anderen Thread gesetzt), endet die Operation an der nächsten Prüfstelle mit
/// `Cancelled`. Die Arbeitsgrenze [`evaluation_limit`] gilt wie bei [`boolean`].
pub fn boolean_cancellable(
    a: &Solid,
    b: &Solid,
    op: BoolOp,
    tol: &Tolerance,
    cancel: &AtomicBool,
) -> Result<Solid, BooleanError> {
    run(a, b, op, tol, limit_for(a, b), Some(cancel))
}

/// Arbeitsgrenze nach der Zahl der Freiformflächen beider Körper.
fn limit_for(a: &Solid, b: &Solid) -> u64 {
    let freeform = |s: &Solid| {
        s.faces
            .iter()
            .filter(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
            .count()
    };
    evaluation_limit(freeform(a) + freeform(b))
}

/// Gemeinsamer Ablauf von `boolean_limited` und `boolean_cancellable`; was an sehr flachen Körpern
/// scheitert, geht noch einmal durch den gestreckten Raum ([`flat`]).
fn run(
    a: &Solid,
    b: &Solid,
    op: BoolOp,
    tol: &Tolerance,
    max_evaluations: u64,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, BooleanError> {
    let mut found = run_once(a, b, op, tol, max_evaluations, cancel);
    if matches!(found, Err(BooleanError::ResultInvalid(_))) {
        // Liegt eine Naht genau auf der Berührlinie zweier runder Wände, stört nur sie.
        let seams = seam_turn::turned(b, a, tol)
            .map(|b| run_once(a, &b, op, tol, max_evaluations, cancel))
            .or_else(|| {
                let a = seam_turn::turned(a, b, tol)?;
                Some(run_once(&a, b, op, tol, max_evaluations, cancel))
            });
        if let Some(Ok(solid)) = seams {
            found = Ok(solid);
        }
    }
    match &found {
        Err(e) if flat::may_help(e) => {
            let again = |a: &Solid, b: &Solid| run_once(a, b, op, tol, max_evaluations, cancel);
            flat::rounder(a, b, tol, &again).unwrap_or(found)
        }
        _ => found,
    }
}

fn run_once(
    a: &Solid,
    b: &Solid,
    op: BoolOp,
    tol: &Tolerance,
    max_evaluations: u64,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, BooleanError> {
    check_input(a, tol)
        .map_err(|e| BooleanError::InvalidInput(tr!("kernel-boolean-body-a", e = e)))?;
    check_input(b, tol)
        .map_err(|e| BooleanError::InvalidInput(tr!("kernel-boolean-body-b", e = e)))?;

    let freeform = has_freeform(a) || has_freeform(b);
    // Die Arbeitsgrenze gilt nur mit Freiformflächen; das Abbruchflag immer.
    let _scope = (freeform || cancel.is_some())
        .then(|| budget::Scope::start(freeform.then_some(max_evaluations), cancel));
    // Kern-Tempo Task 9: Mit Abkürzungen rechnen Einprägen und Lagebestimmung parallel (mit
    // demselben Ergebnis, siehe `imprint::imprint_in` und `classify_side_parallel`). Die
    // Arbeits-Threads tragen das Abbruchflag sowie Sprache, Einheit und Abkürzungen des Aufrufers
    // (`budget::ScopeHandle`); ihr Aufwand zählt danach hier in serieller Reihenfolge gegen die
    // Grenze (`budget::Effort::settle`).
    let par = (compare::shortcuts() && budget::parallel_allowed()).then(|| match &_scope {
        Some(scope) => scope.fork(),
        None => budget::ScopeHandle::detached(),
    });
    // Ein schon gesetztes Flag überspringt so das ganze Einprägen (imprint).
    budget::check()?;
    let imprint::Imprinted {
        work_a,
        work_b,
        accel_a,
        accel_b,
    } = imprint::imprint_in(a, b, tol, par.clone())?;
    budget::check()?;
    let faces_a = solid_faces(a);
    let faces_b = solid_faces(b);
    // Hüllquader beider Körper aus den Quadern ihrer Flächen: Eine Fläche, deren Quader den des
    // anderen Körpers nicht trifft, liegt ganz außerhalb von ihm (und nicht auf ihm). Ihre Stücke
    // brauchen keine Lagebestimmung; das Ergebnis ist dasselbe, nur ohne Innenpunkt und Strahlen.
    let box_a = solid_box(&work_a);
    let box_b = solid_box(&work_b);
    // Gleiche Reihenfolge wie `solid_faces` (beide über `solid.faces`); die Hilfen des
    // Einprägens gelten für dieselben Flächen und werden weiterverwendet.
    let pre_a =
        classify::Prefilter::with_accel(&faces_a, work_a.iter().map(|w| w.bbox).collect(), accel_a);
    let pre_b =
        classify::Prefilter::with_accel(&faces_b, work_b.iter().map(|w| w.bbox).collect(), accel_b);

    let mut pieces: Vec<Piece> = Vec::new();
    // Gemeinsames Volumen: ein Stück im Inneren des anderen oder auf einer gleich gerichteten
    // Fläche (die Körper liegen dort auf derselben Seite). Fehlt beides, berühren sie sich nur.
    let mut shared_volume = false;
    for (side, solid, works, other, other_box, other_pre) in [
        (Side::A, a, &work_a, &faces_b, box_b, &pre_b),
        (Side::B, b, &work_b, &faces_a, box_a, &pre_a),
    ] {
        // Lage über Kanten weitergeben (nur ohne Freiform und mit Abkürzungen, sonst lauter
        // `None`): Flächen einer Gruppe haben beweisbar dieselbe Lage (siehe
        // `propagate::shared_class_groups`). Je Gruppe gilt die Lage, die beim ersten Bestimmen
        // in der Gruppe herauskam; das ist der Vertreter (kleinster Index, kommt zuerst dran).
        let groups = propagate::class_groups(freeform, solid, works, other_pre);
        if let Some(handle) = &par {
            let side_ctx = SideCtx {
                op,
                side,
                works,
                other,
                other_box,
                other_pre,
                groups: &groups,
                tol,
            };
            classify_side_parallel(handle, &side_ctx, &mut pieces, &mut shared_volume)?;
            continue;
        }
        let mut shared: Vec<Option<Class>> = vec![None; works.len()];
        for (i, w) in works.iter().enumerate() {
            let far = !imprint::overlaps(&w.bbox, &other_box);
            for region in split_face(&w.geom, &w.sections, tol)? {
                budget::check()?;
                let class = if far {
                    Class::Outside
                } else if let Some(c) = groups[i].and_then(|r| shared[r]) {
                    c
                } else {
                    let c = classify::classify_region_in(
                        &w.geom,
                        &region,
                        other,
                        Some(other_pre),
                        tol,
                    )?;
                    if let Some(r) = groups[i] {
                        shared[r].get_or_insert(c);
                    }
                    c
                };
                shared_volume |= matches!(class, Class::Inside | Class::OnSame);
                if let Some(mut p) = select_piece(op, side, class, &w.geom, region) {
                    p.source = Some((side, i));
                    pieces.push(p);
                }
            }
        }
    }
    // Wie Fusion: Ein Werkzeug, das den Körper nur berührt (kein gemeinsames Inneres), zieht
    // nichts ab; der Körper bleibt unverändert (ohne Teilungen an der Berührstelle).
    if op == BoolOp::Difference && !shared_volume {
        return Ok(a.clone());
    }
    if pieces.is_empty() {
        return Err(BooleanError::EmptyResult);
    }
    budget::check()?;
    let sources: Vec<Option<(Side, usize)>> = pieces.iter().map(|p| p.source).collect();
    let mut solid = sew(pieces, tol)?;
    // Wie Fusion: Hälften einer Fläche, die eine Berührkante der Eingänge trennte, werden wieder
    // eine Fläche, wenn an der Kante kein anderer Körper mehr anliegt.
    if let Some(merged) = remerge::merge_contact_splits(&solid, &sources, [a, b])
        && validate_with(&merged, tol).is_ok()
    {
        solid = merged;
    }
    validate_with(&solid, tol).map_err(|e| BooleanError::ResultInvalid(e.to_string()))?;
    if freeform {
        check_freeform_result(&solid, tol)?;
    }
    Ok(solid)
}

/// Eine Seite der Lagebestimmung in `run` (Flächen eines Körpers gegen den anderen).
struct SideCtx<'s> {
    op: BoolOp,
    side: Side,
    works: &'s [FaceWork],
    other: &'s [uv::FaceGeom],
    other_box: (DVec3, DVec3),
    other_pre: &'s classify::Prefilter,
    /// Gruppen der Weitergabe (`propagate::class_groups`).
    groups: &'s [Option<usize>],
    tol: &'s Tolerance,
}

/// Ergebnis des Zerlegens einer Fläche im Arbeits-Thread: die Stücke und, falls eine Prüfstelle
/// vor Stück `k` angeschlagen hat, `k` mit der Meldung.
type SplitDone = Result<(Vec<Region>, Option<(usize, BooleanError)>), BooleanError>;

/// Lagebestimmung einer Seite parallel (Kern-Tempo Task 9), mit demselben Ergebnis wie die
/// serielle Schleife in `run`:
///
/// 1. Zerlegen (`split_face`) und die Prüfstellen je Stück parallel je Fläche.
/// 2. Seriell festlegen, welche Stücke der serielle Weg einordnen würde: alle nicht fernen bis
///    zur ersten Meldung aus 1. (in serieller Reihenfolge); in einer Gruppe der Weitergabe nur
///    das erste nicht ferne Stück (seriell übernehmen alle späteren dessen Lage).
/// 3. Diese Stücke parallel einordnen.
/// 4. Seriell in Reihenfolge (Fläche, Stück) zusammenführen: Meldungen in dieser Reihenfolge
///    (die erste gewinnt, wie seriell), Weitergabe, `shared_volume`, Auswahl der Stücke.
///
/// Mit einer Grenze laufen die Schritte für kleine Gruppen von Flächen nacheinander
/// ([`budget::ScopeHandle::chunk`]). Ergebnis, Meldung und NURBS-Auswertungen sind wie seriell, auch
/// die Grenze fällt an derselben Stelle auf ([`budget::Effort::settle`]). Die Zahl der Prüfstellen
/// kann abweichen, wenn die Operation mit einer Meldung endet: Die Prüfstellen aller Stücke einer
/// Fläche zählen schon beim Zerlegen.
fn classify_side_parallel(
    handle: &budget::ScopeHandle<'_>,
    c: &SideCtx<'_>,
    pieces: &mut Vec<Piece>,
    shared_volume: &mut bool,
) -> Result<(), BooleanError> {
    let faces: Vec<usize> = (0..c.works.len()).collect();
    let far: Vec<bool> = c
        .works
        .iter()
        .map(|w| !imprint::overlaps(&w.bbox, &c.other_box))
        .collect();
    let mut groups = Groups {
        claimed: vec![false; c.works.len()],
        class: vec![None; c.works.len()],
    };
    for chunk in faces.chunks(handle.chunk(faces.len())) {
        classify_faces_parallel(handle, c, chunk, &far, &mut groups, pieces, shared_volume)?;
    }
    Ok(())
}

/// Weitergabe der Lage in [`classify_side_parallel`], je Gruppe (Nummer des Vertreters).
struct Groups {
    /// Das erste Stück der Gruppe wird schon eingeordnet.
    claimed: Vec<bool>,
    /// Seine Lage.
    class: Vec<Option<Class>>,
}

/// Die Schritte 1 bis 4 von [`classify_side_parallel`] für die Flächen `faces` (aufsteigend).
fn classify_faces_parallel(
    handle: &budget::ScopeHandle<'_>,
    c: &SideCtx<'_>,
    faces: &[usize],
    far: &[bool],
    groups: &mut Groups,
    pieces: &mut Vec<Piece>,
    shared_volume: &mut bool,
) -> Result<(), BooleanError> {
    let tol = c.tol;
    // 1. Zerlegen.
    let split: Vec<(SplitDone, budget::Effort)> = budget::par_run(handle, faces, |&i| {
        let w = &c.works[i];
        let regions = split_face(&w.geom, &w.sections, tol)?;
        let stop = (0..regions.len()).find_map(|k| budget::check().err().map(|e| (k, e)));
        Ok((regions, stop))
    });
    // 2. Was der serielle Weg einordnen würde (bis zur ersten Meldung aus 1.). `at`: Stelle der
    //    Fläche in `faces`.
    let mut jobs: Vec<(usize, usize)> = Vec::new();
    'faces: for (at, (done, _)) in split.iter().enumerate() {
        let i = faces[at];
        let Ok((regions, stop)) = done else {
            break;
        };
        for k in 0..regions.len() {
            if matches!(stop, Some((s, _)) if *s == k) {
                break 'faces;
            }
            if far[i] {
                continue;
            }
            match c.groups[i] {
                Some(r) if groups.claimed[r] => {}
                Some(r) => {
                    groups.claimed[r] = true;
                    jobs.push((at, k));
                }
                None => jobs.push((at, k)),
            }
        }
    }
    // 3. Einordnen.
    let classes = {
        let regions_of = |at: usize| match &split[at].0 {
            Ok((regions, _)) => regions,
            Err(_) => unreachable!("jobs only exist before the first error"),
        };
        budget::par_run(handle, &jobs, |&(at, k)| {
            classify::classify_region_in(
                &c.works[faces[at]].geom,
                &regions_of(at)[k],
                c.other,
                Some(c.other_pre),
                tol,
            )
        })
    };
    // 4. Zusammenführen in serieller Reihenfolge.
    let mut classes = jobs.iter().zip(classes).peekable();
    for (at, (done, effort)) in split.into_iter().enumerate() {
        let i = faces[at];
        let w = &c.works[i];
        effort.settle()?;
        let (regions, mut stop) = done?;
        for (k, region) in regions.into_iter().enumerate() {
            if let Some((_, e)) = stop.take_if(|(s, _)| *s == k) {
                return Err(e);
            }
            // Die Prüfstelle vor diesem Stück ist in 1. gezählt; die Grenze gilt aber erst nach dem
            // Einordnen der Stücke davor.
            budget::check_limit()?;
            let class = if far[i] {
                Class::Outside
            } else if let Some((_, (r, effort))) = classes.next_if(|(job, _)| **job == (at, k)) {
                effort.settle()?;
                let class = r?;
                if let Some(g) = c.groups[i] {
                    groups.class[g].get_or_insert(class);
                }
                class
            } else {
                // Mitglied einer Gruppe, deren erstes Stück schon eingeordnet ist.
                let g = c.groups[i].expect("without a group every piece is classified");
                groups.class[g].expect("the first piece of the group came earlier")
            };
            *shared_volume |= matches!(class, Class::Inside | Class::OnSame);
            if let Some(mut p) = select_piece(c.op, c.side, class, &w.geom, region) {
                p.source = Some((c.side, i));
                pieces.push(p);
            }
        }
    }
    Ok(())
}

/// Hüllquader aller Flächenquader (leer: umgekehrter Quader, trifft nichts).
fn solid_box(works: &[FaceWork]) -> (DVec3, DVec3) {
    works.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), w| (lo.min(w.bbox.0), hi.max(w.bbox.1)),
    )
}

/// Hat der Körper eine Freiformfläche oder -kante?
fn has_freeform(s: &Solid) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        || s.edges.iter().any(|(_, e)| curve_is_freeform(&e.curve))
}

/// Zahl der Abschnitte, an deren Grenzen [`check_freeform_result`] jede Kante prüft.
const RESULT_CHECK_SECTIONS: usize = 8;

/// Meldung, wenn das vernähte Ergebnis einer Operation mit Freiformflächen eine Kante neben ihrer
/// Fläche oder neben ihren Ecken hat.
pub(crate) fn thin_feature() -> String {
    tr!("kernel-thin-feature")
}

/// `x ≤ limit`; NaN ist nie innerhalb. Eigene Funktion, weil die Prüfungen „nicht innerhalb“
/// brauchen und clippy `!(x <= limit)` (gewollt: NaN zählt als außerhalb) ablehnt.
fn within(x: f64, limit: f64) -> bool {
    x <= limit
}

/// Analytische Kanten auf analytischen Flächen: erlaubter Abstand in Vielfachen von `tol.linear`.
/// Analytische Kurven auf analytischen Flächen sind exakt; liegt eine Kante weiter daneben, hat
/// das Verschweißen mit der Knotentoleranz ein dünneres Gebilde zusammengelegt. Mit dem Faktor 4
/// (wie die Mittenprobe der analytischen Pipeline) blieb ein Deckel 1,5e-6 bis 3,9e-6 unter einer
/// Mantelkante ein „gültiger“ Körper, dessen Netz nicht schließt.
const ANALYTIC_EDGE_FACTOR: f64 = 1.0;

/// Geometrische Prüfung des Ergebnisses, wenn Freiformflächen beteiligt sind, zusätzlich zu
/// `validate` (das Kanten mit Freiformbeteiligung schon mit [`NURBS_EDGE_TOL`] prüft): Analytische
/// Kanten auf analytischen Flächen liegen an `RESULT_CHECK_SECTIONS + 1` Stellen höchstens
/// `ANALYTIC_EDGE_FACTOR · tol.linear` (= `tol.linear`) neben jeder Fläche, die sie benutzt (exakte Kurven), und
/// die Kurvenenden jeder Kante liegen höchstens [`NURBS_NODE_TOL`] neben ihren Ecken. Pipeline
/// und Verschweißen arbeiten mit der weiteren Knotentoleranz; ein Gebilde dünner als diese (etwa
/// ein Deckel 1e-5 unter einer Mantelkante) würde sonst still zu einer Fläche verschmolzen, deren
/// Kanten neben ihr liegen. Rein analytische Operationen laufen nicht hierüber (unverändert).
pub(crate) fn check_freeform_result(s: &Solid, tol: &Tolerance) -> Result<(), BooleanError> {
    let limit = ANALYTIC_EDGE_FACTOR * tol.linear;
    let fail = || BooleanError::FreeformLimit(thin_feature());
    for (_, e) in s.edges.iter() {
        let (p0, p1) = (e.curve.point(e.t0), e.curve.point(e.t1));
        if !within(p0.distance(s.vertices[e.start].point), NURBS_NODE_TOL)
            || !within(p1.distance(s.vertices[e.end].point), NURBS_NODE_TOL)
        {
            return Err(fail());
        }
    }
    for (_, face) in s.faces.iter() {
        for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
            for he in &lp.half_edges {
                let e = &s.edges[he.edge];
                // Kanten mit Freiformbeteiligung hat `validate` schon so geprüft.
                if curve_is_freeform(&e.curve) || matches!(face.surface, Surface::Nurbs(_)) {
                    continue;
                }
                let off = (0..=RESULT_CHECK_SECTIONS).any(|k| {
                    let t = e.t0 + (e.t1 - e.t0) * k as f64 / RESULT_CHECK_SECTIONS as f64;
                    // auch NaN gilt als „neben der Fläche“
                    !within(face.surface.implicit(e.curve.point(t)).abs(), limit)
                });
                if off {
                    return Err(fail());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_math::TAU;
    use planora_math::nurbs::NurbsCurve;

    /// Kern-Tempo Task 9: Meldungstexte aus den Arbeits-Threads der parallelen Lagebestimmung
    /// stehen in der Sprache des Aufrufers (`with_lang`), wie seriell.
    #[test]
    fn meldung_aus_arbeits_threads_in_sprache_des_aufrufers() {
        use crate::primitives::make_box;
        use planora_i18n::{english, german, with_lang};
        let tol = Tolerance::default();
        let a = make_box(DVec3::splat(10.0), &tol).unwrap();
        let b = make_box(DVec3::splat(4.0), &tol).unwrap();
        let (mut work_a, work_b) = imprint(&a, &b, &tol).unwrap();
        // Ein Schnittstück mit ungültigem Parameter: `split_face` meldet es mit Text.
        let mut kaputt = work_a[0].geom.loops[0][0].clone();
        kaputt.t1 = f64::NAN;
        work_a[0].sections.push(kaputt);
        let faces_b = solid_faces(&b);
        let pre_b = classify::Prefilter::new(&faces_b, work_b.iter().map(|w| w.bbox).collect());
        let groups = vec![None; work_a.len()];
        let ctx = SideCtx {
            op: BoolOp::Difference,
            side: Side::A,
            works: &work_a,
            other: &faces_b,
            other_box: solid_box(&work_b),
            other_pre: &pre_b,
            groups: &groups,
            tol: &tol,
        };
        let seriell = |lang| {
            with_lang(&lang, || {
                split_face(&work_a[0].geom, &work_a[0].sections, &tol)
                    .unwrap_err()
                    .to_string()
            })
        };
        let (en, de) = (seriell(english()), seriell(german()));
        assert_ne!(en, de);
        for (lang, soll) in [(english(), &en), (german(), &de)] {
            let parallel = with_lang(&lang, || {
                let handle = &budget::ScopeHandle::detached();
                let mut pieces = Vec::new();
                classify_side_parallel(handle, &ctx, &mut pieces, &mut false)
                    .unwrap_err()
                    .to_string()
            });
            assert_eq!(&parallel, soll);
        }
    }

    #[test]
    fn nurbs_edges_must_stay_in_their_parameter_range() {
        let arc = Curve::nurbs(
            NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 0.0, 1.0).unwrap(),
        );
        assert!(nurbs_params_ok(&arc, 0.0, 1.0));
        assert!(nurbs_params_ok(&arc, 0.7, 0.2));
        assert!(!nurbs_params_ok(&arc, 0.0, 1.5));
        assert!(!nurbs_params_ok(&arc, -0.1, 0.5));
        // geschlossen: ein Stück darf über die Naht reichen, aber nicht beliebig weit
        let circle = Curve::nurbs(
            NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 0.0, TAU).unwrap(),
        );
        assert!(nurbs_params_ok(&circle, 0.8, 1.3));
        assert!(!nurbs_params_ok(&circle, 0.0, 2.5));
        // analytische Kurven haben keinen festen Bereich
        let line = Curve::Line {
            origin: DVec3::ZERO,
            dir: DVec3::X,
        };
        assert!(nurbs_params_ok(&line, -1e6, 1e6));
    }
}
