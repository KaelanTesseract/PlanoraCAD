//! STEP hin und zurück mit modellierten Gewinden (TP 11 Etappe 3).

mod common;

use common::{checked, export};
use planora_exchange::Progress;
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, PI, Tolerance};
use planora_mesh::{TessellationOptions, is_watertight, tessellate};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};

/// M10x1,5 außen (6g).
const M10: ThreadForm = ThreadForm {
    crest: 4.925,
    root: 4.0705,
    flank: 4.464,
    pitch: 1.5,
    half_angle: PI / 6.0,
    right_handed: true,
};

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

/// Nimmt `tool` von `s` weg.
fn less(s: &Solid, tool: &Solid) -> Solid {
    k().boolean(s, tool, BoolOp::Difference).unwrap()
}

/// Werkzeug für ein Querloch Ø 3 entlang x in der Höhe 4,3.
fn drill() -> Solid {
    let across =
        DMat4::from_translation(DVec3::new(-10.0, 0.0, 4.3)) * DMat4::from_rotation_y(PI / 2.0);
    let tool = k().make_cylinder(1.5, 20.0).unwrap();
    tool.transformed(&across).unwrap()
}

/// Werkzeug für eine Längsnut, 2 breit, ab 3,5 mm von der Achse.
fn slot() -> Solid {
    let place = DMat4::from_translation(DVec3::new(3.5, -1.0, -1.0));
    let tool = k().make_box(DVec3::new(5.0, 2.0, 12.0)).unwrap();
    tool.transformed(&place).unwrap()
}

/// Setzt M10x1,5 auf die volle Länge der Wand eines Bolzens der Länge `length`, dem vorher `edit`
/// etwas weggenommen hat.
fn threaded(length: f64, edit: impl FnOnce(&Solid) -> Solid) -> Solid {
    let mut rod = k().make_cylinder(M10.crest, length).unwrap();
    rod.assign_origin(1);
    let s = edit(&rod);
    let round =
        |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if radius == M10.crest);
    let wall = s.faces.iter().find(|(_, f)| round(f)).unwrap().0;
    let cut = ThreadCut {
        form: M10,
        start: 0.0,
        end: length,
    };
    insert_thread(&s, wall, &cut, &Tolerance::default(), None).unwrap()
}

fn volume(s: &Solid) -> f64 {
    let m = planora_measure::mass_properties(s, 1e-7, &|| false);
    m.unwrap().volume
}

/// Schreibt `s`, liest es wieder ein und vergleicht: Volumen auf 0,001 %, gleich viele Flächen,
/// dicht, nichts gemeldet.
fn round_trip(what: &str, s: &Solid) {
    validate(s).unwrap_or_else(|e| panic!("{what}: {e}"));
    let (text, _) = export(&[("Gewinde", s)]);
    let file = StepFile::parse(text.into_bytes(), &ReadLimits::DEFAULT, &Progress::new());
    let back = import_bodies(&file.unwrap(), &ImportOptions::default(), &Progress::new()).unwrap();
    assert!(back.messages.is_empty(), "{what}: {:?}", back.messages);
    let [body] = &back.bodies[..] else {
        panic!("{what}: {} Körper", back.bodies.len())
    };
    assert!(body.warnings.is_empty(), "{what}: {:?}", body.warnings);
    let read = &body
        .outcome
        .as_ref()
        .unwrap_or_else(|e| panic!("{what}: {e}"))
        .solid;
    validate(read).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(read.faces.len(), s.faces.len(), "{what}");
    let (got, want) = (volume(read), volume(s));
    assert!(
        (got - want).abs() <= 1e-5 * want,
        "{what}: {got}, erwartet {want}"
    );
    let options = TessellationOptions {
        chord_tolerance: 0.05,
    };
    let mesh = tessellate(read, &options).unwrap();
    assert!(is_watertight(&mesh, 1e-6), "{what}: Netz ist nicht dicht");
}

#[test]
fn twenty_turns_survive_a_round_trip() {
    round_trip("20 Gänge", &threaded(30.0, Solid::clone));
}

/// Das Gewinde ist nachträglich in eine Wand mit Aussparung gesetzt, seine Flächen enden an ihr.
#[test]
fn turns_beside_a_cutout_survive_a_round_trip() {
    round_trip("Querloch", &threaded(9.0, |s| less(s, &drill())));
    round_trip("Längsnut", &threaded(9.0, |s| less(s, &slot())));
}

/// Aufbau, Ränder auf den Flächen und Richtungen, geprüft mit dem eigenen Leser der Tests (langsam,
/// darum kurz).
#[test]
fn the_file_of_a_short_thread_is_consistent() {
    let s = threaded(3.0, |s| less(s, &slot()));
    let (text, _) = export(&[("Gewinde", &s)]);
    checked(&text, &[&s]);
}
