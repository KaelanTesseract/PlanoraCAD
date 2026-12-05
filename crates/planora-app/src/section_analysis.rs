//! Querschnittanalyse (Prüfen → Querschnittanalyse …, 10c): Kern der Anzeige. Die Ebene eines
//! Querschnitts wird am aktuellen Stand aufgelöst (bei zurückgesetztem Marker am Modell dort);
//! der aktive Querschnitt ist die Vorschau des offenen Fensters ([`AppState::section_live`]),
//! sonst der erste sichtbare mit gültiger Ebene. Er schneidet alle Körper in Anzeige und
//! Anklicken ([`AppState::active_cuts`]); Skizzen, Ebenen und Symbole bleiben ganz.
//!
//! Der Bezugsrahmen wird je Stand der Körperliste, Änderungszähler des Dokuments und Bezug
//! gemerkt ([`FrameCache`]); je Bild rechnet die Ansicht nur Abstand und Drehung, nie den Kernel.

use crate::msg::Msg;
use crate::state::AppState;
use planora_feature::planes::{PlaneBase, resolve_plane_base};
use planora_feature::{AnalysisKind, SectionColor, SectionDef};
use planora_math::{DVec3, Frame};
use planora_render::{Cuts, Palette, SectionDraw, SectionFill};
use std::cell::RefCell;

/// Vorschau des offenen Querschnitt-Fensters: geht vor den Querschnitten des Dokuments.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionLive {
    pub def: SectionDef,
}

/// Lässt sich die Ebene eines Querschnitts am aktuellen Stand auflösen?
#[derive(Clone, Debug, PartialEq)]
pub enum SectionStatus {
    Ready,
    /// Bezugsfläche oder -ebene fehlt (gelöscht, hinter dem Marker, nicht eben); der Querschnitt
    /// bleibt im Dokument, schneidet aber nicht.
    InvalidBase(Msg),
}

/// Der Querschnitt, der gerade schneidet.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveSection {
    /// Kennung im Dokument; `None` für die Vorschau des Fensters.
    pub id: Option<u32>,
    /// Gedrehte, verschobene Schnittebene ([`planora_feature::section_plane`]).
    pub frame: Frame,
    /// Normale der ausgeblendeten Seite.
    pub hidden: DVec3,
    /// Ebene für Shader und Anklicken ([`planora_render::section_plane`]).
    pub plane: [f32; 4],
    pub def: SectionDef,
}

/// Gemerkte Bezugsrahmen: gültig für einen Stand (`bodies_revision`, `edit_count`), je Bezug.
#[derive(Default)]
pub struct FrameCache {
    entries: RefCell<FrameEntries>,
}

#[derive(Default)]
struct FrameEntries {
    key: (u64, u64),
    frames: Vec<(PlaneBase, Result<Frame, Msg>)>,
}

impl FrameCache {
    /// Der Bezugsrahmen von `base` am Stand von `state`, aus dem Speicher oder neu aufgelöst.
    fn base_frame(&self, state: &AppState, base: &PlaneBase) -> Result<Frame, Msg> {
        let key = (state.bodies_revision, state.document.edit_count());
        let mut e = self.entries.borrow_mut();
        if e.key != key {
            e.key = key;
            e.frames.clear();
        }
        if let Some((_, r)) = e.frames.iter().find(|(b, _)| b == base) {
            return r.clone();
        }
        let solids = crate::plane_dialog::solids(state);
        let r = resolve_plane_base(&state.document, base, &solids, &state.kernel.tolerance)
            .map_err(|err| Msg::Raw(err.to_string()));
        e.frames.push((base.clone(), r.clone()));
        r
    }
}

impl AppState {
    /// Kann die Ebene von `def` am aktuellen Stand (Marker) aufgelöst werden?
    pub fn section_status(&self, def: &SectionDef) -> SectionStatus {
        match self.section_frames.base_frame(self, &def.base) {
            Ok(_) => SectionStatus::Ready,
            Err(m) => SectionStatus::InvalidBase(m),
        }
    }

    /// Der schneidende Querschnitt: die Vorschau des offenen Fensters (auch wenn ihre Ebene
    /// ungültig ist, dann keiner), sonst der erste sichtbare Querschnitt mit gültiger Ebene.
    pub fn active_section(&self) -> Option<ActiveSection> {
        if let Some(live) = &self.section_live {
            return self.resolve_section(None, &live.def);
        }
        self.document
            .materials()
            .analyses
            .iter()
            .filter(|a| a.visible)
            .find_map(|a| match &a.kind {
                AnalysisKind::Section(def) => self.resolve_section(Some(a.id), def),
                AnalysisKind::CenterOfMass { .. } => None,
            })
    }

    fn resolve_section(&self, id: Option<u32>, def: &SectionDef) -> Option<ActiveSection> {
        let base = self.section_frames.base_frame(self, &def.base).ok()?;
        let (frame, hidden) = planora_feature::section_plane(&base, def);
        Some(ActiveSection {
            id,
            frame,
            hidden,
            plane: planora_render::section_plane(frame.origin, hidden),
            def: def.clone(),
        })
    }

    /// Beide Schnitte der Ansicht ([`AppState::active_slice`] und [`AppState::active_section`]):
    /// die eine Quelle für Anzeige und alle Pick-Wege.
    pub fn active_cuts(&self) -> Cuts {
        Cuts {
            slice: self.active_slice(),
            section: self.active_section().map(|a| a.plane),
        }
    }
}

/// Was die Ansicht für den aktiven Querschnitt zeichnet: Ebene, Füllfarbe und Schraffur.
/// „Aus Körper“ nimmt die Körperfarbe der Szene (samt Palette und Dämpfung im Skizzen-Modus);
/// die eigene Farbe wird im Skizzen-Modus wie die Körper gedämpft. Netzkörper füllt die Szene
/// nie ([`planora_render::BodyStyle::no_cap`]).
pub fn section_draw(state: &AppState) -> Option<SectionDraw> {
    let a = state.active_section()?;
    let fill = match a.def.color {
        SectionColor::FromBody => SectionFill::FromBody,
        SectionColor::Custom(c) => {
            let rgba = c.map(|v| f32::from(v) / 255.0);
            let rgba = [rgba[0], rgba[1], rgba[2], 1.0];
            let rgba = if state.sketch_session.is_some() {
                Palette::dim_color(rgba)
            } else {
                rgba
            };
            SectionFill::Custom([rgba[0], rgba[1], rgba[2]])
        }
    };
    Some(SectionDraw {
        plane: a.plane,
        origin: a.frame.origin,
        fill,
        hatch: a.def.hatch,
    })
}
