//! Fenster „Einstellungen“ (Spec §5): Abschnitte untereinander mit Überschrift, damit später
//! weitere dazukommen. Oben „Darstellung“ mit dem Regler „Durchsichtigkeit der Panels“ (wirkt
//! sofort, wird gespeichert wie das Projektverzeichnis) und der Auswahl „Sprache“ (wirkt im
//! nächsten Bild, gespeichert sofort), darunter „Updates“ (laufende Version, Update-Kanal,
//! Suchen beim Start, letzte Prüfung; gespeichert sofort; Knopf „Jetzt nach Updates
//! suchen“ mit Ergebnis und bei einem Fund „Meldung anzeigen“, die Suche selbst macht die App;
//! eine übersprungene Version mit „Doch wieder anzeigen“), dann „Projekte“ mit dem
//! Projektverzeichnis und zuletzt „Tastenkürzel“ ([`crate::keymap::settings_ui`]; zuletzt, weil
//! die lange Tabelle sonst „Projekte“ nach unten schöbe). Gewählt wird über die
//! Dateiauswahl im Ordner-Modus; der Wechsel wirkt wie [`Workspace::choose_root`] und
//! [`Workspace::persist_config`] (nur `root` wird geschrieben, Favoriten bleiben). Nichts wird
//! verschoben, kopiert oder gelöscht. Die Plug-ins verwaltet das Fenster „Zusatzmodule“
//! ([`crate::addins_window`]); hier steht im Abschnitt „Plug-ins“ nur der Schalter
//! „Entwicklermodus“ (Plug-ins Etappe 7, Task 12; Vorgabe aus, gespeichert sofort).

use crate::dialog::{Dialog, DialogSize, close_label};
use crate::file_chooser::{self, ChooserAction, FileChooser, display_path};
use crate::keymap::settings_ui::{self, CaptureState};
use crate::places::{self, Places};
use crate::theme;
use crate::workspace::{Workspace, root_locked};
use crate::{local_time, running_version};
use planora_i18n::{Lang, tr};
use planora_project::config::{Config, MAX_PANEL_TRANSPARENCY, clamp_panel_transparency};
use planora_project::library::{DOCUMENT_FILE, DOCUMENT_SUFFIX, PROJECT_FILE};
use planora_update::{Channel, Version};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// Titel des Fensters.
pub fn title() -> String {
    tr!("settings-title")
}
pub fn section_appearance() -> String {
    tr!("settings-section-appearance")
}
pub fn transparency_label() -> String {
    tr!("settings-transparency-label")
}
/// Warnung, wenn die Durchsichtigkeit gilt, aber nicht gespeichert werden konnte.
pub fn transparency_not_saved() -> String {
    tr!("settings-transparency-not-saved")
}
/// Beschriftung der Auswahl „Sprache“ im Abschnitt „Darstellung“.
pub fn section_language() -> String {
    tr!("settings-language")
}
/// Warnung, wenn die Sprache gilt, aber nicht gespeichert werden konnte.
pub fn language_not_saved() -> String {
    tr!("settings-language-not-saved")
}
/// Beschriftung der Auswahl „Maßeinheit“ im Abschnitt „Darstellung“.
pub fn section_unit() -> String {
    tr!("settings-unit-label")
}
/// Eintrag „Millimeter (mm)“ der Auswahl „Maßeinheit“.
pub fn unit_mm() -> String {
    tr!("settings-unit-mm")
}
/// Eintrag „Zentimeter (cm)“ der Auswahl „Maßeinheit“.
pub fn unit_cm() -> String {
    tr!("settings-unit-cm")
}
/// Eintrag „Meter (m)“ der Auswahl „Maßeinheit“.
pub fn unit_m() -> String {
    tr!("settings-unit-m")
}
/// Name einer Maßeinheit in der Auswahl (einzige Zuordnung für Einstellungen und Zeichnungsblatt).
pub fn unit_name(u: planora_i18n::DisplayUnit) -> String {
    match u {
        planora_i18n::DisplayUnit::Millimeter => unit_mm(),
        planora_i18n::DisplayUnit::Zentimeter => unit_cm(),
        planora_i18n::DisplayUnit::Meter => unit_m(),
        planora_i18n::DisplayUnit::Zoll => unit_inch(),
    }
}
/// Eintrag „Zoll (in)“ der Auswahl „Maßeinheit“.
pub fn unit_inch() -> String {
    tr!("settings-unit-inch")
}
/// Warnung, wenn die Maßeinheit gilt, aber nicht gespeichert werden konnte.
pub fn unit_not_saved() -> String {
    tr!("settings-unit-not-saved")
}
/// Breite der Schieberspur des Reglers.
pub const SLIDER_WIDTH: f32 = 200.0;
pub fn section_updates() -> String {
    tr!("settings-section-updates")
}
pub fn channel_label() -> String {
    tr!("settings-channel-label")
}
/// Kanäle in der Auswahl „Update-Kanal“ (heute nur Dev; später kommen Beta und Stabil dazu).
pub const AVAILABLE_CHANNELS: &[Channel] = &[Channel::Dev];
pub fn check_on_start_label() -> String {
    tr!("settings-check-on-start")
}
/// Hinweis zum Datenschutz unter dem Schalter.
pub fn privacy_note() -> String {
    tr!("settings-privacy-note")
}
pub fn check_now() -> String {
    tr!("settings-check-now")
}
/// Neben dem Knopf [`check_now`], solange die Suche läuft (der Knopf ist dann aus).
pub fn check_running() -> String {
    tr!("settings-check-running")
}
/// Ergebnis der Suche über den Knopf: keine neuere Version.
pub fn up_to_date() -> String {
    tr!("settings-up-to-date")
}
/// Ergebnis der Suche über den Knopf: Abruf oder Antwort gescheitert.
pub fn check_failed() -> String {
    tr!("settings-check-failed")
}
/// Ergebnis der Suche über den Knopf auf einem System ohne Aktualisierung über das Programm
/// (alles außer Windows).
pub fn not_on_this_system() -> String {
    tr!("settings-not-on-this-system")
}
/// Knopf neben „Neue Version gefunden“: öffnet die Meldung mit Jetzt, Später, Überspringen.
pub fn show_notice() -> String {
    tr!("settings-show-notice")
}
/// Knopf neben der übersprungenen Version: hebt das Überspringen auf und sucht gleich nach.
pub fn unskip() -> String {
    tr!("settings-unskip")
}
/// Statt eines Zeitpunkts, wenn noch nie geprüft wurde.
pub fn never_checked() -> String {
    tr!("settings-never-checked")
}
/// Warnung, wenn eine Update-Einstellung gilt, aber nicht gespeichert werden konnte.
pub fn updates_not_saved() -> String {
    tr!("settings-updates-not-saved")
}
/// Schalter im Abschnitt „Updates“ unter [`check_on_start_label`].
pub fn verbose_label() -> String {
    tr!("settings-verbose-label")
}
/// Hinweis unter dem Schalter [`verbose_label`] (schwache Zeile wie der Datenschutzhinweis darüber).
pub fn verbose_note() -> String {
    tr!("settings-verbose-note")
}
/// Warnung, wenn der Schalter gilt, aber nicht gespeichert werden konnte.
pub fn verbose_not_saved() -> String {
    tr!("settings-verbose-not-saved")
}
/// Überschrift des Abschnitts „Plug-ins“.
pub fn section_plugins() -> String {
    tr!("settings-section-plugins")
}
/// Schalter „Entwicklermodus“ (Plug-ins aus einem Ordner laden, wie „Skripts und Add-Ins“ in
/// Fusion).
pub fn developer_mode_label() -> String {
    tr!("settings-plugin-dev")
}
pub fn section_projects() -> String {
    tr!("settings-section-projects")
}
pub fn directory_label() -> String {
    tr!("settings-directory-label")
}
pub fn change_directory() -> String {
    tr!("settings-change-directory")
}
pub fn choose_heading() -> String {
    tr!("settings-choose-heading")
}
pub fn keep_hint() -> String {
    tr!("settings-keep-hint")
}
/// Anfang der Meldung, wenn sich das gewählte Verzeichnis nicht lesen lässt (danach der Grund).
pub fn unreadable() -> String {
    tr!("settings-unreadable")
}
/// Meldung, wenn das gewählte Verzeichnis selbst ein Projekt oder Dokument ist.
pub fn nested() -> String {
    tr!("settings-nested")
}
/// Warnung, wenn der Wechsel gilt, die Einstellung aber nicht gespeichert werden konnte.
pub fn author_label() -> String {
    tr!("settings-author-label")
}
pub fn author_note() -> String {
    tr!("settings-author-note")
}
pub fn author_not_saved() -> String {
    tr!("settings-author-not-saved")
}
pub fn not_saved() -> String {
    tr!("settings-not-saved")
}

/// Ab dieser Breite des Programmfensters stehen „Darstellung“ und „Updates“ nebeneinander (so
/// bleibt bei 1920 × 1080 Platz für die Tabelle der Tastenkürzel).
pub const TWO_COLUMNS_FROM: f32 = 1600.0;
/// Breite der Spalte „Darstellung“ neben „Updates“.
const APPEARANCE_COLUMN_W: f32 = 280.0;

/// Breite des Feldes „Name für Zeichnungen“.
const AUTHOR_FIELD_W: f32 = 240.0;
/// Kennung des Fensters (unabhängig vom Titel).
const WINDOW_ID: &str = "planora_settings_window";

/// „Laufende Version: 0.2.0-dev.1 (Dev)“ für die laufende Version.
pub fn running_version_line() -> String {
    running_version_line_for(&running_version())
}

/// „Laufende Version: <Version> (<Kanal>)“.
pub fn running_version_line_for(v: &Version) -> String {
    tr!(
        "settings-running-version",
        version = v.to_string(),
        channel = v.channel().label()
    )
}

/// „Letzte Prüfung: 25.10.2026, 18:42“ (Ortszeit) oder „Letzte Prüfung: noch nie“.
pub fn last_check_line(unix_seconds: Option<u64>) -> String {
    let when = unix_seconds.map_or_else(never_checked, |t| {
        local_time::unix_time_text(i64::try_from(t).unwrap_or(i64::MAX))
    });
    tr!("settings-last-check", when = when)
}

/// „Neue Version gefunden: 0.2.0-dev.2“ (Ergebnis der Suche über den Knopf).
pub fn update_found_line(v: &Version) -> String {
    tr!("settings-update-found", version = v.to_string())
}

/// „Übersprungen: Version 0.2.0-dev.2“ (Einstellungen → Updates).
pub fn skipped_line(v: &Version) -> String {
    tr!("settings-skipped", version = v.to_string())
}

/// Zustand der Suche über den Knopf [`check_now`], neben dem Knopf angezeigt. Die App setzt ihn
/// ([`SettingsWindow::set_check_hint`]); eine Suche beim Start zeigt hier nichts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckHint {
    /// Die Suche läuft ([`check_running`]).
    Running,
    /// [`up_to_date`].
    UpToDate,
    /// Neue Version gefunden ([`update_found_line`]).
    Found(Version),
    /// [`check_failed`] (Warnfarbe).
    Failed,
    /// [`not_on_this_system`].
    Unsupported,
}

impl CheckHint {
    pub fn text(&self) -> String {
        match self {
            CheckHint::Running => check_running(),
            CheckHint::UpToDate => up_to_date(),
            CheckHint::Found(v) => update_found_line(v),
            CheckHint::Failed => check_failed(),
            CheckHint::Unsupported => not_on_this_system(),
        }
    }
}

/// Grund einer Meldung im Fenster. Gespeichert wird der Grund, nicht der Text: gezeichnet wird in
/// der Sprache des Bildes ([`Note::text`]), auch wenn sie bei offenem Fenster wechselt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    TransparencyNotSaved,
    UpdatesNotSaved,
    VerboseNotSaved,
    LanguageNotSaved,
    UnitNotSaved,
    /// Das Standardmaterial neuer Dokumente (10b) ließ sich nicht speichern.
    DefaultMaterialNotSaved,
    KeysNotSaved,
    AuthorNotSaved,
    /// Das neue Projektverzeichnis gilt nur bis zum Programmende.
    NotSaved,
    /// Gespeicherte Dokumente sind offen.
    RootLocked,
    /// Das Ziel ist selbst ein Projekt oder Dokument.
    Nested,
    /// Das Ziel lässt sich nicht lesen (mit dem Grund).
    Unreadable(std::io::ErrorKind),
    /// Fertiger Text aus dem Betriebssystem oder einer Bibliothek (nicht übersetzt).
    Raw(String),
}

impl Note {
    /// Der Text in der aktuellen Sprache.
    pub fn text(&self) -> String {
        match self {
            Note::TransparencyNotSaved => transparency_not_saved(),
            Note::UpdatesNotSaved => updates_not_saved(),
            Note::VerboseNotSaved => verbose_not_saved(),
            Note::LanguageNotSaved => language_not_saved(),
            Note::UnitNotSaved => unit_not_saved(),
            Note::DefaultMaterialNotSaved => tr!("settings-default-material-not-saved"),
            Note::KeysNotSaved => settings_ui::keys_not_saved(),
            Note::AuthorNotSaved => author_not_saved(),
            Note::NotSaved => not_saved(),
            Note::RootLocked => root_locked(),
            Note::Nested => nested(),
            Note::Unreadable(kind) => {
                format!("{} {}", unreadable(), file_chooser::io_message(*kind))
            }
            Note::Raw(text) => text.clone(),
        }
    }
}

/// Meldung nach einem Wechsel: Warnung (Warnfarbe) oder Fehler (Fehlerfarbe).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RootMessage {
    Warning(Note),
    Error(Note),
}

impl RootMessage {
    /// Der Text in der aktuellen Sprache.
    pub fn text(&self) -> String {
        match self {
            RootMessage::Warning(n) | RootMessage::Error(n) => n.text(),
        }
    }

    pub fn color(&self, dark: bool) -> egui::Color32 {
        match self {
            RootMessage::Warning(_) => theme::palette(dark).warning,
            RootMessage::Error(_) => theme::palette(dark).error,
        }
    }
}

/// Angezeigter Pfad: gewählte Bibliothek (ohne Windows-Präfix für lange Pfade), sonst
/// `config.root`, sonst [`Config::default_root`].
pub fn current_directory(ws: &Workspace) -> PathBuf {
    match (&ws.library, &ws.config.root) {
        (Some(lib), _) => PathBuf::from(display_path(lib.root().path())),
        (None, Some(root)) => root.clone(),
        (None, None) => Config::default_root(),
    }
}

/// Ist `dir` der Ordner der geöffneten Bibliothek (auch anders geschrieben)?
fn is_open_library(ws: &Workspace, dir: &Path) -> bool {
    let Some(lib) = &ws.library else {
        return false;
    };
    let root = lib.root().path();
    places::same_dir(dir, &current_directory(ws))
        || std::fs::canonicalize(dir).is_ok_and(|c| places::same_dir(&c, root))
}

/// Prüft ein vorhandenes Ziel vor dem Wechsel: lesbar und nicht selbst ein Projekt- oder
/// Dokumentordner. Ein fehlendes Ziel legt `choose_root` an.
fn check_target(dir: &Path) -> Result<(), RootMessage> {
    if !dir.exists() {
        return Ok(());
    }
    if let Err(e) = std::fs::read_dir(dir) {
        return Err(RootMessage::Error(Note::Unreadable(e.kind())));
    }
    let document_name = dir.file_name().is_some_and(|n| {
        n.to_string_lossy()
            .to_lowercase()
            .ends_with(DOCUMENT_SUFFIX)
    });
    if document_name || dir.join(PROJECT_FILE).exists() || dir.join(DOCUMENT_FILE).exists() {
        return Err(RootMessage::Error(Note::Nested));
    }
    Ok(())
}

/// Wechselt das Projektverzeichnis wie `Workspace::choose_root` + `persist_config`.
/// Gleicher Ordner (nach `places::same_dir`) → Ok ohne Schreiben. Offene gespeicherte Dokumente
/// → Warning mit dem Wortlaut aus `choose_root`; ein nicht lesbares Ziel, ein Projekt- oder
/// Dokumentordner und `Library::open`-Fehler → Error (altes Verzeichnis und Datei bleiben).
/// Lässt sich die Einstellung nicht speichern, gilt der Wechsel bis Programmende (Warning
/// [`not_saved`]).
pub fn change_root(ws: &mut Workspace, dir: &Path) -> Result<(), RootMessage> {
    if is_open_library(ws, dir) {
        return Ok(());
    }
    if ws.has_saved_documents() {
        return Err(RootMessage::Warning(Note::RootLocked));
    }
    check_target(dir)?;
    ws.choose_root(dir)
        .map_err(|e| RootMessage::Error(Note::Raw(e)))?;
    if !ws.try_persist_config() {
        return Err(RootMessage::Warning(Note::NotSaved));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsEvent {
    None,
    Closed { return_to_projects: bool },
}

#[derive(Default)]
pub struct SettingsWindow {
    open: bool,
    /// Beim Schließen wieder das Fenster „Projekte“ öffnen.
    return_to_projects: bool,
    /// Dateiauswahl des Projektverzeichnisses, solange gewählt wird.
    chooser: Option<FileChooser>,
    message: Option<RootMessage>,
    /// Hinweis unter dem Regler (nur [`transparency_not_saved`]).
    appearance_message: Option<RootMessage>,
    /// Hinweis im Abschnitt „Updates“ (nur [`updates_not_saved`]).
    updates_message: Option<RootMessage>,
    /// Zustand der Suche über den Knopf [`check_now`].
    check_hint: Option<CheckHint>,
    /// Das Ergebnis in `check_hint` war schon einmal im offenen Fenster zu sehen (erst dann
    /// leert es ein erneutes Öffnen).
    check_hint_shown: bool,
    /// Der Knopf [`check_now`] wurde gedrückt; die App holt das ab
    /// ([`SettingsWindow::take_check_request`]).
    check_requested: bool,
    /// Der Knopf [`show_notice`] wurde gedrückt; die App holt das ab
    /// ([`SettingsWindow::take_notice_request`]) und öffnet die Meldung.
    notice_requested: bool,
    /// Der Regler wurde bewegt, der Wert ist aber noch nicht gespeichert (gespeichert wird beim
    /// Loslassen, nicht in jedem Bild des Ziehens).
    transparency_unsaved: bool,
    /// Eingabe im Feld „Name für Zeichnungen“, solange sie noch nicht gespeichert ist (gespeichert
    /// wird, wenn das Feld den Fokus verliert oder das Fenster schließt).
    author_draft: Option<String>,
    /// Hinweis unter dem Feld „Name für Zeichnungen“ (nur [`author_not_saved`]).
    author_message: Option<RootMessage>,
    /// Der Schalter „Entwicklermodus“ ließ sich nicht speichern.
    dev_not_saved: bool,
    /// Abschnitt „Tastenkürzel“: Suche, Erfassen, Doppelbelegung, Hinweise.
    keys: CaptureState,
    /// Rechteck des Fensters im letzten Bild (Layouttests).
    pub last_rect: Option<egui::Rect>,
}

impl SettingsWindow {
    /// Öffnet das Fenster; leert Meldung und Auswahl.
    pub fn open(&mut self, return_to_projects: bool) {
        self.open = true;
        self.return_to_projects = return_to_projects;
        self.chooser = None;
        self.message = None;
        self.appearance_message = None;
        self.updates_message = None;
        self.author_draft = None;
        self.author_message = None;
        // Eine noch laufende Suche bleibt sichtbar, ebenso ein Ergebnis, das noch nie zu sehen war
        // (das Fenster ging zu, während die Suche lief); ein schon gezeigtes Ergebnis nicht.
        if self.check_hint_shown && self.check_hint != Some(CheckHint::Running) {
            self.check_hint = None;
        }
        self.keys = CaptureState::default();
    }

    /// Schließt das Fenster; ein laufendes Erfassen einer Taste endet (die Sperre der Kürzel
    /// fällt im nächsten Bild, siehe [`settings_ui::is_capturing`]).
    pub fn close(&mut self) {
        self.open = false;
        self.chooser = None;
        self.keys.stop();
    }

    /// Zustand des Abschnitts „Tastenkürzel“ (Suchtext, Erfassen; für Tests).
    #[doc(hidden)]
    pub fn keys_mut(&mut self) -> &mut CaptureState {
        &mut self.keys
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Speichert eine noch offene Eingabe im Feld „Name für Zeichnungen“
    /// ([`Workspace::set_drawing_author`]); misslingt das, gilt sie für die Sitzung und der Hinweis
    /// [`author_not_saved`] erscheint.
    fn save_author(&mut self, ws: &mut Workspace) {
        if let Some(name) = self.author_draft.take() {
            let written = ws.set_drawing_author(&name);
            self.author_message = (!written).then_some(RootMessage::Warning(Note::AuthorNotSaved));
        }
    }

    /// Öffnet die Auswahl im Ordner-Modus im aktuellen Verzeichnis, fehlt es, in dessen
    /// Elternordner, sonst in [`file_chooser::default_dir`].
    pub fn start_choosing(&mut self, ws: &Workspace) {
        let current = current_directory(ws);
        let dir = if current.is_dir() {
            current
        } else {
            match current.parent().filter(|p| p.is_dir()) {
                Some(parent) => parent.to_path_buf(),
                None => file_chooser::default_dir(),
            }
        };
        self.chooser = Some(FileChooser::folder(dir));
    }

    pub fn chooser_mut(&mut self) -> Option<&mut FileChooser> {
        self.chooser.as_mut()
    }

    pub fn message(&self) -> Option<&RootMessage> {
        self.message.as_ref()
    }

    /// Hinweis des Abschnitts „Darstellung“ (Speichern fehlgeschlagen).
    pub fn appearance_message(&self) -> Option<&RootMessage> {
        self.appearance_message.as_ref()
    }

    /// Hinweis des Abschnitts „Updates“ (Speichern fehlgeschlagen).
    pub fn updates_message(&self) -> Option<&RootMessage> {
        self.updates_message.as_ref()
    }

    /// Zustand der Suche über den Knopf [`check_now`].
    pub fn check_hint(&self) -> Option<&CheckHint> {
        self.check_hint.as_ref()
    }

    /// Setzt den Zustand der Suche (die App, wenn sie startet und wenn das Ergebnis da ist).
    pub fn set_check_hint(&mut self, hint: Option<CheckHint>) {
        self.check_hint = hint;
        self.check_hint_shown = false;
    }

    /// Wurde der Knopf [`check_now`] seit dem letzten Abholen gedrückt? Setzt zurück.
    pub fn take_check_request(&mut self) -> bool {
        std::mem::take(&mut self.check_requested)
    }

    /// Wurde der Knopf [`show_notice`] seit dem letzten Abholen gedrückt? Setzt zurück.
    pub fn take_notice_request(&mut self) -> bool {
        std::mem::take(&mut self.notice_requested)
    }

    /// Hinweis nach dem Speichern einer Update-Einstellung: [`updates_not_saved`], wenn es
    /// misslang (der Wert gilt dann für die Sitzung), sonst keiner.
    fn note_updates_saved(&mut self, written: bool) {
        self.updates_message = (!written).then_some(RootMessage::Warning(Note::UpdatesNotSaved));
    }

    /// Was der Regler beim Ziehen tut: der Wert gilt sofort, ist aber noch nicht gespeichert. Er
    /// wird im Arbeitsbereich vorgemerkt (`panel_transparency_pending`), damit er auch dann in
    /// die Datei kommt, wenn das Fenster von außen ([`SettingsWindow::close`]) zugeht: beim
    /// nächsten gelungenen Schreiben der Konfiguration.
    pub fn preview_transparency(&mut self, ws: &mut Workspace, percent: u8) {
        ws.config.panel_transparency = clamp_panel_transparency(percent);
        ws.panel_transparency_pending = true;
        self.transparency_unsaved = true;
    }

    /// Speichert die Durchsichtigkeit (sie gilt schon); misslingt das, bleibt sie für die
    /// Sitzung und der Hinweis [`transparency_not_saved`] erscheint.
    fn save_transparency(&mut self, ws: &mut Workspace) {
        self.transparency_unsaved = false;
        self.appearance_message = (!ws.set_panel_transparency(ws.panel_transparency()))
            .then_some(RootMessage::Warning(Note::TransparencyNotSaved));
    }

    /// Wie in der App: [`SettingsWindow::show`] mit den Schnellzugriffen des Arbeitsbereichs;
    /// geänderte Favoriten werden danach gespeichert. Das Ereignis (auch der Rückweg zu
    /// „Projekte“) geht an den Aufrufer.
    pub fn show_in(&mut self, ctx: &egui::Context, ws: &mut Workspace) -> SettingsEvent {
        let mut places = ws.places();
        let event = self.show(ctx, ws, &mut places);
        ws.save_places(places);
        event
    }

    /// Zeichnet das Fenster (Id `"planora_settings_window"`, `center_on_open`, ✕, Fußzeile
    /// „Schließen“ bzw. beim Wählen die Fußzeile der Auswahl).
    ///
    /// Geänderte Favoriten der Auswahl stehen danach in `places` (der Aufrufer speichert sie mit
    /// [`Workspace::save_places`]).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        ws: &mut Workspace,
        places: &mut Places,
    ) -> SettingsEvent {
        if !self.open {
            self.last_rect = None;
            settings_ui::set_capturing(ctx, false);
            return SettingsEvent::None;
        }
        let (mut open, mut close, mut start, mut esc) = (true, false, false, false);
        // Bei offener Rückfrage (etwa „Dokument gesperrt“, deren Pfad zum aktuellen Verzeichnis
        // gehört) ist der Inhalt gesperrt: kein Wechsel, keine Auswahl, bis sie beantwortet ist.
        // „Schließen“ und ✕ bleiben.
        let locked = ws.prompt.is_some();
        // Erfasst der Abschnitt „Tastenkürzel“ gerade eine Taste, gehört sie ihm: vor allen
        // Knöpfen und Feldern des Fensters.
        settings_ui::capture_input(ctx, ws, &mut self.keys, locked);
        let keys = &mut self.keys;
        let path = display_path(&current_directory(ws));
        let message = self.message.clone();
        let appearance_message = self.appearance_message.clone();
        let updates_message = self.updates_message.clone();
        let mut verbose = ws.verbose_log();
        let author_message = self.author_message.clone();
        let mut developer_mode = ws.config.plugin_dev.enabled;
        let dev_not_saved = self.dev_not_saved;
        let mut author = self
            .author_draft
            .clone()
            .unwrap_or_else(|| ws.drawing_author().to_string());
        let (mut author_changed, mut author_left) = (false, false);
        let check_hint = self.check_hint.clone();
        self.check_hint_shown = true;
        let mut check_now = false;
        let mut show_notice = false;
        let skipped = ws.skipped_version();
        let mut unskip = false;
        let channel = ws.update_channel();
        let (mut chosen_channel, mut check_on_start) = (channel, ws.update_check_enabled());
        let last_check = last_check_line(ws.last_update_check());
        let mut transparency = ws.panel_transparency();
        let (mut slid, mut released) = (false, false);
        // Vorgewählt ist die Sprache, in der das Fenster gerade spricht.
        let language = planora_i18n::current();
        let mut chosen_language: Option<Lang> = None;
        let unit = planora_i18n::current_unit();
        let mut chosen_unit: Option<planora_i18n::DisplayUnit> = None;
        let current_material = ws.config.materials.default_material();
        let all_materials: Vec<planora_material::Material> = planora_material::library()
            .iter()
            .cloned()
            .chain(ws.config.materials.custom_materials())
            .collect();
        // Die Wahl dieses Bilds: `Some(None)` heißt „Kein Material“.
        let mut chosen_material: Option<Option<String>> = None;
        let choosing = self.chooser.is_some();
        // Die Auswahl zeichnet oben (rollt) und in der Fußzeile (wählen, abbrechen).
        let chooser = RefCell::new(self.chooser.as_mut());
        let (mut body_action, mut footer_action) = (ChooserAction::None, ChooserAction::None);
        let response = Dialog::new(title(), DialogSize::File)
            .dock_key("settings")
            .id(egui::Id::unique(WINDOW_ID))
            .center_on_open()
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    // Esc bricht die offene Auswahl ab, sonst wirkt es wie das Schließkreuz. Bei
                    // offener Rückfrage gehört es ihr.
                    esc |= !locked && crate::window_escape::pressed(ui);
                    ui.add_enabled_ui(!locked, |ui| {
                        let dark = ui.visuals().dark_mode;
                        let mut appearance = |ui: &mut egui::Ui| {
                            show_appearance(
                                ui,
                                &mut transparency,
                                (&mut slid, &mut released),
                                (&language, &mut chosen_language),
                                (unit, &mut chosen_unit),
                                DefaultMaterialChoice {
                                    current: current_material.as_ref(),
                                    all: &all_materials,
                                    chosen: &mut chosen_material,
                                },
                                appearance_message.as_ref(),
                            );
                        };
                        let mut updates = |ui: &mut egui::Ui| {
                            show_updates(
                                ui,
                                &mut chosen_channel,
                                &mut check_on_start,
                                &last_check,
                                UpdateButtons {
                                    hint: check_hint.as_ref(),
                                    check_now: &mut check_now,
                                    show_notice: &mut show_notice,
                                    skipped,
                                    unskip: &mut unskip,
                                    verbose: &mut verbose,
                                },
                                updates_message.as_ref(),
                            )
                        };
                        let two_columns = ctx.content_rect().width() >= TWO_COLUMNS_FROM;
                        if two_columns {
                            // Nebeneinander; die Reihe ist so hoch wie die höhere Spalte.
                            // „Plug-ins“ unter „Darstellung“: die Spalte „Updates“ ist höher,
                            // so wird das Fenster nicht höher.
                            let mut left = |ui: &mut egui::Ui| {
                                appearance(ui);
                                ui.add_space(theme::SPACE_4);
                                show_plugins(ui, &mut developer_mode, dev_not_saved);
                            };
                            ui.horizontal_top(|ui| {
                                column(ui, APPEARANCE_COLUMN_W, &mut left);
                                ui.add_space(theme::SPACE_6);
                                let rest = ui.available_width();
                                column(ui, rest, &mut updates);
                            });
                        } else {
                            appearance(ui);
                            ui.add_space(theme::SPACE_4);
                            updates(ui);
                        }
                        ui.add_space(theme::SPACE_4);
                        theme::section_header(ui, &section_projects(), theme::SUB_HEADER_H);
                        ui.add_space(theme::SPACE_2);
                        ui.strong(directory_label());
                        ui.add(egui::Label::new(path.as_str()).wrap());
                        // Knopf und „Name für Zeichnungen“ in einer Zeile, damit das Fenster bei
                        // untereinander stehenden Spalten nicht höher wird; der Hinweis zum Namen
                        // steht im Tooltip.
                        ui.horizontal(|ui| {
                            if !choosing && ui.button(change_directory()).clicked() {
                                start = true;
                            }
                            ui.add_space(theme::SPACE_6);
                            ui.strong(author_label());
                            let r = theme::text_field(
                                ui,
                                egui::TextEdit::singleline(&mut author)
                                    .id_salt("planora_settings_author")
                                    .char_limit(planora_drawing::sheet_info::MAX_FIELD_CHARS)
                                    .desired_width(AUTHOR_FIELD_W),
                            )
                            .on_hover_text(author_note());
                            author_changed = r.changed();
                            author_left = r.lost_focus();
                        });
                        ui.label(keep_hint());
                        if let Some(m) = &message {
                            ui.colored_label(m.color(dark), m.text());
                        }
                        if let Some(c) = chooser.borrow_mut().as_mut() {
                            ui.add_space(theme::SPACE_2);
                            ui.strong(choose_heading());
                            body_action = c.show_body(ui, places);
                        }
                        if let Some(m) = &author_message {
                            ui.colored_label(m.color(dark), m.text());
                        }
                        ui.add_space(theme::SPACE_4);
                        settings_ui::show(ui, ws, keys);
                        // Untereinander steht „Plug-ins“ zuletzt (die Tabelle bleibt, wo sie war;
                        // ihre Höhe rechnet mit, siehe `ONE_COLUMN_EXTRA_H`).
                        if !two_columns {
                            ui.add_space(theme::SPACE_4);
                            show_plugins(ui, &mut developer_mode, dev_not_saved);
                        }
                    });
                },
                |ui| match chooser.borrow_mut().as_mut() {
                    Some(c) => {
                        footer_action = ui.add_enabled_ui(!locked, |ui| c.show_footer(ui)).inner
                    }
                    None => {
                        if ui.button(close_label()).clicked() {
                            close = true;
                        }
                    }
                },
            );
        self.last_rect = response.map(|r| r.response.rect);
        if esc {
            if choosing {
                footer_action = ChooserAction::Cancel;
            } else {
                close = true;
            }
        }
        // Wirkt sofort; gespeichert wird, sobald der Regler losgelassen ist (Tastatur sofort).
        if slid && !locked {
            self.preview_transparency(ws, transparency);
        }
        if self.transparency_unsaved && released {
            self.save_transparency(ws);
        }
        // Die Sprache wirkt ab dem nächsten Bild und wird sofort gespeichert.
        if let Some(lang) = chosen_language
            && !locked
            && lang.id() != language.id()
        {
            let written = ws.set_language(&lang);
            self.appearance_message =
                (!written).then_some(RootMessage::Warning(Note::LanguageNotSaved));
        }
        // Die Maßeinheit wirkt ab dem nächsten Bild und wird sofort gespeichert.
        if let Some(chosen) = chosen_unit
            && !locked
            && chosen != unit
        {
            let written = ws.set_length_unit(chosen);
            self.appearance_message =
                (!written).then_some(RootMessage::Warning(Note::UnitNotSaved));
        }
        // Das Standardmaterial gilt für neue Dokumente und wird sofort gespeichert.
        if let Some(id) = chosen_material
            && !locked
            && id.as_deref() != current_material.as_ref().map(|m| m.id.as_str())
        {
            let written = ws.set_default_material_setting(id.as_deref());
            self.appearance_message =
                (!written).then_some(RootMessage::Warning(Note::DefaultMaterialNotSaved));
        }
        if check_now && !locked {
            self.check_requested = true;
        }
        if show_notice && !locked {
            self.notice_requested = true;
        }
        if unskip && !locked {
            // Wieder anbieten: das Überspringen aufheben und gleich nachsehen.
            let written = ws.set_skipped_version(None);
            self.note_updates_saved(written);
            self.check_requested = true;
        }
        // Update-Einstellungen gelten und werden sofort gespeichert.
        if !locked && chosen_channel != channel {
            let written = ws.set_update_channel(chosen_channel);
            self.note_updates_saved(written);
        }
        if !locked && check_on_start != ws.update_check_enabled() {
            let written = ws.set_update_check(check_on_start);
            self.note_updates_saved(written);
        }
        if !locked && verbose != ws.verbose_log() {
            let written = ws.set_verbose_log(verbose);
            self.updates_message =
                (!written).then_some(RootMessage::Warning(Note::VerboseNotSaved));
        }
        // Ein lädt die gemerkten Ordner, aus entlädt die Entwicklungs-Plug-ins; sofort gespeichert.
        if !locked && developer_mode != ws.config.plugin_dev.enabled {
            ws.plugins.set_dev_mode(developer_mode, &mut ws.config);
            self.dev_not_saved = !crate::plugins::persist(ws);
        }
        if author_changed && !locked {
            self.author_draft = Some(author);
        }
        if author_left || !open || close {
            self.save_author(ws);
        }
        for action in [body_action, footer_action] {
            let target = match action {
                ChooserAction::Chosen(p) => Some(p),
                ChooserAction::Cancel => None,
                ChooserAction::None => continue,
            };
            // Erfolg wie Fehler schließen die Auswahl; ein Fehler bleibt als Meldung stehen.
            self.chooser = None;
            if let Some(dir) = target {
                self.message = change_root(ws, &dir).err();
            }
        }
        if start {
            self.start_choosing(ws);
        }
        if !open || close {
            // Ein noch nicht gespeicherter Reglerwert geht beim Schließen nicht verloren.
            if self.transparency_unsaved {
                self.save_transparency(ws);
            }
            let return_to_projects = self.return_to_projects;
            self.close();
            return SettingsEvent::Closed { return_to_projects };
        }
        SettingsEvent::None
    }
}

/// Abschnitt „Plug-ins“: nur der Schalter „Entwicklermodus“ (Vorgabe aus; die Plug-ins selbst
/// verwaltet das Fenster „Zusatzmodule“), darunter ein Speicherfehler.
fn show_plugins(ui: &mut egui::Ui, developer_mode: &mut bool, not_saved: bool) {
    theme::section_header(ui, &section_plugins(), theme::SUB_HEADER_H);
    ui.add_space(theme::SPACE_2);
    ui.checkbox(developer_mode, developer_mode_label())
        .on_hover_text(tr!("settings-plugin-dev-hint"));
    if not_saved {
        ui.colored_label(
            theme::palette(ui.visuals().dark_mode).warning,
            tr!("settings-plugin-dev-not-saved"),
        );
    }
}

/// Knöpfe und Anzeigen zur Suche im Abschnitt „Updates“ (gedrückt: das jeweilige Feld `true`).
struct UpdateButtons<'a> {
    /// Zustand der Suche neben [`check_now`].
    hint: Option<&'a CheckHint>,
    check_now: &'a mut bool,
    /// [`show_notice`] neben „Neue Version gefunden“.
    show_notice: &'a mut bool,
    /// Übersprungene Version (dann [`skipped_line`] mit [`unskip`]).
    skipped: Option<Version>,
    unskip: &'a mut bool,
    /// Schalter [`verbose_label`].
    verbose: &'a mut bool,
}

/// Abschnitt „Updates“: laufende Version und letzte Prüfung, Auswahl des Kanals (nur [`AVAILABLE_CHANNELS`]; ein
/// anderer gespeicherter Kanal steht nur als Anzeige da), Schalter mit Hinweis zum Datenschutz,
/// der Schalter [`verbose_label`] mit [`verbose_note`], der Knopf [`check_now`] mit dem Zustand der Suche daneben (aus, solange sie läuft; nach einem
/// Fund mit [`show_notice`]) und eine übersprungene Version mit [`unskip`].
fn show_updates(
    ui: &mut egui::Ui,
    channel: &mut Channel,
    check_on_start: &mut bool,
    last_check: &str,
    buttons: UpdateButtons<'_>,
    message: Option<&RootMessage>,
) {
    let UpdateButtons {
        hint,
        check_now,
        show_notice,
        skipped,
        unskip,
        verbose,
    } = buttons;
    let dark = ui.visuals().dark_mode;
    // Knapp gehalten (je Zeile zwei Angaben), damit das Fenster bei 1920 × 1080 nicht bis über
    // die Menüleiste wächst.
    theme::section_header(ui, &section_updates(), theme::SUB_HEADER_H);
    ui.add_space(theme::SPACE_2);
    ui.horizontal(|ui| {
        ui.label(running_version_line());
        ui.add_space(theme::SPACE_6);
        ui.label(last_check);
    });
    ui.add_space(theme::SPACE_1);
    ui.horizontal(|ui| {
        ui.strong(channel_label());
        egui::ComboBox::from_id_salt("planora_settings_update_channel")
            .selected_text(channel.label())
            .show_ui(ui, |ui| {
                for c in AVAILABLE_CHANNELS {
                    ui.selectable_value(channel, *c, c.label());
                }
            });
        ui.add_space(theme::SPACE_6);
        let r = ui.checkbox(check_on_start, check_on_start_label());
        theme::focus_ring(ui, &r);
    });
    ui.add(egui::Label::new(egui::RichText::new(privacy_note()).weak()).wrap());
    ui.add_space(theme::SPACE_1);
    let r = ui.checkbox(verbose, verbose_label());
    theme::focus_ring(ui, &r);
    ui.add(egui::Label::new(egui::RichText::new(verbose_note()).weak()).wrap());
    ui.add_space(theme::SPACE_1);
    // Das Ergebnis steht neben dem Knopf, damit der Abschnitt nicht höher wird.
    ui.horizontal(|ui| {
        let running = hint == Some(&CheckHint::Running);
        let r = ui.add_enabled(!running, egui::Button::new(self::check_now()));
        theme::focus_ring(ui, &r);
        *check_now = r.clicked();
        match hint {
            Some(h @ CheckHint::Failed) => {
                ui.colored_label(theme::palette(dark).warning, h.text());
            }
            Some(h @ CheckHint::Found(_)) => {
                ui.label(h.text());
                let r = ui.button(self::show_notice());
                theme::focus_ring(ui, &r);
                *show_notice = r.clicked();
            }
            Some(h) => {
                ui.label(h.text());
            }
            None => {}
        }
    });
    if let Some(v) = skipped {
        ui.add_space(theme::SPACE_1);
        ui.horizontal(|ui| {
            ui.label(skipped_line(&v));
            let r = ui.button(self::unskip());
            theme::focus_ring(ui, &r);
            *unskip = r.clicked();
        });
    }
    if let Some(m) = message {
        ui.colored_label(m.color(dark), m.text());
    }
}

/// Abschnitt „Darstellung“: Regler der Durchsichtigkeit (`slid`: bewegt, `released`: nicht mehr
/// gezogen), Auswahl der Sprache (alle verfügbaren nach Eigenname, `current` vorgewählt; eine
/// gewählte steht danach in `chosen`) und ein Hinweis nach einem Schreibfehler.
fn show_appearance(
    ui: &mut egui::Ui,
    transparency: &mut u8,
    (slid, released): (&mut bool, &mut bool),
    (current, chosen): (&Lang, &mut Option<Lang>),
    (unit, chosen_unit): (
        planora_i18n::DisplayUnit,
        &mut Option<planora_i18n::DisplayUnit>,
    ),
    material: DefaultMaterialChoice<'_>,
    message: Option<&RootMessage>,
) {
    let dark = ui.visuals().dark_mode;
    theme::section_header(ui, &section_appearance(), theme::SUB_HEADER_H);
    ui.add_space(theme::SPACE_2);
    ui.strong(transparency_label());
    ui.spacing_mut().slider_width = SLIDER_WIDTH;
    let r = ui.add(
        egui::Slider::new(transparency, 0..=MAX_PANEL_TRANSPARENCY)
            .integer()
            .suffix(" %"),
    );
    theme::focus_ring(ui, &r);
    *slid = r.changed();
    *released = !r.is_pointer_button_down_on() && !r.dragged();
    // Beschriftung und Auswahl in einer Zeile, damit das Fenster bei 1400 × 900 nicht höher wird.
    ui.add_space(theme::SPACE_1);
    ui.horizontal(|ui| {
        ui.strong(section_language());
        let r = egui::ComboBox::from_id_salt("planora_settings_language")
            .selected_text(current.name())
            .show_ui(ui, |ui| {
                for lang in planora_i18n::available() {
                    let r = ui.selectable_label(lang.id() == current.id(), lang.name());
                    if r.clicked() {
                        *chosen = Some(lang);
                    }
                }
            });
        theme::focus_ring(ui, &r.response);
    });
    ui.add_space(theme::SPACE_1);
    // Standardmaterial neuer Dokumente (10b): in der schmalen Spalte eine eigene Zeile (die
    // Spalte „Updates“ daneben ist höher), untereinander in der Zeile der Maßeinheit, damit das
    // Fenster nicht höher wird.
    let wide = ui.available_width() > 2.0 * APPEARANCE_COLUMN_W;
    let mut material = Some(material);
    ui.horizontal(|ui| {
        ui.strong(section_unit());
        let name = unit_name;
        let r = egui::ComboBox::from_id_salt("planora_settings_unit")
            .selected_text(name(unit))
            .show_ui(ui, |ui| {
                for u in planora_i18n::DisplayUnit::ALL {
                    let r = ui.selectable_label(u == unit, name(u));
                    if r.clicked() {
                        *chosen_unit = Some(u);
                    }
                }
            });
        theme::focus_ring(ui, &r.response);
        if wide && let Some(m) = material.take() {
            ui.add_space(theme::SPACE_6);
            default_material_choice(ui, m);
        }
    });
    if let Some(m) = material.take() {
        ui.add_space(theme::SPACE_1);
        ui.horizontal(|ui| default_material_choice(ui, m));
    }
    if let Some(m) = message {
        ui.colored_label(m.color(dark), m.text());
    }
}

/// Beschriftung und Auswahl „Standardmaterial“: oben „Kein Material“ (ab Werk, Spec §6), dann
/// Bibliothek und eigene Materialien.
fn default_material_choice(ui: &mut egui::Ui, material: DefaultMaterialChoice<'_>) {
    ui.strong(tr!("settings-default-material"));
    let current = material.current.map(|m| m.id.as_str());
    let r = egui::ComboBox::from_id_salt("planora_settings_default_material")
        .selected_text(
            material
                .current
                .map_or_else(|| tr!("material-none"), |m| m.display_name()),
        )
        .height(DEFAULT_MATERIAL_LIST_H)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_none(), tr!("material-none"))
                .clicked()
            {
                *material.chosen = Some(None);
            }
            for m in material.all {
                let r = ui.selectable_label(current == Some(m.id.as_str()), m.display_name());
                if r.clicked() {
                    *material.chosen = Some(Some(m.id.clone()));
                }
            }
        });
    theme::focus_ring(ui, &r.response);
    r.response
        .on_hover_text(tr!("settings-default-material-note"));
}

/// Höhe der aufgeklappten Liste „Standardmaterial“.
const DEFAULT_MATERIAL_LIST_H: f32 = 600.0;

/// Auswahl „Standardmaterial“ der Einstellungen: das jetzige (`None`: „Kein Material“), alle
/// wählbaren (Bibliothek und eigene) und die Wahl dieses Bildes (`Some(None)`: „Kein
/// Material“).
struct DefaultMaterialChoice<'a> {
    current: Option<&'a planora_material::Material>,
    all: &'a [planora_material::Material],
    chosen: &'a mut Option<Option<String>>,
}

/// Eine Spalte der Breite `width` (von oben nach unten).
fn column(ui: &mut egui::Ui, width: f32, add: &mut dyn FnMut(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            add(ui);
        },
    );
}
