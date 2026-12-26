//! Feld „Objekte“ der Fenster „Anordnung“ und „Spiegeln“ (TP 12): Körper aus der Ansicht und dem
//! Browser; ein zweiter Klick nimmt einen heraus.

use crate::body_picks::{self, BrowserBody, bodies_text};
use crate::msg::Msg;
use crate::plane_dialog::PlaneClick;
use crate::state::{AppState, IncludePick};
use planora_feature::BodyRef;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ObjectPicks {
    list: Vec<BodyRef>,
    /// Beim Bearbeiten ausdrücklich neu gewählt (heilt einen verlorenen Bezug).
    pub(crate) repicked: Vec<BodyRef>,
    browser: BrowserBody,
}

impl ObjectPicks {
    /// Nimmt die Auswahl der Ansicht als Vorauswahl; die Ansicht hat danach keine mehr.
    pub(crate) fn from_selection(state: &mut AppState) -> ObjectPicks {
        ObjectPicks {
            list: body_picks::from_selection(state),
            ..ObjectPicks::default()
        }
    }

    pub(crate) fn of(bodies: &[BodyRef]) -> ObjectPicks {
        ObjectPicks {
            list: bodies.to_vec(),
            ..ObjectPicks::default()
        }
    }

    pub(crate) fn list(&self) -> &[BodyRef] {
        &self.list
    }

    pub(crate) fn clear(&mut self) {
        self.list.clear();
    }

    /// Wählt den Körper `index` der Ansicht oder nimmt ihn heraus.
    pub(crate) fn toggle(&mut self, state: &AppState, index: usize) -> Result<(), Msg> {
        let body = body_picks::source_of(state, index)?;
        let before = self.list.len();
        self.list.retain(|b| *b != body);
        if self.list.len() == before {
            self.list.push(body);
            self.repicked.push(body);
        }
        Ok(())
    }

    /// Klick in die Ansicht; anderes als ein Körper zählt nicht.
    pub(crate) fn click(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        match click {
            PlaneClick::View(p) => {
                body_picks::body_of(p).map_or(Ok(()), |body| self.toggle(state, body))
            }
            PlaneClick::Standard(_) => Ok(()),
        }
    }

    /// Der im Browser gewählte Körper seit dem letzten Bild.
    pub(crate) fn take_browser_click(&mut self, state: &mut AppState) -> Option<Result<(), Msg>> {
        let index = self.browser.take(state)?;
        Some(self.toggle(state, index))
    }

    pub(crate) fn text(&self, state: &AppState) -> String {
        bodies_text(state, &self.list)
    }

    pub(crate) fn marks(&self, state: &AppState) -> Vec<IncludePick> {
        let marks = self.list.iter();
        marks
            .flat_map(|b| body_picks::marks_of(state, *b))
            .collect()
    }
}
