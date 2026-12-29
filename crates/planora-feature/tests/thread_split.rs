//! Kosmetische Gewinde (Schritt „Gewinde“ und Gewindebohrung) zusammen mit Teilen und Kombinieren
//! (TP 13 Etappe 3): Die Linie liegt nur dort, wo ihre Wand noch steht, je Körper einmal.

use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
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
        modeled: false,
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
            modeled: false,
        },
        diameter: 4.0,
        tip_angle: None,
        extent: HoleExtent::All,
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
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
                let Surface::Cylinder { frame, radius } = f.surface else {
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
                let from_axis = (p - frame.origin).cross(frame.z).length();
                near(radius, t.radius)
                    && near(from_axis, 0.0)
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
    for (name, make) in PARTS {
        let mut d = Document::new();
        let r = make(&mut d);
        let kind = SilhouetteKind::Faces;
        add(&mut d, "Silhouette", silhouette(r, StdAxis::X, kind));
        assert_lines(&d, name, &[(0.0, 30.0)]);
    }
    // Volumen: Der Umriss von Bolzen und Rohr liegt in der Ebene durch die Achse.
    let tube: Make = |d| {
        let r = cylinder(d, 20.0, 0.0, 30.0);
        let pin = cylinder(d, 9.0, -5.0, 35.0);
        let r = combine(d, r, &[pin], BoolOp::Difference, false);
        thread_inside(d, r)
    };
    for (name, make) in [PARTS[0], ("Rohr", tube)] {
        let mut d = Document::new();
        let r = make(&mut d);
        let kind = SilhouetteKind::Solid;
        add(&mut d, "Silhouette", silhouette(r, StdAxis::X, kind));
        assert_lines(&d, name, &[(0.0, 30.0), (0.0, 30.0)]);
    }
}

/// Innengewinde an der Wand Ø 9 von `r`.
#[track_caller]
fn thread_inside(d: &mut Document, r: BodyRef) -> BodyRef {
    let inner = |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if radius < 5.0);
    let kind = thread(vec![pick(d, r, inner)], true, None);
    add(d, "Gewinde", kind)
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

/// T-B3: Die Wand besteht aus zwei Schalen verschiedener Herkunft, das spätere Gewinde liegt nur auf
/// einer.
/// Seine Linie läuft trotzdem ganz herum; vom älteren bleibt nur, was darüber hinausreicht.
#[test]
fn a_new_thread_on_a_half_shell_replaces_the_line_all_around() {
    let mut d = Document::new();
    let core = cylinder(&mut d, 6.0, 0.0, 30.0);
    let shells = [-9.0, 9.0].map(|x| {
        let whole = cylinder(&mut d, 10.0, 0.0, 30.0);
        // 20 breit: Von jedem Zylinder bleibt, was jenseits von x = ±1 liegt.
        let away = FeatureKind::Box {
            size: v(20.0, 20.0, 30.0),
            origin: v(x - 10.0, -10.0, 0.0),
        };
        let away = add(&mut d, "Quader", away);
        combine(&mut d, whole, &[away], BoolOp::Difference, false)
    });
    let r = combine(&mut d, core, &shells, BoolOp::Union, false);
    let outer = |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if radius > 4.0);
    let both = pick(&d, r, outer);
    assert_eq!(both.faces.len(), 2);
    let r = add(&mut d, "Gewinde", thread(vec![both], false, None));
    assert_lines(&d, "beide Schalen", &[(0.0, 30.0)]);
    let s = d.body(r).unwrap();
    let half = s.faces.iter().find(|(_, f)| outer(f)).unwrap().0;
    let picks = vec![FacePick {
        body: r,
        faces: vec![FaceRef::from_face(s, half, &Tolerance::default()).unwrap()],
    }];
    add(
        &mut d,
        "Gewinde",
        thread(picks, false, part(ThreadEnd::Low, 12.0)),
    );
    assert_lines(&d, "halb neu", &[(0.0, 12.0), (12.0, 30.0)]);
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

fn cylinder_at(d: &mut Document, x: f64, diameter: f64, from: f64, to: f64) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: diameter / 2.0,
        height: to - from,
        origin: v(x, 0.0, from),
    };
    add(d, "Zylinder", kind)
}

fn round_at(x: f64) -> impl Fn(&Face) -> bool {
    move |f| matches!(f.surface, Surface::Cylinder { frame, .. } if (frame.origin.x - x).abs() < 1e-6)
}

/// Gewinde an der runden Wand um (x, 0).
#[track_caller]
fn thread_at(
    d: &mut Document,
    r: BodyRef,
    x: f64,
    internal: bool,
    part: Option<ThreadPart>,
) -> BodyRef {
    let kind = thread(vec![pick(d, r, round_at(x))], internal, part);
    add(d, "Gewinde", kind)
}

/// Linien im Körper `r`: Achse (x) und z-Bereich, nach x und z geordnet.
fn lines_in(d: &Document, r: BodyRef) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = cosmetic_threads(d)
        .iter()
        .filter(|t| t.body == r)
        .map(|t| {
            let [a, b] = [t.start, t.end].map(|x| t.placed.transform_point3(t.origin + t.dir * x));
            let round = |x: f64| (x * 1e6).round() / 1e6 + 0.0;
            [round(a.x), round(a.z.min(b.z)), round(a.z.max(b.z))]
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

/// Platte 0..30 mit Löchern Ø 9 bei x = -10, 0 und 10, jedes aus einem eigenen Schritt: das erste
/// mit Gewinde auf ganzer Länge, das letzte auf 8 mm unten, das mittlere ohne, aber mit dem
/// Durchmesser des Gewindes.
fn plate_with_two_threads(d: &mut Document) -> BodyRef {
    let mut r = block(d, 0.0, 30.0);
    let core = 2.0 * {
        let mut probe = Document::new();
        let hole = threaded_hole(&mut probe);
        let s = probe.body(hole).unwrap();
        let radius = s.faces.iter().find_map(|(_, f)| match f.surface {
            Surface::Cylinder { radius, .. } => Some(radius),
            _ => None,
        });
        radius.unwrap()
    };
    for (x, diameter) in [(-10.0, 9.0), (0.0, core), (10.0, 9.0)] {
        let pin = cylinder_at(d, x, diameter, -5.0, 35.0);
        r = combine(d, r, &[pin], BoolOp::Difference, false);
    }
    r = thread_at(d, r, -10.0, true, None);
    lower_thread(d, r, 10.0, true)
}

/// Gewinde auf den unteren 8 mm der runden Wand um (x, 0); welches Ende unten liegt, hängt an ihrer
/// Achse.
#[track_caller]
fn lower_thread(d: &mut Document, r: BodyRef, x: f64, internal: bool) -> BodyRef {
    for end in [ThreadEnd::Low, ThreadEnd::High] {
        let mut probe = d.clone();
        let t = thread_at(&mut probe, r, x, internal, part(end, 8.0));
        if lines_in(&probe, t).contains(&[x, 0.0, 8.0]) {
            return thread_at(d, r, x, internal, part(end, 8.0));
        }
    }
    panic!("kein Gewinde unten bei {x}");
}

/// Gleichnamige Wände aus verschiedenen Schritten eines behaltenen Werkzeugs: Jede zeigt nur ihr
/// eigenes Gewinde, eine Wand ohne Gewinde keines.
#[test]
fn walls_of_a_kept_tool_with_the_same_name_keep_their_own_lines() {
    let want = [[-10.0, 0.0, 30.0], [10.0, 0.0, 8.0]];
    for keep in [false, true] {
        let mut d = Document::new();
        let plate = plate_with_two_threads(&mut d);
        assert_eq!(lines_in(&d, plate), want);
        // Seitlich angesetzt, die Löcher bleiben ganz.
        let kind = FeatureKind::Box {
            size: v(10.0, 40.0, 30.0),
            origin: v(20.0, -20.0, 0.0),
        };
        let side = add(&mut d, "Quader", kind);
        let r = combine(&mut d, side, &[plate], BoolOp::Union, keep);
        assert_eq!(lines_in(&d, r), want, "behalten {keep}");
        if keep {
            assert_eq!(lines_in(&d, plate), want);
        }
        // Dasselbe noch einmal verschachtelt.
        let kind = FeatureKind::Box {
            size: v(10.0, 40.0, 30.0),
            origin: v(30.0, -20.0, 0.0),
        };
        let side = add(&mut d, "Quader", kind);
        let r = combine(&mut d, side, &[r], BoolOp::Union, keep);
        assert_eq!(lines_in(&d, r), want, "zweimal behalten {keep}");
    }
}

/// Zwei Bolzen auf einer Grundplatte, als ein Werkzeug und als zwei.
#[test]
fn bolts_of_kept_tools_keep_their_own_lines() {
    let want = [[-10.0, 0.0, 30.0], [10.0, 22.0, 30.0]];
    let bolts = |d: &mut Document| {
        [(-10.0, None), (10.0, part(ThreadEnd::High, 8.0))].map(|(x, part)| {
            let r = cylinder_at(d, x, 10.0, 0.0, 30.0);
            thread_at(d, r, x, false, part)
        })
    };
    // Beim ersten und beim zweiten Kombinieren behalten: Erst verbunden und dann behalten tragen
    // beide Wände dieselbe Marke.
    for (keep, again) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut d = Document::new();
        let tools = bolts(&mut d);
        let base = block(&mut d, -10.0, 0.0);
        let r = combine(&mut d, base, &tools, BoolOp::Union, keep);
        assert_eq!(lines_in(&d, r), want, "zwei Werkzeuge, behalten {keep}");
        if keep {
            for (tool, line) in tools.iter().zip(want) {
                assert_eq!(lines_in(&d, *tool), [line]);
            }
        }
        let below = block(&mut d, -20.0, -10.0);
        let r = combine(&mut d, below, &[r], BoolOp::Union, again);
        assert_eq!(lines_in(&d, r), want, "ein Werkzeug, {keep}, {again}");
    }
}

/// Besuche der Wandsuche: `n` Bolzen mit je einem Schritt „Gewinde“, nacheinander auf eine Platte
/// gesetzt und zuletzt als ein Werkzeug mit einer zweiten verbunden.
fn visits(n: u32, keep: bool) -> u64 {
    let mut d = Document::new();
    let slab = |d: &mut Document, z: f64| {
        let kind = FeatureKind::Box {
            size: v(20.0 * f64::from(n), 20.0, 10.0),
            origin: v(-10.0, -10.0, z),
        };
        add(d, "Platte", kind)
    };
    let mut r = slab(&mut d, -10.0);
    for i in 0..n {
        let x = 20.0 * f64::from(i);
        let bolt = cylinder_at(&mut d, x, 10.0, 0.0, 30.0);
        let bolt = thread_at(&mut d, bolt, x, false, None);
        r = combine(&mut d, r, &[bolt], BoolOp::Union, keep);
    }
    let below = slab(&mut d, -20.0);
    let last = combine(&mut d, below, &[r], BoolOp::Union, keep);
    let before = wall_visits();
    let lines = cosmetic_threads(&d);
    let visits = wall_visits() - before;
    assert_eq!(lines.iter().filter(|t| t.body == last).count(), n as usize);
    visits
}

/// Mit „Werkzeuge beibehalten“ wächst die Suche wie ohne: höchstens mit dem Quadrat der Gewinde.
#[test]
fn many_kept_threads_are_walked_like_merged_ones() {
    for n in [4, 8] {
        let (merged, kept) = (visits(n, false), visits(n, true));
        // Behaltene Werkzeuge sind eigene sichtbare Körper und zählen mit.
        assert!(kept <= 2 * merged, "{n}: {kept} statt {merged}");
        let twice = visits(2 * n, true);
        let n = u64::from(n);
        assert!(kept <= 4 * n * n, "{n}: {kept}");
        assert!(twice <= 5 * kept, "{n}: {kept}, doppelt {twice}");
    }
}

/// „Fläche teilen“ längs, danach ein Gewinde an nur einer Hälfte: Es gilt für die ganze Wand, die
/// alte Linie liegt nicht darunter.
#[test]
fn a_thread_on_one_half_of_a_divided_wall_covers_both() {
    for (length, want) in [
        (None, vec![(0.0, 30.0)]),
        (Some(10.0), vec![(0.0, 20.0), (20.0, 30.0)]),
    ] {
        let mut d = Document::new();
        let r = bolt(&mut d, None);
        let cut = plane(&mut d, StandardPlane::YZ, 0.0);
        let r = split_wall(&mut d, r, cut);
        let mut half = pick(&d, r, is_round);
        assert_eq!(half.faces.len(), 2);
        half.faces.truncate(1);
        let part = length.and_then(|l| part(ThreadEnd::High, l));
        add(&mut d, "Gewinde", thread(vec![half], false, part));
        assert_lines(&d, "Hälfte", &want);
    }
}

/// Innengewinde nach dem Teilen und Kombinieren, und ein Teilen davor, das sich ändert.
#[test]
fn an_inner_thread_after_splitting_follows_the_split() {
    let mut d = Document::new();
    let target = block(&mut d, 0.0, 30.0);
    let pin = cylinder(&mut d, 9.0, -5.0, 35.0);
    let r = combine(&mut d, target, &[pin], BoolOp::Difference, true);
    let cut = plane(&mut d, StandardPlane::XY, 12.0);
    let r = split(&mut d, &[r], vec![tool(cut)]);
    let picks = vec![pick(&d, r, is_round), pick(&d, at(r.feature, 1), is_round)];
    let t = add(&mut d, "Gewinde", thread(picks, true, None)).feature;
    assert_lines(&d, "zuerst", &[(0.0, 12.0), (12.0, 30.0)]);
    let set = |d: &mut Document, z: f64| {
        d.update(cut, |k| *k = plane_kind(StandardPlane::XY, z))
            .unwrap();
    };
    set(&mut d, 14.0);
    assert_lines(&d, "verschoben", &[(0.0, 14.0), (14.0, 30.0)]);
    set(&mut d, 50.0);
    let status = &d.feature(t).unwrap().status;
    assert!(
        matches!(status, FeatureStatus::Error(m) | FeatureStatus::Skipped(m) if !m.is_empty()),
        "{status:?}"
    );
    assert_eq!(lines(&d).len(), 0);
    set(&mut d, 12.0);
    assert_lines(&d, "geheilt", &[(0.0, 12.0), (12.0, 30.0)]);
    // Bearbeiten: je 5 mm, an welchem Ende auch immer.
    d.update(t, |k| {
        if let FeatureKind::Thread(f) = k {
            f.part = part(ThreadEnd::High, 5.0);
        }
    })
    .unwrap();
    assert_eq!(d.feature(t).unwrap().status, FeatureStatus::Ok);
    let got = lines(&d);
    assert_eq!(got.len(), 2);
    assert!(
        got.iter().all(|l| (l.2 - l.1 - 5.0).abs() < 1e-6),
        "{got:?}"
    );
}

/// Radien der runden Wände um (x, 0) in `r`.
fn radii(d: &Document, r: BodyRef, x: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for (_, f) in d
        .body(r)
        .unwrap()
        .faces
        .iter()
        .filter(|(_, f)| round_at(x)(f))
    {
        if let Surface::Cylinder { radius, .. } = f.surface {
            out.push(radius);
        }
    }
    out
}

/// Zwei gleichnamige runde Wände (Ø 9 innen oder Ø 10 außen) bei x = -10 und 10 am Ergebnis von
/// „Kombinieren“ mit behaltenem Werkzeug.
fn two_walls(d: &mut Document, internal: bool, keep: bool) -> BodyRef {
    let (mut tool, op, diameter, from, to) = if internal {
        (block(d, 0.0, 30.0), BoolOp::Difference, 9.0, -5.0, 35.0)
    } else {
        (block(d, -10.0, 0.0), BoolOp::Union, 10.0, 0.0, 30.0)
    };
    for x in [-10.0, 10.0] {
        let pin = cylinder_at(d, x, diameter, from, to);
        tool = combine(d, tool, &[pin], op, false);
    }
    let kind = FeatureKind::Box {
        size: v(10.0, 40.0, 5.0),
        origin: v(20.0, -20.0, if internal { 0.0 } else { -10.0 }),
    };
    let side = add(d, "Quader", kind);
    let r = combine(d, side, &[tool], BoolOp::Union, keep);
    let tags: Vec<_> = [-10.0, 10.0]
        .map(|x| {
            let s = d.body(r).unwrap();
            let (_, f) = s.faces.iter().find(|(_, f)| round_at(x)(f)).unwrap();
            f.tag.clone().unwrap()
        })
        .into();
    assert_eq!(tags[0] == tags[1], keep, "gleichnamig");
    r
}

/// „Gewinde“ nach dem Kombinieren an gleichnamigen Wänden: Maß und Linie gelten nur an der gewählten
/// Wand, in jeder Reihenfolge und auch nach weiteren Schritten.
#[test]
fn threads_on_walls_with_the_same_name_stay_on_their_own() {
    let want = [[-10.0, 0.0, 30.0], [10.0, 0.0, 8.0]];
    for (internal, keep) in [(true, false), (true, true), (false, false), (false, true)] {
        let name = format!("innen {internal}, behalten {keep}");
        let old = if internal { 4.5 } else { 5.0 };
        for full_first in [true, false] {
            let mut d = Document::new();
            let mut r = two_walls(&mut d, internal, keep);
            for full in [full_first, !full_first] {
                let x = if full { -10.0 } else { 10.0 };
                let other = radii(&d, r, -x);
                let wanted = d.body(r).is_some() && (radii(&d, r, x)[0] - old).abs() < 1e-9;
                assert!(wanted, "{name}: Wand {x} schon geändert");
                r = if full {
                    thread_at(&mut d, r, x, internal, None)
                } else {
                    lower_thread(&mut d, r, x, internal)
                };
                assert_eq!(radii(&d, r, -x), other, "{name}: andere Wand geändert");
                if full == full_first {
                    let one = want[usize::from(!full)];
                    assert_eq!(lines_in(&d, r), [one], "{name}: erstes Gewinde");
                }
            }
            assert_eq!(lines_in(&d, r), want, "{name}, voll zuerst {full_first}");
            // Quer geteilt und wieder verbunden, dazwischen je Stück.
            let cut = plane(&mut d, StandardPlane::XY, 4.0);
            let first = split(&mut d, &[r], vec![tool(cut)]);
            let mut got = Vec::new();
            for b in d
                .visible_bodies()
                .iter()
                .filter(|b| b.body.feature == first.feature)
            {
                got.extend(lines_in(&d, b.body));
            }
            got.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let parts = [
                [-10.0, 0.0, 4.0],
                [-10.0, 4.0, 30.0],
                [10.0, 0.0, 4.0],
                [10.0, 4.0, 8.0],
            ];
            assert_eq!(got, parts, "{name}: geteilt");
        }
    }
}

/// Beide gleichnamigen Wände in einem Schritt, danach verschoben und eine davon neu belegt: Die
/// Linie der anderen bleibt.
#[test]
fn a_later_thread_leaves_the_other_wall_with_the_same_name_alone() {
    for internal in [true, false] {
        let mut d = Document::new();
        let r = two_walls(&mut d, internal, true);
        let picks = vec![pick(&d, r, |f| round_at(-10.0)(f) || round_at(10.0)(f))];
        let both = add(&mut d, "Gewinde", thread(picks, internal, None));
        let whole = [[-10.0, 0.0, 30.0], [10.0, 0.0, 30.0]];
        assert_eq!(lines_in(&d, both), whole);
        let r = lower_thread(&mut d, both, 10.0, internal);
        let want = [[-10.0, 0.0, 30.0], [10.0, 0.0, 8.0], [10.0, 8.0, 30.0]];
        assert_eq!(lines_in(&d, r), want);
        let of_new = |t: &&CosmeticThread| t.feature == r.feature;
        assert_eq!(cosmetic_threads(&d).iter().filter(of_new).count(), 1);
        let motion = Motion::Translate {
            space: Space::Component,
            delta: v(20.0, 0.0, 0.0),
        };
        let bodies = vec![r];
        let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
        let r = add(&mut d, "Verschieben", kind);
        let want = want.map(|[x, a, b]| [x + 20.0, a, b]);
        assert_eq!(lines_in(&d, r), want, "verschoben");
    }
}

/// Zwei gleichnamige Bohrungen auf derselben Achse, mit Abstand übereinander: Das Gewinde der unteren
/// gilt nicht für die obere.
#[test]
fn a_thread_stays_on_its_wall_when_another_one_shares_name_and_axis() {
    for keep in [false, true] {
        let mut d = Document::new();
        let web = |d: &mut Document, x: f64| {
            let kind = FeatureKind::Box {
                size: v(10.0, 40.0, 30.0),
                origin: v(x, -20.0, 0.0),
            };
            add(d, "Steg", kind)
        };
        let mut tools = Vec::new();
        for z in [0.0, 20.0] {
            let plate = block(&mut d, z, z + 10.0);
            let pin = cylinder_at(&mut d, 0.0, 9.0, z - 1.0, z + 11.0);
            tools.push(combine(&mut d, plate, &[pin], BoolOp::Difference, false));
        }
        let first = web(&mut d, 20.0);
        let both = combine(&mut d, first, &tools, BoolOp::Union, false);
        let second = web(&mut d, 30.0);
        let r = combine(&mut d, second, &[both], BoolOp::Union, keep);
        let mut low = pick(&d, r, round_at(0.0));
        assert_eq!(
            low.faces[0].tag() == low.faces[1].tag(),
            keep,
            "gleichnamig"
        );
        low.faces.retain(|f| f.hint.z < 15.0);
        assert_eq!(low.faces.len(), 1);
        let r = add(&mut d, "Gewinde", thread(vec![low], true, None));
        assert_eq!(lines_in(&d, r), [[0.0, 0.0, 10.0]], "behalten {keep}");
    }
}

/// „Flächen verschieben“ (TP 13) nach dem Gewinde: Wandert nur der Deckel, bleibt die Linie, soweit
/// ihre Wand noch steht. Rückt die Gewindewand zur Seite, geht die Linie des Schritts „Gewinde“
/// mit; die einer Bohrung entfällt, denn ihre Lage kommt aus dem Bohrpunkt. Gekippt entfallen beide.
#[test]
fn moved_faces_never_leave_a_line_without_its_wall() {
    let moved = |make: Make, wanted: fn(&Face) -> bool, motion: Motion| {
        let mut d = Document::new();
        let r = make(&mut d);
        let picks = vec![pick(&d, r, wanted)];
        let kind = FeatureKind::MoveFaces(MoveFacesSpec { picks, motion });
        add(&mut d, "Verschieben", kind);
        d
    };
    let top = |f: &Face| {
        let role = f.tag.as_ref().map(|t| t.role.as_str());
        role == Some("Deckel") && matches!(f.surface, Surface::Plane { .. })
    };
    let by = |x: f64, z: f64| Motion::Translate {
        space: Space::Component,
        delta: v(x, 0.0, z),
    };
    let tilt = || Motion::Rotate {
        axis: LineRef::Axis(AxisRef::Standard(StdAxis::X)),
        angle_deg: 2.0,
    };
    for (name, make) in PARTS {
        let d = moved(make, top, by(0.0, 5.0));
        assert_lines(&d, &format!("{name}, Deckel höher"), &[(0.0, 30.0)]);
        let d = moved(make, top, by(0.0, -5.0));
        assert_lines(&d, &format!("{name}, Deckel tiefer"), &[(0.0, 25.0)]);
        let d = moved(make, is_round, by(3.0, 0.0));
        let full = [(0.0, 30.0)];
        let want: &[(f64, f64)] = if name == "Gewindebohrung" { &[] } else { &full };
        assert_lines(&d, &format!("{name}, Wand zur Seite"), want);
        for t in &cosmetic_threads(&d) {
            assert!((t.placed.transform_point3(t.origin).x - 3.0).abs() < 1e-9);
        }
        let d = moved(make, is_round, tilt());
        assert_lines(&d, &format!("{name}, Wand gekippt"), &[]);
    }
}

/// Eine verschobene Wand bekommt ein neues Gewinde; die Linie liegt am neuen Platz.
#[test]
fn a_moved_wall_takes_a_new_thread() {
    let mut d = Document::new();
    let target = block(&mut d, 0.0, 30.0);
    let tool = cylinder(&mut d, 9.0, -5.0, 35.0);
    let r = combine(&mut d, target, &[tool], BoolOp::Difference, false);
    let picks = vec![pick(&d, r, is_round)];
    let motion = Motion::Translate {
        space: Space::Component,
        delta: v(3.0, 0.0, 0.0),
    };
    let kind = FeatureKind::MoveFaces(MoveFacesSpec { picks, motion });
    let r = add(&mut d, "Verschieben", kind);
    let kind = thread(vec![pick(&d, r, is_round)], true, None);
    add(&mut d, "Gewinde", kind);
    assert_lines(&d, "neu", &[(0.0, 30.0)]);
    let t = &cosmetic_threads(&d)[0];
    assert!((t.placed.transform_point3(t.origin).x - 3.0).abs() < 1e-9);
}
