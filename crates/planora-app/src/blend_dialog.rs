//! Fenster „Verrunden“ bzw. „Fase“ (Menü „Bearbeiten“, Spec §6): Kante im Fenster anklicken,
//! Maße eintragen, Art wählen, „Erzeugen“. Zahlen nehmen Komma und Punkt an.

use crate::browser::error_color;
use crate::dialog::{Dialog, DialogSize};
use crate::formula_field::{
    FieldInput, FormulaField, TextUnit, classify, eval_shown, exact_field_text, names_hint,
    number_from_unit, resolve_kept, stored_formula, text_from_unit, value_field_text,
};
use crate::msg::{Msg, MsgArg};
use crate::selection::SelectMode;
use crate::sketch_view::{format_number, parse_number};
use crate::state::{AppState, MAX_COORD_MM};
use crate::theme;
use planora_feature::role_label;
use planora_feature::{
    BlendArt, FieldKey, Formulas, MAX_CHAMFER_ANGLE_DEG, MIN_CHAMFER_ANGLE_DEG, ParamScope,
    ParamUnit,
};
use planora_i18n::{DisplayUnit, current_unit, tr};
use planora_kernel::blend::chain::is_flat;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::blend::{MAX_RADIUS_POINTS, min_blend_size_request};
use planora_kernel::{BlendKind, Edge, Id, Solid};
use planora_math::Tolerance;
use planora_render::{EdgeRef, FaceRef, Pick};

/// Meldung, solange keine Kante angeklickt ist.
pub fn no_edge() -> Msg {
    crate::msg!("blend-no-edge")
}

/// Vorgabe der Maße (Radius, Abstände, auch des zweiten Abstands bei „Fase: zwei Abstände“)
/// in mm.
const DEFAULT_SIZE_MM: f64 = 1.0;

/// Vorgabe der Maße als Feldtext in der Anzeigeeinheit („1“, in Zoll „0,03937“). Steht sie
/// unverändert im Feld, gilt genau [`DEFAULT_SIZE_MM`] (ohne Formel).
fn default_size() -> String {
    value_field_text(DEFAULT_SIZE_MM, ParamUnit::Length)
}

/// Länge eines Zahlenfelds ohne Formeln (Radius eines Punkts) in mm: die unveränderte Vorgabe
/// genau, sonst die Zahl in der Anzeigeeinheit.
fn plain_length(text: &str) -> Option<f64> {
    if text.trim() == default_size() {
        return Some(DEFAULT_SIZE_MM);
    }
    parse_number(text).map(|v| current_unit().from_display(v))
}
/// Vorgabe des Fasenwinkels bei „Fase: Abstand und Winkel“ in Grad.
const DEFAULT_ANGLE: &str = "45";
/// Dasselbe als Zahl (Umwandlung einer bestehenden Fase).
const DEFAULT_ANGLE_DEG: f64 = 45.0;

/// Art im Fenster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtChoice {
    Rundung,
    RundungVariabel,
    FaseGleich,
    FaseZwei,
    FaseWinkel,
}

impl ArtChoice {
    pub fn label(self) -> String {
        match self {
            ArtChoice::Rundung => tr!("blend-art-round"),
            ArtChoice::RundungVariabel => tr!("blend-art-variable"),
            ArtChoice::FaseGleich => tr!("blend-art-chamfer-equal"),
            ArtChoice::FaseZwei => tr!("blend-art-chamfer-two"),
            ArtChoice::FaseWinkel => tr!("blend-art-chamfer-angle"),
        }
    }

    /// Bezeichnungen der Maßfelder (das zweite fehlt bei Rundung und gleicher Fase).
    pub fn fields(self) -> (String, Option<String>) {
        let (a, b) = self.field_labels();
        (a.text(), b.as_ref().map(Msg::text))
    }

    /// Wie [`ArtChoice::fields`], als Grund: Meldungen, die das Fenster behält, tragen die
    /// Bezeichnung so und übersetzen sie erst beim Zeichnen.
    pub fn field_labels(self) -> (Msg, Option<Msg>) {
        use crate::msg;
        match self {
            ArtChoice::Rundung | ArtChoice::RundungVariabel => (msg!("blend-field-radius"), None),
            ArtChoice::FaseGleich => (msg!("blend-field-distance"), None),
            ArtChoice::FaseZwei => (
                msg!("blend-field-distance-1"),
                Some(msg!("blend-field-distance-2")),
            ),
            ArtChoice::FaseWinkel => (
                msg!("blend-field-distance"),
                Some(msg!("blend-field-angle")),
            ),
        }
    }

    /// Formelfelder zu [`ArtChoice::fields`] (die variable Rundung nimmt keine Formeln, ihr
    /// Eintrag wird nicht benutzt).
    pub fn keys(self) -> (FieldKey, Option<FieldKey>) {
        match self {
            ArtChoice::Rundung | ArtChoice::RundungVariabel => (FieldKey::Radius, None),
            ArtChoice::FaseGleich => (FieldKey::Abstand, None),
            ArtChoice::FaseZwei => (FieldKey::Abstand1, Some(FieldKey::Abstand2)),
            ArtChoice::FaseWinkel => (FieldKey::Abstand, Some(FieldKey::Winkel)),
        }
    }

    /// Art einer bestehenden Verrundung.
    pub fn of(art: &BlendArt) -> ArtChoice {
        match art {
            BlendArt::Rundung { .. } => ArtChoice::Rundung,
            BlendArt::RundungVariabel { .. } => ArtChoice::RundungVariabel,
            BlendArt::FaseGleich { .. } => ArtChoice::FaseGleich,
            BlendArt::FaseZwei { .. } => ArtChoice::FaseZwei,
            BlendArt::FaseWinkel { .. } => ArtChoice::FaseWinkel,
        }
    }

    /// `art` in diese Art umwandeln: das erste Maß bleibt, fehlende Werte bekommen Vorgaben.
    pub fn convert(self, art: &BlendArt) -> BlendArt {
        let first = match art {
            BlendArt::Rundung { radius } => *radius,
            BlendArt::RundungVariabel { punkte } => punkte.first().map_or(1.0, |p| p.1),
            BlendArt::FaseGleich { abstand } | BlendArt::FaseWinkel { abstand, .. } => *abstand,
            BlendArt::FaseZwei { abstand1, .. } => *abstand1,
        };
        match self {
            ArtChoice::Rundung => BlendArt::Rundung { radius: first },
            ArtChoice::RundungVariabel => BlendArt::RundungVariabel {
                punkte: vec![(0.0, first), (100.0, first)],
            },
            ArtChoice::FaseGleich => BlendArt::FaseGleich { abstand: first },
            ArtChoice::FaseZwei => BlendArt::FaseZwei {
                abstand1: first,
                abstand2: first,
            },
            ArtChoice::FaseWinkel => BlendArt::FaseWinkel {
                abstand: first,
                winkel: DEFAULT_ANGLE_DEG,
            },
        }
    }

    /// Hängt das Ergebnis von der Wahl der Fläche 1 ab?
    pub fn uses_first_face(self) -> bool {
        matches!(self, ArtChoice::FaseZwei | ArtChoice::FaseWinkel)
    }
}

/// Meldung, wenn ein variabler Radius schon die höchste Zahl Punkte hat.
pub fn too_many_points() -> Msg {
    crate::msg!("blend-too-many-points", max = MAX_RADIUS_POINTS)
}

/// Neuer Punkt in der Mitte des größten Abstands (Position, Radius als Mittel der Nachbarn).
/// Bei schon [`MAX_RADIUS_POINTS`] Punkten ohne Wirkung mit Meldung [`too_many_points`].
pub fn insert_point(points: &mut Vec<(f64, f64)>) -> Result<(), Msg> {
    if points.len() >= MAX_RADIUS_POINTS {
        return Err(too_many_points());
    }
    if points.len() < 2 {
        return Ok(());
    }
    let k = (0..points.len() - 1)
        .max_by(|&a, &b| {
            (points[a + 1].0 - points[a].0).total_cmp(&(points[b + 1].0 - points[b].0))
        })
        .unwrap_or(0);
    let (p, q) = (points[k], points[k + 1]);
    points.insert(k + 1, (0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1)));
    Ok(())
}

/// Kleinstes Maß in mm, das der Kern für diesen Körper und diese Art zulässt.
pub fn min_size_for(solid: &Solid, variable: bool, tol: &Tolerance) -> f64 {
    let kind = if variable {
        BlendKind::VariableFillet { points: Vec::new() }
    } else {
        BlendKind::Fillet { radius: 1.0 }
    };
    min_blend_size_request(solid, &kind, tol)
}

/// Zahl für Meldungen, in der Anzeigeeinheit: Dezimaltrenner der Sprache, ohne überflüssige
/// Nullen (in mm).
pub fn min_text(v: f64) -> String {
    if planora_i18n::current_unit() == planora_i18n::DisplayUnit::Millimeter {
        crate::msg::plain_number(v)
    } else {
        planora_i18n::len_arg(v, String::new())
    }
}

/// Prüft die Maße (Radien, Abstände) gegen das Mindestmaß des Kerns.
pub fn check_min_sizes(art: &BlendArt, min: f64) -> Result<(), Msg> {
    use crate::msg;
    let sizes: Vec<(Msg, f64)> = match art {
        BlendArt::Rundung { radius } => vec![(msg!("blend-field-radius"), *radius)],
        BlendArt::RundungVariabel { punkte } => punkte
            .iter()
            .enumerate()
            .map(|(k, p)| (msg!("blend-field-radius-n", n = k + 1), p.1))
            .collect(),
        BlendArt::FaseGleich { abstand } | BlendArt::FaseWinkel { abstand, .. } => {
            vec![(msg!("blend-field-distance"), *abstand)]
        }
        BlendArt::FaseZwei { abstand1, abstand2 } => vec![
            (msg!("blend-field-distance-1"), *abstand1),
            (msg!("blend-field-distance-2"), *abstand2),
        ],
    };
    match sizes.into_iter().find(|(_, v)| *v < min) {
        Some((label, _)) => Err(crate::msg!(
            "blend-too-small",
            label = label,
            min = MsgArg::Len(min),
            unit = MsgArg::Unit
        )),
        None => Ok(()),
    }
}

/// Namen der beiden Flächen an der Kante `edge` (die erste ist die Vorgabe für Fläche 1).
pub fn face_pair(solid: &Solid, edge: Id<Edge>) -> Option<(String, String)> {
    let uses = edge_uses(solid, edge);
    (uses.len() >= 2).then(|| {
        (
            face_name(solid, uses[0].face),
            face_name(solid, uses[1].face),
        )
    })
}

/// Macht an allen Kanten die Fläche mit der Rolle `role` zu Fläche 1 (Kanten ohne diese Rolle
/// bleiben unverändert).
pub fn set_first_face(refs: &mut [planora_feature::EdgeRef], role: &str) {
    for r in refs {
        if r.a.role != role && r.b.role == role {
            std::mem::swap(&mut r.a, &mut r.b);
        }
    }
}

/// Offenes Fenster „Verrunden“ oder „Fase“.
#[derive(Clone, Debug)]
pub struct BlendDialog {
    pub art: ArtChoice,
    pub first: String,
    pub second: String,
    unit: TextUnit,
    pub tangentenkette: bool,
    /// Punkte der variablen Rundung: Position in % und Radius.
    pub points: Vec<(String, String)>,
    /// Rolle der gewählten Fläche 1 (nur bei „zwei Abstände“ und „Abstand und Winkel“);
    /// `None`: die erste Fläche der Kante.
    pub first_face: Option<String>,
    /// Die beim Öffnen gewählten Kanten und Flächen sind schon in die Markierung übernommen.
    seeded: bool,
    /// Je beim Öffnen gewählter Fläche ihre markierten Kanten (samt Ketten): Solange alle markiert
    /// sind, zählt das Fenster sie als eine Fläche.
    faces: Vec<Vec<EdgeRef>>,
    /// Beim Öffnen blieben Kanten anderer Körper weg: der Hinweis dazu und die Markierung, für die
    /// er gilt (ändert sie sich, geht er).
    left_out: Option<(Vec<EdgeRef>, Msg)>,
    error: Option<Msg>,
    /// Als Verrunden geöffnet (sonst als Fase): Platz und Kennung des Fensters bleiben beim
    /// Wechsel der Art fest, sonst spränge ein abgedockter Dialog ins Hauptfenster oder an den
    /// gemerkten Platz der anderen Art.
    opened_as_fillet: bool,
}

/// Zulässiges Maß: größer als null, höchstens `MAX_COORD_MM`.
fn size_ok(v: f64) -> bool {
    v > 0.0 && v <= MAX_COORD_MM
}

/// Zulässiger Fasenwinkel in Grad (Grenzen wie im Dokument und im Kernel eingeschlossen).
fn angle_ok(w: f64) -> bool {
    (MIN_CHAMFER_ANGLE_DEG..=MAX_CHAMFER_ANGLE_DEG).contains(&w)
}

fn size_message(label: &Msg, text: &str) -> Msg {
    let label = label.clone();
    crate::msg!("blend-size-invalid", label = label, text = text)
}

/// Meldung bei einem unzulässigen Fasenwinkel.
fn angle_msg(text: &str) -> Msg {
    crate::msg!(
        "blend-angle-invalid",
        min = format!("{MIN_CHAMFER_ANGLE_DEG:.0}"),
        max = format!("{MAX_CHAMFER_ANGLE_DEG:.0}"),
        text = text
    )
}

/// Text der Meldung bei einem unzulässigen Fasenwinkel (in der aktuellen Sprache).
pub fn angle_message(text: &str) -> String {
    angle_msg(text).text()
}

/// Liest ein Feld: Zahl oder Formel (in `unit`, mit den Parametern `scope`), geprüft mit `ok`;
/// ein unzulässiger Wert ergibt `bad()`, eine fehlerhafte Formel „{label}: {Meldung}“. Ohne
/// Parameter gilt ein Text, der sich nicht auswerten lässt, wie bisher als ungültige Zahl
/// (`bad()`, etwa bei „nan“).
fn read_field(
    label: &Msg,
    text: &str,
    unit: ParamUnit,
    scope: &ParamScope,
    ok: fn(f64) -> bool,
    bad: impl Fn() -> Msg,
) -> Result<(f64, Option<String>), Msg> {
    let display = current_unit();
    if let Some(FieldInput::Formula(f)) = classify(text) {
        match eval_shown(&f, unit, scope) {
            Ok(v) if ok(v) => {
                let stored = stored_formula(&f, unit, scope)
                    .map_err(|e| crate::msg!("field-error", label = label.clone(), error = e))?;
                return Ok((v, Some(stored)));
            }
            Ok(_) => return Err(bad()),
            Err(e) if !scope.names().is_empty() => {
                return Err(crate::msg!("field-error", label = label.clone(), error = e));
            }
            Err(_) => return Err(bad()),
        }
    }
    match parse_number(text) {
        Some(_) if unit == ParamUnit::Length && display != DisplayUnit::Millimeter => {
            // Reine Länge in der Anzeigeeinheit: gespeichert mit Zeichen („0,1 in“); die
            // unveränderte Vorgabe gilt genau, ohne Formel.
            match resolve_kept(text, unit, scope, DEFAULT_SIZE_MM, None) {
                Ok((mm, formula)) if ok(mm) => Ok((mm, formula)),
                _ => Err(bad()),
            }
        }
        Some(v) if ok(v) => Ok((v, None)),
        _ => Err(bad()),
    }
}

impl BlendDialog {
    pub fn fillet() -> Self {
        BlendDialog {
            art: ArtChoice::Rundung,
            first: default_size(),
            second: String::new(),
            unit: TextUnit::now(),
            tangentenkette: true,
            points: Vec::new(),
            first_face: None,
            seeded: false,
            faces: Vec::new(),
            left_out: None,
            error: None,
            opened_as_fillet: true,
        }
    }

    pub fn chamfer() -> Self {
        BlendDialog {
            art: ArtChoice::FaseGleich,
            first: default_size(),
            second: DEFAULT_ANGLE.into(),
            unit: TextUnit::now(),
            tangentenkette: true,
            points: Vec::new(),
            first_face: None,
            seeded: false,
            faces: Vec::new(),
            left_out: None,
            error: None,
            opened_as_fillet: false,
        }
    }

    pub fn variable() -> Self {
        BlendDialog {
            art: ArtChoice::RundungVariabel,
            points: vec![("0".into(), default_size()), ("100".into(), default_size())],
            ..BlendDialog::fillet()
        }
    }

    /// Rechnet die Texte um, wenn die Anzeigeeinheit umgestellt wurde; die Maße bleiben.
    fn follow_unit(&mut self, scope: &ParamScope) {
        let Some(from) = self.unit.changed() else {
            return;
        };
        let kept = Some((DEFAULT_SIZE_MM, None));
        self.first = text_from_unit(&self.first, ParamUnit::Length, scope, from, kept);
        if self.art.keys().1 == Some(FieldKey::Abstand2) {
            self.second = text_from_unit(&self.second, ParamUnit::Length, scope, from, kept);
        }
        for (_, radius) in &mut self.points {
            *radius = number_from_unit(radius, from, DEFAULT_SIZE_MM);
        }
    }

    /// Punkt in der Mitte des größten Abstands einfügen (ungültige Felder: ans Ende, 100 %).
    pub fn add_point(&mut self) {
        if self.points.len() >= MAX_RADIUS_POINTS {
            self.error = Some(too_many_points());
            return;
        }
        let mm = current_unit() == DisplayUnit::Millimeter;
        // Außerhalb von mm wird in mm gerechnet (Radius aus der Anzeigeeinheit).
        let parsed: Option<Vec<(f64, f64)>> = self
            .points
            .iter()
            .map(|(p, r)| {
                let r = if mm {
                    parse_number(r)?
                } else {
                    plain_length(r)?
                };
                Some((parse_number(p)?, r))
            })
            .collect();
        match parsed {
            Some(mut pts) if pts.len() >= 2 => {
                let before = pts.clone();
                if let Err(e) = insert_point(&mut pts) {
                    self.error = Some(e);
                    return;
                }
                if mm {
                    self.points = pts
                        .iter()
                        .map(|(p, r)| (format_number(*p, 2), format_number(*r, 3)))
                        .collect();
                } else {
                    // Die vorhandenen Texte bleiben; der neue Radius steht verlustfrei da
                    // (keine Rundung auf 0,001 in).
                    let at = (0..before.len())
                        .find(|&i| pts[i] != before[i])
                        .unwrap_or(before.len());
                    let (p, r) = pts[at];
                    self.points.insert(
                        at,
                        (format_number(p, 2), exact_field_text(r, ParamUnit::Length)),
                    );
                }
            }
            _ => self.points.push(("100".into(), default_size())),
        }
    }

    /// Punkt `i` entfernen; mindestens zwei bleiben.
    pub fn remove_point(&mut self, i: usize) {
        if self.points.len() > 2 && i < self.points.len() {
            self.points.remove(i);
            if self.error == Some(too_many_points()) {
                self.error = None;
            }
        }
    }

    pub fn title(&self) -> String {
        if matches!(self.art, ArtChoice::Rundung | ArtChoice::RundungVariabel) {
            tr!("blend-fillet-title")
        } else {
            tr!("blend-chamfer-title")
        }
    }

    /// Platz zum Abdocken: Verrunden und Fase stehen getrennt (je Befehl, wie Fusion). Fest
    /// nach dem Befehl, mit dem das Fenster geöffnet wurde, auch wenn die Art danach wechselt.
    pub fn dock_key(&self) -> &'static str {
        if self.opened_as_fillet {
            "fillet"
        } else {
            "chamfer"
        }
    }

    /// Feste Kennung des Fensters (hängt nicht vom übersetzten Titel ab, damit es beim
    /// Sprachwechsel nicht springt, und nicht von der gewählten Art, damit es beim Wechsel
    /// zwischen Rundung und Fase stehen bleibt).
    pub fn window_id(&self) -> egui::Id {
        egui::Id::unique(("blend_dialog", self.opened_as_fillet))
    }

    /// Die Meldung im Fenster in der aktuellen Sprache.
    pub fn error(&self) -> Option<String> {
        let left_out = self.left_out.as_ref().map(|(_, m)| m);
        self.error.as_ref().or(left_out).map(Msg::text)
    }

    /// Wechselt die Art. Das zweite Maß bekommt dabei die Vorgabe der neuen Art (sonst stünde
    /// nach „Abstand und Winkel“ bei „zwei Abstände“ noch 45 mm).
    pub fn set_art(&mut self, art: ArtChoice) {
        if self.art == art {
            return;
        }
        // Das erste Maß bleibt: beim Wechsel von „variabel“ der Radius des ersten Punkts,
        // beim Wechsel zu „variabel“ zwei Punkte mit diesem Radius.
        if self.art == ArtChoice::RundungVariabel
            && let Some((_, r)) = self.points.first()
        {
            self.first = r.clone();
        }
        self.art = art;
        self.second = match art {
            ArtChoice::FaseZwei => default_size(),
            ArtChoice::FaseWinkel => DEFAULT_ANGLE.into(),
            ArtChoice::Rundung | ArtChoice::RundungVariabel | ArtChoice::FaseGleich => {
                String::new()
            }
        };
        if art == ArtChoice::RundungVariabel {
            self.points = vec![
                ("0".into(), self.first.clone()),
                ("100".into(), self.first.clone()),
            ];
        }
        if !art.uses_first_face() {
            self.first_face = None;
        }
    }

    /// Gewählte Kanten: die markierten (alle aus einem Körper), sonst die angeklickte Kante.
    pub fn chosen_edges(&self, state: &AppState) -> Option<(usize, Vec<Id<Edge>>)> {
        if let Some(first) = state.marked_edges.first() {
            let edges = state
                .marked_edges
                .iter()
                .filter(|m| m.body == first.body)
                .map(|m| m.edge)
                .collect();
            return Some((first.body, edges));
        }
        match state.primary_pick() {
            Some(Pick::Edge(EdgeRef { body, edge })) => Some((body, vec![edge])),
            _ => None,
        }
    }

    /// Kleinstes Maß des Kerns für den gewählten Körper und die gewählte Art.
    pub fn min_size(&self, state: &AppState) -> Option<f64> {
        let (body, _) = self.chosen_edges(state)?;
        let solid = &state.bodies.get(body)?.solid;
        Some(min_size_for(
            solid,
            self.art == ArtChoice::RundungVariabel,
            &state.kernel.tolerance,
        ))
    }

    /// Namen der beiden Flächen an der ersten gewählten Kante (Fläche 1 zur Wahl).
    pub fn faces(&self, state: &AppState) -> Option<(String, String)> {
        let (body, edges) = self.chosen_edges(state)?;
        face_pair(&state.bodies.get(body)?.solid, *edges.first()?)
    }

    /// Beendet das Markieren (Fenster geschlossen).
    pub fn finish(&self, state: &mut AppState) {
        state.edge_picking = false;
        state.clear_edge_marks();
    }

    /// Übernimmt beim Öffnen alle in der Ansicht gewählten Kanten und Flächen (wie Fusion), jede
    /// Kante mit `chain_marking` samt ihrer Tangentenkette; eine Fläche steht für ihre Kanten
    /// außer Nähten und glatten Übergängen. Danach gilt nur noch die Wahl des Fensters. Eine
    /// Rundung gehört zu einem Körper: Es gilt der Körper des zuletzt gewählten Elements, und das
    /// Fenster sagt, dass die anderen Kanten nicht dabei sind.
    fn take_selection(&mut self, state: &mut AppState) {
        let mut all: Vec<EdgeRef> = Vec::new();
        let mut faces: Vec<Vec<EdgeRef>> = Vec::new();
        for p in state.selection.items() {
            match p {
                Pick::Edge(e) => all.push(*e),
                Pick::Face(f) => {
                    let edges = Self::edges_of_face(state, *f);
                    all.extend(&edges);
                    faces.push(edges);
                }
                _ => {}
            }
        }
        let Some(body) = all.last().map(|e| e.body) else {
            return;
        };
        let own: Vec<EdgeRef> = all.iter().filter(|e| e.body == body).copied().collect();
        state.set_selection(None);
        state.window_edge_marks(&own, SelectMode::Replace);
        state.selected_body = Some(body);
        faces.retain(|f| f.first().is_some_and(|e| e.body == body));
        self.faces = faces
            .iter()
            .map(|f| f.iter().flat_map(|e| state.edge_group(*e)).collect())
            .collect();
        self.left_out = Self::mixed_bodies(state, &all).map(|m| (state.marked_edges.clone(), m));
    }

    /// Die Kanten der Fläche `f`, die sich verrunden lassen: ohne Nähte und ohne Kanten, über die
    /// sie glatt in die Nachbarfläche übergeht.
    fn edges_of_face(state: &AppState, f: FaceRef) -> Vec<EdgeRef> {
        let Some(b) = state.bodies.get(f.body) else {
            return Vec::new();
        };
        crate::state::face_edges(&b.solid, f.face)
            .unwrap_or_default()
            .into_iter()
            .filter(|&e| !is_flat(&b.solid, e))
            .map(|edge| EdgeRef { body: f.body, edge })
            .collect()
    }

    /// Zeile zur Auswahl: „Gewählte Kanten: 3“ oder, mit einer vorab gewählten Fläche,
    /// „Gewählt: 1 Fläche, 2 Kanten“; `None` ohne Auswahl.
    fn chosen_text(&self, state: &AppState) -> Option<String> {
        let (_, edges) = self.chosen_edges(state)?;
        let marks = &state.marked_edges;
        let whole: Vec<_> = self
            .faces
            .iter()
            .filter(|f| f.iter().all(|e| marks.contains(e)))
            .collect();
        if whole.is_empty() {
            return Some(tr!("blend-chosen-edges", n = edges.len()));
        }
        let single = |e: &&EdgeRef| !whole.iter().any(|f| f.contains(e));
        let faces = tr!("blend-chosen-faces", n = whole.len());
        Some(match marks.iter().filter(single).count() {
            0 => faces,
            n => tr!("blend-chosen-faces-edges", faces = faces, n = n),
        })
    }

    /// Meldung, wenn `marks` Kanten mehrerer Körper enthält (Körper mit Namen).
    fn mixed_bodies(state: &AppState, marks: &[EdgeRef]) -> Option<Msg> {
        let first = marks.first()?.body;
        if marks.iter().all(|m| m.body == first) {
            return None;
        }
        let mut names: Vec<MsgArg> = Vec::new();
        for m in marks {
            let name = state.bodies.get(m.body).map_or_else(
                || MsgArg::Msg(Box::new(crate::msg!("blend-body-n", n = m.body + 1))),
                |b| MsgArg::Text(b.name.clone()),
            );
            if !names.contains(&name) {
                names.push(name);
            }
        }
        Some(crate::msg!(
            "blend-mixed-bodies",
            names = MsgArg::List(names)
        ))
    }

    /// Art mit den eingegebenen Maßen (nur Zahlen, ohne Parameter); ein Fehlertext nennt das
    /// ungültige Feld.
    pub fn art_value(&self) -> Result<BlendArt, String> {
        self.art_formulas(&ParamScope::default())
            .map(|(art, _)| art)
            .map_err(|m| m.text())
    }

    /// Art mit den eingegebenen Maßen und die Formeln der Felder (Formeln mit den Parametern
    /// `scope` ausgewertet; die Punkte der variablen Rundung nehmen nur Zahlen).
    pub fn art_formulas(&self, scope: &ParamScope) -> Result<(BlendArt, Formulas), Msg> {
        let mut formulas = Formulas::new();
        if self.art == ArtChoice::RundungVariabel {
            let mut punkte = Vec::with_capacity(self.points.len());
            for (k, (p, r)) in self.points.iter().enumerate() {
                let pos = parse_number(p)
                    .filter(|v| (0.0..=100.0).contains(v))
                    .ok_or_else(|| crate::msg!("blend-position-range", n = k + 1))?;
                // Der Radius steht in der Anzeigeeinheit, das Mindestmaß gilt in mm.
                let label = crate::msg!("blend-field-radius-n", n = k + 1);
                let radius = plain_length(r)
                    .filter(|v| size_ok(*v))
                    .ok_or_else(|| size_message(&label, r))?;
                punkte.push((pos, radius));
            }
            return Ok((BlendArt::RundungVariabel { punkte }, formulas));
        }
        let (l1, l2) = self.art.field_labels();
        let (k1, k2) = self.art.keys();
        let mut read = |label: &Msg, key: FieldKey, text: &str| -> Result<f64, Msg> {
            let (v, formula) = if key == FieldKey::Winkel {
                read_field(label, text, ParamUnit::Angle, scope, angle_ok, || {
                    angle_msg(text)
                })?
            } else {
                read_field(label, text, ParamUnit::Length, scope, size_ok, || {
                    size_message(label, text)
                })?
            };
            if let Some(f) = formula {
                formulas.insert(key, f);
            }
            Ok(v)
        };
        let a = read(&l1, k1, &self.first)?;
        let second = match (&l2, k2) {
            (Some(l2), Some(k2)) => Some(read(l2, k2, &self.second)?),
            _ => None,
        };
        let art = match (self.art, second) {
            (ArtChoice::FaseZwei, Some(b)) => BlendArt::FaseZwei {
                abstand1: a,
                abstand2: b,
            },
            (ArtChoice::FaseWinkel, Some(w)) => BlendArt::FaseWinkel {
                abstand: a,
                winkel: w,
            },
            (ArtChoice::FaseGleich, _) => BlendArt::FaseGleich { abstand: a },
            _ => BlendArt::Rundung { radius: a },
        };
        Ok((art, formulas))
    }

    /// „Erzeugen“: `true`, wenn das Fenster offen bleiben soll (Fehler stehen dann im Fenster
    /// und in der Statuszeile, oder der Schritt rechnet noch, [`crate::background`]).
    pub fn execute(&mut self, state: &mut AppState) -> bool {
        state.message = None;
        if let Some(e) = Self::mixed_bodies(state, &state.marked_edges) {
            state.message = Some(e.text());
            self.error = Some(e);
            return true;
        }
        let Some((body, edges)) = self.chosen_edges(state) else {
            self.error = Some(no_edge());
            state.message = Some(no_edge().text());
            return true;
        };
        let scope = state.document.param_scope();
        let (art, formulas) = match self.art_formulas(&scope).and_then(|(a, f)| {
            let min = self.min_size(state).unwrap_or(0.0);
            check_min_sizes(&a, min).map(|()| (a, f))
        }) {
            Ok(a) => a,
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e);
                return true;
            }
        };
        let first_face = self
            .first_face
            .clone()
            .filter(|_| self.art.uses_first_face());
        let chain = self.tangentenkette;
        !crate::background::in_window(state, &mut self.error, move |state, error| {
            let first_face = first_face.as_deref();
            let done = state.add_blend_with(body, &edges, art, chain, first_face, formulas);
            *error = done.err().map(Msg::Raw);
            error.is_none()
        })
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        if crate::background::window_done(state, &mut self.error) {
            self.finish(state);
            return false;
        }
        // Rechnet der Schritt noch, ist das Fenster gesperrt ([`crate::background`]).
        let busy = crate::background::running(state);
        self.follow_unit(&state.document.param_scope());
        state.edge_picking = !busy;
        state.set_chain_marking(self.tangentenkette);
        if !self.seeded {
            self.seeded = true;
            self.take_selection(state);
        }
        let stale = |(marks, _): &(Vec<EdgeRef>, Msg)| *marks != state.marked_edges;
        if self.left_out.as_ref().is_some_and(stale) {
            self.left_out = None;
        }
        let mut open = true;
        let (mut run, mut cancel) = (false, false);
        let scope = state.document.param_scope();
        let mut errors: Vec<String> = Vec::new();
        let mut field_enter = false;
        let popup_open = egui::Popup::is_any_open(ctx);
        Dialog::new(self.title(), DialogSize::Normal)
            .dock_key(self.dock_key())
            .id(self.window_id())
            .open(&mut open)
            .show(ctx, |ui| {
                // Abgedockt läuft der Inhalt mehrmals je Aufruf (Durchgänge des Kindfensters): neu sammeln.
                errors.clear();
                if busy {
                    ui.disable();
                }
                match self.chosen_text(state) {
                    Some(text) => ui.label(text),
                    None => ui.weak(tr!("blend-click-edge")),
                };
                ui.add_space(4.0);
                let choices: &[ArtChoice] =
                    if matches!(self.art, ArtChoice::Rundung | ArtChoice::RundungVariabel) {
                        &[ArtChoice::Rundung, ArtChoice::RundungVariabel]
                    } else {
                        &[
                            ArtChoice::FaseGleich,
                            ArtChoice::FaseZwei,
                            ArtChoice::FaseWinkel,
                        ]
                    };
                let mut chosen = self.art;
                for c in choices {
                    ui.radio_value(&mut chosen, *c, c.label());
                }
                self.set_art(chosen);
                if self.art == ArtChoice::RundungVariabel {
                    if self.points.is_empty() {
                        self.points = vec![
                            ("0".into(), self.first.clone()),
                            ("100".into(), self.first.clone()),
                        ];
                    }
                    let mut remove = None;
                    egui::Grid::new("blend_points")
                        .num_columns(5)
                        .show(ui, |ui| {
                            for (k, (p, r)) in self.points.iter_mut().enumerate() {
                                ui.label(tr!("blend-point-n", n = k + 1));
                                let a = theme::text_field(
                                    ui,
                                    egui::TextEdit::singleline(p).desired_width(60.0),
                                );
                                ui.label("%");
                                let b = theme::text_field(
                                    ui,
                                    egui::TextEdit::singleline(r).desired_width(60.0),
                                );
                                field_enter |= crate::dialog::left_with_enter(ui, &a)
                                    || crate::dialog::left_with_enter(ui, &b);
                                if ui.button(tr!("blend-remove")).clicked() {
                                    remove = Some(k);
                                }
                                ui.end_row();
                            }
                        });
                    if let Some(k) = remove {
                        self.remove_point(k);
                    }
                    if ui.button(tr!("blend-add-point")).clicked() {
                        self.add_point();
                    }
                } else {
                    let (l1, l2) = self.art.fields();
                    let (k1, k2) = self.art.keys();
                    let unit = |k: FieldKey| {
                        if k == FieldKey::Winkel {
                            ParamUnit::Angle
                        } else {
                            ParamUnit::Length
                        }
                    };
                    egui::Grid::new("blend_numbers")
                        .num_columns(2)
                        .show(ui, |ui| {
                            let rows = [
                                Some((l1, k1, &mut self.first)),
                                l2.zip(k2).map(|(l, k)| (l, k, &mut self.second)),
                            ];
                            for (label, key, text) in rows.into_iter().flatten() {
                                ui.label(&label);
                                let out = FormulaField::new(("blend-field", key), text, unit(key))
                                    .error_below(false)
                                    .label(&label)
                                    .show(ui, &scope);
                                field_enter |= crate::dialog::left_with_enter(ui, &out.response);
                                if let Some(e) = out.error {
                                    errors.push(tr!("field-error", label = label, error = e));
                                }
                                ui.end_row();
                            }
                        });
                    if let Some(hint) = names_hint(&scope) {
                        ui.weak(hint);
                    }
                }
                if self.art.uses_first_face()
                    && let Some((a, b)) = self.faces(state)
                {
                    let current = self.first_face.clone().unwrap_or_else(|| a.clone());
                    egui::ComboBox::from_label(tr!("blend-face-1"))
                        .selected_text(role_label(&current))
                        .show_ui(ui, |ui| {
                            for name in [&a, &b] {
                                if ui
                                    .selectable_label(*name == current, role_label(name))
                                    .clicked()
                                {
                                    self.first_face = Some(name.clone());
                                }
                            }
                        });
                }
                if let Some(min) = self.min_size(state) {
                    ui.weak(tr!(
                        "blend-min-size",
                        min = min_text(min),
                        unit = planora_i18n::unit_symbol()
                    ));
                }
                ui.checkbox(&mut self.tangentenkette, tr!("blend-chain"));
                let dark = ui.visuals().dark_mode;
                let own = self.error();
                for e in errors.iter().chain(&own) {
                    ui.colored_label(error_color(dark), e);
                }
                // Wie in Fusion: ohne Kante gibt es nichts zu übernehmen; Knopf, Enter und OK im
                // Rad sind dann gesperrt (TP 8 E3).
                let ready = errors.is_empty() && self.chosen_edges(state).is_some();
                crate::dialog::button_row(ui, |ui| {
                    if ui
                        .add_enabled(ready, egui::Button::new(tr!("create-create")))
                        .clicked()
                    {
                        run = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel = true;
                    }
                });
                // Ein Enter direkt im Feld übernimmt; Esc (und Abbrechen von außen) bricht ab wie
                // der Knopf, außer eine Auswahlliste ist offen.
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                run |= ready && field_enter || enter;
                if !popup_open && esc {
                    cancel = true;
                }
            });
        let keep = if busy && open {
            if cancel {
                crate::background::cancel(state);
            }
            true
        } else if run {
            self.execute(state)
        } else {
            open && !cancel
        };
        if !keep {
            self.finish(state);
        }
        keep
    }
}
