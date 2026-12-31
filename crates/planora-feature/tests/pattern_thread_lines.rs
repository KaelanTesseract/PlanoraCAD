//! Linien kosmetischer Gewinde an den Kopien von „Anordnung“ und „Spiegeln“ (TP 12 E5, g4, x4, t8):
//! wie in Fusion an jeder Kopie, in jeder Berechnungsart.

use crate::pattern_features::*;
use crate::pattern_holes::{ALL, THICK, block};
use crate::pattern_threads::{HERE, mirror, stud, tapped_at, thread_on};
use planora_feature::pattern::features::Compute;
use planora_feature::pattern::step::*;
use planora_feature::planes::{AxisRef, StdAxis};
use planora_feature::*;
use planora_math::DVec3;

/// Eine Linie im fertigen Körper: x und y ihrer Achse, unteres und oberes Ende, rechtsgängig.
type Line = (f64, f64, f64, f64, bool);

fn lines(d: &Document) -> Vec<Line> {
    let mut out: Vec<Line> = cosmetic_threads(d)
        .iter()
        .map(|t| {
            let at = |x: f64| t.placed.transform_point3(t.origin + t.dir * x);
            let (a, b) = (at(t.start), at(t.end));
            assert!((a - b).truncate().length() < 1e-9, "Achse steht schräg");
            // Die Ansicht zeichnet die Linie durch `placed`: Eine Spiegelung dreht sie um.
            let right = t.right_handed == (t.placed.determinant() > 0.0);
            (a.x, a.y, a.z.min(b.z), a.z.max(b.z), right)
        })
        .collect();
    out.sort_by(|a, b| (a.0, a.1, a.2).partial_cmp(&(b.0, b.1, b.2)).unwrap());
    out
}

#[track_caller]
fn shows(d: &Document, want: &[Line]) {
    let got = lines(d);
    let near = |(g, w): (&Line, &Line)| {
        let gaps = [g.0 - w.0, g.1 - w.1, g.2 - w.2, g.3 - w.3];
        gaps.iter().all(|x| x.abs() < 1e-6) && g.4 == w.4
    };
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(near),
        "{got:?} statt {want:?}"
    );
}

fn cosmetic(d: &mut Document) -> FeatureId {
    tapped_at(d, &HERE, false, None)
}

fn stud_m5(d: &mut Document) -> Vec<FeatureId> {
    vec![stud(d), thread_on(d, 3.0, "M5x0.8", None)]
}

#[test]
fn g4_every_copy_of_a_tapped_hole_has_a_line() {
    for mode in ALL {
        let mut d = Document::new();
        plate(&mut d);
        let h = cosmetic(&mut d);
        let p = add(&mut d, pattern(&[h], 3.0, 30.0, mode));
        ok(&d, p);
        let line = |x| (x, 20.0, 0.0, 10.0, true);
        shows(&d, &[line(20.0), line(50.0), line(80.0)]);
    }
}

#[test]
fn a_part_of_the_thread_stays_a_part() {
    for mode in ALL {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_at(&mut d, &HERE, false, Some((5.0, 1.0)));
        let p = add(&mut d, pattern(&[h], 2.0, 40.0, mode));
        ok(&d, p);
        let line = |x| (x, 20.0, 5.0, 9.0, true);
        shows(&d, &[line(20.0), line(60.0)]);
    }
}

/// g5: Als Flächen kopiert wächst das volle Gewinde mit der Wand, sonst bleibt es 10 lang.
#[test]
fn a_line_is_as_long_as_the_modeled_thread() {
    for (mode, low) in [
        (Compute::Optimized, -10.0),
        (Compute::Identical, 0.0),
        (Compute::Adjusted, 0.0),
    ] {
        let mut d = Document::new();
        block(&mut d, &THICK);
        let h = cosmetic(&mut d);
        let p = add(&mut d, pattern(&[h], 2.0, 60.0, mode));
        ok(&d, p);
        shows(
            &d,
            &[(20.0, 20.0, 0.0, 10.0, true), (80.0, 20.0, low, 10.0, true)],
        );
    }
}

#[test]
fn t8_x4_the_step_thread_has_lines_at_the_copies() {
    for mode in ALL {
        let mut d = Document::new();
        plate(&mut d);
        let steps = stud_m5(&mut d);
        let p = add(&mut d, pattern(&steps, 2.0, 40.0, mode));
        ok(&d, p);
        let line = |x| (x, 20.0, 10.0, 22.0, true);
        shows(&d, &[line(20.0), line(60.0)]);
    }
}

/// Neu geschnitten bleibt das Gewinde rechts, als Flächen kopiert wird es links.
#[test]
fn the_mirrored_line_turns_like_the_modeled_thread() {
    for mode in ALL {
        let right = mode != Compute::Optimized;
        let mut d = Document::new();
        plate(&mut d);
        let h = cosmetic(&mut d);
        let m = mirror(&mut d, &[h], mode);
        ok(&d, m);
        shows(
            &d,
            &[
                (20.0, 20.0, 0.0, 10.0, true),
                (80.0, 20.0, 0.0, 10.0, right),
            ],
        );

        let mut d = Document::new();
        plate(&mut d);
        let steps = stud_m5(&mut d);
        let m = mirror(&mut d, &steps, mode);
        ok(&d, m);
        shows(
            &d,
            &[
                (20.0, 20.0, 10.0, 22.0, true),
                (80.0, 20.0, 10.0, 22.0, right),
            ],
        );
    }
}

#[test]
fn nested_copies_have_lines() {
    for mode in ALL {
        let right = mode != Compute::Optimized;
        let mut d = Document::new();
        plate(&mut d);
        let h = cosmetic(&mut d);
        let inner = add(&mut d, pattern(&[h], 2.0, 15.0, mode));
        let m = mirror(&mut d, &[h, inner], mode);
        ok(&d, m);
        let line = |x, right| (x, 20.0, 0.0, 10.0, right);
        shows(
            &d,
            &[
                line(20.0, true),
                line(35.0, true),
                line(65.0, right),
                line(80.0, right),
            ],
        );
    }
}

#[test]
fn a_round_pattern_turns_the_lines() {
    for mode in ALL {
        let mut d = Document::new();
        // Platte rund um den Ursprung.
        block(
            &mut d,
            &[(-60.0, 0.0), (60.0, 0.0), (60.0, 10.0), (-60.0, 10.0)],
        );
        let h = tapped_at(&mut d, &[(5.0, 20.0)], false, None);
        let kind = FeatureKind::Pattern(Box::new(PatternStep {
            objects: set(&[h], mode),
            layout: PatternLayout::Circle {
                axis: LineRef::Axis(AxisRef::Standard(StdAxis::Z)),
                count: 2.0,
                angle: 60.0,
                spread: CircleSpread::Angle,
            },
            suppressed: vec![],
            names: Default::default(),
        }));
        let p = add(&mut d, kind);
        ok(&d, p);
        let got = lines(&d);
        assert_eq!(got.len(), 2, "{mode:?} {got:?}");
        let far = (5.0_f64 * 5.0 + 20.0 * 20.0).sqrt();
        for l in &got {
            assert!((l.0.hypot(l.1) - far).abs() < 1e-6 && l.4, "{got:?}");
        }
    }
}

/// Unterdrückte Kopien haben keine Linie, spätere Schritte nehmen die Linien mit.
#[test]
fn lines_follow_the_copies() {
    for mode in ALL {
        let mut d = Document::new();
        plate(&mut d);
        let h = cosmetic(&mut d);
        let mut kind = pattern(&[h], 3.0, 30.0, mode);
        if let FeatureKind::Pattern(p) = &mut kind {
            p.suppressed = vec![[1, 0]];
        }
        let p = add(&mut d, kind);
        ok(&d, p);
        let line = |x| (x, 20.0, 0.0, 10.0, true);
        shows(&d, &[line(20.0), line(80.0)]);
        let body = d.visible_bodies()[0].body;
        let kind = FeatureKind::Move {
            body,
            delta: DVec3::new(7.0, 0.0, 0.0),
        };
        let m = add(&mut d, kind);
        ok(&d, m);
        shows(&d, &[line(27.0), line(87.0)]);
    }
}

/// Körper anordnen und spiegeln: Der ganze Körper geht mit, beim Spiegeln wird aus rechts links.
#[test]
fn copied_bodies_have_lines() {
    let mut d = Document::new();
    plate(&mut d);
    cosmetic(&mut d);
    let body = d.visible_bodies()[0].body;
    let mut kind = pattern(&[], 2.0, 200.0, Compute::Adjusted);
    if let FeatureKind::Pattern(p) = &mut kind {
        p.objects = PlacedObjects::Bodies(vec![body]);
    }
    let p = add(&mut d, kind);
    ok(&d, p);
    let line = |x| (x, 20.0, 0.0, 10.0, true);
    shows(&d, &[line(20.0), line(220.0)]);
}

#[test]
fn repeated_faces_have_lines() {
    let mut d = Document::new();
    plate(&mut d);
    let h = cosmetic(&mut d);
    let body = d.visible_bodies()[0].body;
    let s = d.body(body).unwrap();
    let own = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.origin == h.0);
    let faces = s
        .faces
        .iter()
        .filter(|(_, f)| own(f))
        .map(|(f, _)| FaceRef::from_face(s, f, &planora_math::Tolerance::default()).unwrap())
        .collect();
    let mut kind = pattern(&[h], 2.0, 40.0, Compute::Optimized);
    if let FeatureKind::Pattern(p) = &mut kind {
        p.objects = PlacedObjects::Faces(vec![FacePick { body, faces }]);
    }
    let p = add(&mut d, kind);
    ok(&d, p);
    let line = |x| (x, 20.0, 0.0, 10.0, true);
    shows(&d, &[line(20.0), line(60.0)]);
}

/// Nur die gewählten Schritte haben eine Kopie: Das spätere Gewinde bleibt am Original.
#[test]
fn a_thread_that_is_not_chosen_has_no_line_at_the_copy() {
    for mode in [Compute::Identical, Compute::Adjusted] {
        let mut d = Document::new();
        plate(&mut d);
        let steps = stud_m5(&mut d);
        let p = add(&mut d, pattern(&steps[..1], 2.0, 40.0, mode));
        ok(&d, p);
        shows(&d, &[(20.0, 20.0, 10.0, 22.0, true)]);
    }
}

/// M-G1: Liegt ein Skizzenpunkt der Bohrung neben dem Körper und trifft erst seine Kopie, hat das
/// Loch dort seine Linie wie jedes andere.
#[test]
fn a_hole_only_the_copy_drills_has_a_line_too() {
    for (range, low) in [(None, 0.0), (Some((5.0, 1.0)), 5.0)] {
        for mode in ALL {
            let mut d = Document::new();
            plate(&mut d);
            // Der zweite Punkt liegt 10 links neben der Platte, seine Kopie bei x = 20.
            let h = tapped_at(&mut d, &[(50.0, 20.0), (-10.0, 20.0)], false, range);
            let p = add(&mut d, pattern(&[h], 2.0, 30.0, mode));
            ok(&d, p);
            let high = if range.is_some() { 9.0 } else { 10.0 };
            let line = |x| (x, 20.0, low, high, true);
            let mut want = vec![line(20.0), line(50.0), line(80.0)];
            // „Optimiert“ kopiert Flächen: Wo das Original nicht bohrt, ist auch kein Loch.
            if mode == Compute::Optimized {
                want.remove(0);
            }
            shows(&d, &want);
        }
    }
}
