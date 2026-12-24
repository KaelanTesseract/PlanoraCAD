//! Bohrung im App-Zustand (TP 11, Task 11): Anlegen und Ändern als je ein Rückgängig-Schritt,
//! Rechnen auf einer Kopie (Prüfung im Fenster, Vorschau), Meldungen mit dem Feld, in dem sie
//! stehen, und die Auswahl aus der Gewindebibliothek. Das Fenster ist [`crate::hole_dialog`].

use crate::state::{AppState, EditOutcome, SketchRequest};
use planora_feature::clearance::{ClearanceStandard, Fastener, clearance_sizes};
use planora_feature::thread_library::{self, ThreadSize, ThreadStandard};
use planora_feature::{
    BodyRef, Document, FeatureError, FeatureId, FeatureKind, FeatureStatus, FieldKey, Formulas,
    HoleFeature, field_keys, field_label, field_value,
};
use planora_i18n::tr;

/// Eingaben einer Bohrung zum Anlegen oder Bearbeiten, mit den Formeln der Felder.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleSpec {
    pub feature: HoleFeature,
    pub formulas: Formulas,
}

impl HoleSpec {
    pub fn kind(&self) -> FeatureKind {
        FeatureKind::Hole(Box::new(self.feature.clone()))
    }
}

impl AppState {
    /// Öffnet das Fenster „Bohrung“ zum Anlegen im nächsten Bild; eine offene Skizze wird vorher
    /// beendet (lässt sie sich nicht beenden, öffnet nichts).
    pub fn request_hole_dialog(&mut self) {
        if self.try_close_sketch().is_ok() {
            self.sketch_request = Some(SketchRequest::Hole);
        }
    }

    /// Legt eine Bohrung an: ein Rückgängig-Schritt „Bohrung“. Lässt sie sich nicht berechnen,
    /// bleibt das Dokument unverändert und die Meldung steht in `message`. Eine offene Skizze
    /// wird vorher beendet.
    pub fn create_hole(&mut self, spec: HoleSpec) -> Result<FeatureId, String> {
        self.try_close_sketch()?;
        let kind = spec.kind();
        let label = kind.label();
        let id = self.add_checked_named(self.next_name(&label), kind, spec.formulas)?;
        self.count_name(&label);
        // Die Kamera bleibt, wie bei den übrigen Fenstern.
        self.refresh_with(None, false);
        Ok(id)
    }

    /// Übernimmt die bearbeitete Bohrung `id` (ein Rückgängig-Schritt). Spätere Körperbezüge
    /// folgen ihrer Kennung wie bei [`AppState::apply_extrude_edit`]; `repicked` sind die
    /// ausdrücklich neu angehakten Körper (ihre gemerkte Kennung entfällt).
    pub fn apply_hole_edit(
        &mut self,
        id: FeatureId,
        spec: HoleSpec,
        repicked: &[BodyRef],
    ) -> Result<EditOutcome, String> {
        if !is_hole(&self.document, id) {
            return self.fail(FeatureError::UnknownFeature.to_string());
        }
        self.end_sketch_for(None)?;
        self.apply_kind_edit(id, spec.kind(), spec.formulas, repicked)
    }
}

fn is_hole(doc: &Document, id: FeatureId) -> bool {
    matches!(doc.feature(id).map(|f| &f.kind), Some(FeatureKind::Hole(_)))
}

/// Rechnet `spec` auf einer Kopie des Dokuments wie [`AppState::create_hole`] bzw. (mit `editing`)
/// [`AppState::apply_hole_edit`]. Die Meldung ist die der Bohrung selbst, ohne ihren Namen; bei
/// Abbruch ist sie leer.
pub fn hole_on_copy(
    doc: &Document,
    spec: &HoleSpec,
    editing: Option<FeatureId>,
    repicked: &[BodyRef],
    cancelled: &dyn Fn() -> bool,
) -> Result<(Document, FeatureId), String> {
    if cancelled() {
        return Err(String::new());
    }
    let mut doc = doc.clone();
    let (kind, formulas) = (spec.kind(), spec.formulas.clone());
    let id = match editing {
        None => doc
            .add_feature_with_formulas(kind.label(), kind, formulas)
            .map_err(|e| e.to_string())?,
        Some(id) if is_hole(&doc, id) => {
            doc.update_with_formulas_repicked(id, |k| *k = kind, formulas, repicked)
                .map_err(|e| e.to_string())?;
            id
        }
        Some(_) => return Err(FeatureError::UnknownFeature.to_string()),
    };
    match doc.feature(id).map(|f| f.status.clone()) {
        Some(FeatureStatus::Ok) => Ok((doc, id)),
        Some(FeatureStatus::Error(e) | FeatureStatus::Skipped(e)) => Err(e),
        // Unterdrückt oder hinter dem Marker: nichts zu rechnen, also auch kein Fehler.
        Some(FeatureStatus::Suppressed | FeatureStatus::NotComputed) => Ok((doc, id)),
        None => Err(FeatureError::UnknownFeature.to_string()),
    }
}

/// Wie viele spätere Schritte sich auf die Bohrung beziehen, wenn sich ihre Körper ändern (Hinweis
/// im Fenster, wie [`crate::state::affected_later_steps_revolve`]).
pub fn affected_later_steps_hole(state: &AppState, id: FeatureId, h: &HoleFeature) -> usize {
    let doc = &state.document;
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::Hole(old)) if old.participants != h.participants => {
            let refs = doc.later_body_refs_to(id);
            let mut later: Vec<FeatureId> = refs.into_iter().map(|(f, _, _)| f).collect();
            later.dedup();
            later.len()
        }
        _ => 0,
    }
}

/// Die Meldung `error` der Berechnung von `h` mit dem Namen des Felds davor („Tiefe: …“), wenn sie
/// zu einem Feld gehört; das „Ungültige Eingabe:“ davor entfällt dann. Die Berechnung meldet nur
/// Texte; erkannt wird die Meldung an ihnen.
pub fn named_error(h: &HoleFeature, error: &str) -> String {
    let intro = tr!("feature-err-invalid-input", detail = "");
    let detail = error.strip_prefix(intro.trim_end()).unwrap_or(error).trim();
    match error_label(h, detail) {
        Some(label) => tr!("field-error", label = label, error = detail),
        None => error.to_string(),
    }
}

fn error_label(h: &HoleFeature, error: &str) -> Option<String> {
    use FieldKey::*;
    let kind = FeatureKind::Hole(Box::new(h.clone()));
    let visible = field_keys(&kind);
    let value = |k: FieldKey| field_value(&kind, k).filter(|_| visible.contains(&k));
    let tol = planora_math::Tolerance::default().linear;
    // Das erste sichtbare Feld der Liste, dessen Wert die Bedingung erfüllt.
    let first = |keys: &[FieldKey], bad: &dyn Fn(f64) -> bool| {
        keys.iter()
            .copied()
            .find(|k| value(*k).is_some_and(bad))
            .map(|k| field_label(&kind, k))
    };
    let any = |_: f64| true;
    if error == tr!("hole-error-size") {
        first(&[Durchmesser, Tiefe, SenkDurchmesser, SenkTiefe], &|v| {
            v <= tol
        })
    } else if error == tr!("hole-error-angle") {
        first(&[SenkWinkel, SpitzenWinkel], &|v| v <= 0.0 || v >= 180.0)
    } else if error == tr!("hole-error-counterbore-depth") {
        // Bei „Bis“ gibt es kein Feld „Tiefe“.
        first(&[Tiefe, SenkTiefe], &any)
    } else if error == tr!("hole-error-sink-diameter") {
        first(&[SenkDurchmesser], &any)
    } else if error == tr!("hole-error-target-offset") {
        first(&[ZielVersatz], &any)
    } else if error == tr!("hole-error-thread-length") {
        first(&[GewindeLaenge], &any)
    } else if error == tr!("hole-error-thread-offset") {
        first(&[GewindeVersatz], &|v| v < 0.0).or_else(|| first(&[GewindeLaenge], &any))
    } else if [
        tr!("hole-error-target-miss"),
        tr!("hole-error-target-at-start"),
        tr!("hole-error-target-surface"),
    ]
    .contains(&error.to_string())
    {
        Some(tr!("revolve-target"))
    } else {
        None
    }
}

// ---- Gewindebibliothek ----------------------------------------------------------------------

/// Innengewinde-Klassen von `designation`, für die es Maße gibt (die Bibliothek nennt je Familie
/// alle Klassen, 1B gilt aber nicht für jede Bezeichnung).
pub fn thread_classes(s: ThreadStandard, designation: &str) -> Vec<&'static str> {
    thread_library::classes(s, true)
        .iter()
        .copied()
        .filter(|c| thread_library::dims(s, designation, c, true).is_some())
        .collect()
}

/// Übliche Klasse: 6H bzw. 2B, sonst die erste mit Maßen; `None` bei unbekannter Bezeichnung.
pub fn default_class(s: ThreadStandard, designation: &str) -> Option<String> {
    let classes = thread_classes(s, designation);
    let usual = classes.iter().find(|c| matches!(**c, "6H" | "2B"));
    usual.or(classes.first()).map(|c| c.to_string())
}

/// Bezeichnungen der Größe, für die es Maße gibt.
pub fn thread_designations(s: ThreadStandard, size: &str) -> Vec<String> {
    let mut list = thread_library::designations(s, size);
    list.retain(|d| thread_library::taper_dims(s, d).is_some() || default_class(s, d).is_some());
    list
}

/// Größen mit mindestens einer brauchbaren Bezeichnung.
pub fn thread_sizes(s: ThreadStandard) -> Vec<&'static str> {
    usable_sizes(s).map(|z| z.label).collect()
}

fn usable_sizes(s: ThreadStandard) -> impl Iterator<Item = &'static ThreadSize> {
    thread_library::sizes(s)
        .iter()
        .filter(move |z| !thread_designations(s, z.label).is_empty())
}

/// Größe, zu der `designation` gehört; `None`, wenn die Bibliothek sie nicht kennt.
pub fn size_of(s: ThreadStandard, designation: &str) -> Option<&'static ThreadSize> {
    let holds = |z: &&ThreadSize| {
        let list = thread_library::designations(s, z.label);
        list.iter().any(|d| d == designation)
    };
    thread_library::sizes(s).iter().find(holds)
}

/// Größe und Bezeichnung (Regelgewinde), deren Nenndurchmesser `diameter` am nächsten liegt.
pub fn propose(s: ThreadStandard, diameter: f64) -> Option<(&'static str, String)> {
    let known = thread_library::suggest(s, diameter, true)
        .and_then(|d| size_of(s, &d))
        .map(|z| (z.label, thread_designations(s, z.label)))
        .filter(|(_, list)| !list.is_empty());
    let (label, list) = match known {
        Some(k) => k,
        // Die nächste Größe hat keine Maße: die nächste brauchbare.
        None => {
            let label = nearest(usable_sizes(s).map(|z| (z.label, z.nominal)), diameter)?;
            (label, thread_designations(s, label))
        }
    };
    Some((label, list.into_iter().next()?))
}

/// Nennmaß der Schraubengröße (mm); `None`, wenn die Bibliothek sie nicht kennt.
pub fn clearance_nominal(s: ClearanceStandard, size: &str) -> Option<f64> {
    // Die Nennmaße der Schrauben sind die der Gewinde mit demselben Namen.
    let threads = thread_library::sizes(match s {
        ClearanceStandard::Iso => ThreadStandard::IsoMetric,
        ClearanceStandard::Asme => ThreadStandard::Unified,
    });
    threads.iter().find(|z| z.label == size).map(|z| z.nominal)
}

/// Schraubengröße, deren Nenndurchmesser `diameter` am nächsten liegt.
pub fn propose_clearance(s: ClearanceStandard, f: Fastener, diameter: f64) -> Option<&'static str> {
    let nominal = |label: &'static str| Some((label, clearance_nominal(s, label)?));
    nearest(
        clearance_sizes(s, f).into_iter().filter_map(nominal),
        diameter,
    )
}

/// Der Eintrag mit dem nächsten Maß; bei Gleichstand der erste, `None` ohne brauchbares Maß.
fn nearest(list: impl Iterator<Item = (&'static str, f64)>, diameter: f64) -> Option<&'static str> {
    if !(diameter.is_finite() && diameter > 0.0) {
        return None;
    }
    list.min_by(|a, b| {
        let d = |v: f64| (v - diameter).abs();
        d(a.1).total_cmp(&d(b.1))
    })
    .map(|(label, _)| label)
}
