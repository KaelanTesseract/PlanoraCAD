//! Vorschau an einem modellierten Gewinde (dev.10, Handtest Teil 4): Der alte Stand bleibt nicht
//! stehen, bis die neue Vorschau fertig ist.

mod common;

use common::window_rig::*;
use planora_app::create_dialog::CreateDialog;
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_kernel::{Face, Id, Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::model::Sketch;
use std::time::{Duration, Instant};

/// Die Stirnfläche nach oben.
fn top_of(solid: &Solid) -> Id<Face> {
    let up = solid.faces.iter().find(|(_, f)| {
        let v = f.surface.normal(0.0, 0.0) * if f.same_sense { 1.0 } else { -1.0 };
        matches!(f.surface, Surface::Plane { .. }) && v.z > 0.999
    });
    up.expect("Fläche").0
}

/// Quader 40 x 40 x 20 mit modellierter M10-Bohrung und einer Kreis-Skizze am Gewinderand.
fn threaded_box() -> (Rig, FeatureId) {
    let mut rig = Rig::new(ws());
    let s = rig.st();
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 40.0, 20.0),
        origin: DVec3::new(-20.0, -20.0, 0.0),
    };
    let block = s.document.add_feature("Quader", kind).unwrap();
    let body = BodyRef {
        feature: block,
        index: 0,
    };
    let solid = s.document.body(body).unwrap();
    let top = top_of(solid);
    let top = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let library = ThreadLibrary::default();
    let iso = ThreadStandard::IsoMetric;
    let thread = ThreadSpec::from_library(&library, iso, "M10x1.5", "6H", true, true).unwrap();
    let hole = HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: planes::PlaneBase::Face(top),
            point: HolePoint::Free(DVec2::ZERO),
            edges: Vec::new(),
        },
        shape: HoleShape::Simple,
        tap: HoleTap::Tapped {
            thread,
            range: None,
            modeled: true,
        },
        diameter: 8.5,
        tip_angle: Some(118.0),
        extent: HoleExtent::All,
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    let hole = FeatureKind::Hole(Box::new(hole));
    let id = s.document.add_feature("Bohrung", hole).unwrap();
    assert_eq!(s.document.feature(id).unwrap().status, FeatureStatus::Ok);
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, 20.0),
        ..Frame::WORLD
    };
    let mut sk = Sketch::new(frame, "Skizze", Tolerance::default());
    let c = sk.add_point(5.0, 0.0).unwrap();
    sk.add_circle(c, 2.0).unwrap();
    // Drehachse für „Drehen“.
    let (a, b) = (
        sk.add_point(9.0, -3.0).unwrap(),
        sk.add_point(9.0, 3.0).unwrap(),
    );
    sk.add_line(a, b).unwrap();
    let solid = s
        .document
        .body(BodyRef {
            feature: id,
            index: 0,
        })
        .unwrap();
    let top = top_of(solid);
    let plane = SketchPlane::OnFace(FaceRef::from_face(solid, top, &Tolerance::default()).unwrap());
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = s.document.add_feature("Skizze", kind).unwrap();
    s.refresh();
    rig.app.ws_mut().background_on = true;
    rig.settle();
    (rig, sketch)
}

/// Bis die Vorschau zu den jetzigen Eingaben von „Extrudieren“ steht.
fn preview_done(rig: &mut Rig) -> Duration {
    let t = Instant::now();
    loop {
        rig.frame(vec![]);
        if extrude_ready(rig) {
            return t.elapsed();
        }
        assert!(t.elapsed().as_secs() < 120);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn extrude_ready(rig: &mut Rig) -> bool {
    let tab = rig.tab();
    let Some(CreateDialog::Extrude(f)) = tab.dialog.as_ref() else {
        panic!("Fenster „Extrudieren“");
    };
    let preview = tab.state.extrude_preview.as_ref();
    f.spec(&tab.state).is_ok_and(|spec| {
        let known = preview.and_then(|p| p.verdict(&tab.state, &spec.into(), None));
        if let Some(Err(e)) = &known {
            println!("Meldung: {e}");
        }
        known.is_some()
    })
}

/// Zeichnet Bilder, bis die Ansicht das Werkzeug allein zeigt; die Zeit bis dahin.
fn drafted(rig: &mut Rig) -> Duration {
    drafted_as(rig, |_| true)
}

/// Wie [`drafted`], aber bis das gezeigte Werkzeug `fits`: Das Werkzeug der vorigen Eingaben bleibt
/// stehen, bis das neue fertig ist (auf einem langsamen Rechner länger als ein Bild).
fn drafted_as(rig: &mut Rig, fits: impl Fn(&[planora_mesh::Mesh]) -> bool) -> Duration {
    let t = Instant::now();
    loop {
        let seen = rig.frame(vec![]);
        let p = rig.st().extrude_preview.as_ref().expect("Vorschau");
        if p.drafted() && !p.tool().is_empty() && fits(p.tool()) {
            assert!(
                p.result().is_empty() && p.hidden().is_empty(),
                "kein alter Stand"
            );
            assert!(has(&rig.settle(), "Wird berechnet …"), "{}", all(&seen));
            return t.elapsed();
        }
        assert!(
            t.elapsed().as_secs() < 20,
            "nur der alte Stand oder das alte Werkzeug"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn ready(rig: &mut Rig) {
    wait_ready(rig);
    let seen = rig.settle();
    let p = rig.st().extrude_preview.as_ref().unwrap();
    assert!(!p.drafted() && p.error().is_none(), "{:?}", p.error());
    assert!(!p.result().is_empty(), "das Ergebnis steht");
    assert!(!has(&seen, "Wird berechnet …"), "{}", all(&seen));
}

/// Tiefster und höchster Punkt der Netze.
fn heights(meshes: &[planora_mesh::Mesh]) -> (f64, f64) {
    let z = meshes.iter().flat_map(|m| m.positions.iter().map(|p| p.z));
    z.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| {
        (lo.min(z), hi.max(z))
    })
}

/// Handtest dev.10, Teil 4: Nach „−20“ und „Ausschneiden“ stand 8 bis 11 s der alte Zylinder nach
/// oben da, ohne Hinweis.
#[test]
fn extruding_at_a_modeled_thread_shows_the_new_tool_at_once() {
    let (mut rig, sketch) = threaded_box();
    let dialog = CreateDialog::extrude_whole_sketch(rig.st(), sketch);
    rig.tab().dialog = Some(dialog);
    ready(&mut rig);
    // Die Vorschau rechnet neben der Suche nach den berührten Körpern, nicht danach noch einmal.
    assert_eq!(rig.st().extrude_preview.as_ref().unwrap().started(), 1);
    for (text, op, want) in [
        ("-20", BodyOp::Cut, (0.0, 20.0)),
        ("-10", BodyOp::Cut, (10.0, 20.0)),
    ] {
        let Some(CreateDialog::Extrude(f)) = rig.tab().dialog.as_mut() else {
            unreachable!()
        };
        assert!(f.set_text(FieldKey::Hoehe, text));
        f.set_op(op);
        let after = drafted_as(&mut rig, |tool| {
            let (lo, hi) = heights(tool);
            (lo - want.0).abs() < 1e-6 && (hi - want.1).abs() < 1e-6
        });
        assert!(after < Duration::from_secs(1), "{after:?}");
    }
    ready(&mut rig);
}

#[test]
fn revolving_at_a_modeled_thread_shows_the_new_tool_at_once() {
    let (mut rig, sketch) = threaded_box();
    let dialog = CreateDialog::revolve_whole_sketch(rig.st(), sketch);
    rig.tab().dialog = Some(dialog);
    let form = |rig: &mut Rig, op: BodyOp, angle: &str| {
        let Some(CreateDialog::Revolve(f)) = rig.tab().dialog.as_mut() else {
            unreachable!()
        };
        f.set_op(op);
        f.set_kind(planora_app::revolve_dialog::RevolveKind::Angle);
        assert!(f.set_text(FieldKey::Winkel, angle));
    };
    form(&mut rig, BodyOp::Cut, "-180");
    ready(&mut rig);
    form(&mut rig, BodyOp::Cut, "-90");
    let after = drafted(&mut rig);
    assert!(after < Duration::from_secs(1), "{after:?}");
    ready(&mut rig);
}

#[test]
fn a_hole_with_a_modeled_thread_shows_the_new_tool_at_once() {
    let (mut rig, _) = threaded_box();
    let hole = rig.st().document.features()[1].id;
    rig.st().edit_request = Some(hole);
    rig.settle();
    ready(&mut rig);
    let dialog = rig
        .tab()
        .feature_dialog
        .as_mut()
        .expect("Fenster „Bohrung“");
    let f = dialog.hole_form_mut().unwrap();
    f.set_right_handed(false);
    let after = drafted(&mut rig);
    assert!(after < Duration::from_secs(1), "{after:?}");
    ready(&mut rig);
}

/// Die gewählte Operation im offenen Fenster.
fn shown_op(rig: &mut Rig) -> BodyOp {
    match rig.tab().dialog.as_ref() {
        Some(CreateDialog::Extrude(f)) => f.op(),
        Some(CreateDialog::Revolve(f)) => f.op(),
        _ => panic!("kein Fenster"),
    }
}

/// Zeichnet, bis die Vorschau steht: „Operation“ zeigt vom ersten Bild an `want`, ohne Wechsel,
/// und die Rechnung lief dabei wirklich noch.
fn op_stays(rig: &mut Rig, want: BodyOp) {
    let t = Instant::now();
    let mut waited = 0;
    loop {
        let seen = rig.frame(vec![]);
        assert_eq!(shown_op(rig), want, "nach {:?}", t.elapsed());
        let busy = rig.st().extrude_preview.as_ref().unwrap().busy();
        if !busy && !has(&seen, "Wird berechnet …") {
            break;
        }
        waited += 1;
        assert!(t.elapsed().as_secs() < 120);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(waited > 3, "die Rechnung war sofort fertig");
    ready(rig);
    assert_eq!(shown_op(rig), want);
}

/// Handtest dev.10, Teil 6: Nach „-20“ stand rund 4,5 s noch „Verbinden“, obwohl die Ansicht schon
/// rot zeichnete.
#[test]
fn the_operation_follows_the_direction_while_the_bodies_are_searched() {
    let (mut rig, sketch) = threaded_box();
    let dialog = CreateDialog::extrude_whole_sketch(rig.st(), sketch);
    rig.tab().dialog = Some(dialog);
    ready(&mut rig);
    assert_eq!(shown_op(&mut rig), BodyOp::Join);
    let height = |rig: &mut Rig, text: &str| {
        let Some(CreateDialog::Extrude(f)) = rig.tab().dialog.as_mut() else {
            unreachable!()
        };
        assert!(f.set_text(FieldKey::Hoehe, text));
    };
    height(&mut rig, "-20");
    op_stays(&mut rig, BodyOp::Cut);
    // Von Hand gewählt: bleibt auch bei anderer Richtung.
    let Some(CreateDialog::Extrude(f)) = rig.tab().dialog.as_mut() else {
        unreachable!()
    };
    f.set_op(BodyOp::Join);
    height(&mut rig, "-10");
    op_stays(&mut rig, BodyOp::Join);
}

#[test]
fn the_operation_of_revolve_follows_the_direction_while_the_bodies_are_searched() {
    let (mut rig, sketch) = threaded_box();
    let dialog = CreateDialog::revolve_whole_sketch(rig.st(), sketch);
    rig.tab().dialog = Some(dialog);
    let angle = |rig: &mut Rig, text: &str| {
        let Some(CreateDialog::Revolve(f)) = rig.tab().dialog.as_mut() else {
            unreachable!()
        };
        f.set_kind(planora_app::revolve_dialog::RevolveKind::Angle);
        assert!(f.set_text(FieldKey::Winkel, text));
    };
    angle(&mut rig, "90");
    ready(&mut rig);
    let first = shown_op(&mut rig);
    let other = match first {
        BodyOp::Join => BodyOp::Cut,
        BodyOp::Cut => BodyOp::Join,
        op => panic!("{op:?}"),
    };
    angle(&mut rig, "-90");
    op_stays(&mut rig, other);
}

#[test]
#[ignore = "Messung"]
fn messung_extrudieren() {
    let (mut rig, sketch) = threaded_box();
    let dialog = CreateDialog::extrude_whole_sketch(rig.st(), sketch);
    rig.tab().dialog = Some(dialog);
    println!("10 mm nach oben: {:?}", preview_done(&mut rig));
    for (wait, text, op) in [(300, "-20", None), (1500, "-20", Some(BodyOp::Cut))] {
        let Some(CreateDialog::Extrude(f)) = rig.tab().dialog.as_mut() else {
            unreachable!()
        };
        assert!(f.set_text(FieldKey::Hoehe, text));
        if let Some(op) = op {
            f.set_op(op);
        }
        println!("== {text} {op:?}");
        let t = Instant::now();
        while op.is_none() && t.elapsed().as_millis() < wait {
            rig.frame(vec![]);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    println!("-20 mm ausschneiden: {:?}", preview_done(&mut rig));
    rig.press(egui::Key::Enter);
    let t = Instant::now();
    while rig.tab().dialog.is_some() && t.elapsed().as_secs() < 30 {
        rig.frame(vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("Erzeugen: {:?}", t.elapsed());
    // Rückgängig nach einer leeren Skizze.
    rig.app.ws_mut().observe_history(false);
    let sk = Sketch::new(Frame::WORLD, "Leer", Tolerance::default());
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    rig.st().document.add_feature("Leer", kind).unwrap();
    rig.st().refresh();
    rig.app.ws_mut().observe_history(false);
    let n = rig.st().document.features().len();
    let t = Instant::now();
    run_action(&mut rig, planora_app::keymap::Action::Undo);
    println!("erstes Bild {:?}", t.elapsed());
    while rig.st().document.features().len() == n {
        rig.frame(vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("Strg+Z: {:?}", t.elapsed());
}

/// Wie lange eine überholte Rechnung nach verschiedenen Laufzeiten noch weiterläuft.
#[test]
#[ignore = "Messung"]
fn messung_abbruch() {
    let (mut rig, sketch) = threaded_box();
    let dialog = CreateDialog::extrude_whole_sketch(rig.st(), sketch);
    rig.tab().dialog = Some(dialog);
    ready(&mut rig);
    for step in 1..16_u32 {
        let Some(CreateDialog::Extrude(f)) = rig.tab().dialog.as_mut() else {
            unreachable!()
        };
        f.set_op(BodyOp::Cut);
        assert!(f.set_text(FieldKey::Hoehe, &format!("-{}", 4 + step)));
        let started = |rig: &mut Rig| rig.st().extrude_preview.as_ref().unwrap().started();
        let before = started(&mut rig);
        let t = Instant::now();
        while started(&mut rig) == before {
            rig.frame(vec![]);
            std::thread::sleep(Duration::from_millis(2));
        }
        println!("Lauf {step}: Vorgänger endet nach {:?}", t.elapsed());
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(250) * step {
            rig.frame(vec![]);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
