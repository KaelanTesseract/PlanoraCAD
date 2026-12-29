//! Fenster „Messen“ (Fusion: Prüfen → Messen; Teilprojekt 10a, Spec §5, §6, §8.4, §12.8).
//!
//! Zwei Auswahlfelder wie bei den Konstruktionsebenen: Ein Klick in die Ansicht füllt das aktive
//! Feld ([`MeasurePick::clicked`]), der erste Auswahl 1, der nächste Auswahl 2, jeder weitere
//! ersetzt Auswahl 2. Die Werte rechnen Hintergrund-Aufträge ([`Job`]) auf Kopien nur der
//! gewählten Elemente: die Einzelwerte je Auswahl einmal (neu nur, wenn sich ihr Element ändert),
//! die Werte des Paars bei jeder Änderung einer der beiden Auswahlen neu (der alte Auftrag wird
//! verworfen, sein Ergebnis bleibt bis zum neuen stehen). Ein neuer Dokumentstand prüft die
//! Auswahl neu; gerechnet wird nur, wenn sich dabei ein Element geändert hat. Verschwindet ein
//! gewähltes Element (Neuberechnung, Rückgängig), wird nur diese Auswahl geleert. Messen ändert
//! das Dokument nie und legt keinen Rückgängig-Schritt an.

use crate::dialog::{Dialog, DialogSize};
use crate::jobs::{Job, Poll};
use crate::measure_format::{SecondaryUnit, ValueKind, copy_text, value_text};
use crate::measure_overlay::{ArcMark, MeasureView, angle_arc};
use crate::measure_target::{
    MeasureFilter, MeasureTarget, PointOrigin, SketchSource, SnapKind, SnapOn, resolve,
};
use crate::state::{AppState, IncludePick};
use crate::workspace::Workspace;
use planora_feature::BodyRef;
use planora_i18n::{fmt_num, tr};
use planora_kernel::{Curve, Solid};
use planora_math::DVec3;
use planora_measure::{
    Center, Closest, Element, MeasureError, SectionContour, angle, center, circle_pair, closest,
    curve_length, direction, edge_circle, edge_length, face_area, face_circle, face_radius,
    full_turn, has_direction, loop_length, mesh_area, profile_area, profile_is_planar,
    profile_length, warm,
};
use planora_project::config::{Config, MAX_MEASURE_PRECISION, MeasureConfig};
use planora_render::{EdgeRef, FaceRef, Pick};
use std::sync::{Arc, Mutex};

/// Wie lange der Hinweis „Kopiert“ neben einem Wert steht (Sekunden).
const COPIED_SECONDS: f64 = 2.0;
/// So viele Auftragsenden hält das Testprotokoll ([`MeasureDialog::job_log`]), die ältesten
/// fallen heraus.
const JOB_LOG_MAX: usize = 64;

/// Zustand des offenen Fensters „Messen“, den die Ansicht sieht.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasurePick {
    /// Auswahlfilter des Fensters.
    pub filter: MeasureFilter,
    /// Fangpunkte (nur beim Filter Fläche/Kante/Punkt).
    pub snap_on: bool,
    /// Was ein Klick an der Zeigerstelle wählen würde (Überlagerung, Task 7).
    pub hover: Option<MeasureTarget>,
    /// Der letzte Klick, den das Fenster noch nicht abgeholt hat.
    pub clicked: Option<MeasureTarget>,
}

/// Welcher Wert (für Anzeige, Kopieren und die Überlagerung in der Ansicht).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueId {
    X,
    Y,
    Z,
    Length,
    Radius,
    Diameter,
    Area,
    LoopLength,
    CenterX,
    CenterY,
    CenterZ,
    Distance,
    Angle,
    CenterDistance,
    Min,
    Max,
    Dx,
    Dy,
    Dz,
}

impl ValueId {
    /// Anzeigename in der Sprache der Oberfläche.
    pub fn label(self) -> String {
        match self {
            ValueId::X => tr!("measure-value-x"),
            ValueId::Y => tr!("measure-value-y"),
            ValueId::Z => tr!("measure-value-z"),
            ValueId::Length => tr!("measure-value-length"),
            ValueId::Radius => tr!("measure-value-radius"),
            ValueId::Diameter => tr!("measure-value-diameter"),
            ValueId::Area => tr!("measure-value-area"),
            ValueId::LoopLength => tr!("measure-value-loop-length"),
            ValueId::CenterX => tr!("measure-value-center-x"),
            ValueId::CenterY => tr!("measure-value-center-y"),
            ValueId::CenterZ => tr!("measure-value-center-z"),
            ValueId::Distance => tr!("measure-value-distance"),
            ValueId::Angle => tr!("measure-value-angle"),
            ValueId::CenterDistance => tr!("measure-value-center-distance"),
            ValueId::Min => tr!("measure-value-min"),
            ValueId::Max => tr!("measure-value-max"),
            ValueId::Dx => tr!("measure-value-dx"),
            ValueId::Dy => tr!("measure-value-dy"),
            ValueId::Dz => tr!("measure-value-dz"),
        }
    }

    /// Art des Werts (Einheit und Umrechnung).
    pub fn kind(self) -> ValueKind {
        match self {
            ValueId::X
            | ValueId::Y
            | ValueId::Z
            | ValueId::CenterX
            | ValueId::CenterY
            | ValueId::CenterZ
            | ValueId::Dx
            | ValueId::Dy
            | ValueId::Dz => ValueKind::Coord,
            ValueId::Area => ValueKind::Area,
            ValueId::Angle => ValueKind::Angle,
            _ => ValueKind::Length,
        }
    }
}

/// Warum ein Wert fehlt, mit eigenem Hinweis statt „nicht messbar“ (der Text wird erst beim
/// Zeichnen übersetzt).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueHint {
    /// Eine der Richtungen ist entartet (Länge 0 oder nicht endlich): kein Winkel (Z-10a-3).
    DirectionUndefined,
    /// Die Randkurven des Profils liegen nicht in einer Ebene: keine Fläche (P1-28).
    NotPlanar,
    /// Ein Profil hat keine Tiefe: Winkel (und ein nicht bestimmbarer Abstand) zu ihm zeigen den
    /// Hinweis statt still zu fehlen oder „nicht messbar“ (P1-33).
    NoDepth,
}

impl ValueHint {
    /// Angezeigter Hinweis in der aktuellen Sprache.
    pub fn text(self) -> String {
        match self {
            ValueHint::DirectionUndefined => tr!("measure-direction-undefined"),
            ValueHint::NotPlanar => tr!("measure-profile-not-planar"),
            ValueHint::NoDepth => tr!("measure-profile-no-depth"),
        }
    }
}

/// Ein gemessener Wert, intern in mm, mm² bzw. Bogenmaß. `mm` ist NaN, wenn der Wert sich nicht
/// messen ließ (eine Freiformfläche ließ sich nicht zerlegen): Anzeige „nicht messbar“, oder mit
/// `hint` der passende Hinweis. Die Beschriftung ist `id.label()`, übersetzt erst beim Zeichnen
/// (ein Sprachwechsel während einer Rechnung gilt sofort, P1-24).
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub id: ValueId,
    pub kind: ValueKind,
    pub mm: f64,
    pub hint: Option<ValueHint>,
}

impl Value {
    /// Wert `id` mit `mm` (mm, mm² bzw. Bogenmaß; NaN = nicht messbar).
    pub fn new(id: ValueId, mm: f64) -> Value {
        Value {
            id,
            kind: id.kind(),
            mm,
            hint: None,
        }
    }

    /// Wert `id`, der sich aus dem Grund `hint` nicht angeben lässt (`mm` = NaN).
    pub fn with_hint(id: ValueId, hint: ValueHint) -> Value {
        Value {
            hint: Some(hint),
            ..Value::new(id, f64::NAN)
        }
    }

    /// Ließ sich der Wert messen?
    pub fn measurable(&self) -> bool {
        self.mm.is_finite()
    }
}

/// Ergebnis einer Rechnung: Werte je Auswahl, Werte des Paars, kürzeste Strecke und Winkel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeasureResult {
    pub sel: [Vec<Value>; 2],
    pub pair: Vec<Value>,
    pub closest: Option<Closest>,
    pub angle: Option<f64>,
}

/// Ende eines Rechenauftrags (für die Tests: wurde ein verworfener Auftrag wirklich
/// abgebrochen?).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobEnd {
    pub generation: u64,
    pub cancelled: bool,
}

/// Was die Bedienung im Fenster in diesem Bild ausgelöst hat (die Inhalts-Closure kann je Bild
/// mehrmals laufen; die Liste wird an ihrem Anfang geleert).
#[derive(Clone, Debug, PartialEq)]
enum Action {
    Activate(usize),
    Copy {
        text: String,
        block: usize,
        id: ValueId,
    },
}

/// Ergebnis von [`MeasureDialog::refound`]: das Ziel im jetzigen Körper oder nicht eindeutig.
enum Refound {
    Target(MeasureTarget),
    Lost,
}

/// Gewähltes Element samt Körperquelle (zum Wiederfinden nach einer Neuberechnung, bei der sich
/// die Körperindizes verschieben können) und seinen Einzelwerten.
#[derive(Clone, Debug)]
struct Chosen {
    source: Option<BodyRef>,
    element: Element,
    /// Umriss des Elements für die Anzeige in der Ansicht (einmal beim Wählen gerechnet).
    paths: Arc<Vec<Vec<DVec3>>>,
    /// Einzelwerte (Spec §6), einmal je Element gerechnet; `None`, solange sie noch rechnen.
    values: Option<Vec<Value>>,
    /// Schnittziele (10c): die Kontur, aus der das Element stammt. Ist sie nicht mehr die des
    /// aktuellen Ergebnisses, fällt die Auswahl weg.
    section: Option<Arc<SectionContour>>,
    /// Körperstand des Messzeitpunkts: der geteilte exakte Körper ([`crate::state::Body::solid`]),
    /// aus dem das Element stammt (Flächen, Kanten, Körper, Eckpunkte und Fangpunkte auf einem
    /// Körper); `None` bei Netz-Körpern und Elementen ohne Körper. Nach einer Neuberechnung
    /// lässt sich damit der alte Körper mit dem neuen vergleichen, um Flächen und Kanten
    /// wiederzufinden (Task 8). Hält den alten Körper so lange fest wie die Auswahl.
    solid: Option<Arc<Solid>>,
}

impl Chosen {
    fn new(
        source: Option<BodyRef>,
        element: Element,
        paths: Vec<Vec<DVec3>>,
        solid: Option<Arc<Solid>>,
    ) -> Chosen {
        let paths = Arc::new(paths);
        Chosen {
            source,
            element,
            paths,
            values: None,
            section: None,
            solid,
        }
    }
}

/// Gleiches Element? Körper über dieselbe geteilte Kopie (`Arc`, solange sich die Körperliste
/// nicht ändert), alles andere über seine Werte.
fn same_element(a: &Element, b: &Element) -> bool {
    use Element as E;
    match (a, b) {
        (E::Point(p), E::Point(q)) => same_point(*p, *q),
        (E::Edge { solid: s, edge: e }, E::Edge { solid: t, edge: f }) => {
            e == f && Arc::ptr_eq(s, t)
        }
        (E::Face { solid: s, face: e }, E::Face { solid: t, face: f }) => {
            e == f && Arc::ptr_eq(s, t)
        }
        (E::Body { solid: s }, E::Body { solid: t }) => Arc::ptr_eq(s, t),
        (E::MeshBody { mesh: m }, E::MeshBody { mesh: n }) => Arc::ptr_eq(m, n),
        (E::Plane { frame: f }, E::Plane { frame: g }) => f == g,
        (
            E::Curve { curve, t0, t1 },
            E::Curve {
                curve: c,
                t0: u0,
                t1: u1,
            },
        ) => t0 == u0 && t1 == u1 && same_curve(curve, c),
        (E::Profile { loops, frame }, E::Profile { loops: l, frame: f }) => {
            frame == f
                && loops.len() == l.len()
                && loops.iter().zip(l).all(|(a, b)| {
                    a.len() == b.len()
                        && a.iter().zip(b).all(|((c, t0, t1), (d, u0, u1))| {
                            t0 == u0 && t1 == u1 && same_curve(c, d)
                        })
                })
        }
        _ => false,
    }
}

/// Symbol des Knopfs „Auswahl neu“: ein eigenes gezeichnetes Neustart-Symbol (P1-2), nicht das
/// Wiederholen-Symbol.
pub fn restart_icon() -> crate::icons::IconSource {
    crate::icons::IconSource::Hand(crate::icons::HandIcon::RestartSelection)
}

/// Gleicher Punkt bis auf Rundungsrauschen (relativ zur Größe der Koordinaten): Ein Punkt, der
/// sich bei einer Neuberechnung nur in den letzten Stellen ändert, startet keine neue Rechnung
/// (P1-18).
pub fn same_point(a: DVec3, b: DVec3) -> bool {
    a.distance(b) <= 1e-9 * (1.0 + a.abs().max_element().max(b.abs().max_element()))
}

fn same_curve(a: &Curve, b: &Curve) -> bool {
    match (a, b) {
        (Curve::Line { origin: o, dir: d }, Curve::Line { origin: p, dir: e }) => o == p && d == e,
        (
            Curve::Circle {
                frame: f,
                radius: r,
            },
            Curve::Circle {
                frame: g,
                radius: q,
            },
        ) => f == g && r == q,
        (
            Curve::Ellipse {
                frame: f,
                major: a1,
                minor: b1,
            },
            Curve::Ellipse {
                frame: g,
                major: a2,
                minor: b2,
            },
        ) => f == g && a1 == a2 && b1 == b2,
        (Curve::Nurbs(n), Curve::Nurbs(m)) => Arc::ptr_eq(n, m) || n == m,
        _ => false,
    }
}

/// Offenes Fenster „Messen“.
pub struct MeasureDialog {
    pub filter: MeasureFilter,
    pub precision: u8,
    pub secondary: Option<SecondaryUnit>,
    pub snap: bool,
    pub xyz_global: bool,
    pub sel: [Option<MeasureTarget>; 2],
    /// Feld, das den nächsten Klick bekommt.
    pub active: usize,
    /// Rechnung des Paars (Abstand, Winkel, Kreispaar).
    job: Option<Job<Option<MeasureResult>>>,
    /// Einzelwerte je Auswahl, solange sie rechnen.
    values_jobs: [Option<Job<Vec<Value>>>; 2],
    /// Letztes Ergebnis des Paars (bleibt stehen, bis das neue fertig ist) samt Winkelbogen.
    pair: Option<MeasureResult>,
    arc: Option<ArcMark>,
    /// Angezeigtes Ergebnis: Einzelwerte und letztes Paarergebnis.
    pub result: Option<MeasureResult>,
    /// Wert unter dem Zeiger (die Ansicht hebt ihn hervor, Task 7): Block (0, 1 = Auswahl,
    /// 2 = Paar) wird über [`MeasureDialog::hovered_block`] geliefert.
    pub hovered_value: Option<ValueId>,
    hovered_block: Option<usize>,
    chosen: [Option<Chosen>; 2],
    /// Die Auswahl wartet auf das volle Netz ihres Netz-Körpers, das im Hintergrund entsteht
    /// ([`crate::measure_target::MeasureBodies::is_pending`]): Sie bleibt stehen, gerechnet wird
    /// erst, wenn es fertig ist.
    /// Wert: die Quelle des Körpers (zum Wiederfinden, wenn sich die Körperindizes verschieben).
    waiting: [Option<BodyRef>; 2],
    /// Vorwärmen des Grobnetzes von Auswahl 1 (Spec §8.4: die erste Abstandsmessung wird schnell).
    warm: Option<Job<()>>,
    /// Dokumentstand, zu dem die Auswahl gehört (Instanz, Körperliste, Änderungszähler, Stand der
    /// offenen Skizze).
    stand: Stand,
    generation: u64,
    log: Arc<Mutex<Vec<JobEnd>>>,
    /// Zuletzt kopierter Wert (Block, Wert, Zeitpunkt) für den Hinweis „Kopiert“.
    copied: Option<(usize, ValueId, f64)>,
    config_changed: bool,
    /// Nur für die Tests: so lange wartet jeder Auftrag vor dem Rechnen (Abbruch bleibt möglich).
    job_delay: std::time::Duration,
    /// Umriss dessen, was unter dem Zeiger liegt und nicht die Szene hervorhebt (Körper, Ebene,
    /// Profil, Kurve einer fertigen Skizze), je Ziel und Dokumentstand einmal gerechnet.
    hover_paths: Option<HoverPaths>,
    /// Werkzeug der offenen Skizze im letzten Bild (Task 8): Wählt der Benutzer ein anderes
    /// (Taste), endet Messen wie in Fusion.
    sketch_tool: Option<crate::sketch_state::Tool>,
}

/// Instanz, Körperliste, Änderungszähler des Dokuments, Stand der offenen Skizze.
type Stand = (u64, u64, u64, Option<u64>, u64);

/// Umriss des Ziels unter dem Zeiger, gerechnet für dieses Ziel und diesen Stand.
type HoverPaths = (MeasureTarget, Stand, Arc<Vec<Vec<DVec3>>>);

/// Stand des Dokuments, zu dem Auswahl und Elemente gehören. Dazu der Stand der offenen Skizze
/// (Task 8), aber nur, wenn ein gewähltes Element zu ihr gehört (`sel`): Ihr Entwurf ändert sich,
/// ohne dass sich das Dokument ändert; eine Auswahl darin wird dann neu geprüft und neu
/// gerechnet. Andere Auswahlen prüft eine Skizzenänderung nicht neu.
fn stand(state: &AppState, sel: &[Option<MeasureTarget>; 2]) -> Stand {
    let in_sketch = sel.iter().flatten().any(in_open_sketch);
    (
        state.instance,
        state.bodies_revision,
        state.document.edit_count(),
        state
            .session_sketch()
            .filter(|_| in_sketch)
            .map(|sk| sk.revision()),
        // Ein Schwerpunktsymbol wandert, wenn die Hintergrundrechnung fertig wird.
        state.com_version,
    )
}

/// Gehört die Auswahl zur offenen Skizze (Kurve, Profil, Punkt oder Fangpunkt auf einer Kurve
/// der offenen Skizze)?
fn in_open_sketch(t: &MeasureTarget) -> bool {
    match t {
        MeasureTarget::Point {
            origin:
                Some(PointOrigin::Snap {
                    on: SnapOn::SketchCurve { sketch, .. },
                    ..
                }),
            ..
        } => *sketch == SketchSource::Open,
        MeasureTarget::SketchCurve { sketch, .. } | MeasureTarget::SketchProfile { sketch, .. } => {
            *sketch == SketchSource::Open
        }
        MeasureTarget::Point {
            origin: Some(PointOrigin::SketchPoint { sketch, .. }),
            ..
        } => *sketch == SketchSource::Open,
        _ => false,
    }
}

/// Entsteht das volle Netz des Netz-Körpers der Auswahl `t` noch im Hintergrund?
fn mesh_pending(state: &AppState, t: &MeasureTarget) -> bool {
    body_of(t).is_some_and(|b| {
        state.is_mesh(b)
            && state.measure_bodies.get(state, b).is_none()
            && state.measure_bodies.is_pending(b)
    })
}

/// Körperindex der Auswahl (Flächen, Kanten, Körper und Punkte auf einem Körper).
fn body_of(t: &MeasureTarget) -> Option<usize> {
    match t {
        MeasureTarget::Face(r) => Some(r.body),
        MeasureTarget::Edge(r) => Some(r.body),
        MeasureTarget::Body(i) => Some(*i),
        MeasureTarget::Point {
            origin: Some(o), ..
        } => match o {
            PointOrigin::Vertex { body, .. } => Some(*body),
            PointOrigin::Snap { on, .. } => body_of(&on.target()),
            PointOrigin::SketchPoint { .. } => None,
        },
        _ => None,
    }
}

/// Die Herkunft eines Punkts am Körper `old` im neuen Körper; `None`, wenn ihre Kante oder Fläche
/// dort nicht eindeutig zu finden ist.
pub fn refound_origin(old: &Solid, o: PointOrigin, new: &Solid) -> Option<PointOrigin> {
    use crate::measure_topo::{refind_edge_end, refind_face};
    Some(match o {
        PointOrigin::Vertex { body, edge, end } => {
            let (edge, end) = refind_edge_end(old, (edge, end), new)?;
            PointOrigin::Vertex { body, edge, end }
        }
        PointOrigin::Snap {
            on: SnapOn::Edge(r),
            kind,
            nth,
        } => {
            // `nth` nennt bei Endpunkten das Ende, sonst ist es 0.
            let (edge, end) = refind_edge_end(old, (r.edge, nth == 1), new)?;
            let nth = if kind == SnapKind::End {
                end.into()
            } else {
                nth
            };
            let on = SnapOn::Edge(EdgeRef { edge, ..r });
            PointOrigin::Snap { on, kind, nth }
        }
        PointOrigin::Snap {
            on: SnapOn::Face(r),
            kind,
            nth,
        } => {
            let face = refind_face(old, r.face, new)?;
            let on = SnapOn::Face(FaceRef { face, ..r });
            PointOrigin::Snap { on, kind, nth }
        }
        other => other,
    })
}

/// Körper eines Schnittziels (Kante oder Region der Schnittkontur).
fn section_body(t: &MeasureTarget) -> Option<usize> {
    match *t {
        MeasureTarget::SectionEdge { body, .. } | MeasureTarget::SectionRegion { body, .. } => {
            Some(body)
        }
        // Ein Fangpunkt einer Schnittkante gehört zu deren Kontur und fällt mit ihr weg.
        MeasureTarget::Point {
            origin: Some(PointOrigin::Snap { on, .. }),
            ..
        } => section_body(&on.target()),
        _ => None,
    }
}

/// Dieselbe Auswahl mit dem Körperindex `body`.
fn with_body(t: MeasureTarget, body: usize) -> MeasureTarget {
    let on_body = |on: SnapOn| match on {
        SnapOn::Edge(mut r) => {
            r.body = body;
            SnapOn::Edge(r)
        }
        SnapOn::Face(mut r) => {
            r.body = body;
            SnapOn::Face(r)
        }
        other => other,
    };
    match t {
        MeasureTarget::Face(mut r) => {
            r.body = body;
            MeasureTarget::Face(r)
        }
        MeasureTarget::Edge(mut r) => {
            r.body = body;
            MeasureTarget::Edge(r)
        }
        MeasureTarget::Body(_) => MeasureTarget::Body(body),
        MeasureTarget::Point {
            at,
            snap,
            origin: Some(o),
        } => {
            let o = match o {
                PointOrigin::Vertex { edge, end, .. } => PointOrigin::Vertex { body, edge, end },
                PointOrigin::Snap { on, kind, nth } => PointOrigin::Snap {
                    on: on_body(on),
                    kind,
                    nth,
                },
                other => other,
            };
            MeasureTarget::Point {
                at,
                snap,
                origin: Some(o),
            }
        }
        other => other,
    }
}

/// Kurzer Name der Auswahl im Feld.
pub fn target_label(t: &MeasureTarget) -> String {
    match t {
        MeasureTarget::Point { .. } => tr!("measure-target-point"),
        MeasureTarget::Edge(_) => tr!("measure-target-edge"),
        MeasureTarget::Face(_) => tr!("measure-target-face"),
        MeasureTarget::Body(_) => tr!("measure-target-body"),
        MeasureTarget::Plane(_) | MeasureTarget::UcsPlane(..) => tr!("measure-target-plane"),
        MeasureTarget::SketchCurve { .. } => tr!("measure-target-sketch-curve"),
        MeasureTarget::SketchProfile { .. } => tr!("measure-target-profile"),
        MeasureTarget::CenterOfMass(_) => tr!("measure-target-center-of-mass"),
        MeasureTarget::SectionEdge { .. } => tr!("measure-target-section-edge"),
        MeasureTarget::SectionRegion { .. } => tr!("measure-target-section-region"),
    }
}

/// Hervorhebung in der Ansicht für eine Auswahl (Flächen und Kanten über `Highlight`; alles
/// andere zeichnet die Überlagerung).
pub fn highlight(t: Option<MeasureTarget>) -> Option<Pick> {
    match t? {
        MeasureTarget::Face(r) => Some(Pick::Face(r)),
        MeasureTarget::Edge(r) => Some(Pick::Edge(r)),
        _ => None,
    }
}

fn coords(out: &mut Vec<Value>, ids: [ValueId; 3], p: DVec3) {
    for (id, v) in ids.into_iter().zip([p.x, p.y, p.z]) {
        out.push(Value::new(id, v));
    }
}

const POSITION: [ValueId; 3] = [ValueId::X, ValueId::Y, ValueId::Z];
const CENTER: [ValueId; 3] = [ValueId::CenterX, ValueId::CenterY, ValueId::CenterZ];

/// Werte einer Auswahl nach Spec §6 (Tabelle).
pub fn single_values(e: &Element) -> Vec<Value> {
    let mut out = Vec::new();
    match e {
        Element::Point(p) => coords(&mut out, POSITION, *p),
        Element::Edge { solid, edge } => {
            out.push(Value::new(ValueId::Length, edge_length(solid, *edge)));
            if let Some(c) = edge_circle(solid, *edge) {
                out.push(Value::new(ValueId::Radius, c.radius));
                out.push(Value::new(ValueId::Diameter, 2.0 * c.radius));
                if c.full {
                    coords(&mut out, CENTER, c.center);
                }
            }
        }
        Element::Curve { curve, t0, t1 } => {
            out.push(Value::new(ValueId::Length, curve_length(curve, *t0, *t1)));
            if let Curve::Circle { frame, radius } = curve {
                out.push(Value::new(ValueId::Radius, *radius));
                out.push(Value::new(ValueId::Diameter, 2.0 * radius));
                if full_turn(*t0, *t1) {
                    coords(&mut out, CENTER, frame.origin);
                }
            }
        }
        Element::Face { solid, face } => {
            // NaN (Zerlegung misslungen) bleibt NaN: „nicht messbar“.
            let area = face_area(solid, *face);
            let rim = loop_length(solid, *face);
            if let Some((r, _, _)) = face_radius(solid, *face) {
                out.push(Value::new(ValueId::Radius, r));
                out.push(Value::new(ValueId::Diameter, 2.0 * r));
                out.push(Value::new(ValueId::Area, area));
                out.push(Value::new(ValueId::LoopLength, rim));
            } else {
                out.push(Value::new(ValueId::Area, area));
                out.push(Value::new(ValueId::LoopLength, rim));
                if let Some(c) = face_circle(solid, *face) {
                    coords(&mut out, CENTER, c.center);
                }
            }
        }
        Element::Profile { loops, frame } => {
            // Nicht eben: Hinweis statt NaN (P1-28).
            out.push(if profile_is_planar(loops, frame) {
                Value::new(ValueId::Area, profile_area(loops, frame))
            } else {
                Value::with_hint(ValueId::Area, ValueHint::NotPlanar)
            });
            out.push(Value::new(ValueId::LoopLength, profile_length(loops)));
            if let Some((Center::Point(c), _)) = center(e) {
                coords(&mut out, CENTER, c);
            }
        }
        Element::MeshBody { mesh } => out.push(Value::new(ValueId::Area, mesh_area(mesh))),
        Element::Body { .. } | Element::Plane { .. } => {}
    }
    out
}

/// Die ganze Rechnung für zwei Auswahlen (Einzelwerte und Paar); `None`, wenn sie abgebrochen
/// wurde.
pub fn compute(els: &[Option<Element>; 2], cancel: &dyn Fn() -> bool) -> Option<MeasureResult> {
    let mut r = match els {
        [Some(a), Some(b)] => compute_pair(a, b, cancel)?,
        _ => MeasureResult::default(),
    };
    for (i, e) in els.iter().enumerate() {
        if let Some(e) = e {
            r.sel[i] = single_values(e);
        }
        if cancel() {
            return None;
        }
    }
    Some(r)
}

/// Werte des Paars: kürzester Abstand, Winkel, Kreispaar (`sel` bleibt leer); `None`, wenn die
/// Rechnung abgebrochen wurde.
pub fn compute_pair(a: &Element, b: &Element, cancel: &dyn Fn() -> bool) -> Option<MeasureResult> {
    let mut r = MeasureResult::default();
    match closest(a, b, cancel) {
        Ok(c) => {
            r.closest = Some(c);
            r.pair.push(Value::new(ValueId::Distance, c.distance));
        }
        Err(MeasureError::Cancelled) => return None,
        // Kein Abstand zu einem Profil: Hinweis „keine Tiefe“ (P1-33).
        Err(MeasureError::Unsupported) if is_profile(a) || is_profile(b) => r
            .pair
            .push(Value::with_hint(ValueId::Distance, ValueHint::NoDepth)),
        // Kein Abstand bestimmbar: die Zeile zeigt „nicht messbar“ (statt still zu fehlen).
        Err(MeasureError::Unsupported) => r.pair.push(Value::new(ValueId::Distance, f64::NAN)),
    }
    match (direction(a), direction(b)) {
        (Some(da), Some(db)) => {
            let w = angle(da, db);
            r.angle = Some(w);
            r.pair.push(Value::new(ValueId::Angle, w));
        }
        // Beide hätten eine Richtung, eine ist aber entartet: Hinweis statt 0°/90°/NaN (Z-10a-3).
        (da, db) if (da.is_some() || has_direction(a)) && (db.is_some() || has_direction(b)) => {
            r.pair.push(Value::with_hint(
                ValueId::Angle,
                ValueHint::DirectionUndefined,
            ));
        }
        // Ein Profil hat keine Tiefe und damit keine Richtung: Hinweis statt einer fehlenden
        // Winkelzeile, wenn die andere Auswahl eine Richtung hätte oder auch ein Profil ist
        // (P1-33).
        _ if (is_profile(a) && (has_direction(b) || is_profile(b)))
            || (is_profile(b) && has_direction(a)) =>
        {
            r.pair
                .push(Value::with_hint(ValueId::Angle, ValueHint::NoDepth));
        }
        _ => {}
    }
    if let (Some(ca), Some(cb)) = (center(a), center(b)) {
        let p = circle_pair(ca, cb);
        r.pair
            .push(Value::new(ValueId::CenterDistance, p.center_distance));
        // Gekreuzte Zylinder: die Kreisformel ist nur genähert, der genaue kürzeste Abstand
        // steht schon fest.
        let min = match r.closest {
            Some(c) if p.crossed => c.distance,
            _ => p.min,
        };
        r.pair.push(Value::new(ValueId::Min, min));
        r.pair.push(Value::new(ValueId::Max, p.max));
    }
    if cancel() {
        return None;
    }
    Some(r)
}

fn is_profile(e: &Element) -> bool {
    matches!(e, Element::Profile { .. })
}

/// ΔX, ΔY, ΔZ zwischen den Endpunkten der kürzesten Strecke stehen genau dann im Ergebnis,
/// wenn XYZ-Abstand „Global“ ist (`global`).
fn apply_xyz(r: &mut MeasureResult, global: bool) {
    r.pair
        .retain(|v| !matches!(v.id, ValueId::Dx | ValueId::Dy | ValueId::Dz));
    if global && let Some(c) = r.closest {
        let d = c.b - c.a;
        for (id, v) in [ValueId::Dx, ValueId::Dy, ValueId::Dz]
            .into_iter()
            .zip([d.x, d.y, d.z])
        {
            r.pair.push(Value::new(id, v));
        }
    }
}

/// Wartet `delay` (Testverzögerung), endet früher bei Abbruch.
fn wait(delay: std::time::Duration, cancel: &dyn Fn() -> bool) {
    let end = std::time::Instant::now() + delay;
    while std::time::Instant::now() < end && !cancel() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

impl MeasureDialog {
    /// Öffnet das Fenster mit den gemerkten Einstellungen `cfg`; die Ansicht wählt ab jetzt für
    /// das Fenster.
    pub fn open(state: &mut AppState, cfg: &MeasureConfig) -> Self {
        let d = MeasureDialog {
            filter: MeasureFilter::default(),
            precision: cfg.precision.min(MAX_MEASURE_PRECISION),
            secondary: cfg.secondary.as_deref().and_then(SecondaryUnit::from_id),
            snap: cfg.snap,
            xyz_global: cfg.xyz == "global",
            sel: [None, None],
            active: 0,
            job: None,
            values_jobs: [None, None],
            pair: None,
            arc: None,
            result: None,
            hovered_value: None,
            hovered_block: None,
            chosen: [None, None],
            waiting: [None, None],
            warm: None,
            stand: stand(state, &[None, None]),
            generation: 0,
            log: Arc::default(),
            copied: None,
            config_changed: false,
            hover_paths: None,
            job_delay: std::time::Duration::ZERO,
            sketch_tool: state.sketch_session.as_ref().map(|se| se.tool),
        };
        state.measure_pick = Some(d.pick());
        d
    }

    /// Das Fenster schließt: die Ansicht wählt wieder normal, die Körperkopien fürs Messen werden
    /// freigegeben.
    pub fn finish(state: &mut AppState) {
        state.measure_bodies.clear();
        planora_measure::release_cache();
        state.measure_pick = None;
        state.measure_view = None;
        state.set_dialog_marks(Vec::new());
        state.set_hover(None);
    }

    fn pick(&self) -> MeasurePick {
        MeasurePick {
            filter: self.filter,
            snap_on: self.snap && self.filter == MeasureFilter::FaceEdgeVertex,
            hover: None,
            clicked: None,
        }
    }

    /// Die gemerkten Einstellungen (Abschnitt `measure` in `config.json`).
    pub fn config(&self) -> MeasureConfig {
        MeasureConfig {
            precision: self.precision,
            secondary: self.secondary.map(|s| s.id().to_string()),
            snap: self.snap,
            xyz: if self.xyz_global { "global" } else { "none" }.to_string(),
        }
    }

    /// Geänderte Einstellungen seit dem letzten Abholen (zum sofortigen Speichern).
    pub fn take_config_change(&mut self) -> Option<MeasureConfig> {
        std::mem::take(&mut self.config_changed).then(|| self.config())
    }

    /// Rechnet gerade ein Auftrag (Paar oder Einzelwerte), oder wartet eine Auswahl auf das Netz
    /// ihres Netz-Körpers?
    pub fn busy(&self) -> bool {
        self.job.is_some()
            || self.values_jobs.iter().any(Option::is_some)
            || self.waiting.iter().any(Option::is_some)
    }

    /// Block des Werts unter dem Zeiger: 0 und 1 = Auswahl, 2 = Ergebnisse des Paars.
    pub fn hovered_block(&self) -> Option<usize> {
        self.hovered_block
    }

    /// Zahl der Neustarts (jede Änderung einer Auswahl); die Nummer des zuletzt gestarteten
    /// Paarauftrags.
    #[doc(hidden)]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Nur für die Tests: jeder Auftrag wartet `delay`, bevor er rechnet (so lässt sich der
    /// Zustand „rechnet …“ sicher beobachten).
    #[doc(hidden)]
    pub fn set_job_delay(&mut self, delay: std::time::Duration) {
        self.job_delay = delay;
    }

    /// Nur für die Tests: ersetzt die Einzelwerte der Auswahl `i` (etwa durch einen nicht
    /// messbaren Wert).
    #[doc(hidden)]
    pub fn set_values(&mut self, i: usize, values: Vec<Value>) {
        if let Some(c) = &mut self.chosen[i] {
            c.values = Some(values);
        }
        self.values_jobs[i] = None;
        self.compose();
    }

    /// Wie die letzten Aufträge geendet haben (Reihenfolge des Endes, höchstens 64).
    #[doc(hidden)]
    pub fn job_log(&self) -> Vec<JobEnd> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }

    /// Körperstand der Auswahl `i` zum Messzeitpunkt (der geteilte exakte Körper, aus dem ihr
    /// Element stammt; siehe `Chosen::solid`).
    pub fn chosen_solid(&self, i: usize) -> Option<&Arc<Solid>> {
        self.chosen.get(i)?.as_ref()?.solid.as_ref()
    }

    /// Element der Auswahl `i` (für die Überlagerung).
    pub fn element(&self, i: usize) -> Option<&Element> {
        self.chosen.get(i)?.as_ref().map(|c| &c.element)
    }

    /// Momentaufnahme für die Anzeige in der Ansicht (Task 7).
    pub fn view(&self) -> MeasureView {
        let none: Arc<Vec<Vec<DVec3>>> = Arc::default();
        let paths = [0, 1].map(|i| {
            self.chosen[i]
                .as_ref()
                .map_or_else(|| none.clone(), |c| c.paths.clone())
        });
        let arc = self.arc;
        MeasureView {
            sel: self.sel,
            result: self.result.clone(),
            precision: self.precision,
            secondary: self.secondary,
            hovered: self.hovered_block.zip(self.hovered_value),
            paths,
            hover_paths: self
                .hover_paths
                .as_ref()
                .map_or_else(|| none.clone(), |(_, _, p)| p.clone()),
            arc,
        }
    }

    /// Legt die Anzeige in den Zustand der Ansicht und markiert die gewählten Flächen und Kanten
    /// (ein exakter Körper: alle seine Flächen). Was unter dem Zeiger liegt und die Szene nicht
    /// selbst hervorhebt, bekommt seinen Umriss (Spec §12.1).
    fn publish(&mut self, state: &mut AppState) {
        let hover = state.measure_pick.and_then(|p| p.hover);
        self.hover_paths = match hover {
            None => None,
            Some(t) => {
                // Eigener Stand des Ziels unter dem Zeiger: Gehört es zur offenen Skizze, zählt
                // ihr Stand auch ohne Skizzenauswahl (sonst bliebe der Umriss am alten Ort).
                let now = stand(state, &[Some(t), None]);
                match self.hover_paths.take() {
                    Some((h, st, p)) if h == t && st == now => Some((h, st, p)),
                    // Ein gemerkter Umriss gilt, solange Ziel und Stand gleich sind. Ohne ihn
                    // (auch wenn `t` im letzten Bild keinen bekam, etwa ein Profil ohne Element)
                    // wird je Bild neu geprüft.
                    _ => crate::measure_overlay::hover_outlined(state, &t).then(|| {
                        (
                            t,
                            now,
                            Arc::new(crate::measure_overlay::target_paths(state, &t)),
                        )
                    }),
                }
            }
        };
        state.measure_view = Some(self.view());
        let mut marks = Vec::new();
        for t in self.sel.iter().flatten() {
            match *t {
                MeasureTarget::Face(r) => marks.push(IncludePick::Face(r.body, r.face)),
                MeasureTarget::Edge(r) => marks.push(IncludePick::Edge(r.body, r.edge)),
                MeasureTarget::Body(i) if !state.is_mesh(i) => {
                    if let Some(b) = state.bodies.get(i) {
                        marks.extend(b.solid.faces.iter().map(|(f, _)| IncludePick::Face(i, f)));
                    }
                }
                _ => {}
            }
        }
        state.set_dialog_marks(marks);
    }

    /// Leert die Auswahl `i`.
    fn clear(&mut self, i: usize) {
        self.sel[i] = None;
        self.chosen[i] = None;
        self.waiting[i] = None;
        self.values_jobs[i] = None;
        if i == 0 {
            self.warm = None;
        }
    }

    /// Übernimmt `element` (zur Auswahl `t`) als Auswahl `i` und rechnet ihre Einzelwerte im
    /// Hintergrund. `keep`: dieselbe Auswahl, nur nachgeführt (Neuberechnung, Ziehen); ihre
    /// bisherigen Werte bleiben bis zum neuen Ergebnis stehen. Eine neu geklickte Auswahl zeigt
    /// bis dahin keine Werte (die alten gehörten zu einem anderen Element, Spec 25).
    fn set_chosen(
        &mut self,
        state: &AppState,
        i: usize,
        t: &MeasureTarget,
        source: Option<BodyRef>,
        element: Element,
        keep: bool,
    ) {
        let paths = crate::measure_overlay::selection_paths(state, t, &element);
        let el = element.clone();
        let delay = self.job_delay;
        self.values_jobs[i] = Some(Job::spawn(move |p| {
            wait(delay, &|| p.is_cancelled());
            single_values(&el)
        }));
        let solid = match &element {
            Element::Edge { solid, .. } | Element::Face { solid, .. } | Element::Body { solid } => {
                Some(Arc::clone(solid))
            }
            _ => body_of(t)
                .and_then(|b| state.bodies.get(b))
                .filter(|b| b.kind != crate::state::BodyKind::Mesh)
                .map(|b| Arc::clone(&b.solid)),
        };
        let mut chosen = Chosen::new(source, element, paths, solid);
        // Nachgeführt: Die bisherigen Werte bleiben bis zum neuen Ergebnis stehen (beim Ziehen
        // einer Auswahl blinken sie sonst je Bild weg, P1-18); kopieren lassen sie sich solange
        // nicht.
        let old = self.chosen[i].take();
        if keep {
            chosen.values = old.and_then(|c| c.values);
        }
        self.waiting[i] = None;
        chosen.section = section_body(t)
            .and_then(|b| crate::measure_target::section_contour_of(state, b))
            .cloned();
        self.chosen[i] = Some(chosen);
    }

    /// Schnittziele, deren Kontur nicht mehr die des aktuellen Querschnitt-Ergebnisses ist (neue
    /// Ebene, Modell geändert, Ergebnis noch offen), fallen weg; das erste leere Feld nimmt den
    /// nächsten Klick. `true`, wenn eine Auswahl wegfiel.
    fn drop_stale_sections(&mut self, state: &AppState) -> bool {
        let mut cleared = false;
        for i in 0..2 {
            let Some(body) = self.sel[i].as_ref().and_then(section_body) else {
                continue;
            };
            let held = self.chosen[i].as_ref().and_then(|c| c.section.as_ref());
            let now = crate::measure_target::section_contour_of(state, body);
            if !matches!((held, now), (Some(h), Some(n)) if Arc::ptr_eq(h, n)) {
                self.clear(i);
                cleared = true;
            }
        }
        if cleared {
            self.active = if self.sel[0].is_none() { 0 } else { 1 };
        }
        cleared
    }

    /// Beide Auswahlen leeren, Feld 1 wird aktiv („Auswahl neu“).
    pub fn restart_selection(&mut self) {
        self.clear(0);
        self.clear(1);
        self.active = 0;
        self.restart();
    }

    /// Übernimmt `t` in das aktive Feld; der erste Klick füllt Auswahl 1, danach ist Auswahl 2
    /// aktiv (ein dritter Klick ersetzt sie, wie Fusion).
    pub fn choose(&mut self, state: &AppState, t: MeasureTarget) {
        let i = self.active.min(1);
        let source = body_of(&t)
            .and_then(|b| state.bodies.get(b))
            .map(|b| b.source);
        let Some((t, element)) = resolve(state, &t) else {
            // Netz-Körper, dessen volles Netz noch entsteht: die Auswahl steht schon, gerechnet
            // wird, sobald das Netz fertig ist (`sync`).
            if let Some(src) = source.filter(|_| mesh_pending(state, &t)) {
                self.clear(i);
                self.sel[i] = Some(t);
                self.waiting[i] = Some(src);
                self.active = 1;
                self.pair = None;
                self.arc = None;
                self.restart();
            }
            return;
        };
        self.sel[i] = Some(t);
        self.set_chosen(state, i, &t, source, element, false);
        self.active = 1;
        // Eine neue Auswahl (anders als eine nachgeführte beim Ziehen): Paar-Linie, Schild und
        // Paarwerte gehören zur alten und fallen sofort weg (P1-25).
        self.pair = None;
        self.arc = None;
        if i == 0 {
            self.warm = None;
            if self.sel[1].is_none() {
                self.prewarm();
            }
        }
        self.restart();
    }

    /// Baut das Grobnetz von Auswahl 1 schon im Hintergrund (nur Flächen und Körper brauchen es).
    fn prewarm(&mut self) {
        let Some(c) = &self.chosen[0] else {
            return;
        };
        if !matches!(c.element, Element::Face { .. } | Element::Body { .. }) {
            return;
        }
        let element = c.element.clone();
        self.warm = Some(Job::spawn(move |p| {
            let _ = warm(&element, &|| p.is_cancelled());
        }));
    }

    /// Eine Auswahl hat sich geändert: Die laufende Paarrechnung wird verworfen und für die
    /// aktuelle Auswahl neu gestartet. Das alte Paarergebnis bleibt bis zum neuen stehen, wenn
    /// die Auswahl nur nachgeführt wurde (Neuberechnung, Ziehen); eine neu gewählte Auswahl hat
    /// es schon in [`MeasureDialog::choose`] verworfen. Fehlt eine der beiden Auswahlen, entfällt
    /// es sofort.
    fn restart(&mut self) {
        // Fallenlassen bricht den alten Auftrag ab.
        self.job = None;
        self.generation += 1;
        self.hovered_value = None;
        self.hovered_block = None;
        let (Some(a), Some(b)) = (&self.chosen[0], &self.chosen[1]) else {
            self.pair = None;
            self.arc = None;
            self.compose();
            return;
        };
        let (a, b) = (a.element.clone(), b.element.clone());
        let generation = self.generation;
        let log = Arc::clone(&self.log);
        let delay = self.job_delay;
        self.job = Some(Job::spawn(move |p| {
            wait(delay, &|| p.is_cancelled());
            let r = compute_pair(&a, &b, &|| p.is_cancelled());
            if let Ok(mut l) = log.lock() {
                if l.len() >= JOB_LOG_MAX {
                    l.remove(0);
                }
                l.push(JobEnd {
                    generation,
                    cancelled: r.is_none(),
                });
            }
            r
        }));
        self.compose();
    }

    /// Setzt das angezeigte Ergebnis aus den Einzelwerten und dem letzten Paarergebnis zusammen.
    fn compose(&mut self) {
        let sel = [0, 1].map(|i| self.chosen[i].as_ref().and_then(|c| c.values.clone()));
        if sel.iter().all(Option::is_none) && self.pair.is_none() {
            self.result = None;
            return;
        }
        let mut r = self.pair.clone().unwrap_or_default();
        r.sel = sel.map(Option::unwrap_or_default);
        apply_xyz(&mut r, self.xyz_global);
        self.result = Some(r);
    }

    /// Die Fläche oder Kante `t` der Auswahl `i` im jetzigen Körper: derselbe Körperstand
    /// (`Arc`) → unverändert; sonst über den Körperstand des Messzeitpunkts wiederfinden
    /// ([`crate::measure_topo`]), ebenso Eck- und Fangpunkte über ihre Kante oder Fläche. Alles
    /// andere (Netz-Körper, Skizzen, ...) bleibt, wie es ist.
    fn refound(&self, state: &AppState, i: usize, t: MeasureTarget) -> Refound {
        let Some(old) = self.chosen[i].as_ref().and_then(|c| c.solid.as_ref()) else {
            return Refound::Target(t);
        };
        let new_of = |body: usize| {
            state
                .bodies
                .get(body)
                .filter(|b| b.kind != crate::state::BodyKind::Mesh)
                .map(|b| &b.solid)
        };
        match t {
            MeasureTarget::Face(r) => match new_of(r.body) {
                Some(new) if !Arc::ptr_eq(old, new) => {
                    match crate::measure_topo::refind_face(old, r.face, new) {
                        Some(face) => Refound::Target(MeasureTarget::Face(FaceRef { face, ..r })),
                        None => Refound::Lost,
                    }
                }
                _ => Refound::Target(t),
            },
            MeasureTarget::Edge(r) => match new_of(r.body) {
                Some(new) if !Arc::ptr_eq(old, new) => {
                    match crate::measure_topo::refind_edge(old, r.edge, new) {
                        Some(edge) => Refound::Target(MeasureTarget::Edge(EdgeRef { edge, ..r })),
                        None => Refound::Lost,
                    }
                }
                _ => Refound::Target(t),
            },
            MeasureTarget::Point {
                at,
                snap,
                origin: Some(o),
            } => match body_of(&t).and_then(new_of) {
                Some(new) if !Arc::ptr_eq(old, new) => match refound_origin(old, o, new) {
                    Some(o) => Refound::Target(MeasureTarget::Point {
                        at,
                        snap,
                        origin: Some(o),
                    }),
                    None => Refound::Lost,
                },
                _ => Refound::Target(t),
            },
            _ => Refound::Target(t),
        }
    }

    /// Nach einer Neuberechnung: jede Auswahl über ihre Körperquelle wiederfinden; fehlt der
    /// Körper oder das Element darin, wird nur diese Auswahl geleert. Ein unverändertes Element
    /// behält seine Werte. `true`, wenn sich mindestens eine Auswahl geändert hat.
    fn revalidate(&mut self, state: &mut AppState) -> bool {
        let mut changed = false;
        let mut cleared = false;
        for i in 0..2 {
            let Some(t) = self.sel[i] else {
                continue;
            };
            let source = self.chosen[i]
                .as_ref()
                .and_then(|c| c.source)
                .or(self.waiting[i]);
            let moved = match source {
                Some(src) => state
                    .bodies
                    .iter()
                    .position(|b| b.source == src)
                    .map(|b| with_body(t, b)),
                None => Some(t),
            };
            // Das volle Netz des Netz-Körpers entsteht noch: Auswahl (und bisherige Werte)
            // halten, nichts neu rechnen; `sync` prüft je Bild, bis es fertig ist.
            if let Some(m) = moved.filter(|m| mesh_pending(state, m)) {
                self.sel[i] = Some(m);
                self.waiting[i] = source;
                continue;
            }
            // Flächen und Kanten: Hat sich der Körper geändert, über den alten Körperstand im
            // neuen wiederfinden; nicht eindeutig heißt leeren (mit Hinweis), nie falsch zuordnen.
            let moved = match moved {
                Some(m) => match self.refound(state, i, m) {
                    Refound::Target(m) => Some(m),
                    Refound::Lost => {
                        self.clear(i);
                        cleared = true;
                        changed = true;
                        state.info = Some(tr!("measure-selection-lost"));
                        continue;
                    }
                },
                None => None,
            };
            match moved.and_then(|t| resolve(state, &t)) {
                Some((t, element)) => {
                    self.sel[i] = Some(t);
                    self.waiting[i] = None;
                    let same = self.chosen[i]
                        .as_ref()
                        .is_some_and(|c| same_element(&c.element, &element));
                    if !same {
                        self.set_chosen(state, i, &t, source, element, true);
                        if i == 0 {
                            self.warm = None;
                        }
                        changed = true;
                    }
                }
                None => {
                    self.clear(i);
                    cleared = true;
                    changed = true;
                }
            }
        }
        // Eine Auswahl ist weggefallen: das erste leere Feld nimmt den nächsten Klick.
        if cleared {
            self.active = if self.sel[0].is_none() { 0 } else { 1 };
        }
        if changed && self.sel[0].is_some() && self.sel[1].is_none() && self.warm.is_none() {
            self.prewarm();
        }
        changed
    }

    /// Abgleich mit dem Zustand: neuer Dokumentstand, Klick in der Ansicht, fertige Rechnungen.
    pub fn sync(&mut self, state: &mut AppState) {
        if state.measure_pick.is_none() {
            state.measure_pick = Some(self.pick());
        }
        // Profile gelöschter Skizzen nicht weiter aufheben (P1-33).
        state.measure_profiles.prune(&state.document);
        if self.drop_stale_sections(state) {
            self.restart();
        }
        let now = stand(state, &self.sel);
        // Wartet eine Auswahl auf ihr Netz, wird je Bild nachgesehen, ob es fertig ist.
        if now != self.stand || self.waiting.iter().any(Option::is_some) {
            self.stand = now;
            if self.sel.iter().any(Option::is_some) && self.revalidate(state) {
                self.restart();
            }
        }
        if let Some(t) = state.measure_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.choose(state, t);
        }
        let mut fresh = false;
        for i in 0..2 {
            let Some(job) = &self.values_jobs[i] else {
                continue;
            };
            match job.poll() {
                Poll::Pending => {}
                Poll::Ready(v) => {
                    self.values_jobs[i] = None;
                    if let Some(c) = &mut self.chosen[i] {
                        c.values = Some(v);
                    }
                    fresh = true;
                }
                // Verloren: übernommene alte Werte nicht ohne „rechnet …“ (und kopierbar)
                // stehen lassen.
                Poll::Lost => {
                    self.values_jobs[i] = None;
                    if let Some(c) = &mut self.chosen[i] {
                        c.values = None;
                    }
                    fresh = true;
                }
            }
        }
        if let Some(job) = &self.job {
            match job.poll() {
                Poll::Pending => {}
                Poll::Ready(r) => {
                    self.job = None;
                    if let Some(r) = r {
                        // Der Auftrag gehört zur jetzigen Auswahl (jede Änderung startet neu).
                        self.arc = match (r.closest, self.element(0), self.element(1)) {
                            (Some(c), Some(a), Some(b)) => angle_arc(a, b, &c),
                            _ => None,
                        };
                        self.pair = Some(r);
                    }
                    fresh = true;
                }
                Poll::Lost => {
                    self.job = None;
                    self.pair = None;
                    self.arc = None;
                    fresh = true;
                }
            }
        }
        if fresh {
            self.compose();
        }
        if self
            .warm
            .as_ref()
            .is_some_and(|w| w.poll() != Poll::Pending)
        {
            self.warm = None;
        }
    }

    /// Zeigt das Fenster; `true`, solange es offen bleibt.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        self.sync(state);
        let before = self.config();
        let mut open = true;
        let (mut esc, mut close) = (false, false);
        let mut actions: Vec<Action> = Vec::new();
        let now = ctx.input(|i| i.time);
        self.hovered_value = None;
        self.hovered_block = None;
        Dialog::new(tr!("measure-title"), DialogSize::Normal)
            .dock_key("measure")
            .id(egui::Id::unique("measure_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    actions.clear();
                    self.settings_ui(ui);
                    ui.add_space(6.0);
                    for i in 0..2 {
                        self.selection_ui(ui, i, now, &mut actions);
                        ui.add_space(4.0);
                    }
                    if self.sel.iter().all(Option::is_some) {
                        ui.separator();
                        ui.strong(tr!("measure-results"));
                        self.values_ui(ui, 2, now, &mut actions);
                    }
                    if crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // OK von außen (Rad) wie „Schließen“.
                    if crate::dialog::ok_pressed(ui, true)
                        | ui.button(crate::dialog::close_label()).clicked()
                    {
                        close = true;
                    }
                },
            );
        for a in actions {
            match a {
                Action::Activate(i) => self.active = i,
                Action::Copy { text, block, id } => {
                    ctx.copy_text(text);
                    self.copied = Some((block, id, now));
                }
            }
        }
        let after = self.config();
        if after != before {
            self.config_changed = true;
            if after.xyz != before.xyz {
                self.compose();
            }
        }
        if let Some(p) = state.measure_pick.as_mut() {
            p.filter = self.filter;
            p.snap_on = self.snap && self.filter == MeasureFilter::FaceEdgeVertex;
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        if self
            .copied
            .is_some_and(|(_, _, t)| now - t < COPIED_SECONDS)
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let keep = open && !close && !esc;
        if keep {
            self.publish(state);
        } else {
            MeasureDialog::finish(state);
        }
        keep
    }

    /// Filter, Genauigkeit, zweite Einheit, „Auswahl neu“, Fangpunkte, XYZ-Abstand.
    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("measure_settings")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label(tr!("measure-filter"));
                ui.horizontal(|ui| {
                    for (f, label) in [
                        (
                            MeasureFilter::FaceEdgeVertex,
                            tr!("measure-filter-face-edge-vertex"),
                        ),
                        (MeasureFilter::Body, tr!("measure-filter-body")),
                    ] {
                        if ui.selectable_label(self.filter == f, label).clicked() {
                            self.filter = f;
                        }
                    }
                    ui.add_enabled(
                        false,
                        egui::Button::selectable(false, tr!("measure-filter-component")),
                    )
                    .on_disabled_hover_text(tr!("measure-needs-components"));
                });
                ui.end_row();

                ui.label(tr!("measure-precision"));
                egui::ComboBox::from_id_salt("measure_precision")
                    .selected_text(fmt_num(0.0, self.precision as usize))
                    .show_ui(ui, |ui| {
                        for p in 0..=MAX_MEASURE_PRECISION {
                            ui.selectable_value(&mut self.precision, p, fmt_num(0.0, p as usize));
                        }
                    });
                ui.end_row();

                ui.label(tr!("measure-secondary"));
                let name = |s: Option<SecondaryUnit>| {
                    s.map_or_else(|| tr!("measure-secondary-none"), |u| u.id().to_string())
                };
                egui::ComboBox::from_id_salt("measure_secondary")
                    .selected_text(name(self.secondary))
                    .show_ui(ui, |ui| {
                        for s in std::iter::once(None).chain(SecondaryUnit::ALL.map(Some)) {
                            ui.selectable_value(&mut self.secondary, s, name(s));
                        }
                    });
                ui.end_row();

                ui.label("");
                let dark = ui.visuals().dark_mode;
                if crate::icons::source_button(
                    ui,
                    restart_icon(),
                    &tr!("measure-restart"),
                    dark,
                    false,
                )
                .clicked()
                {
                    // Gleich hier: das Feld zeigt im selben Bild „Auswählen“.
                    self.restart_selection();
                }
                ui.end_row();

                ui.label("");
                ui.add_enabled(
                    self.filter == MeasureFilter::FaceEdgeVertex,
                    egui::Checkbox::new(&mut self.snap, tr!("measure-snap")),
                );
                ui.end_row();

                ui.label(tr!("measure-xyz"));
                let xyz = if self.xyz_global {
                    tr!("measure-xyz-global")
                } else {
                    tr!("measure-xyz-none")
                };
                egui::ComboBox::from_id_salt("measure_xyz")
                    .selected_text(xyz)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.xyz_global, false, tr!("measure-xyz-none"));
                        for label in [tr!("measure-xyz-component1"), tr!("measure-xyz-component2")]
                        {
                            ui.add_enabled(false, egui::Button::selectable(false, label))
                                .on_disabled_hover_text(tr!("measure-needs-components"));
                        }
                        ui.selectable_value(&mut self.xyz_global, true, tr!("measure-xyz-global"));
                    });
                ui.end_row();
            });
    }

    /// Feld „Auswahl i“ mit seinem Ergebnisblock.
    fn selection_ui(&mut self, ui: &mut egui::Ui, i: usize, now: f64, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.label(if i == 0 {
                tr!("measure-selection-1")
            } else {
                tr!("measure-selection-2")
            });
            let text = self.sel[i]
                .as_ref()
                .map_or_else(|| tr!("measure-select"), target_label);
            if ui.selectable_label(self.active == i, text).clicked() {
                actions.push(Action::Activate(i));
            }
        });
        if self.sel[i].is_some() {
            self.values_ui(ui, i, now, actions);
        }
    }

    /// Werte eines Blocks (0, 1 = Auswahl, 2 = Paar); während seiner Rechnung „rechnet …“ (beim
    /// Paar über dem alten Ergebnis, das bis zum neuen stehen bleibt).
    fn values_ui(&mut self, ui: &mut egui::Ui, block: usize, now: f64, actions: &mut Vec<Action>) {
        let (values, computing) = if block < 2 {
            (
                self.chosen[block].as_ref().and_then(|c| c.values.clone()),
                self.values_jobs[block].is_some(),
            )
        } else {
            (
                self.result
                    .as_ref()
                    .filter(|_| self.pair.is_some())
                    .map(|r| r.pair.clone()),
                self.job.is_some(),
            )
        };
        if computing {
            ui.weak(tr!("measure-computing"));
        }
        let Some(values) = values else {
            return;
        };
        egui::Grid::new(("measure_values", block))
            .num_columns(3)
            .show(ui, |ui| {
                for v in &values {
                    ui.label(v.id.label());
                    if v.measurable() {
                        let text = value_text(v.mm, v.kind, self.precision, self.secondary);
                        let r = ui
                            .add(egui::Label::new(text).sense(egui::Sense::click()))
                            .on_hover_text(tr!("measure-copy-hint"));
                        if r.hovered() {
                            self.hovered_value = Some(v.id);
                            self.hovered_block = Some(block);
                        }
                        // Während der Rechnung steht noch der alte Wert: nicht kopieren (P1-25).
                        if r.clicked() && !computing {
                            actions.push(Action::Copy {
                                text: copy_text(v.mm, v.kind, self.precision),
                                block,
                                id: v.id,
                            });
                        }
                        let copied = self.copied.is_some_and(|(b, id, t)| {
                            b == block && id == v.id && now - t < COPIED_SECONDS
                        });
                        if copied {
                            ui.weak(tr!("measure-copied"));
                        } else {
                            ui.label("");
                        }
                    } else {
                        ui.weak(
                            v.hint
                                .map_or_else(|| tr!("measure-not-measurable"), ValueHint::text),
                        );
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
    }
}

/// Fenster „Messen“ des aktiven Tabs zeigen. Startet ein anderer Befehl (ein anderes Fenster,
/// ein Wahlmodus, ein anderes Werkzeug der offenen Skizze), endet Messen wie in Fusion.
/// Geänderte Einstellungen werden sofort in `config.json` geschrieben.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.measure_dialog.take() else {
        return;
    };
    let s = &tab.state;
    let tool = s.sketch_session.as_ref().map(|se| se.tool);
    let switched = matches!((dialog.sketch_tool, tool), (Some(a), Some(b)) if a != b);
    dialog.sketch_tool = tool;
    let other = switched
        || tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.plane_pick.is_some()
        || s.edge_picking;
    if other {
        MeasureDialog::finish(&mut tab.state);
        return;
    }
    let open = dialog.show(ctx, &mut tab.state);
    let change = dialog.take_config_change();
    if open {
        tab.measure_dialog = Some(dialog);
    }
    if let Some(cfg) = change {
        ws.config.measure = cfg.clone();
        // Misslingt das Schreiben, gelten die Einstellungen bis zum Beenden; die Meldung zeigt
        // es, auch wenn das Fenster im selben Bild schließt (P1-35).
        if Config::update_at(&ws.config_path, |c| c.measure = cfg).is_err() {
            ws.active_tab_mut().state.message = Some(tr!("measure-settings-not-saved"));
        }
    }
}
