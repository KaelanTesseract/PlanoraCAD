//! Beschriebene Dialoge der Plug-ins (Plug-ins Etappe 1, Task 6; Bausteine aus Etappe 2,
//! Task 7): Das Plug-in beschreibt den Dialog (Titel, Felder), das Programm zeichnet ihn im
//! Dialog-Rahmen der Befehle ([`crate::dialog::Dialog`], mittig im Hauptfenster, abdockbar
//! unter dem Schlüssel `plugin_dialog`, einem Platz für alle Plug-in-Dialoge) und meldet, was der Nutzer tut. Titel und Beschriftungen sind Text-Schlüssel des
//! Plug-ins und werden in jedem Bild neu übersetzt (ein Sprachwechsel bei offenem Dialog wirkt
//! sofort).
//!
//! Felder:
//! - `label` nur Text, `text` einzeiliges Feld, `toggle` ein Haken.
//! - `number`: das Formelfeld der eingebauten Dialoge ([`crate::formula_field`]) mit den
//!   Parametern des aktiven Dokuments ([`DialogEnv::scope`]). Längen stehen in der
//!   Anzeigeeinheit (mm oder Zoll), Winkel in Grad; gemeldet wird immer der Wert in mm bzw. Grad
//!   und der Formeltext genau wie getippt (leer bei einer reinen Zahl). Eine ungültige Formel
//!   zeigt ihre Meldung unter dem Feld und sperrt „OK“.
//! - `choice` Ausklappliste, `buttons` Knopfreihe; beide melden die Kennung des Eintrags.
//! - `table`: Kopf mit übersetzten Spaltennamen, Zellen wie geliefert; ein Klick wählt genau eine
//!   Zeile (gemeldet als Kennung der Zeile); ab zwölf Zeilen rollt die Tabelle, der Kopf bleibt.
//! - `group`: aufklappbarer Abschnitt mit seinen Feldern (über ihre Kennungen; Gruppen sind nicht
//!   verschachtelt), zu Beginn so, wie das Plug-in es sagt; Auf- und Zuklappen meldet nichts.
//! - `separator`: Trennlinie.
//! - `pick` („Im Modell wählen“, wie die Auswahlfelder in Fusion): Der Knopf startet den
//!   Wahlmodus der 3D-Ansicht ([`crate::state::ModelPick`]); gewählt wird eine Skizze (über eine
//!   Kurve oder einen Punkt) oder ein Profil, gemeldet als Kennung der Skizze bzw. Kennung und
//!   Index des Profils in den Profilen der Skizze (dieselbe Reihenfolge wie `planora_sketch`
//!   `profiles()` und wie `model.profiles` sie dem Plug-in liefert). Esc, Rechtsklick oder ein
//!   zweiter Klick auf den Knopf brechen ab: Der alte Wert bleibt, nichts wird gemeldet. Ohne das
//!   Recht `model-read` ist das Feld gesperrt und nennt den Grund.
//!
//! Jede Änderung meldet `changed`, „OK“ meldet `ok` mit allen Werten, „Abbrechen“, Esc und das
//! Schließen-Symbol melden `cancel`; nach `ok` und `cancel` ist der Dialog zu.

use crate::canvas::preview::{self, PreviewCache};
use crate::dialog::{self, DialogSize, escape_pressed};
use crate::formula_field::{self, FieldInput, FormulaField};
use crate::theme;
use planora_feature::{ParamScope, ParamUnit};
use planora_i18n::{DisplayUnit, current_unit, tr};
use planora_plugin_host::runtime::{
    Dialog, DialogEvent, Field, FieldKind, FieldValue, PickKind, Picked, Unit,
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

/// Höhe der Tabelle in Zeilen; darüber rollt sie.
pub const TABLE_VISIBLE_ROWS: usize = 12;

/// Was ein Dialog vom Programm braucht.
pub struct DialogEnv<'a> {
    /// Parameter des aktiven Dokuments (für Formeln in Zahlenfeldern).
    pub scope: &'a ParamScope,
    /// Darf das Plug-in das Modell lesen (`model-read` dauerhaft oder „Nur diesmal“)? Nur dann
    /// geht „Im Modell wählen“.
    pub model_read: bool,
    /// Ist im aktiven Tab eine Skizze offen? Dann ist „Im Modell wählen“ gesperrt.
    pub sketch_open: bool,
    /// Verzeichnis des Pakets des Plug-ins (Quelle der Bilder in Vorschauen).
    pub package_dir: Option<&'a std::path::PathBuf>,
}

/// Ein offener Dialog eines Plug-ins mit den Werten seiner Felder.
#[derive(Debug)]
pub struct OpenPluginDialog {
    /// Kennung des Plug-ins.
    pub plugin: String,
    /// Die Beschreibung aus `open-dialog`.
    pub spec: Dialog,
    /// Aktueller Wert je Feld-id (`label`, `group` und `separator` haben keinen).
    pub values: BTreeMap<String, FieldValue>,
    /// Getippter Text der Zahlenfelder je Feld-id (auch halbfertig oder eine ungültige Formel);
    /// der Wert in [`OpenPluginDialog::values`] ist der letzte gültige.
    pub number_texts: BTreeMap<String, String>,
    /// In welcher Anzeigeeinheit der Text eines Längenfelds steht und ob der Nutzer ihn getippt
    /// hat ([`TextUnit`]); beim Wechsel der Einheit schreibt sich nur ein unberührtes Feld neu.
    number_units: BTreeMap<String, TextUnit>,
    /// Eine Ablehnung beim Übernehmen (etwa „zu groß“): das Feld, bei dem sie steht (ohne
    /// Feld unter allen Feldern), und die Meldung. Der Aufrufer setzt sie und löscht sie bei
    /// der nächsten Änderung.
    pub error: Option<(Option<String>, String)>,
    /// Wurde die Meldung in [`OpenPluginDialog::error`] in diesem Lauf bei ihrem Feld gezeichnet?
    error_drawn: bool,
    /// Zählt die Öffnungen: Der Klappzustand der Gruppen gehört zu einer Öffnung des Dialogs und
    /// ist nach dem Schließen vergessen.
    open_serial: u64,
    /// Die kleine Welt je `preview`-Feld; neu gebaut nur, wenn die Bytes wechseln.
    previews: BTreeMap<String, PreviewCache>,
    /// Das `pick`-Feld, für das gerade im Modell gewählt wird.
    pub picking: Option<String>,
    /// [`OpenPluginDialog::picking`] zu Beginn des Bilds ([`OpenPluginDialog::begin_frame`]):
    /// Ein Klick auf den Wahlknopf entscheidet danach, nicht nach dem Stand eines früheren
    /// Laufs der Closure im selben Bild (abgedockt läuft sie evtl. mehrmals).
    picking_at_start: Option<String>,
    /// `Copy`, `Cut` und `Paste` aus dem eigenen Fenster des abgedockten Dialogs (kein Textfeld hat
    /// dort die Tastatur); [`crate::plugins::Plugins`] schickt sie an das Plug-in.
    pub clip_events: Vec<egui::Event>,
}

/// Einheit, in der der Text eines Zahlenfelds steht.
#[derive(Clone, Copy, Debug)]
struct TextUnit {
    /// Die Anzeigeeinheit, in der der Text geschrieben oder getippt wurde.
    unit: DisplayUnit,
    /// Hat der Nutzer den Text getippt (und nicht das Programm geschrieben)?
    edited: bool,
}

/// Zähler der Öffnungen ([`OpenPluginDialog::open_serial`]).
static OPEN_SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Anfangswert eines Felds aus seiner Beschreibung.
fn initial(kind: &FieldKind) -> Option<FieldValue> {
    match kind {
        // Die Vorschau (0.3) hat keinen Wert.
        FieldKind::Label | FieldKind::Group(_) | FieldKind::Separator | FieldKind::Preview(_) => {
            None
        }
        FieldKind::Text(s) => Some(FieldValue::Text(s.clone())),
        // Ein Plug-in kann NaN oder unendlich als Startwert liefern: das Feld startet dann bei 0.
        FieldKind::Number(n) => {
            let value = if n.value.is_finite() { n.value } else { 0.0 };
            Some(FieldValue::Number((value, n.formula.clone())))
        }
        FieldKind::Toggle(b) => Some(FieldValue::Toggle(*b)),
        FieldKind::Choice((_, selected)) | FieldKind::Buttons((_, selected)) => {
            Some(FieldValue::Choice(selected.clone()))
        }
        FieldKind::Table((_, _, selected)) => Some(FieldValue::Table(selected.clone())),
        FieldKind::Pick(_) => Some(FieldValue::Picked(Picked::None)),
    }
}

/// Breiteste Beschriftungsspalte eines Plug-in-Dialogs (Punkte); längere Beschriftungen brechen um.
const MAX_LABEL_W: f32 = 280.0;

/// Eine Zahl für das Zahlenfeld: so kurz wie möglich, mit dem Trenner der Sprache.
pub fn format_number(v: f64) -> String {
    planora_i18n::localize_decimal(&format!("{v}"))
}

/// Einheit der Formeln eines Zahlenfelds.
fn param_unit(u: Unit) -> ParamUnit {
    match u {
        Unit::None => ParamUnit::Number,
        Unit::Length => ParamUnit::Length,
        Unit::Angle => ParamUnit::Angle,
    }
}

/// Wert für das Textfeld: wie `value_field_text`, aber sehr große und sehr kleine Beträge in
/// wissenschaftlicher Schreibweise („1e300“), damit das Feld nicht hunderte Ziffern zeigt. Der
/// Text bleibt verlustfrei lesbar (`resolve_number` nimmt „1e300“).
fn value_text_short(value: f64, unit: ParamUnit) -> String {
    // Der Text steht in der Anzeigeeinheit (Länge in Zoll umgerechnet), auch in der
    // wissenschaftlichen Schreibweise; die Grenzen gelten für diese Zahl.
    let shown = match (unit, planora_i18n::current_unit()) {
        (ParamUnit::Length, u) if u != planora_i18n::DisplayUnit::Millimeter => u.to_display(value),
        _ => value,
    };
    let a = shown.abs();
    if a >= 1e15 || (a != 0.0 && a < 1e-9) {
        planora_i18n::localize_decimal(&format!("{shown:e}"))
    } else {
        formula_field::value_field_text(value, unit)
    }
}

/// `text` (Anzeigeeinheit `old`) mit ausdrücklicher Einheit `old` an jeder bloßen Länge, damit er in
/// jeder Anzeigeeinheit denselben Wert hat; `None` bei leerem oder ungültigem Text.
fn mark_unit(
    text: &str,
    unit: ParamUnit,
    scope: &ParamScope,
    old: DisplayUnit,
    now: DisplayUnit,
) -> Option<String> {
    let lookup = |n: &str| scope.lookup(n);
    match formula_field::classify(text)? {
        FieldInput::Number(v) => {
            // Wie `formula_field::resolve`: Schreibweisen, die der Formelleser nicht kennt („1e3“,
            // „5.“), werden zuerst als Zahltext geschrieben, sonst wäre „1e3 mm“ ungültig.
            let t = text.trim();
            let t = if planora_feature::expr::parse(t).is_ok() {
                t.to_string()
            } else {
                planora_feature::expr::value_text(v).ok()?
            };
            Some(format!("{t} {}", old.id()))
        }
        FieldInput::Formula(f) if old == DisplayUnit::Millimeter => {
            // `display_formula` schreibt „mm“ nur, wenn die Zieleinheit nicht mm ist (bei mm gibt
            // es den Text unverändert zurück). Hier ist `old` mm, die neue Anzeigeeinheit also
            // zwingend eine andere; die Zieleinheit ist `now`.
            Some(planora_feature::expr::display_formula(
                &f, unit, &lookup, now,
            ))
        }
        FieldInput::Formula(f) => {
            planora_feature::expr::rewrite_bare_lengths(&f, unit, &lookup, old).ok()
        }
    }
}

/// Text eines Zahlenfelds aus Wert (mm bzw. Grad) und Formeltext des Plug-ins: die Formel, wie
/// sie ist, sonst der Wert in der Anzeigeeinheit.
fn number_text(value: f64, formula: &str, unit: ParamUnit) -> String {
    if formula.trim().is_empty() {
        value_text_short(value, unit)
    } else {
        formula.to_string()
    }
}

/// Wert (mm bzw. Grad) und Formeltext des getippten Texts: eine reine Zahl in der
/// Anzeigeeinheit ohne Formeltext, eine Formel mit ihrem Wert und dem Text ohne Leerraum am
/// Rand; sonst die Meldung.
pub fn resolve_number(
    text: &str,
    unit: ParamUnit,
    scope: &ParamScope,
) -> Result<(f64, String), String> {
    resolve_number_in(text, unit, scope, current_unit())
}

/// Wie [`resolve_number`], der Text steht aber in der Anzeigeeinheit `shown` (ein getippter
/// Text bleibt nach einem Wechsel der Einheit in seiner).
fn resolve_number_in(
    text: &str,
    unit: ParamUnit,
    scope: &ParamScope,
    shown: DisplayUnit,
) -> Result<(f64, String), String> {
    planora_i18n::with_unit(shown, || resolve_now(text, unit, scope))
}

fn resolve_now(text: &str, unit: ParamUnit, scope: &ParamScope) -> Result<(f64, String), String> {
    match formula_field::classify(text) {
        None => Err(formula_field::empty()),
        Some(FieldInput::Number(v)) => {
            let shown = current_unit();
            let v = if unit == ParamUnit::Length && shown != DisplayUnit::Millimeter {
                shown.from_display(v)
            } else {
                v
            };
            Ok((v, String::new()))
        }
        Some(FieldInput::Formula(f)) => {
            formula_field::eval_shown(&f, unit, scope).map(|v| (v, f.clone()))
        }
    }
}

impl OpenPluginDialog {
    /// Die Vorschau des Felds `field_id` (Zwischenspeicher der kleinen Welt).
    pub fn preview(&self, field_id: &str) -> Option<&PreviewCache> {
        self.previews.get(field_id)
    }

    /// Frisch geöffnet: die Werte aus der Beschreibung.
    pub fn new(plugin: impl Into<String>, spec: Dialog) -> OpenPluginDialog {
        let mut d = OpenPluginDialog {
            plugin: plugin.into(),
            spec: Dialog {
                id: spec.id.clone(),
                title_key: String::new(),
                fields: Vec::new(),
            },
            values: BTreeMap::new(),
            number_texts: BTreeMap::new(),
            number_units: BTreeMap::new(),
            error: None,
            error_drawn: false,
            open_serial: OPEN_SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            previews: BTreeMap::new(),
            picking: None,
            picking_at_start: None,
            clip_events: Vec::new(),
        };
        d.reopen(spec);
        d
    }

    /// `open-dialog` mit derselben id: Die Felder kommen aus `spec`; ein Feld mit derselben id
    /// und derselben Art behält seinen Wert, alle übrigen Werte fallen weg. Ein laufender
    /// Wahlmodus bleibt nur, wenn sein Feld dieselbe Art hat.
    pub fn reopen(&mut self, spec: Dialog) {
        let mut values = BTreeMap::new();
        let mut texts = BTreeMap::new();
        let mut units = BTreeMap::new();
        for f in &spec.fields {
            let Some(fresh) = initial(&f.kind) else {
                continue;
            };
            let value = match self.values.remove(&f.id) {
                Some(old) if std::mem::discriminant(&old) == std::mem::discriminant(&fresh) => {
                    if let Some(t) = self.number_texts.remove(&f.id) {
                        texts.insert(f.id.clone(), t);
                    }
                    if let Some(u) = self.number_units.remove(&f.id) {
                        units.insert(f.id.clone(), u);
                    }
                    old
                }
                _ => fresh,
            };
            values.insert(f.id.clone(), value);
        }
        // Vorschauen: gleiche Bytes behalten ihre Welt, andere bauen neu.
        let mut previews = BTreeMap::new();
        for f in &spec.fields {
            let FieldKind::Preview((_, bytes)) = &f.kind else {
                continue;
            };
            let old = self.previews.remove(&f.id);
            let same = self.spec.fields.iter().any(|o| {
                o.id == f.id && matches!(&o.kind, FieldKind::Preview((_, b)) if b == bytes)
            });
            let p = match old {
                Some(p) if same => p,
                old => PreviewCache::new(bytes, old.as_ref()),
            };
            previews.insert(f.id.clone(), p);
        }
        self.previews = previews;
        let kind = self.pick_kind();
        self.spec = spec;
        self.values = values;
        self.number_texts = texts;
        self.number_units = units;
        if self.pick_kind() != kind {
            self.picking = None;
        }
    }

    /// Alle Werte in der Reihenfolge der Felder (für `ok`).
    pub fn all_values(&self) -> Vec<(String, FieldValue)> {
        self.spec
            .fields
            .iter()
            .filter_map(|f| self.values.get(&f.id).map(|v| (f.id.clone(), v.clone())))
            .collect()
    }

    /// Steht in einem Zahlenfeld ein Text, der keine Zahl und keine gültige Formel ist? (Dann ist
    /// „OK“ gesperrt.)
    pub fn has_invalid_number(&self, scope: &ParamScope) -> bool {
        self.spec.fields.iter().any(|f| {
            let FieldKind::Number(n) = &f.kind else {
                return false;
            };
            let unit = param_unit(n.unit);
            let text = match (self.number_texts.get(&f.id), self.values.get(&f.id)) {
                (Some(t), _) => t.clone(),
                (None, Some(FieldValue::Number((v, formula)))) => number_text(*v, formula, unit),
                _ => return false,
            };
            let shown = self
                .number_units
                .get(&f.id)
                .map_or_else(current_unit, |u| u.unit);
            resolve_number_in(&text, unit, scope, shown).is_err()
        })
    }

    /// Was gerade im Modell gewählt wird (Skizze oder Profil); `None` ohne Wahlmodus.
    pub fn pick_kind(&self) -> Option<PickKind> {
        let id = self.picking.as_deref()?;
        self.spec.fields.iter().find_map(|f| match &f.kind {
            FieldKind::Pick(k) if f.id == id => Some(*k),
            _ => None,
        })
    }

    /// Ergebnis des Wahlmodus: Der Wert des wählenden Felds wird `picked`, der Wahlmodus endet;
    /// das Ereignis `changed` für das Plug-in. `None` ohne Wahlmodus oder wenn `picked` nicht
    /// zur Art des Felds passt.
    pub fn finish_pick(&mut self, picked: Picked) -> Option<DialogEvent> {
        let kind = self.pick_kind();
        let id = self.picking.take()?;
        let fits = matches!(
            (kind?, &picked),
            (PickKind::Sketch, Picked::Sketch(_))
                | (PickKind::Profile, Picked::Profile(_))
                | (PickKind::Body, Picked::Body(_))
        );
        if !fits {
            return None;
        }
        let value = FieldValue::Picked(picked);
        self.values.insert(id.clone(), value.clone());
        Some(DialogEvent::Changed((id, value)))
    }

    /// Merkt den Wahlmodus zu Beginn des Bilds (einmal je Bild vor [`content`]).
    pub fn begin_frame(&mut self) {
        self.picking_at_start = self.picking.clone();
    }

    /// Bricht den Wahlmodus ab: Der alte Wert bleibt, nichts wird gemeldet.
    pub fn cancel_pick(&mut self) {
        self.picking = None;
    }

    /// Die Id des Fensters (sprachunabhängig, je Plug-in und Dialog).
    pub fn window_id(&self) -> egui::Id {
        egui::Id::unique(("planora_plugin_dialog", &self.plugin, &self.spec.id))
    }
}

/// Zeichnet den Dialog `d` und liefert, was der Nutzer in diesem Bild getan hat. `texts`
/// übersetzt einen Text-Schlüssel des Plug-ins in die aktuelle Sprache. Nach `ok` und `cancel`
/// schließt der Aufrufer den Dialog.
pub fn show(
    ctx: &egui::Context,
    d: &mut OpenPluginDialog,
    texts: &dyn Fn(&str) -> String,
    env: &DialogEnv<'_>,
) -> Option<DialogEvent> {
    let id = d.window_id();
    show_as(ctx, d, texts, env, "plugin_dialog", id)
}

/// Wie [`show`], abdockbar unter `dock_key` (aus `detach::DIALOG_KEYS`) und mit der Fenster-Id
/// `id` (etwa der Einstellungsdialog, [`crate::plugin_settings`]).
pub fn show_as(
    ctx: &egui::Context,
    d: &mut OpenPluginDialog,
    texts: &dyn Fn(&str) -> String,
    env: &DialogEnv<'_>,
    dock_key: &'static str,
    id: egui::Id,
) -> Option<DialogEvent> {
    // Ohne Recht (etwa gerade zurückgenommen) oder bei offener Skizze kein Wahlmodus.
    if !env.model_read || env.sketch_open {
        d.picking = None;
    }
    d.begin_frame();
    let was_picking = d.picking.is_some();
    let mut open = true;
    let mut event: Option<DialogEvent> = None;
    let mut ok = false;
    // Beide Teile (Inhalt und Fußzeile) brauchen sie: Zellen statt zweier `&mut`.
    let cancel = Cell::new(false);
    let invalid = Cell::new(d.has_invalid_number(env.scope));
    let title = texts(&d.spec.title_key);
    // Voll ausgeschrieben, weil `Dialog` hier die Beschreibung des Plug-ins ist; so findet der
    // Test `dialog_dock_keys` den Aufruf (der Schlüssel steht beim Aufrufer).
    dialog::Dialog::new(title, DialogSize::Normal)
        .dock_key(dock_key)
        .id(id)
        .open(&mut open)
        .show_with_footer(
            ctx,
            |ui| {
                // Läuft die Closure mehrmals je Bild, beginnt jeder Lauf frisch.
                let mut bad = false;
                // Im eigenen Fenster gehören `Copy`, `Cut` und `Paste` dem Dialog (das Fenster
                // bekommt sie nur mit Fokus), außer ein Textfeld darin hat die Tastatur.
                if ui.ctx().viewport_id() != egui::ViewportId::ROOT
                    && !crate::viewport::typing(ui.ctx())
                {
                    let mine: Vec<egui::Event> = ui.ctx().input_mut(|i| {
                        let (mine, rest) =
                            std::mem::take(&mut i.events).into_iter().partition(|e| {
                                matches!(
                                    e,
                                    egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
                                )
                            });
                        i.events = rest;
                        mine
                    });
                    d.clip_events.extend(mine);
                }
                if let Some(changed) = content(ui, d, texts, env, &mut bad) {
                    event = Some(DialogEvent::Changed(changed));
                }
                // Felder einer zugeklappten Gruppe werden nicht gezeichnet, zählen aber mit.
                invalid.set(bad || d.has_invalid_number(env.scope));
                if escape_pressed(ui, true) {
                    // Esc im Wahlmodus bricht nur das Wählen ab.
                    if was_picking {
                        d.picking = None;
                    } else {
                        cancel.set(true);
                    }
                }
            },
            |ui| {
                ui.horizontal(|ui| {
                    // OK von außen (Rad) wie der Knopf.
                    if dialog::ok_pressed(ui, !invalid.get())
                        | ui.add_enabled(!invalid.get(), egui::Button::new(tr!("common-ok")))
                            .clicked()
                    {
                        ok = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel.set(true);
                    }
                });
            },
        );
    if ok {
        d.picking = None;
        Some(DialogEvent::Ok(d.all_values()))
    } else if cancel.get() || !open {
        d.picking = None;
        Some(DialogEvent::Cancel)
    } else {
        event
    }
}

/// Inhalt des Dialogs: Felder oben ohne Gruppe in Rastern (zwischen Trennlinien und Gruppen
/// je eins), Gruppen aufklappbar mit ihren Feldern. Die linke Spalte ist überall so breit wie
/// die breiteste Beschriftung, damit die Eingaben untereinander stehen.
///
/// Darf je Bild mehrmals laufen (abgedockte Fenster): Vorher einmal
/// [`OpenPluginDialog::begin_frame`]; jeder Lauf gibt dann dasselbe Ergebnis.
pub fn content(
    ui: &mut egui::Ui,
    d: &mut OpenPluginDialog,
    texts: &dyn Fn(&str) -> String,
    env: &DialogEnv<'_>,
    bad: &mut bool,
) -> Option<(String, FieldValue)> {
    let id = d.window_id();
    let serial = d.open_serial;
    d.error_drawn = false;
    let fields = d.spec.fields.clone();
    let grouped: BTreeSet<&str> = fields
        .iter()
        .filter_map(|f| match &f.kind {
            FieldKind::Group((_, _, members)) => Some(members.iter().map(String::as_str)),
            _ => None,
        })
        .flatten()
        .collect();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let label_w = fields
        .iter()
        .filter(|f| !matches!(f.kind, FieldKind::Group(_) | FieldKind::Separator))
        .map(|f| {
            ui.fonts_mut(|fo| {
                fo.layout_no_wrap(texts(&f.label_key), font.clone(), ink)
                    .size()
                    .x
            })
        })
        .fold(0.0_f32, f32::max)
        .min(MAX_LABEL_W);
    let mut changed = None;
    let mut segment: Vec<&Field> = Vec::new();
    let mut n = 0usize;
    let mut flush = |ui: &mut egui::Ui,
                     segment: &mut Vec<&Field>,
                     d: &mut OpenPluginDialog,
                     changed: &mut Option<(String, FieldValue)>,
                     bad: &mut bool| {
        if !segment.is_empty() {
            n += 1;
            if let Some(c) = grid(
                ui,
                id.with(("felder", n)),
                segment,
                d,
                texts,
                env,
                bad,
                label_w,
            ) {
                *changed = Some(c);
            }
            segment.clear();
        }
    };
    for f in &fields {
        if grouped.contains(f.id.as_str()) {
            continue;
        }
        match &f.kind {
            FieldKind::Separator => {
                flush(ui, &mut segment, d, &mut changed, bad);
                ui.separator();
            }
            FieldKind::Group((title, collapsed, members)) => {
                flush(ui, &mut segment, d, &mut changed, bad);
                let members: Vec<&Field> = members
                    .iter()
                    .filter_map(|m| fields.iter().find(|g| g.id == *m))
                    .collect();
                egui::CollapsingHeader::new(texts(title))
                    .id_salt(id.with(("gruppe", serial, &f.id)))
                    .default_open(!collapsed)
                    .show_unindented(ui, |ui| {
                        let gid = id.with(("gruppe-felder", &f.id));
                        if let Some(c) = grid(ui, gid, &members, d, texts, env, bad, label_w) {
                            changed = Some(c);
                        }
                    });
            }
            _ => segment.push(f),
        }
    }
    flush(ui, &mut segment, d, &mut changed, bad);
    // Eine Meldung, die bei keinem gezeichneten Feld steht (ohne Feld oder in einer
    // zugeklappten Gruppe), steht unter allen Feldern.
    if !d.error_drawn
        && let Some((_, text)) = &d.error
    {
        error_label(ui, text, ui.available_width());
    }
    changed
}

/// Die Meldung `text` in der Fehlerfarbe, umgebrochen auf `width`.
fn error_label(ui: &mut egui::Ui, text: &str, width: f32) {
    let color = ui.visuals().error_fg_color;
    ui.scope(|ui| {
        ui.set_max_width(width);
        ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap());
    });
}

/// Ein Raster mit den Feldern `fields`: links die Beschriftung, rechts die Eingabe.
#[allow(clippy::too_many_arguments)]
fn grid(
    ui: &mut egui::Ui,
    gid: egui::Id,
    fields: &[&Field],
    d: &mut OpenPluginDialog,
    texts: &dyn Fn(&str) -> String,
    env: &DialogEnv<'_>,
    bad: &mut bool,
    label_w: f32,
) -> Option<(String, FieldValue)> {
    let mut changed = None;
    egui::Grid::new(gid)
        .num_columns(2)
        .spacing([12.0, 6.0])
        .min_col_width(label_w)
        .show(ui, |ui| {
            for f in fields {
                // Lange Beschriftungen brechen um, statt den Dialog zu verbreitern.
                ui.scope(|ui| {
                    ui.set_max_width(label_w);
                    ui.add(egui::Label::new(texts(&f.label_key)).wrap());
                });
                if let Some(c) = field(ui, f, d, texts, env, bad) {
                    changed = Some((f.id.clone(), c));
                }
                ui.end_row();
            }
        });
    changed
}

/// Das Eingabeelement des Felds `f` (rechte Spalte), darunter die Meldung des Felds
/// ([`OpenPluginDialog::error`]); `Some(neuer Wert)` nach einer Änderung. Ein Zahlenfeld mit
/// ungültigem Text setzt `invalid` (dann ist „OK“ gesperrt).
fn field(
    ui: &mut egui::Ui,
    f: &Field,
    d: &mut OpenPluginDialog,
    texts: &dyn Fn(&str) -> String,
    env: &DialogEnv<'_>,
    invalid: &mut bool,
) -> Option<FieldValue> {
    let width = ui.available_width().max(160.0);
    let message = match &d.error {
        Some((Some(target), text)) if *target == f.id => Some(text.clone()),
        _ => None,
    };
    let Some(message) = message else {
        return field_input(ui, f, d, texts, env, invalid);
    };
    // Ein Raster gibt jedem Element eine eigene Zelle: Eingabe und Meldung gehören in eine.
    let out = ui
        .vertical(|ui| {
            let out = field_input(ui, f, d, texts, env, invalid);
            error_label(ui, &message, width);
            out
        })
        .inner;
    d.error_drawn = true;
    out
}

/// Das Eingabeelement allein ([`field`]).
fn field_input(
    ui: &mut egui::Ui,
    f: &Field,
    d: &mut OpenPluginDialog,
    texts: &dyn Fn(&str) -> String,
    env: &DialogEnv<'_>,
    invalid: &mut bool,
) -> Option<FieldValue> {
    let width = ui.available_width().max(160.0);
    let win = d.window_id();
    let id = f.id.as_str();
    let OpenPluginDialog {
        values,
        number_texts,
        number_units,
        picking,
        picking_at_start,
        previews,
        ..
    } = d;
    match (values.get_mut(id), &f.kind) {
        (None, FieldKind::Preview((height, _))) => {
            match previews.get_mut(id) {
                Some(p) => preview::show(ui, width, *height as f32, p, env.package_dir),
                None => {
                    ui.label("");
                }
            }
            None
        }
        (Some(FieldValue::Text(t)), _) => {
            let r = theme::text_field(ui, egui::TextEdit::singleline(t).desired_width(width));
            r.changed().then(|| FieldValue::Text(t.clone()))
        }
        (Some(FieldValue::Toggle(b)), _) => {
            let r = ui.checkbox(b, "");
            r.changed().then_some(FieldValue::Toggle(*b))
        }
        (Some(FieldValue::Number((v, formula))), FieldKind::Number(n)) => {
            let unit = param_unit(n.unit);
            let now = current_unit();
            let text = number_texts
                .entry(id.to_string())
                .or_insert_with(|| number_text(*v, formula, unit));
            let written = number_units.entry(id.to_string()).or_insert(TextUnit {
                unit: now,
                edited: false,
            });
            // Wechselt die Anzeigeeinheit, schreibt sich ein unberührtes Längenfeld in der neuen
            // neu (der Wert bleibt). Jeder andere nicht leere Text (getippte Zahl, Formel) trägt
            // die alte Einheit danach ausdrücklich („10“ → „10 mm“, „a + 5“ → „(a) * 1 mm + …“),
            // damit Anzeige und Wert übereinstimmen; ein Text mit Einheit und ein ungültiger
            // Text bleiben, wie sie sind.
            if written.unit != now {
                if unit != ParamUnit::Length {
                    written.unit = now;
                } else if !written.edited && formula.is_empty() {
                    *text = number_text(*v, formula, unit);
                    written.unit = now;
                } else {
                    if let Some(marked) = mark_unit(text, unit, env.scope, written.unit, now) {
                        *text = marked;
                    }
                    written.unit = now;
                }
            }
            let o = FormulaField::new(win.with(("zahl", id)), text, unit)
                .width((width - 90.0).max(120.0))
                .label(texts(&f.label_key))
                .show(ui, env.scope);
            if o.response.changed() {
                written.edited = true;
            }
            let resolved = resolve_number_in(text, unit, env.scope, written.unit);
            if resolved.is_err() {
                *invalid = true;
            }
            let mut out = None;
            if (o.response.changed() || o.fx_clicked)
                && let Ok((value, typed)) = &resolved
                && (*value != *v || typed != formula)
            {
                *v = *value;
                *formula = typed.clone();
                out = Some(FieldValue::Number((*value, typed.clone())));
            }
            // Ohne Eingabefokus steht eine reine Zahl mit dem Trenner der aktuellen Sprache (und
            // in der aktuellen Einheit) da.
            if !o.response.has_focus()
                && formula.is_empty()
                && matches!(formula_field::classify(text), Some(FieldInput::Number(_)))
                && resolved.as_ref().is_ok_and(|(value, _)| value == v)
            {
                *text = value_text_short(*v, unit);
                *written = TextUnit {
                    unit: now,
                    edited: false,
                };
            }
            out
        }
        (Some(FieldValue::Choice(sel)), FieldKind::Choice((options, _))) => {
            let shown = options
                .iter()
                .find(|o| o.id == *sel)
                .map(|o| texts(&o.label_key))
                .unwrap_or_default();
            let mut out = None;
            egui::ComboBox::from_id_salt(win.with(("auswahl", id)))
                .selected_text(shown)
                .width(width.min(240.0))
                .show_ui(ui, |ui| {
                    for o in options {
                        if ui
                            .selectable_label(*sel == o.id, texts(&o.label_key))
                            .clicked()
                            && *sel != o.id
                        {
                            *sel = o.id.clone();
                            out = Some(FieldValue::Choice(o.id.clone()));
                        }
                    }
                });
            out
        }
        (Some(FieldValue::Choice(sel)), FieldKind::Buttons((options, _))) => {
            let mut out = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for o in options {
                    if ui
                        .selectable_label(*sel == o.id, texts(&o.label_key))
                        .clicked()
                        && *sel != o.id
                    {
                        *sel = o.id.clone();
                        out = Some(FieldValue::Choice(o.id.clone()));
                    }
                }
            });
            out
        }
        (Some(FieldValue::Table(sel)), FieldKind::Table((columns, rows, _))) => table(
            ui,
            win.with(("tabelle", id)),
            width,
            columns,
            rows,
            sel,
            texts,
        )
        .then(|| FieldValue::Table(sel.clone())),
        (Some(FieldValue::Picked(p)), FieldKind::Pick(kind)) => {
            // Entschieden nach dem Stand zu Beginn des Bilds: zwei Läufe, ein Ergebnis.
            let active = picking_at_start.as_deref() == Some(id);
            let text = if *p == Picked::None {
                tr!("plugin-pick-select")
            } else {
                tr!("plugin-pick-one")
            };
            ui.vertical(|ui| {
                let why = if !env.model_read {
                    Some(tr!("plugin-pick-needs-right"))
                } else if env.sketch_open {
                    Some(tr!("plugin-pick-finish-sketch"))
                } else {
                    None
                };
                let r = ui.add_enabled(why.is_none(), egui::Button::selectable(active, text));
                let r = match &why {
                    Some(why) => r.on_disabled_hover_text(why.as_str()),
                    None => r,
                };
                if r.clicked() {
                    *picking = if active { None } else { Some(id.to_string()) };
                }
                if let Some(why) = why {
                    ui.label(egui::RichText::new(why).weak());
                } else if picking.as_deref() == Some(id) {
                    let hint = match kind {
                        PickKind::Sketch => tr!("plugin-pick-sketch-hint"),
                        PickKind::Profile => tr!("plugin-pick-profile-hint"),
                        PickKind::Body => tr!("plugin-pick-body-hint"),
                    };
                    ui.label(egui::RichText::new(hint).weak());
                }
            });
            // Gemeldet wird erst das Ergebnis ([`OpenPluginDialog::finish_pick`]).
            None
        }
        _ => {
            // `label` (nur die Beschriftung links) oder ein Wert, der nicht zur Art passt.
            ui.label("");
            None
        }
    }
}

/// Tabelle mit Kopf (übersetzte Spaltennamen) und Zeilen; ein Klick auf eine Zeile wählt sie
/// (`sel` = ihre Kennung). Ab [`TABLE_VISIBLE_ROWS`] Zeilen rollt der Teil unter dem Kopf; es
/// werden nur die sichtbaren Zeilen gezeichnet. `true`, wenn sich die Wahl geändert hat.
fn table(
    ui: &mut egui::Ui,
    tid: egui::Id,
    width: f32,
    columns: &[planora_plugin_host::runtime::Column],
    rows: &[planora_plugin_host::runtime::Row],
    sel: &mut Option<String>,
    texts: &dyn Fn(&str) -> String,
) -> bool {
    let row_h = ui.spacing().interact_size.y;
    let col_w = width / columns.len().max(1) as f32;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let pad = 4.0;
    // Eine Zelle: Text links, auf die Spalte beschnitten.
    let cell = |ui: &egui::Ui, rect: egui::Rect, i: usize, text: &str, color: egui::Color32| {
        let r = egui::Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * col_w, rect.top()),
            egui::vec2(col_w, rect.height()),
        );
        ui.painter().with_clip_rect(r.shrink(1.0)).text(
            egui::pos2(r.left() + pad, r.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            color,
        );
    };
    let mut changed = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let (head, _) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
        let strong = ui.visuals().strong_text_color();
        ui.painter()
            .rect_filled(head, 0.0, ui.visuals().faint_bg_color);
        for (i, c) in columns.iter().enumerate() {
            cell(ui, head, i, &texts(&c.label_key), strong);
        }
        egui::ScrollArea::vertical()
            .id_salt(tid)
            .max_height(row_h * TABLE_VISIBLE_ROWS as f32)
            .min_scrolled_height(row_h * TABLE_VISIBLE_ROWS as f32)
            .auto_shrink([false, true])
            .show_rows(ui, row_h, rows.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for r in &rows[range] {
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::click());
                    let selected = sel.as_deref() == Some(r.id.as_str());
                    let v = ui.visuals();
                    let color = if selected {
                        ui.painter().rect_filled(rect, 0.0, v.selection.bg_fill);
                        v.selection.stroke.color
                    } else {
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(rect, 0.0, v.widgets.hovered.weak_bg_fill);
                        }
                        v.text_color()
                    };
                    for (i, text) in r.cells.iter().enumerate() {
                        cell(ui, rect, i, text, color);
                    }
                    let first = r.cells.first().cloned().unwrap_or_default();
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, selected, &first)
                    });
                    if resp.clicked() && !selected {
                        *sel = Some(r.id.clone());
                        changed = true;
                    }
                }
            });
    });
    changed
}
