//! Werkzeugkörper der Extrusion (TP 5a, Task 3): Start, Richtung, Abstand und Konus je Seite.
//! Profil: Rechteck 10 × 20 auf XY.

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::*;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::Sketch;

fn volume(s: &Solid) -> f64 {
    let o = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &o).unwrap()).volume
}

fn z_range(s: &Solid) -> (f64, f64) {
    let zs: Vec<f64> = s.vertices.iter().map(|(_, v)| v.point.z).collect();
    (
        zs.iter().cloned().fold(f64::MAX, f64::min),
        zs.iter().cloned().fold(f64::MIN, f64::max),
    )
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn assert_z(s: &Solid, lo: f64, hi: f64) {
    let (a, b) = z_range(s);
    assert!(
        close(a, lo) && close(b, hi),
        "z ∈ [{a}, {b}] statt [{lo}, {hi}]"
    );
}

fn assert_vol(s: &Solid, want: f64) {
    let got = volume(s);
    assert!(((got - want) / want).abs() < 1e-6, "{got} statt {want}");
}

/// Dokument mit Skizze; liefert Dokument und Skizzenfeature.
fn base() -> (Document, FeatureId, Vec<planora_sketch::ProfileRef>) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 20.0))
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
    (d, s, refs)
}

fn run(height: f64, taper: f64, options: ExtrudeOptions) -> (Document, FeatureId) {
    let (mut d, s, refs) = base();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height,
                taper,
                options: Some(Box::new(options)),
            },
        )
        .unwrap();
    (d, e)
}

fn one_body(d: &Document, e: FeatureId) -> &Solid {
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let b = d.visible_bodies();
    assert_eq!(b.len(), 1);
    b[0].solid
}

fn dir(direction: ExtrudeDirection2) -> ExtrudeOptions {
    ExtrudeOptions {
        direction,
        ..Default::default()
    }
}

fn two(distance: f64, taper: f64) -> ExtrudeDirection2 {
    ExtrudeDirection2::TwoSides(Side2 {
        extent: Extent::Distance,
        distance,
        taper,
    })
}

/// Volumen eines Rechtecks a × b, das auf der Höhe h um g = h·tan(Winkel) je Kante wächst
/// (Integral über die Höhe; kein ähnlicher Stumpf, darum nicht die Stumpfformel).
fn frustum(a: f64, b: f64, h: f64, deg: f64) -> f64 {
    let g = h.abs() * deg.to_radians().tan();
    h.abs() * (a * b + (a + b) * g + 4.0 * g * g / 3.0)
}

#[test]
fn one_side_10() {
    let (d, e) = run(10.0, 0.0, ExtrudeOptions::default());
    let s = one_body(&d, e);
    assert_vol(s, 2000.0);
    assert_z(s, 0.0, 10.0);
}

#[test]
fn negative_distance_goes_down() {
    let (d, e) = run(-10.0, 0.0, ExtrudeOptions::default());
    let s = one_body(&d, e);
    assert_vol(s, 2000.0);
    assert_z(s, -10.0, 0.0);
}

#[test]
fn symmetric_half_length() {
    let o = dir(ExtrudeDirection2::Symmetric { full_length: false });
    let (d, e) = run(10.0, 0.0, o);
    let s = one_body(&d, e);
    assert_vol(s, 4000.0);
    assert_z(s, -10.0, 10.0);
}

#[test]
fn symmetric_full_length() {
    let o = dir(ExtrudeDirection2::Symmetric { full_length: true });
    let (d, e) = run(10.0, 0.0, o);
    let s = one_body(&d, e);
    assert_vol(s, 2000.0);
    assert_z(s, -5.0, 5.0);
}

#[test]
fn two_sides_own_distance_and_taper() {
    let (d, e) = run(10.0, 5.0, dir(two(4.0, 0.0)));
    let s = one_body(&d, e);
    assert_z(s, -4.0, 10.0);
    assert_vol(s, frustum(10.0, 20.0, 10.0, 5.0) + 200.0 * 4.0);
}

#[test]
fn two_sides_untapered_is_one_prism() {
    let (d, e) = run(10.0, 0.0, dir(two(4.0, 0.0)));
    let s = one_body(&d, e);
    assert_z(s, -4.0, 10.0);
    assert_vol(s, 200.0 * 14.0);
    // Eine einzige Wand je Kante, keine „unten“-Wand.
    assert!(
        s.faces
            .iter()
            .all(|(_, f)| !f.tag.as_ref().is_some_and(|t| t.role.ends_with("unten")))
    );
}

#[test]
fn start_offset_moves_profile() {
    let o = ExtrudeOptions {
        start: ExtrudeStart::Offset(3.0),
        ..Default::default()
    };
    let (d, e) = run(10.0, 0.0, o);
    assert_z(one_body(&d, e), 3.0, 13.0);
}

fn plane_doc(offset_z: f64, tilted: bool) -> (Document, FeatureId) {
    let (mut d, s, refs) = base();
    let def = if tilted {
        PlaneDef::Angle {
            axis: planora_feature::planes::AxisRef::Standard(planora_feature::planes::StdAxis::X),
            angle: 30.0,
        }
    } else {
        PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: offset_z,
            to: None,
        }
    };
    let p = d
        .add_feature("Ebene 1", FeatureKind::Plane(PlaneFeature::new(def)))
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 10.0,
                taper: 0.0,
                options: Some(Box::new(ExtrudeOptions {
                    start: ExtrudeStart::Object(PlaneBase::Plane(p)),
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    (d, e)
}

#[test]
fn start_object_parallel_plane() {
    let (d, e) = plane_doc(7.0, false);
    assert_z(one_body(&d, e), 7.0, 17.0);
}

/// Handtest D6 (wie Fusion): eine schräge Startebene ist erlaubt; das Werkzeug hat das Volumen
/// des geraden Prismas. Nur eine Ebene längs der Normalen bleibt eine benannte Ablehnung.
#[test]
fn start_object_tilted_is_accepted_like_fusion() {
    let (d, e) = plane_doc(0.0, true);
    let straight = {
        let (d, e) = plane_doc(0.0, false);
        mass(one_body(&d, e))
    };
    let tilted = mass(one_body(&d, e));
    assert!((tilted - straight).abs() < 1e-3, "{tilted} {straight}");
}

fn mass(s: &Solid) -> f64 {
    let m = planora_mesh::tessellate(s, &planora_mesh::TessellationOptions::default()).unwrap();
    planora_mesh::mass_properties(&m).volume
}

fn roles(s: &Solid) -> Vec<String> {
    s.faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect()
}

#[test]
fn side2_walls_are_named_unten() {
    let (d, e) = run(10.0, 5.0, dir(two(4.0, 5.0)));
    let r = roles(one_body(&d, e));
    for n in 1..=4 {
        assert!(r.contains(&format!("Wand {n}")), "{r:?}");
        assert!(r.contains(&format!("Wand {n}, unten")), "{r:?}");
    }
    assert!(
        r.contains(&"Deckel".to_string()) && r.contains(&"Boden".to_string()),
        "{r:?}"
    );
}

#[test]
fn face_origin_is_the_feature() {
    let (d, e) = run(10.0, 5.0, dir(two(4.0, 5.0)));
    let s = one_body(&d, e);
    assert!(
        s.faces
            .iter()
            .all(|(_, f)| f.tag.as_ref().is_none_or(|t| t.origin == e.0))
    );
}

#[test]
fn symmetric_taper_reuses_mirror_union() {
    let o = dir(ExtrudeDirection2::Symmetric { full_length: false });
    let (d, e) = run(10.0, 5.0, o);
    let s = one_body(&d, e);
    assert_z(s, -10.0, 10.0);
    assert_vol(s, 2.0 * frustum(10.0, 20.0, 10.0, 5.0));
}

#[test]
fn all_without_bodies_is_named_rejection() {
    let o = ExtrudeOptions {
        extent: Extent::All { flip: false },
        ..Default::default()
    };
    let (d, e) = run(10.0, 0.0, o);
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => {
            assert!(
                m.contains(&planora_i18n::tr!("extrude-all-no-bodies")),
                "{m}"
            )
        }
        s => panic!("{s:?}"),
    }
    let _ = DVec3::ZERO;
}

#[test]
fn side2_without_taper_renames_deckel_to_boden() {
    // Seite 1 mit Konus, Seite 2 gerade: das Ergebnis ist eine Vereinigung; die Wände der
    // Seite 2 heißen „unten“, der Deckel der Seite 2 heißt „Boden“, es bleibt ein einziger Deckel.
    let (d, e) = run(10.0, 5.0, dir(two(4.0, 0.0)));
    let r = roles(one_body(&d, e));
    for n in 1..=4 {
        assert!(r.contains(&format!("Wand {n}, unten")), "{r:?}");
    }
    assert_eq!(r.iter().filter(|x| *x == "Deckel").count(), 1, "{r:?}");
    assert!(r.contains(&"Boden".to_string()), "{r:?}");
}

fn points_and_roles(s: &Solid) -> (Vec<[f64; 3]>, Vec<String>) {
    (
        s.vertices.iter().map(|(_, v)| v.point.to_array()).collect(),
        roles(s),
    )
}

/// `options: None` und Default-Optionen rechnen bitgleich wie der Kern direkt (vor TP 5a).
#[test]
fn none_and_default_options_equal_direct_kernel_call() {
    for taper in [0.0, 5.0] {
        let (d0, s, refs) = base();
        let mut d = d0;
        let mk = |options: Option<Box<ExtrudeOptions>>| FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Refs(refs.clone()),
            height: 10.0,
            taper,
            options,
        };
        let a = d.add_feature("A", mk(None)).unwrap();
        let b = d.add_feature("B", mk(Some(Box::default()))).unwrap();
        let sk = d.sketch_of(s).unwrap();
        let ex = sk.profiles();
        let idx = ex.resolve(&refs).unwrap();
        let p = ex.merged(&idx).remove(0);
        let k = planora_kernel::AnalyticKernel::default();
        let direct = if taper == 0.0 {
            planora_sketch::extrude_profile(&k, sk, &p, 10.0)
        } else {
            planora_sketch::extrude_profile_tapered(&k, sk, &p, 10.0, taper)
        }
        .unwrap();
        let want = points_and_roles(&direct);
        for id in [a, b] {
            assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
            let body = d
                .visible_bodies()
                .into_iter()
                .find(|v| v.body.feature == id)
                .unwrap();
            assert_eq!(points_and_roles(body.solid), want, "taper {taper}");
        }
    }
}

#[test]
fn side2_going_up_without_taper_has_boden_at_its_end() {
    // Seite 1 nach unten mit Konus, Seite 2 nach oben und gerade (`dir > 0` bei Seite 2): die
    // Endfläche der Seite 2 (z = 4) heißt „Boden“, einen „Deckel“ gibt es nicht mehr. Seite 2
    // läuft wie in Fusion immer gegen die Normale; nach oben zeigt sie mit negativem Abstand.
    let (d, e) = run(-10.0, 5.0, dir(two(-4.0, 0.0)));
    let s = one_body(&d, e);
    assert_z(s, -10.0, 4.0);
    let r = roles(s);
    assert_eq!(r.iter().filter(|x| *x == "Deckel").count(), 0, "{r:?}");
    assert_eq!(r.iter().filter(|x| *x == "Boden").count(), 2, "{r:?}");
    for n in 1..=4 {
        assert!(r.contains(&format!("Wand {n}, unten")), "{r:?}");
    }
}
