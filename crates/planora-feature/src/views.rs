//! Ansichts-Zustand des Dokuments (TP 8 E2): Kameraart je Fenster sowie benannte Ansichten, die
//! Home-Ansicht und der Rahmen „Vorne“ (Spec §5.5). Sie gehören zum Dokument
//! ([`crate::Snapshot::views`]) und damit zu Datei und Rückgängig; sie zählen nicht zum Modell
//! (keine Neuberechnung). Die Zuordnung zur Datei (ohne serde in diesem Crate) steht in
//! planora-project.

use crate::error::FeatureError;
use crate::model::Document;
use planora_i18n::tr;
use planora_math::{DQuat, DVec3, Frame};
use std::collections::HashSet;

/// Kameraart eines Ansichtsfensters (wie in Fusion unter „Ansicht → Kamera“).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CameraMode {
    /// Orthografisch: Parallelprojektion.
    Orthographic,
    /// Perspektivisch (Vorgabe).
    #[default]
    Perspective,
    /// Perspektivisch, aber parallel, solange der Würfel genau auf eine Fläche zeigt.
    PerspectiveOrthoFaces,
}

/// Längster Name einer benannten Ansicht in Zeichen (wie bei den Auswahlsätzen).
pub const MAX_NAMED_VIEW_NAME_CHARS: usize = 200;

/// Eine gespeicherte Kamera: Zielpunkt, Abstand dazu, Drehung und Kameraart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewCam {
    pub target: DVec3,
    pub distance: f64,
    pub rotation: DQuat,
    pub mode: CameraMode,
}

/// Die Home-Ansicht des Dokuments: eine Kamera, optional mit „Einpassen“ beim Aufrufen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomeView {
    pub cam: ViewCam,
    pub fit: bool,
}

/// Dauerhafte Kennung einer benannten Ansicht (ab 1); wird innerhalb eines Dokuments nicht
/// wiederverwendet (siehe [`NamedViews::next_id`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NamedViewId(pub u64);

/// Eine benannte Ansicht: Kennung, Name und Kamera.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedView {
    pub id: NamedViewId,
    pub name: String,
    pub cam: ViewCam,
}

/// Ansichten eines Dokuments: Home, Rahmen „Vorne“ (`None` heißt: die Vorgabe der Grundebenen),
/// die benannten Ansichten in Browser-Reihenfolge und die nächste zu vergebende Kennung
/// (0 heißt: noch keine vergeben, die erste ist 1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NamedViews {
    pub home: Option<HomeView>,
    pub front_frame: Option<Frame>,
    pub user: Vec<NamedView>,
    pub next_id: u64,
}

/// Name für den Vergleich: getrimmt, Groß/klein egal.
fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

impl NamedViews {
    /// Nichts gespeichert (dann braucht die Datei kein Format 39; der Zähler allein zählt nicht).
    pub fn is_default(&self) -> bool {
        self.home.is_none() && self.front_frame.is_none() && self.user.is_empty()
    }

    /// Die Ansicht mit der Kennung `id`.
    pub fn get(&self, id: NamedViewId) -> Option<&NamedView> {
        self.user.iter().find(|v| v.id == id)
    }

    /// Legt eine Ansicht am Ende der Liste an und gibt ihre Kennung zurück. Der Name wird
    /// getrimmt; leer, zu lang oder schon vergeben (Groß/klein egal) ist ein Fehler, damit nie
    /// ein Stand entsteht, den das Lesen der Datei ablehnen würde.
    pub fn create(&mut self, name: &str, cam: ViewCam) -> Result<NamedViewId, FeatureError> {
        let name = self.checked_name(name, None)?;
        // Kennungen beginnen bei 1, wie nach dem Laden einer Datei.
        let id = NamedViewId(self.next_id.max(1));
        let next =
            id.0.checked_add(1)
                .filter(|n| *n < u64::MAX)
                .ok_or_else(|| FeatureError::InvalidInput(tr!("named-view-ids-broken")))?;
        self.next_id = next;
        self.user.push(NamedView { id, name, cam });
        Ok(id)
    }

    /// Benennt eine Ansicht um. Ungültiger Name oder unbekannte Ansicht → Fehler, nichts
    /// geändert; `Ok(false)`, wenn der Name gleich bleibt.
    pub fn rename(&mut self, id: NamedViewId, name: &str) -> Result<bool, FeatureError> {
        if self.get(id).is_none() {
            return Err(FeatureError::InvalidInput(tr!("named-view-unknown")));
        }
        let name = self.checked_name(name, Some(id))?;
        match self.user.iter_mut().find(|v| v.id == id) {
            Some(v) if v.name != name => {
                v.name = name;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Entfernt eine Ansicht; die Kennung wird nicht wieder vergeben. `false`, wenn es sie nicht
    /// gibt.
    pub fn remove(&mut self, id: NamedViewId) -> bool {
        let n = self.user.len();
        self.user.retain(|v| v.id != id);
        self.user.len() != n
    }

    /// Vorgabename einer neuen Ansicht: Stamm (aus `tr!`, de „Benannte Ansicht“, en „Named View“)
    /// mit der kleinsten freien Zahl ab 1, ohne Leerzeichen dazwischen wie in Fusion.
    pub fn next_default_name(&self, stem: &str) -> String {
        let taken: HashSet<String> = self.user.iter().map(|v| name_key(&v.name)).collect();
        // Unter n + 1 Zahlen ist bei n Ansichten eine frei; die Suche endet also immer.
        (1..=self.user.len() + 1)
            .map(|k| format!("{stem}{k}"))
            .find(|n| !taken.contains(&name_key(n)))
            .unwrap_or_else(|| format!("{stem}{}", self.user.len() + 1))
    }

    /// Prüft Kennungen, Zähler und Namen: jede Kennung ≥ 1 und nur einmal, der Zähler größer als
    /// jede Kennung, jeder Name gültig und nur einmal.
    pub fn check(&self) -> Result<(), FeatureError> {
        let mut seen = HashSet::new();
        let mut names = HashSet::new();
        for v in &self.user {
            if v.id.0 == 0 || v.id.0 >= self.next_id || !seen.insert(v.id) {
                return Err(FeatureError::InvalidInput(tr!("named-view-ids-broken")));
            }
            // Dieselbe Regel wie beim Lesen der Datei: nicht leer, nicht zu lang, nicht doppelt.
            check_name_form(&v.name)?;
            if !names.insert(name_key(&v.name)) {
                return Err(FeatureError::InvalidInput(tr!("named-view-name-taken")));
            }
        }
        Ok(())
    }

    /// Prüft einen Namen (getrimmt) und dass ihn keine andere Ansicht als `except` trägt.
    fn checked_name(
        &self,
        name: &str,
        except: Option<NamedViewId>,
    ) -> Result<String, FeatureError> {
        let name = check_name_form(name)?;
        let key = name_key(&name);
        if self
            .user
            .iter()
            .any(|v| Some(v.id) != except && name_key(&v.name) == key)
        {
            return Err(FeatureError::InvalidInput(tr!("named-view-name-taken")));
        }
        Ok(name)
    }
}

/// Prüft die Form eines Namens (getrimmt): nicht leer, höchstens [`MAX_NAMED_VIEW_NAME_CHARS`]
/// Zeichen.
fn check_name_form(name: &str) -> Result<String, FeatureError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(FeatureError::InvalidInput(tr!("named-view-name-empty")));
    }
    if name.chars().count() > MAX_NAMED_VIEW_NAME_CHARS {
        return Err(FeatureError::InvalidInput(tr!(
            "named-view-name-long",
            max = MAX_NAMED_VIEW_NAME_CHARS
        )));
    }
    Ok(name.to_string())
}

impl Document {
    /// Die Ansichten des Dokuments.
    pub fn named_views(&self) -> &NamedViews {
        &self.views
    }

    /// Legt eine benannte Ansicht an (siehe [`NamedViews::create`]); zählt nur bei Erfolg als
    /// Änderung (des Dokuments, nicht des Modells).
    pub fn create_named_view(
        &mut self,
        name: &str,
        cam: ViewCam,
    ) -> Result<NamedViewId, FeatureError> {
        let id = self.views.create(name, cam)?;
        self.drawing_edits += 1;
        Ok(id)
    }

    /// Benennt eine Ansicht um. Ungültiger oder doppelter Name, unbekannte Ansicht → Fehler,
    /// nichts geändert; `Ok(false)`, wenn der Name gleich bleibt (keine Änderung).
    pub fn rename_named_view(&mut self, id: NamedViewId, name: &str) -> Result<bool, FeatureError> {
        let changed = self.views.rename(id, name)?;
        if changed {
            self.drawing_edits += 1;
        }
        Ok(changed)
    }

    /// Löscht eine benannte Ansicht; zählt nur, wenn es sie gab.
    pub fn remove_named_view(&mut self, id: NamedViewId) -> bool {
        let removed = self.views.remove(id);
        if removed {
            self.drawing_edits += 1;
        }
        removed
    }

    /// Setzt oder löscht die Home-Ansicht; `true` und gezählt nur bei echter Änderung.
    pub fn set_home_view(&mut self, home: Option<HomeView>) -> bool {
        if self.views.home == home {
            return false;
        }
        self.views.home = home;
        self.drawing_edits += 1;
        true
    }

    /// Setzt oder löscht den Rahmen „Vorne“; `true` und gezählt nur bei echter Änderung.
    pub fn set_front_frame(&mut self, frame: Option<Frame>) -> bool {
        if self.views.front_frame == frame {
            return false;
        }
        self.views.front_frame = frame;
        self.drawing_edits += 1;
        true
    }
}
