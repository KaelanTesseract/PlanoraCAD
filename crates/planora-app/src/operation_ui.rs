//! Gemeinsame Teile der Fenster „Extrudieren“ und „Drehen“ (TP 5b, Spec §6): die Zeile
//! „Operation“ (Neuer Körper, Verbinden, Ausschneiden, Schnittmenge) mit ihrem Vorschlag, die
//! Liste „Objekte zum Ausschneiden“ mit einem Häkchen je Körper, beim Bearbeiten der Umschalter
//! „Automatisch auswählen“ / „Anz. Körper“ und der Hinweis auf betroffene spätere Schritte.
//!
//! Die Eingaben dazu hält [`OpChoice`]; die Fenster berechnen berührte Körper und Vorschlag
//! selbst (je nach Werkzeug) und reichen sie hier hinein.

use crate::icons::{self, Icon, IconSource};
use crate::msg::Msg;
use crate::state::AppState;
use egui::IntoAtoms as _;
use planora_feature::{BodyOp, BodyRef, FeatureKind, Participants};
use planora_i18n::tr;

/// Höhe der Körperliste, ab der sie rollt.
pub const BODY_LIST_HEIGHT: f32 = 140.0;

/// Berührte Körper und Vorschlag der Operation zum letzten Stand der Eingaben.
#[derive(Clone, Debug, PartialEq)]
pub struct Touch {
    /// Stand, zu dem gerechnet wurde: Werkzeug und Stand des Modells.
    pub key: (FeatureKind, u64),
    pub touched: Vec<BodyRef>,
    pub suggestion: BodyOp,
}

/// Operation und beteiligte Körper, wie der Nutzer sie im Fenster eingestellt hat.
#[derive(Clone, Debug, PartialEq)]
pub struct OpChoice {
    op: BodyOp,
    /// Der Nutzer hat die Operation selbst gewählt: kein Vorschlag mehr.
    chosen: bool,
    /// Beim Bearbeiten: „Automatisch auswählen“ statt der gespeicherten Körper.
    auto: bool,
    /// Häkchen, die der Nutzer gesetzt oder entfernt hat.
    overrides: Vec<(BodyRef, bool)>,
}

impl OpChoice {
    /// Beim Anlegen: Neuer Körper, solange der Vorschlag nichts anderes sagt.
    pub fn new() -> OpChoice {
        OpChoice {
            op: BodyOp::NewBody,
            chosen: false,
            auto: false,
            overrides: Vec::new(),
        }
    }

    /// Beim Bearbeiten: die gespeicherte Operation, kein Vorschlag mehr.
    pub fn stored(op: BodyOp, auto: bool) -> OpChoice {
        OpChoice {
            op,
            chosen: true,
            auto,
            overrides: Vec::new(),
        }
    }

    pub fn op(&self) -> BodyOp {
        self.op
    }

    /// Wählt die Operation selbst (danach folgt sie keinem Vorschlag mehr).
    pub fn set_op(&mut self, op: BodyOp) {
        self.op = op;
        self.chosen = true;
    }

    /// Beim Bearbeiten: „Automatisch auswählen“ (`true`) oder die gespeicherten Körper.
    pub fn set_auto(&mut self, auto: bool) {
        self.auto = auto;
    }

    pub fn is_auto(&self) -> bool {
        self.auto
    }

    /// Setzt das Häkchen am Körper `r`.
    pub fn set_checked(&mut self, r: BodyRef, on: bool) {
        self.overrides.retain(|(b, _)| *b != r);
        self.overrides.push((r, on));
    }

    /// Die Operation folgt dem Vorschlag, solange der Nutzer nicht selbst gewählt hat.
    pub fn follow(&mut self, suggestion: BodyOp) {
        if !self.chosen {
            self.op = suggestion;
        }
    }

    /// Hat der Nutzer die Operation selbst gewählt?
    pub fn is_chosen(&self) -> bool {
        self.chosen
    }

    /// Die Operation für die Probe der berührten Körper: nur Ausschneiden und Schnittmenge
    /// brauchen gemeinsames Volumen, sonst zählt auch Fläche an Fläche (Verbinden).
    pub fn probe_op(&self) -> Option<BodyOp> {
        (self.chosen && matches!(self.op, BodyOp::Cut | BodyOp::Intersect)).then_some(self.op)
    }

    /// Die Operation des Werkzeugs: die gewählte, sonst der Vorschlag.
    pub fn effective(&self, suggestion: Option<BodyOp>) -> BodyOp {
        if self.chosen {
            self.op
        } else {
            suggestion.unwrap_or(BodyOp::NewBody)
        }
    }

    /// Alle Körper der Liste mit Häkchen: beim Bearbeiten die gespeicherten (`stored`) in ihrer
    /// Reihenfolge vorn, dazu die berührten (`touched`). Anfangs angehakt: beim Anlegen die mit
    /// dem Auge eingeblendeten (mit Isolierung), beim Bearbeiten die gespeicherten. Beim Bearbeiten
    /// fehlen berührte, aber ausgeblendete Körper, und ein inzwischen eingeblendeter steht ohne
    /// Häkchen da (4444, in Fusion gemessen).
    pub fn list(
        &self,
        state: &AppState,
        stored: Option<&[BodyRef]>,
        touched: &[BodyRef],
    ) -> Vec<(BodyRef, bool)> {
        self.list_shown(&|r| state.body_ref_shown(r), stored, touched)
    }

    /// Wie [`OpChoice::list`]; ob ein Körper zu sehen ist, sagt `shown` (auch ohne [`AppState`],
    /// etwa im Hintergrund).
    pub fn list_shown(
        &self,
        shown: &dyn Fn(BodyRef) -> bool,
        stored: Option<&[BodyRef]>,
        touched: &[BodyRef],
    ) -> Vec<(BodyRef, bool)> {
        let mut list: Vec<BodyRef> = stored.map(<[BodyRef]>::to_vec).unwrap_or_default();
        for r in touched {
            let ticked = self.overrides.iter().any(|(b, _)| b == r);
            let listed = stored.is_none() || ticked || shown(*r);
            if listed && !list.contains(r) {
                list.push(*r);
            }
        }
        list.into_iter()
            .map(|r| {
                let on = match self.overrides.iter().find(|(b, _)| *b == r) {
                    Some((_, on)) => *on,
                    None => match stored {
                        Some(s) => s.contains(&r),
                        // In der Ansicht eingeblendet, also mit Isolierung (TP 8 E3).
                        None => shown(r),
                    },
                };
                (r, on)
            })
            .collect()
    }

    /// Die beteiligten Körper fürs Modell zur Operation `op`: bei Neuer Körper keine, beim
    /// Bearbeiten mit „Automatisch auswählen“ `Auto`, sonst die angehakten der Liste `list`.
    pub fn participants(
        &self,
        op: BodyOp,
        editing: bool,
        list: Vec<(BodyRef, bool)>,
    ) -> Participants {
        if op == BodyOp::NewBody {
            Participants::default()
        } else if editing && self.auto {
            Participants::Auto
        } else {
            Participants::Fixed(
                list.into_iter()
                    .filter(|(_, on)| *on)
                    .map(|(r, _)| r)
                    .collect(),
            )
        }
    }

    /// Die ausdrücklich angehakten Körper: Beim Bearbeiten sind sie eine neue Wahl (Spec §6.1).
    pub fn repicked(&self) -> Vec<BodyRef> {
        self.overrides
            .iter()
            .filter(|(_, on)| *on)
            .map(|(r, _)| *r)
            .collect()
    }
}

impl Default for OpChoice {
    fn default() -> Self {
        OpChoice::new()
    }
}

/// Die Zeile „Operation“ (Bezeichnung und Auswahlliste, im Raster); `true`, wenn der Nutzer
/// gewählt hat.
pub fn operation_row(ui: &mut egui::Ui, choice: &mut OpChoice) -> bool {
    ui.label(tr!("extrude-operation"));
    let mut op = choice.op;
    let chosen = icon_combo(
        ui,
        "extrude-operation",
        &mut op,
        &[
            (
                BodyOp::Join,
                Some(IconSource::Font(Icon::Union)),
                tr!("extrude-op-join"),
            ),
            (
                BodyOp::Cut,
                Some(IconSource::Font(Icon::Subtract)),
                tr!("extrude-op-cut"),
            ),
            (
                BodyOp::Intersect,
                Some(IconSource::Font(Icon::Intersect)),
                tr!("extrude-op-intersect"),
            ),
            (
                BodyOp::NewBody,
                Some(IconSource::Font(Icon::Box)),
                tr!("extrude-op-new-body"),
            ),
        ],
    );
    if chosen {
        choice.set_op(op);
    }
    ui.end_row();
    chosen
}

/// Objekte zum Verbinden, Ausschneiden bzw. für die Schnittmenge: beim Bearbeiten (`editing`) der Umschalter, dann die Körper mit
/// Häkchen (`salt` trennt die Liste je Fenster). `pending`: Welche Körper es sind, wird noch
/// gerechnet.
pub fn body_rows(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    editing: bool,
    choice: &mut OpChoice,
    bodies: &[(BodyRef, String, bool)],
    pending: bool,
) {
    ui.add_space(4.0);
    // Die Überschrift nennt die gewählte Operation (wie in Fusion).
    ui.label(match choice.op {
        BodyOp::Join => tr!("extrude-objects-to-join"),
        BodyOp::Intersect => tr!("extrude-objects-to-intersect"),
        _ => tr!("extrude-objects-to-cut"),
    });
    if editing {
        ui.horizontal(|ui| {
            ui.radio_value(&mut choice.auto, true, tr!("extrude-participants-auto"));
            ui.radio_value(&mut choice.auto, false, tr!("extrude-participants-fixed"));
        });
        if choice.auto {
            return;
        }
    }
    if bodies.is_empty() && pending {
        ui.weak(tr!("background-running"));
        return;
    }
    // Verbinden ohne Körper ergibt wie in Fusion einen neuen Körper: sagen (Handtest A7).
    if choice.op == BodyOp::Join && !bodies.iter().any(|(_, _, on)| *on) {
        ui.weak(tr!("extrude-join-makes-new-body"));
    }
    if bodies.is_empty() {
        ui.weak(tr!("extrude-no-body-touched"));
        return;
    }
    let mut toggled = None;
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .max_height(BODY_LIST_HEIGHT)
        .show(ui, |ui| {
            for (r, name, on) in bodies {
                let mut v = *on;
                if ui.checkbox(&mut v, name).changed() {
                    toggled = Some((*r, v));
                }
            }
        });
    if let Some((r, v)) = toggled {
        choice.set_checked(r, v);
    }
}

/// „Wird berechnet …“ neben „Abbrechen“, solange die Ansicht statt des Ergebnisses nur das Werkzeug
/// zeigt.
pub fn computing_note(ui: &mut egui::Ui, state: &AppState) {
    let preview = state.extrude_preview.as_ref();
    if preview.is_some_and(crate::extrude_preview::ExtrudePreview::drafted) {
        ui.weak(tr!("background-running"));
    }
}

/// Rote Meldung unter den Eingaben, auf die Breite des Inhalts `width` umgebrochen (sonst
/// schnitte der Fensterrand eine lange Meldung ab, Handtest Drehen Befund 2).
pub fn error_text(ui: &mut egui::Ui, width: f32, text: &str) {
    let color = crate::browser::error_color(ui.visuals().dark_mode);
    let width = if width > 0.0 {
        width
    } else {
        ui.available_width()
    };
    ui.scope(|ui| {
        ui.set_max_width(width);
        ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap());
    });
}

/// Was unter den Eingaben der Fenster „Extrudieren“ und „Drehen“ stehen kann.
pub struct Notes<'a> {
    /// Fehler der Zahlenfelder.
    pub field_errors: &'a [String],
    /// Ergebnis der Eingaben: `Err` mit dem, was noch fehlt (grauer Hinweis, „Profil wählen“
    /// steht schon unter der Liste).
    pub inputs: Result<(), &'a Msg>,
    /// Ein Grund, aus dem die vollständigen Eingaben nicht taugen (rot).
    pub problem: Option<String>,
    /// Die Meldung des letzten Anlegens bzw. Übernehmens oder Klicks des Fensters.
    pub own: Option<&'a Msg>,
    /// Die Meldung der Vorschau (dieselbe wie beim Anlegen).
    pub preview: Option<&'a str>,
}

/// Zeigt die Meldungen unter den Eingaben (rot, auf `width` umgebrochen) und sagt, ob
/// „Erzeugen“/„Übernehmen“ frei ist: nur mit vollständigen, tauglichen Eingaben und ohne Fehler
/// der Vorschau – sie rechnet genau, was das Anlegen rechnen würde (Handtest Drehen Befund 4).
pub fn notes(ui: &mut egui::Ui, width: f32, n: Notes<'_>) -> bool {
    for e in n.field_errors {
        error_text(ui, width, e);
    }
    if n.field_errors.is_empty()
        && let Err(e) = n.inputs
        && *e != crate::msg!("create-pick-profile")
    {
        ui.weak(e.text());
    }
    if let Some(e) = &n.problem {
        error_text(ui, width, e);
    }
    let usable = n.field_errors.is_empty() && n.inputs.is_ok() && n.problem.is_none();
    let preview = n.preview.filter(|_| usable);
    if let Some(e) = n.own {
        error_text(ui, width, &e.text());
    } else if let Some(e) = preview {
        error_text(ui, width, e);
    }
    usable && preview.is_none()
}

/// Hinweis, wie viele spätere Schritte das Übernehmen umhängt (nichts bei 0).
pub fn later_steps_note(ui: &mut egui::Ui, n: usize) {
    if n > 0 {
        ui.add_space(4.0);
        ui.label(tr!("extrude-later-steps-affected", n = n));
    }
}

/// Wie [`later_steps_note`], mit dem Text `text` (für Fenster, deren Schritt nicht „Extrusion“
/// heißt).
pub fn later_steps_note_text(ui: &mut egui::Ui, n: usize, text: impl FnOnce(usize) -> String) {
    if n > 0 {
        ui.add_space(4.0);
        ui.label(text(n));
    }
}

/// Auswahlliste mit festen Einträgen; `true`, wenn der Nutzer gewählt hat.
pub fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    choices: &[(T, String)],
) -> bool {
    let with: Vec<(T, Option<IconSource>, String)> =
        choices.iter().map(|(v, l)| (*v, None, l.clone())).collect();
    icon_combo(ui, salt, value, &with)
}

/// Auswahlliste mit Symbol vor jedem Eintrag, im Feld und in der Liste (wie Fusion, Handtest
/// D4); `true`, wenn der Nutzer gewählt hat.
pub fn icon_combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    choices: &[(T, Option<IconSource>, String)],
) -> bool {
    icon_combo_enabled(ui, salt, value, choices, |_| true)
}

/// Wie [`icon_combo`]; ein Eintrag, den `enabled` ablehnt, steht gesperrt in der Liste.
pub fn icon_combo_enabled<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    choices: &[(T, Option<IconSource>, String)],
    enabled: impl Fn(&T) -> bool,
) -> bool {
    let blocked = |v: &T| (!enabled(v)).then(String::new);
    icon_combo_blocked(ui, salt, value, choices, blocked)
}

/// Wie [`icon_combo`]; ein Eintrag, für den `blocked` einen Grund nennt, steht gesperrt in der
/// Liste und zeigt den Grund beim Überfahren (leer: ohne Hinweis).
pub fn icon_combo_blocked<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    choices: &[(T, Option<IconSource>, String)],
    blocked: impl Fn(&T) -> Option<String>,
) -> bool {
    let before = *value;
    let entry = |icon: Option<IconSource>, label: &str| -> egui::Atoms<'static> {
        match icon {
            Some(i) => (icons::source_atom(i), label.to_owned()).into_atoms(),
            None => label.to_owned().into_atoms(),
        }
    };
    let current = choices
        .iter()
        .find(|(v, _, _)| v == value)
        .map(|(_, i, l)| entry(*i, l))
        .unwrap_or_default();
    egui::ComboBox::from_id_salt(salt)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (v, icon, label) in choices {
                let reason = blocked(v);
                let response = ui
                    .add_enabled_ui(reason.is_none(), |ui| {
                        ui.selectable_value(value, *v, entry(*icon, label))
                    })
                    .inner;
                if let Some(reason) = reason.filter(|r| !r.is_empty()) {
                    response.on_disabled_hover_text(reason);
                }
            }
        });
    *value != before
}
