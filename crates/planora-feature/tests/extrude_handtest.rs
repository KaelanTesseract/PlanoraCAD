//! Nacharbeit nach dem Handtest von TP 5a (Extrudieren wie Fusion): stille falsche Körper
//! (Profilwechsel, zwei Seiten mit negativem Abstand), ganz weggeschnittene Körper, Dünn mit
//! negativem Konus, Ziel hinter dem Start und Symmetrisch nur mit Abstand.
//!
//! Die Zahlen der zwei Seiten sind in Fusion gemessen (Rechteck 40 × 20, Volumen in mm³).

use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::ProfileRef;
use planora_sketch::model::Sketch;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn range(s: &Solid, axis: fn(DVec3) -> f64) -> (f64, f64) {
    let vs: Vec<f64> = s.vertices.iter().map(|(_, v)| axis(v.point)).collect();
    (
        vs.iter().cloned().fold(f64::MAX, f64::min),
        vs.iter().cloned().fold(f64::MIN, f64::max),
    )
}

fn close(a: f64, b: f64, abs: f64) -> bool {
    (a - b).abs() <= abs
}

fn assert_z(s: &Solid, lo: f64, hi: f64) {
    let (a, b) = range(s, |p| p.z);
    assert!(
        close(a, lo, 1e-6) && close(b, hi, 1e-6),
        "z ∈ [{a}, {b}] statt [{lo}, {hi}]"
    );
}

fn assert_volume(s: &Solid, want: f64, abs: f64) {
    let got = volume(s);
    assert!(close(got, want, abs), "Volumen {got} statt {want}");
}

fn bodies_of(d: &Document, e: FeatureId) -> Vec<&Solid> {
    d.visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == e)
        .map(|v| v.solid)
        .collect()
}

fn one_body(d: &Document, e: FeatureId) -> &Solid {
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let b = bodies_of(d, e);
    assert_eq!(b.len(), 1);
    b[0]
}

fn assert_error(d: &Document, e: FeatureId, key_text: &str) {
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains(key_text), "{m}"),
        s => panic!("{s:?}"),
    }
}

fn add_sketch(d: &mut Document, sk: Sketch) -> FeatureId {
    d.add_feature(
        "Skizze 1",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

fn extrude(
    d: &mut Document,
    name: &str,
    sketch: FeatureId,
    profiles: ProfileSel,
    height: f64,
    taper: f64,
    options: Option<ExtrudeOptions>,
) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Extrude {
            sketch,
            profiles,
            height,
            taper,
            options: options.map(Box::new),
        },
    )
    .unwrap()
}

// ---------------------------------------------------------------------------------------------
// S1: Profilwechsel bei „Neuer Körper“ → spätere Flächenbezüge nie still auf anderer Fläche
// ---------------------------------------------------------------------------------------------

/// Kleinstes x eines Profils (aus Punkten auf dem Umriss).
fn min_x(sk: &Sketch, r: &ProfileRef) -> f64 {
    let p = sk.profiles();
    let i = p.find(r).unwrap();
    p.profiles[i]
        .outer
        .sample(16)
        .iter()
        .map(|q| q.x)
        .fold(f64::MAX, f64::min)
}

/// Skizze mit drei verschachtelten Quadraten (0..30, 5..25, 10..20): Ring außen, Zwischenring,
/// Innenteil. Liefert Dokument, Skizze und die Verweise (Ring, Zwischenring, Innenteil).
fn nested() -> (Document, FeatureId, [ProfileRef; 3]) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for (a, b) in [(0.0, 30.0), (5.0, 25.0), (10.0, 20.0)] {
        sk.add_rectangle(DVec2::splat(a), DVec2::splat(b)).unwrap();
    }
    let mut refs = sk.profiles().refs;
    assert_eq!(refs.len(), 3);
    refs.sort_by(|a, b| min_x(&sk, a).total_cmp(&min_x(&sk, b)));
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let [a, b, c]: [ProfileRef; 3] = refs.try_into().unwrap();
    (d, s, [a, b, c])
}

fn top_of(e: FeatureId, at: DVec3) -> FaceRef {
    FaceRef {
        origin: e.0,
        role: "Deckel".into(),
        hint: at,
    }
}

/// Handtest F3: Ring und Innenteil je als Neuer Körper, dann beide Oberseiten als Flächen
/// extrudiert. Die Ring-Extrusion wechselt auf das Innenteil-Profil. Die Flächen-Extrusion darf
/// danach nie still eine Kopie des Innenteils werden: Ihr Bezug auf die Ringoberseite ist
/// verloren (Fehler am Feature).
#[test]
fn profile_change_never_moves_face_ref_to_other_profile() {
    let (mut d, s, [ring, _mid, inner]) = nested();
    let r = extrude(
        &mut d,
        "Ring",
        s,
        ProfileSel::Refs(vec![ring.clone()]),
        10.0,
        0.0,
        None,
    );
    let i = extrude(
        &mut d,
        "Innen",
        s,
        ProfileSel::Refs(vec![inner.clone()]),
        10.0,
        0.0,
        None,
    );
    let faces = vec![
        top_of(r, DVec3::new(2.5, 15.0, 10.0)),
        top_of(i, DVec3::new(15.0, 15.0, 10.0)),
    ];
    let f = extrude(
        &mut d,
        "Flächen",
        r,
        ProfileSel::Faces(faces),
        5.0,
        0.0,
        None,
    );
    let before: f64 = bodies_of(&d, f).iter().map(|s| volume(s)).sum();
    assert!(close(before, (500.0 + 100.0) * 5.0, 1e-3), "{before}");

    d.update(r, |k| {
        if let FeatureKind::Extrude { profiles, .. } = k {
            *profiles = ProfileSel::Refs(vec![inner.clone()]);
        }
    })
    .unwrap();
    assert_eq!(d.feature(r).unwrap().status, FeatureStatus::Ok);
    // Nie still zwei gleiche Körper: Der Bezug auf die Ringoberseite ist verloren.
    let dropped = tr!(
        "feature-err-face-profile-dropped",
        role = "Deckel",
        origin = r.0.to_string()
    );
    match &d.feature(f).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains(&dropped), "{m}"),
        s => panic!(
            "{s:?}, Volumen {:?}",
            bodies_of(&d, f)
                .iter()
                .map(|s| volume(s))
                .collect::<Vec<_>>()
        ),
    }
}

/// Ein Profil, das bleibt, behält seine Bezüge: Kommt ein getrenntes Profil hinzu, folgt die
/// Flächen-Extrusion der Ringoberseite weiter.
#[test]
fn profile_added_keeps_face_ref_of_kept_profile() {
    let (mut d, s, [ring, _mid, inner]) = nested();
    let r = extrude(
        &mut d,
        "Ring",
        s,
        ProfileSel::Refs(vec![ring.clone()]),
        10.0,
        0.0,
        None,
    );
    let f = extrude(
        &mut d,
        "Fläche",
        r,
        ProfileSel::Faces(vec![top_of(r, DVec3::new(2.5, 15.0, 10.0))]),
        5.0,
        0.0,
        None,
    );
    d.update(r, |k| {
        if let FeatureKind::Extrude { profiles, .. } = k {
            *profiles = ProfileSel::Refs(vec![ring.clone(), inner.clone()]);
        }
    })
    .unwrap();
    let b = one_body(&d, f);
    assert_volume(b, (900.0 - 400.0) * 5.0, 1e-3);
    assert_z(b, 10.0, 15.0);
}

// ---------------------------------------------------------------------------------------------
// S2: Zwei Seiten mit negativem Abstand (Fusion: symmetrische Differenz der beiden Arme)
// ---------------------------------------------------------------------------------------------

/// Rechteck 40 × 20 auf XY, zwei Seiten mit `d1`/Konus `t1` und `d2`.
fn two_sides(d1: f64, t1: f64, d2: f64) -> (Document, FeatureId) {
    two_sides_thin(d1, t1, d2, None)
}

fn two_sides_thin(d1: f64, t1: f64, d2: f64, thin: Option<Thin>) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let o = ExtrudeOptions {
        direction: ExtrudeDirection2::TwoSides(Side2 {
            extent: Extent::Distance,
            distance: d2,
            taper: 0.0,
        }),
        thin,
        ..Default::default()
    };
    let e = extrude(
        &mut d,
        "Extrusion 1",
        s,
        ProfileSel::Refs(refs),
        d1,
        t1,
        Some(o),
    );
    (d, e)
}

#[test]
fn two_sides_15_minus5() {
    let (d, e) = two_sides(15.0, 0.0, -5.0);
    let s = one_body(&d, e);
    assert_volume(s, 8000.0, 1e-3);
    assert_z(s, 5.0, 15.0);
}

#[test]
fn two_sides_minus15_5() {
    let (d, e) = two_sides(-15.0, 0.0, 5.0);
    let s = one_body(&d, e);
    assert_volume(s, 8000.0, 1e-3);
    assert_z(s, -15.0, -5.0);
}

#[test]
fn two_sides_minus15_minus5() {
    let (d, e) = two_sides(-15.0, 0.0, -5.0);
    let s = one_body(&d, e);
    assert_volume(s, 16000.0, 1e-3);
    assert_z(s, -15.0, 5.0);
}

#[test]
fn two_sides_15_minus20() {
    let (d, e) = two_sides(15.0, 0.0, -20.0);
    let s = one_body(&d, e);
    assert_volume(s, 4000.0, 1e-3);
    assert_z(s, 15.0, 20.0);
}

#[test]
fn two_sides_taper_15_minus5() {
    let (d, e) = two_sides(15.0, 5.0, -5.0);
    let s = one_body(&d, e);
    assert_volume(s, 9215.5, 0.1);
    assert_z(s, 0.0, 15.0);
    let (lo, hi) = range(s, |p| p.x);
    assert!(
        close(lo, -1.312, 1e-3) && close(hi, 41.312, 1e-3),
        "x {lo}..{hi}"
    );
}

#[test]
fn two_sides_taper_15_5_unchanged() {
    let (d, e) = two_sides(15.0, 5.0, 5.0);
    let s = one_body(&d, e);
    assert_volume(s, 17215.5, 0.1);
    assert_z(s, -5.0, 15.0);
}

/// Dünn rechnet die Seiten genauso: Rohr 40 × 20 mit Wand 1 (innen), z 5..15.
#[test]
fn two_sides_thin_15_minus5() {
    let thin = Thin {
        thickness: 1.0,
        location: WallLocation::Side1,
        tangent_chain: true,
    };
    let (d, e) = two_sides_thin(15.0, 0.0, -5.0, Some(thin));
    let s = one_body(&d, e);
    assert_volume(s, (800.0 - 38.0 * 18.0) * 10.0, 1e-3);
    assert_z(s, 5.0, 15.0);
}

/// Gleich lange Arme in dieselbe Richtung heben sich auf: benannter Fehler, kein Körper.
#[test]
fn two_sides_cancel_is_named_error() {
    let (d, e) = two_sides(10.0, 0.0, -10.0);
    assert_error(&d, e, &tr!("extrude-sides-cancel"));
}
