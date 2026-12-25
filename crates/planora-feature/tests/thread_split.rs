//! Kosmetische Gewinde (Schritt „Gewinde“ und Gewindebohrung) zusammen mit Teilen und Kombinieren
//! (TP 13 Etappe 3): Die Linie liegt nur dort, wo ihre Wand noch steht, je Körper einmal.

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_kernel::face_ops::SilhouetteKind;
use planora_kernel::{BoolOp, Face, Surface, validate};
use planora_math::{DVec2, DVec3, Tolerance};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn at(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

#[track_caller]
fn add(d: &mut Document, name: &str, kind: FeatureKind) -> BodyRef {
    let feature = d.add_feature(name, kind).unwrap();
    let f = d.feature(feature).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{name}");
    at(feature, 0)
}

fn cylinder(d: &mut Document, diameter: f64, from: f64, to: f64) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: diameter / 2.0,
        height: to - from,
        origin: v(0.0, 0.0, from),
    };
    add(d, "Zylinder", kind)
}

/// Quader 40×40 um die Achse z.
fn block(d: &mut Document, from: f64, to: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: v(40.0, 40.0, to - from),
        origin: v(-20.0, -20.0, from),
    };
    add(d, "Quader", kind)
}

fn spec(internal: bool) -> ThreadSpec {
    ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        if internal { "6H" } else { "6g" },
        internal,
        true,
    )
    .unwrap()
}

fn pick(d: &Document, r: BodyRef, wanted: impl Fn(&Face) -> bool) -> FacePick {
    let s = d.body(r).unwrap();
    let faces: Vec<FaceRef> = s
        .faces
        .iter()
        .filter(|(_, f)| wanted(f))
        .map(|(id, _)| FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
        .collect();
    assert!(!faces.is_empty(), "keine passende Fläche");
    FacePick { body: r, faces }
}

fn is_round(f: &Face) -> bool {
    matches!(f.surface, Surface::Cylinder { .. })
}

fn thread(picks: Vec<FacePick>, internal: bool, part: Option<ThreadPart>) -> FeatureKind {
    FeatureKind::Thread(Box::new(ThreadFeature {
        picks,
        thread: spec(internal),
        internal,
        part,
    }))
}

fn part(end: ThreadEnd, length: f64) -> Option<ThreadPart> {
    Some(ThreadPart {
        end,
        length,
        offset: 0.0,
    })
}

/// Bolzen Ø 10 um die Achse z von 0 bis 30 mit Gewinde.
fn bolt(d: &mut Document, part: Option<ThreadPart>) -> BodyRef {
    let r = cylinder(d, 10.0, 0.0, 30.0);
    let kind = thread(vec![pick(d, r, is_round)], false, part);
    add(d, "Gewinde", kind)
}

/// Quader mit Gewindebohrung um die Achse z von 0 bis 30.
fn tapped(d: &mut Document) -> BodyRef {
    let r = block(d, 0.0, 30.0);
    let top = pick(d, r, |f| f.tag.as_ref().is_some_and(|t| t.role == "Deckel"));
    let kind = FeatureKind::Hole(Box::new(HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: PlaneBase::Face(top.faces[0].clone()),
            point: HolePoint::Free(DVec2::new(20.0, 20.0)),
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap: HoleTap::Tapped {
            thread: spec(true),
            range: None,
        },
        diameter: 4.0,
        tip_angle: None,
        extent: HoleExtent::All,
        flip: false,
        participants: Participants::Auto,
    }));
    add(d, "Bohrung", kind)
}

/// Ein Quader mit Loch Ø 9 und dem Schritt „Gewinde“ darin.
fn threaded_hole(d: &mut Document) -> BodyRef {
    let target = block(d, 0.0, 30.0);
    let tool = cylinder(d, 9.0, -5.0, 35.0);
    let r = combine(d, target, &[tool], BoolOp::Difference, false);
    let kind = thread(vec![pick(d, r, is_round)], true, None);
    add(d, "Gewinde", kind)
}

type Make = fn(&mut Document) -> BodyRef;

/// Die drei Teile mit einem Gewinde auf ganzer Länge.
const PARTS: [(&str, Make); 3] = [
    ("Bolzen", |d| bolt(d, None)),
    ("Gewindebohrung", tapped),
    ("Loch mit Gewinde", threaded_hole),
];

fn plane_kind(base: StandardPlane, distance: f64) -> FeatureKind {
    FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(base),
        distance,
        to: None,
    }))
}

fn plane(d: &mut Document, base: StandardPlane, distance: f64) -> FeatureId {
    d.add_feature("Ebene", plane_kind(base, distance)).unwrap()
}

fn tool(plane: FeatureId) -> SplitTool {
    SplitTool::Plane(PlaneBase::Plane(plane))
}

#[track_caller]
fn split(d: &mut Document, bodies: &[BodyRef], tools: Vec<SplitTool>) -> BodyRef {
    let kind = FeatureKind::SplitBody(SplitBodySpec {
        bodies: bodies.to_vec(),
        tools,
        extend: true,
    });
    add(d, "Körper teilen", kind)
}

#[track_caller]
fn split_wall(d: &mut Document, r: BodyRef, plane: FeatureId) -> BodyRef {
    let kind = FeatureKind::SplitFace(SplitFaceSpec {
        faces: vec![pick(d, r, is_round)],
        tools: vec![tool(plane)],
        kind: FaceSplitKind::Surface { extend: true },
    });
    add(d, "Fläche teilen", kind)
}

#[track_caller]
fn combine(
    d: &mut Document,
    target: BodyRef,
    tools: &[BodyRef],
    op: BoolOp,
    keep_tools: bool,
) -> BodyRef {
    let kind = FeatureKind::Combine(CombineSpec {
        target,
        tools: tools.to_vec(),
        op,
        keep_tools,
    });
    add(d, "Kombinieren", kind)
}

/// Körper und z-Bereich aller Linien, aufsteigend.
fn lines(d: &Document) -> Vec<(BodyRef, f64, f64)> {
    let mut out: Vec<_> = cosmetic_threads(d)
        .iter()
        .map(|t| {
            let [a, b] =
                [t.start, t.end].map(|x| t.placed.transform_point3(t.origin + t.dir * x).z);
            (t.body, a.min(b), a.max(b))
        })
        .collect();
    out.sort_by(|a, b| (a.1, a.2).partial_cmp(&(b.1, b.2)).unwrap());
    out
}

/// Genau die z-Bereiche `want`. Jede Linie hat in ihrem Körper überall eine runde Wand mit ihrem
/// Radius, und kein Körper hat zwei Linien übereinander.
#[track_caller]
fn assert_lines(d: &Document, name: &str, want: &[(f64, f64)]) {
    let got = lines(d);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let same = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| near(g.1, w.0) && near(g.2, w.1));
    assert!(same, "{name}: {got:?}, erwartet {want:?}");
    for (i, a) in got.iter().enumerate() {
        for b in &got[..i] {
            let apart = a.0 != b.0 || a.1.max(b.1) >= a.2.min(b.2) - 1e-6;
            assert!(apart, "{name}: übereinander {got:?}");
        }
    }
    for t in &cosmetic_threads(d) {
        assert!(d.visible_bodies().iter().any(|b| b.body == t.body));
        let s = d.body(t.body).unwrap();
        validate(s).unwrap();
        for i in 0..=8 {
            let z = t.start + (t.end - t.start) * f64::from(i) / 8.0;
            let p = t.placed.transform_point3(t.origin + t.dir * z);
            let wall = s.faces.iter().any(|(_, f)| {
                let Surface::Cylinder { radius, .. } = f.surface else {
                    return false;
                };
                let z = f
                    .outer
                    .half_edges
                    .iter()
                    .chain(f.inner.iter().flat_map(|l| &l.half_edges))
                    .map(|h| s.vertices[s.edges[h.edge].start].point.z);
                let (lo, hi) = z.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), z| {
                    (a.min(z), b.max(z))
                });
                near(radius, t.radius)
                    && f.same_sense != t.internal
                    && lo - 1e-6 <= p.z
                    && p.z <= hi + 1e-6
            });
            assert!(wall, "{name}: Linie in der Luft bei {p}");
        }
    }
}

#[test]
fn a_cut_across_shares_the_line() {
    for (name, make) in PARTS {
        let mut d = Document::new();
        let r = make(&mut d);
        let cut = plane(&mut d, StandardPlane::XY, 12.0);
        split(&mut d, &[r], vec![tool(cut)]);
        assert_lines(&d, name, &[(0.0, 12.0), (12.0, 30.0)]);
        let got = lines(&d);
        assert_ne!(got[0].0, got[1].0, "{name}");
        // Zwei Schnitte auf einmal: drei Stücke.
        let mut d = Document::new();
        let r = make(&mut d);
        let cuts = [8.0, 20.0].map(|z| tool(plane(&mut d, StandardPlane::XY, z)));
        split(&mut d, &[r], cuts.to_vec());
        assert_lines(&d, name, &[(0.0, 8.0), (8.0, 20.0), (20.0, 30.0)]);
    }
}

#[test]
fn a_partial_thread_stays_in_its_piece() {
    for (end, length, want) in [
        (ThreadEnd::High, 10.0, vec![(20.0, 30.0)]),
        (ThreadEnd::Low, 10.0, vec![(0.0, 10.0)]),
        (ThreadEnd::High, 24.0, vec![(6.0, 12.0), (12.0, 30.0)]),
        (ThreadEnd::Low, 12.0, vec![(0.0, 12.0)]),
    ] {
        let mut d = Document::new();
        let r = bolt(&mut d, part(end, length));
        let cut = plane(&mut d, StandardPlane::XY, 12.0);
        split(&mut d, &[r], vec![tool(cut)]);
        assert_lines(&d, &format!("{end:?} {length}"), &want);
    }
}

#[test]
fn a_cut_along_the_axis_leaves_one_line_per_half() {
    for (name, make) in PARTS {
        let mut d = Document::new();
        let r = make(&mut d);
        split(
            &mut d,
            &[r],
            vec![SplitTool::Plane(PlaneBase::Standard(StandardPlane::YZ))],
        );
        assert_lines(&d, name, &[(0.0, 30.0), (0.0, 30.0)]);
    }
}

fn silhouette(body: BodyRef, axis: StdAxis, kind: SilhouetteKind) -> FeatureKind {
    let view = DirectionRef::Axis(axis);
    FeatureKind::SilhouetteSplit(SilhouetteSpec { body, view, kind })
}

#[test]
fn a_silhouette_split_keeps_the_lines() {
    let mut d = Document::new();
    let r = bolt(&mut d, None);
    add(
        &mut d,
        "Silhouette",
        silhouette(r, StdAxis::X, SilhouetteKind::Solid),
    );
    assert_lines(&d, "Körper", &[(0.0, 30.0), (0.0, 30.0)]);
    let mut d = Document::new();
    let r = bolt(&mut d, None);
    add(
        &mut d,
        "Silhouette",
        silhouette(r, StdAxis::X, SilhouetteKind::Faces),
    );
    assert_lines(&d, "Flächen", &[(0.0, 30.0)]);
}

#[test]
fn a_divided_wall_keeps_one_line() {
    for (name, make) in PARTS {
        for (base, distance) in [(StandardPlane::XY, 12.0), (StandardPlane::YZ, 0.0)] {
            let mut d = Document::new();
            let r = make(&mut d);
            let cut = plane(&mut d, base, distance);
            split_wall(&mut d, r, cut);
            assert_lines(&d, name, &[(0.0, 30.0)]);
        }
    }
}

/// Auf einem Teil der geteilten Fläche liegt später ein neues Gewinde: Dort gilt nur dieses.
#[test]
fn a_new_thread_on_a_divided_wall_replaces_the_line_there() {
    let mut d = Document::new();
    let r = bolt(&mut d, None);
    let cut = plane(&mut d, StandardPlane::XY, 12.0);
    let r = split_wall(&mut d, r, cut);
    let s = d.body(r).unwrap();
    let upper: Vec<FaceRef> = s
        .faces
        .iter()
        .filter(|(_, f)| {
            is_round(f)
                && f.outer
                    .half_edges
                    .iter()
                    .chain(f.inner.iter().flat_map(|l| &l.half_edges))
                    .any(|h| s.vertices[s.edges[h.edge].start].point.z > 29.0)
        })
        .map(|(id, _)| FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
        .collect();
    assert_eq!(upper.len(), 1);
    let picks = vec![FacePick {
        body: r,
        faces: upper,
    }];
    let new = add(&mut d, "Gewinde", thread(picks, false, None));
    assert_lines(&d, "oben neu", &[(0.0, 12.0), (12.0, 30.0)]);
    let of_new: Vec<f64> = cosmetic_threads(&d)
        .iter()
        .filter(|t| t.feature == new.feature)
        .map(|t| (t.end - t.start).abs())
        .collect();
    assert_eq!(of_new.len(), 1);
    assert!((of_new[0] - 18.0).abs() < 1e-6);
}

/// Gewindebolzen als Ziel oder als Werkzeug, dazu ein Quader von 10 bis 20.
#[test]
fn a_combined_bolt_shows_the_rest_of_its_wall() {
    use BoolOp::{Difference, Intersection, Union};
    let ends = [(0.0, 10.0), (20.0, 30.0)];
    let whole = (0.0, 30.0);
    for (op, bolt_first, keep, want) in [
        (Union, true, false, ends.to_vec()),
        (Union, false, false, ends.to_vec()),
        (Union, true, true, ends.to_vec()),
        // Der stehen gebliebene Bolzen und die Vereinigung.
        (Union, false, true, vec![ends[0], whole, ends[1]]),
        (Difference, true, false, ends.to_vec()),
        (Difference, true, true, ends.to_vec()),
        // Im Quader bleibt ein Loch: Das Außengewinde ist dort weg.
        (Difference, false, false, vec![]),
        (Difference, false, true, vec![whole]),
        (Intersection, true, false, vec![(10.0, 20.0)]),
        (Intersection, true, true, vec![(10.0, 20.0)]),
        (Intersection, false, false, vec![(10.0, 20.0)]),
        (Intersection, false, true, vec![whole, (10.0, 20.0)]),
    ] {
        let mut d = Document::new();
        let b = bolt(&mut d, None);
        let q = block(&mut d, 10.0, 20.0);
        let (target, tool) = if bolt_first { (b, q) } else { (q, b) };
        combine(&mut d, target, &[tool], op, keep);
        let name = format!("{op:?}, Bolzen zuerst {bolt_first}, behalten {keep}");
        assert_lines(&d, &name, &want);
    }
}

/// Dasselbe mit Gewindelöchern von 0 bis 30.
#[test]
fn a_combined_hole_shows_the_rest_of_its_wall() {
    use BoolOp::{Difference, Intersection, Union};
    for (name, make) in &PARTS[1..] {
        for (op, hole_first, keep, want) in [
            // Der Zapfen füllt das Loch ganz.
            (Union, true, false, vec![]),
            (Union, false, false, vec![]),
            (Union, true, true, vec![]),
            (Union, false, true, vec![(0.0, 30.0)]),
            // Vom Zapfen Ø 12 bleibt der Kern im Loch: keine Lochwand mehr.
            (Difference, false, false, vec![]),
            (Difference, false, true, vec![(0.0, 30.0)]),
        ] {
            let mut d = Document::new();
            let h = make(&mut d);
            let pin = cylinder(&mut d, 12.0, 0.0, 30.0);
            let (target, tool) = if hole_first { (h, pin) } else { (pin, h) };
            combine(&mut d, target, &[tool], op, keep);
            let name = format!("{name}: {op:?}, Loch zuerst {hole_first}, behalten {keep}");
            assert_lines(&d, &name, &want);
        }
        for (hole_first, keep, want) in [
            (true, false, vec![(5.0, 15.0)]),
            (false, false, vec![(5.0, 15.0)]),
            (false, true, vec![(0.0, 30.0), (5.0, 15.0)]),
        ] {
            let mut d = Document::new();
            let h = make(&mut d);
            let q = block(&mut d, 5.0, 15.0);
            let (target, tool) = if hole_first { (h, q) } else { (q, h) };
            combine(&mut d, target, &[tool], Intersection, keep);
            let name = format!("{name}: Schnitt, Loch zuerst {hole_first}, behalten {keep}");
            assert_lines(&d, &name, &want);
        }
    }
}

/// Das alte „Kombinieren“ (ein Werkzeug, aus älteren Dateien) verhält sich gleich.
#[test]
fn the_old_combine_leaves_no_line_on_a_plug() {
    for (name, make) in &PARTS[1..] {
        let mut d = Document::new();
        let h = make(&mut d);
        let target = cylinder(&mut d, 12.0, 0.0, 30.0);
        let op = BoolOp::Difference;
        add(
            &mut d,
            "Kombinieren",
            FeatureKind::Boolean {
                target,
                tool: h,
                op,
            },
        );
        assert_lines(&d, name, &[]);
    }
}

/// Eine Linie bleibt auch hinter mehreren Schritten mit behaltenen Werkzeugen, Kopien davon
/// eingeschlossen.
#[test]
fn kept_tools_and_copies_keep_their_own_lines() {
    let mut d = Document::new();
    let b = bolt(&mut d, None);
    let q = block(&mut d, 10.0, 20.0);
    let one = combine(&mut d, q, &[b], BoolOp::Union, true);
    let copy = at(d.add_body_copy("Kopie", &[one]).unwrap(), 0);
    let want = [
        (0.0, 10.0),
        (0.0, 10.0),
        (0.0, 30.0),
        (20.0, 30.0),
        (20.0, 30.0),
    ];
    assert_lines(&d, "Kopie", &want);
    // Die Kopie noch einmal als behaltenes Werkzeug.
    let far = add(
        &mut d,
        "Quader",
        FeatureKind::Box {
            size: v(20.0, 20.0, 5.0),
            origin: v(-10.0, -10.0, -5.0),
        },
    );
    combine(&mut d, far, &[copy], BoolOp::Union, true);
    let want = [
        (0.0, 10.0),
        (0.0, 10.0),
        (0.0, 10.0),
        (0.0, 30.0),
        (20.0, 30.0),
        (20.0, 30.0),
        (20.0, 30.0),
    ];
    assert_lines(&d, "Kopie behalten", &want);
}

/// Ein getrenntes Werkzeug bleibt ein eigener Körper mit seiner Linie. Geteilte Bolzen lassen sich
/// wieder verbinden: Die Wand ist dann wieder ganz.
#[test]
fn joined_pieces_and_untouched_tools() {
    let mut d = Document::new();
    let b = bolt(&mut d, part(ThreadEnd::High, 24.0));
    let cut = plane(&mut d, StandardPlane::XY, 12.0);
    let first = split(&mut d, &[b], vec![tool(cut)]);
    let second = at(first.feature, 1);
    combine(&mut d, first, &[second], BoolOp::Union, false);
    assert_lines(&d, "wieder ganz", &[(6.0, 30.0)]);

    let mut d = Document::new();
    let b = bolt(&mut d, None);
    let q = block(&mut d, 50.0, 60.0);
    combine(&mut d, q, &[b], BoolOp::Union, false);
    assert_lines(&d, "berührt nichts", &[(0.0, 30.0)]);
}

#[test]
fn a_thread_after_splitting_and_combining_can_be_edited() {
    let edit = |d: &mut Document, r: BodyRef| {
        let kind = thread(vec![pick(d, r, is_round)], false, None);
        let t = add(d, "Gewinde", kind).feature;
        let again = d.feature(t).unwrap().kind.clone();
        let FeatureKind::Thread(mut f) = again else {
            unreachable!()
        };
        f.part = part(ThreadEnd::High, 5.0);
        d.update(t, |k| *k = FeatureKind::Thread(f)).unwrap();
        assert_eq!(d.feature(t).unwrap().status, FeatureStatus::Ok);
        t
    };
    // Stück eines quer geteilten Bolzens.
    let mut d = Document::new();
    let r = cylinder(&mut d, 10.0, 0.0, 30.0);
    let cut = plane(&mut d, StandardPlane::XY, 12.0);
    let r = split(&mut d, &[r], vec![tool(cut)]);
    let t = edit(&mut d, r);
    let got = lines(&d);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, at(t, 0));
    assert!((got[0].2 - got[0].1 - 5.0).abs() < 1e-6, "{got:?}");
    assert!([12.0, 30.0].iter().any(|z| (got[0].2 - z).abs() < 1e-6));
    // Beide Stücke in einem Schritt.
    let mut d = Document::new();
    let r = cylinder(&mut d, 10.0, 0.0, 30.0);
    let cut = plane(&mut d, StandardPlane::XY, 12.0);
    let r = split(&mut d, &[r], vec![tool(cut)]);
    let picks = vec![pick(&d, r, is_round), pick(&d, at(r.feature, 1), is_round)];
    add(
        &mut d,
        "Gewinde",
        thread(picks, false, part(ThreadEnd::High, 5.0)),
    );
    assert_lines(&d, "beide Stücke", &[(7.0, 12.0), (25.0, 30.0)]);
    // Halber Bolzen.
    let mut d = Document::new();
    let r = cylinder(&mut d, 10.0, 0.0, 30.0);
    let cut = plane(&mut d, StandardPlane::YZ, 0.0);
    let r = split(&mut d, &[r], vec![tool(cut)]);
    edit(&mut d, r);
    assert_lines(&d, "Hälfte", &[(25.0, 30.0)]);
    // Bolzen durch einen Quader, der Schaft als Werkzeug behalten.
    for keep in [false, true] {
        let mut d = Document::new();
        let b = cylinder(&mut d, 10.0, 0.0, 30.0);
        let q = block(&mut d, 0.0, 10.0);
        let r = combine(&mut d, q, &[b], BoolOp::Union, keep);
        edit(&mut d, r);
        assert_lines(&d, "Kombiniert", &[(25.0, 30.0)]);
    }
}

/// Ein Teilen vor dem Gewinde ändert sich: Das Gewinde rechnet neu oder nennt den Grund.
#[test]
fn changing_an_earlier_split_updates_the_thread() {
    let mut d = Document::new();
    let r = cylinder(&mut d, 10.0, 0.0, 30.0);
    let cut = plane(&mut d, StandardPlane::XY, 12.0);
    let r = split(&mut d, &[r], vec![tool(cut)]);
    let picks = vec![pick(&d, r, is_round), pick(&d, at(r.feature, 1), is_round)];
    let t = add(&mut d, "Gewinde", thread(picks, false, None)).feature;
    assert_lines(&d, "zuerst", &[(0.0, 12.0), (12.0, 30.0)]);
    d.update(cut, |k| *k = plane_kind(StandardPlane::XY, 14.0))
        .unwrap();
    assert_eq!(d.feature(t).unwrap().status, FeatureStatus::Ok);
    assert_lines(&d, "verschoben", &[(0.0, 14.0), (14.0, 30.0)]);
    // Die Ebene geht am Bolzen vorbei: Teilen und Gewinde melden sich.
    d.update(cut, |k| *k = plane_kind(StandardPlane::XY, 50.0))
        .unwrap();
    let status = &d.feature(t).unwrap().status;
    assert!(
        matches!(status, FeatureStatus::Error(m) | FeatureStatus::Skipped(m) if !m.is_empty()),
        "{status:?}"
    );
    assert_eq!(lines(&d).len(), 0);
    d.update(cut, |k| *k = plane_kind(StandardPlane::XY, 12.0))
        .unwrap();
    assert_eq!(d.feature(t).unwrap().status, FeatureStatus::Ok);
    assert_lines(&d, "geheilt", &[(0.0, 12.0), (12.0, 30.0)]);
    // Ohne den Teilen-Schritt gibt es das zweite Stück nicht.
    d.set_suppressed(r.feature, true).unwrap();
    assert!(!matches!(d.feature(t).unwrap().status, FeatureStatus::Ok));
    d.set_suppressed(r.feature, false).unwrap();
    assert_lines(&d, "wieder an", &[(0.0, 12.0), (12.0, 30.0)]);
}

/// Zwei Hälften eines Bolzens mit verschieden weiten Gewinden, danach in einem Schritt geteilt:
/// Jedes abgetrennte Stück zeigt nur das Gewinde des Körpers, von dem es stammt.
#[test]
fn a_piece_keeps_only_the_thread_of_its_own_body() {
    let mut d = Document::new();
    let r = cylinder(&mut d, 10.0, 0.0, 30.0);
    let half = SplitTool::Plane(PlaneBase::Standard(StandardPlane::YZ));
    let long = split(&mut d, &[r], vec![half]);
    let top = block(&mut d, 20.0, 40.0);
    let second = at(long.feature, 1);
    let short = combine(&mut d, second, &[top], BoolOp::Difference, false);
    let picks = vec![pick(&d, long, is_round), pick(&d, short, is_round)];
    let kind = thread(picks, false, part(ThreadEnd::High, 10.0));
    let t = add(&mut d, "Gewinde", kind);
    assert_lines(&d, "Hälften", &[(10.0, 20.0), (20.0, 30.0)]);
    let cut = plane(&mut d, StandardPlane::XY, 15.0);
    split(&mut d, &[t, at(t.feature, 1)], vec![tool(cut)]);
    assert_eq!(d.visible_bodies().len(), 4);
    let want = [(10.0, 15.0), (15.0, 20.0), (20.0, 30.0)];
    assert_lines(&d, "Stücke", &want);
}

/// Teilen und wieder verbinden, immer wieder: Die Suche nach der Wand besucht je Körper am Ende
/// jeden Körper des Verlaufs höchstens einmal.
#[test]
fn splitting_and_joining_again_stays_linear() {
    let mut d = Document::new();
    let mut whole = bolt(&mut d, None);
    for k in 1..=15_u64 {
        let half = SplitTool::Plane(PlaneBase::Standard(StandardPlane::YZ));
        let first = split(&mut d, &[whole], vec![half]);
        let before = wall_visits();
        assert_eq!(cosmetic_threads(&d).len(), 2);
        let visits = wall_visits() - before;
        // Je Runde beide Hälften und der ganze Bolzen, davor der Schritt „Gewinde“.
        assert!(visits <= 2 * (3 * k + 1), "{k}: {visits}");
        let second = at(first.feature, 1);
        whole = combine(&mut d, first, &[second], BoolOp::Union, false);
    }
    assert_lines(&d, "am Ende ganz", &[(0.0, 30.0)]);
}
