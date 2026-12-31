//! Auswahl aus der Gewindebibliothek für die Fenster „Bohrung“ und „Gewinde“ (TP 11): Norm, Größe,
//! Bezeichnung, Klasse und Richtung ([`ThreadChoice`]). `internal` ist überall die Seite: innen
//! (Lochwand) oder außen (Bolzen).

use crate::hole_choice::DEFAULT_DIAMETER;
use crate::hole_state::propose_for_hole;
use crate::msg::Msg;
use crate::operation_ui::combo;
use crate::state::AppState;
use planora_feature::ThreadSpec;
use planora_feature::thread_library::{self, ThreadLibrary, ThreadStandard};
use planora_i18n::tr;
use planora_project::custom_threads::load_custom_threads;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

/// Gewindenormen für zylindrische oder kegelige Gewinde; eigene Gewinde nur, wenn es sie auf der
/// Seite gibt.
pub fn thread_standards(lib: &ThreadLibrary, tapered: bool, internal: bool) -> Vec<ThreadStandard> {
    let mut list = lib.standards(tapered);
    list.retain(|s| *s != ThreadStandard::Custom || !lib.classes(*s, internal).is_empty());
    list
}

/// Klassen von `designation` auf der Seite (1B etwa gilt nicht für jede).
pub fn thread_classes(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    designation: &str,
    internal: bool,
) -> Vec<String> {
    lib.classes_of(s, designation, internal)
}

/// Übliche Klasse: in der Norm 6H bzw. 2B, außen 6g bzw. 2A, sonst die erste; `None` bei
/// unbekannter Bezeichnung.
pub fn default_class(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    designation: &str,
    internal: bool,
) -> Option<String> {
    let classes = thread_classes(lib, s, designation, internal);
    let norm = s != ThreadStandard::Custom;
    let names = if internal { ["6H", "2B"] } else { ["6g", "2A"] };
    let usual = classes.iter().find(|c| norm && names.contains(&c.as_str()));
    usual.or(classes.first()).cloned()
}

/// Bezeichnungen der Größe, für die es Maße gibt.
pub fn thread_designations(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    size: &str,
    internal: bool,
) -> Vec<String> {
    let mut list = lib.designations(s, size);
    list.retain(|d| {
        thread_library::taper_dims(s, d).is_some() || default_class(lib, s, d, internal).is_some()
    });
    list
}

/// Größen mit mindestens einer brauchbaren Bezeichnung.
pub fn thread_sizes(lib: &ThreadLibrary, s: ThreadStandard, internal: bool) -> Vec<String> {
    usable_sizes(lib, s, internal)
        .map(|(label, _)| label)
        .collect()
}

fn usable_sizes(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    internal: bool,
) -> impl Iterator<Item = (String, f64)> {
    let list = lib.sizes(s).into_iter();
    list.filter(move |(label, _)| !thread_designations(lib, s, label, internal).is_empty())
}

/// Größe mit Nenndurchmesser, zu der `designation` gehört; `None`, wenn die Bibliothek sie nicht
/// kennt.
pub fn size_of(lib: &ThreadLibrary, s: ThreadStandard, designation: &str) -> Option<(String, f64)> {
    let mut sizes = lib.sizes(s).into_iter();
    sizes.find(|(label, _)| lib.designations(s, label).iter().any(|d| d == designation))
}

/// Größe und Bezeichnung (Regelgewinde), deren Nenndurchmesser `diameter` am nächsten liegt.
pub fn propose(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    diameter: f64,
    internal: bool,
) -> Option<(String, String)> {
    let known = lib
        .suggest(s, diameter, internal)
        .and_then(|d| size_of(lib, s, &d))
        .map(|(label, _)| (thread_designations(lib, s, &label, internal), label))
        .filter(|(list, _)| !list.is_empty());
    let (list, label) = match known {
        Some(k) => k,
        // Die nächste Größe hat keine Maße: die nächste brauchbare.
        None => {
            let label = nearest(usable_sizes(lib, s, internal), diameter)?;
            (thread_designations(lib, s, &label, internal), label)
        }
    };
    Some((label, list.into_iter().next()?))
}

/// Der Eintrag mit dem nächsten Maß; bei Gleichstand der erste, `None` ohne brauchbares Maß.
fn nearest(list: impl Iterator<Item = (String, f64)>, diameter: f64) -> Option<String> {
    if !(diameter.is_finite() && diameter > 0.0) {
        return None;
    }
    list.min_by(|a, b| {
        let d = |v: f64| (v - diameter).abs();
        d(a.1).total_cmp(&d(b.1))
    })
    .map(|(label, _)| label)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThreadChoice {
    /// Die Bibliothek beim Öffnen des Fensters ([`crate::state::AppState::thread_library`]).
    pub(crate) library: Arc<ThreadLibrary>,
    pub(crate) internal: bool,
    pub(crate) standard: ThreadStandard,
    pub(crate) designation: String,
    pub(crate) class: String,
    pub(crate) right_handed: bool,
    /// Volle Länge statt Länge und Versatz.
    pub(crate) full: bool,
    /// „Modelliert“: echte Gänge im Körper statt nur einer Linie.
    pub(crate) modeled: bool,
    /// Das gespeicherte Gewinde: Seine Maße gelten, solange die Wahl dieselbe ist.
    pub(crate) stored: Option<ThreadSpec>,
    /// Seite, für die [`Self::stored`] gilt.
    stored_internal: bool,
    /// Letzte Bezeichnung und Klasse der anderen Normen.
    pub(crate) kept: Vec<(ThreadStandard, String, String)>,
}

/// Größe zur Bezeichnung; eine unbekannte Bezeichnung steht selbst da.
pub(crate) fn size_text(lib: &ThreadLibrary, s: ThreadStandard, designation: &str) -> String {
    size_of(lib, s, designation).map_or_else(|| designation.to_string(), |(label, _)| label)
}

/// Die Einträge der Bibliothek; ein gespeicherter, den sie nicht hat, steht davor.
pub(crate) fn with_stored(stored: Option<String>, known: Vec<String>) -> Vec<String> {
    let stored = stored.filter(|s| !known.contains(s));
    stored.into_iter().chain(known).collect()
}

/// Normen des Gewindetyps, dazu eine gespeicherte, die er sonst nicht hat.
pub(crate) fn standard_list(
    lib: &ThreadLibrary,
    tapered: bool,
    internal: bool,
    stored: Option<ThreadStandard>,
) -> Vec<ThreadStandard> {
    let mut list = thread_standards(lib, tapered, internal);
    if let Some(s) = stored.filter(|s| !list.contains(s)) {
        list.push(s);
    }
    list
}

/// Größen einer Norm, dazu die der gespeicherten Bezeichnung `stored`.
pub(crate) fn size_list(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    tapered: bool,
    internal: bool,
    stored: Option<&str>,
) -> Vec<String> {
    let known = if thread_standards(lib, tapered, internal).contains(&s) {
        thread_sizes(lib, s, internal)
    } else {
        Vec::new()
    };
    with_stored(stored.map(|d| size_text(lib, s, d)), known)
}

/// Bezeichnungen der Größe `size`, dazu die gespeicherte, wenn sie zu ihr gehört.
pub(crate) fn designation_list(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    tapered: bool,
    internal: bool,
    size: &str,
    stored: Option<&str>,
) -> Vec<String> {
    let known = if thread_standards(lib, tapered, internal).contains(&s) {
        thread_designations(lib, s, size, internal)
    } else {
        Vec::new()
    };
    let stored = stored.filter(|d| size_text(lib, s, d) == size);
    with_stored(stored.map(str::to_string), known)
}

impl ThreadChoice {
    /// Eine leere Wahl; Größe und Klasse setzt erst ein Vorschlag.
    pub(crate) fn new(library: &Arc<ThreadLibrary>, internal: bool) -> ThreadChoice {
        ThreadChoice {
            library: library.clone(),
            internal,
            standard: ThreadStandard::IsoMetric,
            designation: String::new(),
            class: String::new(),
            right_handed: true,
            full: true,
            modeled: false,
            stored: None,
            stored_internal: internal,
            kept: Vec::new(),
        }
    }

    /// Neue Wahl: die Größe, deren Nennmaß `diameter` am nächsten liegt. Eine Norm, die es zum
    /// Gewindetyp nicht gibt, weicht der ersten. Ohne Vorschlag bleibt die Wahl.
    pub(crate) fn propose(&mut self, diameter: f64) {
        self.kept.clear();
        if !thread_standards(&self.library, false, self.internal).contains(&self.standard) {
            self.standard = ThreadStandard::IsoMetric;
        }
        self.propose_here(diameter);
    }

    /// Wie [`ThreadChoice::propose`], aber nach dem Kerndurchmesser einer Bohrung.
    pub(crate) fn propose_core(&mut self, diameter: f64) {
        self.kept.clear();
        if !thread_standards(&self.library, false, self.internal).contains(&self.standard) {
            self.standard = ThreadStandard::IsoMetric;
        }
        // Nur ein Schritt: Eine Größe dazwischen könnte die gewählte Klasse nicht kennen.
        match propose_for_hole(&self.library, self.standard, diameter) {
            Some((_, d)) => self.set_designation(d),
            None => self.propose_here(diameter),
        }
    }

    fn propose_here(&mut self, diameter: f64) {
        if let Some((_, d)) = propose(&self.library, self.standard, diameter, self.internal) {
            self.set_designation(d);
        }
    }

    /// Das gespeicherte Gewinde, wenn es zur gewählten Norm gehört.
    fn stored_here(&self) -> Option<&ThreadSpec> {
        self.stored_side().filter(|t| t.standard == self.standard)
    }

    fn stored_side(&self) -> Option<&ThreadSpec> {
        let here = self.stored_internal == self.internal;
        self.stored.as_ref().filter(|_| here)
    }

    /// Stellt die Wahl auf die Seite einer Fläche mit `diameter` um. Mit `keep` bleibt das
    /// Gewinde, wenn es das dort gibt; sonst gilt der Vorschlag. `true`: Es ist geblieben.
    pub(crate) fn set_side(&mut self, internal: bool, diameter: f64, keep: bool) -> bool {
        if internal != self.internal {
            self.internal = internal;
            self.kept.clear();
        }
        let classes = self.class_list();
        if !keep || classes.is_empty() {
            self.propose(diameter);
            return false;
        }
        if !classes.contains(&self.class) {
            self.set_designation(self.designation.clone());
        }
        true
    }

    /// Wählt die Bezeichnung; die Klasse bleibt, wenn es sie dort gibt. Sonst gilt die
    /// gespeicherte bzw. die übliche.
    pub(crate) fn set_designation(&mut self, d: String) {
        if !thread_classes(&self.library, self.standard, &d, self.internal).contains(&self.class) {
            let stored = self.stored_here().filter(|t| t.designation == d);
            let stored = stored.map(|t| t.class.clone());
            if let Some(c) =
                stored.or_else(|| default_class(&self.library, self.standard, &d, self.internal))
            {
                self.class = c;
            }
        }
        self.designation = d;
    }

    /// Wählt die Größe mit ihrem Regelgewinde.
    pub(crate) fn set_size(&mut self, size: &str) {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        let list = match thread_designations(&self.library, self.standard, size, self.internal) {
            known if known.is_empty() => designation_list(
                &self.library,
                self.standard,
                false,
                self.internal,
                size,
                stored,
            ),
            known => known,
        };
        if let Some(d) = list.into_iter().next() {
            self.set_designation(d);
        }
    }

    /// Wechselt die Norm: Dort gilt die letzte Wahl, sonst die Größe mit dem nächsten Nennmaß.
    pub(crate) fn set_standard(&mut self, s: ThreadStandard) {
        if s == self.standard {
            return;
        }
        let nominal = self.nominal();
        let left = (self.standard, self.designation.clone(), self.class.clone());
        self.kept.push(left);
        self.standard = s;
        if let Some(i) = self.kept.iter().position(|k| k.0 == s) {
            (_, self.designation, self.class) = self.kept.remove(i);
        } else if thread_standards(&self.library, false, self.internal).contains(&s) {
            self.propose_here(nominal);
        } else if let Some(t) = self.stored_here().cloned() {
            (self.designation, self.class) = (t.designation, t.class);
        }
    }

    pub(crate) fn standard_list(&self) -> Vec<ThreadStandard> {
        standard_list(
            &self.library,
            false,
            self.internal,
            self.stored_side().map(|t| t.standard),
        )
    }

    pub(crate) fn size(&self) -> String {
        size_text(&self.library, self.standard, &self.designation)
    }

    pub(crate) fn size_list(&self) -> Vec<String> {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        size_list(&self.library, self.standard, false, self.internal, stored)
    }

    pub(crate) fn designation_list(&self) -> Vec<String> {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        designation_list(
            &self.library,
            self.standard,
            false,
            self.internal,
            &self.size(),
            stored,
        )
    }

    pub(crate) fn class_list(&self) -> Vec<String> {
        let stored = self.stored_here();
        let stored = stored.filter(|t| t.designation == self.designation);
        with_stored(
            stored.map(|t| t.class.clone()),
            thread_classes(
                &self.library,
                self.standard,
                &self.designation,
                self.internal,
            ),
        )
    }

    /// Nenndurchmesser der Wahl.
    pub(crate) fn nominal(&self) -> f64 {
        match (
            size_of(&self.library, self.standard, &self.designation),
            self.stored_side(),
        ) {
            (Some((_, nominal)), _) => nominal,
            (None, Some(t)) => t.dims.major,
            (None, None) => DEFAULT_DIAMETER,
        }
    }

    pub(crate) fn spec(&self) -> Result<ThreadSpec, Msg> {
        if let Some(t) = self.stored_here()
            && (&t.designation, &t.class) == (&self.designation, &self.class)
        {
            return Ok(ThreadSpec {
                right_handed: self.right_handed,
                ..t.clone()
            });
        }
        ThreadSpec::from_library(
            &self.library,
            self.standard,
            &self.designation,
            &self.class,
            self.internal,
            self.right_handed,
        )
        .map_err(|e| Msg::Raw(e.to_string()))
    }
}

/// Öffentlicher Name der Gewindenorm.
fn standard_text(s: ThreadStandard) -> String {
    match s {
        ThreadStandard::IsoMetric => tr!("hole-thread-iso"),
        ThreadStandard::Unified => tr!("hole-thread-unified"),
        ThreadStandard::PipeParallel => tr!("hole-thread-g"),
        ThreadStandard::Npt => tr!("hole-thread-npt"),
        ThreadStandard::RcTaper => tr!("hole-thread-rc"),
        ThreadStandard::Custom => tr!("hole-thread-custom"),
    }
}

/// Auswahlliste aus Texten; `list` läuft nur, solange sie aufgeklappt ist. Der jetzige Text steht
/// auch dann da, wenn er in der Liste fehlt. Beim Aufklappen ist der jetzige sichtbar. Liefert den
/// neu gewählten.
pub(crate) fn text_combo(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    list: impl FnOnce() -> Vec<String>,
) -> Option<String> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(current)
        .show_ui(ui, |ui| {
            let opened = just_opened(ui);
            for text in list() {
                let r = ui.selectable_label(text == current, &text);
                if opened && text == current {
                    let at_once = egui::style::ScrollAnimation::none();
                    r.scroll_to_me_animation(Some(egui::Align::Center), at_once);
                }
                if r.clicked() && text != current {
                    picked = Some(text);
                }
            }
        });
    picked
}

/// Ob die Liste in `ui` im vorigen Bild noch zu war. Das Bild, in dem egui nur misst, zählt nicht:
/// Was dort gerollt wird, geht verloren. Ein neu geöffnetes abgedocktes Fenster zählt wieder ab null,
/// die gemerkte Zahl kann also auch größer sein.
fn just_opened(ui: &egui::Ui) -> bool {
    let id = ui.scope_id().with("zuletzt-offen");
    let now = ui.ctx().cumulative_frame_nr();
    let last = ui.data(|d| d.get_temp::<u64>(id));
    if !ui.is_sizing_pass() {
        ui.data_mut(|d| d.insert_temp(id, now));
    }
    last.is_none_or(|n| n != now && n + 1 != now)
}

/// Zeilen „Größe“, „Bezeichnung“, „Klasse“ und „Richtung“ der Wahl `t`; `id` unterscheidet die
/// Fenster.
pub(crate) fn choice_rows(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug + Copy,
    t: &mut ThreadChoice,
) {
    ui.label(tr!("hole-size"));
    if let Some(size) = text_combo(ui, ("hole-size", id), &t.size(), || t.size_list()) {
        t.set_size(&size);
    }
    ui.end_row();
    ui.label(tr!("hole-designation"));
    let list = || t.designation_list();
    if let Some(d) = text_combo(ui, ("hole-designation", id), &t.designation, list) {
        t.set_designation(d);
    }
    ui.end_row();
    // G hat innen nur eine Klasse ohne Namen: kein Feld.
    let classes = t.class_list();
    if !t.class.is_empty() || classes.iter().any(|c| !c.is_empty()) {
        ui.label(tr!("hole-class"));
        if let Some(c) = text_combo(ui, ("hole-class", id), &t.class, || classes) {
            t.class = c;
        }
        ui.end_row();
    }
    ui.label(tr!("extrude-direction"));
    combo(
        ui,
        ("hole-hand", id),
        &mut t.right_handed,
        &[
            (true, tr!("hole-hand-right")),
            (false, tr!("hole-hand-left")),
        ],
    );
    ui.end_row();
}

/// Zeile der Gewindenorm mit der Bezeichnung `label` und den Normen `list`; liefert die neu
/// gewählte.
pub(crate) fn standard_row(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    mut s: ThreadStandard,
    list: Vec<ThreadStandard>,
) -> Option<ThreadStandard> {
    ui.label(label);
    let entries: Vec<_> = list.into_iter().map(|s| (s, standard_text(s))).collect();
    let changed = combo(ui, ("hole-standard", id), &mut s, &entries);
    ui.end_row();
    changed.then_some(s)
}

/// „Modelliert“; `true`, wenn sich der Haken geändert hat.
pub(crate) fn modeled_row(ui: &mut egui::Ui, on: &mut bool) -> bool {
    ui.label("");
    let row = ui.checkbox(on, tr!("hole-modeled"));
    let changed = row.on_hover_text(tr!("hole-modeled-tip")).changed();
    ui.end_row();
    changed
}

/// Das mit „Größe speichern“ gemerkte Gewinde.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptThread {
    pub standard: ThreadStandard,
    pub designation: String,
    pub class: String,
}

#[derive(Debug, Default)]
struct Shared {
    size: Option<KeptThread>,
    modeled: bool,
    file: Option<PathBuf>,
}

/// Was die Gewindefenster aller Tabs teilen, einer je Arbeitsbereich, also bis zum Programmende
/// ([`AppState::thread_memory`]): die mit „Größe speichern“ gemerkte Größe und der Ort von
/// threads.json. Ohne Ort gibt es keine Datei; ihn setzt nur das Programm selbst, damit Tests den
/// Einstellungsordner nie anfassen.
#[derive(Clone, Debug, Default)]
pub struct ThreadMemory(Arc<Mutex<Shared>>);

impl ThreadMemory {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn size(&self) -> Option<KeptThread> {
        self.lock().size.clone()
    }

    pub(crate) fn set_size(&self, size: Option<KeptThread>) {
        self.lock().size = size;
    }

    /// War „Modelliert“ beim letzten neuen Gewinde an? (Messung A4: gilt bis zum Programmende.)
    pub fn modeled(&self) -> bool {
        self.lock().modeled
    }

    pub(crate) fn set_modeled(&self, on: bool) {
        self.lock().modeled = on;
    }

    pub fn file(&self) -> Option<PathBuf> {
        self.lock().file.clone()
    }

    pub fn set_file(&self, file: Option<PathBuf>) {
        self.lock().file = file;
    }
}

/// Wunsch des Fensters „Gewinde“ an die App ([`AppState::thread_folder`]).
#[derive(Clone, Debug, PartialEq)]
pub enum ThreadFolder {
    /// Diesen Ordner im Dateimanager öffnen.
    Open(PathBuf),
    /// Das ging nicht; das Fenster meldet es.
    Failed,
}

impl AppState {
    /// Liest die eigenen Gewinde neu; das geschieht beim Öffnen von „Gewinde“ und „Bohrung“.
    pub fn reload_threads(&mut self) {
        self.thread_folder = None;
        if let Some(path) = self.thread_memory.file() {
            let loaded = load_custom_threads(&path);
            self.thread_library = Arc::new(loaded.library);
            self.thread_problems = loaded.problems;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Außen gelten die üblichen Klassen des Bolzens, und bei Gleichstand gewinnt die größere Größe.
    #[test]
    fn the_side_decides_class_and_tie() {
        let lib = ThreadLibrary::default();
        let class = |s, d, internal| default_class(&lib, s, d, internal);
        for (s, d, outer, inner) in [
            (ThreadStandard::IsoMetric, "M10x1.5", "6g", "6H"),
            (ThreadStandard::Unified, "3/8-16 UNC", "2A", "2B"),
        ] {
            assert_eq!(class(s, d, false).as_deref(), Some(outer));
            assert_eq!(class(s, d, true).as_deref(), Some(inner));
        }
        let size = |internal| {
            propose(&lib, ThreadStandard::IsoMetric, 19.0, internal)
                .unwrap()
                .0
        };
        assert_eq!((size(false).as_str(), size(true).as_str()), ("M20", "M18"));
    }

    /// Ein abgedocktes Fenster zählt seine Bilder selbst und beginnt nach dem Schließen wieder bei
    /// null: Die Liste gilt trotzdem als neu geöffnet, auch wenn die gemerkte Zahl größer ist.
    #[test]
    fn a_list_in_a_reopened_window_counts_as_opened() {
        use egui::{Context, Id, RawInput, ViewportBuilder, ViewportClass, ViewportId};
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        // Zeichnet ein Kindfenster wie in der App als eigenes Fenster mit eigener Bildzählung.
        Context::set_immediate_viewport_renderer(|ctx, viewport| {
            let mut show = viewport.viewport_ui_cb;
            let mut raw = RawInput {
                viewport_id: viewport.ids.this,
                ..Default::default()
            };
            raw.viewports.entry(viewport.ids.this).or_default().parent = Some(viewport.ids.parent);
            ctx.run_ui(raw, |ui| show(ui))
                .drop_without_applying_deltas();
        });
        // Ein Bild des Hauptfensters; mit `window` auch eines im Kindfenster, mit `list` ist dort
        // die Liste offen.
        let frame = |window: bool, list: bool| {
            let mut opened = None;
            let out = ctx.run_ui(RawInput::default(), |ui| {
                if !window {
                    return;
                }
                let id = ViewportId::from_hash_of("Kind");
                let ctx = ui.ctx().clone();
                ctx.show_viewport_immediate(id, ViewportBuilder::default(), |ui, class| {
                    assert!(class != ViewportClass::EmbeddedWindow);
                    if list {
                        let area = egui::UiBuilder::new().scope_id(Id::unique("Liste"));
                        ui.scope_builder(area, |ui| opened = Some(just_opened(ui)));
                    }
                });
            });
            out.drop_without_applying_deltas();
            opened
        };
        for _ in 0..50 {
            frame(true, false);
        }
        assert_eq!(frame(true, true), Some(true));
        assert_eq!(frame(true, true), Some(false));
        frame(true, false);
        assert_eq!(frame(true, true), Some(true), "im selben Fenster");
        // Zu und wieder auf.
        frame(false, false);
        frame(false, false);
        for _ in 0..5 {
            frame(true, false);
        }
        assert_eq!(frame(true, true), Some(true), "im neuen Fenster");
        assert_eq!(frame(true, true), Some(false));
    }
}
