//! Verjüngung an Körpern mit Fasen: die Fase nach der Verjüngung (über gekippte Eckrundungen
//! hinweg) und eine nur gezeichnete Schräge, die keine Fase ist.

use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::{Curve, Edge, Solid};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn of(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn body(d: &Document, f: FeatureId) -> &Solid {
    assert_eq!(d.feature(f).unwrap().status, FeatureStatus::Ok);
    d.body(of(f)).unwrap()
}

/// Vieleck, symmetrisch um XY 20 hoch extrudiert.
fn prism(d: &mut Document, points: &[(f64, f64)]) -> FeatureId {
    let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let ids: Vec<_> = points
        .iter()
        .map(|p| sketch.add_point(p.0, p.1).unwrap())
        .collect();
    for i in 0..ids.len() {
        sketch.add_line(ids[i], ids[(i + 1) % ids.len()]).unwrap();
    }
    let refs = sketch.profiles().refs;
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze 1", kind).unwrap();
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 20.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            direction: ExtrudeDirection2::Symmetric { full_length: true },
            ..Default::default()
        })),
    };
    d.add_feature("Extrusion 1", kind).unwrap()
}

fn at(e: &Edge, f: f64) -> DVec3 {
    e.curve.point(e.t0 + f * (e.t1 - e.t0))
}

fn upright(e: &Edge) -> bool {
    (at(e, 0.0).z - at(e, 1.0).z).abs() > 1.0
}

fn blend(d: &mut Document, f: FeatureId, art: BlendArt, pick: impl Fn(&Edge) -> bool) -> FeatureId {
    let s = body(d, f);
    let edges = s
        .edges
        .iter()
        .filter(|(_, e)| pick(e))
        .map(|(id, _)| EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap())
        .collect();
    let kind = FeatureKind::Verrunden {
        body: of(f),
        edges,
        art,
        tangentenkette: true,
    };
    d.add_feature("Kante 1", kind).unwrap()
}

/// Neigt die Flächen mit diesen waagrechten Außennormalen, geteilt an XY.
fn taper(d: &mut Document, f: FeatureId, sides: &[DVec3], a: f64, b: f64) -> FeatureId {
    let s = body(d, f);
    let faces = sides
        .iter()
        .map(|n| {
            let out = |f: &planora_kernel::Face| {
                f.surface.frame().z * if f.same_sense { 1.0 } else { -1.0 }
            };
            let flat = |f: &planora_kernel::Face| {
                matches!(f.surface, planora_kernel::Surface::Plane { .. })
            };
            let hit = |f: &planora_kernel::Face| flat(f) && out(f).dot(*n) > 0.999;
            let (id, _) = s.faces.iter().find(|(_, f)| hit(f)).unwrap();
            FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
        })
        .collect();
    let kind = FeatureKind::Taper(TaperSpec {
        picks: vec![FacePick { body: of(f), faces }],
        tangent_chain: false,
        pull: PlaneBase::Standard(StandardPlane::XY),
        flip: false,
        kind: TaperType::Plane {
            absolute: false,
            sides: TaperExtent::Two,
        },
        angle: a,
        angle2: b,
    });
    d.add_feature("Verjüngung 1", kind).unwrap()
}

const SIDES: [DVec3; 4] = [DVec3::X, DVec3::Y, DVec3::NEG_X, DVec3::NEG_Y];
const RECT: [(f64, f64); 4] = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];

/// Kürzester Abstand von `p` zu den Kanten.
fn distance(edges: &[Edge], p: DVec3) -> f64 {
    let to = |e: &Edge| {
        let gap = |f: f64| at(e, f).distance(p);
        // Grob suchen, dann um die beste Stelle einschachteln.
        let mut best = (0..=100)
            .map(|k| k as f64 / 100.0)
            .min_by(|x, y| gap(*x).total_cmp(&gap(*y)))
            .unwrap();
        let mut w = 0.01;
        while w > 1e-9 {
            for f in [best - w, best + w] {
                let f = f.clamp(0.0, 1.0);
                if gap(f) < gap(best) {
                    best = f;
                }
            }
            w *= 0.7;
        }
        gap(best)
    };
    edges.iter().map(to).fold(f64::MAX, f64::min)
}

/// Jeder Randpunkt der neuen Fasen liegt um `size` von der alten Kante entfernt; nur wo zwei
/// Fasen aneinanderstoßen, liegt er näher.
fn check_rim(before: &Solid, after: &Solid, height: f64, size: f64) {
    let rim: Vec<Edge> = before
        .edges
        .iter()
        .map(|(_, e)| e.clone())
        .filter(|e| {
            [0.0, 0.5, 1.0]
                .iter()
                .all(|f| (at(e, *f).z - height).abs() < 1e-6)
        })
        .collect();
    assert_eq!(rim.len(), 8);
    let fresh = |f: planora_kernel::Id<planora_kernel::Face>| {
        let tag = after.faces[f].tag.as_ref().unwrap();
        tag.role.starts_with("Fase") && {
            let p = planora_kernel::boolean::face_probe_point(after, f, &Tolerance::default());
            (p.unwrap().z - height).abs() < size
        }
    };
    let mut seen = 0;
    let mut worst: f64 = 0.0;
    for (id, e) in after.edges.iter() {
        let uses = planora_kernel::blend::topo::edge_uses(after, id);
        if uses.iter().filter(|u| fresh(u.face)).count() != 1 {
            continue;
        }
        seen += 1;
        for k in 0..=40 {
            let p = at(e, k as f64 / 40.0);
            worst = worst.max((distance(&rim, p) - size).abs());
        }
    }
    assert!(seen >= 16, "{seen}");
    assert!(worst < 2e-5, "{worst}");
}

/// Extrusion, runde Ecken, geteilte Verjüngung, Fase oben und unten. Bis zum 28.12.2026 waren die
/// Ecken nach der Verjüngung Kegel und die Fasen dort auch; mit gekippten Zylindern muss die Fase
/// über einen Übergang, dessen Grenze schräg zur Kante steht.
#[test]
fn chamfers_run_over_leaning_corner_rounds() {
    for (a, b) in [
        (5.0, 3.0),
        (5.0, 5.0),
        (-4.0, 6.0),
        (12.0, -10.0),
        (0.3, 0.2),
    ] {
        for size in [1.0, 2.5] {
            let mut d = Document::new();
            let e = prism(&mut d, &RECT);
            let r = blend(&mut d, e, BlendArt::Rundung { radius: 5.0 }, upright);
            let t = taper(&mut d, r, &SIDES, a, b);
            let before = body(&d, t).clone();
            // Eine Kante genügt, die Tangentenkette nimmt die übrigen mit.
            let rim = |z: f64| {
                move |e: &Edge| {
                    let line = matches!(e.curve, Curve::Line { .. });
                    line && (at(e, 0.5) - DVec3::Z * z).z.abs() < 1e-6 && at(e, 0.5).x > 35.0
                }
            };
            let art = || BlendArt::FaseGleich { abstand: size };
            let top = blend(&mut d, t, art(), rim(10.0));
            let status = d.feature(top).unwrap().status.clone();
            assert_eq!(status, FeatureStatus::Ok, "{a}°/{b}°, Fase {size} oben");
            let both = blend(&mut d, top, art(), rim(-10.0));
            let status = d.feature(both).unwrap().status.clone();
            assert_eq!(status, FeatureStatus::Ok, "{a}°/{b}°, Fase {size} unten");
            let after = body(&d, both);
            assert_eq!(after.faces.len(), before.faces.len() + 16);
            check_rim(&before, after, 10.0, size);
            check_rim(&before, after, -10.0, size);
        }
    }
}

/// Eine schräge Linie im Profil sieht aus wie eine Fase, ist aber keine: Beim Verjüngen der
/// Nachbarn bleibt sie liegen und wird nur verlängert. Ein Fasenschritt an derselben Stelle wird
/// an der neuen Kante neu gesetzt.
#[test]
fn a_drawn_bevel_is_not_a_chamfer() {
    let drawn = [
        (0.0, 0.0),
        (37.0, 0.0),
        (40.0, 3.0),
        (40.0, 30.0),
        (0.0, 30.0),
    ];
    // Weg der geneigten Flächen über die Höhe, einmal und im Quadrat aufsummiert (oben 5°,
    // unten 3°, je 10 hoch).
    let (a, b) = (5.0_f64.to_radians(), 3.0_f64.to_radians());
    let one = 50.0 * (a.tan() + b.tan());
    let two = 1000.0 / 3.0 * (a.tan().powi(2) + b.tan().powi(2));
    // Die Schräge liegt fest: rechts fällt je Höhe 27δ + δ²/2 weg, vorne 37δ + δ²/2.
    let right = 23910.0 - 27.0 * one - two / 2.0;
    let front = 37.0 * one + two / 2.0;
    // Die Fase wird an der schrägen Kante wieder 3 breit geschnitten.
    // Vorne ist sie waagrecht gemessen oben und unten verschieden breit; die beiden Ebenen treffen
    // sich darum neben der Fuge, dazwischen liegt ein kleiner Vierflächner.
    let step = 3.0 / a.cos() - 3.0 / b.cos();
    let sliver = step * step / (a.tan() + b.tan()) / 2.0;
    let cut = 24000.0 - 30.0 * one - 4.5 * (10.0 / a.cos() + 10.0 / b.cos()) - sliver;
    for (sides, bevel, chamfer) in [
        (&SIDES[..1], right, Some(cut)),
        (&[DVec3::X, DVec3::NEG_Y][..], right - front, None),
    ] {
        let mut d = Document::new();
        let e = prism(&mut d, &drawn);
        let t = taper(&mut d, e, sides, 5.0, 3.0);
        let got = volume(body(&d, t));
        assert!((got - bevel).abs() < 1e-5, "gezeichnet {got} statt {bevel}");
        let mut d = Document::new();
        let e = prism(&mut d, &RECT);
        let art = BlendArt::FaseGleich { abstand: 3.0 };
        let c = blend(&mut d, e, art, |e| {
            upright(e) && at(e, 0.5).x > 39.0 && at(e, 0.5).y < 1.0
        });
        assert!((volume(body(&d, c)) - 23910.0).abs() < 1e-6);
        let t = taper(&mut d, c, sides, 5.0, 3.0);
        let got = volume(body(&d, t));
        match chamfer {
            Some(want) => assert!((got - want).abs() < 1e-5, "Fase {got} statt {want}"),
            None => assert!((got - bevel).abs() > 10.0, "Fase {got}"),
        }
    }
}
