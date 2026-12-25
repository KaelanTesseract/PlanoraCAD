//! Gewählte Flächen eines Fensters, das Flächen ändert (TP 13 Etappe 2): Klicks, Vorauswahl,
//! Tangentenkette, Hervorhebung und Sitz des Griffs. Gespeichert werden die geklickten Flächen,
//! nicht die Kette; hervorgehoben wird die ganze Kette.

use crate::msg::Msg;
use crate::state::{AppState, IncludePick, mesh_locked_hint};
use planora_feature::{BodyRef, FacePick, FaceRef, face_point_frame, resolve_face};
use planora_kernel::blend::topo::outward_normal;
use planora_kernel::face_ops::tangent_faces;
use planora_kernel::{Face, Id};
use planora_math::{DVec3, Frame};
use planora_render::Pick;

type Picked = (BodyRef, FaceRef);

/// Was die Ansicht zur Wahl zeigt, und wofür es gerechnet ist (die Kette kostet Zeit).
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    list: Vec<Picked>,
    chain: bool,
    model: u64,
    bodies: Vec<BodyRef>,
    marks: Vec<IncludePick>,
    /// Punkt und Außennormale der ersten Fläche.
    anchor: Option<(DVec3, DVec3)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceList {
    list: Vec<Picked>,
    shown: Option<Shown>,
}

impl FaceList {
    pub fn of(picks: &[FacePick]) -> FaceList {
        let one = |p: &FacePick| {
            let body = p.body;
            p.faces.clone().into_iter().map(move |f| (body, f))
        };
        FaceList {
            list: picks.iter().flat_map(one).collect(),
            shown: None,
        }
    }

    /// Nimmt die gewählten Flächen der Ansicht als Vorauswahl; ab jetzt zeigt das Fenster seine
    /// Wahl, die der Ansicht ist leer.
    pub fn from_selection(state: &mut AppState, chain: bool) -> FaceList {
        let mut out = FaceList::default();
        for p in state.selection.items().to_vec() {
            // Nur dazunehmen: Ein Klick nähme eine Fläche derselben Kette wieder heraus. Was
            // nicht passt (Netzkörper), ist kein Fehler des Fensters.
            if let Pick::Face(at) = p
                && !out.covers(state, at, chain)
            {
                let _ = out.click(state, at, chain);
            }
        }
        state.set_selection(None);
        state.selected_body = None;
        out
    }

    /// Anzahl der geklickten Flächen, ohne die mitgenommenen der Kette.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Nimmt Flächen heraus, die es am jetzigen Körper nicht mehr gibt.
    pub fn drop_missing(&mut self, state: &AppState) {
        self.list.retain(|p| !faces_of(state, p, false).is_empty());
    }

    /// Lage auf der ersten gewählten Fläche, Z ist ihre Außennormale.
    pub fn first_frame(&self, state: &AppState) -> Option<Frame> {
        let (body, r) = self.list.first()?;
        let tol = &state.kernel.tolerance;
        let solid = &state.bodies.get(state.body_index(*body)?)?.solid;
        let hit = resolve_face(&[solid], r, tol).ok()?;
        Some(face_point_frame(solid, hit.face, hit.hint, tol))
    }

    pub fn has_body(&self, body: BodyRef) -> bool {
        self.list.iter().any(|(b, _)| *b == body)
    }

    /// Je Körper seine Flächen, in der Reihenfolge der Wahl.
    pub fn picks(&self) -> Vec<FacePick> {
        let mut out: Vec<FacePick> = Vec::new();
        for (body, face) in &self.list {
            match out.iter_mut().find(|p| p.body == *body) {
                Some(p) => p.faces.push(face.clone()),
                None => out.push(FacePick {
                    body: *body,
                    faces: vec![face.clone()],
                }),
            }
        }
        out
    }

    fn covers(&self, state: &AppState, at: planora_render::FaceRef, chain: bool) -> bool {
        let source = state.bodies.get(at.body).map(|b| b.source);
        self.list
            .iter()
            .any(|p| Some(p.0) == source && faces_of(state, p, chain).contains(&at.face))
    }

    /// Klick auf die Fläche `at`: wählt sie; gehört sie schon zur Wahl (auch als Glied einer
    /// Kette), fällt das zugehörige Element heraus.
    pub fn click(
        &mut self,
        state: &AppState,
        at: planora_render::FaceRef,
        chain: bool,
    ) -> Result<(), Msg> {
        if state.is_mesh(at.body) {
            return Err(Msg::Raw(mesh_locked_hint()));
        }
        let Some(b) = state.bodies.get(at.body) else {
            return Ok(());
        };
        let before = self.list.len();
        self.list
            .retain(|p| p.0 != b.source || !faces_of(state, p, chain).contains(&at.face));
        if self.list.len() == before {
            let r = FaceRef::from_face(&b.solid, at.face, &state.kernel.tolerance);
            self.list
                .push((b.source, r.map_err(|e| Msg::Raw(e.to_string()))?));
        }
        Ok(())
    }

    /// Rechnet Hervorhebung und Sitz des Griffs neu, wenn sich Wahl oder Modell geändert haben.
    pub fn refresh(&mut self, state: &AppState, chain: bool) {
        let bodies: Vec<BodyRef> = state.bodies.iter().map(|b| b.source).collect();
        let model = state.document.model_edit_count();
        if self.shown.as_ref().is_some_and(|s| {
            s.list == self.list && s.chain == chain && s.model == model && s.bodies == bodies
        }) {
            return;
        }
        let mut marks: Vec<IncludePick> = Vec::new();
        for p in &self.list {
            let Some(body) = state.body_index(p.0) else {
                continue;
            };
            for face in faces_of(state, p, chain) {
                let mark = IncludePick::Face(body, face);
                if !marks.contains(&mark) {
                    marks.push(mark);
                }
            }
        }
        self.shown = Some(Shown {
            anchor: self.list.first().and_then(|p| anchor_of(state, p)),
            list: self.list.clone(),
            chain,
            model,
            bodies,
            marks,
        });
    }

    /// Die gewählten Flächen am jetzigen Körper (`None`: Fläche fehlt).
    pub fn faces<'a>(&self, state: &'a AppState) -> Vec<Option<&'a Face>> {
        let find = |p: &Picked| {
            let solid = &state.bodies.get(state.body_index(p.0)?)?.solid;
            let face = *faces_of(state, p, false).first()?;
            solid.faces.get(face)
        };
        self.list.iter().map(find).collect()
    }

    pub fn marks(&self) -> Vec<IncludePick> {
        self.shown.as_ref().map_or(Vec::new(), |s| s.marks.clone())
    }

    /// Wie [`Self::marks`], aber leer, solange die Vorschau die geänderten Flächen zeigt: Beim
    /// Startwert lägen beide genau aufeinander und flimmerten, danach stünde die alte im Weg.
    pub fn marks_beside_preview(&self, state: &AppState) -> Vec<IncludePick> {
        let shown = state.extrude_preview.as_ref();
        if shown.is_some_and(|p| p.marks().iter().any(|m| !m.indices.is_empty())) {
            return Vec::new();
        }
        self.marks()
    }

    /// Punkt und Außennormale der ersten Fläche.
    pub fn anchor(&self) -> Option<(DVec3, DVec3)> {
        self.shown.as_ref()?.anchor
    }
}

/// Die Fläche am jetzigen Körper, mit `chain` samt allen glatt anschließenden. Leer, wenn Körper
/// oder Fläche fehlen.
fn faces_of(state: &AppState, (body, r): &Picked, chain: bool) -> Vec<Id<Face>> {
    let tol = &state.kernel.tolerance;
    let at = state.body_index(*body).and_then(|i| state.bodies.get(i));
    let hit = at.and_then(|b| Some((&b.solid, resolve_face(&[&b.solid], r, tol).ok()?)));
    match hit {
        Some((solid, at)) if chain => tangent_faces(solid, at.face, tol),
        Some((_, at)) => vec![at.face],
        None => Vec::new(),
    }
}

fn anchor_of(state: &AppState, (body, r): &Picked) -> Option<(DVec3, DVec3)> {
    let solid = &state.bodies.get(state.body_index(*body)?)?.solid;
    let hit = resolve_face(&[solid], r, &state.kernel.tolerance).ok()?;
    let n = outward_normal(solid.faces.get(hit.face)?, hit.hint);
    n.is_finite().then_some((hit.hint, n))
}
