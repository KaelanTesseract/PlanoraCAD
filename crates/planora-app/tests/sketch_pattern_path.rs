//! Werkzeug „Anordnung auf Pfad“ in der Skizze (TP 12 Etappe 2): Pfad wählen, Laufrichtung,
//! Werte, Griffe, ein Rückgängig-Schritt, Bearbeiten und Abbrechen.

mod common;

use planora_app::sketch_input::FieldKind;
use planora_app::sketch_kinds::ToolKind;
use planora_app::sketch_pattern::PatternGrip;
use planora_app::sketch_state::{Item, Tool, TransformStage};
use planora_app::state::{AppState, StandardPlane};
use planora_feature::SketchPlane;
use planora_math::DVec2;
use planora_sketch::model::{CurveId, CurveKind, Sketch};
use planora_sketch::pattern::{PatternKind, PatternPlan};

const PICK: f64 = 0.5;

struct Rig {
    s: AppState,
    circle: CurveId,
    line: CurveId,
    arc: CurveId,
    apart: CurveId,
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

impl Rig {
    /// Kreis r = 3 bei (0|10); Pfad: Linie 0..40 in X, tangential ein Viertelbogen r = 20;
    /// dazu eine Linie weit weg, deren Ende dem Kreis näher liegt. Der Kreis ist gewählt.
    fn new() -> Rig {
        let mut s = AppState::new();
        let i = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.open_sketch(i).unwrap();
        let (se, sk) = s.session_sketch_mut().unwrap();
        let mut at = |x, y| sk.add_point(x, y).unwrap();
        let m = at(0.0, 10.0);
        let [a, b, c, e] = [at(0.0, 0.0), at(40.0, 0.0), at(40.0, 20.0), at(60.0, 20.0)];
        let [p, q] = [at(300.0, 0.0), at(100.0, 0.0)];
        let circle = sk.add_circle(m, 3.0).unwrap();
        let line = sk.add_line(a, b).unwrap();
        let arc = sk.add_arc(c, b, e).unwrap();
        let apart = sk.add_line(p, q).unwrap();
        se.last_report = Some(sk.solve());
        se.selection = vec![Item::Curve(circle)];
        se.choose_kind(sk, ToolKind::PatternPath);
        s.observe_sketch(false);
        Rig {
            s,
            circle,
            line,
            arc,
            apart,
        }
    }

    fn sk(&self) -> &Sketch {
        self.s.session_sketch().unwrap()
    }

    fn click(&mut self, at: DVec2) {
        let (se, sk) = self.s.session_sketch_mut().unwrap();
        se.click(sk, at, PICK, false).unwrap();
    }

    fn plan(&self) -> PatternPlan {
        let se = self.s.sketch_session.as_ref().unwrap();
        se.pattern_now().expect("Plan")
    }

    fn path(&self) -> (Vec<CurveId>, bool) {
        match self.plan().kind {
            PatternKind::Path { curves, flip, .. } => (curves, flip),
            other => panic!("{other:?}"),
        }
    }

    fn set(&mut self, change: impl FnOnce(&mut PatternKind)) {
        let se = self.s.sketch_session.as_mut().unwrap();
        change(&mut se.pattern.plan.as_mut().unwrap().kind);
    }

    fn type_field(&mut self, kind: FieldKind, text: &str) {
        let scope = self.s.document.param_scope();
        let (se, sk) = self.s.session_sketch_mut().unwrap();
        se.sync_input(sk);
        let found = se.input.fields.iter().position(|f| f.kind == kind);
        se.type_field(found.expect("Feld"), text, &scope);
    }

    fn finish(&mut self) -> Result<(), String> {
        let (se, sf) = self.s.session_draft_mut().unwrap();
        let done = se.finish_pattern(sf);
        self.s.observe_sketch(false);
        done
    }

    fn undo_len(&self) -> usize {
        self.s.sketch_history().unwrap().undo_len()
    }

    /// Mitten aller Kreise, nach x.
    fn centers(&self) -> Vec<DVec2> {
        let sk = self.sk();
        let circles = sk.curves().filter_map(|(_, c)| match c.kind {
            planora_sketch::model::CurveKind::Circle { center, .. } => sk.point_xy(center).ok(),
            _ => None,
        });
        let mut all: Vec<DVec2> = circles.collect();
        all.sort_by(|a, b| a.x.total_cmp(&b.x));
        all
    }
}

fn same(got: &[DVec2], want: &[DVec2]) {
    let near = |(a, b): (&DVec2, &DVec2)| a.distance(*b) < 1e-6;
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(near),
        "{got:?}"
    );
}

#[test]
fn a_click_on_the_path_and_ok_is_one_step() {
    let mut r = Rig::new();
    let steps = r.undo_len();
    r.click(v(20.0, 0.0));
    assert_eq!(r.path(), (vec![r.line, r.arc], false), "mit Tangentenkette");
    r.type_field(FieldKind::PatternCount, "3");
    r.type_field(FieldKind::PatternDistance, "20");
    r.set(|k| {
        if let PatternKind::Path { along, .. } = k {
            *along = false;
        }
    });
    let shown = r.s.sketch_session.as_ref().unwrap();
    assert_eq!(shown.pattern_preview(r.sk()).expect("Vorschau").len(), 2);
    r.finish().unwrap();
    assert_eq!(r.undo_len(), steps + 1);
    same(&r.centers(), &[v(0.0, 10.0), v(20.0, 10.0), v(40.0, 10.0)]);
    assert_eq!(r.sk().patterns().count(), 1);
}

#[test]
fn clicks_remove_and_replace_curves_and_find_the_near_end() {
    let mut r = Rig::new();
    r.click(v(20.0, 0.0));
    r.s.sketch_session
        .as_mut()
        .unwrap()
        .pattern
        .picking_direction = true;
    let arc_middle = v(40.0 + 20.0 * 0.25f64.sin(), 20.0 - 20.0 * 0.25f64.cos());
    r.click(arc_middle);
    assert_eq!(r.path().0, [r.line]);
    // Die letzte Kurve bleibt.
    r.click(v(20.0, 0.0));
    assert_eq!(r.path().0, [r.line]);
    r.click(v(200.0, 0.0));
    assert_eq!(r.path(), (vec![r.apart], true), "beginnt am nahen Ende");
}

#[test]
fn the_template_is_no_path() {
    let mut r = Rig::new();
    r.click(v(3.0, 10.0));
    let se = r.s.sketch_session.as_ref().unwrap();
    assert!(se.pattern.plan.is_none() && se.message.is_some());
    assert_eq!(se.pattern.stage, TransformStage::SetBase);
}

#[test]
fn the_start_must_lie_on_the_path() {
    let mut r = Rig::new();
    r.click(v(20.0, 0.0));
    r.type_field(FieldKind::PatternStart, "1.5");
    assert!(r.finish().is_err());
    // Der Abstand zählt ab dem Anfang des Pfads und muss hinter dem Startpunkt liegen.
    r.type_field(FieldKind::PatternStart, "0.5");
    r.type_field(FieldKind::PatternDistance, "20");
    assert!(r.finish().is_err());
    r.type_field(FieldKind::PatternDistance, "60");
    r.finish().unwrap();
    let (_, p) = r.sk().patterns().next().unwrap();
    assert!(matches!(p.kind, PatternKind::Path { .. }));
}

#[test]
fn editing_changes_the_pattern_and_leaving_keeps_it() {
    let mut r = Rig::new();
    r.click(v(20.0, 0.0));
    r.type_field(FieldKind::PatternDistance, "20");
    r.finish().unwrap();
    let id = r.sk().patterns().next().unwrap().0;
    let before = r.centers();
    let (se, sk) = r.s.session_sketch_mut().unwrap();
    assert!(se.begin_pattern_edit(sk, id));
    assert_eq!(r.path().0, [r.line, r.arc]);
    r.type_field(FieldKind::PatternCount, "2");
    let (se, sk) = r.s.session_sketch_mut().unwrap();
    se.set_tool(sk, Tool::Select);
    assert_eq!(r.centers(), before);
    let (se, sk) = r.s.session_sketch_mut().unwrap();
    assert!(se.begin_pattern_edit(sk, id));
    r.type_field(FieldKind::PatternCount, "2");
    r.finish().unwrap();
    assert_eq!(r.centers().len(), 2);
}

#[test]
fn leaving_the_tool_changes_nothing() {
    let mut r = Rig::new();
    let (steps, curves) = (r.undo_len(), r.sk().curves().count());
    r.click(v(20.0, 0.0));
    let (se, sk) = r.s.session_sketch_mut().unwrap();
    se.set_tool(sk, Tool::Select);
    r.s.observe_sketch(false);
    assert_eq!((r.undo_len(), r.sk().curves().count()), (steps, curves));
    assert!(r.sk().curve(r.circle).is_some());
}

#[test]
fn the_distance_grip_follows_the_path() {
    let mut r = Rig::new();
    r.click(v(20.0, 0.0));
    r.type_field(FieldKind::PatternCount, "2");
    r.type_field(FieldKind::PatternDistance, "10");
    let (se, sk) = r.s.session_sketch_mut().unwrap();
    let handles = se.pattern_handles(sk).expect("Griffe");
    let grip = PatternGrip::Arrow(0);
    let from = handles.arrows[0].expect("Abstandsgriff").0;
    se.begin_pattern_grip(sk, grip, from);
    se.pattern_grip_to(sk, from + v(15.0, 0.0));
    se.end_pattern_grip();
    let got = r.plan().values[0];
    assert!((got - 25.0).abs() < 1e-6, "{got}");
}

#[test]
fn the_grip_stands_at_the_copy_and_stops_at_the_start_point() {
    let mut r = Rig::new();
    r.click(v(200.0, 0.0));
    r.type_field(FieldKind::PatternCount, "2");
    r.type_field(FieldKind::PatternStart, "0.25");
    r.type_field(FieldKind::PatternDistance, "80");
    let (se, sk) = r.s.session_sketch_mut().unwrap();
    let from = se.pattern_handles(sk).expect("Griffe").arrows[0].unwrap().0;
    // Der Pfad läuft von (100|0) nach (300|0): 80 − 50 = 30 mm neben dem Kreis.
    assert!(from.distance(v(30.0, 10.0)) < 1e-6, "{from}");
    let grip = PatternGrip::Arrow(0);
    se.begin_pattern_grip(sk, grip, from);
    se.pattern_grip_to(sk, from - v(90.0, 0.0));
    se.end_pattern_grip();
    let got = r.plan().values[0];
    assert!(got > 50.0 && got < 50.1, "{got}");
}

#[test]
fn a_click_takes_the_whole_path_across_corners_up_to_a_branch() {
    let mut r = Rig::new();
    let (_, sk) = r.s.session_sketch_mut().unwrap();
    let CurveKind::Arc { end, .. } = sk.curve(r.arc).unwrap().kind else {
        panic!()
    };
    let up = sk.add_point(60.0, 50.0).unwrap();
    let left = sk.add_point(30.0, 70.0).unwrap();
    let riser = sk.add_line(end, up).unwrap();
    let corner = sk.add_line(up, left).unwrap();
    r.click(v(60.0, 40.0));
    let mut got = r.path().0;
    got.sort();
    assert_eq!(got, [r.line, r.arc, riser, corner], "über die Ecke");
    // An einer Verzweigung ist Schluss: Welcher Ast gemeint ist, sagt ein weiterer Klick.
    let mut r2 = Rig::new();
    let (_, sk) = r2.s.session_sketch_mut().unwrap();
    let CurveKind::Arc { end, .. } = sk.curve(r2.arc).unwrap().kind else {
        panic!()
    };
    let up = sk.add_point(60.0, 50.0).unwrap();
    let ends = [30.0, 90.0].map(|x| sk.add_point(x, 70.0).unwrap());
    let riser = sk.add_line(end, up).unwrap();
    for e in ends {
        sk.add_line(up, e).unwrap();
    }
    r2.click(v(20.0, 0.0));
    let mut got = r2.path().0;
    got.sort();
    assert_eq!(got, [r2.line, r2.arc, riser]);
}

/// M-D3: Der Abstand auf einem Pfad heißt in der Maßliste „Abstand“, nicht „Abstand 1“ (es gibt
/// nur einen; „Abstand 1“ gehört zum Rechteckmuster mit zwei Richtungen).
#[test]
fn the_path_distance_is_not_called_distance_one() {
    let mut r = Rig::new();
    r.click(v(20.0, 0.0));
    r.type_field(FieldKind::PatternDistance, "20");
    r.finish().unwrap();
    let sk = r.sk();
    let names: Vec<String> = sk
        .constraints()
        .filter(|(_, c)| {
            matches!(
                c.kind,
                planora_sketch::constraint::ConstraintKind::PatternValue(..)
            )
        })
        .map(|(_, c)| planora_app::sketch_view::constraint_name(sk, &c.kind, false))
        .collect();
    assert!(!names.is_empty(), "das Maß steht in der Liste");
    for n in &names {
        assert!(
            !n.starts_with("Abstand 1 ") && !n.starts_with("Abstand 2 "),
            "{n}"
        );
    }
    assert!(names.iter().any(|n| n.starts_with("Abstand ")), "{names:?}");
}

/// M-D5: Auch im Skizzenmuster bleibt eine von Hand gesetzte Richtung („Umkehren“), wenn danach
/// eine Kurve herausfällt oder dazukommt.
#[test]
fn a_manual_flip_survives_another_click() {
    let mut r = Rig::new();
    r.click(v(20.0, 0.0));
    let auto = r.path().1;
    r.set(|k| {
        if let PatternKind::Path { flip, .. } = k {
            *flip = !auto;
        }
    });
    r.s.sketch_session
        .as_mut()
        .unwrap()
        .pattern
        .picking_direction = true;
    let arc_middle = v(40.0 + 20.0 * 0.25f64.sin(), 20.0 - 20.0 * 0.25f64.cos());
    r.click(arc_middle);
    assert_eq!(r.path(), (vec![r.line], !auto), "die Richtung bleibt");
}
