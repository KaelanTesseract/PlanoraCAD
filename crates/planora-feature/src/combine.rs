//! Operation der Extrusion (TP 5a, Spec §6 und §6.1): Verbinden, Ausschneiden und Schnittmenge
//! der Werkzeugkörper mit den beteiligten Körpern, wie Fusion in einem Schritt der Zeitleiste.
//!
//! Ergebnis `i` gehört zum beteiligten Körper `participants[i]` (Kennung und Namen folgen ihm,
//! siehe [`Document::body_key`]); zerfällt ein Körper in getrennte Stücke, bleibt das größte an
//! seinem Platz, die übrigen kommen als neue Körper mit eigener, fester Kennung hinten an.
//! Spätere Bezüge folgen der Kennung ([`Document::follow_body_keys`]), nie still dem Platz.

use crate::compute::{
    VOLUME_REL_TOL, boolean_error, check_volume, is_freeform, visible_body, volume,
};
use crate::error::FeatureError;
use crate::extrude_options::{BodyOp, Participants};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use planora_drawing::parts::BodyKey;
use planora_i18n::tr;
use planora_kernel::boolean::BooleanError;
use planora_kernel::bounds::exact_bounds;
use planora_kernel::{
    AnalyticKernel, BoolOp, FaceTag, Kernel, Solid, Surface, gather_lumps, split_lumps,
};
use planora_math::{DMat4, DVec3, Tolerance};
use planora_mesh::{TessellationOptions, boolean_volume_plausible, mass_properties, tessellate};
use std::collections::{HashMap, HashSet};

/// Oberes Bit des Index: Kennung eines abgetrennten Stücks (nie ein Ergebnis-Index).
pub(crate) const PIECE_KEY_BIT: u32 = 0x8000_0000;

/// Ergebnis von [`combine`].
#[derive(Debug)]
pub(crate) struct Combined {
    /// Erst je Platz eines Beteiligten ein Körper, danach die neuen Körper.
    pub bodies: Vec<Solid>,
    /// Beteiligte mit eigenem Platz: `bodies[i]` gehört zu `participants[i]`.
    pub participants: Vec<BodyRef>,
    /// Beim Verbinden in einem anderen Platz aufgegangene oder beim Ausschneiden ganz entfernte
    /// Beteiligte (ohne eigenen Platz, ebenfalls verbraucht).
    pub absorbed: Vec<BodyRef>,
    /// Platz der Vereinigung beim Verbinden (dorthin folgen Bezüge auf `absorbed`).
    pub joined: Option<usize>,
    /// Kennungen der neuen Körper hinter den Plätzen (`bodies[participants.len() + k]`).
    pub piece_keys: Vec<BodyKey>,
    /// Warnung bei festen Beteiligten, die das Werkzeug nicht berührt.
    pub warning: Option<String>,
    /// Beim Ausschneiden: Werkzeuge, die einen Körper nur gekrümmt tangential berühren, und mit
    /// [`Refused::Skip`] alle, deren Schnitt mit ihm sonst scheitert. Nur die Bohrung wertet
    /// sie aus.
    pub tangent_tools: Vec<Uncut>,
}

/// Ein Körper, den ein Werkzeug nicht schneiden konnte; er bleibt dort, wie er ist.
#[derive(Clone, Debug)]
pub(crate) struct Uncut {
    /// Nummer des Werkzeugs.
    pub tool: usize,
    pub body: BodyRef,
    pub cause: FeatureError,
}

/// Was gilt, wenn ein Schnitt wegen zu knapper Berührung keinen gültigen Körper ergibt, etwa eine
/// Bohrung, die von einem Zylinder nur eine hauchdünne Sichel ließe (`ResultInvalid` oder ein Ergebnis, das sich
/// nicht vernetzen lässt)? Ein unplausibles Volumen bleibt in jedem Fall ein Fehler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// Fehler des Features (Extrudieren, Drehen).
    Error,
    /// Das Werkzeug lässt diesen Körper aus und steht in [`Combined::tangent_tools`] (Bohrung).
    /// Schneidet dann keines, ist auch das kein Fehler, solange dort ein Grund steht.
    Skip,
}

/// Achsparallele Hülle eines Körpers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hull {
    lo: DVec3,
    hi: DVec3,
    /// Spielraum beim Vergleich: die lineare Toleranz, bei einer von innen genäherten Hülle
    /// (Freiform) mindestens die Sehnentoleranz des Netzes.
    slack: f64,
}

impl Hull {
    /// Genaue Hülle aus Ecken, Kanten und Flächen-Extrempunkten; nur mit Freiformflächen (dort
    /// ist sie von innen genähert) zusätzlich die Hülle des Netzes.
    pub(crate) fn of(
        doc: &Document,
        kernel: &AnalyticKernel,
        s: &Solid,
    ) -> Result<Hull, FeatureError> {
        let exact = exact_bounds(s, &[], &kernel.tolerance);
        if let Some(b) = exact.filter(|b| b.exact) {
            return Ok(Hull {
                lo: b.min,
                hi: b.max,
                slack: kernel.tolerance.linear,
            });
        }
        let options = TessellationOptions {
            chord_tolerance: doc.chord_tolerance,
        };
        let mesh = tessellate(s, &options).map_err(|e| FeatureError::Kernel(e.to_string()))?;
        let (mut lo, mut hi) = mass_properties(&mesh).bbox;
        if let Some(b) = exact {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
        Ok(Hull {
            lo,
            hi,
            slack: kernel.tolerance.linear.max(doc.chord_tolerance),
        })
    }

    /// Schneiden oder berühren sich die Hüllen (mit dem größeren Spielraum der beiden)?
    pub(crate) fn meets(&self, other: &Hull) -> bool {
        let eps = self.slack.max(other.slack);
        (0..3).all(|k| self.lo[k] <= other.hi[k] + eps && other.lo[k] <= self.hi[k] + eps)
    }
}

/// Achsparallele Hülle `(min, max)` des Körpers `s` wie beim Kombinieren ([`Hull::of`]): genau
/// aus Ecken, Kanten und Flächen-Extrempunkten, nur bei Freiformflächen zusätzlich aus dem Netz.
/// Für den Grenztyp „Alle“; `None`, wenn sich keine Hülle bilden lässt.
pub(crate) fn body_bounds(doc: &Document, s: &Solid) -> Option<(DVec3, DVec3)> {
    Hull::of(doc, &doc.kernel, s).ok().map(|h| (h.lo, h.hi))
}

/// Stelle der Zeitleiste für eine noch nicht (so) angelegte Extrusion: vor dem Feature
/// `before`, ohne es am Marker.
fn end_before(doc: &Document, before: Option<FeatureId>) -> usize {
    before
        .and_then(|id| doc.index_of(id))
        .unwrap_or_else(|| doc.marker())
}

/// Werkzeugkörper der Extrusion, Drehung oder Bohrung `kind` (Verteiler auf `extrude_build`,
/// `revolve_build` und `hole_build`); für andere Arten ein Fehler.
pub(crate) fn tools_of(
    doc: &Document,
    kernel: &planora_kernel::AnalyticKernel,
    id: FeatureId,
    kind: &FeatureKind,
    visible: &[BodyRef],
) -> Result<Vec<Solid>, FeatureError> {
    tools_for(doc, kernel, id, kind, visible, &Default::default())
}

/// Wie [`tools_of`] für die Kopie einer Anordnung: Die Grenzen „Auf Objekt“ und „Alle“ gelten,
/// wie sie am Ort der Kopie liegen; `home` führt von dort zum Original (leer: das Original selbst).
pub(crate) fn tools_for(
    doc: &Document,
    kernel: &planora_kernel::AnalyticKernel,
    id: FeatureId,
    kind: &FeatureKind,
    visible: &[BodyRef],
    home: &crate::pattern::home::Home,
) -> Result<Vec<Solid>, FeatureError> {
    match kind {
        FeatureKind::Extrude { .. } => {
            crate::extrude_build::tools_for(doc, kernel, id, kind, visible, home)
        }
        FeatureKind::Revolve { .. } => {
            crate::revolve_build::tools_for(doc, kernel, id, kind, visible, home)
        }
        FeatureKind::Hole(h) => crate::hole_build::tools_for(doc, kernel, id, h, visible, home),
        _ => Err(FeatureError::InvalidInput(tr!("feature-kind-fixed"))),
    }
}

/// Hüllen der Werkzeugkörper der Extrusion oder Drehung `kind` vor `before` (dort sichtbare Körper für
/// Flächenprofile und Grenzen).
fn tool_hulls(
    doc: &Document,
    kind: &FeatureKind,
    before: Option<FeatureId>,
) -> Result<Vec<Hull>, FeatureError> {
    let visible = doc.visible_at(end_before(doc, before));
    // Die Herkunft der Werkzeugflächen spielt für die Hülle keine Rolle.
    let id = before.unwrap_or(FeatureId(u64::MAX));
    let tools = tools_of(doc, &doc.kernel, id, kind, &visible)?;
    tools
        .iter()
        .map(|t| Hull::of(doc, &doc.kernel, t))
        .collect()
}

/// Die Werkzeugkörper der Extrusion, Drehung oder Bohrung `kind`, gerechnet an der Stelle vor dem
/// Feature `before` (ohne: am Marker). Mit keinem Körper verrechnet, darum auch an einem
/// modellierten Gewinde schnell: für die Vorschau, solange das Ergebnis noch rechnet.
pub fn step_tools(
    doc: &Document,
    kind: &FeatureKind,
    before: Option<FeatureId>,
) -> Result<Vec<Solid>, FeatureError> {
    let visible = doc.visible_at(end_before(doc, before));
    let id = before.unwrap_or(FeatureId(u64::MAX));
    tools_of(doc, &doc.kernel, id, kind, &visible)
}

/// Achsparallele Hülle `(min, max)` der Werkzeugkörper der Extrusion oder Drehung `kind`, gerechnet
/// an der Stelle vor dem Feature `before` (beim Bearbeiten die Extrusion oder Drehung selbst), ohne
/// `before` am Marker. Für den Vorschlag der Operation (Spec §6).
pub fn extrude_tool_bounds(
    doc: &Document,
    kind: &FeatureKind,
    before: Option<FeatureId>,
) -> Result<(DVec3, DVec3), FeatureError> {
    let hulls = tool_hulls(doc, kind, before)?;
    if hulls.is_empty() {
        return Err(FeatureError::InvalidInput(tr!("feature-profile-lost")));
    }
    Ok(hulls.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), h| (lo.min(h.lo), hi.max(h.hi)),
    ))
}

/// Die an der Stelle vor `before` (ohne: am Marker) vorhandenen, nicht verbrauchten Körper, die ein
/// Werkzeugkörper der Extrusion oder Drehung `kind` wirklich berührt (Spec §6), in der Reihenfolge
/// der Zeitleiste: für die Liste der beteiligten Körper und den Vorschlag der Operation.
///
/// Geprüft wird wie beim Kombinieren mit `Participants::Auto` (Hülle als Vorfilter, dann
/// topologisch): bei Ausschneiden, ob das Werkzeug etwas wegnimmt; bei Schnittmenge, ob etwas
/// gemeinsam ist; sonst (Verbinden, Neuer Körper), ob Körper und Werkzeug zu einem Stück
/// zusammenhängen (auch Fläche an Fläche). Ein Ring um das Werkzeug, eine L-Form oder ein
/// Nachbarteil, deren Hülle das Werkzeug nur trifft, zählen nicht.
pub fn extrude_touched_bodies(
    doc: &Document,
    kind: &FeatureKind,
    before: Option<FeatureId>,
) -> Result<Vec<BodyRef>, FeatureError> {
    let op = match kind {
        FeatureKind::Extrude { options, .. } => options.as_deref().map(|o| o.op),
        FeatureKind::Revolve { options, .. } => options.as_ref().map(|o| o.op),
        FeatureKind::Hole(_) => Some(BodyOp::Cut),
        _ => return Err(FeatureError::InvalidInput(tr!("feature-kind-fixed"))),
    };
    let op = match op {
        Some(BodyOp::Cut) => BodyOp::Cut,
        Some(BodyOp::Intersect) => BodyOp::Intersect,
        _ => BodyOp::Join,
    };
    let visible = doc.visible_at(end_before(doc, before));
    // Die Herkunft der Werkzeugflächen ist eine Kennung, die kein Feature hat (Probe).
    let id = before.unwrap_or(FeatureId(u64::MAX));
    let tools = tools_of(doc, &doc.kernel, id, kind, &visible)?;
    let refused = match kind {
        FeatureKind::Hole(_) => Refused::Skip,
        _ => Refused::Error,
    };
    let probe = match combine_with(
        doc,
        &doc.kernel,
        id,
        op,
        tools,
        &Participants::Auto,
        &visible,
        Seams::Kept,
        refused,
    ) {
        Ok(c) => c,
        // Ausschneiden bzw. Schnittmenge ohne jede Berührung.
        Err(e) if e == no_target() => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    Ok(visible
        .into_iter()
        .filter(|r| {
            probe.participants.contains(r)
                || probe.absorbed.contains(r)
                // Berührt, aber nicht schneidbar: gehört bei der Bohrung zur Auswahl dazu.
                || refused == Refused::Skip && probe.tangent_tools.iter().any(|u| u.body == *r)
        })
        .collect())
}

/// Achse und Profilseite der Drehung `kind` für die Winkelgriffe (Drehen); `before` wie bei
/// [`extrude_touched_bodies`].
pub fn revolve_axis_geometry(
    doc: &Document,
    kind: &FeatureKind,
    before: Option<FeatureId>,
) -> Result<crate::revolve_build::RevolveAxisGeometry, FeatureError> {
    let visible = doc.visible_at(end_before(doc, before));
    let id = before.unwrap_or(FeatureId(u64::MAX));
    crate::revolve_build::axis_geometry(doc, &doc.kernel, id, kind, &visible)
}

/// Was beim Verbinden mit gleichen Flächen an der Berührung geschieht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seams {
    /// Sie bleiben getrennt.
    Kept,
    /// Ein Durchgang.
    Once,
    /// Bis keine Naht bleibt.
    Gone,
}

impl Seams {
    /// Aus den Merkern `merge_faces` und `merge_whole` eines Schritts.
    pub(crate) fn of(merge: bool, whole: bool) -> Seams {
        match (merge, whole) {
            (false, _) => Seams::Kept,
            (true, false) => Seams::Once,
            (true, true) => Seams::Gone,
        }
    }
}

/// Ausgang je Kandidat.
enum Outcome {
    /// Das Werkzeug berührt den Körper nicht.
    Untouched,
    /// Ausgeschnitten bzw. Schnittmenge.
    Changed(Solid),
    /// Beim Verbinden in die Vereinigung aufgenommen.
    Joined,
    /// Beim Ausschneiden ganz entfernt (Fusion: kein Fehler, der Körper verschwindet).
    Removed,
}

/// Verrechnet die Werkzeuge `tools` der Extrusion oder Drehung `id` mit der Operation `op` (Neuer
/// Körper liefert die Werkzeuge unverändert). `participants`: feste Liste oder `Auto` (alle vor dem
/// Feature vorhandenen, nicht verbrauchten Körper aus `visible`, die ein Werkzeug selbst berührt,
/// in Reihenfolge der Zeitleiste; das Auge im Baum spielt keine Rolle, Spec §6.1).
///
/// Berührt heißt: Ausschneiden hinterlässt Flächen mit der Herkunft der Extrusion oder Drehung; die
/// Schnittmenge ist nicht leer; beim Verbinden hängt der Körper mit einem Werkzeug zu einem Stück
/// zusammen, auch nur an einer geraden Kante oder Ecke (wie Fusion, Handtest 2 H1); nur eine
/// gekrümmte, tangentiale Berührung (`AmbiguousContact` des Kernels) zählt nicht. Feste Liste: Ein
/// verbrauchter oder fehlender Körper ist ein Fehler (`BodyNotFound`); einen nicht berührten gibt
/// es unverändert weiter, mit Warnung. Bei `Auto` fällt er weg. Ausschneiden und Schnittmenge ohne
/// jede Berührung (auch bei leerer Liste) sind ein Fehler; Verbinden ohne Berührung legt wie Fusion
/// neue Körper an.
#[allow(clippy::too_many_arguments)]
pub(crate) fn combine(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    op: BodyOp,
    tools: Vec<Solid>,
    participants: &Participants,
    visible: &[BodyRef],
    seams: Seams,
) -> Result<Combined, FeatureError> {
    combine_with(
        doc,
        kernel,
        id,
        op,
        tools,
        participants,
        visible,
        seams,
        Refused::Error,
    )
}

thread_local! {
    static ONE_BY_ONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Zieht in diesem Thread jedes Werkzeug einzeln ab, wie vor 0.0.2-dev.10 (für Prüfungen: Das
/// Ergebnis muss dasselbe sein).
#[doc(hidden)]
pub fn one_by_one_for_tests(on: bool) {
    ONE_BY_ONE.with(|o| o.set(on));
}

pub(crate) fn one_by_one() -> bool {
    ONE_BY_ONE.with(std::cell::Cell::get)
}

/// Teilt die Werkzeuge `hit` in aufeinanderfolgende Gruppen, in denen sich keine zwei Hüllen
/// treffen: Die lassen sich zusammen abziehen.
fn apart(hit: &[usize], hulls: &[Hull]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for &i in hit {
        match groups.last_mut() {
            Some(g) if !one_by_one() && !g.iter().any(|k| hulls[*k].meets(&hulls[i])) => g.push(i),
            _ => groups.push(vec![i]),
        }
    }
    groups
}

/// Der Körper um seine Achse gedreht, wenn er dabei dieselbe Form behält (Zylinder, Kegel und ebene
/// Böden um eine Achse, wie bei einer Bohrung).
fn turned_about_axis(s: &Solid) -> Option<Solid> {
    let tol = Tolerance::default();
    let axis = s.faces.iter().find_map(|(_, f)| match &f.surface {
        Surface::Cylinder { frame, .. } => Some(*frame),
        _ => None,
    })?;
    let along = |d: DVec3| axis.z.cross(d).length() <= 1e-9;
    let round = s.faces.iter().all(|(_, f)| match &f.surface {
        Surface::Plane { frame } => along(frame.z),
        Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => {
            along(frame.z) && axis.to_local(frame.origin).truncate().length() <= tol.linear
        }
        _ => false,
    });
    let turn = DMat4::from_translation(axis.origin)
        * DMat4::from_axis_angle(axis.z, 1.0)
        * DMat4::from_translation(-axis.origin);
    round.then(|| s.transformed(&turn).ok()).flatten()
}

/// Zieht Werkzeuge von einem Körper ab. Jede Boolesche Operation und jede Prüfung des Volumens
/// kostet den ganzen Körper; einzeln wächst die Zeit bei vielen Löchern mit dem Quadrat.
struct Subtract<'a> {
    doc: &'a Document,
    kernel: &'a AnalyticKernel,
    id: FeatureId,
    refused: Refused,
    tools: &'a [Solid],
}

impl Subtract<'_> {
    /// Zieht die `groups` nacheinander ab. Geht es zusammen nicht glatt, wird die Gruppe halbiert,
    /// am Ende bis zum einzelnen Werkzeug: Nur das entscheidet über Fehler und Auslassen.
    fn run(
        &self,
        s: &Solid,
        body: BodyRef,
        mut groups: Vec<Vec<usize>>,
        tangent_tools: &mut Vec<Uncut>,
    ) -> Result<Outcome, FeatureError> {
        let mut current: Option<Solid> = None;
        groups.reverse();
        while let Some(mut group) = groups.pop() {
            let before = current.as_ref().unwrap_or(s);
            let [i] = group[..] else {
                if let Some(cut) = self.together(before, &group) {
                    current = Some(cut);
                } else {
                    let rest = group.split_off(group.len() / 2);
                    groups.extend([rest, group]);
                }
                continue;
            };
            let mut t = &self.tools[i];
            let mut uncut = |cause: FeatureError| {
                tangent_tools.push(Uncut {
                    tool: i,
                    body,
                    cause,
                })
            };
            let mut first = self.kernel.boolean(before, t, BoolOp::Difference);
            // Berührt eine Bohrung eine runde Wand genau dort, wo beide ihre Naht haben, scheitert der
            // Kernel. Mit gedrehter Naht ist es dieselbe Bohrung.
            let turned;
            if self.refused == Refused::Skip
                && let Err(BooleanError::AmbiguousContact | BooleanError::ResultInvalid(_)) = first
                && let Some(other) = turned_about_axis(t)
                && let Ok(cut) = self.kernel.boolean(before, &other, BoolOp::Difference)
                && check_volume(self.doc, BoolOp::Difference, before, &other, &cut).is_ok()
            {
                first = Ok(cut);
                turned = other;
                t = &turned;
            }
            let cut = match first {
                Ok(cut) => cut,
                // Ganz verschluckt: berührt und entfernt (Handtest F2).
                Err(BooleanError::EmptyResult) => return Ok(Outcome::Removed),
                // Gekrümmt tangential: nichts weggenommen, keine Berührung.
                Err(e @ BooleanError::AmbiguousContact) => {
                    uncut(boolean_error(before, t, &e));
                    continue;
                }
                Err(e @ BooleanError::ResultInvalid(_)) if self.refused == Refused::Skip => {
                    uncut(boolean_error(before, t, &e));
                    continue;
                }
                Err(e) => return Err(boolean_error(before, t, &e)),
            };
            // Ohne Fläche des Werkzeugs im Ergebnis hat es den Körper nicht berührt
            // (nur Fläche an Fläche oder gar nicht); auch ein winziger Schnitt zählt.
            if current.is_none() && !has_origin(&cut, self.id) {
                continue;
            }
            match check_volume(self.doc, BoolOp::Difference, before, t, &cut) {
                Ok(()) => current = Some(cut),
                // An der Berührlinie entartet, das Ergebnis lässt sich nicht vernetzen.
                Err(e @ FeatureError::Kernel(_)) if self.refused == Refused::Skip => uncut(e),
                Err(e) => return Err(e),
            }
        }
        Ok(current.map_or(Outcome::Untouched, Outcome::Changed))
    }

    /// Wie [`check_volume`], ohne unnötige Netze: Das Abgezogene darf höchstens so groß sein wie die
    /// Werkzeuge zusammen, meist reichen dafür schon die ersten („Optimiert“ baut sehr lange).
    fn plausible(&self, before: &Solid, tools: &[Solid], cut: &Solid) -> bool {
        if is_freeform(before) || tools.iter().any(is_freeform) {
            let all = gather_lumps(tools);
            return check_volume(self.doc, BoolOp::Difference, before, &all, cut).is_ok();
        }
        let (Ok(old), Ok(new)) = (volume(self.doc, before), volume(self.doc, cut)) else {
            return false;
        };
        let mut taken = 0.0;
        tools.iter().any(|t| {
            taken += volume(self.doc, t).unwrap_or(0.0);
            boolean_volume_plausible(BoolOp::Difference, old, taken, new, VOLUME_REL_TOL)
        })
    }

    /// Die Gruppe in einem Zug; `None`, wenn das nicht geht oder ein Werkzeug keine Fläche
    /// hinterlässt.
    fn together(&self, before: &Solid, group: &[usize]) -> Option<Solid> {
        let tools: Vec<Solid> = group.iter().map(|i| self.tools[*i].clone()).collect();
        let all = gather_lumps(&tools);
        let cut = self.kernel.boolean(before, &all, BoolOp::Difference).ok()?;
        let left: HashSet<&FaceTag> = cut
            .faces
            .iter()
            .filter_map(|(_, f)| f.tag.as_ref())
            .collect();
        let touched = |t: &Solid| {
            let mut tags = t.faces.iter().filter_map(|(_, f)| f.tag.as_ref());
            tags.any(|t| left.contains(t))
        };
        if !tools.iter().all(touched) {
            return None;
        }
        self.plausible(before, &tools, &cut).then_some(cut)
    }
}

thread_local! {
    static COMBINE_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Wie oft in diesem Thread Werkzeuge mit Körpern verrechnet wurden (für Prüfungen: Eine Eingabe
/// im Fenster „Bohrung“ darf im Thread der Oberfläche nichts schneiden).
#[doc(hidden)]
pub fn combine_runs() -> u64 {
    COMBINE_RUNS.with(std::cell::Cell::get)
}

/// Wie [`combine`]; `refused` sagt, was bei einem abgelehnten Schnitt gilt.
#[allow(clippy::too_many_arguments)]
pub(crate) fn combine_with(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    op: BodyOp,
    tools: Vec<Solid>,
    participants: &Participants,
    visible: &[BodyRef],
    seams: Seams,
    refused: Refused,
) -> Result<Combined, FeatureError> {
    let auto = matches!(participants, Participants::Auto);
    let mut candidates: Vec<Candidate> = Vec::new();
    let taken = |body: BodyRef, solid| Candidate {
        body,
        solid,
        key: doc.body_key(body),
        // `Auto` warnt nie.
        name: (!auto)
            .then(|| doc.body_display_name(body))
            .flatten()
            .unwrap_or_default(),
    };
    match participants {
        _ if op == BodyOp::NewBody || tools.is_empty() => {}
        Participants::Auto => {
            for r in visible {
                // Netz-Körper nehmen nicht teil.
                if let Ok(s) = visible_body(doc, visible, *r) {
                    candidates.push(taken(*r, s));
                }
            }
        }
        Participants::Fixed(list) => {
            for r in list {
                if !candidates.iter().any(|c| c.body == *r) {
                    candidates.push(taken(*r, visible_body(doc, visible, *r)?));
                }
            }
        }
    }
    combine_candidates(doc, kernel, id, op, tools, candidates, auto, seams, refused)
}

/// Ein Körper, der an einer Verrechnung teilnimmt. Er muss keinen Platz im Dokument haben: Die
/// Anordnung von Schritten verrechnet auch Zwischenstände (TP 12).
pub(crate) struct Candidate<'a> {
    pub body: BodyRef,
    pub solid: &'a Solid,
    pub key: BodyKey,
    /// Für die Warnung über nicht berührte Körper.
    pub name: String,
}

/// Der Kern von [`combine_with`] mit fertigen Teilnehmern. `auto`: Nicht berührte fallen weg,
/// sonst bleiben sie unverändert an ihrem Platz und stehen in der Warnung.
#[allow(clippy::too_many_arguments)]
pub(crate) fn combine_candidates(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    op: BodyOp,
    tools: Vec<Solid>,
    offered: Vec<Candidate>,
    auto: bool,
    seams: Seams,
    refused: Refused,
) -> Result<Combined, FeatureError> {
    COMBINE_RUNS.with(|n| n.set(n.get() + 1));
    let bool_op = match op {
        BodyOp::NewBody => {
            return Ok(Combined {
                bodies: tools,
                participants: Vec::new(),
                absorbed: Vec::new(),
                joined: None,
                piece_keys: Vec::new(),
                warning: None,
                tangent_tools: Vec::new(),
            });
        }
        BodyOp::Join => BoolOp::Union,
        BodyOp::Cut => BoolOp::Difference,
        BodyOp::Intersect => BoolOp::Intersection,
    };
    let tool_hulls = tools
        .iter()
        .map(|t| Hull::of(doc, kernel, t))
        .collect::<Result<Vec<_>, _>>()?;
    if tool_hulls.is_empty() {
        return Err(no_target());
    }
    // Die Kandidaten mit ihrem Körper und ihrer Hülle; bei `Auto` nur, wenn die Hülle die eines
    // Werkzeugs trifft (die eigentliche Prüfung folgt topologisch).
    let mut candidates: Vec<(Candidate, &Solid, Hull)> = Vec::new();
    for c in offered {
        let hull = Hull::of(doc, kernel, c.solid)?;
        if !auto || tool_hulls.iter().any(|th| hull.meets(th)) {
            let solid = c.solid;
            candidates.push((c, solid, hull));
        }
    }

    // Je Kandidat das Ergebnis, falls ein Werkzeug ihn wirklich berührt.
    let mut results: Vec<Outcome> = Vec::with_capacity(candidates.len());
    let mut united: Option<Solid> = None;
    let mut tangent_tools: Vec<Uncut> = Vec::new();
    match bool_op {
        BoolOp::Difference => {
            for (c, s, hull) in &candidates {
                let hit: Vec<usize> = (0..tools.len())
                    .filter(|i| hull.meets(&tool_hulls[*i]))
                    .collect();
                let groups = apart(&hit, &tool_hulls);
                let cut = Subtract {
                    doc,
                    kernel,
                    id,
                    refused,
                    tools: &tools,
                };
                results.push(cut.run(s, c.body, groups, &mut tangent_tools)?);
            }
        }
        BoolOp::Intersection => {
            let (all, _) = unite(doc, kernel, &tools)?;
            for (_, s, hull) in &candidates {
                if !tool_hulls.iter().any(|th| hull.meets(th)) {
                    results.push(Outcome::Untouched);
                    continue;
                }
                match kernel.boolean(s, &all, BoolOp::Intersection) {
                    Ok(common) => {
                        check_volume(doc, BoolOp::Intersection, s, &all, &common)?;
                        results.push(Outcome::Changed(common));
                    }
                    // Nichts gemeinsam (auch nur Fläche an Fläche): nicht berührt.
                    Err(BooleanError::EmptyResult) => results.push(Outcome::Untouched),
                    // Gekrümmt tangential: nichts gemeinsam, nicht berührt.
                    Err(BooleanError::AmbiguousContact) => results.push(Outcome::Untouched),
                    Err(e) => return Err(boolean_error(s, &all, &e)),
                }
            }
        }
        BoolOp::Union => {
            // Jeder Kandidat wird gegen die Werkzeuge geprüft, nicht gegen die wachsende
            // Vereinigung: Das Ergebnis hängt nicht von der Reihenfolge ab, und ein Körper, der
            // nur einen anderen Beteiligten berührt, bleibt draußen. Die Vereinigung besteht aus
            // Stücken, die sich nicht berühren (höchstens gekrümmt tangential, Review I1).
            let (all, _) = unite(doc, kernel, &tools)?;
            let mut pieces: Option<Vec<Solid>> = None;
            for (_, s, hull) in &candidates {
                if !tool_hulls.iter().any(|th| hull.meets(th)) {
                    results.push(Outcome::Untouched);
                    continue;
                }
                let Ok(with_tools) = merge_piece(doc, kernel, vec![all.clone()], s)? else {
                    results.push(Outcome::Untouched);
                    continue;
                };
                pieces = Some(match pieces {
                    None => with_tools,
                    // Berührt das Werkzeug, berührt er auch die Vereinigung, die es enthält.
                    // Sonst wäre der Kernel uneins mit sich selbst: Fehler mit beiden Seiten
                    // (Vereinigung bisher und Körper) statt stiller Wertung (Review N4).
                    Some(prev) => merge_piece(doc, kernel, prev, s)?.map_err(|prev| {
                        boolean_error(&gather_lumps(&prev), s, &BooleanError::AmbiguousContact)
                    })?,
                });
                results.push(Outcome::Joined);
            }
            // Gleiche Flächen an der Berührung von Werkzeug und Körper werden wie in Fusion eine
            // (keine Naht, Handtest Drehen Befund 5); nur bei neuen Features (`seams`) und
            // nur an der Berührung (Fix-Runde 1, I1). Lässt sich das nicht sauber machen, bleibt
            // die Vereinigung, wie sie ist.
            let merged = |s: Solid| {
                let mut whole = s;
                // Liegt ein Werkzeug auf der Ebene zweier Körper, tragen ihre gemeinsamen Stücke
                // seine Marke: Der erste Durchgang nimmt sie zu den Körpern, der nächste die Mitte.
                while seams != Seams::Kept
                    && let Some(next) =
                        planora_kernel::merge_same_faces_at(&whole, &kernel.tolerance, Some(id.0))
                {
                    whole = next;
                    if seams == Seams::Once {
                        break;
                    }
                }
                whole
            };
            united = Some(merged(match pieces {
                Some(p) => {
                    let g = gather_lumps(&p);
                    // Schutznetz (Review N5): Die Teile sind je für sich gültig und überlappen
                    // nicht (sonst hätte `merge_piece` sie vereinigt); das Zusammenlegen darf
                    // daran nichts ändern.
                    debug_assert!(
                        planora_kernel::validate_with(&g, &kernel.tolerance).is_ok(),
                        "gather_lumps: invalid result"
                    );
                    g
                }
                None => all,
            }));
        }
    }

    // Plätze, Aufgegangene, neue Stücke und Warnung.
    let mut bodies: Vec<Solid> = Vec::new();
    let mut slots: Vec<BodyRef> = Vec::new();
    let mut absorbed: Vec<BodyRef> = Vec::new();
    let mut joined: Option<usize> = None;
    let mut extra: Vec<Solid> = Vec::new();
    let mut piece_keys: Vec<BodyKey> = Vec::new();
    let mut untouched: Vec<String> = Vec::new();
    let mut unchanged = 0;
    let skipped =
        |r: &BodyRef| refused == Refused::Skip && tangent_tools.iter().any(|u| u.body == *r);
    for ((c, s, _), result) in candidates.iter().zip(results) {
        let r = &c.body;
        let solid = match result {
            Outcome::Untouched if auto => continue,
            Outcome::Untouched => {
                unchanged += 1;
                // Ein nicht schneidbarer Körper ist berührt; dafür steht er in `tangent_tools`.
                if !skipped(r) {
                    untouched.push(c.name.clone());
                }
                slots.push(*r);
                bodies.push((*s).clone());
                continue;
            }
            Outcome::Joined if joined.is_some() => {
                absorbed.push(*r);
                continue;
            }
            // Ganz weggeschnitten: Der Platz ist verbraucht, es gibt kein Ergebnis dafür. Ohne
            // Vereinigung (`joined` bleibt leer) wird ein späterer Bezug darauf ein Fehler.
            Outcome::Removed => {
                absorbed.push(*r);
                continue;
            }
            Outcome::Joined => {
                // Die Vereinigung kommt an den Platz des ersten berührten Körpers.
                joined = Some(slots.len());
                match united.take() {
                    Some(acc) => acc,
                    None => continue,
                }
            }
            Outcome::Changed(solid) => solid,
        };
        let mut pieces = largest_first(doc, kernel, id, solid)?.into_iter();
        let Some(first) = pieces.next() else { continue };
        slots.push(*r);
        bodies.push(first);
        for (n, piece) in pieces.enumerate() {
            piece_keys.push(piece_key(id, c.key, n + 1, &piece_keys));
            extra.push(piece);
        }
    }
    if joined.is_none()
        && bool_op == BoolOp::Union
        && let Some(acc) = united.take()
    {
        // Verbinden ohne Berührung: die Werkzeuge als neue Körper (Fusion).
        let owner = BodyKey {
            feature: id.0,
            index: u32::MAX,
        };
        for (n, piece) in largest_first(doc, kernel, id, acc)?.into_iter().enumerate() {
            piece_keys.push(piece_key(id, owner, n, &piece_keys));
            extra.push(piece);
        }
    }
    let has_reason = refused == Refused::Skip && !tangent_tools.is_empty();
    if bool_op != BoolOp::Union && unchanged == slots.len() && absorbed.is_empty() && !has_reason {
        return Err(no_target());
    }
    bodies.extend(extra);
    let warning = (!untouched.is_empty()).then(|| {
        untouched
            .iter()
            .map(|name| tr!("extrude-body-untouched", name = name.as_str()))
            .collect::<Vec<_>>()
            .join("; ")
    });
    Ok(Combined {
        bodies,
        participants: slots,
        absorbed,
        joined,
        piece_keys,
        warning,
        tangent_tools,
    })
}

pub(crate) fn no_target() -> FeatureError {
    FeatureError::InvalidInput(tr!("extrude-no-target"))
}

/// Trägt der Körper Flächen mit der Herkunft `id`?
fn has_origin(s: &Solid, id: FeatureId) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| f.tag.as_ref().is_some_and(|t| t.origin == id.0))
}

/// Vereinigt `s` mit den Stücken aus `pieces`, die er berührt (auch Fläche an Fläche), und gibt
/// die Stücke danach zurück: die nicht berührten unverändert, dazu die Vereinigung. Berührt `s`
/// keines: `Err` mit den Stücken (unverändert, höchstens in Teile zerlegt).
///
/// Berührung an einer geraden Kante oder Ecke zählt wie in Fusion (ein Körper mit Klemmkante).
/// Nur eine gekrümmte, tangentiale Berührung (`AmbiguousContact`) zählt nicht; besteht ein solches
/// Stück aus mehreren Teilen, wird jeder Teil einzeln geprüft, damit sie nicht die Berührung eines
/// anderen Teils verdeckt (Review I1). Andere Fehler des Kernels sind Fehler.
pub(crate) fn merge_piece(
    doc: &Document,
    kernel: &AnalyticKernel,
    pieces: Vec<Solid>,
    s: &Solid,
) -> Result<Result<Vec<Solid>, Vec<Solid>>, FeatureError> {
    let mut acc = s.clone();
    let mut touched = false;
    let mut kept: Vec<Solid> = Vec::new();
    let mut work = pieces;
    work.reverse();
    while let Some(p) = work.pop() {
        match kernel.boolean(&p, &acc, BoolOp::Union) {
            Ok(u) => {
                if lumps(kernel, &u) < lumps(kernel, &p) + lumps(kernel, &acc) {
                    check_volume(doc, BoolOp::Union, &p, &acc, &u)?;
                    acc = u;
                    touched = true;
                } else {
                    kept.push(p);
                }
            }
            Err(BooleanError::AmbiguousContact) => {
                let parts = split_lumps(&p, &kernel.tolerance);
                if parts.len() > 1 {
                    work.extend(parts.into_iter().rev());
                    continue;
                }
                kept.push(p);
            }
            Err(e) => return Err(boolean_error(&p, &acc, &e)),
        }
    }
    if !touched {
        return Ok(Err(kept));
    }
    kept.push(acc);
    Ok(Ok(kept))
}

/// Zahl der getrennten Stücke eines Körpers.
fn lumps(kernel: &AnalyticKernel, s: &Solid) -> usize {
    split_lumps(s, &kernel.tolerance).len()
}

/// Feste Kennung des `n`-ten abgetrennten Stücks des Beteiligten `owner` (FNV-1a über Feature,
/// Beteiligten und Nummer, oberes Bit gesetzt): Sie hängt nicht vom Platz in der Liste ab, ein
/// Bezug bleibt also beim Stück desselben Beteiligten, auch wenn andere Beteiligte sich ändern.
/// Die Nummer folgt der Größenfolge der Stücke (Spec §6.1: das größte bleibt am Platz, die
/// übrigen dahinter); tauschen zwei Stücke desselben Körpers ihre Größenfolge, tauschen sie
/// auch ihre Kennung (vermerkt in offene-punkte.md). Bei einem Zusammenstoß innerhalb des
/// Features weicht sie auf die nächste freie Zahl aus.
pub(crate) fn piece_key(id: FeatureId, owner: BodyKey, n: usize, taken: &[BodyKey]) -> BodyKey {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let words = [id.0, owner.feature, u64::from(owner.index), n as u64];
    for w in words {
        for b in w.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let mut index = PIECE_KEY_BIT | (h as u32 & !PIECE_KEY_BIT);
    while taken.iter().any(|k| k.index == index) {
        index = PIECE_KEY_BIT | (index.wrapping_add(1) & !PIECE_KEY_BIT);
    }
    BodyKey {
        feature: id.0,
        index,
    }
}

/// Zu jedem Eintrag von `keys` (Kennungen aus [`piece_key`]) der Platz des Beteiligten in `owners`,
/// von dem das Stück stammt; `None`, wenn es keiner ist oder die Kennung ausweichen musste.
pub(crate) fn piece_owners(
    id: FeatureId,
    owners: &[BodyKey],
    keys: &[BodyKey],
) -> Vec<Option<usize>> {
    let mut out = vec![None; keys.len()];
    let place: HashMap<u32, usize> = keys.iter().enumerate().map(|(i, k)| (k.index, i)).collect();
    let mut open = keys.len();
    for n in 1..=keys.len() {
        for (i, owner) in owners.iter().enumerate() {
            let key = piece_key(id, *owner, n, &[]);
            if let Some(slot) = place.get(&key.index).map(|p| &mut out[*p])
                && slot.is_none()
            {
                *slot = Some(i);
                open -= 1;
            }
        }
        if open == 0 {
            break;
        }
    }
    out
}

/// Vereinigt die Werkzeuge zu einem Körper (getrennte Werkzeuge bleiben getrennte Schalen) und
/// liefert die Zahl seiner Stücke; die Volumenprobe gilt nur für Paare, die sich berühren.
fn unite(
    doc: &Document,
    kernel: &AnalyticKernel,
    tools: &[Solid],
) -> Result<(Solid, usize), FeatureError> {
    let mut iter = tools.iter();
    let Some(first) = iter.next() else {
        return Err(no_target());
    };
    let mut acc = first.clone();
    let mut acc_lumps = lumps(kernel, &acc);
    for t in iter {
        let joined = kernel
            .boolean(&acc, t, BoolOp::Union)
            .map_err(|e| boolean_error(&acc, t, &e))?;
        let n = lumps(kernel, &joined);
        if n < acc_lumps + lumps(kernel, t) {
            check_volume(doc, BoolOp::Union, &acc, t, &joined)?;
        }
        acc = joined;
        acc_lumps = n;
    }
    Ok((acc, acc_lumps))
}

/// Zerlegt ein Ergebnis in seine Stücke (Hohlräume bleiben bei ihrem Stück), das größte zuerst;
/// neue Flächen tragen die Herkunft der Extrusion oder Drehung.
pub(crate) fn largest_first(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    mut solid: Solid,
) -> Result<Vec<Solid>, FeatureError> {
    solid.assign_origin(id.0);
    let pieces = split_lumps(&solid, &kernel.tolerance);
    if pieces.len() <= 1 {
        return Ok(pieces);
    }
    let mut sized = pieces
        .into_iter()
        .map(|p| Ok((volume(doc, &p)?, p)))
        .collect::<Result<Vec<_>, FeatureError>>()?;
    // Stabil: Bei gleichem Volumen bleibt die Reihenfolge des Kernels.
    sized.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(sized.into_iter().map(|(_, p)| p).collect())
}

/// Wem ein Ergebnis einer Extrusion oder Drehung mit Operation gehört.
pub(crate) enum Owner {
    /// Platz eines beteiligten Körpers.
    Participant(BodyRef),
    /// Neuer Körper (abgetrenntes Stück) mit fester Kennung.
    Piece(BodyKey),
}

impl Document {
    /// Körper, die das Feature `id` verbraucht (ersetzt): wie [`FeatureKind::consumed_bodies`], bei
    /// einer Extrusion oder Drehung mit Operation die beteiligten Körper ihrer letzten gelungenen
    /// Berechnung. Ohne Ergebnis (Fehler, unterdrückt) gilt bei fester Liste diese, bei `Auto`
    /// nichts: Ohne Rechnung weiß niemand, was `Auto` berührt. Für ein unbekanntes Feature leer.
    pub fn consumed_by(&self, id: FeatureId) -> Vec<BodyRef> {
        let Some(f) = self.feature(id) else {
            return Vec::new();
        };
        if !f.kind.combines_bodies() {
            return f.kind.consumed_bodies();
        }
        if let Some(r) = &f.result {
            return r.participants.iter().chain(&r.absorbed).copied().collect();
        }
        match f.kind.combine_data() {
            Some((_, Participants::Fixed(list))) => {
                let mut out: Vec<BodyRef> = Vec::with_capacity(list.len());
                for r in list {
                    if !out.contains(r) {
                        out.push(*r);
                    }
                }
                out
            }
            _ => f.kind.consumed_bodies(),
        }
    }

    /// Wem das Ergebnis `r` einer Extrusion oder Drehung mit Operation gehört (Spec §6.1); `None`
    /// für andere Arten, ohne Ergebnis und für einen Index außerhalb.
    pub(crate) fn owner_of(&self, r: BodyRef) -> Option<Owner> {
        let f = self.feature(r.feature)?;
        if !f.kind.combines_bodies() {
            return None;
        }
        let Some(res) = f.result.as_ref() else {
            // Nur die Schale kennt ihre Plätze schon ohne Rechnung (ein Körper je Ziel).
            let mut bodies = f.kind.consumed_bodies();
            if matches!(f.kind, FeatureKind::Combine(_)) {
                bodies.truncate(1);
            }
            return bodies.get(r.index).map(|b| Owner::Participant(*b));
        };
        if let Some(p) = res.participants.get(r.index) {
            return Some(Owner::Participant(*p));
        }
        res.piece_keys
            .get(r.index - res.participants.len())
            .map(|k| Owner::Piece(*k))
    }

    /// Hängt die Körperbezüge des Features an `idx` um, deren Kennung (`body_key`) sich seit der
    /// letzten gelungenen Berechnung geändert hat, weil eine Extrusion oder Drehung mit Operation
    /// ihre Plätze neu verteilt hat (Spec §6.1): auf das Ergebnis derselben Extrusion mit der
    /// gemerkten Kennung, bei einem beim Verbinden aufgegangenen Körper auf die Vereinigung. Gibt
    /// es keins, ist das ein Fehler mit dem Namen des Körpers, nie still ein anderer Körper.
    /// Verglichen wird je Bezug: Nur ein vom Nutzer geänderter Bezug hat keinen gemerkten Eintrag
    /// und wird nach der nächsten gelungenen Berechnung neu gemerkt; die übrigen werden weiter
    /// geprüft.
    pub(crate) fn follow_body_keys(&mut self, idx: usize) -> Result<(), FeatureError> {
        let f = &self.features[idx];
        let refs = crate::timeline::body_refs(&f.kind);
        let keys = keys_by_place(&refs, &f.body_keys);
        let mut new_refs = refs.clone();
        for (i, r) in refs.iter().enumerate() {
            let Some(producer) = self.feature(r.feature) else {
                continue;
            };
            let extrude = matches!(
                producer.kind,
                FeatureKind::Extrude { .. } | FeatureKind::Revolve { .. } | FeatureKind::Hole(_)
            );
            let Some(res) = producer.result.as_ref() else {
                continue; // Fehler oder unterdrückt: meldet der normale Weg.
            };
            let stored = keys[i];
            // Bezug auf einen Körper einer Extrusion „Neuer Körper“, den es nicht mehr gibt (z. B.
            // ältere Datei: zwei Profile Ecke an Ecke gaben früher zwei Körper, jetzt einen):
            // dieselbe klare Meldung wie für eine verlorene Kennung (Entscheidung A1).
            let gone = extrude && !producer.kind.combines_bodies() && r.index >= res.bodies.len();
            let Some(key) = stored.or_else(|| gone.then(|| natural_key(*r))) else {
                continue;
            };
            // Eine Extrusion „Neuer Körper“ verteilt keine Plätze um; nur eine Kennung aus der
            // Zeit mit Operation (danach umgestellt) wird dort geprüft, damit der Bezug nicht
            // still den neuen Körper an seinem Platz nimmt.
            let new_body_after_op = extrude && key != natural_key(*r);
            if !producer.kind.combines_bodies() && !new_body_after_op && !gone {
                continue;
            }
            if r.index < res.bodies.len() && self.body_key(*r) == key {
                continue;
            }
            let found = (0..res.bodies.len())
                .map(|index| BodyRef {
                    feature: r.feature,
                    index,
                })
                .find(|c| self.body_key(*c) == key)
                .or_else(|| {
                    let mut absorbed = res.absorbed.iter();
                    let gone = absorbed.find(|a| self.body_key(**a) == key)?;
                    Some(BodyRef {
                        feature: r.feature,
                        index: res.heir_of(*gone)?,
                    })
                })
                // Nicht mehr beteiligt (Umstellen auf „Neuer Körper“, aus der festen Liste
                // genommen): Der Körper mit der gemerkten Kennung liegt wieder unverändert vor
                // der Extrusion, der Bezug folgt ihm (Handtest F4, wie Fusion; so stimmt auch
                // der Hinweis „wird umgehängt“ im Fenster).
                .or_else(|| {
                    self.visible_at(idx)
                        .into_iter()
                        .find(|c| c.feature != r.feature && self.body_key(*c) == key)
                });
            match found {
                Some(c) => new_refs[i] = c,
                None => {
                    let own = key.feature == r.feature.0 && key.index & PIECE_KEY_BIT == 0;
                    let name = if own {
                        // Ein Körper aus der Zeit als „Neuer Körper“: sein Platz gehört jetzt
                        // einem Beteiligten, der Name kommt darum von der Extrusion selbst (wie
                        // `body_display_name`; ob es damals mehrere Körper gab, ist nicht mehr
                        // bekannt, darum Nummer ab dem zweiten Platz).
                        let index = key.index as usize;
                        crate::parts::numbered_body_name(&producer.name, index, index > 0)
                    } else {
                        self.body_display_name(BodyRef {
                            feature: FeatureId(key.feature),
                            index: key.index as usize,
                        })
                        .unwrap_or_else(|| {
                            self.feature(r.feature)
                                .map_or_else(String::new, |f| f.name.clone())
                        })
                    };
                    return Err(FeatureError::InvalidInput(tr!(
                        "feature-body-key-lost",
                        name = name
                    )));
                }
            }
        }
        if new_refs == refs {
            return Ok(());
        }
        self.set_body_refs(idx, &new_refs, &keys);
        Ok(())
    }

    /// Schreibt die Körperbezüge des Features an `idx` um (Reihenfolge wie
    /// [`crate::timeline::body_refs`]) und gibt ihm eine neue Version. Die gemerkten Kennungen
    /// `keys` (je Bezug) bleiben, auch nach dem Folgen in eine Vereinigung; nur der Bezug des
    /// Eintrags wandert mit.
    pub(crate) fn set_body_refs(&mut self, idx: usize, refs: &[BodyRef], keys: &[Option<BodyKey>]) {
        let version = self.bump();
        let f = &mut self.features[idx];
        for (slot, new) in crate::timeline::body_refs_mut(&mut f.kind)
            .into_iter()
            .zip(refs)
        {
            *slot = *new;
        }
        f.version = version;
        f.body_keys = refs
            .iter()
            .zip(keys)
            .filter_map(|(r, k)| Some((*r, (*k)?)))
            .collect();
    }

    /// Merkt nach einer gelungenen Berechnung je Körperbezug des Features an `idx` dessen
    /// Kennung. Schon gemerkte Einträge bleiben (je Bezug verglichen), Einträge für nicht mehr
    /// vorhandene Bezüge fallen weg. Gespeichert (Bild, Datei) werden davon nur die Einträge für
    /// Bezüge auf Extrusionen und Drehungen mit Operation ([`Document::stored_body_keys`]).
    pub(crate) fn remember_body_keys(&mut self, idx: usize) {
        let refs = crate::timeline::body_refs(&self.features[idx].kind);
        let old = keys_by_place(&refs, &self.features[idx].body_keys);
        let keys: Vec<(BodyRef, BodyKey)> = refs
            .iter()
            .zip(old)
            .map(|(r, key)| (*r, key.unwrap_or_else(|| self.body_key(*r))))
            .collect();
        self.features[idx].body_keys = keys;
    }

    /// Die gemerkten Kennungen des Features `f`, die ins Bild und in die Datei gehören: nur für
    /// Bezüge auf eine Extrusion oder Drehung mit Operation (nur dort verteilen sich Plätze neu).
    /// Alte Dokumente haben solche Bezüge nicht und bleiben bytegleich.
    pub(crate) fn stored_body_keys(&self, f: &crate::model::Feature) -> Vec<(BodyRef, BodyKey)> {
        f.body_keys
            .iter()
            .filter(|(r, k)| {
                self.feature(r.feature).is_some_and(|p| {
                    p.kind.combines_bodies()
                        // Nach dem Umstellen auf „Neuer Körper“: eine Kennung aus der Zeit mit
                        // Operation muss bleiben, sonst nähme der Bezug nach dem Laden still den
                        // neuen Körper an seinem Platz.
                        || (matches!(
                            p.kind,
                            FeatureKind::Extrude { .. }
                                | FeatureKind::Revolve { .. }
                                | FeatureKind::Hole(_)
                        ) && *k != natural_key(*r))
                })
            })
            .copied()
            .collect()
    }

    /// Die Körperbezüge späterer Features auf Ergebnisse des Features `id`: je Eintrag das
    /// spätere Feature, die Stelle des Bezugs in dessen Bezügen und der Bezug. Für den Hinweis
    /// im Bearbeiten-Fenster und den Vergleich vor/nach einer Änderung (Spec §6.1).
    pub fn later_body_refs_to(&self, id: FeatureId) -> Vec<(FeatureId, usize, BodyRef)> {
        let Some(idx) = self.index_of(id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for f in &self.features[idx + 1..] {
            for (pos, r) in crate::timeline::body_refs(&f.kind).into_iter().enumerate() {
                if r.feature == id {
                    out.push((f.id, pos, r));
                }
            }
        }
        out
    }

    /// Die Körperbezüge des Features `id` in fester Reihenfolge (wie
    /// [`Document::later_body_refs_to`] sie zählt); leer für ein unbekanntes Feature.
    pub fn body_refs_of(&self, id: FeatureId) -> Vec<BodyRef> {
        self.feature(id)
            .map(|f| crate::timeline::body_refs(&f.kind))
            .unwrap_or_default()
    }

    /// Die gemerkte Kennung des Bezugs `r` am Feature `consumer` (Spec §6.1), falls es eine gibt.
    pub fn remembered_body_key(&self, consumer: FeatureId, r: BodyRef) -> Option<BodyKey> {
        self.feature(consumer)?
            .body_keys
            .iter()
            .find(|(s, _)| *s == r)
            .map(|(_, k)| *k)
    }

    /// Vor einer Änderung der Extrusion oder Drehung an `idx`, die Plätze neu verteilen kann
    /// (Operation oder Beteiligte): Jeder spätere Bezug auf sie ohne gemerkte Kennung bekommt die
    /// Kennung, die er jetzt meint. Sonst nähme ein Bezug, der seit dem Laden oder Rückgängig nicht
    /// gerechnet wurde (unterdrückt, hinter dem Marker), still den neuen Inhalt seines Platzes
    /// (Ledger-Entscheidung 19 und Gegenrichtung). Bei „Neuer Körper“ ist das der Platz selbst
    /// (`(Extrusion, Index)`, ohne Rechnung bekannt); bei einer Operation die Kennung des aktuellen
    /// Ergebnisses. Hat die Extrusion oder Drehung mit Operation kein Ergebnis (Fehler,
    /// unterdrückt), lässt sich nicht sagen, welchen Körper der Bezug meint; dann bleibt er ohne
    /// Eintrag (Vermerk in offene-punkte.md). Die Kennung geht mit Bild und Datei.
    pub(crate) fn pin_body_keys_before_edit(&mut self, idx: usize) {
        let producer = &self.features[idx];
        let id = producer.id;
        let combining = producer.kind.combines_bodies();
        let slots = producer.result.as_ref().map(|r| r.bodies.len());
        if combining && slots.is_none() {
            return;
        }
        let mut pins: Vec<(usize, BodyRef, BodyKey)> = Vec::new();
        for (k, f) in self.features.iter().enumerate().skip(idx + 1) {
            for r in crate::timeline::body_refs(&f.kind) {
                if r.feature != id || f.body_keys.iter().any(|(s, _)| *s == r) {
                    continue;
                }
                let key = if combining {
                    if r.index >= slots.unwrap_or(0) {
                        continue; // Kein Körper an diesem Platz: meldet der normale Weg.
                    }
                    self.body_key(r)
                } else {
                    natural_key(r)
                };
                pins.push((k, r, key));
            }
        }
        for (k, r, key) in pins {
            self.features[k].body_keys.push((r, key));
        }
    }
}

/// Die gemerkte Kennung je Bezug aus den Einträgen `entries`. Zeigen mehrere Bezüge auf denselben
/// Platz (zwei Körper, die in einer Vereinigung aufgegangen sind), gehört dem n-ten von ihnen der
/// n-te Eintrag; gibt es nur einen, gilt er für alle.
pub(crate) fn keys_by_place(
    refs: &[BodyRef],
    entries: &[(BodyRef, BodyKey)],
) -> Vec<Option<BodyKey>> {
    refs.iter()
        .enumerate()
        .map(|(i, r)| {
            let same = || entries.iter().filter(|(s, _)| s == r).map(|(_, k)| *k);
            let n = refs[..i].iter().filter(|s| *s == r).count();
            same().nth(n).or_else(|| same().next())
        })
        .collect()
}

/// Kennung des Ergebnisses `r` einer Extrusion oder Drehung „Neuer Körper“: der Platz selbst.
fn natural_key(r: BodyRef) -> BodyKey {
    BodyKey {
        feature: r.feature.0,
        index: u32::try_from(r.index).unwrap_or(u32::MAX),
    }
}
