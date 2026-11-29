//! Bauanleitung für Plug-in-Körper und Körperbau daraus (Etappe 6, Task 2).

use planora_exchange::ExchangeMesh;
use planora_feature::plugin_bodies::{
    ExtrudeDirection, MAX_FOLDER_CHARS, MAX_NAME_CHARS, MAX_NOTE_CHARS, MAX_PARAMS_BYTES,
    NewRecipe, RecipeError, build_recipe, check_props, rigid_pose, step_shape_from_bytes,
};
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop, Solid};
use planora_math::{DMat4, DQuat, DVec2, DVec3, Frame};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_step::{StepBody, StepOptions, write_step};
use std::collections::BTreeSet;
use std::sync::Arc;

fn kernel() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn volume(s: &Solid) -> f64 {
    mass_properties(
        &tessellate(
            s,
            &TessellationOptions {
                chord_tolerance: 1e-3,
            },
        )
        .unwrap(),
    )
    .volume
}

fn z_range(s: &Solid) -> (f64, f64) {
    let zs: Vec<f64> = s.vertices.iter().map(|(_, v)| v.point.z).collect();
    (
        zs.iter().cloned().fold(f64::MAX, f64::min),
        zs.iter().cloned().fold(f64::MIN, f64::max),
    )
}

fn roles(s: &Solid) -> BTreeSet<String> {
    s.faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect()
}

fn square(side: f64) -> ProfileLoop {
    ProfileLoop::polygon(&[
        DVec2::new(0.0, 0.0),
        DVec2::new(side, 0.0),
        DVec2::new(side, side),
        DVec2::new(0.0, side),
    ])
    .unwrap()
}

fn extrude(profile: Profile, depth: f64, direction: ExtrudeDirection) -> NewRecipe {
    NewRecipe::Extrude {
        frame: Frame::WORLD,
        profile,
        depth,
        direction,
    }
}

fn plain(side: f64) -> Profile {
    Profile {
        outer: square(side),
        holes: vec![],
    }
}

fn built(r: &NewRecipe, origin: u64) -> Solid {
    build_recipe(&kernel(), r, origin).unwrap().unwrap()
}

fn invalid(r: Result<Option<Solid>, RecipeError>) -> String {
    match r {
        Err(RecipeError::Invalid(m)) => m,
        other => panic!("erwartet Invalid, bekam {:?}", other.map(|_| ())),
    }
}

#[test]
fn extrude_mit_loch_hat_marken_nach_segmentreihenfolge() {
    let profile = Profile {
        outer: square(20.0),
        holes: vec![ProfileLoop::circle(DVec2::new(10.0, 10.0), 3.0)],
    };
    let s = built(&extrude(profile, 5.0, ExtrudeDirection::OneSide), 7);
    let r = roles(&s);
    for want in [
        "Deckel",
        "Boden",
        "Wand 1",
        "Wand 2",
        "Wand 3",
        "Wand 4",
        "Loch 1, Wand 1",
    ] {
        assert!(r.contains(want), "Rolle {want} fehlt in {r:?}");
    }
    // Außer Wand 1..4 und den Wänden des Lochs gibt es nur Deckel und Boden.
    assert!(r.iter().all(|x| x == "Deckel"
        || x == "Boden"
        || x.starts_with("Wand ")
        || x.starts_with("Loch 1, Wand ")));
    // Alle Flächen mit Marke tragen die übergebene Herkunft.
    assert!(s.faces.iter().any(|(_, f)| f.tag.is_some()));
    assert!(
        s.faces
            .iter()
            .all(|(_, f)| f.tag.as_ref().is_none_or(|t| t.origin == 7))
    );
}

#[test]
fn extrude_richtungen() {
    let d = 8.0;
    let z = |dir| z_range(&built(&extrude(plain(10.0), d, dir), 1));
    let (lo, hi) = z(ExtrudeDirection::OneSide);
    assert!(lo.abs() < 1e-9 && (hi - d).abs() < 1e-9, "{lo} {hi}");
    let (lo, hi) = z(ExtrudeDirection::Symmetric);
    assert!(
        (lo + d / 2.0).abs() < 1e-9 && (hi - d / 2.0).abs() < 1e-9,
        "{lo} {hi}"
    );
    let (lo, hi) = z(ExtrudeDirection::Reverse);
    assert!((lo + d).abs() < 1e-9 && hi.abs() < 1e-9, "{lo} {hi}");
}

#[test]
fn extrude_dicke_null_oder_offen_ist_ungueltig() {
    let k = kernel();
    for depth in [0.0, f64::NAN, -1.0, f64::INFINITY] {
        let r = extrude(plain(10.0), depth, ExtrudeDirection::OneSide);
        invalid(build_recipe(&k, &r, 0));
    }
    // Kontur nicht geschlossen: das letzte Stück fehlt
    let mut open = square(10.0);
    open.segments.pop();
    let r = extrude(
        Profile {
            outer: open,
            holes: vec![],
        },
        5.0,
        ExtrudeDirection::OneSide,
    );
    invalid(build_recipe(&k, &r, 0));
}

fn revolve(profile: Profile, axis: (DVec2, DVec2), angle_deg: f64) -> NewRecipe {
    NewRecipe::Revolve {
        frame: Frame::WORLD,
        profile,
        axis,
        angle_deg,
    }
}

/// Rechteck x in [x0, x1], y in [0, h].
fn rect(x0: f64, x1: f64, h: f64) -> ProfileLoop {
    ProfileLoop::rectangle(DVec2::new(x0, 0.0), DVec2::new(x1, h))
}

const AXIS: (DVec2, DVec2) = (DVec2::new(0.0, -1.0), DVec2::new(0.0, 9.0));

#[test]
fn drehen_wie_der_kern() {
    let (r, h) = (3.0, 5.0);
    let profile = Profile {
        outer: rect(0.0, r, h),
        holes: vec![],
    };
    let s = built(&revolve(profile, AXIS, 360.0), 4);
    kernel().validate(&s).unwrap();
    let want = std::f64::consts::PI * r * r * h;
    assert!(
        (volume(&s) - want).abs() < 0.5,
        "{} gegen {want}",
        volume(&s)
    );
    assert!(
        s.faces
            .iter()
            .all(|(_, f)| f.tag.as_ref().is_none_or(|t| t.origin == 4))
    );
}

#[test]
fn drehen_ausserhalb_der_kerngrenzen_ist_unsupported() {
    let k = kernel();
    let unsupported = |r: NewRecipe| match build_recipe(&k, &r, 0) {
        Err(RecipeError::Unsupported(m)) => assert!(!m.is_empty()),
        other => panic!("erwartet Unsupported, bekam {:?}", other.map(|_| ())),
    };
    let full = Profile {
        outer: rect(0.0, 3.0, 5.0),
        holes: vec![],
    };
    // Loch
    unsupported(revolve(
        Profile {
            outer: rect(0.0, 6.0, 5.0),
            holes: vec![ProfileLoop::circle(DVec2::new(3.0, 2.5), 1.0)],
        },
        AXIS,
        360.0,
    ));
    // Teildrehung
    unsupported(revolve(full.clone(), AXIS, 180.0));
    // Profil neben der Achse (kein Linienstück darauf)
    unsupported(revolve(
        Profile {
            outer: rect(2.0, 5.0, 5.0),
            holes: vec![],
        },
        AXIS,
        360.0,
    ));
    // Profil auf beiden Seiten der Achse
    unsupported(revolve(
        Profile {
            outer: rect(-2.0, 3.0, 5.0),
            holes: vec![],
        },
        AXIS,
        360.0,
    ));
    // Ungültige Winkel
    for a in [0.0, 400.0, -10.0, f64::NAN] {
        invalid(build_recipe(&k, &revolve(full.clone(), AXIS, a), 0));
    }
    // Zu kurze Achse
    invalid(build_recipe(
        &k,
        &revolve(full, (DVec2::ZERO, DVec2::new(0.0, 1e-9)), 360.0),
        0,
    ));
}

fn rows_of(rot: [[f64; 3]; 3], t: [f64; 3]) -> [[f64; 4]; 3] {
    let mut r = [[0.0; 4]; 3];
    for i in 0..3 {
        r[i][..3].copy_from_slice(&rot[i]);
        r[i][3] = t[i];
    }
    r
}

#[test]
fn lage_nur_drehung_und_verschiebung() {
    let id = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let is_invalid = |r: Result<(DQuat, DVec3), RecipeError>| {
        assert!(matches!(r, Err(RecipeError::Invalid(_))), "{r:?}");
    };
    // Spiegelung (det -1)
    is_invalid(rigid_pose(rows_of(
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
        [0.0; 3],
    )));
    // Maßstab 2
    is_invalid(rigid_pose(rows_of(
        [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]],
        [0.0; 3],
    )));
    // Nicht orthonormal: Scherung
    is_invalid(rigid_pose(rows_of(
        [[1.0, 0.5, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        [0.0; 3],
    )));
    // Nicht orthonormal: Spalten gleich lang, aber schief
    let s = std::f64::consts::FRAC_1_SQRT_2;
    is_invalid(rigid_pose(rows_of(
        [[1.0, s, 0.0], [0.0, s, 0.0], [0.0, 0.0, 1.0]],
        [0.0; 3],
    )));
    // NaN und unendlich in Drehung bzw. Verschiebung
    is_invalid(rigid_pose(rows_of(id, [f64::NAN, 0.0, 0.0])));
    let mut nan = rows_of(id, [0.0; 3]);
    nan[1][1] = f64::NAN;
    is_invalid(rigid_pose(nan));
    is_invalid(rigid_pose(rows_of(id, [0.0, f64::INFINITY, 0.0])));
    // Drehung 90 Grad um z plus Versatz
    let (q, t) = rigid_pose(rows_of(
        [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        [5.0, 6.0, 7.0],
    ))
    .unwrap();
    assert_eq!(t, DVec3::new(5.0, 6.0, 7.0));
    let x = q * DVec3::X;
    assert!((x - DVec3::Y).length() < 1e-9, "{x:?}");
    assert!((q.length() - 1.0).abs() < 1e-12);
    // Die Einheitsmatrix geht auch
    let (q, _) = rigid_pose(rows_of(id, [0.0; 3])).unwrap();
    assert!(q.angle_between(DQuat::IDENTITY) < 1e-9);
}

fn step_bytes(count: usize) -> Vec<u8> {
    let k = kernel();
    let solids: Vec<Solid> = (0..count)
        .map(|i| {
            let b = k.make_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
            let by = DVec3::X * (i as f64) * 50.0;
            k.transform(&b, &DMat4::from_translation(by)).unwrap()
        })
        .collect();
    let bodies: Vec<StepBody> = solids
        .iter()
        .enumerate()
        .map(|(i, s)| StepBody {
            name: format!("Teil {}", i + 1),
            solid: s,
        })
        .collect();
    let mut out = Vec::new();
    write_step(
        &bodies,
        &StepOptions::new("t.step"),
        &mut out,
        &planora_exchange::Progress::new(),
    )
    .unwrap();
    out
}

#[test]
fn step_bytes_mit_einem_koerper() {
    let shape = step_shape_from_bytes(&step_bytes(1)).unwrap();
    let solid = shape.solid().unwrap();
    assert!((volume(solid) - 6000.0).abs() < 1.0);
    // Mit Lage gebaut
    let r = NewRecipe::Step {
        shape: shape.clone(),
        rotation: DQuat::IDENTITY,
        offset: DVec3::new(0.0, 0.0, 100.0),
    };
    let s = built(&r, 9);
    assert!((z_range(&s).0 - 100.0).abs() < 1e-6);
    // Zwei Körper und Unsinn sind ungültig
    assert!(matches!(
        step_shape_from_bytes(&step_bytes(2)),
        Err(RecipeError::Invalid(_))
    ));
    assert!(matches!(
        step_shape_from_bytes(b"das ist kein STEP"),
        Err(RecipeError::Invalid(_))
    ));
    assert!(matches!(
        step_shape_from_bytes(b""),
        Err(RecipeError::Invalid(_))
    ));
}

#[test]
fn netz_wird_geprueft_und_nicht_gebaut() {
    let tetra = |idx: Vec<u32>, p: f32| {
        Arc::new(ExchangeMesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, p],
            ],
            indices: idx,
        })
    };
    let mesh = |m: Arc<ExchangeMesh>, offset: DVec3| NewRecipe::Mesh {
        mesh: m,
        rotation: DQuat::IDENTITY,
        offset,
    };
    let good = vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3];
    let k = kernel();
    assert!(
        build_recipe(&k, &mesh(tetra(good.clone(), 10.0), DVec3::ZERO), 0)
            .unwrap()
            .is_none()
    );
    // Index außerhalb, Indexzahl nicht durch 3 teilbar, nicht endlicher Punkt, außer Bereich
    invalid(build_recipe(
        &k,
        &mesh(tetra(vec![0, 1, 9], 10.0), DVec3::ZERO),
        0,
    ));
    invalid(build_recipe(
        &k,
        &mesh(tetra(vec![0, 1], 10.0), DVec3::ZERO),
        0,
    ));
    invalid(build_recipe(
        &k,
        &mesh(tetra(good.clone(), f32::NAN), DVec3::ZERO),
        0,
    ));
    invalid(build_recipe(
        &k,
        &mesh(tetra(good, 10.0), DVec3::X * 1e12),
        0,
    ));
}

#[test]
fn props_grenzen() {
    let s = |n: usize| "ä".repeat(n);
    let bad =
        |r: Result<(), RecipeError>| assert!(matches!(r, Err(RecipeError::Invalid(_))), "{r:?}");
    bad(check_props("", None, None, 0));
    bad(check_props("   ", None, None, 0));
    bad(check_props(&s(MAX_NAME_CHARS + 1), None, None, 0));
    bad(check_props("a", Some(&s(MAX_FOLDER_CHARS + 1)), None, 0));
    bad(check_props("a", None, Some(&s(MAX_NOTE_CHARS + 1)), 0));
    bad(check_props("a", None, None, MAX_PARAMS_BYTES + 1));
    assert_eq!(MAX_PARAMS_BYTES, 1 << 20);
    // Genau an den Grenzen
    check_props(
        &s(MAX_NAME_CHARS),
        Some(&s(MAX_FOLDER_CHARS)),
        Some(&s(MAX_NOTE_CHARS)),
        MAX_PARAMS_BYTES,
    )
    .unwrap();
    check_props("a", None, None, 0).unwrap();
}

#[test]
fn eine_quelle_fuer_die_grenzen() {
    assert_eq!(planora_feature::MAX_BODY_OPS, 1000);
    assert_eq!(planora_feature::MAX_PROFILE_POINTS, 1_000_000);
}
