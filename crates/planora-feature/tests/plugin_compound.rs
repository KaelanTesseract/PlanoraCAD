//! Verbund-Körper im Dokument (Plug-in-Schnittstelle 1.1, Task 7): Bau über `build_recipe`,
//! Fehlertexte mit Schritt, Grenzen vor dem Bau und die Pflichttests A4 (Spec „Rollen“).

use planora_compound::{
    BlendStep, CompoundRecipe, Copies, Direction, EdgePick, FaceKind, FacePick, Shape, ShapeStep,
    Step, StepOp, cancel_after_steps_for_tests,
};
use planora_feature::plugin_bodies::{
    ExtrudeDirection, NewPluginBody, NewRecipe, PluginBodyOp, PluginRecipe, RecipeError,
    build_recipe,
};
use planora_feature::{
    BodyRef, Document, FaceRef, FeatureId, FeatureKind, FeatureStatus, MAX_PROFILE_POINTS,
    ProfileSel, SketchFeature, SketchPlane,
};
use planora_kernel::{AnalyticKernel, BoolOp, Profile, ProfileLoop, Segment, Solid};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::Sketch;
use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

// ---- Hilfen ---------------------------------------------------------------------------------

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

fn roles(s: &Solid) -> BTreeSet<String> {
    s.faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1)),
        holes: vec![],
    }
}

fn circle(cx: f64, cy: f64, r: f64) -> Profile {
    Profile {
        outer: ProfileLoop::circle(DVec2::new(cx, cy), r),
        holes: vec![],
    }
}

fn at_z(z: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, 0.0, z),
        ..Frame::WORLD
    }
}

fn extrude(key: &str, op: StepOp, frame: Frame, profile: Profile, depth: f64) -> ShapeStep {
    ShapeStep {
        key: key.into(),
        op,
        shape: Shape::Extrude {
            frame,
            profile,
            depth,
            direction: Direction::OneSide,
            taper_deg: 0.0,
        },
        copies: Copies::Once,
    }
}

fn pick(key: &str, face: FaceKind) -> FacePick {
    FacePick {
        key: key.into(),
        instance: None,
        face,
    }
}

/// Behälter-artiger Verbund: Korpus `n × m` (42 mm Raster) der Höhe `hoehe`, Innenraum von oben
/// ausgeschnitten (Rand 10 mm, Boden 5 mm), auf Wunsch vier Magnetlöcher von unten und eine Fase
/// 1 mm an den oberen Außenkanten.
fn behaelter(n: u32, m: u32, hoehe: f64, mit_magneten: bool) -> CompoundRecipe {
    let (w, l) = (42.0 * f64::from(n), 42.0 * f64::from(m));
    let mut steps = vec![Step::Shape(extrude(
        "korpus",
        StepOp::New,
        Frame::WORLD,
        rect(0.0, 0.0, w, l),
        hoehe,
    ))];
    let mut innen = extrude(
        "innen",
        StepOp::Cut,
        at_z(hoehe),
        rect(10.0, 10.0, w - 10.0, l - 10.0),
        hoehe - 5.0,
    );
    if let Shape::Extrude { direction, .. } = &mut innen.shape {
        *direction = Direction::Reverse;
    }
    steps.push(Step::Shape(innen));
    if mit_magneten {
        let mut magnete = extrude(
            "magnete",
            StepOp::Cut,
            Frame::WORLD,
            circle(5.0, 5.0, 3.0),
            2.4,
        );
        magnete.copies = Copies::Grid {
            count1: 2,
            count2: 2,
            step1: w - 10.0,
            step2: l - 10.0,
        };
        steps.push(Step::Shape(magnete));
    }
    steps.push(Step::Chamfer(BlendStep {
        key: "fase".into(),
        edges: vec![EdgePick {
            a: pick("korpus", FaceKind::Top),
            b: pick("korpus", FaceKind::AllSides),
        }],
        size: 1.0,
    }));
    CompoundRecipe { steps }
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

fn compound_body(r: CompoundRecipe) -> NewPluginBody {
    new_body(NewRecipe::Compound(r))
}

fn box_body(side: f64, depth: f64) -> NewPluginBody {
    new_body(NewRecipe::Extrude {
        frame: Frame::WORLD,
        profile: rect(0.0, 0.0, side, side),
        depth,
        direction: ExtrudeDirection::OneSide,
    })
}

fn first(id: FeatureId) -> BodyRef {
    BodyRef {
        feature: id,
        index: 0,
    }
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

/// Status Ok und keine Warnung.
fn assert_clean(d: &Document, ids: &[FeatureId]) {
    for &id in ids {
        let f = d.feature(id).unwrap();
        assert_eq!(f.status, FeatureStatus::Ok, "{id:?}: {:?}", f.status);
        assert!(f.warning().is_none(), "{id:?}: {:?}", f.warning());
    }
}

fn insert_op(d: &Document, name: &str, body: NewPluginBody) -> PluginBodyOp {
    PluginBodyOp::Insert {
        id: FeatureId(d.next_id()),
        name: name.into(),
        body,
    }
}

fn insert(d: &mut Document, name: &str, body: NewPluginBody) -> FeatureId {
    let id = FeatureId(d.next_id());
    let op = insert_op(d, name, body);
    d.apply_plugin_bodies("a", "Alpha", vec![op]).unwrap();
    id
}

fn replace(d: &mut Document, id: FeatureId, body: NewPluginBody) {
    d.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![PluginBodyOp::Replace {
            id,
            name: "Behälter".into(),
            body,
        }],
    )
    .unwrap();
}

fn body_volume(d: &Document, id: FeatureId) -> f64 {
    volume(d.body(first(id)).unwrap())
}

fn face_ref(d: &Document, id: FeatureId, role: &str) -> FaceRef {
    let s = d.body(first(id)).unwrap();
    let (face, _) = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == role))
        .unwrap_or_else(|| panic!("Fläche {role} fehlt: {:?}", roles(s)));
    FaceRef::from_face(s, face, &Tolerance::default()).unwrap()
}

/// Radius der Tasche im Rand.
const TASCHE_R: f64 = 1.0;
/// Tiefe der Tasche.
const TASCHE_TIEFE: f64 = 5.0;

/// Skizze mit Kreis auf `korpus/Deckel` (im Rand bei (5, 5)), Extrusion 5 mm, um 5 mm nach unten
/// geschoben und vom Körper abgezogen: Extrudieren-Ausschneiden 5 mm tief. Liefert die Kennungen
/// von Skizze, Extrusion, Verschiebung und Ausschnitt.
fn tasche(d: &mut Document, p: FeatureId) -> [FeatureId; 4] {
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let c = sk.add_point(5.0, 5.0).unwrap();
    sk.add_circle(c, TASCHE_R).unwrap();
    let face = face_ref(d, p, "korpus/Deckel");
    let s = d
        .add_feature(
            "Skizze",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnFace(face),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Tasche",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Index(0),
                height: TASCHE_TIEFE,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let m = d
        .add_feature(
            "Tasche senken",
            FeatureKind::Move {
                body: first(e),
                delta: DVec3::new(0.0, 0.0, -TASCHE_TIEFE),
            },
        )
        .unwrap();
    let c = d
        .add_feature(
            "Ausschneiden",
            FeatureKind::Boolean {
                target: first(p),
                tool: first(m),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    [s, e, m, c]
}

fn tasche_volumen() -> f64 {
    PI * TASCHE_R * TASCHE_R * TASCHE_TIEFE
}

/// Der Ausschnitt nimmt genau die Tasche aus dem Körper `p`.
fn assert_tasche(d: &Document, p: FeatureId, c: FeatureId) {
    let ohne = body_volume(d, p);
    let mit = body_volume(d, c);
    assert!(
        (ohne - mit - tasche_volumen()).abs() < 0.5,
        "ohne {ohne}, mit {mit}, Tasche {}",
        tasche_volumen()
    );
}

fn refusal(r: Result<(), planora_feature::FeatureError>) -> String {
    r.expect_err("erwartet eine Ablehnung").to_string()
}

fn invalid(r: Result<Option<Solid>, RecipeError>) -> String {
    match r {
        Err(RecipeError::Invalid(m)) => m,
        other => panic!("erwartet Invalid, bekam {:?}", other.map(|_| ())),
    }
}

// ---- Pflichttests A4 --------------------------------------------------------------------------

#[test]
fn tasche_ueberlebt_masswechsel() {
    let mut d = Document::new();
    let p = insert(
        &mut d,
        "Behälter",
        compound_body(behaelter(1, 1, 20.0, true)),
    );
    let ids = tasche(&mut d, p);
    assert_clean(&d, &[&[p][..], &ids[..]].concat());
    assert_tasche(&d, p, ids[3]);
    let deckel_vorher = d.sketch_of(ids[0]).unwrap().frame().origin;
    assert!((deckel_vorher.z - 20.0).abs() < 1e-9, "{deckel_vorher:?}");

    // Größerer Korpus (2 × 1) und andere Höhe.
    replace(&mut d, p, compound_body(behaelter(2, 1, 30.0, true)));
    assert_clean(&d, &[&[p][..], &ids[..]].concat());
    // Die Skizze folgt dem Deckel auf die neue Höhe, die Tasche ist da.
    let deckel = d.sketch_of(ids[0]).unwrap().frame().origin;
    assert!((deckel.z - 30.0).abs() < 1e-9, "{deckel:?}");
    assert_tasche(&d, p, ids[3]);
    d.check_invariants().unwrap();
}

#[test]
fn wegfall_verschiebt_nichts() {
    let mut d = Document::new();
    let p = insert(
        &mut d,
        "Behälter",
        compound_body(behaelter(1, 1, 20.0, true)),
    );
    let ids = tasche(&mut d, p);
    assert_clean(&d, &[&[p][..], &ids[..]].concat());
    let vorher = roles(d.body(first(p)).unwrap());
    assert!(
        vorher.iter().any(|r| r.starts_with("magnete#")),
        "{vorher:?}"
    );

    replace(&mut d, p, compound_body(behaelter(1, 1, 20.0, false)));
    assert_clean(&d, &[&[p][..], &ids[..]].concat());
    // Die Skizze steht weiter auf dem Deckel, der Bezug ist aufgelöst.
    let sketch = d.feature(ids[0]).unwrap();
    let FeatureKind::Sketch(sf) = &sketch.kind else {
        panic!("keine Skizze")
    };
    assert!(matches!(sf.plane, SketchPlane::OnFace(_)));
    assert!((d.sketch_of(ids[0]).unwrap().frame().origin.z - 20.0).abs() < 1e-9);
    assert_tasche(&d, p, ids[3]);
    // Die Rollen der übrigen Schritte bleiben dieselben.
    let nachher = roles(d.body(first(p)).unwrap());
    let ohne_magnete: BTreeSet<String> = vorher
        .into_iter()
        .filter(|r| !r.starts_with("magnete"))
        .collect();
    assert_eq!(nachher, ohne_magnete);
    d.check_invariants().unwrap();
}

#[test]
fn kombinieren_nach_replace() {
    let mut d = Document::new();
    let p = insert(
        &mut d,
        "Behälter",
        compound_body(behaelter(1, 1, 20.0, true)),
    );
    // Werkzeug: Quader 10 × 10 × 10 an der Ecke, oben aus dem Körper ragend.
    let t = d
        .add_feature(
            "Werkzeug",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: DVec3::new(-5.0, -5.0, 15.0),
            },
        )
        .unwrap();
    let c = d
        .add_feature(
            "Kombinieren",
            FeatureKind::Boolean {
                target: first(p),
                tool: first(t),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    assert_clean(&d, &[p, t, c]);
    let vorher = body_volume(&d, c);
    assert!(vorher < body_volume(&d, p));

    replace(&mut d, p, compound_body(behaelter(2, 2, 30.0, true)));
    assert_clean(&d, &[p, t, c]);
    let (ohne, mit) = (body_volume(&d, p), body_volume(&d, c));
    assert!(mit < ohne - 1.0, "ohne {ohne}, mit {mit}");
    assert!(mit > vorher, "der größere Körper bleibt größer");
    d.check_invariants().unwrap();
}

#[test]
fn replace_wechselt_rezeptart() {
    let mut d = Document::new();
    let p = insert(&mut d, "Körper", box_body(40.0, 20.0));
    let t = d
        .add_feature(
            "Werkzeug",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: DVec3::new(-5.0, -5.0, 15.0),
            },
        )
        .unwrap();
    let c = d
        .add_feature(
            "Kombinieren",
            FeatureKind::Boolean {
                target: first(p),
                tool: first(t),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    assert_clean(&d, &[p, t, c]);
    assert!(matches!(
        d.plugin_body(p).unwrap().recipe,
        PluginRecipe::Extrude { .. }
    ));

    replace(&mut d, p, compound_body(behaelter(1, 1, 20.0, true)));
    assert!(matches!(
        d.plugin_body(p).unwrap().recipe,
        PluginRecipe::Compound(_)
    ));
    assert_clean(&d, &[p, t, c]);
    assert!(body_volume(&d, c) < body_volume(&d, p));

    replace(&mut d, p, box_body(40.0, 20.0));
    assert!(matches!(
        d.plugin_body(p).unwrap().recipe,
        PluginRecipe::Extrude { .. }
    ));
    assert_clean(&d, &[p, t, c]);
    // Quader 40 × 40 × 20 ohne die Ecke 5 × 5 × 5.
    assert!((body_volume(&d, c) - (32000.0 - 125.0)).abs() < 0.5);
    assert_eq!(d.plugin_bodies().len(), 1);
    d.check_invariants().unwrap();
}

#[test]
fn fehlertext_nennt_schritt() {
    let mut r = behaelter(1, 1, 20.0, false);
    // Platz 3: ein zweites `new`.
    r.steps.insert(
        2,
        Step::Shape(extrude(
            "zweiter",
            StepOp::New,
            Frame::WORLD,
            rect(0.0, 0.0, 5.0, 5.0),
            5.0,
        )),
    );
    let mut d = Document::new();
    let op = insert_op(&d, "Behälter", compound_body(r.clone()));
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", vec![op]));
    assert!(e.starts_with("invalid-recipe: Schritt 3 ("), "{e}");
    assert_eq!(
        e,
        "invalid-recipe: Schritt 3 (zweiter): Nur der erste Schritt darf „new“ sein."
    );
    // Dieselbe Meldung beim direkten Bau.
    let m = invalid(build_recipe(
        &AnalyticKernel::default(),
        &NewRecipe::Compound(r),
        0,
        None,
    ));
    assert!(m.starts_with("Schritt 3 ("), "{m}");
}

#[test]
fn abbruch_hinterlaesst_nichts() {
    let mut d = Document::new();
    let keep = insert(&mut d, "Vorher", box_body(5.0, 5.0));
    let (n, next, marker, edits) = (d.features().len(), d.next_id(), d.marker(), d.edit_count());
    // Gültige Aufbauprüfung, aber der Ausschnitt trennt den Körper in zwei Teile.
    let zerfaellt = CompoundRecipe {
        steps: vec![
            Step::Shape(extrude(
                "block",
                StepOp::New,
                Frame::WORLD,
                rect(0.0, 0.0, 30.0, 10.0),
                10.0,
            )),
            Step::Shape(extrude(
                "schlitz",
                StepOp::Cut,
                at_z(-1.0),
                rect(10.0, -1.0, 20.0, 11.0),
                12.0,
            )),
        ],
    };
    let ops = vec![
        insert_op(&d, "Gut", box_body(3.0, 3.0)),
        PluginBodyOp::Insert {
            id: FeatureId(next + 1),
            name: "Zerfällt".into(),
            body: compound_body(zerfaellt),
        },
    ];
    let e = refusal(d.apply_plugin_bodies("a", "Alpha", ops));
    assert!(
        e.starts_with("invalid-recipe: Schritt 2 (schlitz): "),
        "{e}"
    );
    assert_eq!(d.features().len(), n);
    assert_eq!(d.next_id(), next);
    assert_eq!(d.marker(), marker);
    assert_eq!(d.edit_count(), edits, "keine Änderung gezählt");
    assert_eq!(status(&d, keep), FeatureStatus::Ok);
    d.check_invariants().unwrap();
}

// ---- Abbrechen (Task 13) ---------------------------------------------------------------------

/// Bricht `apply_plugin_bodies` ab, sobald der erste Schritt eines Verbunds gebaut ist (wie ein
/// Nutzer, der dann „Abbrechen“ drückt).
fn apply_abgebrochen(d: &mut Document, ops: Vec<PluginBodyOp>) -> String {
    let cancel = AtomicBool::new(false);
    let _hook = cancel_after_steps_for_tests(1);
    let r = d.apply_plugin_bodies_cancellable("a", "Alpha", ops, Some(&cancel));
    assert!(cancel.load(Ordering::Relaxed), "die Marke wurde gesetzt");
    refusal(r)
}

#[test]
fn abbruch_beim_einfuegen_hinterlaesst_nichts() {
    let mut d = Document::new();
    let keep = insert(&mut d, "Vorher", box_body(5.0, 5.0));
    let (n, next, marker, edits) = (d.features().len(), d.next_id(), d.marker(), d.edit_count());
    let ops = vec![
        insert_op(&d, "Gut", box_body(3.0, 3.0)),
        PluginBodyOp::Insert {
            id: FeatureId(next + 1),
            name: "Behälter".into(),
            body: compound_body(behaelter(1, 1, 20.0, true)),
        },
    ];
    let e = apply_abgebrochen(&mut d, ops);
    assert!(e.starts_with("cancelled: Schritt 2 (innen): "), "{e}");
    assert_eq!(d.features().len(), n);
    assert_eq!(d.next_id(), next);
    assert_eq!(d.marker(), marker);
    assert_eq!(d.edit_count(), edits, "keine Änderung gezählt");
    assert_eq!(status(&d, keep), FeatureStatus::Ok);
    d.check_invariants().unwrap();
    // Ohne Abbruch gelingt derselbe Schritt.
    let id = insert(
        &mut d,
        "Behälter",
        compound_body(behaelter(1, 1, 20.0, true)),
    );
    assert_clean(&d, &[keep, id]);
}

#[test]
fn abbruch_beim_ersetzen_hinterlaesst_nichts() {
    let mut d = Document::new();
    let id = insert(
        &mut d,
        "Behälter",
        compound_body(behaelter(1, 1, 20.0, true)),
    );
    let (vorher, volumen) = (d.plugin_body(id).unwrap().clone(), body_volume(&d, id));
    let (n, next, edits) = (d.features().len(), d.next_id(), d.edit_count());
    let version = d.feature(id).unwrap().version();
    let ops = vec![PluginBodyOp::Replace {
        id,
        name: "Behälter".into(),
        body: compound_body(behaelter(2, 1, 30.0, true)),
    }];
    let e = apply_abgebrochen(&mut d, ops);
    assert!(e.starts_with("cancelled: Schritt 2 (innen): "), "{e}");
    assert_eq!(d.plugin_body(id), Some(&vorher), "Anleitung unverändert");
    assert_eq!(d.feature(id).unwrap().version(), version);
    assert!((body_volume(&d, id) - volumen).abs() < 1e-9);
    assert_eq!((d.features().len(), d.next_id()), (n, next));
    assert_eq!(d.edit_count(), edits, "keine Änderung gezählt");
    assert_clean(&d, &[id]);
    d.check_invariants().unwrap();
}

#[test]
fn abbruch_im_bau_meldet_cancelled() {
    let cancel = AtomicBool::new(false);
    let _hook = cancel_after_steps_for_tests(1);
    let r = build_recipe(
        &AnalyticKernel::default(),
        &NewRecipe::Compound(behaelter(1, 1, 20.0, true)),
        0,
        Some(&cancel),
    );
    match r {
        Err(RecipeError::Cancelled(m)) => assert!(m.starts_with("Schritt 2 (innen): "), "{m}"),
        other => panic!("{other:?}"),
    }
}

// ---- Grenzen vor dem Bau (Review Task 4) ------------------------------------------------------

/// Offene Kette aus `segments` Linien (2 Punkte je Linie).
fn long_open_loop(segments: usize) -> ProfileLoop {
    ProfileLoop {
        start: DVec2::ZERO,
        segments: (0..segments)
            .map(|i| Segment::Line {
                to: DVec2::new((i % 7) as f64, (i % 5) as f64),
            })
            .collect(),
    }
}

#[test]
fn punktegrenze_ueber_alle_schritte() {
    // Jeder Schritt allein liegt unter der Grenze, zusammen darüber.
    let half = MAX_PROFILE_POINTS / 4 + 1;
    let step = |key: &str, op| {
        Step::Shape(extrude(
            key,
            op,
            Frame::WORLD,
            Profile {
                outer: long_open_loop(half),
                holes: vec![],
            },
            5.0,
        ))
    };
    let r = CompoundRecipe {
        steps: vec![step("a", StepOp::New), step("b", StepOp::Join)],
    };
    assert!(r.point_count() > MAX_PROFILE_POINTS);
    let m = invalid(build_recipe(
        &AnalyticKernel::default(),
        &NewRecipe::Compound(r),
        0,
        None,
    ));
    assert_eq!(
        m,
        format!("Das Profil hat mehr als {MAX_PROFILE_POINTS} Punkte.")
    );
}

#[test]
fn offene_kontur_ist_ungueltig() {
    let r = CompoundRecipe {
        steps: vec![
            Step::Shape(extrude(
                "block",
                StepOp::New,
                Frame::WORLD,
                rect(0.0, 0.0, 10.0, 10.0),
                5.0,
            )),
            Step::Shape(extrude(
                "offen",
                StepOp::Cut,
                Frame::WORLD,
                Profile {
                    outer: long_open_loop(3),
                    holes: vec![],
                },
                5.0,
            )),
        ],
    };
    let m = invalid(build_recipe(
        &AnalyticKernel::default(),
        &NewRecipe::Compound(r),
        0,
        None,
    ));
    assert_eq!(
        m,
        "Schritt 2 (offen): Die Kontur des Profils ist nicht geschlossen."
    );
}

#[test]
fn zahlenbereich_je_schritt() {
    let mut r = behaelter(1, 1, 20.0, true);
    // Schritt 3 (magnete): Rasterabstand weit außerhalb des Bereichs.
    let Step::Shape(s) = &mut r.steps[2] else {
        panic!("Schritt 3 ist ein Formteil")
    };
    s.copies = Copies::Grid {
        count1: 2,
        count2: 1,
        step1: 1e15,
        step2: 1.0,
    };
    let m = invalid(build_recipe(
        &AnalyticKernel::default(),
        &NewRecipe::Compound(r),
        0,
        None,
    ));
    assert_eq!(
        m,
        "Schritt 3 (magnete): Eine Zahl der Bauanleitung liegt außerhalb des erlaubten Bereichs."
    );
}

#[test]
fn verbund_traegt_die_herkunft() {
    let s = build_recipe(
        &AnalyticKernel::default(),
        &NewRecipe::Compound(behaelter(1, 1, 20.0, true)),
        7,
        None,
    )
    .unwrap()
    .unwrap();
    assert!(
        s.faces
            .iter()
            .all(|(_, f)| f.tag.as_ref().is_some_and(|t| t.origin == 7))
    );
    let r = roles(&s);
    for role in [
        "korpus/Deckel",
        "korpus/Boden",
        "innen/Boden",
        "magnete#4/Wand 1",
    ] {
        assert!(r.contains(role), "{role} fehlt: {r:?}");
    }
    assert!(r.iter().any(|x| x.starts_with("fase/Fase ")), "{r:?}");
}

// ---- Task 13 Teil 2: Bau im Hintergrund (Vorschlag A) --------------------------------------

/// Ein Dokument mit einem Verbund und einem Quader dahinter; liefert beide Kennungen.
fn verbund_und_quader() -> (Document, FeatureId, FeatureId) {
    let mut d = Document::new();
    let v = insert(
        &mut d,
        "Behälter",
        compound_body(behaelter(1, 1, 20.0, false)),
    );
    let q = insert(&mut d, "Quader", box_body(5.0, 5.0));
    (d, v, q)
}

#[test]
fn oeffnen_stellt_den_verbund_zurueck_und_der_vorbau_fuellt_ihn() {
    let (d, v, q) = verbund_und_quader();
    let soll = body_volume(&d, v);
    let mut neu = Document::from_snapshot_with(d.snapshot(), 0.05, true).unwrap();
    assert_eq!(status(&neu, v), FeatureStatus::NotComputed);
    assert_eq!(
        status(&neu, q),
        FeatureStatus::NotComputed,
        "dahinter wartet alles"
    );
    let builds = neu.pending_compound_builds();
    assert_eq!(builds.len(), 1);
    assert_eq!(builds[0].id, v);
    let mut schritte = 0;
    let vorbau =
        planora_feature::prebuild_compounds(builds, &AtomicBool::new(false), &mut || schritte += 1);
    assert!(schritte >= 2, "Fortschritt je Schritt: {schritte}");
    let report = neu.finish_compound_builds(vorbau);
    assert!(report.deferred.is_empty());
    assert_clean(&neu, &[v, q]);
    assert!(neu.pending_compound_builds().is_empty());
    assert!((body_volume(&neu, v) - soll).abs() < 1e-6);
    // Herkunft wie beim Bau im Dokument (gleiche Kennungen der Flächen).
    assert_eq!(
        roles(neu.body(first(v)).unwrap()),
        roles(d.body(first(v)).unwrap())
    );
    neu.check_invariants().unwrap();
}

#[test]
fn abgebrochener_vorbau_laesst_das_dokument_gueltig() {
    let (d, v, q) = verbund_und_quader();
    let mut neu = Document::from_snapshot_with(d.snapshot(), 0.05, true).unwrap();
    let builds = neu.pending_compound_builds();
    let vorbau = planora_feature::prebuild_compounds(builds, &AtomicBool::new(true), &mut || {});
    assert_eq!(vorbau.cancelled_ids(), &[v]);
    let report = neu.finish_compound_builds(vorbau);
    assert_eq!(report.cancelled, vec![v]);
    assert_eq!(
        status(&neu, v),
        FeatureStatus::Error(planora_feature::FeatureError::Cancelled.to_string())
    );
    assert_eq!(
        status(&neu, q),
        FeatureStatus::Ok,
        "Abhängiges rechnet weiter"
    );
    assert!(
        neu.pending_compound_builds().is_empty(),
        "keine Endlosschleife"
    );
    neu.check_invariants().unwrap();
    // Ein späteres Neuberechnen versucht den Bau wieder (Abbruch ist kein Fehlschlag).
    neu.recompute();
    assert_eq!(neu.pending_compound_builds().len(), 1);
}

#[test]
fn rueckgaengig_nimmt_fertige_verbunde_mit() {
    let (mut d, v, q) = verbund_und_quader();
    d.set_defer_compound_builds(true);
    let vorher = d.snapshot();
    d.set_suppressed(q, true).unwrap();
    d.restore(vorher.clone()).unwrap();
    // Der Verbund kam unverändert mit: nichts zu bauen.
    assert!(d.pending_compound_builds().is_empty());
    assert_clean(&d, &[v, q]);
    // Eine andere Anleitung muss gebaut werden: Rückgängig nach einem Ersetzen baut die alte.
    replace(&mut d, v, compound_body(behaelter(2, 1, 20.0, false)));
    d.restore(vorher).unwrap();
    assert_eq!(d.pending_compound_builds().len(), 1, "Rückgängig baut neu");
    assert_eq!(status(&d, v), FeatureStatus::NotComputed);
    assert_eq!(status(&d, q), FeatureStatus::NotComputed);
    d.check_invariants().unwrap();
}

/// Task 13, I3: Wartet ein Verbund auf seinen Bau, behält ein fertiger Verbund dahinter seinen
/// Körper. Geht das Dokument auf den Stand davor zurück (Abbruch eines Befehls), ist der hintere
/// unberührt: Status Ok, gleicher Körper, nichts zu bauen.
#[test]
fn zurueck_vor_einen_wartenden_verbund_laesst_den_hinteren_unberuehrt() {
    let mut d = Document::new();
    let vorne = insert(&mut d, "Vorne", compound_body(behaelter(1, 1, 20.0, false)));
    let hinten = insert(
        &mut d,
        "Hinten",
        compound_body(behaelter(2, 1, 20.0, false)),
    );
    let volumen_hinten = body_volume(&d, hinten);
    d.set_defer_compound_builds(true);
    d.set_suppressed(vorne, true).unwrap();
    let vorher = d.snapshot();
    // Der Befehl „Unterdrückung aufheben“ muss den vorderen bauen: Die Rechnung wartet.
    d.set_suppressed(vorne, false).unwrap();
    assert_eq!(
        d.pending_compound_builds()
            .iter()
            .map(|b| b.id)
            .collect::<Vec<_>>(),
        vec![vorne],
        "nur der vordere wartet"
    );
    assert_eq!(status(&d, hinten), FeatureStatus::NotComputed);
    // Abbruch: zurück auf den Stand vor dem Befehl.
    d.restore(vorher).unwrap();
    assert!(d.pending_compound_builds().is_empty(), "nichts zu bauen");
    assert_eq!(status(&d, vorne), FeatureStatus::Suppressed);
    assert_clean(&d, &[hinten]);
    assert!((body_volume(&d, hinten) - volumen_hinten).abs() < 1e-9);
    d.check_invariants().unwrap();
}

/// Gesamtreview I1: Der Verbund-Bau prüft Verrunden und Fase mit derselben Volumenprobe wie das
/// Verrunden im Verlauf, mit der Sehnentoleranz der Dokumente. Gültige Rundung und Fase bestehen.
#[test]
fn verbund_rundung_besteht_die_volumenprobe_des_programms() {
    assert_eq!(
        planora_compound::PROBE_CHORD_TOLERANCE,
        planora_feature::model::DEFAULT_CHORD_TOLERANCE
    );
    let mut r = behaelter(1, 1, 20.0, false);
    r.steps.push(Step::Fillet(BlendStep {
        key: "boden".into(),
        edges: vec![EdgePick {
            a: pick("innen", FaceKind::Bottom),
            b: pick("innen", FaceKind::AllSides),
        }],
        size: 2.0,
    }));
    let kernel = AnalyticKernel::default();
    let s = build_recipe(&kernel, &NewRecipe::Compound(r), 0, None)
        .expect("gültig")
        .expect("ein Körper");
    assert!(volume(&s) > 0.0);
}
