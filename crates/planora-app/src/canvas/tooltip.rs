//! Tooltips auf Elementen der Zeichenfläche (Plug-ins Etappe 4, Task 7, Vertrag 0.4 `tooltip`).
//!
//! Ruht der Zeiger [`TOOLTIP_REST`] Sekunden über einem Element mit Kennung (ohne Werkzeug, ohne
//! Ziehen und ohne offenes Kontextmenü), fragt [`crate::plugin_canvas::deliver`] das Plug-in
//! einmal (Frist der Oberfläche); die Antwort steht im [`TooltipCache`] je Kennung, gebunden an
//! den Inhalt des Elements ([`fingerprint`]): Sie gilt, bis sich das Element wirklich ändert
//! (`upsert` mit anderem Inhalt, `remove`), der Arbeitsbereich wechselt oder die Umgebung wechselt
//! ([`crate::plugin_canvas::CanvasShared::clear_tooltips`]). Ein `upsert` mit gleichem Inhalt
//! (ein Plug-in, das bei jeder Änderung alles neu schreibt) behält sie: kein neues Warten, kein
//! leeres Bild. Was das Plug-in außer dem Element für den Text bedenkt, sieht das Programm nicht;
//! ändert sich nur das, bleibt die Antwort stehen. Gezeichnet wird nur aus dem Speicher: im Bild
//! wartet nichts auf das Plug-in.

use super::registry::WsRef;
use egui::Pos2;
use planora_plugin_api::draw::{Element, Writer};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Der Fingerabdruck des Inhalts eines Elements samt Ebene: der Hash seiner Bytes im Byteformat
/// (bitgenau, auch -0.0 gegen 0.0).
pub fn fingerprint(layer: &str, e: &Element) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    layer.hash(&mut h);
    Writer::from(std::slice::from_ref(e)).finish().hash(&mut h);
    h.finish()
}

/// So lange (Sekunden) muss der Zeiger über dem Element ruhen, bevor der Tooltip erscheint.
pub const TOOLTIP_REST: f64 = 0.5;

/// Die Antworten des Plug-ins je (Arbeitsbereich, Kennung) mit dem [`fingerprint`] des Elements
/// beim Fragen; `None` heißt: das Plug-in hat keinen Tooltip (oder ist ausgefallen) – auch das
/// wird nicht erneut gefragt.
#[derive(Default, Debug)]
pub struct TooltipCache {
    answers: HashMap<(WsRef, u64), (Option<String>, u64)>,
}

impl TooltipCache {
    /// Die gemerkte Antwort: `None` noch nicht gefragt, `Some(None)` kein Tooltip.
    pub fn peek(&self, w: WsRef, id: u64) -> Option<&Option<String>> {
        self.answers.get(&(w, id)).map(|(a, _)| a)
    }

    /// Merkt die Antwort auf die Frage nach `id`, gegeben für das Element mit dem Fingerabdruck
    /// `print`.
    pub fn insert(&mut self, w: WsRef, id: u64, answer: Option<String>, print: u64) {
        self.answers.insert((w, id), (answer, print));
    }

    /// Leert die Einträge von `ids` (nach `remove`, aus `CanvasCall`).
    pub fn forget(&mut self, w: WsRef, ids: &[u64]) {
        for id in ids {
            self.answers.remove(&(w, *id));
        }
    }

    /// Nach `upsert` der Elemente `els` in die Ebene `layer`: leert nur die Einträge, deren
    /// Element sich wirklich geändert hat (anderer [`fingerprint`]).
    pub fn forget_changed(&mut self, w: WsRef, layer: &str, els: &[Element]) {
        if self.answers.is_empty() {
            return;
        }
        for e in els {
            if let Some((_, print)) = self.answers.get(&(w, e.id))
                && *print != fingerprint(layer, e)
            {
                self.answers.remove(&(w, e.id));
            }
        }
    }

    /// Leert alles eines Bereichs (Bereichswechsel, `clear-layer`).
    pub fn forget_workspace(&mut self, w: WsRef) {
        self.answers.retain(|(o, _), _| *o != w);
    }

    /// Leert alles (Umgebung wechselt, Task 11).
    pub fn clear(&mut self) {
        self.answers.clear();
    }
}

/// Wie lange der Zeiger schon über demselben Element ruht.
#[derive(Default, Debug, Clone)]
pub struct Rest {
    /// Zeigerort und Element beim Beginn der Ruhe.
    at: Option<(Pos2, u64)>,
    /// Zeit (Sekunden seit Programmstart) des Beginns.
    since: f64,
    /// Das Element, dessen Tooltip im letzten Bild zu sehen war ([`Rest::shown`]).
    shown: Option<u64>,
}

/// Der Stand der Ruhe nach einem Bild.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RestState {
    /// Kein Element unter dem Zeiger oder der Zeiger wurde gerade bewegt.
    Idle,
    /// Der Zeiger ruht über dem Element; so viele Sekunden fehlen noch.
    Waiting(f64),
    /// Der Zeiger ruht lange genug über dem Element.
    Ripe(u64),
}

impl Rest {
    /// Das Element, dessen Tooltip im letzten Bild zu sehen war.
    pub fn shown(&self) -> Option<u64> {
        self.shown
    }

    /// Merkt, wessen Tooltip in diesem Bild zu sehen ist (`None`: keiner).
    pub fn set_shown(&mut self, id: Option<u64>) {
        self.shown = id;
    }

    /// Ein Bild: `pointer` ist der Zeigerort auf der Fläche, `id` das Element darunter (nur, wenn
    /// Tooltips erlaubt sind), `now` die Zeit, `disturbed` ein Druck in diesem Bild (danach beginnt
    /// die Ruhe von vorn).
    pub fn step(
        &mut self,
        pointer: Option<Pos2>,
        id: Option<u64>,
        now: f64,
        disturbed: bool,
    ) -> RestState {
        let (Some(p), Some(id)) = (pointer, id) else {
            self.at = None;
            return RestState::Idle;
        };
        if disturbed || self.at != Some((p, id)) {
            self.at = Some((p, id));
            self.since = now;
        }
        let left = TOOLTIP_REST - (now - self.since);
        if left > 0.0 {
            RestState::Waiting(left)
        } else {
            RestState::Ripe(id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::registry::intern;

    fn w() -> WsRef {
        intern("planora.test-tooltip", "a")
    }

    #[test]
    fn answer_is_remembered_until_forgotten() {
        let mut c = TooltipCache::default();
        assert!(c.peek(w(), 1).is_none());
        c.insert(w(), 1, Some("a".into()), 7);
        // Auch „kein Tooltip“ ist eine Antwort und wird nicht erneut gefragt.
        c.insert(w(), 2, None, 7);
        assert_eq!(c.peek(w(), 1), Some(&Some("a".to_string())));
        assert_eq!(c.peek(w(), 2), Some(&None));
        c.forget(w(), &[1]);
        assert!(c.peek(w(), 1).is_none());
        assert!(c.peek(w(), 2).is_some());
    }

    #[test]
    fn workspace_and_all_are_cleared() {
        let other = intern("planora.test-tooltip", "b");
        let mut c = TooltipCache::default();
        c.insert(w(), 1, Some("x".into()), 7);
        c.insert(other, 1, Some("y".into()), 7);
        c.forget_workspace(w());
        assert!(c.peek(w(), 1).is_none());
        assert!(c.peek(other, 1).is_some());
        c.clear();
        assert!(c.peek(other, 1).is_none());
    }

    #[test]
    fn rest_needs_half_a_second_over_the_same_element() {
        let mut r = Rest::default();
        let p = Pos2::new(10.0, 10.0);
        assert_eq!(
            r.step(Some(p), Some(1), 1.0, false),
            RestState::Waiting(0.5)
        );
        assert!(matches!(
            r.step(Some(p), Some(1), 1.4, false),
            RestState::Waiting(_)
        ));
        assert_eq!(r.step(Some(p), Some(1), 1.5, false), RestState::Ripe(1));
        // Bewegung, anderes Element, Druck und Verlassen beginnen von vorn.
        let q = Pos2::new(11.0, 10.0);
        assert!(matches!(
            r.step(Some(q), Some(1), 1.6, false),
            RestState::Waiting(_)
        ));
        assert_eq!(r.step(Some(q), Some(1), 2.1, false), RestState::Ripe(1));
        assert!(matches!(
            r.step(Some(q), Some(2), 2.2, false),
            RestState::Waiting(_)
        ));
        assert_eq!(r.step(Some(q), Some(2), 2.7, false), RestState::Ripe(2));
        assert!(matches!(
            r.step(Some(q), Some(2), 2.8, true),
            RestState::Waiting(_)
        ));
        assert_eq!(r.step(Some(q), None, 3.0, false), RestState::Idle);
        assert!(matches!(
            r.step(Some(q), Some(2), 3.1, false),
            RestState::Waiting(_)
        ));
    }
}
