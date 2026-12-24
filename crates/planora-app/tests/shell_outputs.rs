//! Die Schale in Ausgabe und Ansicht (TP 13 Etappe 1, Task 8): STL und 3MF sind dichte Netze mit
//! dem richtigen Volumen, STEP behält den Hohlraum, Schnitt, Masse und Zeichnung sehen ihn.
//! Sollwerte: Entwurf TP 13 §9 (Quader 40×30×20, Wand 2; S1 oben offen, S4 geschlossen).

mod common;

use planora_app::shell_dialog::ShellForm;
use planora_app::state::*;
use planora_drawing::{DrawBody, ViewKind, Visibility, compute_view};
use planora_exchange::{
    ExchangeMesh, ExportBody, Progress, SolidSource, check_mesh, collect_body, read_stl, write_3mf,
    write_stl,
};
use planora_feature::{FeatureKind, FieldKey};
use planora_math::{DVec3, Frame, Tolerance};
use planora_render::FaceRef;
use planora_step::{ImportOptions, ReadLimits, StepBody, StepFile, StepOptions, import_bodies};

/// Schale mit Wand 2: oben offen (S1, V 7152) oder geschlossen (S4, V 9024).
fn shell(open: bool) -> AppState {
    let mut s = AppState::new();
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin: DVec3::ZERO,
    };
    s.document.add_feature("Quader 1", kind).unwrap();
    s.refresh();
    let mut f = ShellForm::new_create(&mut s);
    if open {
        let solid = &s.bodies[0].solid;
        let top = solid.faces.iter().find(|(_, f)| {
            let p = f.surface.point(0.0, 0.0);
            f.surface.normal(0.0, 0.0).z.abs() > 0.999 && (p.z - 20.0).abs() < 1e-9
        });
        let face = top.expect("Deckfläche").0;
        f.click_face(&s, FaceRef { body: 0, face });
    } else {
        f.click_body(&s, 0);
    }
    f.set_text(FieldKey::InnereDicke, "2");
    assert!(f.run(&mut s), "{:?}", s.message);
    s
}

const CASES: [(bool, f64); 2] = [(true, 7152.0), (false, 9024.0)];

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
fn stl_is_closed_with_right_volume() {
    for (open, volume) in CASES {
        let mut out = Vec::new();
        write_stl(&mut out, &[exported(&shell(open))]).unwrap();
        let back = read_stl(out.as_slice(), out.len() as u64, &Progress::new()).unwrap();
        assert_printable(&back, volume);
    }
}

#[test]
fn threemf_is_closed_with_right_volume() {
    for (open, volume) in CASES {
        let mut out = std::io::Cursor::new(Vec::new());
        write_3mf(&mut out, &[exported(&shell(open))]).unwrap();
        let entries = common::zip_entries(out.get_ref());
        let model = entries.iter().find(|e| e.name.ends_with(".model")).unwrap();
        let text = String::from_utf8(model.data.clone()).unwrap();
        // Von Hand gelesen: die Werte der Attribute von `<vertex …/>` und `<triangle …/>`.
        let values = |tag: &str, names: [&str; 3]| -> Vec<[f64; 3]> {
            let start = format!("<{tag} ");
            let items = text.split(&start).skip(1);
            let of = |item: &str, name: &str| -> f64 {
                let rest = item.split(&format!("{name}=\"")).nth(1).unwrap();
                rest.split('"').next().unwrap().parse().unwrap()
            };
            items.map(|i| names.map(|n| of(i, n))).collect()
        };
        let mesh = ExchangeMesh {
            positions: values("vertex", ["x", "y", "z"])
                .into_iter()
                .map(|p| p.map(|v| v as f32))
                .collect(),
            indices: values("triangle", ["v1", "v2", "v3"])
                .into_iter()
                .flatten()
                .map(|v| v as u32)
                .collect(),
        };
        assert_printable(&mesh, volume);
    }
}

#[test]
fn step_keeps_the_cavity() {
    let s = shell(false);
    let body = StepBody {
        name: "Schale".into(),
        solid: &s.bodies[0].solid,
    };
    let mut out = Vec::new();
    let options = StepOptions::new("schale.step");
    planora_step::write_step(&[body], &options, &mut out, &Progress::new()).unwrap();
    let file = StepFile::parse(out, &ReadLimits::DEFAULT, &Progress::new()).unwrap();
    let back = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
    assert_eq!(back.bodies.len(), 1);
    let solid = &back.bodies[0].outcome.as_ref().unwrap().solid;
    assert_eq!(solid.shells.len(), 2, "Außenhaut und Hohlraum");
    let mass = planora_measure::mass_properties(solid, 1e-9, &|| false).unwrap();
    assert!((mass.volume - 9024.0).abs() < 1e-3, "{}", mass.volume);
}

#[test]
fn section_shows_a_ring() {
    for (open, _) in CASES {
        let s = shell(open);
        let plane = Frame::from_origin_normal(DVec3::Z * 10.0, DVec3::Z);
        let tol = Tolerance::default();
        let c = planora_measure::section_contour(&s.bodies[0].solid, &plane, &tol);
        let c = c.unwrap();
        assert_eq!(c.regions.len(), 1);
        let loops = &c.regions[0].loops;
        assert_eq!(loops.len(), 2, "außen und Loch");
        let area = |l: &[planora_measure::Seg]| {
            let p: Vec<DVec3> = l.iter().map(|(c, t0, _)| c.point(*t0)).collect();
            let n = p.len();
            let sum: f64 = (0..n).map(|i| p[i].cross(p[(i + 1) % n]).z).sum();
            (sum / 2.0).abs()
        };
        assert!((area(&loops[0]) - area(&loops[1]) - 264.0).abs() < 1e-6);
    }
}

#[test]
fn mass_counts_only_the_wall() {
    for (open, volume) in CASES {
        let s = shell(open);
        assert!((s.bodies[0].mass.volume - volume).abs() < 1e-6 * volume);
        let e = s.body_extent(0).unwrap();
        assert!((e.max - e.min - DVec3::new(40.0, 30.0, 20.0)).length() < 1e-6);
    }
}

/// Vorderansicht: Der Hohlraum 36×16 erscheint als verdecktes Rechteck.
#[test]
fn drawing_shows_the_cavity_hidden() {
    let s = shell(false);
    let body = DrawBody {
        name: "Schale".into(),
        solid: &s.bodies[0].solid,
    };
    let v = compute_view(&[body], ViewKind::Front, &Progress::new()).unwrap();
    let length = |vis: Visibility| -> f64 {
        let own = v.pieces.iter().filter(|p| p.vis == vis);
        own.map(|p| {
            let c = &v.strokes[p.stroke].curve;
            (c.point(p.t1) - c.point(p.t0)).length()
        })
        .sum()
    };
    assert!((length(Visibility::Visible) - 120.0).abs() < 1e-6);
    assert!((length(Visibility::Hidden) - 104.0).abs() < 1e-6);
}
