//! Maße einer Zeichnung im Dokument: Hinzufügen, Ändern, Löschen, Prüfen und Auflösen gegen
//! die exakten Körper.

use crate::compute::MAX_COORD_MM;
use crate::drawings::MAX_POS_MM;
use crate::error::FeatureError;
use crate::georef::resolve_geo_cached;
use crate::model::Document;
use crate::refs::RefCache;
use planora_drawing::annotate::ResolvedDims;
use planora_drawing::center_mark::MarkSpot;
use planora_drawing::dimension::{
    ChainMode, DimId, DimKind, DimSpec, Geo3, GeoRef, GeoRefData, TagData,
    Tolerance as DimTolerance, ref_count,
};
use planora_drawing::limits::MAX_DIMENSIONS;
use planora_drawing::stroke::extent_of;
use planora_drawing::{
    Basis, DrawBody, Drawing, DrawingId, ViewId, ViewKind, dimension_key, measure,
};
use planora_i18n::{DisplayUnit, tr};
use planora_kernel::Solid;
use planora_math::{DVec3, Tolerance};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::convert::Infallible;

/// Höchstzahl der Nachkommastellen eines Maßes.
pub const MAX_DECIMALS: u8 = 3;
/// Höchstzahl der Zeichen eines eigenen Maßtextes.
pub const MAX_DIM_TEXT_CHARS: usize = 200;
/// Höchstzahl der Zeichen einer Passungsangabe (z. B. „H7“).
pub const MAX_FIT_CHARS: usize = 50;
/// Größter Betrag eines Toleranzwerts in Millimetern.
pub const MAX_TOL_MM: f64 = 1000.0;
/// Längste Rolle einer Flächenmarke in einem Maßbezug (die Rollen des Programms sind kurz,
/// z. B. „Loch 3, Wand 12“).
pub const MAX_ROLE_CHARS: usize = 64;
/// Größter Betrag einer Koordinate eines Hinweispunkts (wie bei den übrigen Verweisen in der
/// Datei: Ursprung plus Größe am Rand des Rechenbereichs).
pub const MAX_HINT_MM: f64 = 2.0 * MAX_COORD_MM;

fn bad(m: impl Into<String>) -> FeatureError {
    FeatureError::InvalidInput(m.into())
}

/// Die Daten des Bezugs passen zu seiner Art (Kantenbezüge mit Kantendaten, Flächenbezüge mit
/// Flächendaten), und alle Hinweispunkte sind endlich mit Beträgen höchstens [`MAX_HINT_MM`].
fn ref_ok(r: &GeoRef) -> bool {
    let p = |v: DVec3| v.is_finite() && v.abs().max_element() <= MAX_HINT_MM;
    let data_ok = |d: &GeoRefData| match d {
        GeoRefData::Face(t) => p(t.hint),
        GeoRefData::Edge { a, b, hint } => p(a.hint) && p(b.hint) && p(*hint),
    };
    match r {
        GeoRef::Edge(d @ GeoRefData::Edge { .. })
        | GeoRef::EdgeEnd {
            edge: d @ GeoRefData::Edge { .. },
            ..
        }
        | GeoRef::Center(d @ GeoRefData::Edge { .. })
        | GeoRef::Face(d @ GeoRefData::Face(_)) => data_ok(d),
        _ => false,
    }
}

/// Alle Flächenmarken des Bezugs haben Rollen mit höchstens [`MAX_ROLE_CHARS`] Zeichen.
fn roles_ok(r: &GeoRef) -> bool {
    let short = |t: &TagData| t.role.chars().count() <= MAX_ROLE_CHARS;
    let data = match r {
        GeoRef::Edge(d) | GeoRef::EdgeEnd { edge: d, .. } | GeoRef::Center(d) | GeoRef::Face(d) => {
            d
        }
    };
    match data {
        GeoRefData::Face(t) => short(t),
        GeoRefData::Edge { a, b, .. } => short(a) && short(b),
    }
}

/// Ist der Bezug einer Mittelpunktmarke gültig (wie bei Maßen)?
pub(crate) fn geo_ref_ok(r: &GeoRef) -> bool {
    ref_ok(r) && roles_ok(r)
}

/// Prüft die Zahlen und Texte eines einzelnen Maßes.
fn validate_spec(m: &DimSpec, unit: DisplayUnit) -> Result<(), String> {
    let (lo, hi) = ref_count(m.kind);
    if m.refs.len() < lo || m.refs.len() > hi {
        return Err(tr!("feature-dim-ref-count"));
    }
    if !m.refs.iter().all(ref_ok) {
        return Err(tr!("feature-dim-ref-invalid"));
    }
    if !m.refs.iter().all(roles_ok) {
        return Err(tr!(
            "feature-dim-role-long",
            max = MAX_ROLE_CHARS.to_string()
        ));
    }
    let pos = |x: f64| x.is_finite() && x.abs() <= MAX_POS_MM;
    if !pos(m.offset) {
        return Err(tr!("feature-dim-line-offset"));
    }
    if !pos(m.angle) {
        return Err(tr!("feature-dim-leader-angle"));
    }
    if !pos(m.text_shift.0) || !pos(m.text_shift.1) {
        return Err(tr!("feature-dim-text-shift"));
    }
    if m.decimals > MAX_DECIMALS {
        return Err(tr!("feature-dim-decimals", max = MAX_DECIMALS.to_string()));
    }
    if m.text_override
        .as_ref()
        .is_some_and(|t| t.chars().count() > MAX_DIM_TEXT_CHARS)
    {
        return Err(tr!(
            "feature-dim-text-long",
            max = MAX_DIM_TEXT_CHARS.to_string()
        ));
    }
    let tol_ok = |x: f64| x.is_finite() && x.abs() <= MAX_TOL_MM;
    let tolerance_ok = match &m.tolerance {
        DimTolerance::None => true,
        DimTolerance::Symmetric(v) => tol_ok(*v),
        DimTolerance::Limits { upper, lower } | DimTolerance::LimitSizes { upper, lower } => {
            tol_ok(*upper) && tol_ok(*lower)
        }
        DimTolerance::Fit(text) => {
            if text.chars().count() > MAX_FIT_CHARS {
                return Err(tr!("feature-dim-fit-long", max = MAX_FIT_CHARS.to_string()));
            }
            true
        }
    };
    if !tolerance_ok {
        // Die Toleranzen gelten in der Einheit der Zeichnung (Winkel in Grad), nicht in der
        // Einstellung der Oberfläche.
        if m.kind == DimKind::Angle {
            return Err(tr!(
                "feature-dim-tolerance",
                max = MAX_TOL_MM.to_string(),
                unit = "°"
            ));
        }
        return Err(planora_i18n::with_unit(unit, || {
            tr!(
                "feature-dim-tolerance",
                max = planora_i18n::len_arg(MAX_TOL_MM, MAX_TOL_MM.to_string()),
                unit = planora_i18n::unit_symbol()
            )
        }));
    }
    Ok(())
}

/// Prüft die Maße einer Zeichnung (Teil von [`crate::validate_drawing`]): Kennungen eindeutig,
/// größer als null und kleiner als der Maßzähler; Ansicht vorhanden und keine Isometrie;
/// Bezugszahl, Zahlen und Texte (siehe `validate_spec`); Maße einer Gruppe mit gleicher Art,
/// Ansicht und Kettenart (Kette oder Bezugsmaße), Reihenfolge in der Gruppe eindeutig und kleiner als
/// [`MAX_DIMENSIONS`]; höchstens [`MAX_DIMENSIONS`] Maße.
pub(crate) fn validate_dimensions(d: &Drawing) -> Result<(), String> {
    if d.next_dim == 0 || d.next_dim == u64::MAX {
        return Err(tr!("feature-dim-counter-invalid"));
    }
    if d.dimensions.len() > MAX_DIMENSIONS {
        return Err(tr!("feature-dim-max", max = MAX_DIMENSIONS.to_string()));
    }
    let views: HashMap<ViewId, ViewKind> = d.views.iter().map(|v| (v.id, v.kind)).collect();
    let mut ids = HashSet::with_capacity(d.dimensions.len());
    let mut groups: HashMap<u64, (DimKind, ViewId, ChainMode)> = HashMap::new();
    let mut orders: HashSet<(u64, u32)> = HashSet::new();
    for m in &d.dimensions {
        if m.id.0 == 0 || m.id.0 >= d.next_dim {
            return Err(tr!("feature-dim-id-invalid"));
        }
        if !ids.insert(m.id) {
            return Err(tr!("feature-dim-id-twice"));
        }
        match views.get(&m.view) {
            None => return Err(tr!("feature-dim-no-view")),
            Some(kind) if !kind.is_normal() => {
                return Err(tr!("feature-dim-isometric"));
            }
            Some(_) => {}
        }
        validate_spec(m, d.unit)?;
        if let Some(c) = m.chain {
            let first = *groups.entry(c.group).or_insert((m.kind, m.view, c.mode));
            if first.2 != c.mode {
                return Err(tr!("feature-dim-chain-mix"));
            }
            if (first.0, first.1) != (m.kind, m.view) {
                return Err(tr!("feature-dim-chain-same"));
            }
            if c.order as usize >= MAX_DIMENSIONS {
                return Err(tr!(
                    "feature-dim-chain-order",
                    max = (MAX_DIMENSIONS - 1).to_string()
                ));
            }
            if !orders.insert((c.group, c.order)) {
                return Err(tr!("feature-dim-chain-twice"));
            }
        }
    }
    Ok(())
}

impl Document {
    /// Fügt einer Zeichnung ein Maß hinzu; die Kennung wird vergeben (`spec.id` wird ersetzt).
    /// Bei ungültigem Maß bleibt das Dokument unverändert.
    pub fn add_dimension(
        &mut self,
        drawing: DrawingId,
        spec: DimSpec,
    ) -> Result<DimId, FeatureError> {
        let mut new_id = None;
        self.update_drawing(drawing, |d| {
            if d.next_dim != u64::MAX {
                new_id = Some(d.add_dimension(spec));
            }
        })?;
        new_id.ok_or_else(|| bad(tr!("feature-dim-counter-used")))
    }

    /// Ändert ein Maß auf einer Kopie und prüft das Ergebnis; die Kennung lässt sich nicht
    /// ändern. Bei Fehler bleibt das Dokument unverändert.
    pub fn update_dimension(
        &mut self,
        drawing: DrawingId,
        id: DimId,
        f: impl FnOnce(&mut DimSpec),
    ) -> Result<(), FeatureError> {
        let mut spec = self.dimension_spec(drawing, id)?.clone();
        f(&mut spec);
        if spec.id != id {
            return Err(bad(tr!("feature-dim-id-fixed")));
        }
        self.update_drawing(drawing, |d| {
            if let Some(m) = d.dimensions.iter_mut().find(|m| m.id == id) {
                *m = spec;
            }
        })
    }

    /// Löscht ein Maß.
    pub fn delete_dimension(&mut self, drawing: DrawingId, id: DimId) -> Result<(), FeatureError> {
        self.dimension_spec(drawing, id)?;
        self.update_drawing(drawing, |d| {
            d.remove_dimension(id);
        })
    }

    fn dimension_spec(&self, drawing: DrawingId, id: DimId) -> Result<&DimSpec, FeatureError> {
        self.drawing(drawing)
            .ok_or_else(|| bad(tr!("feature-drawing-unknown")))?
            .dimension(id)
            .ok_or_else(|| bad(tr!("feature-dim-unknown")))
    }

    /// Löst alle Maße der Zeichnung gegen die Körper `solids` auf und misst sie: je Maß die
    /// Bezüge über [`resolve_geo`](crate::resolve_geo), dann [`measure`] mit der Basis der Ansicht und der
    /// Ausdehnung der Körper. Fehler bleiben im Ergebnis des einzelnen Maßes (kein Abbruch);
    /// `last_known` bleibt leer (das führt die Oberfläche).
    ///
    /// **Achtung, Schnittansichten:** Maße einer Schnittansicht fehlen im Ergebnis ganz (weder
    /// aufgelöst noch verloren), weil hier keine geschnittenen Körper bekannt sind. Wer eine Zeichnung
    /// mit Schnitten auflöst, nimmt [`resolve_drawing_dimensions_views`].
    pub fn resolve_dimensions(
        &self,
        drawing: DrawingId,
        solids: &[&Solid],
    ) -> Result<ResolvedDims, FeatureError> {
        let d = self
            .drawing(drawing)
            .ok_or_else(|| bad(tr!("feature-drawing-unknown")))?;
        match resolve_drawing_dimensions(d, solids, || Ok::<(), Infallible>(())) {
            Ok(out) => Ok(out),
            Err(never) => match never {},
        }
    }
}

/// Wie [`Document::resolve_dimensions`], aber für eine Zeichnung ohne Dokument (etwa eine Kopie
/// im Arbeitsthread des Exports). `check` wird vor jedem Maß gerufen; liefert es einen Fehler
/// (z. B. „Abgebrochen“), endet die Auflösung mit diesem Fehler.
///
/// **Achtung, Schnittansichten:** Maße einer Schnittansicht fehlen im Ergebnis ganz (weder
/// aufgelöst noch verloren), weil hier keine geschnittenen Körper bekannt sind. Wer eine Zeichnung
/// mit Schnitten auflöst, nimmt [`resolve_drawing_dimensions_views`].
pub fn resolve_drawing_dimensions<E>(
    d: &Drawing,
    solids: &[&Solid],
    check: impl FnMut() -> Result<(), E>,
) -> Result<ResolvedDims, E> {
    resolve_drawing_dimensions_keyed(d, solids, check).map(|(dims, _)| dims)
}

/// Wie [`resolve_drawing_dimensions`], dazu der geometrische Schlüssel
/// ([`planora_drawing::dimension_key`]) jedes Maßes, dessen Bezüge sich auflösen ließen und das
/// einen Schlüssel hat (auch wenn die Messung danach scheitert). Die Oberfläche merkt sich die
/// Schlüssel, damit ein Maß, das später seinen Bezug verliert, nicht doppelt vorgeschlagen wird.
///
/// Dasselbe wie [`resolve_drawing_dimensions_views`] ohne geschnittene Körper.
///
/// **Achtung, Schnittansichten:** Maße einer Schnittansicht fehlen im Ergebnis ganz (weder
/// aufgelöst noch verloren), weil hier keine geschnittenen Körper bekannt sind. Wer eine Zeichnung
/// mit Schnitten auflöst, nimmt [`resolve_drawing_dimensions_views`].
#[allow(clippy::type_complexity)]
pub fn resolve_drawing_dimensions_keyed<E>(
    d: &Drawing,
    solids: &[&Solid],
    check: impl FnMut() -> Result<(), E>,
) -> Result<(ResolvedDims, HashMap<DimId, String>), E> {
    resolve_drawing_dimensions_views(d, solids, &BTreeMap::new(), check)
}

/// Ausdehnung der Körper `solids` (wie die Ansichtsrechnung, siehe [`extent_of`]).
fn extent_of_solids(solids: &[&Solid]) -> f64 {
    let bodies: Vec<DrawBody> = solids
        .iter()
        .map(|s| DrawBody {
            name: String::new(),
            solid: s,
        })
        .collect();
    extent_of(&bodies)
}

/// Wie [`resolve_drawing_dimensions_keyed`], aber Maße einer Schnittansicht (Spec §9.3) werden
/// gegen die geschnittenen Körper dieser Ansicht aus `view_solids` aufgelöst, mit deren
/// Ausdehnung; Maße der übrigen Ansichten gegen `solids`. Fehlt eine Schnittansicht in
/// `view_solids` (ihr Schnitt ist noch nicht berechnet), fehlen ihre Maße in `by_view`: Sie gelten
/// weder als aufgelöst noch als verloren.
#[allow(clippy::type_complexity)]
pub fn resolve_drawing_dimensions_views<'a, E>(
    d: &Drawing,
    solids: &[&'a Solid],
    view_solids: &BTreeMap<ViewId, Vec<&'a Solid>>,
    mut check: impl FnMut() -> Result<(), E>,
) -> Result<(ResolvedDims, HashMap<DimId, String>), E> {
    let tol = Tolerance::default();
    let extent = extent_of_solids(solids);
    // Ausdehnung je Schnittansicht, einmal gerechnet.
    let mut extents: HashMap<ViewId, f64> = HashMap::new();
    // Ein Speicher für den ganzen Durchgang: Prüfpunkte und Achsbereiche werden je Fläche nur
    // einmal berechnet (gleiches Ergebnis wie ohne Speicher; die Schlüssel sind die Körper).
    let cache = RefCache::new();
    let mut out = ResolvedDims::default();
    let mut keys = HashMap::new();
    for m in &d.dimensions {
        check()?;
        // Die Prüfung der Zeichnung stellt sicher, dass die Ansicht existiert.
        let Some(view) = d.view(m.view) else {
            continue;
        };
        let (bodies, extent): (&[&'a Solid], f64) = if view.section.is_some() {
            let Some(cut) = view_solids.get(&m.view) else {
                continue;
            };
            let e = *extents
                .entry(m.view)
                .or_insert_with(|| extent_of_solids(cut));
            (cut.as_slice(), e)
        } else {
            (solids, extent)
        };
        let basis = Basis::of(view.kind);
        let result = m
            .refs
            .iter()
            .map(|r| resolve_geo_cached(bodies, r, &tol, &cache))
            .collect::<Result<Vec<Geo3>, _>>()
            .and_then(|geos| {
                if let Some(k) = dimension_key(m.kind, &geos, &basis, view.kind, extent) {
                    keys.insert(m.id, k);
                }
                measure(m.kind, &geos, &basis, view.kind, extent)
            });
        out.by_view
            .entry(m.view)
            .or_default()
            .push((m.clone(), result));
    }
    for m in &d.center_marks {
        check()?;
        let Some(view) = d.view(m.view) else {
            continue;
        };
        let (bodies, extent): (&[&'a Solid], f64) = if view.section.is_some() {
            let Some(cut) = view_solids.get(&m.view) else {
                continue;
            };
            let e = *extents
                .entry(m.view)
                .or_insert_with(|| extent_of_solids(cut));
            (cut.as_slice(), e)
        } else {
            (solids, extent)
        };
        // Wie ein Radiusmaß: Mittelpunkt und Radius des runden Bezugs.
        let spot = resolve_geo_cached(bodies, &m.geo, &tol, &cache)
            .and_then(|g| {
                let basis = Basis::of(view.kind);
                measure(DimKind::Radius, &[g], &basis, view.kind, extent)
            })
            .ok()
            .and_then(|r| MarkSpot::of(&r.anchor));
        out.centers
            .entry(m.view)
            .or_default()
            .push((m.clone(), spot));
    }
    Ok((out, keys))
}

/// Lässt Maße an ausgeblendeten Körpern ruhen. `dims` wurde gegen alle Körper `all`
/// (eingeblendete und ausgeblendete) aufgelöst, wie vor dem Ausblenden. Ein Maß einer Ansicht
/// ohne Schnitt ruht, wenn einer seiner Bezüge gegen die eingeblendeten Körper `shown` nicht
/// oder anders aufgeht als gegen `all` (er hängt dann an einem ausgeblendeten Körper und würde
/// sonst verloren gehen oder auf einen gleich gebauten Nachbarn springen). Ruhende Maße fallen
/// aus `by_view` heraus und stehen in `resting`; eingeblendet kommen sie zurück.
pub fn rest_hidden_dimensions(
    d: &Drawing,
    dims: &mut ResolvedDims,
    shown: &[&Solid],
    all: &[&Solid],
) {
    let tol = Tolerance::default();
    let (cache_all, cache_shown) = (RefCache::new(), RefCache::new());
    let mut resting = BTreeSet::new();
    for (view, entries) in dims.by_view.iter_mut() {
        if d.view(*view).is_none_or(|v| v.section.is_some()) {
            continue;
        }
        entries.retain(|(spec, _)| {
            let rests = spec.refs.iter().any(|r| {
                let whole = resolve_geo_cached(all, r, &tol, &cache_all);
                whole.is_ok() && resolve_geo_cached(shown, r, &tol, &cache_shown) != whole
            });
            if rests {
                resting.insert(spec.id);
            }
            !rests
        });
    }
    for (view, entries) in dims.centers.iter_mut() {
        if d.view(*view).is_none_or(|v| v.section.is_some()) {
            continue;
        }
        entries.retain(|(m, _)| {
            let whole = resolve_geo_cached(all, &m.geo, &tol, &cache_all);
            whole.is_err() || resolve_geo_cached(shown, &m.geo, &tol, &cache_shown) == whole
        });
    }
    dims.resting.extend(resting);
}

/// Wie [`rest_hidden_dimensions`] für Schnittansichten: `view_solids` sind die geschnittenen
/// eingeblendeten Körper je Ansicht (gegen sie wurden ihre Maße aufgelöst), `hidden` die
/// ausgeblendeten exakten Körper (ungeschnitten) mit ihrer Stelle unter allen exakten Körpern
/// (die Nummer trägt die Herkunft ihrer Schnittfläche, wie vor dem Ausblenden). Hat eine Schnittansicht Maße, werden die
/// ausgeblendeten Körper an ihrer Ebene geschnitten; ein Maß ruht, wenn einer seiner Bezüge gegen
/// den ganzen Schnitt aufgeht, gegen den eingeblendeten aber nicht oder anders (er hängt an einem
/// ausgeblendeten Körper, auch an dessen Schnittfläche). Ein Körper, dessen Schnitt scheitert,
/// zählt nicht.
pub fn rest_hidden_section_dimensions(
    d: &Drawing,
    dims: &mut ResolvedDims,
    view_solids: &BTreeMap<ViewId, Vec<&Solid>>,
    hidden: &[(usize, &Solid)],
) {
    use planora_drawing::section::{CutOutcome, cut_body};
    if hidden.is_empty() {
        return;
    }
    let tol = Tolerance::default();
    let mut resting = BTreeSet::new();
    let ResolvedDims {
        by_view, centers, ..
    } = dims;
    let views: BTreeSet<ViewId> = by_view.keys().chain(centers.keys()).copied().collect();
    for view in &views {
        let (mut none, mut no_marks) = (Vec::new(), Vec::new());
        let entries = by_view.get_mut(view).unwrap_or(&mut none);
        let marks = centers.get_mut(view).unwrap_or(&mut no_marks);
        let Some((spec, kind)) = d
            .view(*view)
            .and_then(|v| v.section.as_ref().map(|s| (s, v.kind)))
        else {
            continue;
        };
        let Some(shown) = view_solids
            .get(view)
            .filter(|_| !entries.is_empty() || !marks.is_empty())
        else {
            continue;
        };
        let plane = spec.plane(kind);
        let cut: Vec<Solid> = hidden
            .iter()
            .filter_map(|&(i, s)| match cut_body(s, i, &plane, &tol).ok()? {
                CutOutcome::Kept => Some(s.clone()),
                CutOutcome::Removed => None,
                CutOutcome::Cut { solid, .. } => Some(solid),
            })
            .collect();
        if cut.is_empty() {
            continue;
        }
        let all: Vec<&Solid> = shown.iter().copied().chain(cut.iter()).collect();
        let (cache_all, cache_shown) = (RefCache::new(), RefCache::new());
        entries.retain(|(spec, _)| {
            let rests = spec.refs.iter().any(|r| {
                let whole = resolve_geo_cached(&all, r, &tol, &cache_all);
                whole.is_ok() && resolve_geo_cached(shown, r, &tol, &cache_shown) != whole
            });
            if rests {
                resting.insert(spec.id);
            }
            !rests
        });
        marks.retain(|(m, _)| {
            let whole = resolve_geo_cached(&all, &m.geo, &tol, &cache_all);
            whole.is_err() || resolve_geo_cached(shown, &m.geo, &tol, &cache_shown) == whole
        });
    }
    dims.resting.extend(resting);
}
