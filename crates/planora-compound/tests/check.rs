use planora_compound::*;
use planora_kernel::{Profile, ProfileLoop};
use planora_math::{DVec2, DVec3, Frame};

fn profile() -> Profile {
    let sq = [
        DVec2::new(0.0, 0.0),
        DVec2::new(1.0, 0.0),
        DVec2::new(1.0, 1.0),
        DVec2::new(0.0, 1.0),
    ];
    Profile {
        outer: ProfileLoop::polygon(&sq).unwrap(),
        holes: vec![],
    }
}

fn shape(key: &str, op: StepOp) -> Step {
    Step::Shape(ShapeStep {
        key: key.into(),
        op,
        shape: Shape::Extrude {
            frame: Frame::from_origin_normal(DVec3::ZERO, DVec3::Z),
            profile: profile(),
            depth: 1.0,
            direction: Direction::OneSide,
            taper_deg: 0.0,
        },
        copies: Copies::Once,
    })
}

fn with(step: Step, f: impl FnOnce(&mut ShapeStep)) -> Step {
    let Step::Shape(mut s) = step else { panic!() };
    f(&mut s);
    Step::Shape(s)
}

fn blend(key: &str, n: usize, size: f64) -> BlendStep {
    let p = FacePick {
        key: "a".into(),
        instance: None,
        face: FaceKind::Top,
    };
    BlendStep {
        key: key.into(),
        edges: vec![EdgePick { a: p.clone(), b: p }; n],
        size,
    }
}

fn recipe(steps: Vec<Step>) -> CompoundRecipe {
    CompoundRecipe { steps }
}

fn err(steps: Vec<Step>) -> CompoundError {
    check_structure(&recipe(steps)).unwrap_err()
}

fn base() -> Step {
    shape("a", StepOp::New)
}

#[test]
fn valid_recipe_passes() {
    let r = recipe(vec![
        base(),
        shape("b", StepOp::Cut),
        Step::Fillet(blend("c", 1, 0.1)),
        Step::Chamfer(blend("d", 1, 0.1)),
    ]);
    assert_eq!(check_structure(&r), Ok(()));
}

#[test]
fn empty() {
    let e = err(vec![]);
    assert_eq!(
        (e.step, e.kind, e.unsupported),
        (0, ErrorKind::Empty, false)
    );
}

#[test]
fn first_not_new() {
    let e = err(vec![shape("a", StepOp::Join)]);
    assert_eq!((e.step, e.kind), (1, ErrorKind::FirstNotNew));
    assert_eq!(e.key, "a");
}

#[test]
fn later_new_reports_step_three() {
    let e = err(vec![
        base(),
        shape("b", StepOp::Join),
        shape("c", StepOp::New),
    ]);
    assert_eq!(
        (e.step, e.kind, e.key.as_str()),
        (3, ErrorKind::LaterNew, "c")
    );
}

#[test]
fn first_is_blend() {
    let e = err(vec![Step::Fillet(blend("a", 1, 0.1))]);
    assert_eq!((e.step, e.kind), (1, ErrorKind::FirstIsBlend));
}

#[test]
fn bad_keys() {
    for k in ["", "A", "a b", "ä", "a.b", &"x".repeat(65)] {
        let e = err(vec![shape(k, StepOp::New)]);
        assert_eq!((e.step, e.kind), (1, ErrorKind::BadKey), "{k:?}");
    }
    assert!(check_structure(&recipe(vec![shape(&"x".repeat(64), StepOp::New)])).is_ok());
    assert!(check_structure(&recipe(vec![shape("a-b_9", StepOp::New)])).is_ok());
}

#[test]
fn duplicate_key_including_blend() {
    let e = err(vec![base(), Step::Fillet(blend("a", 1, 0.1))]);
    assert_eq!((e.step, e.kind), (2, ErrorKind::DuplicateKey));
}

#[test]
fn step_limit_boundary() {
    let many = |n: usize| {
        let mut v = vec![base()];
        v.extend((1..n).map(|i| shape(&format!("s{i}"), StepOp::Join)));
        recipe(v)
    };
    assert!(check_structure(&many(MAX_STEPS)).is_ok());
    let e = check_structure(&many(MAX_STEPS + 1)).unwrap_err();
    assert_eq!((e.step, e.kind), (0, ErrorKind::TooManySteps));
}

#[test]
fn edge_pick_limit_boundary() {
    assert!(
        check_structure(&recipe(vec![
            base(),
            Step::Fillet(blend("b", MAX_EDGE_PICKS, 0.1))
        ]))
        .is_ok()
    );
    let e = err(vec![
        base(),
        Step::Fillet(blend("b", MAX_EDGE_PICKS + 1, 0.1)),
    ]);
    assert_eq!((e.step, e.kind), (2, ErrorKind::TooManyEdgePicks));
}

#[test]
fn bad_numbers() {
    let e = err(vec![with(base(), |s| {
        if let Shape::Extrude { taper_deg, .. } = &mut s.shape {
            *taper_deg = 89.0;
        }
    })]);
    assert_eq!((e.step, e.kind), (1, ErrorKind::BadTaper(89.0)));
    assert!(
        check_structure(&recipe(vec![with(base(), |s| {
            if let Shape::Extrude { taper_deg, .. } = &mut s.shape {
                *taper_deg = -88.9;
            }
        })]))
        .is_ok()
    );
    for d in [0.0, f64::NAN, -1.0, 1e-6] {
        let e = err(vec![with(base(), |s| {
            if let Shape::Extrude { depth, .. } = &mut s.shape {
                *depth = d;
            }
        })]);
        assert!(matches!(e.kind, ErrorKind::BadDepth(_)));
    }
    for z in [0.0, f64::INFINITY, 1e-6] {
        let e = err(vec![base(), Step::Chamfer(blend("b", 1, z))]);
        assert!(matches!(e.kind, ErrorKind::BadSize(_)));
    }
}

#[test]
fn grid_errors() {
    let grid = |c1, c2, s1, s2| {
        with(base(), move |s| {
            s.copies = Copies::Grid {
                count1: c1,
                count2: c2,
                step1: s1,
                step2: s2,
            }
        })
    };
    for g in [
        grid(0, 1, 1.0, 1.0),
        grid(1, 0, 1.0, 1.0),
        grid(1, 1, 0.0, 1.0),
        grid(1, 1, 1.0, f64::NAN),
    ] {
        assert_eq!(err(vec![g]).kind, ErrorKind::BadGrid);
    }
    let e = err(vec![with(base(), |s| s.copies = Copies::At(vec![]))]);
    assert_eq!((e.step, e.kind), (1, ErrorKind::BadGrid));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let at = Copies::At(vec![DVec3::ZERO, DVec3::new(1.0, bad, 0.0)]);
        let e = err(vec![with(base(), move |s| s.copies = at)]);
        assert_eq!((e.step, e.kind), (1, ErrorKind::BadGrid));
    }
}

#[test]
fn copy_limit_boundary() {
    let grid = |c1, c2| {
        with(base(), move |s| {
            s.copies = Copies::Grid {
                count1: c1,
                count2: c2,
                step1: 1.0,
                step2: 1.0,
            }
        })
    };
    assert!(check_structure(&recipe(vec![grid(100, 100)])).is_ok());
    let e = err(vec![grid(100, 100), shape("b", StepOp::Join)]);
    assert_eq!((e.step, e.kind), (0, ErrorKind::TooManyCopies));
    let e = err(vec![grid(u32::MAX, u32::MAX)]);
    assert_eq!(e.kind, ErrorKind::TooManyCopies);
    let e = err(vec![with(base(), |s| {
        s.copies = Copies::At(vec![DVec3::ZERO; MAX_COPIES + 1])
    })]);
    assert_eq!(e.kind, ErrorKind::TooManyCopies);
}

#[test]
fn point_count_counts_profile_segments() {
    // Quadrat: vier Linien je 2 Punkte; zwei Formteile.
    let r = recipe(vec![base(), shape("b", StepOp::Join)]);
    assert_eq!(r.point_count(), 16);
}
