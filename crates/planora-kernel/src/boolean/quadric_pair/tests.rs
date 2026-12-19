//! Unit-Tests der Quadrikpaare (TP 6 Etappe 2, Tasks 1 und 2).

use super::*;
use planora_math::DVec3;
use std::f64::consts::PI;

/// Bohrung mit Achse X, um `offset` in Y versetzt (wie in `tests/quadric_cylinders.rs`).
fn hole_x(offset: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, offset, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    }
}

/// Fusion-Fälle aus Spec Abschnitt 6: Welle r 10 (Achse Z) gegen Bohrung (Achsabstand, Radius).
fn case(n: usize) -> (f64, f64) {
    match n {
        1 => (0.0, 4.0),
        2 => (3.0, 4.0),
        6 => (0.5, 10.0),
        _ => panic!("no such case {n}"),
    }
}

/// Zahl der Kontrollpunkte je (Fall, Kurve), vor dem Umbau (Stand 7bb28c82) gemessen.
const COUNTS: &[(usize, usize, usize)] = &[
    (1, 0, 258),
    (1, 1, 258),
    (2, 0, 250),
    (2, 1, 250),
    (6, 0, 890),
];

/// Zahl der Kurven je Fall (vor dem Umbau, Stand 7bb28c82).
const CURVES: &[(usize, usize)] = &[(1, 2), (2, 2), (6, 1)];

/// Kontrollpunkte (Fall, Kurve, Index, Punkt) vor dem Umbau (Stand 7bb28c82) gemessen: jeder
/// 16. Punkt (Index 0, 16, 32, …) und der letzte.
#[rustfmt::skip]
const REFERENCE: &[(usize, usize, usize, [f64; 3])] = &[
    (1, 0, 0, [9.16515138991168, 4.0, 0.0]),
    (1, 0, 16, [9.28215030118784, 3.720539054264531, 1.470327874866812]),
    (1, 0, 32, [9.578014851485484, 2.874710406302824, 2.7821438431895564]),
    (1, 0, 48, [9.872771870086847, 1.5912660623708559, 3.670444816791536]),
    (1, 0, 64, [10.0, 0.0654578542700006, 4.0]),
    (1, 0, 80, [9.891505727630749, -1.470323566505284, 3.7205408388463077]),
    (1, 0, 96, [9.605308828882805, -2.782152025672524, 2.874702223819856]),
    (1, 0, 112, [9.302073541346399, -3.670443571470263, 1.5912690688423632]),
    (1, 0, 128, [9.16515138991168, -4.0, 0.06545875037366922]),
    (1, 0, 144, [9.28215030118784, -3.7205390542645316, -1.4703278748668118]),
    (1, 0, 160, [9.578014851485484, -2.874710406302824, -2.7821438431895564]),
    (1, 0, 176, [9.872771870086847, -1.5912660623708574, -3.670444816791535]),
    (1, 0, 192, [10.0, -0.06545785427000081, -4.0]),
    (1, 0, 208, [9.891505727630749, 1.4703235665052845, -3.7205408388463077]),
    (1, 0, 224, [9.605308828882805, 2.7821520256725236, -2.8747022238198565]),
    (1, 0, 240, [9.302073541346399, 3.670443571470262, -1.5912690688423652]),
    (1, 0, 256, [9.16515138991168, 4.0, -0.06545875037366905]),
    (1, 0, 257, [9.16515138991168, 4.0, 0.0]),
    (1, 1, 0, [-9.16515138991168, 4.0, 0.0]),
    (1, 1, 16, [-9.282150301187839, 3.720539054264531, 1.470327874866812]),
    (1, 1, 32, [-9.578014851485483, 2.874710406302824, 2.7821438431895564]),
    (1, 1, 48, [-9.872771870086847, 1.5912660623708559, 3.670444816791536]),
    (1, 1, 64, [-10.0, 0.0654578542700006, 4.0]),
    (1, 1, 80, [-9.891505727630749, -1.470323566505284, 3.7205408388463077]),
    (1, 1, 96, [-9.605308828882805, -2.782152025672524, 2.874702223819856]),
    (1, 1, 112, [-9.302073541346397, -3.670443571470263, 1.5912690688423632]),
    (1, 1, 128, [-9.16515138991168, -4.0, 0.0654587503736692]),
    (1, 1, 144, [-9.282150301187839, -3.7205390542645316, -1.4703278748668118]),
    (1, 1, 160, [-9.578014851485483, -2.874710406302824, -2.7821438431895564]),
    (1, 1, 176, [-9.872771870086847, -1.5912660623708577, -3.670444816791535]),
    (1, 1, 192, [-10.0, -0.06545785427000081, -4.0]),
    (1, 1, 208, [-9.891505727630749, 1.4703235665052843, -3.7205408388463077]),
    (1, 1, 224, [-9.605308828882805, 2.7821520256725236, -2.8747022238198565]),
    (1, 1, 240, [-9.302073541346399, 3.670443571470262, -1.5912690688423652]),
    (1, 1, 256, [-9.16515138991168, 4.0, -0.06545875037366905]),
    (1, 1, 257, [-9.16515138991168, 4.0, 0.0]),
    (2, 0, 0, [7.1414284285428495, 7.0, 0.0]),
    (2, 0, 16, [7.405191982186734, 6.72043578330731, 1.4705771930123357]),
    (2, 0, 32, [8.09270458793782, 5.874637560833321, 2.7822166886590587]),
    (2, 0, 48, [8.88391913161181, 4.5913621198591015, 3.6704050284771372]),
    (2, 0, 64, [9.518740184971945, 3.065668631508246, 4.0]),
    (2, 0, 80, [9.882478684379626, 1.5298245904154941, 3.7206022074522536]),
    (2, 0, 96, [10.000340929852507, -0.008982692617463497, 2.6387809682224206]),
    (2, 0, 112, [9.96725987427157, -0.808760847403608, 1.2237749485154334]),
    (2, 0, 128, [9.95115912408251, -0.9871543164007421, -0.32693181340644795]),
    (2, 0, 144, [9.984437271994898, -0.5585401097609598, -1.8278612044854534]),
    (2, 0, 160, [9.973955240505349, 0.7233214809407398, -3.289531143635219]),
    (2, 0, 176, [9.765128885528227, 2.155590994350041, -3.910401238482737]),
    (2, 0, 192, [9.284031748882745, 3.7163866414624027, -3.9358664700208243]),
    (2, 0, 208, [8.561343896693263, 5.167925417592764, -3.362197642842601]),
    (2, 0, 224, [7.774695397412111, 6.289382483422944, -2.276901004789631]),
    (2, 0, 240, [7.22826596936971, 6.910317423597485, -0.8448303715326146]),
    (2, 0, 249, [7.1414284285428495, 7.0, 0.0]),
    (2, 1, 0, [-7.14142842854285, 7.0, 0.0]),
    (2, 1, 16, [-7.405191982186733, 6.72043578330731, 1.4705771930123357]),
    (2, 1, 32, [-8.09270458793782, 5.874637560833321, 2.782216688659059]),
    (2, 1, 48, [-8.88391913161181, 4.5913621198591015, 3.6704050284771372]),
    (2, 1, 64, [-9.518740184971945, 3.065668631508246, 4.0]),
    (2, 1, 80, [-9.882478684379628, 1.5298245904154941, 3.7206022074522536]),
    (2, 1, 96, [-10.000340929852506, -0.008982692617463484, 2.6387809682224206]),
    (2, 1, 112, [-9.967259874271571, -0.808760847403608, 1.2237749485154334]),
    (2, 1, 128, [-9.95115912408251, -0.9871543164007421, -0.32693181340644795]),
    (2, 1, 144, [-9.984437271994898, -0.5585401097609598, -1.8278612044854534]),
    (2, 1, 160, [-9.973955240505349, 0.7233214809407398, -3.289531143635219]),
    (2, 1, 176, [-9.76512888552823, 2.155590994350041, -3.910401238482737]),
    (2, 1, 192, [-9.284031748882743, 3.7163866414624023, -3.935866470020825]),
    (2, 1, 208, [-8.561343896693264, 5.167925417592764, -3.362197642842601]),
    (2, 1, 224, [-7.774695397412111, 6.289382483422944, -2.276901004789631]),
    (2, 1, 240, [-7.22826596936971, 6.910317423597485, -0.8448303715326145]),
    (2, 1, 249, [-7.14142842854285, 7.0, 0.0]),
    (6, 0, 0, [3.122498999199201, -9.5, 0.0]),
    (6, 0, 16, [3.426737104738191, -9.39462451897338, 1.4505200929777189]),
    (6, 0, 32, [4.187787126753067, -9.080947977054912, 2.8649443179700658]),
    (6, 0, 48, [5.0342104207684795, -8.640530922331656, 4.056330949485415]),
    (6, 0, 64, [7.077383127255527, -7.065925168148746, 6.540347934171536]),
    (6, 0, 80, [9.065625200746645, -4.223810552320789, 8.81550792162554]),
    (6, 0, 96, [9.893512012204388, -1.458247393807956, 9.80680722113023]),
    (6, 0, 112, [9.97176075823476, 0.7569871797379728, 9.997146859075682]),
    (6, 0, 128, [9.52345101678781, 3.0518483265870815, 9.669418770076055]),
    (6, 0, 144, [7.970314717941953, 6.040279516512296, 8.32557870085137]),
    (6, 0, 160, [6.188353708867106, 7.855938291584532, 6.774931598005767]),
    (6, 0, 176, [3.958056818394897, 9.18399609167063, 4.9594046802097465]),
    (6, 0, 192, [2.6666148436282144, 9.638060322105208, 4.0616663167644935]),
    (6, 0, 208, [1.3744311468842758, 9.905251773416811, 3.397308985689935]),
    (6, 0, 224, [-0.11035631784511982, 9.999542938453958, 3.123890597794205]),
    (6, 0, 240, [-1.5923372327617182, 9.872560922941426, 3.4865112773669087]),
    (6, 0, 256, [-2.8776295186419913, 9.577172923519445, 4.19599420681171]),
    (6, 0, 272, [-4.355089498058434, 9.002503392444313, 5.264568932668871]),
    (6, 0, 288, [-6.519823761303298, 7.583104018432579, 7.0597133878626135]),
    (6, 0, 304, [-8.216104750421541, 5.701459030306805, 8.541372034913426]),
    (6, 0, 320, [-9.637393573187989, 2.670310241163159, 9.762142408945675]),
    (6, 0, 336, [-9.993286103551592, 0.3783596001206668, 9.999706181585918]),
    (6, 0, 352, [-9.835181534357082, -1.8102615420356742, 9.729887611766527]),
    (6, 0, 368, [-8.78000867962997, -4.7891007041922995, 8.488298644611792]),
    (6, 0, 384, [-6.713599071354492, -7.412322173941047, 6.116640625080869]),
    (6, 0, 400, [-4.880229065883633, -8.728415927797792, 3.8521930135622515]),
    (6, 0, 416, [-4.0667060588620965, -9.135805003774928, 2.674639714476537]),
    (6, 0, 432, [-3.301660358175581, -9.43926778050169, 1.1039061940379549]),
    (6, 0, 448, [-3.1290256076383796, -9.49785293764032, -0.21146506148317112]),
    (6, 0, 464, [-3.67139387696887, -9.301797223574308, -1.9831868066780778]),
    (6, 0, 480, [-4.380851284207012, -8.989411555010667, -3.1549461168415815]),
    (6, 0, 496, [-5.4802081406450185, -8.365246514001825, -4.62831167441371]),
    (6, 0, 512, [-7.618041600069305, -6.479540775176252, -7.162918619927696]),
    (6, 0, 528, [-9.437422844332438, -3.3111140044953187, -9.246888743469668]),
    (6, 0, 544, [-9.958055145964241, -0.9194883487377491, -9.899164879120889]),
    (6, 0, 560, [-9.911760955115124, 1.3290078381797987, -9.96603749287648]),
    (6, 0, 576, [-9.24805634947646, 3.809685953211392, -9.43845939581862]),
    (6, 0, 592, [-7.57313866225853, 6.531356910004748, -7.977008483435526]),
    (6, 0, 608, [-5.667758370913874, 8.239425699335051, -6.333286851786505]),
    (6, 0, 624, [-3.6033644672229608, 9.328385254221725, -4.696952304448069]),
    (6, 0, 640, [-2.3474485448440703, 9.720727202185598, -3.8703073333613256]),
    (6, 0, 656, [-0.8815447617004598, 9.961222378136155, -3.238127985427646]),
    (6, 0, 672, [0.4412733946430235, 9.990410429883587, -3.151536833511644]),
    (6, 0, 688, [1.9175399262451664, 9.814582841660991, -3.638600364763848]),
    (6, 0, 704, [3.191235995116483, 9.477288812935006, -4.405664520483923]),
    (6, 0, 720, [4.93325054503811, 8.699130032607178, -5.725656538388907]),
    (6, 0, 736, [6.992207500132733, 7.149859092873015, -7.469233466088373]),
    (6, 0, 752, [8.555581742431775, 5.17811359294102, -8.838858988308694]),
    (6, 0, 768, [9.778446297962338, 2.095629850761026, -9.872358821242534]),
    (6, 0, 784, [9.998742954563093, -0.18384444114106496, -9.97702671796104]),
    (6, 0, 800, [9.726027154103486, -2.3263618996199233, -9.59267752978272]),
    (6, 0, 816, [8.307042968863936, -5.569091430407089, -7.949211624043951]),
    (6, 0, 832, [6.172917459580107, -7.86815301754012, -5.476347002288979]),
    (6, 0, 848, [4.658306273299823, -8.848832363741378, -3.549959778502798]),
    (6, 0, 864, [3.8971323126915984, -9.209408751237737, -2.3936776448689634]),
    (6, 0, 880, [3.1743590661234937, -9.482807188903289, -0.5923312412980162]),
    (6, 0, 889, [3.122498999199201, -9.5, 0.0]),
];

/// Der Umbau auf Geradenschar und Quadrik ändert die Kurven von Zylinder–Zylinder nicht.
#[test]
fn cylinder_results_unchanged() {
    let tol = Tolerance::default();
    for &(n, curve, count) in COUNTS {
        let (offset, r) = case(n);
        let res = cylinder_cylinder(&Frame::WORLD, 10.0, &hole_x(offset), r, &tol);
        let SurfaceIntersection::Curves(cs) = res else {
            panic!("case {n}: expected curves, got {res:?}");
        };
        let want = CURVES
            .iter()
            .find(|(m, _)| *m == n)
            .map(|(_, k)| *k)
            .expect("curve count of the case");
        assert_eq!(cs.len(), want, "case {n}: number of curves");
        let Curve::Nurbs(c) = &cs[curve] else {
            panic!("case {n}: expected a NURBS curve");
        };
        let cp = c.control_points();
        assert_eq!(
            cp.len(),
            count,
            "case {n} curve {curve}: control point count"
        );
        for &(m, k, i, p) in REFERENCE {
            if (m, k) != (n, curve) {
                continue;
            }
            let d = (cp[i] - DVec3::from_array(p)).length();
            assert!(
                d <= 1e-12,
                "case {n} curve {curve} point {i} moved by {d:e}"
            );
        }
    }
}

/// Analytische `D'` und `D''` gegen zentrale Differenzen (Schritt `DIRECTION_STEP`; `D''` aus
/// Differenzen von `D'`), für Zylinder–Zylinder (α fest) und Kegel gegen Zylinder (α(θ)).
#[test]
fn disc_derivs_match_finite_differences() {
    let tilted = {
        let z = DVec3::new(0.2, 0.9, 0.3).normalize();
        let x = z.any_orthonormal_vector();
        Frame {
            origin: DVec3::new(0.5, -1.0, 2.0),
            x,
            y: z.cross(x),
            z,
        }
    };
    let shaft = Quadric::from_surface(&Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 10.0,
    })
    .expect("quadric");
    let sphere = Quadric::from_surface(&Surface::Sphere {
        frame: Frame::WORLD,
        radius: 7.0,
    })
    .expect("quadric");
    let pairs = [
        Pair::new(Ruled::cylinder(&hole_x(3.0), 4.0), shaft),
        Pair::new(Ruled::cylinder(&tilted, 4.0), shaft),
        Pair::new(Ruled::cone(&tilted, 3.0, 0.4), shaft),
        Pair::new(Ruled::cone(&tilted, 3.0, -0.7), sphere),
    ];
    let h = DIRECTION_STEP;
    for (k, pair) in pairs.iter().enumerate() {
        for i in 0..24 {
            let t = TAU * (i as f64 + 0.3) / 24.0;
            let (d1, d2) = pair.disc_derivs(t);
            let fd1 = (pair.disc(t + h) - pair.disc(t - h)) / (2.0 * h);
            let fd2 = (pair.disc_derivs(t + h).0 - pair.disc_derivs(t - h).0) / (2.0 * h);
            let scale = 1.0 + pair.disc(t).abs() + d1.abs() + d2.abs();
            assert!(
                (d1 - fd1).abs() <= 1e-6 * scale,
                "pair {k}: D' at {t}: {d1} vs {fd1}"
            );
            assert!(
                (d2 - fd2).abs() <= 1e-6 * scale,
                "pair {k}: D'' at {t}: {d2} vs {fd2}"
            );
        }
    }
}

/// Kegel mit Achse Z, r 5, Steigung 0,5 (Spitze bei z −10, Öffnung nach +Z).
fn cone_z() -> Surface {
    Surface::Cone {
        frame: Frame::WORLD,
        radius: 5.0,
        slope: 0.5,
    }
}

/// Berührentscheidung am Kegel: Die Mantellinie eines Zylinders (Achse X, r 3), die den Kegel
/// berührt, hat `gap ≈ 0`, am eigenen Ast wie am Gegenast. Mitten (c, 0) mit `c = 5 + 3 √1,25`
/// bzw. (c, −30) mit `c = 10 + 3 √1,25` (siehe `tests/quadric_cones.rs`). Der Abstand nur zum
/// eigenen Ast (`Surface::implicit`) wäre am Gegenast etwa der doppelte Achsabstand.
#[test]
fn gap_sees_touches_on_both_nappes() {
    let q = Quadric::from_surface(&cone_z()).expect("quadric");
    let k = 1.25f64.sqrt();
    // (Mitte y, Mitte z, Richtung vom Mittelpunkt zum Berührpunkt in (y, z)).
    let cases = [
        (5.0 + 3.0 * k, 0.0, (-1.0 / k, 0.5 / k)),
        (10.0 + 3.0 * k, -30.0, (-1.0 / k, -0.5 / k)),
    ];
    for (cy, cz, (ry, rz)) in cases {
        let f = Frame {
            origin: DVec3::new(0.0, cy, cz),
            x: DVec3::Y,
            y: DVec3::Z,
            z: DVec3::X,
        };
        let pair = Pair::new(Ruled::cylinder(&f, 3.0), q);
        let t = rz.atan2(ry);
        let gap = pair.gap(t);
        assert!(gap.abs() <= 1e-9, "touch at z {cz}: gap {gap:e}");
        let (_, b, _) = pair.coeffs(t);
        let on_own = q.on_sheet(pair.point(t, -b / 2.0), &Tolerance::default());
        assert_eq!(on_own, cz == 0.0, "touch at z {cz}: sheet");
    }
}

/// `α(θ)` mit Nullstelle: Mantellinie parallel zu einer Kegelmantellinie (α ≡ 0) und
/// Vorzeichenwechsel von α (Kegel A, 45°, gegen Kegel B mit Steigung 2 quer dazu). Beides ist ein
/// unbeschränkter Ast, Rückfall. Fall 8 (Welle gegen Senkung) hat α > 0 überall.
#[test]
fn alpha_zero_is_unbounded() {
    let tol = Tolerance::default();
    let cone = Quadric::from_surface(&cone_z()).expect("quadric");
    let along = {
        let z = DVec3::new(0.5, 0.0, 1.0).normalize();
        Frame {
            origin: DVec3::new(3.0, 0.0, 0.0),
            x: DVec3::Y,
            y: z.cross(DVec3::Y),
            z,
        }
    };
    assert!(Pair::new(Ruled::cylinder(&along, 2.0), cone).unbounded(&tol));

    let a = Surface::Cone {
        frame: Frame::WORLD,
        radius: 3.0,
        slope: 1.0,
    };
    let b = Surface::Cone {
        frame: Frame {
            origin: DVec3::new(0.0, 0.0, 4.0),
            ..hole_x(0.0)
        },
        radius: 2.0,
        slope: 2.0,
    };
    let pair = Pair::new(
        Ruled::cone(&Frame::WORLD, 3.0, 1.0),
        Quadric::from_surface(&b).expect("quadric"),
    );
    let (a0, a1) = (pair.coeffs(0.0).0, pair.coeffs(0.5 * PI).0);
    assert!(a0 < 0.0 && a1 > 0.0, "alpha must change sign: {a0}, {a1}");
    assert!(pair.unbounded(&tol));
    let res = quadric_quadric(&a, &b, &tol);
    assert!(
        matches!(res, SurfaceIntersection::Unsupported),
        "expected Unsupported, got {res:?}"
    );

    let countersink = Quadric::from_surface(&Surface::Cone {
        frame: Frame {
            origin: DVec3::ZERO,
            x: DVec3::new(0.5, 0.0, -(0.75f64.sqrt())),
            y: DVec3::Y,
            z: DVec3::new(0.75f64.sqrt(), 0.0, 0.5),
        },
        radius: 0.0,
        slope: 16.0 / 30.0,
    })
    .expect("quadric");
    assert!(!Pair::new(Ruled::cylinder(&Frame::WORLD, 10.0), countersink).unbounded(&tol));
}

/// Doppelte Nullstelle von α ohne Vorzeichenwechsel zwischen den Proben: zwei 45°-Kegel mit
/// senkrechten Achsen, `α(θ) = 2 sin²(θ − φ)`. Bei φ = 0,3 ist α an der nächsten Probe etwa
/// 9e-7, weit über der Schwelle; erst das Nachschärfen des Minimums von |α| findet die Null.
/// Die Kugel hat dagegen `α = |d|² > 0` auf jeder Mantellinie.
#[test]
fn alpha_double_zero_is_unbounded() {
    let tol = Tolerance::default();
    let phi = 0.3_f64;
    let z = DVec3::new(phi.cos(), phi.sin(), 0.0);
    let b = Surface::Cone {
        frame: Frame {
            origin: DVec3::new(0.0, 0.0, 10.0),
            x: DVec3::Z,
            y: z.cross(DVec3::Z),
            z,
        },
        radius: 3.0,
        slope: 1.0,
    };
    let pair = Pair::new(
        Ruled::cone(&Frame::WORLD, 5.0, 1.0),
        Quadric::from_surface(&b).expect("quadric"),
    );
    let step = TAU / ROOT_SAMPLES as f64;
    let nearest = (phi / step).round() * step;
    assert!(
        pair.coeffs(nearest).0 > 1e2 * tol.angular,
        "alpha must stay clear of zero at the samples"
    );
    assert!(
        pair.coeffs(phi).0.abs() <= 1e-12,
        "alpha must vanish at phi"
    );
    assert!(pair.unbounded(&tol));

    let sphere = Quadric::from_surface(&Surface::Sphere {
        frame: Frame {
            origin: DVec3::new(8.0, 3.0, 5.0),
            ..Frame::WORLD
        },
        radius: 6.0,
    })
    .expect("quadric");
    for ruled in [
        Ruled::cylinder(&Frame::WORLD, 10.0),
        Ruled::cone(&Frame::WORLD, 5.0, 1.0),
    ] {
        assert!(!Pair::new(ruled, sphere).unbounded(&tol));
    }
}

/// Meldung „durch die Kegelspitze“ (Task 4): Spitze auf dem Mantel bzw. auf der Kugel ja, Spitze
/// neben der Fläche oder nur am Gegenast eines anderen Kegels nein.
#[test]
fn through_cone_apex_names_the_apex_cases() {
    let tol = Tolerance::default();
    let shaft = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 10.0,
    };
    let cone_at = |origin: DVec3| Surface::Cone {
        frame: Frame {
            origin,
            ..Frame::WORLD
        },
        radius: 0.0,
        slope: 0.4,
    };
    let ball = Surface::Sphere {
        frame: Frame::WORLD,
        radius: 10.0,
    };
    let on = cone_at(DVec3::new(10.0, 0.0, -10.0));
    let beside = cone_at(DVec3::new(11.0, 0.0, -10.0));
    assert!(through_cone_apex(&shaft, &on, &tol));
    assert!(through_cone_apex(&on, &shaft, &tol));
    assert!(through_cone_apex(
        &ball,
        &cone_at(DVec3::new(0.0, 0.0, 10.0)),
        &tol
    ));
    assert!(!through_cone_apex(&shaft, &beside, &tol));
    // Spitze (0, 0, −20) auf dem Gegenast des Kegels mit Spitze im Ursprung (r 0,4·|z|):
    // Der Kegel öffnet nach +Z, der Punkt liegt darunter.
    let upper = cone_at(DVec3::ZERO);
    let below = Surface::Cone {
        frame: Frame {
            origin: DVec3::new(8.0, 0.0, -20.0),
            ..Frame::WORLD
        },
        radius: 0.0,
        slope: -0.4,
    };
    assert!(!through_cone_apex(&upper, &below, &tol));
}
