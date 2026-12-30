//! Tastenbelegung: welche Taste oder Mausgeste welche Aktion auslöst, in welchem Bereich sie
//! gilt, Doppelbelegungen, Ändern/Tauschen/Zurücksetzen und der Weg in die Konfiguration (nur
//! Abweichungen von der Voreinstellung). Reine Logik ohne Zeichnen; der Verteiler, der die
//! Tastenereignisse eines Bildes in Aktionen übersetzt, steht in [`dispatch`].
//!
//! Alle Aktionen stehen in einer einzigen Tabelle in [`defaults`] (Variante, Id, Anzeigename,
//! Bereich, Voreinstellung); eine neue Aktion braucht dort nur eine Zeile.
//!
//! **Plug-in-Befehle** (Plug-ins Etappe 2, Task 5) stehen neben den Aktionen ([`Target`]):
//! `enum Action` bleibt allein den eingebauten Aktionen. Ihre Belegungen liegen in der
//! Konfiguration unter der vollen Befehls-Id (`<plug-in>.<befehl>`, mindestens zwei Punkte, die
//! eingebauten Ids haben einen) und bleiben dort erhalten, auch wenn das Plug-in fehlt oder nicht
//! läuft. Ein Befehl gilt in jedem Bereich („Überall“), nur mit Tasten. Das vom Plug-in
//! vorgeschlagene Kürzel gilt nur, wenn es frei ist und nichts gespeichert wurde
//! ([`Keymap::set_plugin_commands`]).

pub mod clipboard_keys;
pub mod defaults;
pub mod dispatch;
pub mod mouse;
pub mod overview;
pub mod search;
pub mod settings_ui;
pub mod text;

pub use defaults::{Action, ViewCommand};

use std::collections::BTreeMap;

/// Wo eine Belegung gilt: Skizze offen → Skizze, Zeichnung offen → Zeichnung, Arbeitsbereich
/// eines Plug-ins → Zeichenfläche („Fläche“), sonst Modell. „Überall“ gilt in jedem Bereich.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    All,
    Model,
    Sketch,
    Drawing,
    /// Die Zeichenfläche im Arbeitsbereich eines Plug-ins.
    Canvas,
}

impl Area {
    /// Anzeigename für Einstellungen und Übersicht.
    pub fn label(self) -> String {
        match self {
            Area::All => planora_i18n::tr!("area-all"),
            Area::Model => planora_i18n::tr!("area-model"),
            Area::Sketch => planora_i18n::tr!("area-sketch"),
            Area::Drawing => planora_i18n::tr!("area-drawing"),
            Area::Canvas => planora_i18n::tr!("area-canvas"),
        }
    }
}

/// Eine Taste mit genau diesen Umschalttasten (`ctrl` ist `Modifiers::COMMAND`, unter Windows
/// Strg). Nicht gehaltene Umschalttasten müssen auch beim Drücken fehlen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub key: egui::Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Maustaste einer Ziehgeste.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

/// Mausgeste der Ansicht: Ziehen mit einer Taste, Drehen am Rad oder Doppelklick mit einer Taste,
/// jeweils mit genau diesen Umschalttasten. Zwei Gesten sind gleich, wenn Art, Taste und
/// Umschalttasten gleich sind; Ziehen und Doppelklick mit derselben Taste sind also keine
/// Doppelbelegung (Mitte schwenkt, Doppelklick Mitte passt ein, wie Fusion).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gesture {
    Drag {
        button: MouseButton,
        ctrl: bool,
        shift: bool,
        alt: bool,
    },
    Wheel {
        ctrl: bool,
        shift: bool,
        alt: bool,
    },
    /// Doppelklick in der 3D-Ansicht, nur für die Ansichtsbefehle
    /// ([`Action::accepts_double_click`]); ausgewertet von [`mouse::double_click_action`].
    DoubleClick {
        button: MouseButton,
        ctrl: bool,
        shift: bool,
        alt: bool,
    },
}

/// Eine Umschalttaste, die allein belegt werden kann ([`Binding::Modifier`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModKey {
    Ctrl,
    Shift,
    Alt,
}

/// Eine Belegung: Taste, Mausgeste oder eine Umschalttaste allein. Die drei Arten sind nie
/// gleich, zählen also nie gegeneinander als Doppelbelegung.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Binding {
    Key(KeyChord),
    Mouse(Gesture),
    /// Eine Umschalttaste allein gedrückt und wieder losgelassen (ohne dass dazwischen eine
    /// Taste, Maustaste oder das Rad etwas getan hat), z. B. Fusions Alt für die Triade. Der
    /// Verteiler erkennt das über [`dispatch::ModTap`].
    Modifier(ModKey),
}

/// Ergebnis von [`Keymap::set`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetResult {
    Ok,
    /// Die Belegung gehört schon dieser Aktion (gleicher Bereich oder „Überall“); nichts wurde
    /// geändert.
    Conflict(Action),
}

/// Wem eine Taste gehört: einer eingebauten Aktion oder einem Befehl eines Plug-ins (volle Id).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Builtin(Action),
    Plugin(String),
}

/// Ein angemeldeter Plug-in-Befehl: sein (brauchbarer) Vorschlag und die Belegung, die ohne
/// gespeicherte Abweichung gilt (der Vorschlag, wenn er beim Anmelden frei war, sonst keine).
#[derive(Clone, Debug, PartialEq, Eq)]
struct PluginSlot {
    suggested: Option<Binding>,
    initial: Vec<Binding>,
    /// Der Arbeitsbereich (`"<plug-in>/<arbeitsbereich>"`), in dem der Befehl gilt; `None`: überall.
    scope: Option<String>,
}

/// Gespeicherte Belegungen eines angemeldeten Befehls, von denen einige gerade ruhen (eine
/// Aktion oder ein anderer Befehl hat die Taste, oder sie ist ohne Arbeitsbereich fest). Sie
/// bleiben in der Konfiguration und gelten wieder, sobald der Grund wegfällt.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Parked {
    /// Die ganze gespeicherte Liste (in [`Keymap::plugin`] steht nur der gültige Teil).
    stored: Vec<Binding>,
    /// Die ruhenden Belegungen mit Grund.
    dropped: Vec<(Binding, ParkReason)>,
}

/// Warum eine gespeicherte Belegung ruht.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ParkReason {
    /// Eine Aktion oder ein Befehl mit kleinerer Id hat die Taste.
    Taken(Target),
    /// Fest belegt (Text des Grunds, [`Keymap::plugin_fixed_text`]).
    Fixed(String),
}

/// Ein gemeldeter Plug-in-Befehl: volle Id, Text des Vorschlags, Arbeitsbereich.
pub type PluginSeen = (String, Option<String>, Option<String>);

/// Belegungen aller Aktionen; eine Aktion darf mehrere oder keine haben (sie bleibt dann in
/// der Liste, löst aber nichts aus).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    /// Je Aktion (Index = Stelle in [`Action::ALL`]) ihre Belegungen in Anzeigereihenfolge.
    map: Vec<Vec<Binding>>,
    /// Belegungen der Plug-in-Befehle (volle Id → Tasten), auch die von Befehlen, die gerade
    /// niemand anmeldet; nur Tasten. Ein fehlender Eintrag heißt „nichts gespeichert“, eine leere
    /// Liste „ausdrücklich ohne Belegung“.
    plugin: BTreeMap<String, Vec<Binding>>,
    /// Die gerade angemeldeten Befehle (volle Id); nur diese lösen etwas aus.
    plugin_commands: BTreeMap<String, PluginSlot>,
    /// Die zuletzt gemeldete Liste (volle Id, Text des Vorschlags, Arbeitsbereich), damit
    /// [`Keymap::sync_plugin_commands`] nur bei einer Änderung rechnet.
    plugin_seen: Vec<PluginSeen>,
    /// Gespeicherte Belegungen, die gerade ruhen ([`Keymap::resolve_stored`]), je volle Id.
    plugin_parked: BTreeMap<String, Parked>,
    /// Texte der Konfiguration, die beim Lesen nicht angenommen wurden (ungültig, fest belegt,
    /// von einer Aktion gehalten), je volle Id. Sie bleiben roh erhalten und werden unverändert
    /// zurückgeschrieben ([`Keymap::to_overrides`]): Kommt das Plug-in später wieder oder ändert
    /// sich der Grund, gilt die Belegung beim nächsten Laden wieder.
    plugin_rejected: BTreeMap<String, Vec<String>>,
    /// Voreinstellungen von Aktionen der Fläche, die gerade ein angemeldeter Plug-in-Befehl mit
    /// gespeicherter Belegung hat (Aktion, Taste, volle Id des Befehls). Nur zur Laufzeit: Die
    /// Aktion gilt weiter als unverändert und steht nicht in der Konfiguration; fehlt der Befehl,
    /// hat sie die Taste wieder ([`Keymap::resolve_stored`]).
    plugin_lent: Vec<(Action, Binding, String)>,
    /// Aktionen mit verliehener Taste, die der Nutzer danach selbst geändert hat, solange sie noch
    /// andere Tasten hatten (M-A4). Ihre verliehenen Tasten gehören weiter zu ihrer Liste: Sie
    /// stehen mit in der Konfiguration und gehen beim nächsten Abgleich an die Aktion zurück. Eine
    /// vom Nutzer angepasste Aktion behält alle ihre Tasten, der Befehl verliert die seine mit
    /// Hinweis, wie bei jeder ausdrücklich belegten Aktion.
    lent_owed: Vec<Action>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap::defaults()
    }
}

impl Keymap {
    /// Voreinstellung (wie Fusion, siehe [`defaults`]).
    pub fn defaults() -> Keymap {
        Keymap {
            map: Action::ALL
                .iter()
                .map(|a| a.default_bindings().to_vec())
                .collect(),
            plugin: BTreeMap::new(),
            plugin_commands: BTreeMap::new(),
            plugin_seen: Vec::new(),
            plugin_parked: BTreeMap::new(),
            plugin_rejected: BTreeMap::new(),
            plugin_lent: Vec::new(),
            lent_owed: Vec::new(),
        }
    }

    fn empty() -> Keymap {
        Keymap {
            map: vec![Vec::new(); Action::ALL.len()],
            plugin: BTreeMap::new(),
            plugin_commands: BTreeMap::new(),
            plugin_seen: Vec::new(),
            plugin_parked: BTreeMap::new(),
            plugin_rejected: BTreeMap::new(),
            plugin_lent: Vec::new(),
            lent_owed: Vec::new(),
        }
    }

    pub fn bindings(&self, a: Action) -> &[Binding] {
        &self.map[a.index()]
    }

    /// Hat `a` genau die Voreinstellung (auch in deren Reihenfolge)?
    pub fn is_default(&self, a: Action) -> bool {
        self.bindings(a) == a.default_bindings() || self.lent_state(a)
    }

    fn lent_state_with(&self, a: Action, lent: &[(Action, Binding, String)]) -> bool {
        let gone: Vec<&Binding> = lent
            .iter()
            .filter(|(x, _, _)| *x == a)
            .map(|(_, b, _)| b)
            .collect();
        self.bindings(a)
            .iter()
            .eq(a.default_bindings().iter().filter(|b| !gone.contains(b)))
    }

    /// Fehlt `a` nur das, was gerade ein Plug-in-Befehl hat ([`Keymap::plugin_lent`]), sonst nichts?
    fn lent_state(&self, a: Action) -> bool {
        let lent: Vec<&Binding> = self
            .plugin_lent
            .iter()
            .filter(|(x, _, _)| *x == a)
            .map(|(_, b, _)| b)
            .collect();
        !lent.is_empty()
            && self
                .bindings(a)
                .iter()
                .eq(a.default_bindings().iter().filter(|b| !lent.contains(b)))
    }

    /// Können sich Belegungen der beiden Bereiche stören? Ja im selben Bereich und immer, wenn
    /// eine Seite „Überall“ ist; verschiedene Bereiche dürfen dieselbe Taste haben.
    pub fn areas_overlap(a: Area, b: Area) -> bool {
        a == b || a == Area::All || b == Area::All
    }

    /// Die andere Aktion, der `b` schon gehört und die sich im Bereich mit `a` stört; die
    /// eigenen Belegungen von `a` zählen nicht.
    pub fn conflict_for(&self, a: Action, b: &Binding) -> Option<Action> {
        Action::ALL.iter().copied().find(|&o| {
            o != a && Keymap::areas_overlap(a.area(), o.area()) && self.bindings(o).contains(b)
        })
    }

    /// Setzt die Belegung an Stelle `index` von `a` (hinter dem Ende: angehängt). Bei einer
    /// Doppelbelegung bleibt alles, wie es war. Hat `a` dieselbe Belegung schon an anderer
    /// Stelle, entfällt diese (keine doppelte Zeile).
    pub fn set(&mut self, a: Action, index: usize, b: Binding) -> SetResult {
        if let Some(o) = self.conflict_for(a, &b) {
            return SetResult::Conflict(o);
        }
        self.put(a, index, b);
        SetResult::Ok
    }

    /// Wie [`Keymap::set`], nimmt aber bei einer Doppelbelegung die Belegung der anderen
    /// Aktion weg (ersatzlos; ihre übrigen Belegungen bleiben) und setzt sie bei `a`.
    pub fn swap(&mut self, a: Action, index: usize, b: Binding) {
        for &o in Action::ALL.iter() {
            if o != a && Keymap::areas_overlap(a.area(), o.area()) {
                self.map[o.index()].retain(|x| *x != b);
            }
        }
        // Plug-in-Befehle ohne Arbeitsbereich gelten überall und stören jeden Bereich; die mit
        // Arbeitsbereich nur „Überall“ und „Fläche“.
        let commands = &self.plugin_commands;
        for (id, list) in self.plugin.iter_mut() {
            if Keymap::plugin_clashes_action(commands, id, a) {
                list.retain(|x| *x != b);
            }
        }
        self.unpark_binding(&b);
        self.put(a, index, b);
    }

    /// Vermerkt eine Änderung der Belegung von `a` durch den Nutzer: Der nächste Abgleich der
    /// Plug-in-Befehle rechnet neu (M-A5: eine frei gewordene Taste erreicht einen Befehl, dessen
    /// Vorschlag an ihr scheiterte, sofort), und eine verliehene Taste bleibt bei `a` (M-A4).
    fn note_edit(&mut self, a: Action) {
        self.plugin_seen.clear();
        if self.lent_state(a) && !self.bindings(a).is_empty() && !self.lent_owed.contains(&a) {
            self.lent_owed.push(a);
        }
    }

    fn put(&mut self, a: Action, index: usize, b: Binding) {
        self.note_edit(a);
        put_in(&mut self.map[a.index()], index, b);
    }

    /// Nimmt die Belegung an Stelle `index` von `a` weg (gibt es sie nicht: nichts). Ohne
    /// Belegung bleibt die Aktion in der Liste, löst aber nichts aus.
    pub fn remove(&mut self, a: Action, index: usize) {
        self.note_edit(a);
        let list = &mut self.map[a.index()];
        if index < list.len() {
            list.remove(index);
        }
    }

    /// Eine Aktion auf ihre Voreinstellung. Gehört eine davon inzwischen einer anderen Aktion
    /// (im Bereich störend), verliert diese sie (wie bei [`Keymap::swap`]), damit keine Taste
    /// zweimal belegt ist; zurückgegeben wird, was wem weggenommen wurde.
    pub fn reset(&mut self, a: Action) -> Vec<(Binding, Action)> {
        let mut taken = Vec::new();
        for b in a.default_bindings() {
            while let Some(o) = self.conflict_for(a, b) {
                self.map[o.index()].retain(|x| x != b);
                taken.push((*b, o));
            }
            // Plug-in-Befehle verlieren sie ebenso (wen, steht in [`Keymap::conflicts`]).
            let commands = &self.plugin_commands;
            for (id, list) in self.plugin.iter_mut() {
                if Keymap::plugin_clashes_action(commands, id, a) {
                    list.retain(|x| x != b);
                }
            }
            self.unpark_binding(b);
        }
        self.map[a.index()] = a.default_bindings().to_vec();
        self.plugin_seen.clear();
        taken
    }

    /// Alle Aktionen auf die Voreinstellung, alle Plug-in-Befehle auf ihren Vorschlag (gespeicherte
    /// Belegungen nicht angemeldeter Befehle entfallen).
    pub fn reset_all(&mut self) {
        let list: Vec<(String, Option<Binding>, Option<String>)> = self
            .plugin_commands
            .iter()
            .map(|(id, s)| (id.clone(), s.suggested, s.scope.clone()))
            .collect();
        let seen = std::mem::take(&mut self.plugin_seen);
        *self = Keymap::defaults();
        self.plugin_seen = seen;
        self.set_plugin_commands_scoped(&list);
    }

    // ---- Plug-in-Befehle -----------------------------------------------------------------------

    /// Ist `id` die volle Id eines Plug-in-Befehls (`<plug-in>.<befehl>`, mindestens zwei Punkte;
    /// eingebaute Ids wie „datei.neu“ haben einen)?
    pub fn is_plugin_id(id: &str) -> bool {
        id.matches('.').count() >= 2
    }

    /// Hinweistext, wenn `b` für einen Plug-in-Befehl nicht in Frage kommt: nur Tasten, und keine,
    /// die eine Ansicht fest braucht (Tab, Pfeile an der Verlaufsleiste; Eingabe und Entf nur bei
    /// Befehlen ohne Arbeitsbereich, die auch in der Skizze gelten). `scoped`: der Befehl gehört
    /// zu einem Plug-in-Arbeitsbereich (dort ist nie eine Skizze offen). `None`: in Ordnung.
    pub fn plugin_fixed_text(b: &Binding, scoped: bool) -> Option<String> {
        let Binding::Key(c) = b else {
            return Some(planora_i18n::tr!(
                "keymap-plugin-keys-only",
                binding = text::binding_text(b)
            ));
        };
        let plain = !c.ctrl && !c.alt;
        let place = match c.key {
            egui::Key::Enter | egui::Key::Delete if !scoped => {
                planora_i18n::tr!("keymap-fixed-sketch")
            }
            egui::Key::Tab if plain => planora_i18n::tr!("keymap-fixed-tab"),
            egui::Key::ArrowLeft | egui::Key::ArrowRight if plain && !c.shift => {
                planora_i18n::tr!("keymap-fixed-history-bar")
            }
            _ => return None,
        };
        Some(planora_i18n::tr!(
            "keymap-fixed",
            key = text::key_name(c.key),
            place = place
        ))
    }

    /// Das vorgeschlagene Kürzel eines Plug-ins (Text wie in der Konfiguration, gelesen wie dort).
    /// Nicht lesbar, keine Taste oder fest belegt (`scoped` wie bei
    /// [`Keymap::plugin_fixed_text`]): `None` und ein Eintrag im Protokoll, nie ein Fehler für das
    /// Plug-in.
    pub fn suggested_binding(text: &str, scoped: bool) -> Option<Binding> {
        match text::parse_binding(text) {
            Some(b) if Keymap::plugin_fixed_text(&b, scoped).is_none() => Some(b),
            _ => {
                crate::diag::info("Plug-in shortcut ignored: not usable as a key");
                None
            }
        }
    }

    /// Die Belegungen des Befehls `id` (leer, wenn nichts gespeichert und nichts vorgeschlagen).
    pub fn plugin_bindings(&self, id: &str) -> &[Binding] {
        self.plugin.get(id).map_or(&[], Vec::as_slice)
    }

    /// Meldet ein Plug-in gerade den Befehl `id` an?
    pub fn is_plugin_registered(&self, id: &str) -> bool {
        self.plugin_commands.contains_key(id)
    }

    /// Alle Befehle mit Belegung oder Anmeldung (volle Ids, sortiert).
    pub fn plugin_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .plugin
            .keys()
            .chain(self.plugin_commands.keys())
            .cloned()
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Hat `id` genau die Belegung, die ohne gespeicherte Abweichung gälte?
    pub fn plugin_is_default(&self, id: &str) -> bool {
        match self.plugin_commands.get(id) {
            Some(s) => self.plugin_bindings(id) == s.initial.as_slice(),
            None => self.plugin_bindings(id).is_empty(),
        }
    }

    /// Weicht irgendein Plug-in-Befehl von seiner Vorgabe ab (auch nicht angemeldete mit
    /// gespeicherter Belegung)?
    pub fn plugin_any_changed(&self) -> bool {
        self.plugin_ids()
            .iter()
            .any(|id| !self.plugin_is_default(id) || !self.is_plugin_registered(id))
    }

    /// Die Befehle (volle Ids), die `b` tragen, außer `except`.
    pub fn plugin_owners(&self, b: &Binding, except: Option<&str>) -> Vec<String> {
        self.plugin
            .iter()
            .filter(|(id, list)| Some(id.as_str()) != except && list.contains(b))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Der Arbeitsbereich (`"<plug-in>/<arbeitsbereich>"`) des angemeldeten Befehls `id`; `None`
    /// für einen Befehl ohne Arbeitsbereich und für einen nicht angemeldeten (er gilt dann überall,
    /// stört also im Zweifel).
    pub fn plugin_scope(&self, id: &str) -> Option<&str> {
        self.plugin_commands
            .get(id)
            .and_then(|s| s.scope.as_deref())
    }

    /// Stören sich Befehle der Arbeitsbereiche `a` und `b`? Ja, wenn einer überall gilt oder beide
    /// denselben Arbeitsbereich haben.
    fn scopes_clash(a: Option<&str>, b: Option<&str>) -> bool {
        a.is_none() || b.is_none() || a == b
    }

    /// Stört der Befehl `id` die Aktion `a`? Ein Befehl ohne Arbeitsbereich stört jeden Bereich,
    /// einer mit Arbeitsbereich nur „Überall“ und „Fläche“ (Modell, Skizze und Zeichnung gibt es
    /// dort nicht).
    fn plugin_clashes_action(commands: &BTreeMap<String, PluginSlot>, id: &str, a: Action) -> bool {
        // Ein nicht angemeldeter Befehl (nur gespeicherte Belegung) behält sie: sein Arbeitsbereich
        // ist unbekannt, die Anmeldung löst Doppelbelegungen.
        match commands.get(id) {
            None => false,
            Some(s) => s.scope.is_none() || matches!(a.area(), Area::All | Area::Canvas),
        }
    }

    /// Alle, denen `b` schon gehört und die stören, wenn `who` es bekäme (erst Aktionen, dann
    /// Befehle); die eigenen Belegungen von `who` zählen nicht. Befehle ohne Arbeitsbereich gelten
    /// überall und stören daher jede Aktion; einer mit Arbeitsbereich stört nur „Überall“,
    /// „Fläche“, Befehle ohne Arbeitsbereich und Befehle desselben Arbeitsbereichs, nie Modell,
    /// Skizze und Zeichnung.
    pub fn conflicts(&self, who: &Target, b: &Binding) -> Vec<Target> {
        let (own, own_scope) = match who {
            Target::Builtin(_) => (None, None),
            Target::Plugin(id) => (Some(id.as_str()), self.plugin_scope(id)),
        };
        let actions = Action::ALL.iter().copied().filter(|&o| {
            if !self.bindings(o).contains(b) {
                return false;
            }
            match who {
                Target::Builtin(a) => o != *a && Keymap::areas_overlap(a.area(), o.area()),
                Target::Plugin(_) => {
                    own_scope.is_none() || matches!(o.area(), Area::All | Area::Canvas)
                }
            }
        });
        let plugins = self
            .plugin
            .iter()
            .filter(|(id, list)| Some(id.as_str()) != own && list.contains(b))
            .filter(|(id, _)| match who {
                Target::Builtin(a) => Keymap::plugin_clashes_action(&self.plugin_commands, id, *a),
                Target::Plugin(_) => Keymap::scopes_clash(own_scope, self.plugin_scope(id)),
            })
            .map(|(id, _)| id.clone());
        actions
            .map(Target::Builtin)
            .chain(plugins.map(Target::Plugin))
            .collect()
    }

    /// Wem `b` schon gehört und stört, wenn `who` es bekäme (der erste aus [`Keymap::conflicts`]).
    pub fn conflict_target(&self, who: &Target, b: &Binding) -> Option<Target> {
        self.conflicts(who, b).into_iter().next()
    }

    /// Setzt die Belegung an Stelle `index` des Befehls `id`; bei einer Doppelbelegung bleibt alles,
    /// wie es war, und der Besitzer wird zurückgegeben.
    pub fn set_plugin(&mut self, id: &str, index: usize, b: Binding) -> Result<(), Target> {
        if let Some(o) = self.conflict_target(&Target::Plugin(id.to_string()), &b) {
            return Err(o);
        }
        // Wer die Belegung eines Befehls ändert, entscheidet neu: was ruhte, entfällt.
        self.plugin_parked.remove(id);
        put_in(self.plugin.entry(id.to_string()).or_default(), index, b);
        Ok(())
    }

    /// Wie [`Keymap::swap`] für beide Arten: nimmt bei einer Doppelbelegung dem Besitzer die
    /// Belegung weg und setzt sie bei `who`.
    pub fn swap_target(&mut self, who: &Target, index: usize, b: Binding) {
        match who {
            Target::Builtin(a) => self.swap(*a, index, b),
            Target::Plugin(id) => {
                // Nur wer sich mit `id` stört, verliert die Taste (Arbeitsbereiche teilen sie).
                for o in self.conflicts(who, &b) {
                    match o {
                        Target::Builtin(a) => self.map[a.index()].retain(|x| *x != b),
                        Target::Plugin(p) => {
                            if let Some(list) = self.plugin.get_mut(&p) {
                                list.retain(|x| *x != b);
                            }
                        }
                    }
                }
                self.unpark_binding(&b);
                self.plugin_parked.remove(id);
                put_in(self.plugin.entry(id.clone()).or_default(), index, b);
            }
        }
    }

    /// Nimmt die Belegung an Stelle `index` des Befehls `id` weg; er bleibt mit „ohne Belegung“
    /// gespeichert.
    pub fn remove_plugin(&mut self, id: &str, index: usize) {
        self.plugin_parked.remove(id);
        let list = self.plugin.entry(id.to_string()).or_default();
        if index < list.len() {
            list.remove(index);
        }
        // Ausdrücklich geleert: auch nicht angenommene Rohtexte entfallen (es bleibt „leer“).
        if list.is_empty() {
            self.plugin_rejected.remove(id);
        }
    }

    /// Der Befehl `id` auf seinen Vorschlag (keiner: ohne Belegung). Gehört der Vorschlag inzwischen
    /// einem anderen Ziel, verliert dieses ihn; zurückgegeben wird, was wem weggenommen wurde.
    pub fn reset_plugin(&mut self, id: &str) -> Vec<(Binding, Target)> {
        let want: Vec<Binding> = self
            .plugin_commands
            .get(id)
            .and_then(|s| s.suggested)
            .into_iter()
            .collect();
        let who = Target::Plugin(id.to_string());
        let mut taken = Vec::new();
        for b in &want {
            while let Some(o) = self.conflict_target(&who, b) {
                match &o {
                    Target::Builtin(a) => self.map[a.index()].retain(|x| x != b),
                    Target::Plugin(p) => {
                        if let Some(list) = self.plugin.get_mut(p) {
                            list.retain(|x| x != b);
                        }
                    }
                }
                taken.push((*b, o));
            }
            self.unpark_binding(b);
        }
        self.plugin_parked.remove(id);
        // Zurücksetzen verwirft auch, was beim Laden nicht angenommen wurde.
        self.plugin_rejected.remove(id);
        let initial_empty = self
            .plugin_commands
            .get(id)
            .is_none_or(|s| s.initial.is_empty());
        if want.is_empty() && initial_empty {
            self.plugin.remove(id);
        } else {
            self.plugin.insert(id.to_string(), want);
        }
        taken
    }

    /// Meldet die Befehle der laufenden Plug-ins (volle Id, vorgeschlagene Belegung; schon
    /// gelesen, siehe [`Keymap::suggested_binding`]); nur diese lösen etwas aus. Gespeicherte
    /// Belegungen bleiben unberührt; ein Vorschlag gilt nur für einen Befehl ohne gespeicherten
    /// Eintrag und nur, wenn weder eine Aktion noch ein anderer Befehl die Taste hat. Alle Befehle
    /// gelten überall; mit Arbeitsbereich: [`Keymap::set_plugin_commands_scoped`].
    pub fn set_plugin_commands(&mut self, cmds: &[(String, Option<Binding>)]) {
        let list: Vec<(String, Option<Binding>, Option<String>)> =
            cmds.iter().map(|(id, b)| (id.clone(), *b, None)).collect();
        self.set_plugin_commands_scoped(&list);
    }

    /// Wie [`Keymap::set_plugin_commands`]; die dritte Stelle ist der Arbeitsbereich
    /// (`"<plug-in>/<arbeitsbereich>"`), in dem der Befehl allein gilt. Befehle verschiedener
    /// Arbeitsbereiche dürfen dieselbe Taste vorschlagen und bekommen; ein Vorschlag, der mit einer
    /// Aktion oder einem zugleich gültigen Befehl stört, entfällt.
    pub fn set_plugin_commands_scoped(
        &mut self,
        cmds: &[(String, Option<Binding>, Option<String>)],
    ) {
        let mut sorted = cmds.to_vec();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        self.plugin_commands.clear();
        // Erst alle anmelden (bei der Prüfung der Vorschläge zählt der Arbeitsbereich), dann die
        // Vorschläge der Reihe nach vergeben.
        for (id, _, scope) in &sorted {
            self.plugin_commands.insert(
                id.clone(),
                PluginSlot {
                    suggested: None,
                    initial: Vec::new(),
                    scope: scope.clone(),
                },
            );
        }
        self.resolve_stored();
        for (id, suggested, _) in sorted {
            let scoped = self.plugin_scope(&id).is_some();
            let suggested = suggested.filter(|b| Keymap::plugin_fixed_text(b, scoped).is_none());
            let free = suggested.filter(|b| {
                self.conflict_target(&Target::Plugin(id.clone()), b)
                    .is_none()
            });
            let initial: Vec<Binding> = free.into_iter().collect();
            if !self.plugin.contains_key(&id) && !initial.is_empty() {
                self.plugin.insert(id.clone(), initial.clone());
            }
            if let Some(slot) = self.plugin_commands.get_mut(&id) {
                slot.suggested = suggested;
                slot.initial = initial;
            }
        }
    }

    /// Löst gespeicherte Belegungen der angemeldeten Befehle, die sich jetzt (mit bekanntem
    /// Arbeitsbereich) stören: eine Aktion, die sie hat, behält sie; unter angemeldeten Befehlen
    /// der mit der kleineren Id. Ebenso gelten Eingabe und Entf bei Befehlen ohne Arbeitsbereich
    /// nicht ([`Keymap::plugin_fixed_text`]). Die Belegung des Verlierers ruht nur
    /// (`plugin_parked`): Sie bleibt in der Konfiguration, gilt wieder, sobald der Grund wegfällt
    /// (etwa das andere Plug-in entfernt ist), und wird bis dahin als Hinweis gemeldet
    /// ([`Keymap::parked_notes`]).
    fn resolve_stored(&mut self) {
        // Erst gilt wieder alles Gespeicherte, auch was zuletzt ruhte; dann wird neu gelöst.
        for (id, p) in std::mem::take(&mut self.plugin_parked) {
            self.plugin.insert(id, p.stored);
        }
        // Geliehene Voreinstellungen gehen zurück (hat der Nutzer die Aktion inzwischen selbst
        // geändert, entfällt die Leihe).
        let mut lent = std::mem::take(&mut self.plugin_lent);
        let owed = std::mem::take(&mut self.lent_owed);
        for (a, b, _) in &lent {
            if self.lent_state_with(*a, &lent) {
                self.map[a.index()] = a.default_bindings().to_vec();
            } else if owed.contains(a) && !self.map[a.index()].contains(b) {
                // Der Nutzer hat die Aktion geändert: Die verliehene Taste kehrt an ihre Stelle
                // zurück (M-A4).
                let at = a.default_bindings().iter().position(|x| x == b);
                let list = &mut self.map[a.index()];
                list.insert(at.unwrap_or(0).min(list.len()), *b);
            }
        }
        lent.clear();
        let ids: Vec<String> = self.plugin_commands.keys().cloned().collect();
        for id in ids {
            let who = Target::Plugin(id.clone());
            let scoped = self.plugin_scope(&id).is_some();
            let list = self.plugin.get(&id).cloned().unwrap_or_default();
            let mut keep = Vec::new();
            let mut dropped = Vec::new();
            for b in &list {
                if let Some(reason) = Keymap::plugin_fixed_text(b, scoped) {
                    crate::diag::info(&format!(
                        "Plug-in key binding {} of command {id} inactive: fixed key ({reason})",
                        text::stored_text(b)
                    ));
                    dropped.push((*b, ParkReason::Fixed(reason)));
                    continue;
                }
                // Eine gespeicherte Belegung geht der unveränderten Voreinstellung einer Aktion der
                // Fläche vor, solange der Befehl angemeldet ist (nur in der Laufzeit-Belegung).
                // Ebenso dem Einpassen in Modell, Skizze und Zeichnung: Sie haben F6 erst seit
                // TP 8 E2 und dev.10 (wie die Fläche); ein schon gespeichertes F6 eines Befehls sollen sie nicht verdrängen.
                // Und der Bohrung: Sie hat H erst seit TP 11.
                for o in self.conflicts(&who, b) {
                    if let Target::Builtin(a) = o
                        && (a.area() == Area::Canvas
                            || matches!(
                                a,
                                Action::ViewFit
                                    | Action::SketchFit
                                    | Action::DrawingFit
                                    | Action::Hole
                            ))
                        && self.is_default(a)
                        && a.default_bindings().contains(b)
                    {
                        self.map[a.index()].retain(|x| x != b);
                        self.plugin_lent.push((a, *b, id.clone()));
                    }
                }
                let winner = self.conflicts(&who, b).into_iter().find(|o| match o {
                    Target::Builtin(_) => true,
                    Target::Plugin(p) => *p < id && self.plugin_commands.contains_key(p),
                });
                if let Some(o) = winner {
                    let other = match &o {
                        Target::Builtin(a) => a.id().to_string(),
                        Target::Plugin(p) => p.clone(),
                    };
                    crate::diag::info(&format!(
                        "Plug-in key binding {} of command {id} inactive: taken by {other}",
                        text::stored_text(b)
                    ));
                    dropped.push((*b, ParkReason::Taken(o)));
                    continue;
                }
                keep.push(*b);
            }
            if !dropped.is_empty() {
                self.plugin.insert(id.clone(), keep);
                self.plugin_parked.insert(
                    id,
                    Parked {
                        stored: list,
                        dropped,
                    },
                );
            }
        }
    }

    /// Nimmt `b` aus den ruhenden Belegungen aller Befehle (eine Aktion oder ein Befehl hat sie
    /// ausdrücklich bekommen; sie soll später nicht zurückkehren).
    fn unpark_binding(&mut self, b: &Binding) {
        for p in self.plugin_parked.values_mut() {
            p.stored.retain(|x| x != b);
            p.dropped.retain(|(x, _)| x != b);
        }
        self.plugin_parked.retain(|_, p| !p.dropped.is_empty());
    }

    /// Hinweise auf gespeicherte Belegungen, die gerade ruhen (Taste und Befehl, dazu wer die
    /// Taste hat oder warum sie fest ist); für die Einstellungen wie die Hinweise vom Laden.
    /// Befehle heißen hier nach ihrer Id; [`Keymap::parked_notes_with`] nennt ihren Anzeigenamen.
    pub fn parked_notes(&self) -> Vec<String> {
        self.parked_notes_with(str::to_string)
    }

    /// Wie [`Keymap::parked_notes`]; `label` liefert den Anzeigenamen eines Plug-in-Befehls zu
    /// seiner vollen Id (die Keymap kennt nur die Ids).
    pub fn parked_notes_with(&self, label: impl Fn(&str) -> String) -> Vec<String> {
        let label = &label;
        let mut notes: Vec<String> = self
            .plugin_parked
            .iter()
            .flat_map(|(id, p)| {
                p.dropped.iter().map(move |(b, why)| match why {
                    ParkReason::Taken(o) => {
                        let other = match o {
                            Target::Builtin(a) => a.label(),
                            Target::Plugin(p) => label(p),
                        };
                        planora_i18n::tr!(
                            "keymap-note-plugin-inactive",
                            binding = text::binding_text(b),
                            action = label(id),
                            other = other
                        )
                    }
                    ParkReason::Fixed(reason) => planora_i18n::tr!(
                        "keymap-note-plugin-inactive-fixed",
                        binding = text::binding_text(b),
                        action = label(id),
                        reason = reason.as_str()
                    ),
                })
            })
            .collect();
        // Voreinstellungen, die ein angemeldeter Befehl den Aktionen der Fläche abnimmt: nur zur
        // Laufzeit (die Datei bleibt), ohne das Plug-in gilt die Taste wieder für die Aktion.
        // Sie stehen vor den Vorschlägen, die es viele geben kann: Die Liste wird unten gekürzt.
        notes.extend(self.plugin_lent.iter().map(|(a, b, id)| {
            planora_i18n::tr!(
                "keymap-note-default-lent",
                binding = text::binding_text(b),
                action = a.label(),
                other = label(id)
            )
        }));
        // Vorgeschlagene Tasten, die schon vergeben waren; hat der Nutzer über den Befehl selbst
        // entschieden (eigener Eintrag, auch „ohne Belegung“), gibt es nichts zu melden.
        for (id, slot) in &self.plugin_commands {
            if self.plugin.contains_key(id) {
                continue;
            }
            let Some(b) = &slot.suggested else { continue };
            if let Some(o) = self.conflict_target(&Target::Plugin(id.clone()), b) {
                notes.push(planora_i18n::tr!(
                    "keymap-note-suggestion-taken",
                    binding = text::binding_text(b),
                    action = label(id),
                    other = match &o {
                        Target::Builtin(a) => a.label(),
                        Target::Plugin(p) => label(p),
                    }
                ));
            }
        }
        cap_notes(&mut notes);
        notes
    }

    /// Wie [`Keymap::set_plugin_commands_scoped`] mit den Rohtexten der Plug-ins, aber nur, wenn
    /// sich die Liste seit dem letzten Aufruf geändert hat (je Bild aufrufbar). `true`: es wurde
    /// gerechnet.
    pub fn sync_plugin_commands(&mut self, cmds: &[PluginSeen]) -> bool {
        if self.plugin_seen == cmds {
            return false;
        }
        self.plugin_seen = cmds.to_vec();
        let list: Vec<(String, Option<Binding>, Option<String>)> = cmds
            .iter()
            .map(|(id, s, w)| {
                (
                    id.clone(),
                    s.as_deref()
                        .and_then(|t| Keymap::suggested_binding(t, w.is_some())),
                    w.clone(),
                )
            })
            .collect();
        self.set_plugin_commands_scoped(&list);
        true
    }

    /// Die Tasten der angemeldeten Plug-in-Befehle, die im Arbeitsbereich `scope`
    /// (`"<plug-in>/<arbeitsbereich>"`; `None`: außerhalb eines Plug-in-Arbeitsbereichs) gelten:
    /// die ohne Arbeitsbereich und die mit genau diesem (volle Id, Taste).
    pub fn plugin_chords(&self, scope: Option<&str>) -> Vec<(String, KeyChord)> {
        self.plugin_commands
            .iter()
            .filter(|(_, s)| s.scope.is_none() || s.scope.as_deref() == scope)
            .flat_map(|(id, _)| {
                self.plugin_bindings(id)
                    .iter()
                    .filter_map(move |b| match b {
                        Binding::Key(c) => Some((id.clone(), *c)),
                        Binding::Mouse(_) | Binding::Modifier(_) => None,
                    })
            })
            .collect()
    }

    /// Das Ziel einer Taste im Bereich `area` und Arbeitsbereich `scope`: erst die Aktionen
    /// ([`Keymap::action_for_key`]), dann die angemeldeten Plug-in-Befehle, die dort gelten
    /// ([`Keymap::plugin_chords`]).
    pub fn target_for_key(
        &self,
        area: Area,
        scope: Option<&str>,
        chord: &KeyChord,
    ) -> Option<Target> {
        self.action_for_key(area, chord)
            .map(Target::Builtin)
            .or_else(|| {
                self.plugin_chords(scope)
                    .into_iter()
                    .find(|(_, c)| c == chord)
                    .map(|(id, _)| Target::Plugin(id))
            })
    }

    /// Löst `chord` (genau diese Umschalttasten) die Aktion `a` aus?
    pub fn matches_key(&self, a: Action, chord: &KeyChord) -> bool {
        self.bindings(a).contains(&Binding::Key(*chord))
    }

    /// Die Aktion zu einer Taste im Bereich `area`: erst die des Bereichs, dann die von
    /// „Überall“.
    pub fn action_for_key(&self, area: Area, chord: &KeyChord) -> Option<Action> {
        let find = |want: Area| {
            Action::ALL
                .iter()
                .copied()
                .find(|&a| a.area() == want && self.matches_key(a, chord))
        };
        if area == Area::All {
            find(Area::All)
        } else {
            find(area).or_else(|| find(Area::All))
        }
    }

    /// Baut die Belegung aus den Abweichungen der Konfiguration (Id → Texte). Was nicht passt,
    /// wird übergangen und als kurzer Hinweis gemeldet: unbekannte Aktion, ungültige Belegung,
    /// Doppelbelegung in der Datei. Bei einer Doppelbelegung gewinnt die Aktion, die in der
    /// Tabelle zuerst steht; eine Belegung aus der Datei geht immer der Voreinstellung einer
    /// anderen Aktion vor (die Voreinstellung entfällt dann). Bleibt von einem nicht leeren
    /// Eintrag nichts Brauchbares, gilt die Voreinstellung; eine leere Liste heißt „ohne
    /// Belegung“.
    pub fn from_overrides(overrides: &BTreeMap<String, Vec<String>>) -> (Keymap, Vec<String>) {
        let mut notes = Vec::new();
        let mut wanted: Vec<Option<(Vec<Binding>, bool)>> = vec![None; Action::ALL.len()];
        // Ids von Plug-in-Befehlen: werden erst nach den Aktionen gelesen (die Aktion gewinnt).
        let mut plugin_entries: Vec<(&String, &Vec<String>)> = Vec::new();
        for (id, texts) in overrides {
            let Some(a) = Action::from_id(id) else {
                if Keymap::is_plugin_id(id) {
                    plugin_entries.push((id, texts));
                } else {
                    notes.push(planora_i18n::tr!("keymap-note-unknown-action", id = id));
                }
                continue;
            };
            let mut list = Vec::new();
            for t in texts {
                match text::parse_binding(t) {
                    Some(b) if Keymap::unsupported_text(a, &b).is_some() => {
                        notes.push(Keymap::unsupported_text(a, &b).unwrap_or_default())
                    }
                    Some(b) if Keymap::fixed_key_text(a, &b).is_some() => {
                        notes.push(planora_i18n::tr!(
                            "keymap-note-fixed",
                            binding = t,
                            action = a.label(),
                            reason = Keymap::fixed_key_text(a, &b).unwrap_or_default()
                        ))
                    }
                    Some(b) => list.push(b),
                    None => notes.push(planora_i18n::tr!(
                        "keymap-note-invalid",
                        binding = t,
                        action = a.label()
                    )),
                }
            }
            // Nur Ungültiges: als fehlte der Eintrag.
            if texts.is_empty() || !list.is_empty() {
                wanted[a.index()] = Some((list, texts.is_empty()));
            }
        }
        let mut km = Keymap::empty();
        let mut from_file = vec![false; Action::ALL.len()];
        // Zuerst die Belegungen aus der Datei, in der Reihenfolge der Tabelle.
        for &a in Action::ALL {
            let Some((list, explicit_empty)) = &wanted[a.index()] else {
                continue;
            };
            for b in list {
                if let Some(o) = km.conflict_for(a, b) {
                    notes.push(planora_i18n::tr!(
                        "keymap-note-taken",
                        binding = text::binding_text(b),
                        action = a.label(),
                        other = o.label()
                    ));
                } else if !km.map[a.index()].contains(b) {
                    // Zweimal dieselbe Belegung bei einer Aktion schadet nicht: still einmal.
                    km.map[a.index()].push(*b);
                }
            }
            from_file[a.index()] = *explicit_empty || !km.map[a.index()].is_empty();
        }
        // Dann die Voreinstellung der übrigen Aktionen, soweit die Datei sie nicht vergeben hat.
        for &a in Action::ALL {
            if from_file[a.index()] {
                continue;
            }
            for b in a.default_bindings() {
                match km.conflict_for(a, b) {
                    Some(o) => notes.push(planora_i18n::tr!(
                        "keymap-note-default-lost",
                        binding = text::binding_text(b),
                        action = a.label(),
                        other = o.label()
                    )),
                    None => km.map[a.index()].push(*b),
                }
            }
        }
        // Zuletzt die Plug-in-Befehle: Eine Taste, die eine Aktion von „Überall“ oder „Fläche“ hat
        // (auch ihre Voreinstellung), behält die Aktion; der Befehl verliert sie mit Hinweis. Ob
        // sie mit Aktionen eines Bereichs oder anderen Befehlen stört, hängt vom Arbeitsbereich
        // des Befehls ab, den erst die Anmeldung kennt: dort wird es gelöst
        // ([`Keymap::set_plugin_commands_scoped`]).
        for (id, texts) in plugin_entries {
            let mut list: Vec<Binding> = Vec::new();
            // Nicht angenommene Texte bleiben roh stehen ([`Keymap::plugin_rejected`]).
            let mut rejected: Vec<String> = Vec::new();
            for t in texts {
                let Some(b) = text::parse_binding(t) else {
                    notes.push(planora_i18n::tr!(
                        "keymap-note-invalid",
                        binding = t,
                        action = id
                    ));
                    rejected.push(t.clone());
                    continue;
                };
                // Ob Eingabe und Entf gehen, hängt vom Arbeitsbereich ab, den erst die Anmeldung
                // kennt ([`Keymap::resolve_stored`]); hier fallen nur die immer festen Tasten weg.
                if let Some(reason) = Keymap::plugin_fixed_text(&b, true) {
                    notes.push(planora_i18n::tr!(
                        "keymap-note-fixed",
                        binding = t,
                        action = id,
                        reason = reason
                    ));
                    rejected.push(t.clone());
                    continue;
                }
                let definite = Action::ALL.iter().copied().find(|&o| {
                    matches!(o.area(), Area::All | Area::Canvas) && km.bindings(o).contains(&b)
                });
                if let Some(o) = definite {
                    if o.area() == Area::Canvas && !from_file[o.index()] {
                        // Nur die Voreinstellung der Aktion: Der Befehl behält die Belegung; ob
                        // er sie bekommt, entscheidet die Anmeldung ([`Keymap::resolve_stored`]).
                    } else {
                        notes.push(planora_i18n::tr!(
                            "keymap-note-taken",
                            binding = text::binding_text(&b),
                            action = id,
                            other = o.label()
                        ));
                        rejected.push(t.clone());
                        continue;
                    }
                }
                if !list.contains(&b) {
                    list.push(b);
                    km.plugin.insert(id.clone(), list.clone());
                }
            }
            // Leere Liste: ausdrücklich ohne Belegung; nur Unbrauchbares: als fehlte der Eintrag.
            if texts.is_empty() {
                km.plugin.insert(id.clone(), Vec::new());
            }
            if !rejected.is_empty() {
                km.plugin_rejected.insert(id.clone(), rejected);
            }
        }
        cap_notes(&mut notes);
        (km, notes)
    }

    /// Hinweistext, wenn `b` für `a` nicht auswertbar ist: „Umschalttaste allein“ gibt es nur bei
    /// den Aktionen, die sie auswerten ([`Action::accepts_modifier`]), einen Doppelklick nur bei
    /// den Ansichtsbefehlen ([`Action::accepts_double_click`]). `None`: in Ordnung.
    pub fn unsupported_text(a: Action, b: &Binding) -> Option<String> {
        match b {
            Binding::Modifier(_) if !a.accepts_modifier() => Some(planora_i18n::tr!(
                "keymap-modifier-unsupported",
                binding = text::binding_text(b),
                action = a.label()
            )),
            // Links wählt, rechts öffnet das Kontextmenü der Ansicht: nur die Mitte.
            Binding::Mouse(Gesture::DoubleClick { button, .. })
                if *button != MouseButton::Middle =>
            {
                Some(planora_i18n::tr!(
                    "keymap-double-click-middle-only",
                    binding = text::binding_text(b)
                ))
            }
            Binding::Mouse(Gesture::DoubleClick { .. }) if !a.accepts_double_click() => {
                Some(planora_i18n::tr!(
                    "keymap-double-click-unsupported",
                    binding = text::binding_text(b),
                    action = a.label()
                ))
            }
            _ => None,
        }
    }

    /// Ist `b` für `a` eine Taste, die eine Ansicht fest braucht (Eingabe und Entf in der Skizze,
    /// Entf in der Zeichnung, Tab zum Wechseln des Fokus, Pfeil links/rechts an der
    /// Verlaufsleiste für Aktionen des Modells)? Dann der Hinweis „„Entf“ ist in der Skizze fest
    /// belegt.“; solche Tasten ließen sich sonst belegen, würden aber vom Verteiler verschluckt.
    pub fn fixed_key_text(a: Action, b: &Binding) -> Option<String> {
        let Binding::Key(c) = b else {
            return None;
        };
        let name = text::key_name(c.key);
        let plain = !c.ctrl && !c.alt;
        let place = match (c.key, a.area()) {
            (egui::Key::Enter | egui::Key::Delete, Area::Sketch) => {
                planora_i18n::tr!("keymap-fixed-sketch")
            }
            (egui::Key::Delete, Area::Drawing) => planora_i18n::tr!("keymap-fixed-drawing"),
            // Die Aktion „Triadengriff wechseln“ (Skizzen 10) hat Tab von Fusion; ihr Verteiler
            // nimmt das Ziehen des Fokus selbst zurück.
            (egui::Key::Tab, _) if plain && a != Action::SketchTriadCycleHandle => {
                planora_i18n::tr!("keymap-fixed-tab")
            }
            (egui::Key::ArrowLeft | egui::Key::ArrowRight, Area::Model) if plain && !c.shift => {
                planora_i18n::tr!("keymap-fixed-history-bar")
            }
            _ => return None,
        };
        Some(planora_i18n::tr!("keymap-fixed", key = name, place = place))
    }

    /// Abweichungen von der Voreinstellung für die Konfiguration (Id → Texte); eine Aktion ohne
    /// Belegung steht dort als leere Liste.
    ///
    /// Plug-in-Befehle stehen unter ihrer vollen Id, wenn sie von dem abweichen, was ohne Eintrag
    /// gälte; die Belegungen nicht angemeldeter Befehle bleiben immer stehen.
    pub fn to_overrides(&self) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = Action::ALL
            .iter()
            .filter(|&&a| !self.is_default(a))
            .map(|&a| {
                let mut list = self.bindings(a).to_vec();
                if self.lent_owed.contains(&a) {
                    for (x, b, _) in &self.plugin_lent {
                        if *x == a && !list.contains(b) {
                            let at = a.default_bindings().iter().position(|d| d == b);
                            list.insert(at.unwrap_or(0).min(list.len()), *b);
                        }
                    }
                }
                let texts = list.iter().map(text::stored_text).collect();
                (a.id().to_string(), texts)
            })
            .collect();
        for (id, list) in &self.plugin {
            // Ruhende Belegungen bleiben gespeichert (die ganze Liste des Nutzers).
            let list = self.plugin_parked.get(id).map_or(list, |p| &p.stored);
            if self
                .plugin_commands
                .get(id)
                .is_some_and(|s| *list == s.initial)
            {
                continue;
            }
            let mut texts: Vec<String> = list.iter().map(text::stored_text).collect();
            // Ausdrücklich ohne Belegung: nur „leer“, keine Rohtexte.
            if !list.is_empty() {
                texts.extend(self.plugin_rejected.get(id).into_iter().flatten().cloned());
            }
            out.insert(id.clone(), texts);
        }
        // Befehle, von deren Einträgen nichts angenommen wurde, und solche mit Vorgabe-Belegung
        // samt nicht angenommenen Texten.
        for (id, raw) in &self.plugin_rejected {
            out.entry(id.clone()).or_insert_with(|| raw.clone());
        }
        out
    }

    /// Alle Belegungen des Plug-in-Befehls `id` als Text, mit „ / “ getrennt; ohne Belegung „–“.
    pub fn plugin_text(&self, id: &str) -> String {
        let list = self.plugin_bindings(id);
        if list.is_empty() {
            return planora_i18n::tr!("keymap-unbound-dash");
        }
        list.iter()
            .map(text::binding_text)
            .collect::<Vec<_>>()
            .join(" / ")
    }

    /// Alle Belegungen von `a` als Text, mit „ / “ getrennt; ohne Belegung „–“.
    pub fn text(&self, a: Action) -> String {
        let list = self.bindings(a);
        if list.is_empty() {
            return planora_i18n::tr!("keymap-unbound-dash");
        }
        list.iter()
            .map(text::binding_text)
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

/// Setzt `b` an Stelle `index` von `list` (hinter dem Ende: angehängt); dieselbe Belegung an
/// anderer Stelle entfällt (keine doppelte Zeile).
fn put_in(list: &mut Vec<Binding>, index: usize, b: Binding) {
    let at = if index < list.len() {
        list[index] = b;
        index
    } else {
        list.push(b);
        list.len() - 1
    };
    let mut i = 0;
    list.retain(|x| {
        let keep = i == at || *x != b;
        i += 1;
        keep
    });
}

/// Höchstens so viele Hinweise aus [`Keymap::from_overrides`]; der Rest wird nur gezählt.
pub const MAX_NOTES: usize = 20;

/// Kürzt `notes` auf [`MAX_NOTES`] und hängt „… und N weitere“ an (eine zerschossene Datei
/// soll den Abschnitt nicht mit Hunderten Zeilen füllen).
fn cap_notes(notes: &mut Vec<String>) {
    if notes.len() > MAX_NOTES {
        let more = notes.len() - MAX_NOTES;
        notes.truncate(MAX_NOTES);
        notes.push(planora_i18n::tr!("keymap-notes-more", count = more));
    }
}

/// Tastentext für Menüs, Tooltips und Hinweise: die erste Tastenbelegung von `a` („Strg+Y“ bei
/// Wiederholen, nicht beide: rechts im Menü ist nur für eine Platz, die übrigen nennen
/// Einstellungen und Übersicht). Ohne Tastenbelegung leer.
pub fn shortcut_hint(km: &Keymap, a: Action) -> String {
    km.bindings(a)
        .iter()
        .find_map(|b| match b {
            Binding::Key(c) => Some(text::chord_text(c)),
            Binding::Modifier(m) => Some(text::modifier_tap_text(*m)),
            Binding::Mouse(_) => None,
        })
        .unwrap_or_default()
}

/// Tooltip „`text` (Taste)“ mit [`shortcut_hint`]; ohne Taste nur `text`.
pub fn with_hint(km: &Keymap, a: Action, text: &str) -> String {
    match shortcut_hint(km, a) {
        k if k.is_empty() => text.to_string(),
        k => format!("{text} ({k})"),
    }
}
