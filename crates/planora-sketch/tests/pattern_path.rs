//! Anordnung auf einem Pfad in der Skizze (TP 12 E2), dieselbe Rechnung wie im Modell.

use planora_math::{DVec2, Frame, Tolerance};
use planora_sketch::*;

fn sketch() -> Sketch {
    Sketch::new(Frame::WORLD, "S", Tolerance::default())
}

/// Linie 40 mm in X, dann Viertelbogen r = 20 nach +Y.
fn track(s: &mut Sketch) -> [CurveId; 2] {
    let [a, b, c, e] = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (60.0, 20.0)]
        .map(|(x, y)| s.add_point(x, y).unwrap());
    [s.add_line(a, b).unwrap(), s.add_arc(c, b, e).unwrap()]
}

/// Waagerechte Linie der Länge 4 mit der Mitte `m`.
fn dash(s: &mut Sketch, m: (f64, f64)) -> CurveId {
    let a = s.add_point(m.0 - 2.0, m.1).unwrap();
    let b = s.add_point(m.0 + 2.0, m.1).unwrap();
    s.add_line(a, b).unwrap()
}

fn on_path(curves: &[CurveId]) -> PatternKind {
    PatternKind::Path {
        curves: curves.to_vec(),
        extent: false,
        symmetric: false,
        flip: false,
        along: true,
    }
}

fn plan(kind: PatternKind, source: CurveId, n: u32, value: f64) -> PatternPlan {
    PatternPlan {
        kind,
        sources: vec![source],
        counts: [n, 1],
        values: [value, 0.0],
        suppressed: vec![],
    }
}

fn ends(s: &Sketch, c: CurveId) -> [DVec2; 2] {
    let CurveKind::Line { a, b } = s.curve(c).unwrap().kind else {
        panic!()
    };
    [a, b].map(|p| s.point_xy(p).unwrap())
}

fn middles(s: &Sketch, id: PatternId) -> Vec<DVec2> {
    let all = s.pattern(id).unwrap().instances.iter();
    all.map(|i| {
        let [a, b] = ends(s, i.curves[0]);
        (a + b) * 0.5
    })
    .collect()
}

fn near(a: DVec2, x: f64, y: f64) -> bool {
    (a - DVec2::new(x, y)).length() < 2e-3
}

#[test]
fn instances_follow_and_turn_with_the_path() {
    let mut s = sketch();
    let path = track(&mut s);
    let src = dash(&mut s, (10.0, 10.0));
    let id = s.add_pattern(&plan(on_path(&path), src, 4, 20.0)).unwrap();
    // Wie der Punkt (10,10) im Modell, in Fusion gemessen.
    let m = middles(&s, id);
    assert!(near(m[0], 30.0, 10.0) && near(m[1], 50.0, 10.0));
    assert!(near(m[2], 58.415, 14.597), "{}", m[2]);
    let last = s.pattern(id).unwrap().instances[2].curves[0];
    let [a, b] = ends(&s, last);
    assert!(near((b - a) / 4.0, 0.5403, 0.8415));

    let mut same = s.pattern_plan(id).unwrap();
    let PatternKind::Path { along, .. } = &mut same.kind else {
        panic!()
    };
    *along = false;
    s.edit_pattern(id, &same).unwrap();
    let [a, b] = ends(&s, last);
    assert!(near(b - a, 4.0, 0.0));
    assert!(near(middles(&s, id)[2], 66.829, 19.194));
}

#[test]
fn a_longer_path_moves_the_instances() {
    let mut s = sketch();
    let (a, b) = (s.add_point(0.0, 0.0), s.add_point(40.0, 0.0));
    let (a, b) = (a.unwrap(), b.unwrap());
    let line = s.add_line(a, b).unwrap();
    let src = dash(&mut s, (0.0, 5.0));
    let mut p = plan(on_path(&[line]), src, 3, 40.0);
    p.values[1] = 0.25;
    let id = s.add_pattern(&p).unwrap();
    s.add_constraint(ConstraintKind::Fixed(a, 0.0, 0.0))
        .unwrap();
    s.add_constraint(ConstraintKind::Fixed(b, 0.0, 80.0))
        .unwrap();
    s.solve();
    // Der Startpunkt wandert mit der Länge auf 20, der Abstand 40 zählt weiter ab dem Anfang.
    let m = middles(&s, id);
    assert!(near(m[0], 0.0, 25.0) && near(m[1], 0.0, 45.0), "{m:?}");
}

#[test]
fn a_circle_closes_exactly() {
    let mut s = sketch();
    let c = s.add_point(0.0, 0.0).unwrap();
    let circle = s.add_circle(c, 20.0).unwrap();
    let src = dash(&mut s, (25.0, 0.0));
    let mut kind = on_path(&[circle]);
    if let PatternKind::Path { extent, .. } = &mut kind {
        *extent = true;
    }
    let turn = 40.0 * std::f64::consts::PI;
    let id = s.add_pattern(&plan(kind, src, 5, turn)).unwrap();
    let m = middles(&s, id);
    assert!(near(m[0], 0.0, 25.0) && near(m[1], -25.0, 0.0), "{m:?}");
    let last = s.pattern(id).unwrap().instances[3].curves[0];
    for (p, q) in ends(&s, last).into_iter().zip(ends(&s, src)) {
        assert!((p - q).length() < 1e-9);
    }
}

#[test]
fn symmetric_counts_like_the_model() {
    let mut s = sketch();
    let path = track(&mut s);
    let src = dash(&mut s, (20.0, 5.0));
    let mut kind = on_path(&path);
    if let PatternKind::Path { symmetric, .. } = &mut kind {
        *symmetric = true;
    }
    let mut p = plan(kind, src, 4, 40.0);
    p.values[1] = 0.3;
    let id = s.add_pattern(&p).unwrap();
    let at: Vec<i32> = s
        .pattern(id)
        .unwrap()
        .instances
        .iter()
        .map(|i| i.at[0])
        .collect();
    assert_eq!(at, [-2, -1, 1]);
}

#[test]
fn bad_paths_are_refused() {
    let mut s = sketch();
    let [line, arc] = track(&mut s);
    let far = dash(&mut s, (0.0, 90.0));
    let src = dash(&mut s, (0.0, 5.0));
    let problem = |s: &Sketch, p: &PatternPlan| s.pattern_transforms(p).unwrap_err();
    let good = plan(on_path(&[line, arc]), src, 3, 10.0);
    let with = |kind| PatternPlan {
        kind,
        ..good.clone()
    };
    assert_eq!(problem(&s, &with(on_path(&[]))), PatternProblem::BadPath);
    assert_eq!(
        problem(&s, &with(on_path(&[line, far]))),
        PatternProblem::BadPath
    );
    for (value, start, wanted) in [
        (0.0, 0.0, PatternProblem::ZeroStep),
        (-5.0, 0.0, PatternProblem::ZeroStep),
        (5.0, 1.5, PatternProblem::BadStart),
        (5.0, f64::NAN, PatternProblem::BadStart),
        (20.0, 0.5, PatternProblem::BeforeStart),
    ] {
        let p = PatternPlan {
            values: [value, start],
            ..good.clone()
        };
        assert_eq!(problem(&s, &p), wanted);
    }
    let own = plan(on_path(&[line, arc]), arc, 3, 10.0);
    assert_eq!(problem(&s, &own), PatternProblem::PathIsSource);
    // Ein Exemplar darf kein Pfad sein.
    let id = s.add_pattern(&good).unwrap();
    let copy = s.pattern(id).unwrap().instances[0].curves[0];
    let other = PatternPlan {
        sources: vec![far],
        ..with(on_path(&[copy]))
    };
    assert_eq!(problem(&s, &other), PatternProblem::InstanceAsSource);
    // Der Pfad darf nicht an einem eigenen Exemplar hängen.
    let CurveKind::Line { a, .. } = s.curve(line).unwrap().kind else {
        panic!()
    };
    let CurveKind::Line { a: own, .. } = s.curve(copy).unwrap().kind else {
        panic!()
    };
    assert!(
        s.add_constraint(ConstraintKind::Coincident(a, own))
            .is_err()
    );
}

#[test]
fn deleting_the_path_keeps_the_curves() {
    let mut s = sketch();
    let path = track(&mut s);
    let src = dash(&mut s, (0.0, 5.0));
    let id = s.add_pattern(&plan(on_path(&path), src, 3, 10.0)).unwrap();
    let copies: Vec<_> = s
        .pattern(id)
        .unwrap()
        .instances
        .iter()
        .map(|i| i.curves[0])
        .collect();
    s.remove_curve(path[1]).unwrap();
    assert!(s.pattern(id).is_none());
    assert!(copies.iter().all(|&c| s.curve(c).is_some()));
}

#[test]
fn data_round_trip_and_values() {
    let mut s = sketch();
    let path = track(&mut s);
    let src = dash(&mut s, (0.0, 5.0));
    let id = s.add_pattern(&plan(on_path(&path), src, 3, 10.0)).unwrap();
    let back = Sketch::from_data(s.to_data()).unwrap();
    assert_eq!(back.pattern(id), s.pattern(id));
    // Startpunkt und Anzahl laufen als Maße, damit Formeln gehen.
    let values = s.pattern(id).unwrap().values.clone();
    assert_eq!(values.len(), 3);
    s.set_constraint_value(values[0], 5.0).unwrap();
    assert!(s.set_constraint_value(values[2], 0.5).is_err());
    s.set_constraint_value(values[1], 60.0).unwrap();
    s.set_constraint_value(values[2], 0.5).unwrap();
    assert!(s.set_constraint_value(values[2], 1.2).is_err());
    let plan = s.pattern_plan(id).unwrap();
    assert_eq!((plan.counts[0], plan.values), (5, [60.0, 0.5]));
    assert_eq!(s.pattern(id).unwrap().instances.len(), 4);

    let mut bad = s.to_data();
    let PatternKind::Path { curves, .. } = &mut bad.patterns[0].kind else {
        panic!()
    };
    curves[0] = CurveId::from_index(999);
    assert!(Sketch::from_data(bad).is_err());
}

#[test]
fn a_dragged_instance_reads_back_its_distance() {
    use planora_math::DVec3;
    use planora_sketch::path::PathRun;
    let mut s = sketch();
    let curves = track(&mut s);
    let path = s.pattern_path(&curves, false).unwrap();
    let near = DVec3::new(10.0, 4.0, 0.0);
    for along in [false, true] {
        for start in [0.0, 0.25] {
            let run = PathRun { start, along, near };
            for d in [0.0, 12.0, 25.0, 38.0, 50.0] {
                let at = run.motion(&path, d).transform_point3(near);
                let back = run.travel(&path, at);
                assert!((back - d).abs() < 1e-6, "{along} {start} {d} {back}");
            }
        }
    }
    // Hinter dem Ende läuft der Pfad gerade weiter.
    let run = PathRun {
        start: 0.0,
        along: false,
        near,
    };
    let d = path.length() + 15.0;
    let at = run.motion(&path, d).transform_point3(near);
    assert!((run.travel(&path, at) - d).abs() < 1e-6);
}

fn line(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> CurveId {
    let [a, b] = [a, b].map(|(x, y)| s.add_point(x, y).unwrap());
    s.add_line(a, b).unwrap()
}

fn path_of(s: &Sketch, id: PatternId) -> Vec<CurveId> {
    s.pattern(id).expect("Muster bleibt").kind.guides()
}

/// Rundung und Fase an einer Ecke des Pfads: Das neue Stück gehört zum Pfad.
#[test]
fn a_rounded_or_cut_corner_stays_on_the_path() {
    for round in [true, false] {
        let mut s = sketch();
        let [a, b, c] =
            [(0.0, 0.0), (40.0, 0.0), (40.0, 40.0)].map(|(x, y)| s.add_point(x, y).unwrap());
        let path = [s.add_line(a, b).unwrap(), s.add_line(b, c).unwrap()];
        let src = dash(&mut s, (0.0, 5.0));
        let id = s.add_pattern(&plan(on_path(&path), src, 3, 25.0)).unwrap();
        let picks = [
            CurvePick {
                curve: path[0],
                at: DVec2::new(30.0, 0.0),
            },
            CurvePick {
                curve: path[1],
                at: DVec2::new(40.0, 10.0),
            },
        ];
        let new = if round {
            let plan = s.fillet_plan(picks[0], picks[1], 5.0).unwrap();
            s.add_fillet(&plan, None).unwrap().arc
        } else {
            let kind = ChamferKind::Equal(5.0);
            let plan = s.chamfer_plan(picks[0], picks[1], kind).unwrap();
            s.add_chamfer(&plan).unwrap().line
        };
        assert_eq!(path_of(&s, id), [path[0], path[1], new]);
        assert_eq!(s.solve().status, SolveStatus::Solved);
        // Das dritte Exemplar (50 mm) liegt hinter der Ecke auf der zweiten Linie, um ein Viertel
        // gedreht: Pfadpunkt (40 | 5 + Rest), die Vorlage lag 5 mm links vom Pfad.
        let corner = if round {
            2.5 * std::f64::consts::PI
        } else {
            50f64.sqrt()
        };
        let last = middles(&s, id)[1];
        assert!(near(last, 35.0, 5.0 + 50.0 - 35.0 - corner), "{last:?}");
    }
}

/// Brechen ändert den Verlauf nicht: Alle Teile bleiben im Pfad, die Exemplare liegen gleich.
#[test]
fn a_broken_path_keeps_its_course() {
    let mut s = sketch();
    let path = track(&mut s);
    let src = dash(&mut s, (0.0, 5.0));
    let id = s.add_pattern(&plan(on_path(&path), src, 4, 20.0)).unwrap();
    let before = middles(&s, id);
    line(&mut s, (20.0, -5.0), (20.0, 5.0));
    let parts = s.break_curve(path[0], DVec2::new(10.0, 0.0)).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(path_of(&s, id), [path[0], path[1], parts[1]]);
    assert_eq!(s.solve().status, SolveStatus::Solved);
    for (a, b) in before.iter().zip(middles(&s, id)) {
        assert!(near(b, a.x, a.y), "{a:?} {b:?}");
    }
}

/// Wo der Pfad danach anders liefe oder eine Lücke hätte, löst sich das Muster auf; die
/// Exemplare bleiben liegen.
#[test]
fn a_gap_or_another_start_dissolves_the_pattern() {
    let mut s = sketch();
    let path = line(&mut s, (0.0, 0.0), (60.0, 0.0));
    let src = dash(&mut s, (0.0, 5.0));
    let id = s
        .add_pattern(&plan(on_path(&[path]), src, 3, 20.0))
        .unwrap();
    let copy = s.pattern(id).unwrap().instances[1].curves[0];
    line(&mut s, (25.0, -5.0), (25.0, 5.0));
    line(&mut s, (35.0, -5.0), (35.0, 5.0));
    s.trim(path, DVec2::new(30.0, 0.0)).unwrap();
    assert!(s.pattern(id).is_none());
    assert_eq!(ends(&s, copy)[0].x, 38.0);

    let mut s = sketch();
    let c = s.add_point(0.0, 0.0).unwrap();
    let circle = s.add_circle(c, 20.0).unwrap();
    let src = dash(&mut s, (30.0, 0.0));
    let id = s
        .add_pattern(&plan(on_path(&[circle]), src, 3, 20.0))
        .unwrap();
    line(&mut s, (0.0, -30.0), (0.0, 30.0));
    s.break_curve(circle, DVec2::new(20.0, 0.0)).unwrap();
    assert!(s.pattern(id).is_none());
}

/// Kürzen und Dehnen am Ende: Das Muster folgt dem Pfad weiter.
#[test]
fn a_trimmed_or_extended_end_keeps_the_pattern() {
    let mut s = sketch();
    let path = line(&mut s, (0.0, 0.0), (60.0, 0.0));
    let src = dash(&mut s, (0.0, 5.0));
    let id = s
        .add_pattern(&plan(on_path(&[path]), src, 3, 20.0))
        .unwrap();
    line(&mut s, (45.0, -5.0), (45.0, 5.0));
    s.trim(path, DVec2::new(55.0, 0.0)).unwrap();
    line(&mut s, (80.0, -5.0), (80.0, 5.0));
    assert_eq!(path_of(&s, id), [path]);
    assert_eq!(s.solve().status, SolveStatus::Solved);
    assert!(near(middles(&s, id)[1], 40.0, 5.0));
}

/// Rechteck 40 × 30 als geschlossener Pfad ab der Linie (0 | 0)–(40 | 0).
fn rectangle(s: &mut Sketch) -> [CurveId; 4] {
    let p = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)]
        .map(|(x, y)| s.add_point(x, y).unwrap());
    [0, 1, 2, 3].map(|i| s.add_line(p[i], p[(i + 1) % 4]).unwrap())
}

/// Lagen in Fusion gemessen (M-D6), 8 Kopien im Abstand 12: Der Pfad behält seine vier Linien, ist
/// nach Rundung oder Fase offen und beginnt am freien Ende der ersten. Nur den Sprung am Ende der
/// ersten Linie bei Ecke (0 | 0) macht PlanoraCAD nicht nach, dort läuft der Pfad weiter.
#[test]
fn a_closed_path_opens_at_a_rounded_or_cut_corner() {
    let at_start = [
        (12.0, 0.0),
        (24.0, 0.0),
        (35.0, 1.0),
        (35.0, 13.0),
        (35.0, 25.0),
        (28.0, 30.0),
        (16.0, 30.0),
        (4.0, 30.0),
    ];
    let at_second = [
        (-12.0, 0.0),
        (-24.0, 0.0),
        (-35.0, 1.0),
        (-35.0, 13.0),
        (-35.0, 25.0),
        (-28.0, 30.0),
        (-16.0, 30.0),
        (-4.0, 30.0),
    ];
    for round in [true, false] {
        for (picks, want) in [
            ([(0, 10.0, 0.0), (3, 0.0, 10.0)], at_start),
            ([(0, 30.0, 0.0), (1, 40.0, 10.0)], at_second),
        ] {
            let mut s = sketch();
            let path = rectangle(&mut s);
            let src = dash(&mut s, (0.0, 0.0));
            let mut kind = on_path(&path);
            if let PatternKind::Path { along, .. } = &mut kind {
                *along = false;
            }
            let id = s.add_pattern(&plan(kind, src, 9, 12.0)).unwrap();
            assert!(near(middles(&s, id)[3], 40.0, 8.0));
            let [a, b] = picks.map(|(i, x, y): (usize, f64, f64)| CurvePick {
                curve: path[i],
                at: DVec2::new(x, y),
            });
            if round {
                let plan = s.fillet_plan(a, b, 5.0).unwrap();
                s.add_fillet(&plan, None).unwrap();
            } else {
                let plan = s.chamfer_plan(a, b, ChamferKind::Equal(5.0)).unwrap();
                s.add_chamfer(&plan).unwrap();
            }
            assert!(s.pattern(id).is_some(), "das Muster bleibt");
            assert_eq!(path_of(&s, id), path);
            assert_eq!(s.solve().status, SolveStatus::Solved);
            let got = middles(&s, id);
            for (g, (x, y)) in got.iter().zip(want) {
                assert!(near(*g, x, y), "{got:?} statt {want:?}");
            }
        }
    }
}
