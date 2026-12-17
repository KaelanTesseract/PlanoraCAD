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
    build_recipe(&kernel(), r, origin, None).unwrap().unwrap()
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
        invalid(build_recipe(&k, &r, 0, None));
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
    invalid(build_recipe(&k, &r, 0, None));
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
    let full = Profile {
        outer: rect(0.0, 3.0, 5.0),
        holes: vec![],
    };
    // Profil auf beiden Seiten der Achse
    match build_recipe(
        &k,
        &revolve(
            Profile {
                outer: rect(-2.0, 3.0, 5.0),
                holes: vec![],
            },
            AXIS,
            360.0,
        ),
        0,
        None,
    ) {
        Err(RecipeError::Unsupported(m)) => assert!(!m.is_empty()),
        other => panic!("erwartet Unsupported, bekam {:?}", other.map(|_| ())),
    }
    // Ungültige Winkel
    for a in [0.0, 400.0, -10.0, f64::NAN] {
        invalid(build_recipe(&k, &revolve(full.clone(), AXIS, a), 0, None));
    }
    // Zu kurze Achse
    invalid(build_recipe(
        &k,
        &revolve(full, (DVec2::ZERO, DVec2::new(0.0, 1e-9)), 360.0),
        0,
        None,
    ));
}

/// Achse y von 0 bis 1 (Profil: x = Radius, y = Höhe).
const Y_AXIS: (DVec2, DVec2) = (DVec2::ZERO, DVec2::new(0.0, 1.0));

fn rel_err(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

/// Legt das Rezept als Körper ins Dokument und liefert Körper und Kennung.
fn revolve_in_document(profile: Profile, angle_deg: f64) -> (Solid, FeatureId) {
    let mut d = Document::new();
    let id = insert(
        &mut d,
        "Dreh",
        new_body(revolve(profile, Y_AXIS, angle_deg)),
    );
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    (d.body(first(id)).unwrap().clone(), id)
}

fn y_rect(r0: f64, r1: f64, h: f64) -> Profile {
    Profile {
        outer: rect(r0, r1, h),
        holes: vec![],
    }
}

#[test]
fn teildrehung_90_grad_gelingt() {
    let (s, _) = revolve_in_document(y_rect(0.0, 20.0, 50.0), 90.0);
    kernel().validate(&s).unwrap();
    assert!(rel_err(volume(&s), 5000.0 * std::f64::consts::PI) < 1e-3);
}

#[test]
fn profil_mit_loch_dreht_jetzt() {
    let mut p = y_rect(10.0, 30.0, 20.0);
    p.holes = vec![ProfileLoop::rectangle(
        DVec2::new(15.0, 5.0),
        DVec2::new(25.0, 15.0),
    )];
    let (s, _) = revolve_in_document(p, 360.0);
    kernel().validate(&s).unwrap();
    assert!(rel_err(volume(&s), 12000.0 * std::f64::consts::PI) < 1e-3);
}

#[test]
fn ring_ohne_achskante_dreht_jetzt() {
    let (s, _) = revolve_in_document(y_rect(10.0, 20.0, 10.0), 360.0);
    assert!(rel_err(volume(&s), 3000.0 * std::f64::consts::PI) < 1e-3);
    assert_eq!(s.faces.iter().count(), 4);
}

#[test]
fn winkel_null_ueber_360_und_nan_bleiben_ungueltig() {
    for a in [0.0, 360.1, f64::NAN] {
        invalid(build_recipe(
            &kernel(),
            &revolve(y_rect(0.0, 2.0, 5.0), Y_AXIS, a),
            0,
            None,
        ));
    }
}

#[test]
fn voll_mit_achskante_bleibt_bitgleich_alter_weg() {
    let profile = y_rect(0.0, 2.0, 5.0);
    let s = built(&revolve(profile.clone(), Y_AXIS, 360.0), 0);
    let k = kernel();
    let (chain, frame) = planora_kernel::revolve_chain(
        &profile,
        Y_AXIS.0,
        Y_AXIS.1,
        &Frame::WORLD,
        k.tolerance.linear,
    )
    .unwrap();
    let old = k.revolve(&chain, &frame).unwrap();
    let roles = |s: &Solid| -> Vec<String> {
        s.faces
            .iter()
            .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
            .collect()
    };
    assert_eq!(roles(&s), roles(&old));
    assert_eq!(volume(&s), volume(&old));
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
        build_recipe(&k, &mesh(tetra(good.clone(), 10.0), DVec3::ZERO), 0, None)
            .unwrap()
            .is_none()
    );
    // Index außerhalb, Indexzahl nicht durch 3 teilbar, nicht endlicher Punkt, außer Bereich
    invalid(build_recipe(
        &k,
        &mesh(tetra(vec![0, 1, 9], 10.0), DVec3::ZERO),
        0,
        None,
    ));
    invalid(build_recipe(
        &k,
        &mesh(tetra(vec![0, 1], 10.0), DVec3::ZERO),
        0,
        None,
    ));
    invalid(build_recipe(
        &k,
        &mesh(tetra(good.clone(), f32::NAN), DVec3::ZERO),
        0,
        None,
    ));
    invalid(build_recipe(
        &k,
        &mesh(tetra(good, 10.0), DVec3::X * 1e12),
        0,
        None,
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

// ---------------------------------------------------------------------------------------------
// Task 3: Plug-in-Körper im Dokument

use planora_feature::plugin_bodies::{NewPluginBody, PluginBodyOp, PluginRecipe};
use planora_feature::{
    BodyRef, Document, FaceRef, FeatureId, FeatureKind, FeatureStatus, ProfileSel, SketchFeature,
    SketchPlane, StepShapeId,
};
use planora_kernel::BoolOp;
use planora_math::Tolerance;
use planora_sketch::Sketch;

fn first(id: FeatureId) -> BodyRef {
    BodyRef {
        feature: id,
        index: 0,
    }
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

fn new_body(recipe: NewRecipe) -> NewPluginBody {
    NewPluginBody {
        recipe,
        color: None,
        folder: None,
        note: None,
        params: Arc::from(&b"{}"[..]),
        probe: None,
    }
}

/// Quader aus einem Quadrat der Seite `side` und der Dicke `depth` am Ursprung.
fn plugin_box(side: f64, depth: f64) -> NewPluginBody {
    new_body(extrude(plain(side), depth, ExtrudeDirection::OneSide))
}

fn insert_op(d: &Document, name: &str, body: NewPluginBody) -> PluginBodyOp {
    PluginBodyOp::Insert {
        id: FeatureId(d.next_id()),
        name: name.into(),
        body,
    }
}

/// Legt einen Körper für den Besitzer `a` an und liefert seine Kennung.
fn insert(d: &mut Document, name: &str, body: NewPluginBody) -> FeatureId {
    let id = FeatureId(d.next_id());
    let op = insert_op(d, name, body);
    d.apply_plugin_bodies("a", "Alpha", vec![op]).unwrap();
    id
}

fn replace(d: &mut Document, id: FeatureId, name: &str, body: NewPluginBody) {
    d.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![PluginBodyOp::Replace {
            id,
            name: name.into(),
            body,
        }],
    )
    .unwrap();
}

fn refusal(r: Result<(), planora_feature::FeatureError>) -> String {
    r.expect_err("erwartet eine Ablehnung").to_string()
}

fn doc_volume(d: &Document, id: FeatureId) -> f64 {
    volume(d.body(first(id)).unwrap())
}

fn tag_origins(s: &Solid) -> BTreeSet<u64> {
    s.faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.origin))
        .collect()
}

fn wall_face(d: &Document, id: FeatureId, role: &str) -> FaceRef {
    let s = d.body(first(id)).unwrap();
    let (face, _) = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == role))
        .unwrap_or_else(|| panic!("Fläche {role} fehlt"));
    FaceRef::from_face(s, face, &Tolerance::default()).unwrap()
}

/// Skizze mit einem Kreis auf der Fläche `role` des Körpers `id`.
fn circle_sketch_on(d: &mut Document, id: FeatureId, role: &str) -> FeatureId {
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let c = sk.add_point(1.0, 1.0).unwrap();
    sk.add_circle(c, 0.5).unwrap();
    let face = wall_face(d, id, role);
    d.add_feature(
        "Skizze",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::OnFace(face),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

#[test]
fn einfuegen_ist_ein_feature_und_rechnet() {
    let mut d = Document::new();
    let edits = d.edit_count();
    let id = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    assert_eq!(id, FeatureId(1));
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.features().len(), 1);
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert!(matches!(
        d.feature(id).unwrap().kind,
        FeatureKind::PluginBody(_)
    ));
    assert_eq!(d.feature(id).unwrap().name, "Quader");
    assert_eq!(d.visible_bodies().len(), 1);
    assert!((doc_volume(&d, id) - 1000.0).abs() < 1.0);
    // Alle Marken tragen die Kennung des Features als Herkunft.
    assert_eq!(tag_origins(d.body(first(id)).unwrap()), BTreeSet::from([1]));
    let list = d.plugin_bodies();
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].0, list[0].1.owner.as_str()), (id, "a"));
    assert_eq!(list[0].1.owner_name, "Alpha");
    d.check_invariants().unwrap();
}

#[test]
fn mehrere_koerper_alles_oder_nichts() {
    let mut d = Document::new();
    let keep = insert(&mut d, "Vorher", plugin_box(5.0, 5.0));
    let (n_features, next, marker, edits) =
        (d.features().len(), d.next_id(), d.marker(), d.edit_count());
    let bad_mesh = new_body(NewRecipe::Mesh {
        mesh: Arc::new(ExchangeMesh {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            indices: vec![0, 1, 9],
        }),
        rotation: DQuat::IDENTITY,
        offset: DVec3::ZERO,
    });
    let step = new_body(NewRecipe::Step {
        shape: step_shape_from_bytes(&step_bytes(1)).unwrap(),
        rotation: DQuat::IDENTITY,
        offset: DVec3::ZERO,
    });
    let ops = vec![
        PluginBodyOp::Insert {
            id: FeatureId(next),
            name: "Eins".into(),
            body: plugin_box(3.0, 3.0),
        },
        PluginBodyOp::Insert {
            id: FeatureId(next + 1),
            name: "Zwei".into(),
            body: step,
        },
        PluginBodyOp::Insert {
            id: FeatureId(next + 2),
            name: "Netz".into(),
            body: bad_mesh,
        },
    ];
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", ops));
    assert!(e.starts_with("invalid-recipe"), "{e}");
    assert_eq!(d.features().len(), n_features);
    assert_eq!(d.next_id(), next);
    assert_eq!(d.marker(), marker);
    assert_eq!(d.edit_count(), edits);
    assert!(d.step_shape(StepShapeId(1)).is_none(), "keine Form");
    assert_eq!(d.mesh_count(), 0, "kein Netz");
    assert_eq!(status(&d, keep), FeatureStatus::Ok);
    d.check_invariants().unwrap();
}

#[test]
fn bohrung_ueberlebt_replace() {
    let mut d = Document::new();
    let p = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let s = circle_sketch_on(&mut d, p, "Wand 2");
    let e = d
        .add_feature(
            "Kreis",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Index(0),
                height: 4.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    // Das Werkzeug ragt aus der Wand heraus; drei Einheiten nach innen geschoben schneidet es
    // drei Einheiten tief in den Quader.
    let m = d
        .add_feature(
            "Werkzeug schieben",
            FeatureKind::Move {
                body: first(e),
                delta: DVec3::new(-3.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let c = d
        .add_feature(
            "Bohrung",
            FeatureKind::Boolean {
                target: first(p),
                tool: first(m),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    for id in [s, e, m, c] {
        assert_eq!(status(&d, id), FeatureStatus::Ok, "{:?}", status(&d, id));
    }
    let hole = std::f64::consts::PI * 0.25 * 3.0;
    assert!((doc_volume(&d, c) - (1000.0 - hole)).abs() < 1.0);
    let origin_before = d.sketch_of(s).unwrap().frame().origin;

    replace(&mut d, p, "Quader", plugin_box(20.0, 20.0));
    for id in [p, s, e, m, c] {
        assert_eq!(status(&d, id), FeatureStatus::Ok, "{:?}", status(&d, id));
    }
    // Das Loch sitzt auf der Wand 2 des größeren Quaders: gleiches Loch, größerer Körper.
    assert!((doc_volume(&d, c) - (8000.0 - hole)).abs() < 1.0);
    let frame = d.sketch_of(s).unwrap().frame();
    assert_ne!(frame.origin, origin_before);
    // Die Skizzenebene liegt auf einer Wand des neuen Quaders (x oder y gleich 0 oder 20).
    let on_wall = |v: f64| v.abs() < 1e-6 || (v - 20.0).abs() < 1e-6;
    assert!(
        on_wall(frame.origin.x) || on_wall(frame.origin.y),
        "{:?}",
        frame.origin
    );
    d.check_invariants().unwrap();
}

fn triangle_body() -> NewPluginBody {
    let tri = ProfileLoop::polygon(&[
        DVec2::new(0.0, 0.0),
        DVec2::new(10.0, 0.0),
        DVec2::new(0.0, 10.0),
    ])
    .unwrap();
    new_body(extrude(
        Profile {
            outer: tri,
            holes: vec![],
        },
        10.0,
        ExtrudeDirection::OneSide,
    ))
}

#[test]
fn weniger_segmente_verliert_bezug() {
    let mut d = Document::new();
    let p = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let s = circle_sketch_on(&mut d, p, "Wand 4");
    let e = d
        .add_feature(
            "Kreis",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Index(0),
                height: 4.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    assert_eq!(status(&d, s), FeatureStatus::Ok);
    // Ein Dreieck hat nur drei Wände: „Wand 4“ gibt es nicht mehr. Der Plug-in-Körper selbst
    // rechnet, die abhängige Skizze nicht (Fehler), alles danach wird übersprungen.
    replace(&mut d, p, "Quader", triangle_body());
    assert_eq!(status(&d, p), FeatureStatus::Ok);
    assert!(
        matches!(status(&d, s), FeatureStatus::Error(_)),
        "{:?}",
        status(&d, s)
    );
    assert!(
        matches!(status(&d, e), FeatureStatus::Skipped(_)),
        "{:?}",
        status(&d, e)
    );
    d.check_invariants().unwrap();
}

#[test]
fn anderes_startsegment_folgt_rolle() {
    // Pflicht des Plug-ins (Festlegung 3): Die Marke folgt der Rolle („Wand 2“), nicht der
    // Lage. Beginnt das Profil an einer anderen Ecke, wandert der Bezug auf die neue Wand 2.
    let mut d = Document::new();
    let p = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let s = circle_sketch_on(&mut d, p, "Wand 2");
    assert_eq!(status(&d, s), FeatureStatus::Ok);
    let before = *d.sketch_of(s).unwrap().frame();
    let shifted = ProfileLoop::polygon(&[
        DVec2::new(10.0, 0.0),
        DVec2::new(10.0, 10.0),
        DVec2::new(0.0, 10.0),
        DVec2::new(0.0, 0.0),
    ])
    .unwrap();
    replace(
        &mut d,
        p,
        "Quader",
        new_body(extrude(
            Profile {
                outer: shifted,
                holes: vec![],
            },
            10.0,
            ExtrudeDirection::OneSide,
        )),
    );
    assert_eq!(status(&d, s), FeatureStatus::Ok, "{:?}", status(&d, s));
    let after = d.sketch_of(s).unwrap().frame();
    // Zuvor lag die Wand 2 bei x = 10 (Normale +x), jetzt bei y = 10 (Normale +y).
    assert!(before.z.dot(DVec3::X) > 0.99, "{:?}", before.z);
    assert!(after.z.dot(DVec3::Y) > 0.99, "{:?}", after.z);
}

#[test]
fn step_zweimal_eine_form() {
    let mut d = Document::new();
    let bytes = step_bytes(1);
    let make = |offset: DVec3| {
        new_body(NewRecipe::Step {
            shape: step_shape_from_bytes(&bytes).unwrap(),
            rotation: DQuat::IDENTITY,
            offset,
        })
    };
    let a = insert(&mut d, "A", make(DVec3::ZERO));
    let b = insert(&mut d, "B", make(DVec3::new(0.0, 0.0, 100.0)));
    assert_eq!(d.snapshot().step_shapes.len(), 1);
    for id in [a, b] {
        assert_eq!(status(&d, id), FeatureStatus::Ok, "{:?}", status(&d, id));
    }
    assert!((z_range(d.body(first(a)).unwrap()).0 - 0.0).abs() < 1e-6);
    assert!((z_range(d.body(first(b)).unwrap()).0 - 100.0).abs() < 1e-6);
    let shape_of = |id| d.feature(id).unwrap().kind.step_shape_ref();
    assert_eq!(shape_of(a), shape_of(b));
    assert!(shape_of(a).is_some());
}

#[test]
fn nutzername_gewinnt_bei_replace() {
    let mut d = Document::new();
    let id = insert(&mut d, "Original", plugin_box(10.0, 10.0));
    d.rename(id, "Mein Name").unwrap();
    assert!(d.plugin_body(id).unwrap().user_set.name);
    assert!(!d.plugin_body(id).unwrap().user_set.color);
    let mut body = plugin_box(12.0, 12.0);
    body.color = Some(0xFF00_00FF);
    body.folder = Some("Ordner".into());
    replace(&mut d, id, "Neuer Name", body);
    assert_eq!(d.feature(id).unwrap().name, "Mein Name");
    // Farbe und Ordner waren nicht gesetzt: Das Plug-in bestimmt sie.
    let b = d.plugin_body(id).unwrap();
    assert_eq!(b.color, Some(0xFF00_00FF));
    assert_eq!(b.folder.as_deref(), Some("Ordner"));
    // Hat der Nutzer die Farbe gesetzt, gewinnt sie ebenfalls.
    let folder = b.folder.clone();
    d.set_plugin_body_look(id, Some(0x0000_FFFF), folder, None)
        .unwrap();
    assert!(d.plugin_body(id).unwrap().user_set.color);
    assert!(!d.plugin_body(id).unwrap().user_set.folder);
    let mut body = plugin_box(12.0, 12.0);
    body.color = Some(0x1111_11FF);
    replace(&mut d, id, "Noch ein Name", body);
    assert_eq!(d.plugin_body(id).unwrap().color, Some(0x0000_FFFF));
}

#[test]
fn nutzerbemerkung_gewinnt_bei_replace_und_vorgabe_gibt_die_farbe_frei() {
    let mut d = Document::new();
    let mut anfang = plugin_box(10.0, 10.0);
    anfang.color = Some(0xFF00_00FF);
    anfang.note = Some("vom Plug-in".into());
    let id = insert(&mut d, "Quader", anfang);
    // Der Nutzer schreibt eine Bemerkung: das Merkmal ist gesetzt, die übrigen nicht.
    d.set_plugin_body_look(id, Some(0xFF00_00FF), None, Some("meine".into()))
        .unwrap();
    let u = d.plugin_body(id).unwrap().user_set;
    assert!(u.note && !u.color && !u.folder);
    let mut body = plugin_box(12.0, 12.0);
    body.note = Some("neu vom Plug-in".into());
    replace(&mut d, id, "X", body);
    assert_eq!(d.plugin_body(id).unwrap().note.as_deref(), Some("meine"));
    // Eine gewählte Farbe gilt als gesetzt; „Vorgabe“ (None) gibt sie wieder frei: das nächste
    // `replace` bringt die Farbe des Plug-ins zurück.
    d.set_plugin_body_look(id, Some(0x0000_FFFF), None, Some("meine".into()))
        .unwrap();
    assert!(d.plugin_body(id).unwrap().user_set.color);
    d.set_plugin_body_look(id, None, None, Some("meine".into()))
        .unwrap();
    let b = d.plugin_body(id).unwrap();
    assert_eq!(b.color, None);
    assert!(!b.user_set.color, "Vorgabe löscht das Merkmal");
    let mut body = plugin_box(12.0, 12.0);
    body.color = Some(0x00FF_00FF);
    replace(&mut d, id, "X", body);
    assert_eq!(d.plugin_body(id).unwrap().color, Some(0x00FF_00FF));
}

#[test]
fn fremder_besitzer_und_unbekannt() {
    let mut d = Document::new();
    let id = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let before = (d.edit_count(), d.features().len());
    let replace_as = |d: &mut Document, owner: &str, id: FeatureId| {
        d.apply_plugin_bodies(
            owner,
            owner,
            vec![PluginBodyOp::Replace {
                id,
                name: "X".into(),
                body: plugin_box(5.0, 5.0),
            }],
        )
    };
    let e = refusal(replace_as(&mut d, "b", id));
    assert!(e.starts_with("not-owner"), "{e}");
    let e = refusal(d.apply_plugin_bodies("b", "b", vec![PluginBodyOp::Remove { id }]));
    assert!(e.starts_with("not-owner"), "{e}");
    let e = refusal(replace_as(&mut d, "a", FeatureId(77)));
    assert!(e.starts_with("unknown-body"), "{e}");
    // Ein Feature, das kein Plug-in-Körper ist, ist für Plug-ins unbekannt.
    let boxed = d
        .add_feature(
            "Box",
            FeatureKind::Box {
                size: DVec3::splat(3.0),
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let e = refusal(replace_as(&mut d, "a", boxed));
    assert!(e.starts_with("unknown-body"), "{e}");
    assert_eq!(d.features().len(), before.1 + 1);
    assert_eq!(
        d.edit_count(),
        before.0 + 1,
        "nur das Anlegen der Box zählt"
    );
}

#[test]
fn verrechneter_koerper_ist_unbekannt() {
    // Ruling 1: Ein Körper, der nicht mehr als eigener Körper besteht (hier als Werkzeug einer
    // Booleschen Operation), ist für `replace` und `remove` unbekannt.
    let mut d = Document::new();
    let a = d
        .add_feature(
            "Platte",
            FeatureKind::Box {
                size: DVec3::splat(30.0),
                origin: DVec3::new(-5.0, -5.0, -5.0),
            },
        )
        .unwrap();
    let p = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let c = d
        .add_feature(
            "Schnitt",
            FeatureKind::Boolean {
                target: first(a),
                tool: first(p),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    assert_eq!(status(&d, c), FeatureStatus::Ok);
    assert!(d.bodies_of_creator(p).is_empty());
    let e = refusal(d.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![PluginBodyOp::Replace {
            id: p,
            name: "Q".into(),
            body: plugin_box(5.0, 5.0),
        }],
    ));
    assert!(e.starts_with("unknown-body"), "{e}");
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![PluginBodyOp::Remove { id: p }]));
    assert!(e.starts_with("unknown-body"), "{e}");
}

#[test]
fn entfernen_mit_abhaengigen_ist_in_use() {
    let mut d = Document::new();
    let p = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let m = d
        .add_feature(
            "Verschieben",
            FeatureKind::Move {
                body: first(p),
                delta: DVec3::X,
            },
        )
        .unwrap();
    let n = d.features().len();
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![PluginBodyOp::Remove { id: p }]));
    assert!(e.starts_with("in-use"), "{e}");
    assert_eq!(d.features().len(), n);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    // Ohne Abhängige lässt er sich entfernen; die Form wandert aus der Tabelle.
    let q = insert(
        &mut d,
        "Form",
        new_body(NewRecipe::Step {
            shape: step_shape_from_bytes(&step_bytes(1)).unwrap(),
            rotation: DQuat::IDENTITY,
            offset: DVec3::new(0.0, 100.0, 0.0),
        }),
    );
    assert!(d.step_shape(StepShapeId(1)).is_some());
    d.apply_plugin_bodies("a", "Alpha", vec![PluginBodyOp::Remove { id: q }])
        .unwrap();
    assert!(d.feature(q).is_none());
    assert!(d.step_shape(StepShapeId(1)).is_none());
    d.check_invariants().unwrap();
}

#[test]
fn ersteller_folgt_verschieben_und_ziel() {
    let mut d = Document::new();
    let p = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let m = d
        .add_feature(
            "Verschieben",
            FeatureKind::Move {
                body: first(p),
                delta: DVec3::new(0.0, 0.0, 50.0),
            },
        )
        .unwrap();
    assert_eq!(d.body_creator(first(m)), p);
    assert_eq!(d.bodies_of_creator(p), vec![first(m)]);
    // Ziel einer Booleschen Operation: Ihr Ergebnis gehört dem Ersteller des Ziels.
    let a = d
        .add_feature(
            "Platte",
            FeatureKind::Box {
                size: DVec3::splat(30.0),
                origin: DVec3::new(-5.0, -5.0, 45.0),
            },
        )
        .unwrap();
    let b = d
        .add_feature(
            "Schnitt",
            FeatureKind::Boolean {
                target: first(a),
                tool: first(m),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    assert_eq!(status(&d, b), FeatureStatus::Ok);
    assert!(d.bodies_of_creator(p).is_empty());
    assert_eq!(d.body_creator(first(b)), a);
    assert_eq!(d.bodies_of_creator(a), vec![first(b)]);
}

#[test]
fn rueckgaengig_ueber_snapshot() {
    let mut d = Document::new();
    let before = d.snapshot();
    insert(
        &mut d,
        "Form",
        new_body(NewRecipe::Step {
            shape: step_shape_from_bytes(&step_bytes(1)).unwrap(),
            rotation: DQuat::IDENTITY,
            offset: DVec3::ZERO,
        }),
    );
    let after = d.snapshot();
    assert_eq!(after.step_shapes.len(), 1);
    d.restore(before).unwrap();
    assert!(d.plugin_bodies().is_empty());
    assert!(d.step_shape(StepShapeId(1)).is_none());
    assert!(d.snapshot().step_shapes.is_empty());
    // Wiederholen bringt Körper und Form zurück.
    d.restore(after).unwrap();
    assert_eq!(d.plugin_bodies().len(), 1);
    assert!(d.step_shape(StepShapeId(1)).is_some());
    assert_eq!(status(&d, FeatureId(1)), FeatureStatus::Ok);
}

#[test]
fn netz_koerper_liegt_in_der_netztabelle() {
    let mesh = Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    });
    let mut d = Document::new();
    let id = insert(
        &mut d,
        "Netz",
        new_body(NewRecipe::Mesh {
            mesh,
            rotation: DQuat::IDENTITY,
            offset: DVec3::new(0.0, 0.0, 5.0),
        }),
    );
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_eq!(d.mesh_count(), 1);
    assert_eq!(d.visible_meshes().len(), 1);
    assert!(d.visible_bodies().is_empty(), "kein Kernel-Körper");
    assert!(d.feature(id).unwrap().kind.mesh_ref().is_some());
    assert!((d.visible_meshes()[0].transform.offset.z - 5.0).abs() < 1e-12);
    assert!(matches!(
        d.plugin_body(id).unwrap().recipe,
        PluginRecipe::Mesh { .. }
    ));
    // Das Netz lässt sich entfernen; die Tabelle räumt sich auf.
    d.apply_plugin_bodies("a", "Alpha", vec![PluginBodyOp::Remove { id }])
        .unwrap();
    assert_eq!(d.mesh_count(), 0);
}

#[test]
fn grenzen_und_kennungen() {
    let mut d = Document::new();
    let next = d.next_id();
    // Eine andere Kennung als die nächste freie: Das Dokument hat sich geändert.
    let e = refusal(d.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![PluginBodyOp::Insert {
            id: FeatureId(next + 1),
            name: "Q".into(),
            body: plugin_box(1.0, 1.0),
        }],
    ));
    assert_eq!(e, "document-changed");
    let mut big = plugin_box(1.0, 1.0);
    big.params = Arc::from(vec![0u8; MAX_PARAMS_BYTES + 1]);
    let op = insert_op(&d, "Q", big);
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![op]));
    assert_eq!(e, "params-too-large");
    let many: Vec<PluginBodyOp> = (0..=planora_feature::MAX_BODY_OPS)
        .map(|i| PluginBodyOp::Insert {
            id: FeatureId(next + i as u64),
            name: "Q".into(),
            body: plugin_box(1.0, 1.0),
        })
        .collect();
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", many));
    assert_eq!(e, "too-many-bodies");
    let op = insert_op(&d, &"x".repeat(MAX_NAME_CHARS + 1), plugin_box(1.0, 1.0));
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![op]));
    assert!(e.starts_with("invalid-recipe"), "{e}");
    assert!(d.features().is_empty());
    assert_eq!(d.next_id(), next);
}

#[test]
fn ergebnisstand_ist_lesbar() {
    let mut d = Document::new();
    let id = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let v1 = d.result_version(id);
    assert!(v1 > 0);
    replace(&mut d, id, "Quader", plugin_box(11.0, 11.0));
    assert!(d.result_version(id) > v1, "neuer Körper, neuer Stand");
    assert_eq!(d.result_version(FeatureId(99)), 0);
}

#[test]
fn abgelehnter_schritt_nach_der_pruefung_hinterlaesst_nichts() {
    // Die Form liegt bei x = -1e9, die Lage verschiebt sie um +1e9 + 5: Der gebaute Körper liegt
    // im Bereich (Probe besteht), die Lage selbst nicht (`check_parameters`). Der Körper endet
    // mit Fehlerstatus, der Schritt wird zurückgenommen.
    let k = kernel();
    let b = k.make_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    let far = k
        .transform(&b, &DMat4::from_translation(DVec3::new(-1e9, 0.0, 0.0)))
        .unwrap();
    let mut out = Vec::new();
    write_step(
        &[StepBody {
            name: "F".into(),
            solid: &far,
        }],
        &StepOptions::new("t.step"),
        &mut out,
        &planora_exchange::Progress::new(),
    )
    .unwrap();
    let evil = new_body(NewRecipe::Step {
        shape: step_shape_from_bytes(&out).unwrap(),
        rotation: DQuat::IDENTITY,
        offset: DVec3::new(1e9 + 5.0, 0.0, 0.0),
    });
    let mut d = Document::new();
    let keep = insert(&mut d, "Vorher", plugin_box(5.0, 5.0));
    let (n, next, marker, edits) = (d.features().len(), d.next_id(), d.marker(), d.edit_count());
    let ops = vec![
        insert_op(&d, "Gut", plugin_box(3.0, 3.0)),
        PluginBodyOp::Insert {
            id: FeatureId(next + 1),
            name: "Böse".into(),
            body: evil,
        },
    ];
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", ops));
    assert!(e.starts_with("invalid-recipe"), "{e}");
    assert_eq!(d.features().len(), n);
    assert_eq!(d.next_id(), next);
    assert_eq!(d.marker(), marker);
    assert_eq!(d.edit_count(), edits, "keine Änderung gezählt");
    assert!(d.step_shape(StepShapeId(1)).is_none());
    assert_eq!(status(&d, keep), FeatureStatus::Ok);
    // Die Formkennung ist wieder frei.
    let again = insert(
        &mut d,
        "Form",
        new_body(NewRecipe::Step {
            shape: step_shape_from_bytes(&step_bytes(1)).unwrap(),
            rotation: DQuat::IDENTITY,
            offset: DVec3::ZERO,
        }),
    );
    assert_eq!(
        d.feature(again).unwrap().kind.step_shape_ref(),
        Some(StepShapeId(1))
    );
    d.check_invariants().unwrap();
}

/// Ersetzen und Entfernen eines Körpers, den derselbe Schritt erst einfügt (Task 6: die Kennung
/// gilt ab `insert`).
#[test]
fn ersetzen_und_entfernen_im_selben_schritt() {
    let mut d = Document::new();
    let a = FeatureId(d.next_id());
    let b = FeatureId(d.next_id() + 1);
    let ops = vec![
        PluginBodyOp::Insert {
            id: a,
            name: "A".into(),
            body: plugin_box(10.0, 5.0),
        },
        PluginBodyOp::Insert {
            id: b,
            name: "B".into(),
            body: plugin_box(4.0, 4.0),
        },
        PluginBodyOp::Replace {
            id: a,
            name: "A2".into(),
            body: plugin_box(10.0, 8.0),
        },
        PluginBodyOp::Remove { id: b },
    ];
    d.apply_plugin_bodies("a", "Alpha", ops).unwrap();
    assert_eq!(d.feature(a).unwrap().name, "A2");
    assert!((doc_volume(&d, a) - 800.0).abs() < 1e-6);
    assert!(d.feature(b).is_none(), "im Schritt entfernt");
    // Zweimal entfernen bleibt unbekannt.
    let c = FeatureId(d.next_id());
    let ops = vec![
        PluginBodyOp::Insert {
            id: c,
            name: "C".into(),
            body: plugin_box(4.0, 4.0),
        },
        PluginBodyOp::Remove { id: c },
        PluginBodyOp::Remove { id: c },
    ];
    assert_eq!(
        refusal(d.apply_plugin_bodies("a", "Alpha", ops)),
        "unknown-body"
    );
    assert!(d.feature(c).is_none());
    d.check_invariants().unwrap();
}

/// Hülle und Volumen je Ersteller (Ruling 6): Quader 10 × 10 × 5; ein Netz ohne Volumen.
#[test]
fn huelle_und_volumen_je_ersteller() {
    let mut d = Document::new();
    let a = insert(&mut d, "Quader", plugin_box(10.0, 5.0));
    let e = d.creator_extent(a).unwrap();
    assert!((e.min - DVec3::ZERO).length() < 1e-9, "{e:?}");
    assert!(
        (e.max - DVec3::new(10.0, 10.0, 5.0)).length() < 1e-9,
        "{e:?}"
    );
    assert!((e.volume.unwrap() - 500.0).abs() < 1e-6, "{e:?}");
    let mesh = ExchangeMesh {
        positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
        indices: vec![0, 1, 2],
    };
    let n = insert(
        &mut d,
        "Netz",
        new_body(NewRecipe::Mesh {
            mesh: Arc::new(mesh),
            rotation: DQuat::IDENTITY,
            offset: DVec3::new(0.0, 0.0, 7.0),
        }),
    );
    let e = d.creator_extent(n).unwrap();
    assert_eq!(e.volume, None);
    assert!((e.max - DVec3::new(1.0, 2.0, 7.0)).length() < 1e-6, "{e:?}");
    assert!(d.creator_extent(FeatureId(999)).is_none());
}

/// Netz-Tetraeder (Kante 10) als Bauanleitung mit dem Versatz `offset`.
fn netz_bei(offset: DVec3) -> NewPluginBody {
    new_body(NewRecipe::Mesh {
        mesh: Arc::new(ExchangeMesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 10.0],
            ],
            indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        }),
        rotation: DQuat::IDENTITY,
        offset,
    })
}

/// Ruling 20: Der Nutzer verschiebt einen Plug-in-Netzkörper; seine Lage gilt statt der Lage
/// der Bauanleitung, auch nach einem `replace` des Plug-ins.
#[test]
fn netz_nutzerlage_gewinnt_und_bleibt_bei_replace() {
    use planora_exchange::MeshTransform;
    let mut d = Document::new();
    let id = insert(&mut d, "Netz", netz_bei(DVec3::new(0.0, 0.0, 5.0)));
    assert_eq!(d.plugin_body(id).unwrap().user_pose, None);
    let neu = MeshTransform {
        offset: DVec3::new(20.0, 0.0, 5.0),
        rotation: DQuat::from_rotation_z(0.5),
        scale: 1.0,
    };
    d.update(id, |k| {
        assert!(k.set_mesh_transform(neu));
    })
    .unwrap();
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    let b = d.plugin_body(id).unwrap();
    let pose = b.user_pose.expect("Nutzerlage gesetzt");
    assert_eq!(pose.offset, neu.offset);
    assert_eq!(pose.rotation, neu.rotation);
    // Die Bauanleitung bleibt, wie das Plug-in sie schrieb.
    assert!(
        matches!(b.recipe, PluginRecipe::Mesh { offset, .. } if offset.z == 5.0 && offset.x == 0.0)
    );
    // Wirksam (Anzeige, Hülle für `bodies()`) ist die Lage des Nutzers.
    assert_eq!(d.visible_meshes()[0].transform.offset, neu.offset);
    let e = d.creator_extent(id).unwrap();
    assert!(e.min.x > 10.0, "{e:?}");
    // `replace` mit neuer Lage der Bauanleitung: die Nutzerlage bleibt stehen.
    replace(&mut d, id, "Netz", netz_bei(DVec3::new(0.0, 0.0, 9.0)));
    let b = d.plugin_body(id).unwrap();
    assert_eq!(b.user_pose.map(|p| p.offset), Some(neu.offset));
    assert!(matches!(b.recipe, PluginRecipe::Mesh { offset, .. } if offset.z == 9.0));
    assert_eq!(d.visible_meshes()[0].transform.offset, neu.offset);
    // Ein `replace` mit einer anderen Art (kein Netz mehr) lässt die Nutzerlage fallen.
    replace(&mut d, id, "Quader", plugin_box(10.0, 4.0));
    assert_eq!(d.plugin_body(id).unwrap().user_pose, None);
}

/// Die Lage-Felder eines Plug-in-Netzkörpers sind Position x/y/z (kein Maßstab); andere
/// Plug-in-Körper haben keine.
#[test]
fn netz_plugin_koerper_hat_lagefelder_ohne_massstab() {
    use planora_feature::{FieldKey, field_keys, field_value, set_field_value};
    let mut d = Document::new();
    let id = insert(&mut d, "Netz", netz_bei(DVec3::new(1.0, 2.0, 3.0)));
    let quader = insert(&mut d, "Quader", plugin_box(10.0, 4.0));
    let kind = d.feature(id).unwrap().kind.clone();
    assert_eq!(
        field_keys(&kind),
        vec![FieldKey::X, FieldKey::Y, FieldKey::Z]
    );
    assert_eq!(field_value(&kind, FieldKey::Y), Some(2.0));
    assert_eq!(field_value(&kind, FieldKey::Massstab), None);
    assert!(field_keys(&d.feature(quader).unwrap().kind).is_empty());
    d.update(id, |k| {
        assert!(set_field_value(k, FieldKey::X, 7.0));
        assert!(!set_field_value(k, FieldKey::Massstab, 2.0));
    })
    .unwrap();
    let pose = d.plugin_body(id).unwrap().user_pose.unwrap();
    assert_eq!(pose.offset, DVec3::new(7.0, 2.0, 3.0));
    assert_eq!(pose.rotation, DQuat::IDENTITY);
}

// Restpunkte Task 14: Summengrenze der Plug-in-Netze, Bauen und Neuberechnen je Schritt

use planora_feature::plugin_codes;
use planora_feature::{
    MAX_DOCUMENT_PLUGIN_MESH_BYTES, document_mesh_limit, limit_document_mesh_for_tests,
    probe_recipe, recipe_builds, recompute_runs,
};

/// Bytes des Tetraeders von [`netz_bei`] (4 Punkte à 12, 12 Indizes à 4).
const TETRA_BYTES: usize = 4 * 12 + 12 * 4;

fn mesh_insert(d: &Document, offset: f64) -> PluginBodyOp {
    insert_op(d, "Netz", netz_bei(DVec3::new(offset, 0.0, 0.0)))
}

fn feature_count(d: &Document) -> usize {
    d.plugin_bodies().len()
}

/// Die Summe der Netzbytes aller Plug-in-Körper begrenzt `insert` und `replace`: genau auf der
/// Grenze geht, ein Byte darüber nicht; abgelehnt wird mit `step-too-large`, das Dokument bleibt
/// unverändert; Körper ohne Netz zählen nicht; kleiner werden darf es immer.
#[test]
fn document_mesh_sum_limit() {
    assert_eq!(MAX_DOCUMENT_PLUGIN_MESH_BYTES, 1 << 30);
    assert_eq!(document_mesh_limit(), MAX_DOCUMENT_PLUGIN_MESH_BYTES);
    let guard = limit_document_mesh_for_tests(3 * TETRA_BYTES);
    assert_eq!(document_mesh_limit(), 3 * TETRA_BYTES);
    let mut d = Document::new();
    // Zwei Netze in einem Schritt und ein drittes im nächsten: genau auf der Grenze.
    let a = FeatureId(d.next_id());
    let ops = vec![
        mesh_insert(&d, 0.0),
        PluginBodyOp::Insert {
            id: FeatureId(a.0 + 1),
            name: "Netz 2".into(),
            body: netz_bei(DVec3::new(20.0, 0.0, 0.0)),
        },
    ];
    d.apply_plugin_bodies("a", "Alpha", ops).unwrap();
    let c = insert(&mut d, "Netz 3", netz_bei(DVec3::new(40.0, 0.0, 0.0)));
    assert_eq!(
        d.plugin_mesh_table().values().sum::<usize>(),
        3 * TETRA_BYTES
    );
    // Ein Körper ohne Netz zählt nicht.
    insert(&mut d, "Quader", plugin_box(10.0, 4.0));
    // Ein viertes Netz sprengt die Summe: abgelehnt, nichts bleibt zurück.
    let (n, next) = (d.edit_count(), d.next_id());
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![mesh_insert(&d, 60.0)]));
    assert!(
        e.starts_with(&format!("{}: ", plugin_codes::STEP_TOO_LARGE)),
        "{e}"
    );
    assert!(e.contains("Dokument") || e.contains("document"), "{e}");
    assert_eq!(
        (d.edit_count(), d.next_id(), feature_count(&d)),
        (n, next, 4)
    );
    // Auch als Teil eines größeren Schritts: alles oder nichts.
    let ops = vec![
        insert_op(&d, "Noch ein Quader", plugin_box(5.0, 5.0)),
        PluginBodyOp::Insert {
            id: FeatureId(d.next_id() + 1),
            name: "Netz 4".into(),
            body: netz_bei(DVec3::new(60.0, 0.0, 0.0)),
        },
    ];
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", ops));
    assert!(e.starts_with("step-too-large: "), "{e}");
    assert_eq!(
        (d.edit_count(), d.next_id(), feature_count(&d)),
        (n, next, 4)
    );
    // `replace` mit einem größeren Netz wüchse über die Grenze; mit gleich großem geht es.
    let mut bigger = netz_bei(DVec3::new(40.0, 0.0, 0.0));
    if let NewRecipe::Mesh { mesh, .. } = &mut bigger.recipe {
        let mut m = (**mesh).clone();
        m.positions.push([5.0, 5.0, 5.0]);
        *mesh = Arc::new(m);
    }
    let e = refusal(d.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![PluginBodyOp::Replace {
            id: c,
            name: "Größer".into(),
            body: bigger,
        }],
    ));
    assert!(e.starts_with("step-too-large: "), "{e}");
    replace(&mut d, c, "Gleich", netz_bei(DVec3::new(41.0, 0.0, 0.0)));
    // Ein Netz wird zum Quader: die Summe sinkt, danach passt ein neues Netz wieder hinein.
    replace(&mut d, c, "Quader", plugin_box(3.0, 3.0));
    insert(&mut d, "Netz 4", netz_bei(DVec3::new(60.0, 0.0, 0.0)));
    assert_eq!(
        d.plugin_mesh_table().values().sum::<usize>(),
        3 * TETRA_BYTES
    );
    // Ein Byte weniger Grenze: das dritte Netz passt nicht mehr.
    drop(guard);
    let _g = limit_document_mesh_for_tests(3 * TETRA_BYTES - 1);
    let mut d = Document::new();
    insert(&mut d, "Netz 1", netz_bei(DVec3::ZERO));
    insert(&mut d, "Netz 2", netz_bei(DVec3::new(20.0, 0.0, 0.0)));
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![mesh_insert(&d, 40.0)]));
    assert!(e.starts_with("step-too-large: "), "{e}");
}

/// Ein Dokument, das schon über der Grenze liegt (etwa aus einer Datei oder nach einem
/// Rückgängig), lädt und rechnet weiter; nur Wachsen ist verboten: Entfernen, gleich großes oder
/// kleineres Ersetzen und Körper ohne Netz gehen, ein weiteres Netz nicht.
#[test]
fn existing_document_over_limit_still_loads() {
    let mut d = Document::new();
    let ids: Vec<FeatureId> = (0..3)
        .map(|i| {
            insert(
                &mut d,
                "Netz",
                netz_bei(DVec3::new(20.0 * i as f64, 0.0, 0.0)),
            )
        })
        .collect();
    let image = d.snapshot();
    // Jetzt gilt eine kleinere Grenze als der Bestand.
    let _g = limit_document_mesh_for_tests(TETRA_BYTES);
    let mut loaded = Document::new();
    loaded.restore(image).unwrap();
    assert_eq!(feature_count(&loaded), 3);
    assert!(
        loaded
            .plugin_bodies()
            .iter()
            .all(|(id, _)| status(&loaded, *id) == FeatureStatus::Ok)
    );
    // Wachsen geht nicht, auch nicht um ein Netz.
    let e = refusal(loaded.apply_plugin_bodies("a", "Alpha", vec![mesh_insert(&loaded, 99.0)]));
    assert!(e.starts_with("step-too-large: "), "{e}");
    // Ohne Netz, gleich groß oder kleiner geht es.
    insert(&mut loaded, "Quader", plugin_box(10.0, 4.0));
    replace(
        &mut loaded,
        ids[0],
        "Gleich",
        netz_bei(DVec3::new(1.0, 0.0, 0.0)),
    );
    replace(&mut loaded, ids[1], "Quader", plugin_box(5.0, 5.0));
    loaded
        .apply_plugin_bodies("a", "Alpha", vec![PluginBodyOp::Remove { id: ids[2] }])
        .unwrap();
    assert_eq!(loaded.plugin_mesh_table().len(), 1);
    // Jetzt liegt der Bestand genau auf der Grenze: ein weiteres Netz bleibt abgelehnt.
    assert_eq!(
        loaded.plugin_mesh_table().values().sum::<usize>(),
        TETRA_BYTES
    );
    let e = refusal(loaded.apply_plugin_bodies("a", "Alpha", vec![mesh_insert(&loaded, 7.0)]));
    assert!(e.starts_with("step-too-large: "), "{e}");
}

/// Der Host meldet für das Budget eines Schritts dieselbe Kennung `step-too-large` wie das
/// Dokument für die Summengrenze (keine neue Kennung).
#[test]
fn mesh_sum_refusal_uses_the_existing_code() {
    assert_eq!(plugin_codes::STEP_TOO_LARGE, "step-too-large");
    assert!(plugin_codes::BODY_CODES.contains(&"step-too-large"));
}

/// Jede Bauanleitung wird je Schritt einmal gebaut: mit Probe des Schreibers (die Probe ist der
/// eine Bau) und ohne (die Prüfung ist der eine Bau); Prüfung, Probe und Neuberechnung bauen sie
/// nicht je einmal. Das Ergebnis ist dasselbe wie beim Bauen mit der Herkunft des Features.
#[test]
fn recipe_built_once_per_insert() {
    // Ohne Probe.
    let mut d = Document::new();
    let before = recipe_builds();
    let id = insert(&mut d, "Ohne Probe", plugin_box(10.0, 4.0));
    assert_eq!(recipe_builds() - before, 1, "ohne Probe: ein Bau");
    // Mit Probe des Schreibers: die Probe ist der einzige Bau.
    let before = recipe_builds();
    let body = plugin_box(10.0, 4.0);
    let probe = probe_recipe(&body.recipe, None).unwrap();
    let id2 = insert(&mut d, "Mit Probe", body.probed(probe));
    assert_eq!(recipe_builds() - before, 1, "mit Probe: ein Bau");
    // Ersetzen baut ebenfalls einmal.
    let before = recipe_builds();
    replace(&mut d, id, "Anders", plugin_box(6.0, 3.0));
    assert_eq!(recipe_builds() - before, 1, "replace: ein Bau");
    // Gleiches Ergebnis wie der alte Weg (Bau mit der Herkunft des Features).
    for (fid, side, depth) in [(id2, 10.0, 4.0), (id, 6.0, 3.0)] {
        let got = d.body(first(fid)).unwrap();
        let want = built(&plugin_box(side, depth).recipe, fid.0);
        assert_eq!(tag_origins(got), BTreeSet::from([fid.0]));
        assert_eq!(tag_origins(got), tag_origins(&want));
        assert!((volume(got) - volume(&want)).abs() < 1e-9);
        assert_eq!(got.faces.len(), want.faces.len());
        assert_eq!(roles(got), roles(&want));
        assert_eq!(z_range(got), z_range(&want));
    }
    // Was die Probe ablehnt, lehnt das Dokument gleich ab: gleiche Kennung, gleicher Text.
    let bad = extrude(plain(10.0), 0.0, ExtrudeDirection::OneSide);
    let from_probe = match probe_recipe(&bad, None) {
        Err(RecipeError::Invalid(m)) => m,
        _ => panic!("Dicke 0 muss abgelehnt werden"),
    };
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![insert_op(&d, "Bad", new_body(bad))]));
    assert_eq!(e, format!("invalid-recipe: {from_probe}"));
}

/// Mehrere Änderungen eines Schritts rechnen das Dokument einmal neu und liefern dasselbe wie
/// ein Schritt je Änderung (gleiche Stati, Körper, Kennungen).
#[test]
fn batched_step_equals_one_step_per_op() {
    let size = |i: usize| (5.0 + i as f64, 2.0 + i as f64);
    let mut one = Document::new();
    let first_id = one.next_id();
    let ops: Vec<_> = (0..6)
        .map(|i| PluginBodyOp::Insert {
            id: FeatureId(first_id + i as u64),
            name: format!("Q{i}"),
            body: plugin_box(size(i).0, size(i).1),
        })
        .collect();
    let before = recompute_runs();
    one.apply_plugin_bodies("a", "Alpha", ops).unwrap();
    assert_eq!(
        recompute_runs() - before,
        1,
        "ein Schritt, eine Neuberechnung"
    );
    let mut many = Document::new();
    for i in 0..6 {
        let op = PluginBodyOp::Insert {
            id: FeatureId(many.next_id()),
            name: format!("Q{i}"),
            body: plugin_box(size(i).0, size(i).1),
        };
        many.apply_plugin_bodies("a", "Alpha", vec![op]).unwrap();
    }
    let ids = |d: &Document| {
        d.plugin_bodies()
            .iter()
            .map(|(i, _)| *i)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&one), ids(&many));
    for id in ids(&one) {
        assert_eq!(status(&one, id), status(&many, id));
        assert_eq!(
            one.feature(id).unwrap().name,
            many.feature(id).unwrap().name
        );
        let (a, b) = (one.body(first(id)).unwrap(), many.body(first(id)).unwrap());
        assert!((volume(a) - volume(b)).abs() < 1e-9);
        assert_eq!(tag_origins(a), tag_origins(b));
    }
    // Ersetzen und Entfernen im selben Schritt: ebenfalls eine Neuberechnung.
    let target = ids(&one);
    let before = recompute_runs();
    one.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![
            PluginBodyOp::Replace {
                id: target[0],
                name: "Neu".into(),
                body: plugin_box(9.0, 9.0),
            },
            PluginBodyOp::Remove { id: target[1] },
            PluginBodyOp::Remove { id: target[2] },
        ],
    )
    .unwrap();
    assert_eq!(recompute_runs() - before, 1);
    assert_eq!(status(&one, target[0]), FeatureStatus::Ok);
    assert_eq!(one.plugin_bodies().len(), 4);
}

/// 100 Einfügungen in einem Schritt: eine Neuberechnung (der Messtest mit 1000 Körpern steht in
/// `plugin_publish_perf` der App).
#[test]
fn hundred_inserts_one_recompute() {
    let mut d = Document::new();
    let first_id = d.next_id();
    let ops: Vec<_> = (0..100)
        .map(|i| PluginBodyOp::Insert {
            id: FeatureId(first_id + i),
            name: format!("K{i}"),
            body: plugin_box(5.0, 2.0),
        })
        .collect();
    let before = recompute_runs();
    d.apply_plugin_bodies("a", "Alpha", ops).unwrap();
    assert_eq!(recompute_runs() - before, 1);
    assert_eq!(d.plugin_bodies().len(), 100);
}

/// Auch Drehen und STEP-Form gehen mit einem Bau durch Prüfung und Neuberechnung; der STEP-Text
/// wird dabei nur einmal gelesen (die Form kommt mit gebautem Körper aus `step_shape_from_bytes`)
/// und das Ergebnis gleicht dem Bau mit der Herkunft des Features.
#[test]
fn revolve_and_step_built_once() {
    let mut d = Document::new();
    let revolve_body = new_body(revolve(plain(5.0), AXIS, 360.0));
    let (builds, reads) = (recipe_builds(), planora_feature::step_builds());
    let r = insert(&mut d, "Dreh", revolve_body);
    assert_eq!(recipe_builds() - builds, 1, "Drehen: ein Bau");
    let want = built(&revolve(plain(5.0), AXIS, 360.0), r.0);
    let got = d.body(first(r)).unwrap();
    assert!((volume(got) - volume(&want)).abs() < 1e-9);
    assert_eq!(tag_origins(got), BTreeSet::from([r.0]));
    // STEP-Form, einmal gelesen und mit Probe des Schreibers angelegt.
    let recipe = NewRecipe::Step {
        shape: step_shape_from_bytes(&step_bytes(1)).unwrap(),
        rotation: DQuat::IDENTITY,
        offset: DVec3::new(30.0, 0.0, 0.0),
    };
    let builds = recipe_builds();
    let probe = probe_recipe(&recipe, None).unwrap();
    let s = insert(&mut d, "Form", new_body(recipe.clone()).probed(probe));
    assert_eq!(recipe_builds() - builds, 1, "STEP: ein Bau");
    assert_eq!(
        planora_feature::step_builds(),
        reads,
        "Text nur einmal gelesen"
    );
    let want = built(&recipe, s.0);
    let got = d.body(first(s)).unwrap();
    assert!((volume(got) - volume(&want)).abs() < 1e-6);
    assert_eq!(tag_origins(got), BTreeSet::from([s.0]));
    assert_eq!(status(&d, s), FeatureStatus::Ok);
}

/// Zeitleiste Task 4: Plug-in-Körper verbrauchen nichts (`consumed_bodies` leer). Mehrere Körper
/// eines Schritts, am Marker vor einem Verbraucher eingefügt, hängen nichts um: Bezug und Version
/// des Verbrauchers bleiben, der Schritt rechnet einmal neu.
#[test]
fn plugin_koerper_am_marker_haengen_nichts_um() {
    let mut d = Document::new();
    let a = insert(&mut d, "Basis", plugin_box(5.0, 5.0));
    let m = d
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: first(a),
                delta: DVec3::X,
            },
        )
        .unwrap();
    d.set_marker(1).unwrap();
    let (vm, km) = (
        d.feature(m).unwrap().version(),
        d.feature(m).unwrap().kind.clone(),
    );
    let next = d.next_id();
    let runs = recompute_runs();
    d.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![
            PluginBodyOp::Insert {
                id: FeatureId(next),
                name: "Eins".into(),
                body: plugin_box(3.0, 3.0),
            },
            PluginBodyOp::Insert {
                id: FeatureId(next + 1),
                name: "Zwei".into(),
                body: plugin_box(2.0, 2.0),
            },
        ],
    )
    .unwrap();
    assert_eq!(recompute_runs(), runs + 1, "ein Schritt rechnet einmal");
    assert_eq!(d.marker(), 3);
    assert_eq!(d.feature(m).unwrap().version(), vm, "nicht umgehängt");
    assert_eq!(d.feature(m).unwrap().kind, km);
    assert_eq!(status(&d, FeatureId(next)), FeatureStatus::Ok);
    assert_eq!(status(&d, FeatureId(next + 1)), FeatureStatus::Ok);
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    d.check_invariants().unwrap();
}

/// Ein Körper aus mehreren Volumen (Kante an Kante oder getrennt) wird als STEP je Volumen ein
/// `MANIFOLD_SOLID_BREP`; der Import macht daraus wie Fusion mehrere Körper, also ist er als
/// Plug-in-Form ungültig (Anzahl 2 im Grund).
#[test]
fn step_bytes_mit_mehreren_volumen_sind_ungueltig() {
    let k = kernel();
    let cube = |at: DVec3| {
        let b = k.make_box(DVec3::splat(10.0)).unwrap();
        k.transform(&b, &DMat4::from_translation(at)).unwrap()
    };
    for (label, at) in [
        ("Kante an Kante", DVec3::new(10.0, 10.0, 0.0)),
        ("getrennt", DVec3::new(30.0, 0.0, 0.0)),
    ] {
        let s = k
            .boolean(&cube(DVec3::ZERO), &cube(at), planora_kernel::BoolOp::Union)
            .unwrap();
        let mut out = Vec::new();
        write_step(
            &[StepBody {
                name: "Zwei".into(),
                solid: &s,
            }],
            &StepOptions::new("t.step"),
            &mut out,
            &planora_exchange::Progress::new(),
        )
        .unwrap();
        match step_shape_from_bytes(&out) {
            Err(RecipeError::Invalid(m)) => assert!(m.contains('2'), "{label}: {m}"),
            Err(other) => panic!("{label}: {other:?}"),
            Ok(_) => panic!("{label}: angenommen"),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// TP 5c Task 5: Anleger folgt Extrusionen mit Operation

/// Plug-in-Körper P (Würfel 10 am Ursprung), dahinter eine Extrusion eines Rechtecks
/// (x0, y0)…(x1, y1) von z = −5 um `height` mit Operation `op` und fester Liste [P].
fn plugin_body_and_extrusion(
    rect: (f64, f64, f64, f64),
    height: f64,
    op: planora_feature::BodyOp,
) -> (Document, FeatureId, FeatureId) {
    use planora_feature::{ExtrudeOptions, ExtrudeStart, Participants, StandardPlane};
    let mut d = Document::new();
    let p = insert(&mut d, "Quader", plugin_box(10.0, 10.0));
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(rect.0, rect.1), DVec2::new(rect.2, rect.3))
        .unwrap();
    let refs = sk.profiles().refs;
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
                height,
                taper: 0.0,
                options: Some(Box::new(ExtrudeOptions {
                    start: ExtrudeStart::Offset(-5.0),
                    op,
                    participants: Participants::Fixed(vec![first(p)]),
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    (d, p, e)
}

#[test]
fn body_creator_follows_a_joining_extrusion_to_the_plugin_body() {
    let (d, p, e) =
        plugin_body_and_extrusion((5.0, 0.0, 15.0, 10.0), 10.0, planora_feature::BodyOp::Join);
    assert_eq!(d.body_creator(first(e)), p);
    assert_eq!(d.bodies_of_creator(p), vec![first(e)]);
}

#[test]
fn body_creator_of_a_split_piece_is_the_combining_feature() {
    // Ein Schlitz quer durch P teilt ihn in zwei Stücke: das erste bleibt Ps Platz, das zweite
    // ist ein neuer Körper der Extrusion.
    let (d, p, e) =
        plugin_body_and_extrusion((4.0, -5.0, 6.0, 15.0), 20.0, planora_feature::BodyOp::Cut);
    let piece = BodyRef {
        feature: e,
        index: 1,
    };
    assert!(d.body(piece).is_some(), "zwei Stücke");
    assert_eq!(d.body_creator(first(e)), p);
    assert_eq!(d.body_creator(piece), e);
    assert_eq!(d.bodies_of_creator(p), vec![first(e)]);
    assert_eq!(d.bodies_of_creator(e), vec![piece]);
}
