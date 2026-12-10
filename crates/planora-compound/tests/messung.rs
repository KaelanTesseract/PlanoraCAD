//! Messtests zu A7 (Geschwindigkeit): Gridfinity-Behälter und -Grundplatte als Verbund-Körper.
//!
//! Nur im Release-Build sinnvoll:
//! `cargo test -p planora-compound --release --test messung -- --ignored --nocapture`
//!
//! Die Maße sind die öffentlich beschriebenen Gridfinity-Normzahlen (Raster 42 mm, Außenmaß
//! 41,5 mm, Eckradius 3,75 mm, 7 mm je Höheneinheit, Fuß 0,8 mm 45° / 1,8 mm senkrecht /
//! 2,15 mm 45°, Magnetloch Ø 6,5 × 2,4 mm, 4 je Zelle im Abstand 26 mm, Schraubenloch Ø 3 mm,
//! Wand 1,2 mm). Was die Norm offen lässt (Bodenhöhe, Maße der Lippe, Teilerhöhe, Dicke der
//! Grundplatte), ist hier frei gewählt; für die Zeit zählen nur Zahl und Art der Schritte,
//! Kopien und Rundungen. Kein fremdes Modell, kein fremder Code.

use planora_compound::*;
use planora_kernel::boolean::legacy_paths_for_tests;
use planora_kernel::{
    AnalyticKernel, BoolOp, Kernel, Profile, ProfileLoop, Segment, Solid, revolve, validate,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Raster einer Zelle.
const RASTER: f64 = 42.0;
/// Außenmaß eines Behälters je Zelle (0,25 mm Luft je Seite).
const AUSSEN: f64 = 41.5;
/// Eckradius außen.
const ECKE: f64 = 3.75;
/// Höhe je Einheit.
const EINHEIT: f64 = 7.0;
/// Fußstufen von unten: 45°, senkrecht, 45°.
const FUSS_UNTEN: f64 = 0.8;
const FUSS_MITTE: f64 = 1.8;
const FUSS_OBEN: f64 = 2.15;
/// Gesamthöhe des Fußes.
const FUSS: f64 = FUSS_UNTEN + FUSS_MITTE + FUSS_OBEN;
/// Magnetloch: Radius, Tiefe, Abstand der Löcher einer Zelle.
const MAGNET_R: f64 = 3.25;
const MAGNET_TIEFE: f64 = 2.4;
const MAGNET_ABSTAND: f64 = 26.0;
/// Schraubenloch: Radius.
const SCHRAUBE_R: f64 = 1.5;
/// Wanddicke.
const WAND: f64 = 1.2;

/// Frei gewählt: Oberkante des Innenbodens im Behälter.
const BODEN: f64 = 7.0;
/// Frei gewählt: Radius der Innenboden-Rundung.
const BODEN_RUNDUNG: f64 = 1.0;
/// Frei gewählt: Lippe (45°-Profil wie der Fuß, 0,7 / 1,8 / 1,9 mm, oben 0,3 mm flach).
const LIPPE_UNTEN: f64 = 0.7;
const LIPPE_MITTE: f64 = 1.8;
const LIPPE_OBEN: f64 = 1.9;
const LIPPE_FLACH: f64 = 0.3;
/// Frei gewählt: Dicke der Grundplatte unter den Taschen (Magnet und Schraube).
const PLATTE_UNTEN: f64 = 6.4;

/// Messlatten aus A7.
const GRENZE_BEHAELTER: Duration = Duration::from_secs(1);
const GRENZE_GRUNDPLATTE: Duration = Duration::from_secs(3);
/// Läufe je Messung (Median).
const LAEUFE: usize = 5;

/// Gerundetes Rechteck von `(x0, y0)` bis `(x1, y1)` mit Eckradius `r`.
fn gerundet(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> ProfileLoop {
    let p = DVec2::new;
    ProfileLoop {
        start: p(x0 + r, y0),
        segments: vec![
            Segment::Line { to: p(x1 - r, y0) },
            Segment::Arc {
                center: p(x1 - r, y0 + r),
                sweep: PI / 2.0,
            },
            Segment::Line { to: p(x1, y1 - r) },
            Segment::Arc {
                center: p(x1 - r, y1 - r),
                sweep: PI / 2.0,
            },
            Segment::Line { to: p(x0 + r, y1) },
            Segment::Arc {
                center: p(x0 + r, y1 - r),
                sweep: PI / 2.0,
            },
            Segment::Line { to: p(x0, y0 + r) },
            Segment::Arc {
                center: p(x0 + r, y0 + r),
                sweep: PI / 2.0,
            },
        ],
    }
}

/// Gerundetes Rechteck `(x0, y0)`–`(x1, y1)` (Eckradius `ECKE`), um `einzug` nach innen versetzt.
fn eingezogen(x0: f64, y0: f64, x1: f64, y1: f64, einzug: f64) -> ProfileLoop {
    gerundet(
        x0 + einzug,
        y0 + einzug,
        x1 - einzug,
        y1 - einzug,
        ECKE - einzug,
    )
}

fn voll(outer: ProfileLoop) -> Profile {
    Profile {
        outer,
        holes: vec![],
    }
}

fn kreis(c: DVec2, r: f64) -> Profile {
    voll(ProfileLoop::circle(c, r))
}

fn auf_z(z: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, 0.0, z),
        ..Frame::WORLD
    }
}

#[allow(clippy::too_many_arguments)]
fn formteil(
    key: &str,
    op: StepOp,
    z: f64,
    profile: Profile,
    depth: f64,
    direction: Direction,
    taper_deg: f64,
    copies: Copies,
) -> Step {
    Step::Shape(ShapeStep {
        key: key.into(),
        op,
        shape: Shape::Extrude {
            frame: auf_z(z),
            profile,
            depth,
            direction,
            taper_deg,
        },
        copies,
    })
}

fn raster(nx: u32, ny: u32) -> Copies {
    Copies::Grid {
        count1: nx,
        count2: ny,
        step1: RASTER,
        step2: RASTER,
    }
}

/// Verschiebungen der vier Löcher aller Zellen, bezogen auf das Loch links unten in Zelle 1.
fn loch_lagen(nx: u32, ny: u32) -> Copies {
    let mut v = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                v.push(DVec3::new(
                    f64::from(i) * RASTER + a * MAGNET_ABSTAND,
                    f64::from(j) * RASTER + b * MAGNET_ABSTAND,
                    0.0,
                ));
            }
        }
    }
    Copies::At(v)
}

/// Mitte des Lochs links unten in Zelle 1.
fn erstes_loch() -> DVec2 {
    DVec2::splat(RASTER / 2.0 - MAGNET_ABSTAND / 2.0)
}

/// Gridfinity-Behälter `nx` × `ny` Zellen, `hu` Einheiten hoch.
/// Schritte: Korpus, drei Fußstufen (je ein Raster), Magnetlöcher (eine Liste), Innenraum,
/// Innenboden-Rundung, Teiler (ein Raster), Lippe (Ring und drei Stufen).
fn gridfinity_behaelter(
    nx: u32,
    ny: u32,
    hu: u32,
    magnete: bool,
    lippe: bool,
    teiler: u32,
) -> CompoundRecipe {
    let luft = (RASTER - AUSSEN) / 2.0;
    let (x0, y0) = (luft, luft);
    let (x1, y1) = (RASTER * f64::from(nx) - luft, RASTER * f64::from(ny) - luft);
    let hoehe = EINHEIT * f64::from(hu);
    let mut steps = vec![formteil(
        "korpus",
        StepOp::New,
        FUSS,
        voll(gerundet(x0, y0, x1, y1, ECKE)),
        hoehe - FUSS,
        Direction::OneSide,
        0.0,
        Copies::Once,
    )];
    // Fuß je Zelle, von oben nach unten angesetzt; die Stufen liegen genau aufeinander.
    let zelle = |einzug: f64| voll(eingezogen(luft, luft, RASTER - luft, RASTER - luft, einzug));
    steps.push(formteil(
        "fuss-oben",
        StepOp::Join,
        FUSS_UNTEN + FUSS_MITTE,
        zelle(FUSS_OBEN),
        FUSS_OBEN,
        Direction::OneSide,
        45.0,
        raster(nx, ny),
    ));
    steps.push(formteil(
        "fuss-mitte",
        StepOp::Join,
        FUSS_UNTEN,
        zelle(FUSS_OBEN),
        FUSS_MITTE,
        Direction::OneSide,
        0.0,
        raster(nx, ny),
    ));
    steps.push(formteil(
        "fuss-unten",
        StepOp::Join,
        0.0,
        zelle(FUSS_OBEN + FUSS_UNTEN),
        FUSS_UNTEN,
        Direction::OneSide,
        45.0,
        raster(nx, ny),
    ));
    if magnete {
        steps.push(formteil(
            "magnete",
            StepOp::Cut,
            0.0,
            kreis(erstes_loch(), MAGNET_R),
            MAGNET_TIEFE,
            Direction::OneSide,
            0.0,
            loch_lagen(nx, ny),
        ));
    }
    steps.push(formteil(
        "innen",
        StepOp::Cut,
        hoehe,
        voll(eingezogen(x0, y0, x1, y1, WAND)),
        hoehe - BODEN,
        Direction::Reverse,
        0.0,
        Copies::Once,
    ));
    steps.push(Step::Fillet(BlendStep {
        key: "boden-rundung".into(),
        edges: vec![EdgePick {
            a: FacePick {
                key: "innen".into(),
                instance: None,
                face: FaceKind::Bottom,
            },
            b: FacePick {
                key: "innen".into(),
                instance: None,
                face: FaceKind::AllSides,
            },
        }],
        size: BODEN_RUNDUNG,
    }));
    if teiler > 0 {
        // Teiler quer zur x-Achse, gleich große Fächer; sie reichen eine halbe Wand in die
        // Wände und 1 mm in den Boden.
        let (ix0, ix1) = (x0 + WAND, x1 - WAND);
        let fach = (ix1 - ix0) / f64::from(teiler + 1);
        let c = ix0 + fach;
        steps.push(formteil(
            "teiler",
            StepOp::Join,
            BODEN - 1.0,
            voll(ProfileLoop::rectangle(
                DVec2::new(c - WAND / 2.0, y0 + WAND / 2.0),
                DVec2::new(c + WAND / 2.0, y1 - WAND / 2.0),
            )),
            hoehe - BODEN + 1.0,
            Direction::OneSide,
            0.0,
            Copies::Grid {
                count1: teiler,
                count2: 1,
                step1: fach,
                // Bei einer Reihe ohne Wirkung, muss aber positiv sein.
                step2: RASTER,
            },
        ));
    }
    if lippe {
        // Ring auf dem Rand, dann die drei Stufen von unten nach oben ausschneiden.
        let unten = LIPPE_FLACH + LIPPE_OBEN + LIPPE_UNTEN;
        let mitte = LIPPE_FLACH + LIPPE_OBEN;
        steps.push(formteil(
            "lippe",
            StepOp::Join,
            hoehe,
            Profile {
                outer: gerundet(x0, y0, x1, y1, ECKE),
                holes: vec![eingezogen(x0, y0, x1, y1, unten)],
            },
            LIPPE_UNTEN + LIPPE_MITTE + LIPPE_OBEN,
            Direction::OneSide,
            0.0,
            Copies::Once,
        ));
        steps.push(formteil(
            "lippe-unten",
            StepOp::Cut,
            hoehe,
            voll(eingezogen(x0, y0, x1, y1, unten)),
            LIPPE_UNTEN,
            Direction::OneSide,
            45.0,
            Copies::Once,
        ));
        steps.push(formteil(
            "lippe-mitte",
            StepOp::Cut,
            hoehe + LIPPE_UNTEN,
            voll(eingezogen(x0, y0, x1, y1, mitte)),
            LIPPE_MITTE,
            Direction::OneSide,
            0.0,
            Copies::Once,
        ));
        steps.push(formteil(
            "lippe-oben",
            StepOp::Cut,
            hoehe + LIPPE_UNTEN + LIPPE_MITTE,
            voll(eingezogen(x0, y0, x1, y1, mitte)),
            LIPPE_OBEN,
            Direction::OneSide,
            45.0,
            Copies::Once,
        ));
    }
    CompoundRecipe { steps }
}

/// Gridfinity-Grundplatte `nx` × `ny` Zellen.
/// Schritte: Platte, drei Taschenstufen (je ein Raster), Magnetlöcher und Schraubenlöcher
/// (je eine Liste).
fn gridfinity_grundplatte(nx: u32, ny: u32, magnete: bool, schrauben: bool) -> CompoundRecipe {
    let (w, l) = (RASTER * f64::from(nx), RASTER * f64::from(ny));
    let oben = PLATTE_UNTEN + FUSS;
    let luft = (RASTER - AUSSEN) / 2.0;
    let zelle = |einzug: f64| voll(eingezogen(luft, luft, RASTER - luft, RASTER - luft, einzug));
    let mut steps = vec![
        formteil(
            "platte",
            StepOp::New,
            0.0,
            voll(gerundet(0.0, 0.0, w, l, ECKE)),
            oben,
            Direction::OneSide,
            0.0,
            Copies::Once,
        ),
        // Taschen von oben nach unten (sonst entstünden innere Hohlräume): obere Fase, senkrechte
        // Stufe, untere Fase; die Stufen liegen genau aufeinander.
        formteil(
            "tasche-oben",
            StepOp::Cut,
            PLATTE_UNTEN + FUSS_UNTEN + FUSS_MITTE,
            zelle(FUSS_OBEN),
            FUSS_OBEN,
            Direction::OneSide,
            45.0,
            raster(nx, ny),
        ),
        formteil(
            "tasche-mitte",
            StepOp::Cut,
            PLATTE_UNTEN + FUSS_UNTEN,
            zelle(FUSS_OBEN),
            FUSS_MITTE,
            Direction::OneSide,
            0.0,
            raster(nx, ny),
        ),
        formteil(
            "tasche-unten",
            StepOp::Cut,
            PLATTE_UNTEN,
            zelle(FUSS_OBEN + FUSS_UNTEN),
            FUSS_UNTEN,
            Direction::OneSide,
            45.0,
            raster(nx, ny),
        ),
    ];
    if magnete {
        steps.push(formteil(
            "magnete",
            StepOp::Cut,
            PLATTE_UNTEN,
            kreis(erstes_loch(), MAGNET_R),
            MAGNET_TIEFE,
            Direction::Reverse,
            0.0,
            loch_lagen(nx, ny),
        ));
    }
    if schrauben {
        // Durch den Boden bis 0,5 mm in das Magnetloch.
        steps.push(formteil(
            "schrauben",
            StepOp::Cut,
            -0.5,
            kreis(erstes_loch(), SCHRAUBE_R),
            PLATTE_UNTEN - MAGNET_TIEFE + 1.0,
            Direction::OneSide,
            0.0,
            loch_lagen(nx, ny),
        ));
    }
    CompoundRecipe { steps }
}

fn median(mut t: Vec<Duration>) -> Duration {
    t.sort();
    t[t.len() / 2]
}

/// Baut `r` `LAEUFE`-mal, gibt die Zeiten aus und liefert Median und Körper.
fn miss(name: &str, r: &CompoundRecipe) -> (Duration, Solid) {
    let kernel = AnalyticKernel::default();
    let mut zeiten = Vec::with_capacity(LAEUFE);
    let mut solid = None;
    for _ in 0..LAEUFE {
        let t = Instant::now();
        let s = build(&kernel, r, None, Some(&blend_volume_check))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        zeiten.push(t.elapsed());
        solid = Some(s);
    }
    let s = solid.expect("mindestens ein Lauf");
    validate(&s).expect("gültig");
    assert_eq!(s.shell_count(), 1, "{name}: eine Schale");
    let kopien: usize = r
        .steps
        .iter()
        .map(|st| match st {
            Step::Shape(s) => match &s.copies {
                Copies::Once => 1,
                Copies::Grid { count1, count2, .. } => (*count1 * *count2) as usize,
                Copies::At(v) => v.len(),
            },
            _ => 0,
        })
        .sum();
    let m = median(zeiten.clone());
    println!(
        "{name}: {} Schritte, {kopien} Formteile, {} Flächen; Läufe {:?}; Median {:.1} ms",
        r.steps.len(),
        s.faces.len(),
        zeiten
            .iter()
            .map(|d| format!("{:.1} ms", d.as_secs_f64() * 1e3))
            .collect::<Vec<_>>(),
        m.as_secs_f64() * 1e3
    );
    (m, s)
}

#[test]
#[ignore = "Messung, im Release-Build mit --ignored --nocapture"]
fn behaelter_3x3x6() {
    let (m, s) = miss(
        "Behälter 3×3×6 (Magnete, Lippe, 2 Teiler)",
        &gridfinity_behaelter(3, 3, 6, true, true, 2),
    );
    pruefe_kennwerte("Behälter 3×3×6", &s, BEHAELTER_3X3X6);
    assert!(m < GRENZE_BEHAELTER, "{m:?} ≥ {GRENZE_BEHAELTER:?}");
}

#[test]
#[ignore = "Messung, im Release-Build mit --ignored --nocapture"]
fn grundplatte_6x6() {
    let (m, s) = miss(
        "Grundplatte 6×6 (Magnete, Schrauben)",
        &gridfinity_grundplatte(6, 6, true, true),
    );
    pruefe_kennwerte("Grundplatte 6×6", &s, GRUNDPLATTE_6X6);
    assert!(m < GRENZE_GRUNDPLATTE, "{m:?} ≥ {GRENZE_GRUNDPLATTE:?}");
}

/// Kennwerte eines Ergebnisses: Volumen (mm³), Zahl der Rollen und eine Prüfsumme über die
/// sortierte Rollenmenge (FNV-1a, 64 Bit).
#[derive(Clone, Copy, Debug)]
struct Kennwerte {
    volumen: f64,
    rollen: usize,
    pruefsumme: u64,
}

fn kennwerte(s: &Solid) -> Kennwerte {
    let rollen: BTreeSet<&str> = s
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.as_str()))
        .collect();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for r in &rollen {
        for b in r.bytes().chain(std::iter::once(b'\n')) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    Kennwerte {
        volumen: planora_measure::mass_properties(s, 1e-9, &|| false)
            .expect("Volumen")
            .volume,
        rollen: rollen.len(),
        pruefsumme: h,
    }
}

/// Vergleicht mit den Kennwerten, die der Bau vor den Optimierungen aus Task 12 lieferte
/// (Kern und Verbund-Bau auf dem Stand 90a7ad58): gleiches Volumen, gleiche Rollenmenge.
fn pruefe_kennwerte(name: &str, s: &Solid, vorher: Kennwerte) {
    let k = kennwerte(s);
    println!("{name}: {k:?}");
    assert!(
        (k.volumen - vorher.volumen).abs() <= 1e-9 * vorher.volumen,
        "{name}: Volumen {} statt {}",
        k.volumen,
        vorher.volumen
    );
    assert_eq!(
        (k.rollen, k.pruefsumme),
        (vorher.rollen, vorher.pruefsumme),
        "{name}: Rollenmenge"
    );
}

/// Kennwerte vor den Optimierungen (gemessen auf 90a7ad58).
const BEHAELTER_3X3X6: Kennwerte = Kennwerte {
    volumen: 129_395.193_109_495_54,
    rollen: 363,
    pruefsumme: 5_682_787_459_628_851_687,
};
const GRUNDPLATTE_6X6: Kennwerte = Kennwerte {
    volumen: 445_270.780_830_922_7,
    rollen: 1342,
    pruefsumme: 2_155_379_838_127_047_915,
};
const BEHAELTER_KLEIN: Kennwerte = Kennwerte {
    volumen: 27_521.746_496_872_413,
    rollen: 129,
    pruefsumme: 11_149_042_989_902_941_974,
};
const GRUNDPLATTE_KLEIN: Kennwerte = Kennwerte {
    volumen: 24_610.147_545_068_554,
    rollen: 84,
    pruefsumme: 17_649_010_525_365_502_168,
};

/// Ergebnis und Rollen bleiben bei den Optimierungen gleich (kleine Fassungen, laufen immer).
#[test]
fn ergebnis_wie_vor_der_optimierung() {
    let kernel = AnalyticKernel::default();
    let b = build(
        &kernel,
        &gridfinity_behaelter(2, 1, 3, true, true, 1),
        None,
        Some(&blend_volume_check),
    )
    .expect("Behälter");
    validate(&b).expect("gültig");
    assert_eq!(b.shell_count(), 1);
    let g = build(
        &kernel,
        &gridfinity_grundplatte(2, 1, true, true),
        None,
        Some(&blend_volume_check),
    )
    .expect("Grundplatte");
    validate(&g).expect("gültig");
    assert_eq!(g.shell_count(), 1);
    pruefe_kennwerte("Behälter 2×1×3", &b, BEHAELTER_KLEIN);
    pruefe_kennwerte("Grundplatte 2×1", &g, GRUNDPLATTE_KLEIN);
}

/// Kern-Tempo Task 9: Das Abbruchflag wirkt auch in den Arbeits-Threads der parallelen
/// Booleschen Schritte. Gesetzt nach 50 ms (von einem anderen Thread); der Bau endet binnen 1 s
/// danach mit `Cancelled`.
#[test]
fn abbruch_in_arbeits_threads() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let kernel = AnalyticKernel::default();
    let rezept = gridfinity_grundplatte(2, 1, true, true);
    let cancel = AtomicBool::new(false);
    let (e, nach_flag) = std::thread::scope(|s| {
        let setzer = s.spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            cancel.store(true, Ordering::Relaxed);
            Instant::now()
        });
        let e = build(&kernel, &rezept, Some(&cancel), Some(&blend_volume_check));
        let ende = Instant::now();
        let gesetzt = setzer.join().expect("Setzer");
        (e, ende.saturating_duration_since(gesetzt))
    });
    let e = e.expect_err("abgebrochen");
    assert_eq!(e.kind, ErrorKind::Cancelled, "{e:?}");
    assert!(
        nach_flag < Duration::from_secs(1),
        "Abbruch erst {:.0} ms nach dem Flag",
        nach_flag.as_secs_f64() * 1e3
    );
}

/// Gleiches Ergebnis mit und ohne Abkürzungen ([`legacy_paths_for_tests`]): gleiche Flächenzahl,
/// gleiche Rollenmenge, Volumen relativ höchstens 1e-9 verschieden.
fn wie_alter_weg(name: &str, bau: impl Fn() -> Solid) {
    let neu = bau();
    let alt = {
        let _alt = legacy_paths_for_tests();
        bau()
    };
    let (kn, ka) = (kennwerte(&neu), kennwerte(&alt));
    println!("{name}: neu {kn:?}, alt {ka:?}");
    assert_eq!(neu.faces.len(), alt.faces.len(), "{name}: Flächenzahl");
    assert_eq!(
        (kn.rollen, kn.pruefsumme),
        (ka.rollen, ka.pruefsumme),
        "{name}: Rollenmenge"
    );
    assert!(
        (kn.volumen - ka.volumen).abs() <= 1e-9 * ka.volumen,
        "{name}: Volumen {} statt {}",
        kn.volumen,
        ka.volumen
    );
}

/// Pseudozufallszahl in [0, 1) (lineare Kongruenz, fester Startwert; wie in den Kern-Tests).
fn lcg(s: &mut u64) -> f64 {
    *s = s
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    ((*s >> 11) as f64) / ((1u64 << 53) as f64)
}

/// Drehkörper aus einem Spline durch `n` Punkte (Radius 3 … 8, Höhe 0 … 10), unten und oben
/// über Linien zur Achse geschlossen (wie `spline_vase` in `planora-kernel/tests/nurbs_budget.rs`).
fn spline_vase(seed: u64, n: usize) -> Solid {
    let mut s = seed;
    let pts: Vec<DVec3> = (0..n)
        .map(|i| {
            DVec3::new(
                3.0 + 5.0 * lcg(&mut s),
                10.0 * i as f64 / (n - 1) as f64,
                0.0,
            )
        })
        .collect();
    let params: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let spline = NurbsCurve::natural_cubic(&pts, &params).unwrap();
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            Segment::Line {
                to: DVec2::new(pts[0].x, 0.0),
            },
            Segment::Nurbs {
                curve: Arc::new(spline),
            },
            Segment::Line {
                to: DVec2::new(0.0, 10.0),
            },
        ],
    };
    revolve(
        &chain,
        &Frame::from_origin_normal(DVec3::ZERO, DVec3::Z),
        &Tolerance::default(),
    )
    .unwrap()
}

/// Die Abkürzungen ändern das Ergebnis nicht: kleine Gridfinity-Fassungen (Ebene–Kegel an den
/// 45°-Fasen der Ecken) und ein Quader minus Drehkörper aus einem Spline (Freiformfläche).
#[test]
fn abkuerzungen_wie_alter_weg() {
    let kernel = AnalyticKernel::default();
    let verbund = |r: CompoundRecipe| {
        move || build(&kernel, &r, None, Some(&blend_volume_check)).expect("Bau")
    };
    wie_alter_weg(
        "Behälter 2×1×3",
        verbund(gridfinity_behaelter(2, 1, 3, true, true, 1)),
    );
    wie_alter_weg(
        "Grundplatte 2×1",
        verbund(gridfinity_grundplatte(2, 1, true, true)),
    );
    let vase = spline_vase(7, 7);
    let quader = kernel
        .transform(
            &kernel.make_box(DVec3::new(20.0, 40.0, 40.0)).unwrap(),
            &DMat4::from_translation(DVec3::new(1.0, -20.0, -20.0)),
        )
        .unwrap();
    wie_alter_weg("Quader minus Spline-Drehkörper", || {
        kernel
            .boolean(&quader, &vase, BoolOp::Difference)
            .expect("Differenz")
    });
}
