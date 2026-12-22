//! „Anfangsknoten und Umgrenzung“ (TP 8 Etappe 3, Spec §7): Von der Ausgangsfläche aus werden
//! die Flächen über gemeinsame Kanten gefüllt, ohne eine Umgrenzungskante zu überschreiten oder
//! eine Umgrenzungsfläche zu betreten. „Aktualisieren“ zeigt das Ergebnis als Vorschau-Auswahl,
//! OK legt daraus einen Auswahlsatz an (ein Rückgängig-Schritt), Abbrechen hinterlässt nichts.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::keymap::Action;
use planora_app::running_command::Confirm;
use planora_app::select_seed::{self, SeedDialog, SeedField, flood, flood_faces};
use planora_app::select_tools;
use planora_app::selection::SelectMode;
use planora_app::state::{AppState, ExtrudeSpec};
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{fonts, theme};
use planora_feature::{
    BodyOp, BodyRef, ExtrudeOptions, ExtrudeStart, FeatureKind, Formulas, Participants, ProfileSel,
    SketchPlane, StandardPlane,
};
use planora_kernel::{Edge, Face, Id, Solid};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{EdgeRef, FaceRef, Pick};
use std::collections::BTreeSet;

const SIZE: Vec2 = vec2(1920.0, 1080.0);

fn ws() -> Workspace {
    let root = common::temp_root("planora-select-seed");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

/// Körper 0: Quader 30 × 20 × 10 am Ursprung mit einer Nut (Tasche) von oben: x 10…20, y 5…15,
/// Boden bei z 5. Körper 1: ein Würfel mit Kante 4 bei x 50. Nichts gewählt.
fn pocket() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let q = s
        .document
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(30.0, 20.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    s.refresh();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(10.0, 5.0), DVec2::new(20.0, 15.0))
        .unwrap();
    s.close_sketch();
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    s.create_extrude(ExtrudeSpec {
        sketch: sk,
        profiles: ProfileSel::Refs(vec![refs[0].clone()]),
        height: 10.0,
        taper: 0.0,
        options: ExtrudeOptions {
            start: ExtrudeStart::Offset(5.0),
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![BodyRef {
                feature: q,
                index: 0,
            }]),
            ..Default::default()
        },
        formulas: Formulas::new(),
    })
    .unwrap();
    s.document
        .add_feature(
            "Würfel",
            FeatureKind::Box {
                size: DVec3::splat(4.0),
                origin: DVec3::new(50.0, 0.0, 0.0),
            },
        )
        .unwrap();
    s.refresh();
    s.selection.clear();
    s.selected_feature = None;
    w.observe_history(false);
    w
}

fn solid(s: &AppState, j: usize) -> &Solid {
    &s.bodies[j].solid
}

/// Lage einer ebenen Fläche: Normale (Einheitsvektor) und Abstand vom Ursprung.
fn plane(solid: &Solid, f: Id<Face>) -> (DVec3, f64) {
    let fr = planora_sketch::plane_of_face(solid, f).expect("ebene Fläche");
    (fr.z, fr.z.dot(fr.origin))
}

/// Die ebene Fläche des Körpers mit Normale ±`axis` auf der Höhe `at` entlang `axis`.
fn faces_at(solid: &Solid, axis: DVec3, at: f64) -> Vec<Id<Face>> {
    solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .filter(|id| {
            let (n, d) = plane(solid, *id);
            n.dot(axis).abs() > 0.99 && (d * n.dot(axis) - at).abs() < 1e-6
        })
        .collect()
}

fn one(v: Vec<Id<Face>>) -> Id<Face> {
    assert_eq!(v.len(), 1, "genau eine Fläche");
    v[0]
}

/// Boden der Nut (z 5), Deckfläche (z 10) und die vier Nutwände.
struct Pocket {
    floor: Id<Face>,
    top: Id<Face>,
    walls: Vec<Id<Face>>,
}

fn pocket_faces(solid: &Solid) -> Pocket {
    let mut walls = Vec::new();
    for (axis, at) in [
        (DVec3::X, 10.0),
        (DVec3::X, 20.0),
        (DVec3::Y, 5.0),
        (DVec3::Y, 15.0),
    ] {
        walls.push(one(faces_at(solid, axis, at)));
    }
    walls.sort();
    Pocket {
        floor: one(faces_at(solid, DVec3::Z, 5.0)),
        top: one(faces_at(solid, DVec3::Z, 10.0)),
        walls,
    }
}

/// Kanten, die die Flächen `a` und `b` gemeinsam haben.
fn shared_edges(solid: &Solid, a: Id<Face>, b: Id<Face>) -> Vec<Id<Edge>> {
    let edges_of = |f: Id<Face>| -> BTreeSet<Id<Edge>> {
        let face = &solid.faces[f];
        std::iter::once(&face.outer)
            .chain(face.inner.iter())
            .flat_map(|l| l.half_edges.iter().map(|h| h.edge))
            .collect()
    };
    edges_of(a).intersection(&edges_of(b)).copied().collect()
}

fn all_faces(solid: &Solid) -> Vec<Id<Face>> {
    let mut v: Vec<_> = solid.faces.iter().map(|(id, _)| id).collect();
    v.sort();
    v
}

fn fr(body: usize, face: Id<Face>) -> FaceRef {
    FaceRef { body, face }
}

fn sorted(mut v: Vec<Id<Face>>) -> Vec<Id<Face>> {
    v.sort();
    v
}

// ---- Füllen -----------------------------------------------------------------------------------

#[test]
fn flood_stops_at_boundary_faces() {
    let w = pocket();
    let s = &w.active_tab().state;
    let sol = solid(s, 0);
    let p = pocket_faces(sol);
    assert_eq!(
        all_faces(sol).len(),
        11,
        "Quader mit Tasche: 6 + Boden + 4 Wände"
    );
    // Ausgangsfläche eine Nutwand, Umgrenzung Boden der Nut und Deckfläche: nur die Nutwände.
    let got = flood_faces(sol, p.walls[0], &[], &[p.floor, p.top]);
    assert_eq!(sorted(got), p.walls);
    // Über die App-Bezüge (Körper 0) dasselbe.
    let got = flood(
        &s.bodies[0],
        fr(0, p.walls[0]),
        &[],
        &[fr(0, p.floor), fr(0, p.top)],
    );
    let want: Vec<FaceRef> = p.walls.iter().map(|f| fr(0, *f)).collect();
    assert_eq!(got, want);
    // Nur der Boden als Umgrenzung: Die Wände grenzen auch an die Deckfläche, das Füllen läuft
    // über sie in den ganzen Körper, nur der Boden bleibt draußen.
    let got = flood_faces(sol, p.walls[0], &[], &[p.floor]);
    let want: Vec<_> = all_faces(sol)
        .into_iter()
        .filter(|f| *f != p.floor)
        .collect();
    assert_eq!(sorted(got), want);
}

#[test]
fn flood_stops_at_boundary_edges() {
    let w = pocket();
    let s = &w.active_tab().state;
    let sol = solid(s, 0);
    let p = pocket_faces(sol);
    // Umgrenzung die vier Kanten des Taschenrands oben: vom Boden aus Boden und Wände.
    let rim: Vec<Id<Edge>> = p
        .walls
        .iter()
        .flat_map(|wall| shared_edges(sol, *wall, p.top))
        .collect();
    assert_eq!(rim.len(), 4);
    let got = flood_faces(sol, p.floor, &rim, &[]);
    let mut want = p.walls.clone();
    want.push(p.floor);
    assert_eq!(sorted(got), sorted(want));
    // Über die App-Bezüge ebenso.
    let edges: Vec<EdgeRef> = rim.iter().map(|e| EdgeRef { body: 0, edge: *e }).collect();
    assert_eq!(flood(&s.bodies[0], fr(0, p.floor), &edges, &[]).len(), 5);
}

#[test]
fn flood_without_boundary_is_whole_body() {
    let w = pocket();
    let s = &w.active_tab().state;
    let sol = solid(s, 0);
    let p = pocket_faces(sol);
    assert_eq!(sorted(flood_faces(sol, p.top, &[], &[])), all_faces(sol));
    // Der Würfel (Körper 1) ebenso: seine sechs Flächen.
    let cube = solid(s, 1);
    let seed = all_faces(cube)[0];
    assert_eq!(flood(&s.bodies[1], fr(1, seed), &[], &[]).len(), 6);
}

#[test]
fn flood_keeps_seed_and_ignores_other_bodies() {
    let w = pocket();
    let s = &w.active_tab().state;
    let sol = solid(s, 0);
    let p = pocket_faces(sol);
    // Die Ausgangsfläche ist immer dabei, auch als Umgrenzung gewählt.
    let got = flood_faces(sol, p.walls[0], &[], &[p.walls[0], p.floor, p.top]);
    assert_eq!(sorted(got), p.walls);
    // Alle Nachbarn als Umgrenzung: nur die Ausgangsfläche.
    let got = flood_faces(sol, p.floor, &[], &p.walls);
    assert_eq!(got, vec![p.floor]);
    // Umgrenzung aus einem anderen Körper zählt nicht (dieselben Nummern, Körper 1).
    let got = flood(
        &s.bodies[0],
        fr(0, p.walls[0]),
        &[],
        &[fr(1, p.floor), fr(1, p.top)],
    );
    assert_eq!(got.len(), 11, "fremde Umgrenzung ohne Wirkung");
    // Eine Ausgangsfläche, die es im Körper nicht gibt, ergibt nichts (kein Absturz).
    let gone = all_faces(solid(s, 1))[5];
    if !sol.faces.iter().any(|(id, _)| id == gone) {
        assert!(flood_faces(sol, gone, &[], &[]).is_empty());
    }
}

#[test]
fn flood_survives_non_manifold_edges() {
    let w = pocket();
    let s = &w.active_tab().state;
    let mut sol = solid(s, 1).clone();
    // Eine zweite Fläche über denselben Kanten: Jede Kante hat danach drei Flächen.
    let first = all_faces(&sol)[0];
    let copy = sol.faces[first].clone();
    let extra = sol.faces.push(copy);
    let got = flood_faces(&sol, extra, &[], &[]);
    assert_eq!(got.len(), 7, "alle Flächen erreichbar, keine Panik");
    // Mit der Ausgangsfläche als einziger Umgrenzungsfläche ebenso.
    let got = flood_faces(&sol, first, &[], &[extra]);
    assert_eq!(got.len(), 6);
}

// ---- Fenster ----------------------------------------------------------------------------------

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
        };
        rig.settle();
        rig
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn run(&mut self, a: Action) {
        commands::run_action_from(self.app.ws_mut(), a, Origin::Menu);
        self.settle();
    }

    fn dialog(&mut self) -> Option<SeedDialog> {
        self.tab().select_seed.clone()
    }

    /// Ändert das offene Fenster wie eine Eingabe.
    fn edit(&mut self, f: impl FnOnce(&mut SeedDialog, &mut AppState)) {
        let tab = self.tab();
        let mut d = tab.select_seed.take().expect("Fenster offen");
        f(&mut d, &mut tab.state);
        tab.select_seed = Some(d);
        self.settle();
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    fn sets(&mut self) -> usize {
        self.st().document.selection_sets().sets.len()
    }

    /// Füllt die Felder: Umgrenzung Boden und Deckfläche, Ausgangsfläche eine Nutwand.
    fn fill(&mut self) -> Pocket {
        let p = pocket_faces(solid(self.st(), 0));
        let (floor, top, wall) = (p.floor, p.top, p.walls[0]);
        self.edit(|d, s| {
            d.set_field(s, SeedField::Boundary);
            d.click(s, Pick::Face(fr(0, floor)));
            d.click(s, Pick::Face(fr(0, top)));
            d.set_field(s, SeedField::Seed);
            d.click(s, Pick::Face(fr(0, wall)));
        });
        p
    }
}

fn wall_picks(p: &Pocket) -> Vec<Pick> {
    p.walls.iter().map(|f| Pick::Face(fr(0, *f))).collect()
}

fn sorted_picks(mut v: Vec<Pick>) -> Vec<Pick> {
    v.sort_by_key(|p| format!("{p:?}"));
    v
}

#[test]
fn fields_toggle_and_count() {
    let mut rig = Rig::new(pocket());
    rig.run(Action::SelectSeedBoundary);
    assert_eq!(rig.st().running_window_key(), Some("select_seed_boundary"));
    let d = rig.dialog().expect("Fenster offen");
    assert_eq!(d.field, SeedField::Boundary, "Umgrenzung ist zuerst aktiv");
    assert!(d.boundary.is_empty() && d.seed.is_none());
    assert!(!d.can_apply());
    let p = pocket_faces(solid(rig.st(), 0));
    let (floor, top, wall) = (p.floor, p.top, p.walls[0]);
    let edge = shared_edges(solid(rig.st(), 0), p.walls[1], top)[0];
    rig.edit(|d, s| {
        // Umgrenzung: Flächen und Kanten, ein zweiter Klick nimmt heraus.
        d.click(s, Pick::Face(fr(0, floor)));
        d.click(s, Pick::Face(fr(0, top)));
        d.click(s, Pick::Edge(EdgeRef { body: 0, edge }));
        d.click(s, Pick::Face(fr(0, top)));
        // Ein Körper zählt nicht.
        d.click(s, Pick::Body(0));
    });
    let d = rig.dialog().unwrap();
    assert_eq!(
        d.boundary,
        vec![
            Pick::Face(fr(0, floor)),
            Pick::Edge(EdgeRef { body: 0, edge })
        ]
    );
    rig.edit(|d, s| {
        // Ausgangsfläche: eine Fläche, ein neuer Klick ersetzt, eine Kante zählt nicht.
        d.set_field(s, SeedField::Seed);
        d.click(s, Pick::Face(fr(0, floor)));
        d.click(s, Pick::Face(fr(0, wall)));
        d.click(s, Pick::Edge(EdgeRef { body: 0, edge }));
    });
    let d = rig.dialog().unwrap();
    assert_eq!(d.seed, Some(fr(0, wall)));
    assert_eq!(d.boundary.len(), 2, "Umgrenzung unverändert");
    assert!(d.can_apply());
    // Derselbe Klick auf die Ausgangsfläche leert das Feld.
    rig.edit(|d, s| d.click(s, Pick::Face(fr(0, wall))));
    assert_eq!(rig.dialog().unwrap().seed, None);
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
}

#[test]
fn update_shows_preview_field_change_waits() {
    let mut rig = Rig::new(pocket());
    rig.run(Action::SelectSeedBoundary);
    let p = rig.fill();
    // Ohne „Aktualisieren“ keine Vorschau.
    assert!(rig.st().selection.is_empty());
    rig.edit(|d, s| d.update(s));
    assert_eq!(
        sorted_picks(rig.st().selection.items().to_vec()),
        sorted_picks(wall_picks(&p))
    );
    // Eine Änderung eines Felds rechnet nicht neu: Die Vorschau bleibt, bis aktualisiert wird.
    let top = p.top;
    rig.edit(|d, s| {
        d.set_field(s, SeedField::Boundary);
        d.click(s, Pick::Face(fr(0, top)));
    });
    assert_eq!(rig.st().selection.items().len(), 4);
    rig.edit(|d, s| d.update(s));
    assert_eq!(
        rig.st().selection.items().len(),
        10,
        "ohne Deckfläche alles außer dem Boden"
    );
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
}

#[test]
fn ok_creates_one_selection_set_one_undo_step() {
    let mut rig = Rig::new(pocket());
    let steps = rig.steps();
    let sets = rig.sets();
    rig.run(Action::SelectSeedBoundary);
    let p = rig.fill();
    // OK von außen (wie der Knopf), ohne vorher zu aktualisieren: OK rechnet selbst.
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.dialog().is_none(), "Fenster zu");
    assert!(rig.st().seed_pick.is_none(), "Wahlmodus weg");
    assert_eq!(rig.sets(), sets + 1, "ein Auswahlsatz");
    // Wie „Auswahlsatz erstellen“: Die Browserzeile des neuen Satzes ist zum Umbenennen offen;
    // der Schritt entsteht, sobald das Feld die Tastatur abgibt (Enter übernimmt den Namen).
    assert!(
        rig.st().selection_set_rename.is_some(),
        "Zeile zum Umbenennen offen"
    );
    rig.frame(vec![key(Key::Enter)]);
    rig.settle();
    assert!(rig.st().selection_set_rename.is_none());
    assert_eq!(rig.sets(), sets + 1);
    assert_eq!(rig.steps(), steps + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        rig.tab().undo_label().as_deref(),
        Some(planora_i18n::t("undo-selection-set-create").as_str())
    );
    let st = rig.st();
    let set = st.document.selection_sets().sets.last().unwrap().clone();
    assert_eq!(set.items.len(), 4, "die vier Nutwände");
    assert_eq!(
        set.name,
        format!("{}1", planora_i18n::t("selection-set-name-stem")),
        "Name wie „Auswahlsatz erstellen“"
    );
    let id = set.id;
    assert_eq!(
        sorted_picks(st.resolve_set(id).0),
        sorted_picks(wall_picks(&p))
    );
    // Die Auswahl ist das Ergebnis.
    assert_eq!(
        sorted_picks(st.selection.items().to_vec()),
        sorted_picks(wall_picks(&p))
    );
    // Rückgängig nimmt den Satz in einem Schritt weg.
    rig.tab().undo().unwrap();
    rig.settle();
    assert_eq!(rig.sets(), sets);
}

#[test]
fn ok_locked_without_seed() {
    let mut rig = Rig::new(pocket());
    let steps = rig.steps();
    rig.run(Action::SelectSeedBoundary);
    let floor = pocket_faces(solid(rig.st(), 0)).floor;
    rig.edit(|d, s| d.click(s, Pick::Face(fr(0, floor))));
    assert!(!rig.dialog().unwrap().can_apply());
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.dialog().is_some(), "bleibt offen");
    assert_eq!(rig.sets(), 0);
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert!(rig.dialog().is_none());
    assert_eq!(rig.steps(), steps);
}

#[test]
fn cancel_leaves_nothing() {
    let mut w = pocket();
    let s = &mut w.active_tab_mut().state;
    s.apply_selection(&[Pick::Body(1)], SelectMode::Replace);
    let mut rig = Rig::new(w);
    let steps = rig.steps();
    let old = rig.st().selection.items().to_vec();
    let check = |rig: &mut Rig, how: &str| {
        assert!(rig.dialog().is_none(), "{how}: Fenster zu");
        assert_eq!(
            rig.st().selection.items(),
            old.as_slice(),
            "{how}: alte Auswahl"
        );
        assert!(rig.st().seed_pick.is_none(), "{how}: Wahlmodus weg");
        assert_eq!(rig.sets(), 0, "{how}: kein Satz");
        assert_eq!(rig.steps(), steps, "{how}: kein Schritt");
    };
    // Abbrechen aus dem Markierungsmenü, nach „Aktualisieren“ (Vorschau gewählt).
    rig.run(Action::SelectSeedBoundary);
    rig.fill();
    rig.edit(|d, s| d.update(s));
    assert_eq!(rig.st().selection.items().len(), 4);
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    check(&mut rig, "Abbrechen");
    // Esc ebenso.
    rig.run(Action::SelectSeedBoundary);
    rig.fill();
    rig.edit(|d, s| d.update(s));
    rig.frame(vec![key(Key::Escape)]);
    rig.settle();
    check(&mut rig, "Esc");
    // Werkzeugwechsel (ein anderes Befehlsfenster) ebenso.
    rig.run(Action::SelectSeedBoundary);
    rig.fill();
    rig.edit(|d, s| d.update(s));
    rig.run(Action::SelectBySize);
    rig.settle();
    assert!(rig.dialog().is_none(), "abgelöst");
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    check(&mut rig, "Werkzeugwechsel");
}

#[test]
fn preselected_faces_and_edges_become_boundary() {
    let mut w = pocket();
    let s = &mut w.active_tab_mut().state;
    let p = pocket_faces(solid(s, 0));
    s.apply_selection(
        &[Pick::Face(fr(0, p.floor)), Pick::Body(1)],
        SelectMode::Replace,
    );
    let mut rig = Rig::new(w);
    rig.run(Action::SelectSeedBoundary);
    let d = rig.dialog().unwrap();
    assert_eq!(d.boundary, vec![Pick::Face(fr(0, p.floor))]);
    assert!(
        rig.st().selection.is_empty(),
        "Auswahl frei für die Vorschau"
    );
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert_eq!(rig.st().selection.items().len(), 2, "alte Auswahl zurück");
}

#[test]
fn old_version_is_grey_and_does_nothing() {
    let mut w = pocket();
    assert_eq!(availability(&w, Action::SelectSeedBoundary), Ok(()));
    w.active_tab_mut().read_only = true;
    w.active_tab_mut().state.read_only_view = true;
    // Wie „Auswahlsatz erstellen“: in alten Versionen gesperrt, mit Grund.
    assert_eq!(
        availability(&w, Action::SelectSeedBoundary),
        Err(planora_i18n::t("shell-old-version-readonly"))
    );
    // Ausführen tut nichts: kein Fenster, kein Satz, kein Schritt.
    let mut rig = Rig::new(w);
    let steps = rig.steps();
    rig.run(Action::SelectSeedBoundary);
    assert!(rig.dialog().is_none(), "kein Fenster in alter Version");
    assert!(rig.st().seed_pick.is_none());
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert_eq!(rig.sets(), 0);
    assert_eq!(rig.steps(), steps);
    // Bei offener Skizze gesperrt (nur ein Hinweis).
    let mut w = pocket();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    assert!(availability(&w, Action::SelectSeedBoundary).is_err());
    commands::run_action_from(&mut w, Action::SelectSeedBoundary, Origin::Menu);
    assert!(w.active_tab().select_seed.is_none());
}

#[test]
fn seed_is_last_in_selection_tools_menu() {
    assert_eq!(
        select_tools::MENU.last(),
        Some(&Action::SelectSeedBoundary),
        "Reihenfolge der Spec: zuletzt"
    );
    // Kein reines Auswahlwerkzeug: OK ändert das Dokument (alte Versionen gesperrt).
    assert!(!Action::SelectSeedBoundary.selection_tool());
    assert_eq!(select_seed::DOCK_KEY, "select_seed_boundary");
}

// ---- Fix-Runde 1: veraltete Bezüge -------------------------------------------------------------

#[test]
fn undo_while_open_closes_window_without_set() {
    let mut rig = Rig::new(pocket());
    rig.run(Action::SelectSeedBoundary);
    rig.fill();
    assert!(rig.tab().undo().is_ok(), "Rückgängig bei offenem Fenster");
    rig.settle();
    // Rückgängig schließt die Fenster des Tabs (`close_dialogs`): Abbrechen, kein Satz.
    assert!(rig.dialog().is_none(), "Fenster zu");
    assert!(rig.st().seed_pick.is_none());
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert_eq!(rig.sets(), 0, "kein Satz aus alten Bezügen");
}

#[test]
fn changed_body_drops_its_refs_before_ok() {
    let mut rig = Rig::new(pocket());
    rig.run(Action::SelectSeedBoundary);
    rig.fill();
    // Körper 0 ändert sich bei offenem Fenster (Neuberechnung): Seine Bezüge fallen weg, OK ist
    // danach gesperrt und legt nichts an.
    rig.st().move_body(0, DVec3::new(0.0, 0.0, 1.0)).unwrap();
    rig.settle();
    let d = rig.dialog().expect("Fenster bleibt offen");
    assert!(d.boundary.is_empty(), "Umgrenzung auf Körper 0 verworfen");
    assert_eq!(d.seed, None, "Ausgangsfläche verworfen");
    assert!(!d.can_apply());
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert_eq!(rig.sets(), 0, "kein Satz aus falschen Flächen");
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert!(rig.dialog().is_none());
}

#[test]
fn unchanged_body_keeps_its_refs() {
    let mut rig = Rig::new(pocket());
    let sets = rig.sets();
    rig.run(Action::SelectSeedBoundary);
    // Ausgangsfläche auf dem Würfel (Körper 1), Umgrenzung auf Körper 0.
    let p = pocket_faces(solid(rig.st(), 0));
    let cube_face = all_faces(solid(rig.st(), 1))[0];
    let floor = p.floor;
    rig.edit(|d, s| {
        d.click(s, Pick::Face(fr(0, floor)));
        d.set_field(s, SeedField::Seed);
        d.click(s, Pick::Face(fr(1, cube_face)));
    });
    // Nur Körper 0 ändert sich (Index und Stempel des Würfels bleiben).
    rig.st().move_body(0, DVec3::new(0.0, 0.0, 1.0)).unwrap();
    rig.settle();
    let d = rig.dialog().unwrap();
    assert!(d.boundary.is_empty());
    assert_eq!(d.seed, Some(fr(1, cube_face)), "Würfel unverändert");
    rig.st().request_confirm(Confirm::Ok);
    rig.frame(vec![key(Key::Enter)]);
    rig.settle();
    assert_eq!(rig.sets(), sets + 1);
    let st = rig.st();
    let set = st.document.selection_sets().sets.last().unwrap().clone();
    let (picks, missing) = st.resolve_set(set.id);
    assert_eq!(missing, 0);
    assert_eq!(picks.len(), 6, "die sechs Flächen des Würfels");
    assert!(
        picks
            .iter()
            .all(|p| matches!(p, Pick::Face(f) if f.body == 1))
    );
}

// ---- Fix-Runde 1: Klick und Fenster über die Ansicht -------------------------------------------

const SCREEN: Rect = Rect {
    min: Pos2::ZERO,
    max: egui::pos2(1920.0, 1080.0),
};
const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

/// Bilder der 3D-Ansicht über das ganze Fenster samt den Fenstern der Auswahlwerkzeuge (wie die
/// Tests in `window_target`).
struct View {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
}

impl View {
    fn new() -> View {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let mut ws = pocket();
        let s = &mut ws.active_tab_mut().state;
        s.set_camera_mode(planora_feature::CameraMode::Perspective);
        *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
            glam::Vec3::new(125.0, 5.0, 5.0),
            160.0,
            planora_render::OrbitCamera::DEFAULT_YAW,
            1.0,
        );
        s.camera_mut().set_viewport(VIEW.x, VIEW.y);
        s.fit_pending = false;
        commands::run_action_from(&mut ws, Action::SelectSeedBoundary, Origin::Menu);
        let mut v = View { ctx, ws, time: 0.0 };
        v.frame(Modifiers::NONE, vec![]);
        v.frame(Modifiers::NONE, vec![]);
        v
    }

    fn st(&self) -> &AppState {
        &self.ws.active_tab().state
    }

    fn dialog(&self) -> SeedDialog {
        self.ws
            .active_tab()
            .select_seed
            .clone()
            .expect("Fenster offen")
    }

    fn frame(&mut self, mods: Modifiers, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let mut all = vec![Event::ModifiersChanged(mods)];
        all.extend(events);
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events: all,
            time: Some(self.time),
            ..Default::default()
        };
        let ws = &mut self.ws;
        self.ctx
            .run_ui(raw, |ui| {
                select_tools::show_in_ws(ui.ctx(), ws);
                planora_app::viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
            })
            .drop_without_applying_deltas();
    }

    fn press(&mut self, at: Pos2, pressed: bool) {
        self.frame(
            Modifiers::NONE,
            vec![Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }

    fn click(&mut self, at: Pos2) {
        // Abstand zum letzten Klick: sonst gilt es als Doppelklick.
        self.time += 1.0;
        self.frame(Modifiers::NONE, vec![Event::PointerMoved(at)]);
        self.press(at, true);
        self.press(at, false);
        self.frame(Modifiers::NONE, vec![]);
        self.frame(Modifiers::NONE, vec![]);
    }

    /// Linkszug von `from` nach `to` (sechs Schritte), danach zwei leere Bilder.
    fn drag(&mut self, mods: Modifiers, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: mods,
        };
        self.time += 1.0;
        self.frame(mods, vec![Event::PointerMoved(from)]);
        self.frame(mods, vec![Event::PointerMoved(from), button(from, true)]);
        for i in 1..=6 {
            let p = from + (to - from) * (i as f32 / 6.0);
            self.frame(mods, vec![Event::PointerMoved(p)]);
        }
        self.frame(mods, vec![button(to, false)]);
        self.frame(Modifiers::NONE, vec![]);
        self.frame(Modifiers::NONE, vec![]);
    }

    /// Bildpunkt eines Weltpunkts, an dem die Flächenwahl die Fläche `face` von Körper `body`
    /// trifft und kein Fenster der Oberfläche liegt.
    fn face_point(&self, body: usize, face: Id<Face>, at: DVec3) -> Pos2 {
        let s = self.st();
        let v = s
            .camera()
            .project(glam::Vec3::new(at.x as f32, at.y as f32, at.z as f32), VIEW)
            .expect("im Bild");
        let filter = select_seed::filter_for(SeedField::Seed);
        let hit = s.pick_with(v, VIEW, filter);
        assert_eq!(
            hit,
            Some(Pick::Face(fr(body, face))),
            "Fläche unter dem Punkt"
        );
        let p = egui::pos2(v.x, v.y);
        assert!(
            self.ctx
                .layer_id_at(p)
                .is_none_or(|l| l.order == egui::Order::Background),
            "kein Fenster über dem Punkt"
        );
        p
    }

    /// Bildschirmrechteck um die Weltpunkte `pts`, um `margin` Pixel vergrößert.
    fn around(&self, pts: &[DVec3], margin: f32) -> (Pos2, Pos2) {
        let mut lo = glam::Vec2::splat(f32::MAX);
        let mut hi = glam::Vec2::splat(f32::MIN);
        for p in pts {
            let q = self
                .st()
                .camera()
                .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
                .expect("im Bild");
            lo = lo.min(q);
            hi = hi.max(q);
        }
        (
            egui::pos2(lo.x - margin, lo.y - margin),
            egui::pos2(hi.x + margin, hi.y + margin),
        )
    }
}

#[test]
fn view_click_fills_active_field() {
    let mut v = View::new();
    assert_eq!(
        v.st().active_multi_field(),
        Some(planora_app::window_target::FieldKind::FacesAndEdges),
        "„Umgrenzung“ ist ein Mehrfachfeld"
    );
    let top = pocket_faces(solid(v.st(), 0)).top;
    let at = v.face_point(0, top, DVec3::new(5.0, 10.0, 10.0));
    // Klick in „Umgrenzung“: aufnehmen, noch einmal: herausnehmen.
    v.click(at);
    assert_eq!(v.dialog().boundary, vec![Pick::Face(fr(0, top))]);
    assert!(v.st().selection.is_empty(), "Modellauswahl unberührt");
    v.click(at);
    assert!(v.dialog().boundary.is_empty());
    // Feld „Ausgangsfläche“ (Einzelfeld, kein Ziel für Fenster): Klick setzt die Fläche.
    let tab = v.ws.active_tab_mut();
    let mut d = tab.select_seed.take().unwrap();
    d.set_field(&mut tab.state, SeedField::Seed);
    tab.select_seed = Some(d);
    v.frame(Modifiers::NONE, vec![]);
    assert_eq!(v.st().active_multi_field(), None);
    v.click(at);
    assert_eq!(v.dialog().seed, Some(fr(0, top)));
    assert!(v.dialog().boundary.is_empty());
}

#[test]
fn view_window_fills_boundary() {
    let mut v = View::new();
    // Fenster um den Würfel (Körper 1, x 50…54): Flächen und Kanten des Würfels ins Feld.
    let cube = [
        DVec3::new(50.0, 0.0, 0.0),
        DVec3::new(54.0, 0.0, 0.0),
        DVec3::new(50.0, 4.0, 0.0),
        DVec3::new(54.0, 4.0, 0.0),
        DVec3::new(50.0, 0.0, 4.0),
        DVec3::new(54.0, 0.0, 4.0),
        DVec3::new(50.0, 4.0, 4.0),
        DVec3::new(54.0, 4.0, 4.0),
    ];
    let (from, to) = v.around(&cube, 12.0);
    v.drag(Modifiers::NONE, from, to);
    let b = v.dialog().boundary;
    assert!(!b.is_empty(), "Fenster füllt „Umgrenzung“");
    assert!(
        b.iter().all(|p| matches!(p, Pick::Face(f) if f.body == 1)
            || matches!(p, Pick::Edge(e) if e.body == 1)),
        "nur Flächen und Kanten des Würfels: {b:?}"
    );
    assert!(b.iter().any(|p| matches!(p, Pick::Face(_))), "mit Flächen");
    assert!(b.iter().any(|p| matches!(p, Pick::Edge(_))), "mit Kanten");
    assert!(v.st().selection.is_empty(), "Modellauswahl unberührt");
    assert!(
        v.st()
            .seed_pick
            .as_ref()
            .is_some_and(|p| p.window.is_none()),
        "abgeholt"
    );
    // Strg schaltet um: dasselbe Fenster nimmt alles wieder heraus.
    v.drag(Modifiers::CTRL, from, to);
    assert!(v.dialog().boundary.is_empty(), "Strg schaltet um");
}
