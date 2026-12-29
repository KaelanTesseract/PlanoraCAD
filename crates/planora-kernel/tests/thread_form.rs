//! Freier Gewindekörper (TP 11 Etappe 3): Maße, Dichtheit und spätere Schnitte.

use planora_kernel::thread_form::{ThreadForm, ThreadFormError, thread_body};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, PI};
use std::f64::consts::FRAC_PI_2;

/// Größen außen: Spitze, Grund, Flanke, Steigung.
const M3: [f64; 4] = [1.4605, 1.1735, 1.317, 0.5];
const M10_FINE: [f64; 4] = [4.93, 4.36, 4.62, 1.0];
const M10: [f64; 4] = [4.925, 4.0705, 4.464, 1.5];
const M24: [f64; 4] = [11.8, 10.1, 10.9, 3.0];
const M64: [f64; 4] = [31.76, 28.3, 29.9, 6.0];
/// M10x1,5 innen, 6H.
const M10_INNER: [f64; 4] = [4.263, 5.099, 4.558, 1.5];

fn form([crest, root, flank, pitch]: [f64; 4]) -> ThreadForm {
    ThreadForm {
        crest,
        root,
        flank,
        pitch,
        half_angle: 30f64.to_radians(),
        right_handed: true,
    }
}

/// Gewinde ab der Höhe 0 in Weltlage, verankert am Anfang.
fn body(form: &ThreadForm, length: f64) -> Solid {
    thread_body(form, &Frame::WORLD, 0.0, length, 0.0).unwrap()
}

/// Querschnitt des Gewindekörpers: Bögen an Spitze und Grund, dazwischen Flanken mit `r` linear
/// im Winkel. Beim Kern des Innengewindes gilt dieselbe Formel.
fn area(f: &ThreadForm) -> f64 {
    let (crest, root) = (f.half_width(f.crest), f.half_width(f.root));
    let flanks = (root - crest) * (f.crest.powi(2) + f.crest * f.root + f.root.powi(2)) / 3.0;
    f.crest.powi(2) * crest + f.root.powi(2) * (PI - root) + flanks
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-6, &|| false)
        .unwrap()
        .volume
}

fn assert_volume(s: &Solid, want: f64, relative: f64) {
    let got = volume(s);
    assert!(
        (got - want).abs() <= relative * want,
        "Volumen {got}, erwartet {want}"
    );
}

fn assert_sound(s: &Solid, what: &str) {
    validate(s).unwrap_or_else(|e| panic!("{what}: {e}"));
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 0.01,
    };
    let mesh = planora_mesh::tessellate(s, &options).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(
        planora_mesh::is_watertight(&mesh, 1e-6),
        "{what}: nicht dicht"
    );
}

fn assert_error(form: &ThreadForm, length: f64, want: ThreadFormError) {
    let got = thread_body(form, &Frame::WORLD, 0.0, length, 0.0).map(|s| s.faces.len());
    assert_eq!(got, Err(want), "{form:?}, Länge {length}");
}

/// Mitte des Bogens mit Radius `radius` am Körperende in der Höhe `z` (im Rahmen `frame`).
fn arc_middle(s: &Solid, frame: &Frame, z: f64, radius: f64) -> DVec3 {
    let mut arcs = s.edges.iter().filter_map(|(_, e)| match &e.curve {
        Curve::Circle {
            frame: f,
            radius: r,
        } if (r - radius).abs() < 1e-12 && (frame.to_local(f.origin).z - z).abs() < 1e-9 => {
            Some(frame.to_local(e.curve.point(0.5 * (e.t0 + e.t1))))
        }
        _ => None,
    });
    let middle = arcs.next().expect("Bogen am Körperende");
    assert!(arcs.next().is_none(), "nur ein Bogen je Radius und Ende");
    middle
}

fn assert_near(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < 1e-9, "{got} statt {want}");
}

#[test]
fn half_width_is_the_angle_of_the_material() {
    let outer = form(M10);
    assert!((outer.half_width(outer.flank) - FRAC_PI_2).abs() < 1e-12);
    assert!(outer.half_width(outer.crest) < FRAC_PI_2);
    let inner = form(M10_INNER);
    assert!((inner.half_width(inner.crest).to_degrees() - 49.1).abs() < 0.05);
    let groove = 180.0 - inner.half_width(inner.root).to_degrees();
    assert!((groove - 15.04).abs() < 0.005, "Nut {groove}");
}

#[test]
fn volume_matches_fusion() {
    for right_handed in [true, false] {
        let f = ThreadForm {
            right_handed,
            ..form(M10)
        };
        assert_volume(&body(&f, 30.0), 1897.398, 2e-4);
    }
}

fn check_turns(size: [f64; 4], turns: f64, right_handed: bool) {
    let f = ThreadForm {
        right_handed,
        ..form(size)
    };
    let length = turns * f.pitch;
    let s = body(&f, length);
    assert_sound(&s, &format!("{f:?}, {turns} Gänge"));
    assert_volume(&s, area(&f) * length, 1e-5);
}

macro_rules! turns_are_valid_and_watertight {
    ($($name:ident: $size:expr, $turns:expr, $hands:expr;)*) => {$(
        #[test]
        fn $name() {
            for right_handed in $hands {
                check_turns($size, $turns, right_handed);
            }
        }
    )*};
}

turns_are_valid_and_watertight! {
    three_turns_are_valid_and_watertight_m3: M3, 3.3, [true, false];
    three_turns_are_valid_and_watertight_m10_fine: M10_FINE, 3.3, [true, false];
    three_turns_are_valid_and_watertight_m10: M10, 3.3, [true, false];
    three_turns_are_valid_and_watertight_m24: M24, 3.3, [true, false];
    three_turns_are_valid_and_watertight_m64: M64, 3.3, [true, false];
    three_turns_are_valid_and_watertight_inner: M10_INNER, 3.3, [true, false];
    twenty_turns_are_valid_and_watertight_m3: M3, 20.0, [true, false];
    twenty_turns_are_valid_and_watertight_m10_fine: M10_FINE, 20.0, [true, false];
    twenty_turns_are_valid_and_watertight_m10: M10, 20.0, [true, false];
    twenty_turns_are_valid_and_watertight_m24: M24, 20.0, [true, false];
    twenty_turns_are_valid_and_watertight_m64_right: M64, 20.0, [true];
    twenty_turns_are_valid_and_watertight_m64_left: M64, 20.0, [false];
    twenty_turns_are_valid_and_watertight_inner: M10_INNER, 20.0, [true, false];
}

/// Größtes Rohrgewinde G 6 (55°): Die Abweichung der Schraubenkanten wächst mit dem Radius.
#[test]
fn largest_pipe_thread_is_valid() {
    let f = ThreadForm {
        half_angle: 27.5f64.to_radians(),
        ..form([81.915, 80.436, 81.1755, 25.4 / 11.0])
    };
    let length = 3.3 * f.pitch;
    let s = body(&f, length);
    assert_sound(&s, "G 6");
    assert_volume(&s, area(&f) * length, 1e-5);
}

/// Längen dicht an einer Abschnittsgrenze (0,4137 + k halbe Gänge) lassen keinen Splitter übrig.
#[test]
fn length_next_to_a_section_height_is_valid() {
    let f = form(M10);
    let half_turn = 0.5 * f.pitch;
    for sections in [0.4137, 4.4137] {
        for extra in [-1e-5, 0.0, 1e-9, 1e-5] {
            let length = sections * half_turn + extra;
            let s = body(&f, length);
            assert_sound(&s, &format!("Länge {length}"));
            assert_volume(&s, area(&f) * length, 1e-5);
        }
    }
}

#[test]
fn edges_lie_on_both_faces() {
    let hands = [true, false];
    let sizes = [M3, M10, M64, M10_INNER];
    for (size, right_handed) in sizes.iter().flat_map(|s| hands.map(|h| (*s, h))) {
        let f = ThreadForm {
            right_handed,
            ..form(size)
        };
        let s = body(&f, 3.3 * f.pitch);
        let mut checked = 0;
        for (id, e) in s.edges.iter() {
            let height = s.vertices[e.end].point.z - s.vertices[e.start].point.z;
            if height.abs() < 1e-9 {
                continue;
            }
            let faces: Vec<_> = s
                .faces
                .iter()
                .filter(|(_, f)| f.outer.half_edges.iter().any(|h| h.edge == id))
                .collect();
            assert_eq!(faces.len(), 2);
            for i in 0..17 {
                let p = e.curve.point(e.t0 + (e.t1 - e.t0) * f64::from(i) / 16.0);
                for (_, face) in &faces {
                    let (u, v) = face.surface.project(p);
                    let gap = face.surface.point(u, v).distance(p);
                    assert!(gap < 1e-6, "{size:?}: Abstand {gap}");
                }
            }
            checked += 1;
        }
        assert!(checked >= 4 * 7, "{checked} Schraubenkanten");
    }
}

/// Bei der Höhe `anchor` liegt die Nut auf −Y, außen also die Spitze auf +Y; rechts wächst der
/// Winkel mit der Höhe. So misst es Fusion (T-D5).
#[test]
fn anchor_and_handedness_place_the_thread() {
    let z = DVec3::new(1.0, 2.0, 2.0) / 3.0;
    let x = z.any_orthonormal_vector();
    let frame = Frame {
        origin: DVec3::new(3.0, -7.0, 11.0),
        x,
        y: z.cross(x),
        z,
    };
    for size in [M10, M10_INNER] {
        // Der breite Bogen ist außen die Spitze, innen die Nut.
        let at = if size[0] < size[1] { -1.0 } else { 1.0 };
        for (right_handed, side) in [(true, -at), (false, at)] {
            let f = ThreadForm {
                right_handed,
                ..form(size)
            };
            let ridge = f.crest.max(f.root);
            let quarter = 0.25 * f.pitch;
            let s = thread_body(&f, &frame, 5.0, 5.0 + quarter, 5.0).unwrap();
            assert_sound(&s, "Lage im Raum");
            let at_anchor = arc_middle(&s, &frame, 5.0, ridge);
            assert_near(at_anchor, DVec3::new(0.0, at * ridge, 5.0));
            let above = arc_middle(&s, &frame, 5.0 + quarter, ridge);
            assert_near(above, DVec3::new(side * ridge, 0.0, 5.0 + quarter));
            // Der Anker darf außerhalb des Körpers liegen.
            let s = thread_body(&f, &frame, 5.0, 8.0, 5.0 - quarter).unwrap();
            let start = arc_middle(&s, &frame, 5.0, ridge);
            assert_near(start, DVec3::new(side * ridge, 0.0, 5.0));
        }
    }
}

#[test]
fn faces_carry_the_same_roles_in_all_sections() {
    for size in [M10, M10_INNER] {
        let s = body(&form(size), 3.3 * size[3]);
        let mut count = std::collections::BTreeMap::new();
        for (_, face) in s.faces.iter() {
            let role = face.tag.as_ref().unwrap().role.as_str();
            *count.entry(role).or_insert(0) += 1;
            if let Surface::Cylinder { radius, .. } = face.surface {
                let want = if role == "gewinde:spitze" {
                    size[0]
                } else {
                    size[1]
                };
                assert_eq!(radius, want, "{role}");
            }
        }
        let want = [
            ("gewinde:ende", 2),
            ("gewinde:flanke-a", 8),
            ("gewinde:flanke-b", 8),
            ("gewinde:grund", 8),
            ("gewinde:spitze", 8),
        ];
        assert_eq!(count.into_iter().collect::<Vec<_>>(), want);
    }
}

// --- Spätere Schnitte, M10x1,5 ---

fn moved(s: &Solid, m: DMat4) -> Solid {
    AnalyticKernel::default().transform(s, &m).unwrap()
}

/// Halbraum über der Ebene durch die Achse in der Höhe `z`, um `tilt` um X gekippt.
fn half_space(z: f64, tilt: f64) -> Solid {
    let block = AnalyticKernel::default()
        .make_box(DVec3::new(198.0, 198.0, 999.0))
        .unwrap();
    moved(
        &block,
        DMat4::from_translation(DVec3::new(0.0, 0.0, z))
            * DMat4::from_rotation_x(tilt)
            * DMat4::from_translation(DVec3::new(-99.0, -99.0, 0.0)),
    )
}

fn cut(s: &Solid, tool: &Solid, what: &str) -> Solid {
    let result = AnalyticKernel::default()
        .boolean(s, tool, BoolOp::Difference)
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_sound(&result, what);
    result
}

fn check_height(f: &ThreadForm, z: f64) {
    let s = cut(
        &body(f, 3.0 * f.pitch),
        &half_space(z, 0.0),
        &format!("Höhe {z}"),
    );
    assert_volume(&s, area(f) * z, 1e-5);
}

#[test]
fn cuts_at_any_height_work() {
    let f = form(M10);
    for i in 0..12 {
        check_height(&f, f.pitch * (1.5 + f64::from(i) / 12.0));
    }
}

#[test]
fn cuts_at_half_turns_from_the_start_work() {
    let f = form(M10);
    for k in 1..=5 {
        check_height(&f, 0.75 * f64::from(k));
    }
}

/// Inhalt des Stücks, das ein Querzylinder (Radius `r`, Achsabstand `offset`, Höhe `z`) aus einem
/// glatten Bolzen mit Radius `rod` und Länge `length` nimmt.
fn drilled(rod: f64, length: f64, r: f64, offset: f64, z: f64) -> f64 {
    let n = 2000;
    let width = 2.0 * r / f64::from(n);
    (0..n)
        .map(|i| {
            let across = -r + width * (f64::from(i) + 0.5);
            let half = (r * r - across * across).sqrt();
            let height = (z + half).min(length) - (z - half).max(0.0);
            let y = offset + across;
            2.0 * (rod * rod - y * y).max(0.0).sqrt() * height.max(0.0) * width
        })
        .sum()
}

fn check_cross_holes(relative_radius: f64) {
    let f = form(M10);
    let length = 3.0 * f.pitch;
    let s = body(&f, length);
    let r = relative_radius * f.crest;
    let drill = AnalyticKernel::default()
        .make_cylinder(r, 8.0 * f.crest)
        .unwrap();
    for i in 0..12 {
        let turn = 0.31 * f64::from(i);
        let offset = [0.0, 0.07, -0.3][i as usize / 4] * f.crest;
        let z = 0.5 * length + 0.1 * f.pitch * f64::from(i);
        let tool = moved(
            &drill,
            DMat4::from_rotation_z(turn)
                * DMat4::from_translation(DVec3::new(-4.0 * f.crest, offset, z))
                * DMat4::from_rotation_y(FRAC_PI_2),
        );
        let what = format!("Querzylinder {i}, r {r}, Versatz {offset}, Höhe {z}");
        let removed = area(&f) * length - volume(&cut(&s, &tool, &what));
        let least = drilled(f.root, length, r, offset, z);
        let most = drilled(f.crest, length, r, offset, z);
        assert!(
            least < removed && removed < most,
            "{what}: {removed} nicht zwischen {least} und {most}"
        );
    }
}

#[test]
fn small_cross_holes_work() {
    check_cross_holes(0.15);
}

#[test]
fn medium_cross_holes_work() {
    check_cross_holes(0.25);
}

#[test]
fn large_cross_holes_work() {
    check_cross_holes(0.4);
}

#[test]
fn tilted_cuts_work() {
    let f = form(M10);
    let length = 3.0 * f.pitch;
    let s = body(&f, length);
    for i in 1..=6 {
        let tilt = 0.2 * f64::from(i);
        let what = format!("Ebene unter {tilt} rad");
        let share = volume(&cut(&s, &half_space(0.5 * length, tilt), &what)) / volume(&s);
        assert!((share - 0.5).abs() < 0.03, "{what}: Anteil {share}");
    }
}

// --- Unmögliche Maße ---

#[test]
fn impossible_dimensions_are_refused() {
    let good = form(M10);
    let bad = [
        // Die Flanken treffen sich vor der Spitze.
        ThreadForm { crest: 5.2, ..good },
        // Die Nut ist am Grund geschlossen.
        ThreadForm { root: 3.7, ..good },
        ThreadForm {
            root: good.crest,
            ..good
        },
        ThreadForm {
            crest: f64::NAN,
            ..good
        },
        ThreadForm { root: 0.0, ..good },
        ThreadForm { root: -1.0, ..good },
        ThreadForm {
            flank: f64::INFINITY,
            ..good
        },
        ThreadForm { pitch: 0.0, ..good },
        ThreadForm {
            pitch: f64::NAN,
            ..good
        },
        ThreadForm {
            half_angle: 0.0,
            ..good
        },
        ThreadForm {
            half_angle: FRAC_PI_2,
            ..good
        },
        ThreadForm {
            crest: 3.8,
            ..form(M10_INNER)
        },
        ThreadForm {
            root: 5.4,
            ..form(M10_INNER)
        },
    ];
    for f in bad {
        assert_eq!(f.check(), Err(ThreadFormError::Dimensions), "{f:?}");
        assert_error(&f, 30.0, ThreadFormError::Dimensions);
    }
    assert_eq!(good.check(), Ok(()));
    assert_eq!(form(M10_INNER).check(), Ok(()));
}

#[test]
fn impossible_lengths_are_refused() {
    let f = form(M10);
    assert_error(&f, 0.0, ThreadFormError::TooShort);
    assert_error(&f, -5.0, ThreadFormError::TooShort);
    assert_error(&f, f64::NAN, ThreadFormError::Dimensions);
    assert_error(&f, f64::INFINITY, ThreadFormError::Dimensions);
    assert_error(&f, 201.0 * f.pitch, ThreadFormError::TooManyTurns);
    assert!(thread_body(&f, &Frame::WORLD, 0.0, 200.0 * f.pitch, 0.0).is_ok());
    let far = thread_body(&f, &Frame::WORLD, 0.0, 9.0, f64::NAN);
    assert_eq!(far.map(|_| ()), Err(ThreadFormError::Dimensions));
    let skewed = Frame {
        x: DVec3::new(2.0, 0.0, 0.0),
        ..Frame::WORLD
    };
    let skewed = thread_body(&f, &skewed, 0.0, 9.0, 0.0);
    assert_eq!(skewed.map(|_| ()), Err(ThreadFormError::Dimensions));
}

// --- Grenzen: davor ein Fehler, dahinter ein gültiger Körper ---

/// `under` wird abgelehnt, `over` ergibt einen gültigen, dichten Körper.
fn check_limit(under: &ThreadForm, over: &ThreadForm) {
    assert_error(under, 3.3 * under.pitch, ThreadFormError::Dimensions);
    let length = 3.3 * over.pitch;
    let s = body(over, length);
    assert_sound(&s, &format!("{over:?}"));
    assert_volume(&s, area(over) * length, 1e-5);
}

#[test]
fn depth_limit() {
    let with_depth = |depth: f64| ThreadForm {
        root: M10[0] - depth,
        ..form(M10)
    };
    check_limit(&with_depth(0.0099), &with_depth(0.0101));
}

/// Radius, bei dem sich die Flanken treffen: `side` 1 außen, -1 innen; davor bleibt der halbe
/// Bogen `width` (mm) frei.
fn radius_with_width(side: f64, width: f64) -> f64 {
    let f = form(M10);
    let slope = 2.0 * f.half_angle.tan();
    let sharp = f.flank + side * 0.5 * f.pitch / slope;
    sharp - side * width * f.pitch / (PI * sharp * slope)
}

#[test]
fn crest_width_limit() {
    let with_width = |width: f64| ThreadForm {
        crest: radius_with_width(1.0, width),
        ..form(M10)
    };
    check_limit(&with_width(0.0099), &with_width(0.0101));
}

#[test]
fn root_width_limit() {
    let with_width = |width: f64| ThreadForm {
        root: radius_with_width(-1.0, width),
        ..form(M10)
    };
    check_limit(&with_width(0.0099), &with_width(0.0101));
}

#[test]
fn length_limit() {
    for size in [M3, M10, M64, M10_INNER] {
        let f = form(size);
        assert_error(&f, 0.0099, ThreadFormError::TooShort);
        assert_sound(&body(&f, 0.0101), &format!("{f:?}, kürzeste Länge"));
    }
}

#[test]
fn radius_limit_outer() {
    let with_radius = |crest: f64| form([crest, crest - 3.46, crest - 1.86, 6.0]);
    check_limit(&with_radius(400.1), &with_radius(399.9));
}

#[test]
fn radius_limit_inner() {
    let with_radius = |root: f64| form([root - 3.46, root, root - 1.86, 6.0]);
    check_limit(&with_radius(400.1), &with_radius(399.9));
}

#[test]
fn pitch_limit() {
    let with_pitch = |pitch: f64| form([5.0, 4.989, 4.9945, pitch]);
    check_limit(&with_pitch(0.0499), &with_pitch(0.05));
}

/// Gewinde mit dem größeren Radius `radius`; die Flanke liegt in der Mitte.
fn centred(radius: f64, depth: f64, pitch: f64, inner: bool) -> ThreadForm {
    let (large, small) = (radius, radius - depth);
    let (crest, root) = if inner {
        (small, large)
    } else {
        (large, small)
    };
    form([crest, root, radius - 0.5 * depth, pitch])
}

/// Größte Tiefe, die `check` noch annimmt; `depth` muss angenommen werden.
fn largest_depth(depth: f64, accepted: impl Fn(f64) -> bool) -> f64 {
    let (mut low, mut high) = (depth, 100.0);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if accepted(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Ecken des erlaubten Bereichs: Was `check` annimmt, ergibt immer einen gültigen Körper.
fn check_accepted_dimensions(radius: f64, inner: bool) {
    let (mut built, mut refused, mut failures) = (0, 0, Vec::new());
    for pitch in [0.2, 1.5, 6.0] {
        // Bei `pitch / (2 tan 30°)` treffen sich die Flanken an Spitze und Grund.
        let sharp = 0.5 * pitch / 30f64.to_radians().tan();
        let medium = 0.5 * sharp.min(radius);
        let accepted = |depth: f64| centred(radius, depth, pitch, inner).check().is_ok();
        for depth in [0.0101, medium, largest_depth(medium, accepted)] {
            let half_turn = 0.5 * pitch;
            // 0,4137: erste Abschnittsgrenze; 0,4238: kleinster Rest, der ein Abschnitt wird.
            let lengths = [
                0.0101,
                0.4127 * half_turn,
                0.4147 * half_turn,
                0.4238 * half_turn,
                3.3 * pitch,
            ];
            for (length, right_handed) in lengths.iter().flat_map(|l| [(*l, true), (*l, false)]) {
                let f = ThreadForm {
                    right_handed,
                    ..centred(radius, depth, pitch, inner)
                };
                if f.check().is_err() {
                    refused += 1;
                    continue;
                }
                let s = body(&f, length);
                built += 1;
                if let Err(e) = validate(&s) {
                    failures.push(format!("{f:?}, Länge {length}: {e}"));
                } else if radius < 100.0 && length < pitch {
                    assert_sound(&s, &format!("{f:?}, Länge {length}"));
                }
            }
        }
    }
    println!("{built} gebaut, {refused} abgelehnt");
    assert!(
        failures.is_empty(),
        "{} ungültig:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!((built, refused), (90, 0), "gebaut, abgelehnt");
}

macro_rules! accepted_dimensions_are_always_valid {
    ($($name:ident: $radius:expr, $inner:expr;)*) => {$(
        #[test]
        fn $name() {
            check_accepted_dimensions($radius, $inner);
        }
    )*};
}

accepted_dimensions_are_always_valid! {
    accepted_dimensions_are_always_valid_small_outer: 0.5, false;
    accepted_dimensions_are_always_valid_small_inner: 0.5, true;
    accepted_dimensions_are_always_valid_medium_outer: 40.0, false;
    accepted_dimensions_are_always_valid_medium_inner: 40.0, true;
    accepted_dimensions_are_always_valid_largest_outer: 400.0, false;
    accepted_dimensions_are_always_valid_largest_inner: 400.0, true;
}

#[test]
fn errors_have_a_text() {
    for e in [
        ThreadFormError::Dimensions,
        ThreadFormError::TooManyTurns,
        ThreadFormError::TooShort,
        ThreadFormError::Wall,
        ThreadFormError::Neighbour,
        ThreadFormError::Trim("Ursache".into()),
    ] {
        let text = e.to_string();
        assert!(
            text.contains(' ') && !text.contains("kernel-thread"),
            "{text}"
        );
    }
    let trim = ThreadFormError::Trim("Ursache".into()).to_string();
    assert!(trim.contains("Ursache"));
    assert!(ThreadFormError::TooManyTurns.to_string().contains("200"));
    let cancelled = ThreadFormError::Cancelled.to_string();
    assert_eq!(cancelled, BooleanError::Cancelled.to_string());
}
