//! Geänderte Flächen in Ausgabe und Ansicht (TP 13 Etappe 2, Task 9): Versetzte Körper sind dichte
//! Netze, kommen aus STEP unverändert zurück, lassen sich aushöhlen, und Masse und Zeichnung sehen
//! die neue Form. Sollwerte: Entwurf TP 13 §9 (O4 +3: Quader 40×30×20 mit vier Rundungen r5;
//! L1 +1: Langloch r4).

use planora_app::offset_face_dialog::OffsetFaceForm;
use planora_app::shell_dialog::ShellForm;
use planora_app::state::*;
use planora_drawing::{DrawBody, ViewKind, Visibility, compute_view};
use planora_exchange::{
    ExchangeMesh, ExportBody, Progress, SolidSource, check_mesh, collect_body, read_stl, write_3mf,
    write_stl,
};
use planora_feature::{
    BlendArt, BodyOp, ExtrudeOptions, FeatureKind, FieldKey, Participants, ProfileSel, SketchPlane,
    StandardPlane,
};
use planora_kernel::{Face, Id, Solid, Surface};
use planora_math::{DVec2, DVec3};
use planora_render::{FaceRef, Pick};
use planora_sketch::shapes::{SlotPlan, SlotStyle};
use planora_step::{ImportOptions, ReadLimits, StepBody, StepFile, StepOptions, import_bodies};

const O4: f64 = 25370.7963;
const L1: f64 = 21994.5133;

fn quader() -> AppState {
    let mut s = AppState::new();
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin: DVec3::ZERO,
    };
    s.document.add_feature("Quader 1", kind).unwrap();
    s.refresh();
    s
}

fn plane_face(solid: &Solid, n: DVec3) -> Id<Face> {
    let mut hits = solid.faces.iter().filter(|(_, f)| {
        let out = planora_kernel::blend::topo::outward_normal(f, f.surface.point(0.0, 0.0));
        matches!(f.surface, Surface::Plane { .. }) && (out - n).length() < 1e-9
    });
    hits.next().expect("ebene Fläche").0
}

fn offset(s: &mut AppState, face: Id<Face>, distance: &str) {
    s.set_selection(Some(Pick::Face(FaceRef { body: 0, face })));
    let mut f = OffsetFaceForm::new_create(s);
    f.set_text(FieldKey::Abstand, distance);
    assert!(
        planora_app::face_edit_step::run(&mut f, s),
        "{:?}",
        s.message
    );
}

/// O4: vier senkrechte Rundungen r5, die Seite +X um 3 versetzt.
fn rounded() -> AppState {
    let mut s = quader();
    let solid = &s.bodies[0].solid;
    let up = solid.edges.iter().filter(|(_, e)| {
        let (a, b) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
        (a - b).truncate().length() < 1e-9
    });
    let edges: Vec<_> = up.map(|(id, _)| id).collect();
    let art = BlendArt::Rundung { radius: 5.0 };
    s.add_blend(0, &edges, art, false).unwrap();
    let side = plane_face(&s.bodies[0].solid, DVec3::X);
    offset(&mut s, side, "3");
    s
}

/// L1: Langloch r4 durch den Quader, die Wand um 1 versetzt.
fn slotted() -> AppState {
    let mut s = quader();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let plan = SlotPlan {
        a: DVec2::new(14.0, 15.0),
        b: DVec2::new(26.0, 15.0),
        radius: 4.0,
    };
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch.add_slot(&plan, SlotStyle::CenterToCenter).unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 20.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            op: BodyOp::Cut,
            participants: Participants::Auto,
            ..ExtrudeOptions::default()
        })),
    };
    s.document.add_feature("Langloch", kind).unwrap();
    s.refresh();
    let faces = &s.bodies[0].solid.faces;
    let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
    let wall = faces.iter().find(|(_, f)| round(f)).unwrap().0;
    offset(&mut s, wall, "1");
    s
}

fn cases() -> [(AppState, f64); 2] {
    [(rounded(), O4), (slotted(), L1)]
}

fn exported(s: &AppState) -> ExportBody {
    let b = &s.bodies[0];
    collect_body(&SolidSource {
        name: &b.name,
        mesh: &b.mesh,
    })
    .unwrap()
}

fn assert_printable(m: &ExchangeMesh, volume: f64) {
    let r = check_mesh(m);
    assert_eq!((r.open_edges, r.non_manifold_edges), (0, 0), "{r:?}");
    assert_eq!((r.flipped_edges, r.degenerate_triangles), (0, 0), "{r:?}");
    let p = |i: u32| {
        let [x, y, z] = m.positions[i as usize].map(f64::from);
        DVec3::new(x, y, z)
    };
    let t = m.indices.chunks(3);
    let v: f64 = t.map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0).sum();
    assert!((v - volume).abs() < 1e-3 * volume, "{v} statt {volume}");
}

#[test]
fn meshes_are_closed_with_right_volume() {
    for (s, volume) in cases() {
        let body = exported(&s);
        let mut out = Vec::new();
        write_stl(&mut out, std::slice::from_ref(&body)).unwrap();
        let back = read_stl(out.as_slice(), out.len() as u64, &Progress::new()).unwrap();
        assert_printable(&back, volume);
        // 3MF schreibt dasselbe Netz; seinen Aufbau prüft `shell_outputs`.
        let mut out = std::io::Cursor::new(Vec::new());
        write_3mf(&mut out, &[body]).unwrap();
        assert!(!out.get_ref().is_empty());
    }
}

#[test]
fn step_round_trip_keeps_the_shape() {
    for (s, volume) in cases() {
        let solid = &s.bodies[0].solid;
        let body = StepBody {
            name: "Körper".into(),
            solid,
        };
        let mut out = Vec::new();
        let options = StepOptions::new("flaechen.step");
        planora_step::write_step(&[body], &options, &mut out, &Progress::new()).unwrap();
        let file = StepFile::parse(out, &ReadLimits::DEFAULT, &Progress::new()).unwrap();
        let back = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
        let read = &back.bodies[0].outcome.as_ref().unwrap().solid;
        assert_eq!(read.faces.len(), solid.faces.len());
        let mass = planora_measure::mass_properties(read, 1e-9, &|| false).unwrap();
        assert!((mass.volume - volume).abs() < 1e-3, "{}", mass.volume);
    }
}

#[test]
fn mass_follows() {
    for (s, volume) in cases() {
        let v = s.bodies[0].mass.volume;
        assert!((v - volume).abs() < 1e-3 * volume, "{v} statt {volume}");
    }
    let e = rounded().body_extent(0).unwrap();
    assert!((e.max - e.min - DVec3::new(43.0, 30.0, 20.0)).length() < 1e-6);
}

fn hollow(s: &mut AppState) {
    let face = plane_face(&s.bodies[0].solid, DVec3::Z);
    let mut f = ShellForm::new_create(s);
    f.click_face(s, FaceRef { body: 0, face });
    f.set_text(FieldKey::InnereDicke, "2");
    assert!(f.run(s), "{:?}", s.message);
}

/// Schale nach dem Versetzen und umgekehrt: beides oben offen, Wand 2.
#[test]
fn shell_before_and_after() {
    let mut s = quader();
    let side = plane_face(&s.bodies[0].solid, DVec3::X);
    offset(&mut s, side, "3");
    hollow(&mut s);
    let want = 43.0 * 30.0 * 20.0 - 39.0 * 26.0 * 18.0;
    assert!((s.bodies[0].mass.volume - want).abs() < 1e-6 * want);

    // Umgekehrt wandert nur die Außenseite: Die Wand wird dort 5 dick.
    let mut s = quader();
    hollow(&mut s);
    let faces = &s.bodies[0].solid.faces;
    let outer = faces.iter().find(|(_, f)| {
        let p = f.surface.point(0.0, 0.0);
        let n = planora_kernel::blend::topo::outward_normal(f, p);
        (n - DVec3::X).length() < 1e-9 && (p.x - 40.0).abs() < 1e-9
    });
    let outer = outer.unwrap().0;
    offset(&mut s, outer, "3");
    let want = 43.0 * 30.0 * 20.0 - 36.0 * 26.0 * 18.0;
    assert!((s.bodies[0].mass.volume - want).abs() < 1e-6 * want);
}

/// Draufsicht: Umriss 43×30 mit vier Bögen r5.
#[test]
fn drawing_shows_the_new_outline() {
    let s = rounded();
    let body = DrawBody {
        name: "Körper".into(),
        solid: &s.bodies[0].solid,
    };
    let v = compute_view(&[body], ViewKind::Top, &Progress::new()).unwrap();
    let mut length = 0.0;
    for p in v.pieces.iter().filter(|p| p.vis == Visibility::Visible) {
        let c = &v.strokes[p.stroke].curve;
        let at = |i: usize| c.point(p.t0 + (p.t1 - p.t0) * i as f64 / 200.0);
        length += (0..200).map(|i| (at(i + 1) - at(i)).length()).sum::<f64>();
    }
    let want = 2.0 * (33.0 + 20.0) + 10.0 * std::f64::consts::PI;
    assert!((length - want).abs() < 1e-2, "{length} statt {want}");
}
