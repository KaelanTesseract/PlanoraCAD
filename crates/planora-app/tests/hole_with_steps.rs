//! Ein Dokument mit einer Bohrung und allen Schritten aus TP 9 (Verschieben, Ausrichten, Maßstab,
//! Kopie, Entfernen): Was außerhalb der Geometrie mitgehen muss, je Punkt eine kurze Prüfung.

mod common;

use planora_app::browser::{self, body_row_facts};
use planora_app::commands;
use planora_app::find_in::{FindIn, FindRow, run_row};
use planora_app::hole_state::HoleSpec;
use planora_app::keymap::Action;
use planora_app::state::*;
use planora_app::workspace::Workspace;
use planora_app::{history_bar, properties};
use planora_feature::planes::{PlaneBase, PointRef};
use planora_feature::*;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::config::Config;

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

fn undo_len(w: &mut Workspace) -> usize {
    w.observe_history(false);
    w.active_tab().history().undo_len()
}

#[track_caller]
fn ok(s: &AppState, id: FeatureId) {
    let f = s.document.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
}

/// Die Fläche von `r` mit der Außennormale `n`.
fn face(s: &AppState, r: BodyRef, n: DVec3) -> FaceRef {
    let solid = s.document.body(r).unwrap();
    let of = |f| planora_sketch::plane_of_face(solid, f);
    let ids = solid.faces.iter().map(|(id, _)| id);
    let id = ids
        .into_iter()
        .find(|f| of(*f).is_some_and(|p| p.z.dot(n) > 0.999))
        .expect("Fläche");
    FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()
}

/// Bohrung Ø 10, 20 tief, in die Oberseite von `r`, je `at` neben ihrer Ecke.
fn hole(s: &AppState, r: BodyRef, at: f64) -> HoleSpec {
    HoleSpec {
        feature: HoleFeature {
            placement: HolePlacement::AtPoint {
                plane: PlaneBase::Face(face(s, r, DVec3::Z)),
                point: HolePoint::Free(DVec2::splat(at)),
                edges: Vec::new(),
            },
            shape: HoleShape::Simple,
            tap: HoleTap::None,
            diameter: 10.0,
            tip_angle: None,
            extent: HoleExtent::Distance(20.0),
            flip: false,
            participants: Participants::Auto,
            kept: Vec::new(),
        },
        formulas: Formulas::new(),
    }
}

fn volume(s: &AppState, r: BodyRef) -> f64 {
    let solid = s.document.body(r).unwrap();
    planora_measure::mass_properties(solid, 1e-9, &|| false)
        .unwrap()
        .volume
}

const PLATE: f64 = 60.0 * 60.0 * 40.0;

/// Volumen der Platte mit einer Bohrung vom Durchmesser `d`.
fn drilled(d: f64) -> f64 {
    PLATE - std::f64::consts::PI * d * d / 4.0 * 20.0
}

struct Doc {
    w: Workspace,
    plate: FeatureId,
    hole: FeatureId,
    copy: FeatureId,
    moved: FeatureId,
    aligned: FeatureId,
    scaled: FeatureId,
    /// Zweite Kopie, danach entfernt.
    spare: FeatureId,
    removed: FeatureId,
}

/// Platte 60×60×40, Bohrung mit `dia` als Durchmesser, Kopie, um `weg` in X verschoben, mit der
/// Oberseite am Ursprung ausgerichtet, mit `mal` skaliert; eine zweite Kopie ist wieder entfernt.
fn build() -> Doc {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    for (name, formula, unit) in [
        ("dia", "10", ParamUnit::Length),
        ("weg", "100", ParamUnit::Length),
        ("mal", "2", ParamUnit::Number),
    ] {
        s.document.add_parameter(name, formula, unit, "").unwrap();
    }
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 40.0),
        origin: DVec3::new(-30.0, -30.0, 0.0),
    };
    let plate = s.document.add_feature("Platte", kind).unwrap();
    s.refresh();
    let mut spec = hole(s, body(plate, 0), 30.0);
    spec.formulas.insert(FieldKey::Durchmesser, "dia".into());
    let hole = s.create_hole(spec).unwrap();
    s.select_single_body(Some(0));
    s.copy_bodies();
    let copy = s.paste_bodies().unwrap()[0].feature;
    let spare = s.paste_bodies().unwrap()[0].feature;
    let formula = |key, text: &str| Formulas::from([(key, text.to_string())]);
    let mut change = |kind, formulas| {
        let id = s.add_feature_with(None, kind, formulas).unwrap();
        ok(s, id);
        id
    };
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![body(copy, 0)],
        motion: Motion::Translate {
            space: Space::Design,
            delta: DVec3::new(100.0, 0.0, 0.0),
        },
    });
    let moved = change(kind, formula(FieldKey::X, "weg"));
    let top = face(st(&mut w), body(moved, 0), DVec3::Z);
    let s = st(&mut w);
    let mut change = |kind, formulas| {
        let id = s.add_feature_with(None, kind, formulas).unwrap();
        ok(s, id);
        id
    };
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![body(moved, 0)],
        motion: Motion::Align {
            from: AlignRef::Face(top),
            to: AlignRef::Point(PointRef::Origin),
            flip: false,
            quarter_turns: 0,
        },
    });
    let aligned = change(kind, Formulas::new());
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![body(aligned, 0)],
        point: PointRef::Origin,
        factors: ScaleFactors::Uniform(2.0),
    });
    let scaled = change(kind, formula(FieldKey::Massstab, "mal"));
    let j = s.body_index(body(spare, 0)).unwrap();
    s.set_body_selection(vec![j]);
    s.remove_bodies().unwrap();
    let removed = s.document.features().last().unwrap().id;
    s.set_body_selection(vec![]);
    w.observe_history(false);
    Doc {
        w,
        plate,
        hole,
        copy,
        moved,
        aligned,
        scaled,
        spare,
        removed,
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-3, "{a}, erwartet {b}");
}

/// Maße der Bohrung und der Schritte als Parameter: Eine Änderung geht durch alle Schritte.
#[test]
fn parameters_drive_the_hole_and_the_steps() {
    let mut d = build();
    let s = st(&mut d.w);
    near(volume(s, body(d.hole, 0)), drilled(10.0));
    near(volume(s, body(d.scaled, 0)), drilled(10.0) * 8.0);
    for (name, formula) in [("dia", "12"), ("weg", "150"), ("mal", "3")] {
        let p = s.document.parameters().iter().find(|p| p.name == name);
        let p = p.unwrap().clone();
        let edit = ParamEdit {
            name: p.name,
            formula: formula.into(),
            unit: p.unit,
            comment: String::new(),
        };
        s.document.set_parameter(p.id, edit).unwrap();
    }
    s.refresh();
    for id in [d.hole, d.copy, d.moved, d.aligned, d.scaled, d.removed] {
        ok(s, id);
    }
    near(volume(s, body(d.hole, 0)), drilled(12.0));
    near(volume(s, body(d.scaled, 0)), drilled(12.0) * 27.0);
    let points = s.document.body(body(d.moved, 0)).unwrap().vertices.iter();
    let x = points.map(|(_, v)| v.point.x).fold(f64::MAX, f64::min);
    near(x, 120.0);
}

/// Der Löschplan nennt alles, was an der Bohrung hängt; ein Schritt in der Mitte nur, was folgt.
#[test]
fn the_delete_plan_lists_what_follows() {
    let mut d = build();
    let s = st(&mut d.w);
    let plan = |s: &AppState, id| {
        let mut all = browser::delete_plan(s, id).dependents;
        all.sort();
        all
    };
    let line = [d.moved, d.aligned, d.scaled];
    let mut after_hole = vec![d.copy, d.spare, d.removed];
    after_hole.extend(line);
    after_hole.sort();
    assert_eq!(plan(s, d.hole), after_hole);
    after_hole.push(d.hole);
    after_hole.sort();
    assert_eq!(plan(s, d.plate), after_hole);
    assert_eq!(plan(s, d.copy), line);
    assert_eq!(plan(s, d.aligned), [d.scaled]);
    assert!(plan(s, d.scaled).is_empty());
}

/// Stückliste: ein Eintrag je sichtbarem Körper mit dem Namen seines Ursprungs, Kennung bleibt.
#[test]
fn the_parts_list_knows_the_bodies() {
    let mut d = build();
    let s = st(&mut d.w);
    let rows = s.document.parts_rows();
    let got: Vec<(&str, u32)> = rows.iter().map(|r| (r.name.as_str(), r.qty)).collect();
    assert_eq!(got, [("Platte", 1), ("Platte (1)", 1)]);
    assert_eq!(rows[0].keys, [s.document.body_key(body(d.plate, 0))]);
    assert_eq!(rows[1].keys, [s.document.body_key(body(d.copy, 0))]);
}

/// Baum, Zeitleiste und Suche folgen jedem Körper für sich.
#[test]
fn tree_and_search_follow_each_body() {
    let mut d = build();
    let s = st(&mut d.w);
    let rows = body_row_facts(s);
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Platte", "Platte (1)"]);
    assert_eq!((rows[0].tip, rows[1].tip), (d.hole, d.scaled));
    run_row(s, FindRow::Body(d.scaled, rows[1].index), FindIn::Timeline);
    assert_eq!(
        history_bar::effective_selection(s),
        [d.plate, d.hole, d.copy, d.moved, d.aligned, d.scaled]
    );
    run_row(s, FindRow::Body(d.hole, rows[0].index), FindIn::Timeline);
    assert_eq!(history_bar::effective_selection(s), [d.plate, d.hole]);
    assert_eq!(history_bar::browser_row_of(s, d.copy), Some(d.scaled));
}

/// Die Eigenschaften nennen den Körper beim Namen seines Ursprungs, auch hinter der Bohrung.
#[test]
fn properties_name_the_body() {
    let mut d = build();
    let s = st(&mut d.w);
    let rows = |id| properties::feature_rows(s, s.document.feature(id).unwrap());
    let name = |id| {
        let rows = rows(id);
        let row = rows.iter().find(|(label, _)| *label == tr!("props-body"));
        row.unwrap_or_else(|| panic!("{rows:?}")).1.clone()
    };
    for id in [d.moved, d.aligned, d.scaled] {
        assert_eq!(name(id), "Platte (1)");
    }
    assert_eq!(name(d.removed), "Platte (1) (1)");
    let of_hole = rows(d.hole);
    assert!(of_hole.iter().any(|(l, _)| *l == tr!("hole-type")));
}

/// Rückgängig nennt eine Bohrung nach den anderen Schritten beim Namen, ebenso die Schritte nach
/// ihr.
#[test]
fn undo_names_each_step() {
    let mut d = build();
    let label = |w: &Workspace| w.active_tab().history().undo_label().map(str::to_string);
    let before = undo_len(&mut d.w);
    let s = st(&mut d.w);
    let mut spec = hole(s, body(d.scaled, 0), 25.0);
    spec.feature.diameter = 30.0;
    let second = s.create_hole(spec).unwrap();
    assert_eq!(undo_len(&mut d.w), before + 1);
    assert_eq!(label(&d.w), Some(tr!("feature-label-hole")));
    let s = st(&mut d.w);
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![body(second, 0)],
        point: PointRef::Origin,
        factors: ScaleFactors::Uniform(0.5),
    });
    let label_of_scale = kind.label();
    s.add_feature(None, kind).unwrap();
    assert_eq!(undo_len(&mut d.w), before + 2);
    assert_eq!(label(&d.w), Some(label_of_scale));
    commands::run_action(&mut d.w, Action::Undo);
    commands::run_action(&mut d.w, Action::Undo);
    let s = st(&mut d.w);
    assert!(s.document.feature(second).is_none());
    ok(s, d.scaled);
}

/// Ein gewählter Körper bleibt gewählt, wenn Rückgängig oder Wiederherstellen nur eine Bohrung an
/// ihm wegnimmt oder zurückbringt.
#[test]
fn the_selection_survives_undoing_a_hole() {
    let mut d = build();
    let s = st(&mut d.w);
    let mut spec = hole(s, body(d.scaled, 0), 25.0);
    spec.feature.diameter = 30.0;
    let second = s.create_hole(spec).unwrap();
    let j = s.body_index(body(second, 0)).unwrap();
    s.select_single_body(Some(j));
    undo_len(&mut d.w);
    let chosen = |w: &mut Workspace| {
        let s = st(w);
        s.selected_body.map(|j| s.bodies[j].source)
    };
    commands::run_action(&mut d.w, Action::Undo);
    assert_eq!(chosen(&mut d.w), Some(body(d.scaled, 0)));
    commands::run_action(&mut d.w, Action::Redo);
    assert_eq!(chosen(&mut d.w), Some(body(second, 0)));
}

/// Ein Plug-in-Körper bleibt durch Bohrung und Schritte der Körper seines Plug-ins; die Kopie ist
/// ein eigener.
#[test]
fn a_plugin_body_keeps_its_creator() {
    let mut w = Workspace::new(None, Config::default());
    let s = st(&mut w);
    let id = FeatureId(s.document.next_id());
    let square = [(0.0, 0.0), (60.0, 0.0), (60.0, 60.0), (0.0, 60.0)];
    let outer = square.map(|(x, y)| DVec2::new(x, y));
    let profile = planora_kernel::Profile {
        outer: planora_kernel::ProfileLoop::polygon(&outer).unwrap(),
        holes: Vec::new(),
    };
    let body_of = NewPluginBody {
        recipe: NewRecipe::Extrude {
            frame: Frame::WORLD,
            profile,
            depth: 40.0,
            direction: ExtrudeDirection::OneSide,
        },
        color: None,
        folder: None,
        note: None,
        params: b"x".to_vec().into(),
        probe: None,
    };
    let name = "Teil".to_string();
    let insert = PluginBodyOp::Insert {
        id,
        name,
        body: body_of,
    };
    s.document
        .apply_plugin_bodies("planora.test", "Test", vec![insert])
        .unwrap();
    s.refresh();
    let spec = hole(s, body(id, 0), 30.0);
    let h = s.create_hole(spec).unwrap();
    s.select_single_body(Some(0));
    s.copy_bodies();
    let copy = s.paste_bodies().unwrap()[0];
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![body(h, 0), copy],
        point: PointRef::Origin,
        factors: ScaleFactors::Uniform(2.0),
    });
    let scaled = s.add_feature(None, kind).unwrap();
    assert_eq!(s.document.body_creator(body(scaled, 0)), id);
    assert_eq!(s.document.body_creator(body(scaled, 1)), copy.feature);
    let names: Vec<String> = body_row_facts(s).into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["Teil", "Teil (1)"]);
}
