//! Getippte Werte beim Zeichnen, ohne Oberfläche: Felder je Stufe des Werkzeugs, gesperrte Größen
//! als letzter Schritt des aufgelösten Zeigers und die Maße, die beim Abschluss daraus werden.
//! Nicht Getipptes bleibt frei und ergibt kein Maß.

use crate::formula_field::{TextUnit, resolve, text_from_unit};
use crate::msg::Msg;
use crate::sketch_cursor::{DrawCursor, leaving_direction};
use crate::sketch_kinds::ToolKind;
use crate::sketch_state::{
    SketchSession, Tool, TransformStage, check_change, checked_value, dimension_input, err,
};
use planora_feature::{ParamScope, ParamUnit, SketchFeature};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3};
use planora_sketch::constraint::{ConstraintId, ConstraintKind};
use planora_sketch::fillet::{ChamferIds, FilletIds};
use planora_sketch::helpers::RectIds;
use planora_sketch::model::{CurveId, CurveKind, PointId, Sketch};
use planora_sketch::offset::OffsetIds;
use planora_sketch::pattern::{PATTERN_MAX_INSTANCES, PatternSlot};
use planora_sketch::shapes::{ArcSlotIds, PolygonIds, SlotIds};

/// Länge der Achshilfe (Skizzen-x-Achse) für Winkel ohne vorige Linie.
const AXIS_HELPER_LENGTH: f64 = 10.0;

/// Art eines Felds beim Zeichnen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Length,
    Angle,
    Width,
    Height,
    Diameter,
    Radius,
    Sweep,
    MajorAxis,
    MinorAxis,
    /// Tiefe (3-Punkt-Rechteck).
    Depth,
    /// Seitenzahl eines Polygons: ganzzahlig 3 bis 64, wird nie ein Maß.
    Sides,
    /// Abstand der Fase (Skizzen 4).
    Distance,
    /// Zweiter Abstand der Fase.
    Distance2,
    /// Versatz: Vorzeichen erlaubt (wechselt die Seite), nie null.
    OffsetDistance,
    /// Verschiebung in x: Vorzeichen und null erlaubt.
    MoveX,
    /// Verschiebung in y: Vorzeichen und null erlaubt.
    MoveY,
    /// Drehung in Grad: Vorzeichen erlaubt.
    MoveAngle,
    /// Verschieben in 3D (Skizzen 10, nur mit „3D-Skizze“): Z-Abstand, Vorzeichen und null erlaubt.
    MoveZ,
    /// Drehung um die X-Achse in Grad (Skizzen 10).
    MoveAngleX,
    /// Drehung um die Y-Achse in Grad (Skizzen 10).
    MoveAngleY,
    /// Faktor des Maßstabs: größer als null, ohne Einheit.
    ScaleFactor,
    /// Muster (Skizzen 5): Anzahl der ersten Richtung, ganzzahlig 1 bis
    /// [`planora_sketch::pattern::PATTERN_MAX_INSTANCES`].
    PatternCount1,
    /// Abstand (oder Gesamtlänge) der ersten Richtung: Vorzeichen kehrt die Richtung um, nie null.
    PatternSpacing1,
    PatternCount2,
    PatternSpacing2,
    /// Anzahl des Kreismusters.
    PatternCount,
    /// Abstand (oder Gesamtlänge) auf einem Pfad, größer als null (TP 12).
    PatternDistance,
    /// Startpunkt auf dem Pfad als Anteil seiner Länge, 0 bis 1.
    PatternStart,
    /// Gesamtwinkel des Kreismusters in Grad: Vorzeichen erlaubt, nie null, höchstens 360°.
    PatternAngle,
    /// Rho des Kegelschnitts (Skizzen 7): reine Zahl nach [`planora_sketch::conic_rho_ok`], wird nie
    /// ein Maß.
    Rho,
    /// Z-Abstand beim Zeichnen in 3D mit Z-Sperre (Skizzen 10): Abstand entlang der Normale der
    /// Triadenebene von der Stelle, an der Pfeil hoch gedrückt wurde.
    ZDistance,
}

impl FieldKind {
    /// Einheit, in der das Feld gelesen wird (Winkel in Grad, Seitenzahl ohne, sonst Länge).
    pub fn unit(self) -> ParamUnit {
        match self {
            FieldKind::Angle
            | FieldKind::Sweep
            | FieldKind::MoveAngle
            | FieldKind::MoveAngleX
            | FieldKind::MoveAngleY
            | FieldKind::PatternAngle => ParamUnit::Angle,
            FieldKind::Sides
            | FieldKind::ScaleFactor
            | FieldKind::PatternCount1
            | FieldKind::PatternCount2
            | FieldKind::PatternCount
            | FieldKind::PatternStart
            | FieldKind::Rho => ParamUnit::Number,
            _ => ParamUnit::Length,
        }
    }

    /// Name des Felds in der aktuellen Sprache.
    pub fn label(self) -> String {
        match self {
            FieldKind::Length => tr!("sketch-field-length"),
            FieldKind::Angle => tr!("sketch-field-angle"),
            FieldKind::Width => tr!("sketch-field-width"),
            FieldKind::Height => tr!("sketch-field-height"),
            FieldKind::Diameter => tr!("sketch-field-diameter"),
            FieldKind::Radius => tr!("sketch-field-radius"),
            FieldKind::Sweep => tr!("sketch-field-sweep"),
            FieldKind::MajorAxis => tr!("sketch-field-major"),
            FieldKind::MinorAxis => tr!("sketch-field-minor"),
            FieldKind::Depth => tr!("sketch-field-depth"),
            FieldKind::Sides => tr!("sketch-field-sides"),
            FieldKind::Distance => tr!("sketch-field-distance"),
            FieldKind::Distance2 => tr!("sketch-field-distance2"),
            FieldKind::OffsetDistance => tr!("sketch-field-offset"),
            FieldKind::MoveX => tr!("sketch-field-move-x"),
            FieldKind::MoveY => tr!("sketch-field-move-y"),
            FieldKind::MoveAngle => tr!("sketch-field-move-angle"),
            FieldKind::MoveZ => tr!("sketch-field-move-z"),
            FieldKind::MoveAngleX => tr!("sketch-field-move-angle-x"),
            FieldKind::MoveAngleY => tr!("sketch-field-move-angle-y"),
            FieldKind::ScaleFactor => tr!("sketch-field-scale-factor"),
            FieldKind::PatternCount1 => tr!("sketch-pattern-slot-count1"),
            FieldKind::PatternSpacing1 => tr!("sketch-pattern-slot-spacing1"),
            FieldKind::PatternCount2 => tr!("sketch-pattern-slot-count2"),
            FieldKind::PatternSpacing2 => tr!("sketch-pattern-slot-spacing2"),
            FieldKind::PatternCount => tr!("sketch-pattern-slot-count"),
            FieldKind::PatternDistance => tr!("sketch-field-distance"),
            FieldKind::PatternStart => tr!("sketch-pattern-slot-start"),
            FieldKind::PatternAngle => tr!("sketch-pattern-slot-angle"),
            FieldKind::Rho => tr!("sketch-field-rho"),
            FieldKind::ZDistance => tr!("sketch-field-z-distance"),
        }
    }

    /// Der Musterwert, den dieses Feld setzt (Skizzen 5); `None` für alle anderen Felder.
    pub fn pattern_slot(self) -> Option<PatternSlot> {
        Some(match self {
            FieldKind::PatternCount1 => PatternSlot::Count1,
            FieldKind::PatternSpacing1 => PatternSlot::Spacing1,
            FieldKind::PatternCount2 => PatternSlot::Count2,
            FieldKind::PatternSpacing2 => PatternSlot::Spacing2,
            FieldKind::PatternCount => PatternSlot::Count,
            FieldKind::PatternDistance => PatternSlot::Spacing1,
            FieldKind::PatternStart => PatternSlot::Start,
            FieldKind::PatternAngle => PatternSlot::Angle,
            _ => return None,
        })
    }
}

/// Ein Feld der aktuellen Stufe.
#[derive(Clone, Debug)]
pub struct DrawField {
    pub kind: FieldKind,
    pub text: String,
    /// Wurde schon getippt? Vorher zeigt die Oberfläche den aktuellen Wert.
    pub touched: bool,
    /// Gesperrter Wert in mm oder Bogenmaß.
    pub locked: Option<f64>,
    pub error: Option<String>,
}

/// Werkzeug, Art und Stand, zu dem die Felder gehören (siehe [`DrawInput`]): offene Punkte,
/// Lagen, Kurven, Bogenzug, Stufe von Verschieben/Kopieren oder Muster, die Felder der Stufe und
/// ob in 3D gezeichnet wird.
type InputKey = (
    Option<Tool>,
    Option<ToolKind>,
    Vec<PointId>,
    usize,
    usize,
    bool,
    TransformStage,
    &'static [FieldKind],
    bool,
);

/// Felder der Stufe des laufenden Werkzeugs.
#[derive(Clone, Debug, Default)]
pub struct DrawInput {
    pub fields: Vec<DrawField>,
    pub active: usize,
    /// Getippte Seitenzahl des laufenden Polygons; gilt über die Stufen bis zum Abschluss.
    pub sides: Option<usize>,
    /// Werkzeug, Art und Stand (Punkte, Lagen, Kurven, Bogenzug), zu dem die Felder gehören;
    /// ändert er sich, sind die Felder leer.
    key: InputKey,
    /// Getippte Werte früherer Stufen (Bogenradius, große Achse) bis zum Abschluss.
    carried: Vec<(FieldKind, String)>,
    /// Größte kleine Halbachse dieser Stufe (die große Halbachse mit Toleranz).
    minor_limit: Option<f64>,
    /// Anzeigeeinheit, in der die Texte stehen.
    unit: TextUnit,
}

impl DrawInput {
    /// Rechnet die getippten Texte um, wenn die Anzeigeeinheit umgestellt wurde: Die gesperrten
    /// Werte bleiben, und die Maße entstehen beim Abschluss aus demselben Wert.
    pub(crate) fn follow_unit(&mut self, scope: &ParamScope) {
        let Some(from) = self.unit.changed() else {
            return;
        };
        let fields = self.fields.iter_mut().map(|f| (f.kind, &mut f.text));
        let carried = self.carried.iter_mut().map(|(kind, text)| (*kind, text));
        for (kind, text) in fields.chain(carried) {
            *text = text_from_unit(text, kind.unit(), scope, from, None);
        }
    }

    pub(crate) fn locked(&self, kind: FieldKind) -> Option<f64> {
        self.fields
            .iter()
            .find(|f| f.kind == kind)
            .and_then(|f| f.locked)
    }
}

/// Was der letzte Klick fertig angelegt hat; daran hängen die Maße.
#[derive(Clone, Debug)]
pub enum Created {
    Line(CurveId),
    Rectangle(RectIds),
    Circle(CurveId),
    Arc(CurveId),
    Ellipse(CurveId),
    Conic(CurveId),
    Polygon { ids: PolygonIds, inscribed: bool },
    Slot(SlotIds),
    ArcSlot(ArcSlotIds),
    Fillet(FilletIds),
    Chamfer(ChamferIds),
    Offset(OffsetIds),
}

impl Created {
    pub(crate) fn undo_label(&self) -> Msg {
        match self {
            Created::Line(_) => crate::msg!("undo-line"),
            Created::Rectangle(_) => crate::msg!("undo-rectangle"),
            Created::Circle(_) => crate::msg!("undo-circle"),
            Created::Arc(_) => crate::msg!("undo-arc"),
            Created::Ellipse(_) => crate::msg!("undo-ellipse"),
            Created::Conic(_) => crate::msg!("undo-conic"),
            Created::Polygon { .. } => crate::msg!("undo-polygon"),
            Created::Slot(_) | Created::ArcSlot(_) => crate::msg!("undo-slot"),
            Created::Fillet(_) => crate::msg!("undo-fillet"),
            Created::Chamfer(_) => crate::msg!("undo-chamfer"),
            Created::Offset(_) => crate::msg!("undo-offset"),
        }
    }

    /// Das schon angelegte Maß zum Feld `kind`: Rundung und Fase legen ihre Maße selbst an.
    fn existing_dimension(&self, kind: FieldKind) -> Option<ConstraintId> {
        match (self, kind) {
            (Created::Fillet(ids), FieldKind::Radius) => ids.radius_dim,
            (Created::Chamfer(ids), FieldKind::Distance) => ids.dims.first().copied(),
            (Created::Chamfer(ids), FieldKind::Distance2 | FieldKind::Angle) => {
                ids.dims.get(1).copied()
            }
            _ => None,
        }
    }
}

/// `d` um `angle` gegen den Uhrzeigersinn gedreht.
fn rotated(d: DVec2, angle: f64) -> DVec2 {
    DVec2::from_angle(angle).rotate(d)
}

/// Richtung von `from` zum Zeiger, bei gleicher Lage entlang der x-Achse. Das Raster zählt dabei
/// nicht: Die Richtung liefe sonst in groben Sprüngen von Rasterpunkt zu Rasterpunkt.
pub(crate) fn toward_pointer(cur: &DrawCursor, from: DVec2) -> DVec2 {
    let aim = if matches!(cur.snap, crate::sketch_state::Snap::Grid) && cur.autos.is_empty() {
        cur.raw
    } else {
        cur.at
    };
    (aim - from)
        .try_normalize()
        .or((cur.raw - from).try_normalize())
        .unwrap_or(DVec2::X)
}

/// Ende auf dem Strahl ab `from` im Winkel `angle` zu `basis`; der Zeiger wählt die Seite und, ohne
/// `len`, die Länge.
pub(crate) fn locked_ray(
    from: DVec2,
    basis: DVec2,
    cur: &DrawCursor,
    len: Option<f64>,
    angle: f64,
) -> DVec2 {
    locked_ray_to(from, basis, cur.raw, len, angle)
}

/// [`locked_ray`] für den rohen Zeiger `raw` (auch in der Ebene einer 3D-Skizze).
pub(crate) fn locked_ray_to(
    from: DVec2,
    basis: DVec2,
    raw: DVec2,
    len: Option<f64>,
    angle: f64,
) -> DVec2 {
    let side = if basis.perp_dot(raw - from) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let ray = rotated(basis, side * angle);
    let projected = (raw - from).dot(ray);
    // Auf der Rückseite des Strahls (stumpfer Winkel) hätte die Linie sonst keine Länge; dann zählt
    // der Abstand des Zeigers.
    let free = if projected > 0.0 {
        projected
    } else {
        raw.distance(from)
    };
    from + ray * len.unwrap_or(free)
}

/// Der Wert eines getippten Textes (mm oder Bogenmaß), geprüft; leer ergibt `None`.
fn read_field(
    kind: FieldKind,
    text: &str,
    scope: &ParamScope,
    minor_limit: Option<f64>,
) -> Result<Option<f64>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    // Rho ist eine Zahl in der Kurve, kein Parameter: keine Formel, keine Einheit.
    if kind == FieldKind::Rho {
        return match crate::sketch_view::parse_number(text) {
            // Dieselbe Regel wie das Modell, sonst käme die Ablehnung erst beim Abschluss.
            Some(v) if planora_sketch::conic_rho_ok(v) => Ok(Some(v)),
            _ => Err(tr!("sketch-field-rho-range")),
        };
    }
    // Bei der Seitenzahl ist jeder unlesbare Text (auch ein unbekannter Name) ein Bereichsfehler.
    let (v, _) = match resolve(text, kind.unit(), scope) {
        Err(_) if kind == FieldKind::Sides => return Err(tr!("sketch-field-sides-range")),
        found => found?,
    };
    match kind {
        // Muster (Skizzen 5): Anzahl ganzzahlig ab 1, Abstand mit Vorzeichen und nie null,
        // Winkel mit Vorzeichen, nie null, höchstens ein Umlauf.
        FieldKind::PatternCount1 | FieldKind::PatternCount2 | FieldKind::PatternCount
            if !(1.0..=PATTERN_MAX_INSTANCES as f64).contains(&v) || v.fract() != 0.0 =>
        {
            Err(tr!(
                "sketch-pattern-count-range",
                max = PATTERN_MAX_INSTANCES.to_string()
            ))
        }
        FieldKind::PatternSpacing1 | FieldKind::PatternSpacing2 if !v.is_finite() || v == 0.0 => {
            Err(tr!("sketch-field-pattern-spacing"))
        }
        FieldKind::PatternDistance if !(v.is_finite() && v > 0.0) => {
            Err(tr!("sketch-field-pattern-distance"))
        }
        FieldKind::PatternStart if !(0.0..=1.0).contains(&v) => Err(tr!("sketch-pattern-start")),
        FieldKind::PatternAngle if !v.is_finite() || v == 0.0 || v.abs() > 360.0 => {
            Err(tr!("sketch-pattern-angle-range"))
        }
        FieldKind::PatternAngle => Ok(Some(v.to_radians())),
        FieldKind::PatternCount1
        | FieldKind::PatternCount2
        | FieldKind::PatternCount
        | FieldKind::PatternDistance
        | FieldKind::PatternStart
        | FieldKind::PatternSpacing1
        | FieldKind::PatternSpacing2 => Ok(Some(v)),
        FieldKind::Sides if !(3.0..=64.0).contains(&v) || v.fract() != 0.0 => {
            Err(tr!("sketch-field-sides-range"))
        }
        FieldKind::Angle if !(0.0..=180.0).contains(&v) => Err(tr!("sketch-field-angle-range")),
        FieldKind::Sweep if !(v > 0.0 && v < 360.0) => Err(tr!("sketch-field-sweep-range")),
        FieldKind::Angle | FieldKind::Sweep => Ok(Some(v.to_radians())),
        // Skizzen 4: Vorzeichen erlaubt, nur endlich (und der Versatz nicht null).
        FieldKind::OffsetDistance if !v.is_finite() || v == 0.0 => {
            Err(tr!("sketch-field-offset-nonzero"))
        }
        FieldKind::MoveX | FieldKind::MoveY | FieldKind::MoveZ if !v.is_finite() => {
            Err(tr!("sketch-err-value-finite"))
        }
        FieldKind::MoveAngle | FieldKind::MoveAngleX | FieldKind::MoveAngleY if !v.is_finite() => {
            Err(tr!("sketch-err-value-finite"))
        }
        FieldKind::MoveAngle | FieldKind::MoveAngleX | FieldKind::MoveAngleY => {
            Ok(Some(v.to_radians()))
        }
        FieldKind::ScaleFactor if !v.is_finite() || v <= 0.0 => {
            Err(tr!("sketch-field-factor-positive"))
        }
        FieldKind::OffsetDistance | FieldKind::MoveX | FieldKind::MoveY | FieldKind::MoveZ => {
            Ok(Some(v))
        }
        _ if !v.is_finite() || v <= 0.0 => Err(tr!("sketch-field-positive")),
        FieldKind::MinorAxis if minor_limit.is_some_and(|l| v > l) => {
            Err(tr!("sketch-field-minor-too-big"))
        }
        _ => Ok(Some(v)),
    }
}

/// Der getippte Versatz als Text des Maßes: Ein Maß hat kein Vorzeichen, das Minus hat schon die
/// Seite gewechselt. Eine Formel bleibt eine Formel, nur ohne das Minus.
fn magnitude_text(text: &str, scope: &ParamScope) -> Result<String, Msg> {
    let unit = FieldKind::OffsetDistance.unit();
    let (value, _) = resolve(text, unit, scope)?;
    if value >= 0.0 {
        return Ok(text.to_string());
    }
    // „-a + b“ ohne Minus wäre etwas anderes; darum zählt der nachgerechnete Wert.
    let bare = text.trim().trim_start_matches(['-', '\u{2212}']).trim();
    [bare.to_string(), format!("-({text})")]
        .into_iter()
        .find(|t| resolve(t, unit, scope).is_ok_and(|(v, _)| v == -value))
        .ok_or_else(|| crate::msg!("sketch-field-rejected"))
}

/// Die Hilfslinie entlang der Skizzen-x-Achse: einmal je Skizze eine Konstruktionslinie
/// (0,0)-(10,0) mit festen Enden, also ohne Freiheitsgrad, weil `Angle` zwei Linien braucht und
/// das Dateiformat keine Achse kennt.
pub(crate) fn axis_reference(sk: &mut Sketch) -> Result<CurveId, Msg> {
    use ConstraintKind as K;
    let fixed_at = |p: PointId, x: f64, y: f64| {
        sk.constraints().any(|(_, c)| {
            c.enabled
                && !c.driven
                && matches!(c.kind, K::Fixed(q, a, b) if q == p && a == x && b == y)
        })
    };
    let found = sk.curves().find_map(|(c, data)| match data.kind {
        CurveKind::Line { a, b }
            if data.construction
                && fixed_at(a, 0.0, 0.0)
                && fixed_at(b, AXIS_HELPER_LENGTH, 0.0) =>
        {
            Some(c)
        }
        _ => None,
    });
    if let Some(c) = found {
        return Ok(c);
    }
    let a = sk.add_point(0.0, 0.0).map_err(err)?;
    let b = sk.add_point(AXIS_HELPER_LENGTH, 0.0).map_err(err)?;
    let line = sk.add_line(a, b).map_err(err)?;
    sk.set_construction(line, true).map_err(err)?;
    sk.add_constraint(K::Fixed(a, 0.0, 0.0)).map_err(err)?;
    sk.add_constraint(K::Fixed(b, AXIS_HELPER_LENGTH, 0.0))
        .map_err(err)?;
    Ok(line)
}

/// Winkelbezug einer Linie ab `start`: die vorige Linie der Kette in Vorwärtsrichtung. Ein Bogen ist
/// keiner, denn ein Winkelmaß gibt es nur zwischen Linien.
fn chain_basis(sk: &Sketch, chain: Option<CurveId>, start: PointId) -> Option<(CurveId, DVec2)> {
    let c =
        chain.filter(|&c| matches!(sk.curve(c).map(|d| &d.kind), Some(CurveKind::Line { .. })))?;
    Some((c, leaving_direction(sk, c, start)?))
}

/// Bezugsrichtung für den Winkel einer Linie ab `start`: vorige Linie, sonst die x-Achse.
fn basis_direction(sk: &Sketch, chain: Option<CurveId>, start: PointId) -> DVec2 {
    chain_basis(sk, chain, start).map_or(DVec2::X, |(_, d)| d)
}

impl SketchSession {
    /// Felder der aktuellen Stufe; nur bei geändertem Werkzeug oder Stand neu (dann leer).
    pub fn sync_input(&mut self, sk: &Sketch) {
        // Die Felder von Verschieben in 3D gibt es nur mit „3D-Skizze“ (Skizzen 10, A1).
        self.move3 = sk.three_d;
        let key = (
            Some(self.tool),
            self.planned_kind(),
            self.pending.clone(),
            // Ebene Formen in 3D zählen ihre Lagen wie die Stufen in der Ebene.
            self.pending_pos.len() + self.pending3.len(),
            self.pending_curves.len(),
            self.line_arc.is_some(),
            if self.tool == Tool::Pattern {
                self.pattern.stage
            } else {
                self.transform.stage
            },
            // Muster: Die Felder wechseln mit der Art des Kreismusters (Voll ohne Winkel).
            self.stage_fields(),
            // Zeichnen in 3D oder in der Ebene: Ein gesperrter Winkel hieße im anderen Weg etwas
            // anderes, darum sind die Felder beim Wechsel leer (Fix-Runde 1 Task 11).
            self.draw3,
        );
        if self.input.key == key {
            return;
        }
        // Ohne offene Punkte läuft kein Werkzeug mehr; was es getippt hatte, gilt nicht mehr.
        if self.pending.is_empty()
            && self.pending_pos.is_empty()
            && self.pending_curves.is_empty()
            && self.pending3.is_empty()
        {
            self.input.carried.clear();
        }
        // Muster: Wechselt nur die Art des Kreismusters (Voll ohne Winkel), bleibt, was in den
        // Feldern steht, die es weiter gibt.
        let mut old = if self.tool == Tool::Pattern {
            std::mem::take(&mut self.input.fields)
        } else {
            Vec::new()
        };
        self.input.fields = self
            .stage_fields()
            .iter()
            .map(|&kind| match old.iter().position(|f| f.kind == kind) {
                Some(i) => old.swap_remove(i),
                None => DrawField {
                    kind,
                    text: String::new(),
                    touched: false,
                    locked: None,
                    error: None,
                },
            })
            .collect();
        self.input.active = 0;
        self.input.key = key;
        self.input.minor_limit = self.minor_limit(sk);
    }

    /// Felder je Stufe: Linie Länge und Winkel, Rechteck Breite und Höhe, Kreis Durchmesser, Bogen
    /// erst Radius, dann Öffnungswinkel, Ellipse erst große, dann kleine Halbachse.
    fn stage_fields(&self) -> &'static [FieldKind] {
        use FieldKind as F;
        if self.line_arc.is_some() {
            return &[];
        }
        // Ebene Formen in 3D (Skizzen 10): nur das Rho des Kegelschnitts nach dem Scheitel.
        if self.draw3
            && let Some(kind) = self.planar3()
        {
            let rho = kind == crate::sketch_draw3::Planar3::Conic && self.pending3.len() == 3;
            if rho {
                return &[F::Rho];
            }
            // Kreis, Polygon und Rechteck: dieselben Felder je Stufe wie in 2D (A8).
            return kind
                .field_kind()
                .and_then(|k| k.stages().get(self.pending3.len()).copied())
                .unwrap_or(&[]);
        }
        if let Some(kind) = self.planned_kind() {
            return kind.stages().get(self.kind_stage()).copied().unwrap_or(&[]);
        }
        if self.tool == Tool::Pattern {
            return self.pattern_fields();
        }
        // Zeichnen in 3D mit Z-Sperre: nur die Höhe (Skizzen 10).
        if self.draw3
            && self.triad.lock_z
            && matches!(self.tool, Tool::Line | Tool::Point | Tool::Spline)
        {
            return &[F::ZDistance];
        }
        let (pts, pos) = (self.pending.len(), self.pending_pos.len());
        match self.tool {
            Tool::Offset if !self.pending_curves.is_empty() => &[F::OffsetDistance],
            // Mit „3D-Skizze“ dazu Z-Abstand, X- und Y-Winkel in der Reihenfolge von Fusion (A1).
            Tool::MoveCopy if self.transform.stage == TransformStage::Active && self.move3 => &[
                F::MoveX,
                F::MoveY,
                F::MoveZ,
                F::MoveAngleX,
                F::MoveAngleY,
                F::MoveAngle,
            ],
            Tool::MoveCopy if self.transform.stage == TransformStage::Active => {
                &[F::MoveX, F::MoveY, F::MoveAngle]
            }
            Tool::Scale if self.transform.stage == TransformStage::Active => &[F::ScaleFactor],
            Tool::Line if pts > 0 => &[F::Length, F::Angle],
            Tool::Rectangle if pos > 0 => &[F::Width, F::Height],
            Tool::Circle if pts > 0 => &[F::Diameter],
            Tool::Arc if pts == 1 => &[F::Radius],
            Tool::Arc if pts > 1 => &[F::Sweep],
            Tool::Ellipse if pts > 0 && pos == 0 => &[F::MajorAxis],
            Tool::Ellipse if pts > 0 => &[F::MinorAxis],
            _ => &[],
        }
    }

    fn minor_limit(&self, sk: &Sketch) -> Option<f64> {
        if self.tool != Tool::Ellipse {
            return None;
        }
        let m = sk.point_xy(*self.pending.first()?).ok()?;
        Some(self.pending_pos.first()?.distance(m) + sk.tolerance().linear)
    }

    /// Text des Felds `i`: Gültiges sperrt sofort, leer gibt frei, Ungültiges gibt frei und zeigt
    /// die Meldung (der Abschluss wird dann abgelehnt).
    pub fn type_field(&mut self, i: usize, text: &str, scope: &ParamScope) {
        self.input.follow_unit(scope);
        let limit = self.input.minor_limit;
        let Some(field) = self.input.fields.get_mut(i) else {
            return;
        };
        field.text = text.to_string();
        field.touched = true;
        // Muster: Die Formel (in Zoll auch „1 in“) kommt beim Abschluss an den Musterwert.
        if let Some(slot) = field.kind.pattern_slot() {
            let formula = resolve(text, field.kind.unit(), scope)
                .ok()
                .and_then(|(_, f)| f);
            self.pattern.typed_formula(slot, formula);
        }
        let Some(field) = self.input.fields.get_mut(i) else {
            return;
        };
        match read_field(field.kind, text, scope, limit) {
            Ok(locked) => {
                field.locked = locked;
                field.error = None;
            }
            Err(e) => {
                field.locked = None;
                field.error = Some(e);
            }
        }
        // Solange die Seitenzahl im Fehler steht, bleibt die letzte gültige (keine springende Vorschau).
        if field.kind == FieldKind::Sides && (field.locked.is_some() || text.trim().is_empty()) {
            self.input.sides = field.locked.map(|v| v as usize);
        }
        self.limit_radius_or_sweep(i);
    }

    /// Start und Ende legen die Sehne fest, also bestimmt beim 3-Punkt-Bogen-Langloch Radius oder
    /// Öffnungswinkel den Bogen: Das zweite getippte Feld `i` nennt die Regel.
    fn limit_radius_or_sweep(&mut self, i: usize) {
        if self.planned_kind() != Some(ToolKind::SlotThreePointArc) {
            return;
        }
        let both = self.input.locked(FieldKind::Radius).is_some()
            && self.input.locked(FieldKind::Sweep).is_some();
        if both && let Some(field) = self.input.fields.get_mut(i) {
            field.locked = None;
            field.error = Some(tr!("sketch-field-radius-or-sweep"));
        }
    }

    /// Nächstes oder (`back`) voriges Feld; die Sperren bleiben.
    pub fn next_field(&mut self, back: bool) {
        let n = self.input.fields.len();
        if n > 0 {
            let step = if back { n - 1 } else { 1 };
            self.input.active = (self.input.active + step) % n;
        }
    }

    /// Aktueller Wert des Felds der Art `kind` (mm oder Bogenmaß): die Sperre, sonst aus der
    /// Vorschau dieses Bilds. `None`, wenn die Stufe das Feld nicht hat oder kein Zeiger da ist.
    pub fn field_value(&self, sk: &Sketch, kind: FieldKind) -> Option<f64> {
        use FieldKind as F;
        let field = self.input.fields.iter().find(|f| f.kind == kind)?;
        if field.locked.is_some() {
            return field.locked;
        }
        if self.draw3 && self.planar3().is_some_and(|p| p.field_kind().is_some()) {
            return self.field_value_planar3(kind);
        }
        if self.planned_kind().is_some() {
            return self.kind_field_value(sk, kind);
        }
        if let Some(slot) = kind.pattern_slot() {
            return self.pattern_slot_value(slot);
        }
        if matches!(
            kind,
            F::MoveX
                | F::MoveY
                | F::MoveZ
                | F::MoveAngle
                | F::MoveAngleX
                | F::MoveAngleY
                | F::ScaleFactor
        ) {
            return self.transform_field_value(kind);
        }
        if self.draw3 {
            return self.field_value3(sk, kind);
        }
        let at = self.draw_cursor.as_ref()?.at;
        if kind == F::OffsetDistance {
            return self.offset_pointer_distance(sk, at);
        }
        if matches!(kind, F::Width | F::Height) {
            let size = at - *self.pending_pos.first()?;
            return Some(if kind == F::Width { size.x } else { size.y }.abs());
        }
        let &first = self.pending.first()?;
        let from = sk.point_xy(first).ok()?;
        let along = at - from;
        Some(match kind {
            // Mittelpunktlinie: Die Länge im Feld ist die ganze Linie (Skizzen 11a, A1).
            F::Length if self.is_midpoint_line() => 2.0 * along.length(),
            F::Length | F::Radius | F::MajorAxis => along.length(),
            F::Diameter => 2.0 * along.length(),
            F::Angle => {
                let basis = basis_direction(sk, self.line_chain, first);
                basis.perp_dot(along).abs().atan2(basis.dot(along))
            }
            F::Sweep => {
                let start = sk.point_xy(*self.pending.get(1)?).ok()? - from;
                let ccw = start.perp_dot(along).atan2(start.dot(along));
                // Im Uhrzeigersinn gezogen zeigt das Feld die Öffnung in diesem Sinn, wie Fusion
                // (Handtest 11a, Fund 5a), nicht 360° − Öffnung.
                let signed = if self.arc_cw() { -ccw } else { ccw };
                signed.rem_euclid(std::f64::consts::TAU)
            }
            F::MinorAxis => {
                let major = (*self.pending_pos.first()? - from).try_normalize()?;
                major.perp_dot(along).abs()
            }
            // Die Felder von Skizzen 4 zeigen ihre Vorschau selbst.
            F::Width
            | F::Height
            | F::Depth
            | F::Sides
            | F::Distance
            | F::Distance2
            | F::OffsetDistance
            | F::MoveX
            | F::MoveY
            | F::MoveZ
            | F::MoveAngle
            | F::MoveAngleX
            | F::MoveAngleY
            | F::ScaleFactor
            | F::PatternCount1
            | F::PatternSpacing1
            | F::PatternCount2
            | F::PatternSpacing2
            | F::PatternCount
            | F::PatternDistance
            | F::PatternStart
            | F::PatternAngle
            | F::Rho
            | F::ZDistance => return None,
        })
    }

    /// Die beiden Achsen der aktiven Triadenebene in Skizzenkoordinaten (erste: Bezug des Winkels).
    fn plane_axes3(&self) -> (DVec3, DVec3) {
        let (u, v) = self.triad.active.axes();
        (self.triad.axis(u), self.triad.axis(v))
    }

    /// [`field_value`](Self::field_value) beim Zeichnen in 3D: Länge vom Anfang der Linie, Winkel
    /// in der aktiven Ebene zu ihrer ersten Achse (0° bis 180°), Z-Abstand von der Stelle der
    /// Z-Sperre.
    fn field_value3(&self, sk: &Sketch, kind: FieldKind) -> Option<f64> {
        let cur = self.cursor3?;
        match kind {
            FieldKind::ZDistance => {
                let base = self.lock_from?;
                Some((cur.at - base).dot(self.triad.plane().1).abs())
            }
            FieldKind::Length | FieldKind::Angle => {
                let from = sk.point_xyz(*self.pending.first()?).ok()?;
                let d = cur.at - from;
                if kind == FieldKind::Length {
                    return Some(d.length() * self.line_length_factor());
                }
                let (u, v) = self.plane_axes3();
                Some(d.dot(v).abs().atan2(d.dot(u)))
            }
            _ => None,
        }
    }

    /// [`field_value`](Self::field_value) für Kreis, Polygon und Rechteck in 3D: gerechnet in der
    /// Triadenebene aus den gesetzten Lagen und dem Zeiger, wie in 2D.
    fn field_value_planar3(&self, kind: FieldKind) -> Option<f64> {
        use FieldKind as F;
        if kind == F::Sides {
            return Some(self.current_sides() as f64);
        }
        let tool = self.planar3()?.field_kind()?;
        let plane = self.plane3?;
        let q: Vec<DVec2> = self.pending3.iter().map(|h| plane.to2(h.at)).collect();
        let at = plane.to2(self.cursor3?.at);
        match (tool, q.as_slice(), kind) {
            (ToolKind::Rect2P, &[a], F::Width) => Some((at.x - a.x).abs()),
            (ToolKind::Rect2P, &[a], F::Height) => Some((at.y - a.y).abs()),
            (ToolKind::RectCenter, &[m], F::Width) => Some(2.0 * (at.x - m.x).abs()),
            (ToolKind::RectCenter, &[m], F::Height) => Some(2.0 * (at.y - m.y).abs()),
            (ToolKind::Rect3P, &[from], F::Width) => Some(from.distance(at)),
            (ToolKind::Rect3P | ToolKind::PolygonEdge, &[from], F::Angle) => {
                let along = at - from;
                Some(along.y.abs().atan2(along.x))
            }
            (ToolKind::Rect3P, &[a, b], F::Depth) => {
                Some((b - a).try_normalize()?.perp().dot(at - a).abs())
            }
            (ToolKind::Circle2P, &[from], F::Diameter) => Some(from.distance(at)),
            (ToolKind::CircleCenter, &[m], F::Diameter) => Some(2.0 * m.distance(at)),
            (ToolKind::PolygonInscribed | ToolKind::PolygonCircumscribed, &[m], F::Radius) => {
                Some(m.distance(at))
            }
            (ToolKind::PolygonEdge, &[from], F::Length) => Some(from.distance(at)),
            _ => None,
        }
    }

    /// Lage mit den gesperrten Größen von Kreis, Polygon und Rechteck in 3D, gerechnet in der
    /// Triadenebene wie in 2D (`kind_locked_position`); der Zeiger wählt Richtung und Seite.
    fn locked_planar3(&self, cur: &crate::sketch_draw3::Cursor3) -> Option<DVec3> {
        use FieldKind as F;
        let tool = self.planar3()?.field_kind()?;
        let plane = self.plane3?;
        let q: Vec<DVec2> = self.pending3.iter().map(|h| plane.to2(h.at)).collect();
        let (raw, at) = (plane.to2(cur.raw), plane.to2(cur.at));
        let locked = |kind| self.input.locked(kind);
        let toward = |from: DVec2| (at - from).try_normalize().or((raw - from).try_normalize());
        let result = match (tool, q.as_slice()) {
            (ToolKind::Circle2P, &[from]) => from + toward(from)? * locked(F::Diameter)?,
            (ToolKind::CircleCenter, &[m]) => m + toward(m)? * (locked(F::Diameter)? / 2.0),
            (ToolKind::PolygonInscribed | ToolKind::PolygonCircumscribed, &[m]) => {
                m + toward(m)? * locked(F::Radius)?
            }
            (ToolKind::PolygonEdge, &[from]) => match locked(F::Angle) {
                Some(angle) => locked_ray_to(from, DVec2::X, raw, locked(F::Length), angle),
                None => from + toward(from)? * locked(F::Length)?,
            },
            (ToolKind::Rect2P, &[a]) => {
                let (w, h) = (locked(F::Width), locked(F::Height));
                if w.is_none() && h.is_none() {
                    return None;
                }
                let size = at - a;
                DVec2::new(
                    w.map_or(at.x, |w| a.x + size.x.signum() * w),
                    h.map_or(at.y, |h| a.y + size.y.signum() * h),
                )
            }
            (ToolKind::RectCenter, &[m]) => {
                let (w, h) = (locked(F::Width), locked(F::Height));
                if w.is_none() && h.is_none() {
                    return None;
                }
                let size = at - m;
                DVec2::new(
                    w.map_or(at.x, |w| m.x + size.x.signum() * w / 2.0),
                    h.map_or(at.y, |h| m.y + size.y.signum() * h / 2.0),
                )
            }
            (ToolKind::Rect3P, &[from]) => {
                let len = locked(F::Width);
                match locked(F::Angle) {
                    Some(angle) => locked_ray_to(from, DVec2::X, raw, len, angle),
                    None => from + toward(from)? * len?,
                }
            }
            (ToolKind::Rect3P, &[a, b]) => {
                let depth = locked(F::Depth)?;
                let normal = (b - a).try_normalize()?.perp();
                let side = normal.dot(raw - a).signum();
                at + normal * (side * depth - normal.dot(at - a))
            }
            _ => return None,
        };
        Some(plane.to3(result))
    }

    /// Lage mit den gesperrten Größen beim Zeichnen in 3D; `None` ohne Sperre. Z-Abstand: von der
    /// Stelle der Z-Sperre entlang der Normale, die Seite wählt der Zeiger. Länge und Winkel der
    /// Linie: in der aktiven Ebene ab dem Anfang, der Winkel zur ersten Achse der Ebene, die Seite
    /// wählt der Zeiger (wie [`locked_ray`] in 2D).
    pub(crate) fn locked_position3(
        &self,
        sk: &Sketch,
        cur: &crate::sketch_draw3::Cursor3,
    ) -> Option<DVec3> {
        use FieldKind as F;
        let n = self.triad.plane().1;
        if self.triad.lock_z {
            let h = self.input.locked(F::ZDistance)?;
            let base = self.lock_from?;
            let side = if (cur.raw - base).dot(n) < 0.0 {
                -1.0
            } else {
                1.0
            };
            return Some(base + n * side * h);
        }
        if self.planar3().is_some() {
            return self.locked_planar3(cur);
        }
        if self.tool != Tool::Line {
            return None;
        }
        let from = sk.point_xyz(*self.pending.first()?).ok()?;
        // Mittelpunktlinie: Das Feld nennt die ganze Linie, der Zeiger liegt eine halbe entfernt.
        let (len, angle) = (
            self.input
                .locked(F::Length)
                .map(|l| l / self.line_length_factor()),
            self.input.locked(F::Angle),
        );
        if len.is_none() && angle.is_none() {
            return None;
        }
        let (u, v) = self.plane_axes3();
        let mut d = cur.raw - from;
        d -= n * d.dot(n);
        let Some(angle) = angle else {
            return Some(from + d.try_normalize().unwrap_or(u) * len?);
        };
        let side = if d.dot(v) < 0.0 { -1.0 } else { 1.0 };
        let ray = u * angle.cos() + v * side * angle.sin();
        let projected = d.dot(ray);
        let free = if projected > 0.0 {
            projected
        } else {
            d.length()
        };
        Some(from + ray * len.unwrap_or(free))
    }

    /// Letzter Schritt des aufgelösten Zeigers: Gesperrte Größen gewinnen immer. Trifft die
    /// Endlage dann das Fangziel oder die Hilfslinie nicht mehr, entfallen sie.
    pub(crate) fn apply_locks(&mut self, sk: &Sketch, cur: &mut DrawCursor) {
        self.sync_input(sk);
        let Some(at) = self.locked_position(sk, cur) else {
            return;
        };
        let tol = sk.tolerance().linear;
        cur.at = at;
        if cur.snap_at.is_some_and(|s| s.distance(at) > tol) {
            cur.snap = crate::sketch_state::Snap::None;
            cur.snap_at = None;
        }
        if cur.guides.x.is_some_and(|(_, x)| (at.x - x).abs() > tol) {
            cur.guides.x = None;
        }
        if cur.guides.y.is_some_and(|(_, y)| (at.y - y).abs() > tol) {
            cur.guides.y = None;
        }
        // Die Richtung steht jetzt fest, und ein Bogenanfang abseits des Punktes läuft nicht
        // tangential an ihm weiter.
        let angle = self.input.locked(FieldKind::Angle).is_some();
        let arc_start = self.tool == Tool::Arc && self.pending.len() == 1;
        if angle || (arc_start && cur.point(tol).is_none()) {
            cur.autos.clear();
        }
    }

    /// Lage mit allen gesperrten Größen; `None` ohne Sperre.
    fn locked_position(&self, sk: &Sketch, cur: &DrawCursor) -> Option<DVec2> {
        use FieldKind as F;
        if self.planned_kind().is_some() {
            return self.kind_locked_position(sk, cur);
        }
        let input = &self.input;
        let first = self
            .pending
            .first()
            .and_then(|&p| sk.point_xy(p).ok().map(|xy| (p, xy)));
        let toward = |from: DVec2| toward_pointer(cur, from);
        match self.tool {
            Tool::Line => {
                let (start, from) = first?;
                // Mittelpunktlinie: Das Feld nennt die ganze Linie, der Zeiger liegt eine halbe
                // entfernt.
                let len = input
                    .locked(F::Length)
                    .map(|l| l / self.line_length_factor());
                let angle = input.locked(F::Angle);
                let Some(angle) = angle else {
                    return Some(from + toward(from) * len?);
                };
                let basis = basis_direction(sk, self.line_chain, start);
                Some(locked_ray(from, basis, cur, len, angle))
            }
            Tool::Rectangle => {
                let &corner = self.pending_pos.first()?;
                let (w, h) = (input.locked(F::Width), input.locked(F::Height));
                if w.is_none() && h.is_none() {
                    return None;
                }
                let size = cur.at - corner;
                Some(DVec2::new(
                    w.map_or(cur.at.x, |w| corner.x + size.x.signum() * w),
                    h.map_or(cur.at.y, |h| corner.y + size.y.signum() * h),
                ))
            }
            Tool::Circle => {
                let (_, m) = first?;
                Some(m + toward(m) * (input.locked(F::Diameter)? / 2.0))
            }
            Tool::Arc => {
                let (_, m) = first?;
                match self.pending.get(1) {
                    None => Some(m + toward(m) * input.locked(F::Radius)?),
                    Some(&start) => {
                        let s = sk.point_xy(start).ok()?;
                        let sweep = input.locked(F::Sweep)?;
                        // Der Zug bestimmt den Sinn, das Feld nur die Öffnung.
                        Some(m + rotated(s - m, if self.arc_cw() { -sweep } else { sweep }))
                    }
                }
            }
            Tool::Ellipse => {
                let (_, m) = first?;
                match self.pending_pos.first() {
                    None => Some(m + toward(m) * input.locked(F::MajorAxis)?),
                    Some(&end) => {
                        let normal = (end - m).try_normalize()?.perp();
                        let side = normal.dot(cur.at - m).signum();
                        Some(m + normal * side * input.locked(F::MinorAxis)?)
                    }
                }
            }
            _ => None,
        }
    }

    /// Setzt den Punkt an der aufgelösten Lage; getippte Werte werden beim Abschluss der Kurve zu
    /// Maßen, die einer früheren Stufe warten bis dahin. Ohne getippte Werte wie
    /// [`click`](Self::click). Atomar: Ein ungültiges Feld oder ein widersprüchliches Maß lässt
    /// Entwurf und Sitzung, wie sie waren, nur `message` erklärt es. Ein überzähliges Maß wird
    /// anzeigend.
    pub fn commit_input(
        &mut self,
        sf: &mut SketchFeature,
        raw: DVec2,
        radius: f64,
        extend: bool,
        scope: &ParamScope,
    ) -> Result<(), String> {
        // Muster: Die Felder wirken schon in der Vorschau; ein Klick wählt Exemplare ab oder setzt
        // die Richtung, legt aber nichts an.
        if self.tool == Tool::Pattern {
            return self.click(&mut sf.sketch, raw, radius, extend);
        }
        // Skizzenbemaßung: Ein Klick daneben übernimmt das gesetzte Maß mit dem Wert im Feld (wie
        // Fusion); geht das nicht, bleibt das Feld offen und der Klick wählt nichts.
        self.accept_planned(sf, scope)?;
        self.sync_input(&sf.sketch);
        if let Some(e) = self.input.fields.iter().find_map(|f| f.error.clone()) {
            self.message = Some(Msg::Raw(e.clone()));
            return Err(e);
        }
        let typed = self.input.fields.iter().any(|f| f.locked.is_some());
        if !typed && self.input.carried.is_empty() {
            let result = self.click(&mut sf.sketch, raw, radius, extend);
            self.sync_input(&sf.sketch);
            return result;
        }
        let (saved_session, saved_draft) = (self.clone(), sf.clone());
        match self.commit_typed(sf, raw, radius, extend, scope) {
            Ok(()) => Ok(()),
            Err(e) => {
                let text = e.text();
                *self = saved_session;
                *sf = saved_draft;
                self.message = Some(e);
                Err(text)
            }
        }
    }

    /// Eingabe: [`commit_input`](Self::commit_input) dort, wo die Vorschau steht; ohne Zeiger nichts.
    pub fn commit_at_cursor(
        &mut self,
        sf: &mut SketchFeature,
        radius: f64,
        scope: &ParamScope,
    ) -> Result<(), String> {
        if self.draw3 {
            return self.commit_input3(sf, scope);
        }
        let raw = self.draw_cursor.as_ref().map(|c| c.raw).or(self.cursor);
        match raw {
            Some(raw) => self.commit_input(sf, raw, radius, false, scope),
            None => Ok(()),
        }
    }

    fn commit_typed(
        &mut self,
        sf: &mut SketchFeature,
        raw: DVec2,
        radius: f64,
        extend: bool,
        scope: &ParamScope,
    ) -> Result<(), Msg> {
        self.input.follow_unit(scope);
        let key = self.input.key.clone();
        let chain = self.line_chain;
        let mut typed = self.input.carried.clone();
        typed.extend(
            self.input
                .fields
                .iter()
                // Die Seitenzahl ist kein Maß; sie steht in `DrawInput::sides`. Rho liest der
                // Kegelschnitt, Verschieben und Maßstab lesen ihre Felder selbst.
                .filter(|f| {
                    f.locked.is_some()
                        && !matches!(
                            f.kind,
                            FieldKind::Sides
                                | FieldKind::Rho
                                | FieldKind::MoveX
                                | FieldKind::MoveY
                                | FieldKind::MoveZ
                                | FieldKind::MoveAngle
                                | FieldKind::MoveAngleX
                                | FieldKind::MoveAngleY
                                | FieldKind::ScaleFactor
                        )
                })
                .map(|f| (f.kind, f.text.clone())),
        );
        if let Err(text) = self.click(&mut sf.sketch, raw, radius, extend) {
            return Err(self.message.take().unwrap_or(Msg::Raw(text)));
        }
        let Some(created) = self.created.take() else {
            // Nächste Stufe: Die Werte warten; ohne Fortschritt bleibt alles, wie es war.
            self.sync_input(&sf.sketch);
            if self.input.key != key {
                self.input.carried = typed;
            }
            return Ok(());
        };
        // Der Versatz legt sein Maß selbst an (oder keins): Der getippte Text wird dessen Wert und
        // Formel, und was der Klick zu sagen hatte, bleibt stehen.
        if let Created::Offset(ids) = &created {
            let note = self.message.take();
            let text = typed.iter().find(|(k, _)| *k == FieldKind::OffsetDistance);
            if let (Some(id), Some((_, text))) = (ids.distance_dim, text) {
                let text = magnitude_text(text, scope)?;
                if let Err(text) = self.set_dimension_input(sf, id, &text, scope) {
                    return Err(self.message.take().unwrap_or(Msg::Raw(text)));
                }
            }
            if note.is_some() {
                self.message = note;
            }
            self.edit_label = Some(created.undo_label());
            self.sync_input(&sf.sketch);
            return Ok(());
        }
        let mut note = None;
        for (kind, text) in &typed {
            // Rundung und Fase: Wert und Formel gehören an das Maß, das schon da ist.
            if let Some(id) = created.existing_dimension(*kind) {
                if let Err(text) = self.set_dimension_input(sf, id, text, scope) {
                    return Err(self.message.take().unwrap_or(Msg::Raw(text)));
                }
                continue;
            }
            note = self
                .add_typed_dimension(sf, &created, *kind, text, chain, scope)?
                .or(note);
        }
        if note.is_some() {
            self.message = note;
        }
        self.edit_label = Some(created.undo_label());
        self.sync_input(&sf.sketch);
        Ok(())
    }

    /// Legt das Maß eines getippten Werts an. Widerspruch ist ein Fehler; `Some`: das Maß war
    /// überzählig und ist anzeigend, das ist die Meldung dazu. Ein überzähliger Öffnungswinkel
    /// entfällt samt seinen beiden Hilfslinien, die sonst keinen Zweck hätten.
    fn add_typed_dimension(
        &mut self,
        sf: &mut SketchFeature,
        created: &Created,
        kind: FieldKind,
        text: &str,
        chain: Option<CurveId>,
        scope: &ParamScope,
    ) -> Result<Option<Msg>, Msg> {
        let (value, _) = dimension_input(text, kind.unit(), scope)?;
        let prior = sf.sketch.clone();
        let overall = self.planned_kind() == Some(ToolKind::SlotOverall);
        let dim = dimension_kind(&mut sf.sketch, created, kind, chain, overall)?;
        self.add_dimension_valued(sf, prior, dim, value, kind, text, scope)
    }

    /// Legt das Maß `dim` (Art des Felds `kind`) mit dem getippten `value` und seinem Text an;
    /// `prior` ist der Stand vor dem Maß und seinen Hilfslinien. Wie
    /// [`add_typed_dimension`](Self::add_typed_dimension).
    #[allow(clippy::too_many_arguments)]
    fn add_dimension_valued(
        &mut self,
        sf: &mut SketchFeature,
        prior: Sketch,
        dim: ConstraintKind,
        value: f64,
        kind: FieldKind,
        text: &str,
        scope: &ParamScope,
    ) -> Result<Option<Msg>, Msg> {
        let dim = checked_value(&sf.sketch, &dim, value)?;
        let old = sf.sketch.measure(&dim);
        let id = sf.sketch.add_constraint(dim).map_err(err)?;
        let unsolved = sf.sketch.clone();
        let before = self.last_report.take();
        let report = sf.sketch.solve();
        let direct = match check_change(&report, before.as_ref(), &prior, Some(id)) {
            Some(_) => Err(crate::msg!("sketch-field-rejected")),
            None => Ok(()),
        };
        let redundant = report.redundant.contains(&id);
        if direct.is_ok() && redundant && kind == FieldKind::Sweep {
            sf.sketch = prior;
            self.last_report = before;
            return Ok(Some(crate::msg!("sketch-field-sweep-redundant")));
        }
        self.last_report = Some(report);
        self.guard_length(&mut sf.sketch, id, old, &unsolved, direct)?;
        if redundant {
            self.make_driven(&mut sf.sketch, id)?;
            return Ok(self.message.take());
        }
        if let Err(text) = self.set_dimension_input(sf, id, text, scope) {
            return Err(self.message.take().unwrap_or(Msg::Raw(text)));
        }
        Ok(None)
    }
}

impl SketchSession {
    /// [`commit_input`](Self::commit_input) beim Zeichnen in 3D: setzt den Punkt an der Lage von
    /// [`cursor3`](Self::cursor3) (mit den gesperrten Größen); entsteht eine Linie, werden die
    /// getippten Werte zu Maßen in 3D-Fassung: Länge `Distance`, Winkel `Angle` zur Hilfslinie
    /// entlang der ersten Achse der Triadenebene (nur wenn diese eine Achse der Skizze ist), der
    /// Z-Abstand `Distance`, wenn die Z-Sperre am Anfang der Linie begann. Atomar.
    pub fn commit_input3(
        &mut self,
        sf: &mut SketchFeature,
        scope: &ParamScope,
    ) -> Result<(), String> {
        self.input.follow_unit(scope);
        self.sync_input(&sf.sketch);
        if let Some(e) = self.input.fields.iter().find_map(|f| f.error.clone()) {
            self.message = Some(Msg::Raw(e.clone()));
            return Err(e);
        }
        let planar = self.planar3().is_some();
        // Kreis, Polygon und Rechteck führen die Werte früherer Stufen mit (wie in 2D).
        let mut typed: Vec<(FieldKind, String)> = if planar {
            self.input.carried.clone()
        } else {
            Vec::new()
        };
        typed.extend(
            self.input
                .fields
                .iter()
                .filter(|f| f.locked.is_some())
                .map(|f| (f.kind, f.text.clone())),
        );
        if typed.is_empty() {
            let result = self.click3(&mut sf.sketch);
            self.sync_input(&sf.sketch);
            return result;
        }
        let (saved_session, saved_draft) = (self.clone(), sf.clone());
        match self.commit_typed3(sf, &typed, scope) {
            Ok(()) => Ok(()),
            Err(e) => {
                let text = e.text();
                *self = saved_session;
                *sf = saved_draft;
                self.message = Some(e);
                Err(text)
            }
        }
    }

    fn commit_typed3(
        &mut self,
        sf: &mut SketchFeature,
        typed: &[(FieldKind, String)],
        scope: &ParamScope,
    ) -> Result<(), Msg> {
        let base = self.lock_from;
        let key = self.input.key.clone();
        let planar = self.planar3().is_some();
        if let Err(text) = self.click3(&mut sf.sketch) {
            return Err(self.message.take().unwrap_or(Msg::Raw(text)));
        }
        let Some(created) = self.created.take() else {
            // Nächste Stufe einer ebenen Form: Die Werte warten bis zum Abschluss.
            self.sync_input(&sf.sketch);
            if planar && self.input.key != key {
                self.input.carried = typed.to_vec();
            }
            return Ok(());
        };
        let mut note = None;
        if let Created::Line(line) = created {
            let (a, b) = line_ends(&sf.sketch, line)?;
            let tol = sf.sketch.tolerance().linear;
            let from_start =
                base.is_some_and(|q| sf.sketch.point_xyz(a).is_ok_and(|s| s.distance(q) <= tol));
            for (kind, text) in typed {
                let (value, _) = dimension_input(text, kind.unit(), scope)?;
                let prior = sf.sketch.clone();
                let dim = match kind {
                    FieldKind::Length => ConstraintKind::Distance(a, b, 0.0),
                    FieldKind::ZDistance if from_start => ConstraintKind::Distance(a, b, 0.0),
                    FieldKind::Angle => match self.angle3_dimension(&mut sf.sketch, line)? {
                        Some(dim) => dim,
                        None => continue,
                    },
                    _ => continue,
                };
                note = self
                    .add_dimension_valued(sf, prior, dim, value, *kind, text, scope)?
                    .or(note);
            }
        } else {
            // Kreis, Polygon und Rechteck: dieselben Maße wie in 2D, der Winkel gegen die erste
            // Achse der Triadenebene (nur eine Achse der Skizze trägt ihn, sonst gilt er allein).
            for (kind, text) in typed {
                if matches!(kind, FieldKind::Sides | FieldKind::Rho) {
                    continue;
                }
                let (value, _) = dimension_input(text, kind.unit(), scope)?;
                let prior = sf.sketch.clone();
                let first = match &created {
                    Created::Rectangle(r) => Some(r.lines[0]),
                    Created::Polygon { ids, .. } => ids.lines.first().copied(),
                    _ => None,
                };
                let dim = match (first, kind) {
                    (Some(line), FieldKind::Angle) => {
                        match self.angle3_dimension(&mut sf.sketch, line)? {
                            Some(dim) => dim,
                            None => continue,
                        }
                    }
                    // Der Abstand Mitte–Seite des umbeschriebenen Polygons ist der Radius seines
                    // Kreises an den Seitenmitten; „Abstand Punkt–Linie“ gibt es nicht an
                    // 3D-Geometrie.
                    (_, FieldKind::Radius) if matches!(created, Created::Polygon { .. }) => {
                        let Created::Polygon { ids, .. } = &created else {
                            continue;
                        };
                        ConstraintKind::Radius(ids.circle, 0.0)
                    }
                    _ => dimension_kind(&mut sf.sketch, &created, *kind, None, false)?,
                };
                note = self
                    .add_dimension_valued(sf, prior, dim, value, *kind, text, scope)?
                    .or(note);
            }
        }
        if note.is_some() {
            self.message = note;
        }
        self.edit_label = Some(created.undo_label());
        self.sync_input(&sf.sketch);
        Ok(())
    }

    /// Winkelmaß der 3D-Linie `line` zur ersten Achse der aktiven Triadenebene: über eine feste
    /// Hilfslinie entlang dieser Achse, wenn sie eine Achse der Skizze ist (Triade unverdreht oder
    /// um Vielfache von 90° gedreht); sonst `None`, die Linie liegt dann nur im getippten Winkel.
    fn angle3_dimension(
        &self,
        sk: &mut Sketch,
        line: CurveId,
    ) -> Result<Option<ConstraintKind>, Msg> {
        let (u, _) = self.plane_axes3();
        let Some(axis) = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .position(|a| u.dot(a) >= 1.0 - 1e-9)
        else {
            return Ok(None);
        };
        let helper = axis_reference_along(sk, axis)?;
        Ok(Some(ConstraintKind::Angle(helper, line, 0.0)))
    }
}

/// Hilfslinie entlang der Skizzenachse `axis` (0: x wie [`axis_reference`], 1: y, 2: z), einmal je
/// Skizze: eine Konstruktionslinie vom Ursprung 10 mm entlang der Achse mit festen Enden. Die
/// z-Achse hat 3D-Punkte mit `Fixed3`.
pub(crate) fn axis_reference_along(sk: &mut Sketch, axis: usize) -> Result<CurveId, Msg> {
    use ConstraintKind as K;
    if axis == 0 {
        return axis_reference(sk);
    }
    let end = if axis == 1 {
        DVec3::new(0.0, AXIS_HELPER_LENGTH, 0.0)
    } else {
        DVec3::new(0.0, 0.0, AXIS_HELPER_LENGTH)
    };
    let pinned = |p: PointId, q: DVec3| {
        sk.constraints().any(|(_, c)| {
            c.enabled
                && !c.driven
                && match c.kind {
                    K::Fixed(r, x, y) => r == p && q.z == 0.0 && x == q.x && y == q.y,
                    K::Fixed3(r, x, y, z) => r == p && DVec3::new(x, y, z) == q,
                    _ => false,
                }
        })
    };
    let found = sk.curves().find_map(|(c, data)| match data.kind {
        CurveKind::Line { a, b }
            if data.construction && pinned(a, DVec3::ZERO) && pinned(b, end) =>
        {
            Some(c)
        }
        _ => None,
    });
    if let Some(c) = found {
        return Ok(c);
    }
    let (a, b) = if axis == 1 {
        (
            sk.add_point(0.0, 0.0).map_err(err)?,
            sk.add_point(end.x, end.y).map_err(err)?,
        )
    } else {
        (
            sk.add_point3(DVec3::ZERO).map_err(err)?,
            sk.add_point3(end).map_err(err)?,
        )
    };
    let line = sk.add_line(a, b).map_err(err)?;
    sk.set_construction(line, true).map_err(err)?;
    for (p, q) in [(a, DVec3::ZERO), (b, end)] {
        let pin = if axis == 1 {
            K::Fixed(p, q.x, q.y)
        } else {
            K::Fixed3(p, q.x, q.y, q.z)
        };
        sk.add_constraint(pin).map_err(err)?;
    }
    Ok(line)
}

/// Das Maß der Art `kind` an der fertigen Kurve, noch ohne Wert. Winkel: `Angle(bezug, linie)`
/// oder `Angle(linie, bezug)`, je nachdem, zu welcher Seite die Linie abgeht, damit der Wert
/// positiv bleibt. Öffnungswinkel: zwei Konstruktionslinien Mitte→Start und Mitte→Ende. `overall`:
/// das Langloch „Gesamt“, seine Länge ist die Gesamtlänge (Skizzen 5, Entscheidung 12).
fn dimension_kind(
    sk: &mut Sketch,
    created: &Created,
    kind: FieldKind,
    chain: Option<CurveId>,
    overall: bool,
) -> Result<ConstraintKind, Msg> {
    use ConstraintKind as K;
    use FieldKind as F;
    Ok(match (created, kind) {
        (Created::Line(line), F::Length) => {
            let (a, b) = line_ends(sk, *line)?;
            K::Distance(a, b, 0.0)
        }
        (Created::Line(line), F::Angle) => line_angle(sk, *line, chain)?,
        (Created::Rectangle(r), F::Width) => K::Distance(r.points[0], r.points[1], 0.0),
        (Created::Rectangle(r), F::Height | F::Depth) => K::Distance(r.points[1], r.points[2], 0.0),
        (Created::Rectangle(r), F::Angle) => line_angle(sk, r.lines[0], chain)?,
        (Created::Circle(c), F::Diameter) => K::Diameter(*c, 0.0),
        // „2 Tangenten“ tippt den Radius (Skizzen 11a).
        (Created::Circle(c), F::Radius) => K::Radius(*c, 0.0),
        (Created::Arc(c), F::Radius) => K::Radius(*c, 0.0),
        (Created::Arc(c), F::Sweep) => sweep_dimension(sk, *c)?,
        // Umbeschrieben gibt die Größe den Abstand Mitte–Seite an, einbeschrieben den Radius.
        (
            Created::Polygon {
                ids,
                inscribed: true,
            },
            F::Radius,
        ) => K::Radius(ids.circle, 0.0),
        (Created::Polygon { ids, .. }, F::Radius) => {
            K::DistancePointLine(ids.center, ids.lines[0], 0.0)
        }
        (Created::Polygon { ids, .. }, F::Length) => K::Distance(ids.points[0], ids.points[1], 0.0),
        // Der Kantenwinkel ist der Winkel der ersten Kante gegen die Waagerechte, wie bei der Linie.
        (Created::Polygon { ids, .. }, F::Angle) => line_angle(sk, ids.lines[0], chain)?,
        (Created::Slot(ids), F::Length) if overall => {
            K::SlotOverall(ids.centers[0], ids.centers[1], ids.caps[0], 0.0)
        }
        (Created::Slot(ids), F::Length) => K::Distance(ids.centers[0], ids.centers[1], 0.0),
        (Created::Slot(ids), F::Width) => K::Diameter(ids.caps[0], 0.0),
        (Created::ArcSlot(ids), F::Radius) => K::Radius(ids.axis, 0.0),
        (Created::ArcSlot(ids), F::Sweep) => sweep_dimension(sk, ids.axis)?,
        (Created::ArcSlot(ids), F::Width) => K::Diameter(ids.caps[0], 0.0),
        (Created::Ellipse(c), F::MajorAxis) => K::EllipseMajor(*c, 0.0),
        (Created::Ellipse(c), F::MinorAxis) => K::EllipseMinor(*c, 0.0),
        _ => return Err(crate::msg!("sketch-field-rejected")),
    })
}

/// Der Öffnungswinkel des Bogens `arc`: über zwei neue Konstruktionslinien Mitte→Start und Mitte→Ende.
fn sweep_dimension(sk: &mut Sketch, arc: CurveId) -> Result<ConstraintKind, Msg> {
    let Some(CurveKind::Arc { center, start, end }) = sk.curve(arc).map(|d| d.kind.clone()) else {
        return Err(crate::msg!("sketch-field-rejected"));
    };
    let first = sk.add_line(center, start).map_err(err)?;
    let second = sk.add_line(center, end).map_err(err)?;
    sk.set_construction(first, true).map_err(err)?;
    sk.set_construction(second, true).map_err(err)?;
    Ok(ConstraintKind::Angle(first, second, 0.0))
}

/// Der Winkel der Linie zur vorigen Linie der Kette, sonst zur Achshilfe.
fn line_angle(
    sk: &mut Sketch,
    line: CurveId,
    chain: Option<CurveId>,
) -> Result<ConstraintKind, Msg> {
    let (a, b) = line_ends(sk, line)?;
    let (from, to) = (sk.point_xy(a).map_err(err)?, sk.point_xy(b).map_err(err)?);
    if from.distance(to) <= sk.tolerance().linear {
        return Err(crate::msg!("sketch-field-positive"));
    }
    let (basis, dir) = match chain_basis(sk, chain, a) {
        Some(found) => found,
        None => (axis_reference(sk)?, DVec2::X),
    };
    Ok(if dir.perp_dot(to - from) < 0.0 {
        ConstraintKind::Angle(line, basis, 0.0)
    } else {
        ConstraintKind::Angle(basis, line, 0.0)
    })
}

fn line_ends(sk: &Sketch, line: CurveId) -> Result<(PointId, PointId), Msg> {
    match sk.curve(line).map(|d| &d.kind) {
        Some(CurveKind::Line { a, b }) => Ok((*a, *b)),
        _ => Err(crate::msg!("sketch-field-rejected")),
    }
}
