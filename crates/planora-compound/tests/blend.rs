//! Verrunden und Fase in der Verbund-Anleitung (`edge-pick`).

use planora_compound::*;
use planora_kernel::{AnalyticKernel, Profile, ProfileLoop, Solid, validate};
use planora_math::{DVec2, DVec3, Frame, PI};
use std::collections::BTreeSet;

fn vol(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1)),
        holes: vec![],
    }
}

fn circle(cx: f64, cy: f64, r: f64) -> ProfileLoop {
    ProfileLoop::circle(DVec2::new(cx, cy), r)
}

fn extrude(
    key: &str,
    op: StepOp,
    z: f64,
    profile: Profile,
    depth: f64,
    reverse: bool,
    copies: Copies,
) -> Step {
    Step::Shape(ShapeStep {
        key: key.into(),
        op,
        shape: Shape::Extrude {
            frame: Frame {
                origin: DVec3::new(0.0, 0.0, z),
                ..Frame::WORLD
            },
            profile,
            depth,
            direction: if reverse {
                Direction::Reverse
            } else {
                Direction::OneSide
            },
            taper_deg: 0.0,
        },
        copies,
    })
}

fn block(w: f64, h: f64) -> Step {
    extrude(
        "block",
        StepOp::New,
        0.0,
        rect(0.0, 0.0, w, w),
        h,
        false,
        Copies::Once,
    )
}

fn pick(key: &str, face: FaceKind) -> FacePick {
    FacePick {
        key: key.into(),
        instance: None,
        face,
    }
}

fn edge(a: FacePick, b: FacePick) -> EdgePick {
    EdgePick { a, b }
}

fn blend(key: &str, edges: Vec<EdgePick>, size: f64) -> BlendStep {
    BlendStep {
        key: key.into(),
        edges,
        size,
    }
}

fn build_ok(steps: Vec<Step>) -> Solid {
    let s = build(
        &AnalyticKernel::default(),
        &CompoundRecipe { steps },
        None,
        Some(&blend_volume_check),
    )
    .unwrap();
    validate(&s).expect("gültig");
    assert_eq!(s.shell_count(), 1);
    s
}

fn build_err(steps: Vec<Step>) -> CompoundError {
    build(
        &AnalyticKernel::default(),
        &CompoundRecipe { steps },
        None,
        Some(&blend_volume_check),
    )
    .unwrap_err()
}

fn roles(s: &Solid) -> BTreeSet<String> {
    s.faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref())
        .inspect(|t| assert_eq!(t.origin, 0, "Herkunft bleibt dem Aufrufer"))
        .map(|t| t.role.clone())
        .collect()
}

/// Block 40 × 40 × 20 mit quadratischer Tasche 30 × 30, 15 tief.
fn block_mit_tasche() -> Vec<Step> {
    vec![
        block(40.0, 20.0),
        extrude(
            "tasche",
            StepOp::Cut,
            20.0,
            rect(5.0, 5.0, 35.0, 35.0),
            15.0,
            true,
            Copies::Once,
        ),
    ]
}

#[test]
fn taschenboden_gerundet() {
    let before = vol(&build_ok(block_mit_tasche()));
    let mut steps = block_mit_tasche();
    steps.push(Step::Fillet(blend(
        "rundung",
        vec![edge(
            pick("tasche", FaceKind::Bottom),
            pick("tasche", FaceKind::AllSides),
        )],
        2.0,
    )));
    let s = build_ok(steps);
    let added = vol(&s) - before;
    // Je Kante bleibt r²·(1 − π/4) mal Länge stehen; an den vier Ecken überlappen sich die
    // Streifen im 2 × 2-Quadrat (Gehrung), dort zählt nur die kleinere der beiden Höhen:
    // Überlappung = ∫₀² f(t)·2t dt mit f(t) = 2 − √(4 − (2 − t)²).
    let r = 2.0_f64;
    let area = r * r * (1.0 - PI / 4.0);
    let n = 200_000;
    let overlap: f64 = (0..n)
        .map(|i| {
            let t = (f64::from(i) + 0.5) * r / f64::from(n);
            (r - (r * r - (r - t) * (r - t)).sqrt()) * 2.0 * t * r / f64::from(n)
        })
        .sum();
    let expect = 4.0 * 30.0 * area - 4.0 * overlap;
    assert!(added > 0.0, "Material bleibt stehen: {added}");
    assert!(
        (added - expect).abs() / expect < 0.02,
        "{added} != {expect}"
    );
    let r = roles(&s);
    assert!(r.contains("rundung/Rundung 1"), "{r:?}");
    assert!(r.contains("tasche/Boden"), "{r:?}");
    assert!(
        !r.iter().any(|x| x.starts_with("rundung/tasche")),
        "alte Rollen bleiben unverändert: {r:?}"
    );
    // Alle Kanten zwischen Boden und Wänden sind weg.
    let rest = s.edges_between(
        |t| t.role == "tasche/Boden",
        |t| t.role.starts_with("tasche/Wand"),
    );
    assert!(rest.is_empty(), "{rest:?}");
}

#[test]
fn fase_aussenkante() {
    let before = vol(&build_ok(vec![block(40.0, 20.0)]));
    let s = build_ok(vec![
        block(40.0, 20.0),
        Step::Chamfer(blend(
            "fase",
            vec![edge(
                pick("block", FaceKind::Top),
                pick("block", FaceKind::AllSides),
            )],
            1.0,
        )),
    ]);
    // Entfernt wird ∫ max(0, d − Randabstand) dA = 4·(20·d² − d³/3·… ) = 80·d² − 4·d³/3.
    let d = 1.0;
    let expect = 80.0 * d * d - 4.0 * d * d * d / 3.0;
    let removed = before - vol(&s);
    assert!((removed - expect).abs() / expect < 1e-6, "{removed}");
    let r = roles(&s);
    for i in 1..=4 {
        assert!(r.contains(&format!("fase/Fase {i}")), "{r:?}");
    }
}

#[test]
fn geteilter_boden() {
    let holes: Vec<ProfileLoop> = [(25.0, 25.0), (55.0, 25.0), (25.0, 55.0), (55.0, 55.0)]
        .iter()
        .map(|&(x, y)| circle(x, y, 5.0))
        .collect();
    let tasche = Profile {
        outer: rect(5.0, 5.0, 75.0, 75.0).outer,
        holes,
    };
    let base = vec![
        block(80.0, 20.0),
        extrude(
            "tasche",
            StepOp::Cut,
            20.0,
            tasche,
            15.0,
            true,
            Copies::Once,
        ),
    ];
    let before = vol(&build_ok(base.clone()));
    let mut steps = base;
    steps.push(Step::Fillet(blend(
        "rundung",
        vec![edge(
            pick("tasche", FaceKind::Bottom),
            pick("tasche", FaceKind::AllSides),
        )],
        1.5,
    )));
    let s = build_ok(steps);
    assert!(vol(&s) > before);
    let rest = s.edges_between(
        |t| t.role == "tasche/Boden",
        |t| t.role.starts_with("tasche/Wand") || t.role.starts_with("tasche/Loch"),
    );
    assert!(rest.is_empty(), "ungerundete Kanten: {rest:?}");
    // Außenrand (4 Wände) und vier Inseln sind gerundet.
    let r = roles(&s);
    let n = r
        .iter()
        .filter(|x| x.starts_with("rundung/Rundung"))
        .count();
    assert!(n >= 5, "{r:?}");
}

#[test]
fn keine_kante() {
    let mut steps = block_mit_tasche();
    steps.push(Step::Fillet(blend(
        "rundung",
        vec![edge(
            pick("gibtsnicht", FaceKind::Bottom),
            pick("tasche", FaceKind::AllSides),
        )],
        2.0,
    )));
    let e = build_err(steps);
    assert_eq!((e.step, e.key.as_str()), (3, "rundung"));
    assert!(matches!(e.kind, ErrorKind::NoEdge), "{:?}", e.kind);
}

#[test]
fn radius_zu_gross() {
    let mut steps = block_mit_tasche();
    steps.push(Step::Fillet(blend(
        "rundung",
        vec![edge(
            pick("tasche", FaceKind::Bottom),
            pick("tasche", FaceKind::AllSides),
        )],
        40.0,
    )));
    let e = build_err(steps);
    assert_eq!((e.step, e.key.as_str()), (3, "rundung"));
    assert!(
        matches!(e.kind, ErrorKind::Blend(ref m) if !m.is_empty()),
        "{:?}",
        e.kind
    );
    assert!(!e.unsupported);
}

/// Zwei Magnetlöcher von unten (Boden des Lochs = `Deckel` des Werkzeugs).
fn zwei_loecher() -> Vec<Step> {
    vec![
        extrude(
            "block",
            StepOp::New,
            0.0,
            rect(0.0, 0.0, 40.0, 20.0),
            8.0,
            false,
            Copies::Once,
        ),
        extrude(
            "loch",
            StepOp::Cut,
            0.0,
            Profile {
                outer: circle(10.0, 10.0, 5.0),
                holes: vec![],
            },
            4.0,
            false,
            Copies::Grid {
                count1: 2,
                count2: 1,
                step1: 20.0,
                step2: 20.0,
            },
        ),
    ]
}

#[test]
fn instanz_waehlt_eine_kopie() {
    let before = vol(&build_ok(zwei_loecher()));
    let gain = |instance: Option<u32>| {
        let mut steps = zwei_loecher();
        let p = |face| FacePick {
            key: "loch".into(),
            instance,
            face,
        };
        steps.push(Step::Fillet(blend(
            "rundung",
            vec![edge(p(FaceKind::Top), p(FaceKind::AllSides))],
            1.0,
        )));
        vol(&build_ok(steps)) - before
    };
    let (one, all) = (gain(Some(2)), gain(None));
    assert!(one > 0.0);
    assert!((all - 2.0 * one).abs() / all < 1e-6, "{one} {all}");
}

#[test]
fn rundung_trifft_nur_any() {
    let mut steps = block_mit_tasche();
    steps.push(Step::Fillet(blend(
        "rundung",
        vec![edge(
            pick("tasche", FaceKind::Bottom),
            pick("tasche", FaceKind::AllSides),
        )],
        2.0,
    )));
    // Die Rundungsflächen passen weder auf `AllSides` noch auf `Side(1)`.
    let mut zu = steps.clone();
    zu.push(Step::Chamfer(blend(
        "fase",
        vec![edge(
            pick("rundung", FaceKind::AllSides),
            pick("tasche", FaceKind::Bottom),
        )],
        0.5,
    )));
    assert!(matches!(build_err(zu).kind, ErrorKind::NoEdge));
    // Mit `Any` finden sie die Kante zwischen Rundung und Boden.
    steps.push(Step::Chamfer(blend(
        "fase",
        vec![edge(
            pick("rundung", FaceKind::Any),
            pick("tasche", FaceKind::Bottom),
        )],
        0.5,
    )));
    let s = build(
        &AnalyticKernel::default(),
        &CompoundRecipe { steps },
        None,
        Some(&blend_volume_check),
    );
    // Tangentiale Kante: der Kern darf sie ablehnen, aber nicht mit `NoEdge`.
    if let Err(e) = s {
        assert!(!matches!(e.kind, ErrorKind::NoEdge), "{:?}", e.kind);
    }
}

/// Gesamtreview I1: Eine gültige Rundung besteht die Volumenprobe des Programms, und die Probe
/// sieht genau den Eingang und das Ergebnis des Kerns (ein Aufruf je Verrunden-Schritt).
#[test]
fn gueltige_rundung_besteht_die_volumenprobe() {
    let mut steps = block_mit_tasche();
    steps.push(Step::Fillet(blend(
        "rundung",
        vec![edge(
            pick("tasche", FaceKind::Bottom),
            pick("tasche", FaceKind::AllSides),
        )],
        2.0,
    )));
    let aufrufe = std::cell::Cell::new(0);
    let probe = |eingang: &Solid, b: &planora_kernel::Blended| {
        aufrufe.set(aufrufe.get() + 1);
        // Rundung an konkaven Kanten: Material kommt dazu, der Körper wächst.
        assert!(b.volume_change > 0.0, "{}", b.volume_change);
        assert!(vol(&b.solid) > vol(eingang));
        blend_volume_check(eingang, b)
    };
    let r = CompoundRecipe { steps };
    let s = build(&AnalyticKernel::default(), &r, None, Some(&probe)).unwrap();
    assert_eq!(aufrufe.get(), 1);
    validate(&s).expect("gültig");
}

/// Gesamtreview I1: Lehnt die Probe ab, ist das `invalid-recipe` mit Schritt und Schlüssel des
/// Verrunden- bzw. Fase-Schritts und dem Grund der Probe.
#[test]
fn abgelehnte_volumenprobe_nennt_den_schritt() {
    for fase in [false, true] {
        let mut steps = block_mit_tasche();
        let b = blend(
            "kante",
            vec![edge(
                pick("block", FaceKind::Top),
                pick("block", FaceKind::Side(1)),
            )],
            1.0,
        );
        steps.push(if fase {
            Step::Chamfer(b)
        } else {
            Step::Fillet(b)
        });
        let nein = |_: &Solid, _: &planora_kernel::Blended| Err("unplausibel".to_string());
        let r = CompoundRecipe { steps };
        let e = build(&AnalyticKernel::default(), &r, None, Some(&nein)).unwrap_err();
        assert_eq!(e.step, 3, "{e:?}");
        assert_eq!(e.key, "kante");
        assert_eq!(e.kind, ErrorKind::Blend("unplausibel".into()));
        assert!(!e.unsupported, "invalid-recipe");
    }
}

/// Gesamtreview I1: Die Probe des Programms lehnt ein falsches Ergebnis des Kerns ab (Schätzung
/// passt nicht zum Körper), mit dem Text der Volumenprobe.
#[test]
fn volumenprobe_erkennt_falsches_ergebnis() {
    let mut steps = block_mit_tasche();
    steps.push(Step::Fillet(blend(
        "rundung",
        vec![edge(
            pick("tasche", FaceKind::Bottom),
            pick("tasche", FaceKind::AllSides),
        )],
        2.0,
    )));
    let r = CompoundRecipe { steps };
    // Der Kern meldet eine Änderung, die der Körper nicht hat.
    let verfaelscht = |eingang: &Solid, b: &planora_kernel::Blended| {
        let mut falsch = b.clone();
        falsch.volume_change = -500.0;
        falsch.volume_scale = 500.0;
        blend_volume_check(eingang, &falsch)
    };
    let e = build(&AnalyticKernel::default(), &r, None, Some(&verfaelscht)).unwrap_err();
    assert_eq!((e.step, e.key.as_str()), (3, "rundung"));
    let ErrorKind::Blend(text) = &e.kind else {
        panic!("{e:?}")
    };
    assert_eq!(*text, planora_i18n::tr!("feature-err-implausible-blend"));
    assert!(!e.unsupported);
}
