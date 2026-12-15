//! Extrudieren mit Verjüngungswinkel (Plug-in-Schnittstelle 1.1, Task 6): Volumen eines
//! Pyramidenstumpfs, Winkel 0 wie bisher, zu großer Winkel als Fehler am Feature.

use planora_feature::*;
use planora_kernel::Solid;
use planora_math::{DVec2, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::Sketch;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

/// Dokument mit Quadrat `side` × `side` in der XY-Skizze und einer Extrusion der Höhe `h` mit
/// dem Winkel `taper`.
fn doc_with(side: f64, h: f64, taper: f64) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(side, side))
        .unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: h,
                taper,
                options: None,
            },
        )
        .unwrap();
    (d, e)
}

#[test]
fn a_positive_taper_gives_the_volume_of_a_frustum() {
    let (side, h, deg) = (10.0_f64, 20.0_f64, 10.0_f64);
    let (d, e) = doc_with(side, h, deg);
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let bodies = d.visible_bodies();
    assert_eq!(bodies.len(), 1);
    let top = side + 2.0 * h * deg.to_radians().tan();
    let (a0, a1) = (side * side, top * top);
    let want = h / 3.0 * (a0 + a1 + (a0 * a1).sqrt());
    let got = volume(bodies[0].solid);
    assert!(((got - want) / want).abs() < 1e-6, "{got} statt {want}");
    d.check_invariants().unwrap();
}

#[test]
fn a_negative_taper_shrinks_the_section() {
    let (side, h, deg) = (10.0_f64, 5.0_f64, -10.0_f64);
    let (d, _) = doc_with(side, h, deg);
    let top = side + 2.0 * h * deg.to_radians().tan();
    let (a0, a1) = (side * side, top * top);
    let want = h / 3.0 * (a0 + a1 + (a0 * a1).sqrt());
    let got = volume(d.visible_bodies()[0].solid);
    assert!(((got - want) / want).abs() < 1e-6, "{got} statt {want}");
}

#[test]
fn taper_zero_is_the_plain_prism() {
    let (d, _) = doc_with(10.0, 20.0, 0.0);
    let got = volume(d.visible_bodies()[0].solid);
    assert!((got - 2000.0).abs() < 1e-9, "{got}");
}

#[test]
fn editing_the_angle_recomputes() {
    let (mut d, e) = doc_with(10.0, 20.0, 0.0);
    d.update(e, |k| {
        if let FeatureKind::Extrude { taper, .. } = k {
            *taper = 5.0;
        }
    })
    .unwrap();
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    assert!(volume(d.visible_bodies()[0].solid) > 2000.0);
}

#[test]
fn a_too_large_angle_is_an_error_at_the_feature() {
    // Das Quadrat ist 10 breit; bei −45° und Höhe 20 wandert jede Kante um 20 nach innen.
    let (d, e) = doc_with(10.0, 20.0, -45.0);
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(!m.is_empty()),
        s => panic!("{s:?}"),
    }
    assert!(d.visible_bodies().is_empty());
    // Ein Winkel jenseits der Grenze des Kerns (≥ 89°) ist ebenfalls nur ein Fehler.
    let (d, e) = doc_with(10.0, 20.0, 90.0);
    assert!(matches!(
        d.feature(e).unwrap().status,
        FeatureStatus::Error(_)
    ));
}
